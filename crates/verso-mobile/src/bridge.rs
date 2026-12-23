//! The wake-and-drain bridge: Kotlin hands a [`Waker`] callback, Rust threads
//! only call it, and Kotlin's single bridge dispatcher calls `drain()` to
//! apply replies and receive events.
//!
//! A [`Bridge`] keeps one latest generation per lane. Starting a new request
//! on a lane replaces its generation (and drops its queued replies), and a
//! reply posted with an older generation is dropped before it can ever reach
//! `drain()`.

use std::any::Any;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use crate::error::MobileError;
use verso_core::lock::MutexExt;

/// Kotlin's wake callback; its single bridge dispatcher then calls `drain()`.
#[uniffi::export(rust, foreign)]
pub trait Waker: Send + Sync {
    fn wake(&self);
}

/// Adapts a Kotlin [`Waker`] to the core's device waker.
pub(crate) fn core_waker(waker: Arc<dyn Waker>) -> verso_core::device::Waker {
    verso_core::device::Waker::new(move || waker.wake())
}

/// A reply lane whose replies have generations.
#[allow(dead_code)] // lanes with responses are added as reader/sync objects arrive
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Lane {
    Snapshot,
    Status,
    Cover,
    Import,
    Delete,
    Finished,
    Query,
    Home,
    /// A Library listing (browse or scoped search).
    LibraryQuery,
    /// A Home query; separate from Library listings so neither supersedes the other.
    HomeQuery,
    /// A folder query for the file manager's destination chooser.
    FilesQuery,
    /// Stats: one book's page.
    Details,
    /// Book details, one lane per consumer so none drops another's.
    LibraryDetails,
    ImportDetails,
    ReaderDetails,
    /// The finish screen's next-book offer.
    NextBook,
    /// Stats: a month or a year of reading.
    Calendar,
    /// Stats: one day's sessions.
    Day,
    /// Stats: a book's current (or last) read.
    Read,
    /// Notes: a query for every book's entries.
    NotesEntries,
    /// Notes: a query for one book's; separate, so visiting a book doesn't
    /// drop the other's answer.
    NotesScoped,
    /// Notes: a query for the books with entries.
    NotesBooks,
    /// Notes: an export of one query's entries.
    NotesExport,
    Test,
}

struct Pending<E> {
    lane: Option<Lane>,
    generation: u64,
    event: E,
}

struct State<E> {
    #[allow(dead_code)]
    next_generation: u64,
    current: HashMap<Lane, u64>,
    pending: VecDeque<Pending<E>>,
}

/// Thread-safe event queue with per-lane generations and a waker.
pub(crate) struct Bridge<E> {
    waker: Arc<dyn Waker>,
    state: Mutex<State<E>>,
}

impl<E> Bridge<E> {
    pub(crate) fn new(waker: Arc<dyn Waker>) -> Self {
        Self {
            waker,
            state: Mutex::new(State { next_generation: 0, current: HashMap::new(), pending: VecDeque::new() }),
        }
    }

    /// Starts a new request on `lane`, superseding earlier ones and dropping
    /// any of their replies still waiting.
    #[allow(dead_code)] // used by generation-tested bridge rules and future response lanes
    pub(crate) fn issue(&self, lane: Lane) -> u64 {
        let mut state = self.state.lock_unpoisoned();
        state.next_generation += 1;
        let generation = state.next_generation;
        state.current.insert(lane, generation);
        state.pending.retain(|pending| pending.lane != Some(lane));
        generation
    }

    /// The generation of `lane`'s latest request, for a reply that must not
    /// supersede it (a further page of the same list).
    pub(crate) fn generation(&self, lane: Lane) -> Option<u64> {
        self.state.lock_unpoisoned().current.get(&lane).copied()
    }

    /// Posts a reply for a request on `lane`. Stale generations are dropped;
    /// returns whether the reply was queued and the waker called.
    #[allow(dead_code)] // used by generation-tested bridge rules and future response lanes
    pub(crate) fn post(&self, lane: Lane, generation: u64, event: E) -> bool {
        {
            let mut state = self.state.lock_unpoisoned();
            if state.current.get(&lane).copied() != Some(generation) {
                return false;
            }
            state.pending.push_back(Pending { lane: Some(lane), generation, event });
        }
        self.waker.wake();
        true
    }

    /// Posts an event not superseded by later requests (imports, covers,
    /// delete/finished replies and worker-gone events).
    pub(crate) fn post_always(&self, event: E) {
        self.state.lock_unpoisoned().pending.push_back(Pending { lane: None, generation: 0, event });
        self.waker.wake();
    }

    /// Wakes Kotlin's dispatcher without queueing an event (for shared
    /// snapshots the drain reads directly).
    pub(crate) fn wake(&self) {
        self.waker.wake();
    }

    /// Takes the current replies, dropping any stale ones and clearing the
    /// queue.
    pub(crate) fn drain(&self) -> Vec<E> {
        let mut state = self.state.lock_unpoisoned();
        let pending = std::mem::take(&mut state.pending);
        pending
            .into_iter()
            .filter(|pending| {
                pending.lane.is_none_or(|lane| state.current.get(&lane).copied() == Some(pending.generation))
            })
            .map(|pending| pending.event)
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.state.lock_unpoisoned().pending.is_empty()
    }
}

/// Catches a panic inside a bridge call and turns it into an error, logging it.
pub(crate) fn call<T>(what: &str, f: impl FnOnce() -> Result<T, MobileError>) -> Result<T, MobileError> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(payload) => {
            let message = panic_message(payload);
            log::error!("{what} panicked: {message}");
            Err(MobileError::Panicked { message })
        }
    }
}

fn panic_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&'static str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".to_owned()
    }
}
