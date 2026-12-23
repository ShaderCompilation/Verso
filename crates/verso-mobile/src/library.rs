//! The phone library object: snapshots, covers, book import, delete and shared
//! book actions, all off the bridge thread through the core library worker,
//! the core store for menu edits, and two small mobile job threads (imports
//! have their own so a large import does not stall listings, covers or Home
//! loads).
//!
//! The parent keeps the object, its lifecycle, the drain and the covers.
//! Children: `types`, `home`, `listing`, `details`, `actions`, `collections`,
//! `jobs` and `linked`.

mod actions;
mod collections;
mod details;
mod home;
mod jobs;
mod linked;
mod listing;
#[cfg(test)]
pub(crate) mod tests;
mod types;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use verso_core::library::collections::Collections;
use verso_core::library::groups::Groups;
use verso_core::library::worker::Worker;
use verso_core::library::{Book, LibraryIndex};
use verso_core::lock::MutexExt;
use verso_core::paths::CorePaths;
use verso_core::store::Store;

use crate::bridge::{self, Bridge, Waker};
use crate::error::{ImportError, MobileError};
use crate::jobs::JobWorker;
use crate::source::{Discovery, Links};
use actions::apply_delete;
use jobs::{ImportJob, LibraryJob};

pub use types::{
    BookAction, BookActionError, BookDetails, BookFolder, BookItem, BookLink, BookStatus, CollectionAction,
    CollectionChange, CollectionError, CollectionSummary, HOME_PIN_LIMIT, HomeBook, HomeSnapshot, LibraryBrowse,
    LibraryEvent, LibraryGroup, LibraryGroupCover, LibraryGroupSort, LibraryListing, LibraryQuery, LibraryQuerySource,
    LibrarySnapshot, LibrarySort, LibraryStatus, LinkedBookCheck, NextBook, NextBookKind,
};

struct LibraryState {
    snapshot: Option<LibrarySnapshot>,
    status: Option<LibraryStatus>,
    index: Option<Arc<LibraryIndex>>,
    collections: Option<Arc<Collections>>,
    groups: Option<Arc<Groups>>,
    /// Revision, partial and cached of an index whose full Snapshot was held back.
    deferred_snapshot: Option<(u64, bool, bool)>,
}

/// The library over the core worker, with a [`Bridge`] for wake-and-drain.
#[derive(uniffi::Object)]
pub struct Library {
    links: Arc<Links>,
    books_dir: PathBuf,
    worker: Worker,
    bridge: Arc<Bridge<LibraryEvent>>,
    jobs: JobWorker<LibraryJob>,
    import_jobs: JobWorker<ImportJob>,
    state: Mutex<LibraryState>,
    /// Shared with the job thread for status/removal counters taken when a
    /// request is made on the bridge.
    store: Store,
    /// The newest Home built on the job thread, waiting for a drain.
    ready_home: Arc<Mutex<Option<HomeSnapshot>>>,
    /// Cover requests still wanted; one that left the screen is dropped.
    covers: Arc<Mutex<HashSet<u64>>>,
    next_request: AtomicU64,
    core_worker_gone: AtomicBool,
    closed: AtomicBool,
}

impl Library {
    /// Covers are made again with `stretch`, in the background.
    pub(crate) fn set_stretch_covers(&self, stretch: bool) {
        self.worker.set_stretch_covers(stretch);
    }

