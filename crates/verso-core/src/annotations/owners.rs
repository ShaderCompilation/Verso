//! Who may write a book's annotations. A reader's annotations worker holds
//! its book (`Owners::hold`) from before it loads the collection until its
//! last save, and is then the book's only writer: its collection in memory
//! is what the next commit writes, so a write beside it would be lost.
//! Anything else (an edit from Notes) changes a book only inside
//! `Owners::edit`, which refuses a held book and keeps a hold from starting
//! until the edit has committed, so a reader opening then loads the edit.
//! A refused edit goes to the reader instead.
//!
//! Every committed manifest counts in `saves`, so lists across books know
//! when to read the manifests again.
use crate::lock::MutexExt;
use std::collections::HashMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

#[derive(Default)]
pub struct Owners {
    /// Books held by a reader, with how many holds each has.
    held: Mutex<HashMap<String, usize>>,
    saves: AtomicU64,
}

/// A reader's hold on one book; dropping it lets edits in again.
pub struct Hold {
    owners: Arc<Owners>,
    book: String,
}

impl Owners {
    /// Holds `book` for a reader, first waiting for an edit in progress.
    pub fn hold(self: &Arc<Self>, book: &str) -> Hold {
        *self.held.lock_unpoisoned().entry(book.to_owned()).or_default() += 1;
        Hold { owners: self.clone(), book: book.to_owned() }
    }

    /// Runs `edit` unless a reader holds `book` (then None). No hold
    /// starts while it runs.
    pub fn edit<T>(&self, book: &str, edit: impl FnOnce() -> T) -> Option<T> {
        let held = self.held.lock_unpoisoned();
        if held.contains_key(book) {
            return None;
        }
        let result = edit();
        drop(held);
        Some(result)
    }

    /// How many manifests were committed through this store and its clones.
    pub fn saves(&self) -> u64 {
        self.saves.load(Ordering::Acquire)
    }

    pub(crate) fn saved(&self) {
        self.saves.fetch_add(1, Ordering::Release);
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut held = self.owners.held.lock_unpoisoned();
        if let Some(count) = held.get_mut(&self.book) {
            *count -= 1;
            if *count == 0 {
                held.remove(&self.book);
            }
        }
    }
}
