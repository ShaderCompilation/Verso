//! The app's own jobs as the library worker sees them: the worker runs them
//! on its own thread at its job points (startup, after a scan, when idle,
//! and for one-shot requests even while a book pauses the library), and
//! publishes what they found. An app without such jobs passes none.
use super::Book;
use std::path::PathBuf;

/// A job the app runs on the library worker's thread.
pub trait AppWork: Send {
    /// Runs a one-shot job for `book` as the settings say now. Called even
    /// while a book pauses the library.
    fn job(&self, book: &Book);
    /// Runs the app's background pass. `interrupted` is asked before each
    /// item; `publish` gets those ready so far.
    fn pass(&mut self, interrupted: &dyn Fn() -> bool, publish: &mut dyn FnMut(Pictures)) -> Outcome;
    /// Items prepared this session, for the log.
    fn prepared(&self) -> usize;
}

/// A one-shot job queued for the app's hook. The worker runs it at once,
/// even while a book pauses the library.
#[derive(Clone, Debug)]
pub enum AppJob {
    /// A job for this book. Only the latest
    /// request is kept: the app wants the open or last-read book's job, not
    /// a backlog of earlier opens.
    Book(Box<Book>),
    /// A job for the last-read book.
    LastRead,
}

/// A picture ready to show: its file name, its prepared PNG and its
/// thumbnail. The thumbnail path is deterministic; the file may not exist
/// yet (readiness is the full PNG alone).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub name: String,
    pub path: PathBuf,
    pub thumb: PathBuf,
}

/// What a pass found: the ready pictures in natural name order, how many
/// files couldn't be used, and how many subfolders were passed over (their
/// pictures are never used).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pictures {
    pub ready: Vec<Ready>,
    pub skipped: usize,
    pub subfolders: usize,
}

/// How a pass ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The app has nothing to prepare now: nothing was done.
    Off,
    /// Stopped before a picture, for other work; nothing was pruned.
    Interrupted,
    Done(Pictures),
}