    pub(crate) fn open(
        store: Store,
        paths: Arc<CorePaths>,
        waker: Arc<dyn Waker>,
        links: Arc<Links>,
    ) -> Result<Arc<Self>, MobileError> {
        let bridge = Arc::new(Bridge::new(waker.clone()));
        let worker = store.library_worker_with(bridge::core_waker(waker), || None);
        let books_dir = paths
            .library_folders
            .first()
            .cloned()
            .ok_or_else(|| MobileError::InvalidInput { message: "the app has no books folder".into() })?;
        std::fs::create_dir_all(&books_dir)
            .map_err(|e| MobileError::Io { message: format!("creating {}: {e}", books_dir.display()) })?;
        let covers = Arc::new(Mutex::new(HashSet::new()));
        let ready_home: Arc<Mutex<Option<HomeSnapshot>>> = Arc::new(Mutex::new(None));
        let job_worker = Self::spawn_jobs(&store, &bridge, &links, &books_dir, &covers, &ready_home, &worker)?;
        let import_worker = Self::spawn_import_jobs(&store, &worker, &bridge, &books_dir, &links)?;
        import_worker.send(ImportJob::Restore)?;
        job_worker
            .send(LibraryJob::LoadHome { rebuild: false })
            .map_err(|e| MobileError::Io { message: format!("loading Home: {e}") })?;
        Ok(Arc::new(Self {
            links,
            books_dir,
            worker,
            bridge,
            jobs: job_worker,
            import_jobs: import_worker,
            state: Mutex::new(LibraryState {
                snapshot: None,
                status: None,
                index: None,
                collections: None,
                groups: None,
                deferred_snapshot: None,
            }),
            store: store.worker_clone(),
            ready_home,
            covers,
            next_request: AtomicU64::new(0),
            core_worker_gone: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        }))
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// The core worker, for the reader: it pauses it while a book is open.
    pub(crate) fn worker(&self) -> &Worker {
        &self.worker
    }

    /// Called by the reader worker with the original descriptor still held.
    /// A rescan may have retired this path while the book was being read.
    pub(crate) fn confirm_link(&self, book: &Book, mut read: Book) -> Result<Option<Book>, ImportError> {
        let fingerprint = read.fingerprint.clone();
        if book.metadata_pending {
            read.id.clone_from(&book.id);
            Discovery::save_books(&self.worker, vec![(None, read)], Vec::new())?;
        }
        let index = self.worker.current();
        let verified = index
            .books
            .iter()
            .find(|b| b.available && b.id == book.id && b.path == book.path && b.fingerprint == fingerprint);
        if verified.is_none() {
            self.links.mark_changed(&book.path);
        }
        Ok(verified.cloned())
    }

    /// A book closed: reads Home and the opened order again, which its
    /// position writer updated, and rebuilds Home in case the session changed
    /// a status.
    pub(crate) fn reload_home(&self) {
        let _ = self.jobs.send(LibraryJob::LoadHome { rebuild: true });
    }

    fn guarded<T>(&self, what: &str, f: impl FnOnce() -> Result<T, MobileError>) -> Result<T, MobileError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(MobileError::Closed);
        }
        let result = bridge::call(what, f);
        if matches!(result, Err(MobileError::Panicked { .. })) {
            self.closed.store(true, Ordering::SeqCst);
        }
        result
    }

    fn next_request(&self) -> u64 {
        self.next_request.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn current_index(&self) -> Option<Arc<LibraryIndex>> {
        self.state.lock_unpoisoned().index.clone().or_else(|| self.worker.current_nowait())
    }

    fn validate_book_ids(&self, ids: &[String]) -> Result<(), MobileError> {
        let index = self.current_index().ok_or(MobileError::NotReady)?;
        let known: HashSet<&str> = index.books.iter().map(|book| book.id.as_str()).collect();
        for id in ids {
            if !known.contains(id.as_str()) {
                return Err(MobileError::UnknownBook { id: id.clone() });
            }
        }
        Ok(())
    }
}

impl Drop for Library {
    /// Its import thread is joined next and must not read a whole book first.
    fn drop(&mut self) {
        self.links.stop();
    }
}

#[uniffi::export]
impl Library {
    /// The latest snapshot, without blocking. Drained replies update it.
    pub fn snapshot(&self) -> Result<Option<LibrarySnapshot>, MobileError> {
        self.guarded("Library::snapshot", || {
            let mut state = self.state.lock_unpoisoned();
            // It stays held back: the next ordinary drain still has to send its event.
            if let Some((revision, partial, cached)) = state.deferred_snapshot
                && let Some(index) = &state.index
            {
                state.snapshot = Some(LibrarySnapshot::from_index(index, revision, partial, cached));
            }
            Ok(state.snapshot.clone())
        })
    }

    /// The latest scan/cover status, without blocking.
    pub fn status(&self) -> Result<Option<LibraryStatus>, MobileError> {
        self.guarded("Library::status", || Ok(self.state.lock_unpoisoned().status.clone()))
    }

    /// Takes every ready reply and event, applying delete side effects.
    pub fn drain(&self) -> Result<Vec<LibraryEvent>, MobileError> {
        self.drain_inner(false)
    }

    /// Takes replies while a book is open without lowering the full [LibraryEvent::Snapshot]
    /// or the book lists of [LibraryEvent::Linked]; a later [Self::drain] sends the latest
    /// snapshot. Listings and the other events still go on.
    pub fn drain_while_reading(&self) -> Result<Vec<LibraryEvent>, MobileError> {
        self.drain_inner(true)
    }

    fn drain_inner(&self, while_reading: bool) -> Result<Vec<LibraryEvent>, MobileError> {
        self.guarded("Library::drain", || {
            let mut events = Vec::new();
            {
                let mut state = self.state.lock_unpoisoned();
                if let Some(snapshot) = self.worker.take() {
                    let record = (!while_reading).then(|| LibrarySnapshot::from_snapshot(&snapshot));
                    state.index = Some(snapshot.index);
                    state.collections = snapshot.collections.map(|(_, collections)| collections);
                    state.groups = snapshot.groups;
                    if let Some(record) = record {
                        state.snapshot = Some(record.clone());
                        state.deferred_snapshot = None;
                        events.push(LibraryEvent::Snapshot { snapshot: record });
                    } else {
                        state.deferred_snapshot = Some((snapshot.revision, snapshot.partial, snapshot.cached));
                    }
                }
                if !while_reading
                    && let Some((revision, partial, cached)) = state.deferred_snapshot.take()
                    && let Some(index) = &state.index
                {
                    let record = LibrarySnapshot::from_index(index, revision, partial, cached);
                    state.snapshot = Some(record.clone());
                    events.push(LibraryEvent::Snapshot { snapshot: record });
                }
                if let Some(status) = self.worker.take_status() {
                    let record = LibraryStatus::from(&status);
                    state.status = Some(record.clone());
                    events.push(LibraryEvent::Status { status: record });
                }
            }
            while let Some(result) = self.worker.take_delete() {
                if let Some(event) = apply_delete(&self.worker, result) {
                    events.push(event);
                }
            }
            let opened_changed = self.worker.take_opened_changed();
            if self.worker.take_home().is_some() {
                // Already saved; the job thread reads it with the opened order.
                let _ = self.jobs.send(LibraryJob::LoadHome { rebuild: false });
            } else if opened_changed {
                let _ = self.jobs.send(LibraryJob::LoadOpened);
            }
            if let Some(home) = self.ready_home.lock_unpoisoned().take() {
                events.push(LibraryEvent::Home { home });
            }
            events.extend(self.bridge.drain());
            if while_reading {
                for event in &mut events {
                    if let LibraryEvent::Linked { books, .. } = event {
                        books.clear();
                    }
                }
            }
            if self.worker.is_stopped() && !self.core_worker_gone.swap(true, Ordering::SeqCst) {
                events.push(LibraryEvent::WorkerGone);
            }
            Ok(events)
        })
    }

    /// Asks the library worker to scan the library roots again.
    pub fn rescan(&self) -> Result<(), MobileError> {
        self.guarded("Library::rescan", || {
            self.worker.rescan();
            Ok(())
        })
    }

    /// Reads a cached cover PNG (or its small thumbnail) on the job thread.
    pub fn request_cover(&self, key: String, small: bool) -> Result<u64, MobileError> {
        self.guarded("Library::request_cover", || {
            let request_id = self.next_request();
            self.covers.lock_unpoisoned().insert(request_id);
            if let Err(e) = self.jobs.send(LibraryJob::Cover { request_id, key, small }) {
                self.covers.lock_unpoisoned().remove(&request_id);
                return Err(e);
            }
            Ok(request_id)
        })
    }

    /// Drops a cover request whose view scrolled away: no reply is posted if
    /// it hasn't been read yet.
    pub fn cancel_cover(&self, request_id: u64) -> Result<(), MobileError> {
        self.guarded("Library::cancel_cover", || {
            self.covers.lock_unpoisoned().remove(&request_id);
            Ok(())
        })
    }
}
