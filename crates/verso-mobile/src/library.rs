//! The phone library object: snapshots, covers, book import, delete and shared
//! book actions, all off the bridge thread through the core library worker,
//! the core store for menu edits, and two small mobile job threads (imports
//! have their own so a large import does not stall listings, covers or Home
//! loads).
//!
//! The object lives as long as the app, so two of them never write the same
//! files. A panic in a call fails that call only. A thread that dies is
//! reported once as `WorkerGone`, and the next request that needs it starts it
//! again in place, after joining the dead one. Request ids go on counting, so
//! an earlier thread's reply can't match a new request.
//!
//! The parent keeps the object, its lifecycle, the drain and the covers.
//! Children: `types`, `home`, `listing`, `details`, `actions`, `collections`,
//! `companions`, `jobs` and `linked`.

mod actions;
mod collections;
mod companions;
mod details;
mod home;
mod jobs;
mod linked;
mod listing;
#[cfg(test)]
pub(crate) mod tests;
mod types;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use verso_core::library::collections::Collections;
use verso_core::library::groups::Groups;
use verso_core::library::worker::Worker;
use verso_core::library::{Book, Cover, LibraryIndex, covers, epub, source};
use verso_core::lock::MutexExt;
use verso_core::paths::CorePaths;
use verso_core::store::Store;

use crate::bridge::{self, Bridge, Waker, dirty};
use crate::error::{ImportError, MobileError};
use crate::jobs::{RestartingWorker, Restarts};
use crate::source::{Discovery, Links};
use actions::apply_delete;
use jobs::{ImportJob, LibraryJob};

pub use companions::{
    CompanionBook, CompanionCandidate, CompanionCandidates, CompanionError, CompanionInfo, CompanionPair, CompanionSide,
};
pub use types::{
    AudioKind, BookAction, BookActionError, BookAudio, BookDetails, BookFolder, BookItem, BookLink, BookStatus,
    BookStoryteller, CollectionAction, CollectionChange, CollectionError, CollectionSummary, CoverColors,
    DetailsConsumer, HOME_PIN_LIMIT, HomeBook, HomeSnapshot, LibraryBrowse, LibraryEvent, LibraryGroup,
    LibraryGroupCover, LibraryGroupSort, LibraryListing, LibraryMediaFilter, LibraryQuery, LibraryQuerySource,
    LibrarySnapshot, LibrarySort, LibraryWorker, LinkedBookCheck, NextBook, NextBookKind,
};

struct LibraryState {
    snapshot: Option<LibrarySnapshot>,
    index: Option<Arc<LibraryIndex>>,
    collections: Option<Arc<Collections>>,
    groups: Option<Arc<Groups>>,
    /// Revision, partial and cached of an index whose full Snapshot was held back.
    deferred_snapshot: Option<(u64, bool, bool)>,
    /// `Store::book_saves` as the index before this one was taken: a deletion
    /// since may not be in this one.
    saves: u64,
}

/// Leftover empty folders don't keep the copies root in Folders: it shows while it holds a book.
fn without_bookless_root(mut collections: Arc<Collections>, root: &Path) -> Arc<Collections> {
    let root = verso_core::library::collections::normalize(root);
    if collections.folders.get(&root).is_some_and(|folder| folder.count == 0) {
        let collections = Arc::make_mut(&mut collections);
        collections.roots.remove(&root);
        collections.folders.retain(|path, _| !path.starts_with(&root));
    }
    collections
}

/// The core worker's death, once it was reported.
#[derive(Default)]
struct CoreLoss {
    reported: bool,
    restarts: Restarts,
}

/// The library over the core worker, with a [`Bridge`] for wake-and-drain.
#[derive(uniffi::Object)]
pub struct Library {
    links: Arc<Links>,
    books_dir: PathBuf,
    /// The interface's resolved language code, for the names Rust gives folders.
    language: Arc<Mutex<String>>,
    worker: Worker,
    bridge: Arc<Bridge<LibraryEvent>>,
    waker: Arc<dyn Waker>,
    jobs: RestartingWorker<LibraryJob>,
    import_jobs: RestartingWorker<ImportJob>,
    state: Mutex<LibraryState>,
    /// Shared with the job thread for status/removal counters taken when a
    /// request is made on the bridge.
    store: Store,
    /// The newest Home built on the job thread, waiting for a drain.
    ready_home: Arc<Mutex<Option<HomeSnapshot>>>,
    /// Cover requests still wanted; one that left the screen is dropped.
    covers: Arc<Mutex<HashSet<u64>>>,
    next_request: AtomicU64,
    core_loss: Mutex<CoreLoss>,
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
        let bridge = Arc::new(Bridge::new(waker.clone(), dirty::LIBRARY));
        let saves = store.book_saves();
        let worker = store.library_worker_with(bridge::core_waker(waker.clone(), dirty::LIBRARY), || None);
        let books_dir = paths
            .library_folders
            .first()
            .cloned()
            .ok_or_else(|| MobileError::InvalidInput { message: "the app has no books folder".into() })?;
        std::fs::create_dir_all(&books_dir)
            .map_err(|e| MobileError::Io { message: format!("creating {}: {e}", books_dir.display()) })?;
        let covers = Arc::new(Mutex::new(HashSet::new()));
        let ready_home: Arc<Mutex<Option<HomeSnapshot>>> = Arc::new(Mutex::new(None));
        let language = Arc::new(Mutex::new(String::new()));
        let jobs = {
            let language = language.clone();
            let (store, bridge, links, books_dir) = (store.clone(), bridge.clone(), links.clone(), books_dir.clone());
            let (covers, ready_home, worker) = (covers.clone(), ready_home.clone(), worker.clone());
            RestartingWorker::open(move |again| {
                let jobs =
                    Self::spawn_jobs(&store, &bridge, &links, &books_dir, &covers, &ready_home, &worker, &language)?;
                // A dead thread may have changed a book without updating Home.
                jobs.send(LibraryJob::LoadHome { rebuild: again })?;
                jobs.send(LibraryJob::ReadCompanions)?;
                Ok(jobs)
            })?
        };
        let import_jobs = {
            let (store, bridge, links, books_dir) = (store.clone(), bridge.clone(), links.clone(), books_dir.clone());
            let worker = worker.clone();
            RestartingWorker::open(move |_| {
                let jobs = Self::spawn_import_jobs(&store, &worker, &bridge, &books_dir, &links)?;
                jobs.send(ImportJob::Restore)?;
                Ok(jobs)
            })?
        };
        Ok(Arc::new(Self {
            links,
            books_dir,
            language,
            worker,
            bridge,
            waker,
            jobs,
            import_jobs,
            state: Mutex::new(LibraryState {
                snapshot: None,
                index: None,
                collections: None,
                groups: None,
                deferred_snapshot: None,
                saves,
            }),
            store: store.worker_clone(),
            ready_home,
            covers,
            next_request: AtomicU64::new(0),
            core_loss: Mutex::default(),
        }))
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

    /// Looks for Media Overlays in the linked EPUB `book`, which the reader
    /// just opened: the library's own look leaves alone a book that may have
    /// to be downloaded. `reader` is the open file.
    pub(crate) fn record_readaloud(&self, book: &Book, reader: source::Reader) -> Result<(), ImportError> {
        let read = epub::look_for_readaloud(reader, &book.metadata)
            .map_err(|e| ImportError::Io { detail: format!("{e:#}") })?;
        let index = self.worker.current();
        let same = |b: &&Book| b.available && b.id == book.id && b.path == book.path;
        let Some(current) = index.books.iter().find(same).filter(|b| epub::readaloud_outdated(b)) else {
            return Ok(());
        };
        let mut next = current.clone();
        next.metadata.has_readaloud = read.has_readaloud;
        next.metadata.square_cover = read.square_cover;
        next.metadata.audio_duration_secs = read.audio_duration_secs;
        next.metadata.audio_version = read.audio_version;
        // A square cover has a file of its own.
        let key = |book| covers::key(book, self.store.color_mode(), false);
        if key(&next) != key(current) {
            next.cover = Cover::Pending;
        }
        Discovery::save_books(&self.worker, vec![(None, next)], Vec::new())
    }

    /// Unlike the other objects, a panic doesn't close this one: another could
    /// only open beside its threads. Its locks take a panicked holder's state.
    fn guarded<T>(&self, what: &str, f: impl FnOnce() -> Result<T, MobileError>) -> Result<T, MobileError> {
        bridge::call(what, f)
    }

    /// The id of a new request. Each also starts a dead core worker again,
    /// though most don't fail without it: browsing should find its books.
    fn next_request(&self) -> u64 {
        let _ = self.core();
        self.next_request.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// The core worker for a request it must answer. A dead one is started
    /// again, but only once its death was drained, as [`RestartingWorker`]
    /// does. The wait for the dead thread to exit is short: it has stopped.
    fn core(&self) -> Result<&Worker, MobileError> {
        let mut loss = self.core_loss.lock_unpoisoned();
        if !self.worker.is_stopped() {
            return Ok(&self.worker);
        }
        if !loss.reported || !loss.restarts.allow() {
            return Err(MobileError::WorkerGone);
        }
        if !self.worker.revive(self.store.clone(), bridge::core_waker(self.waker.clone(), dirty::LIBRARY)) {
            return Err(MobileError::WorkerGone);
        }
        loss.reported = false;
        Ok(&self.worker)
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
            // Asked before its results are taken, so the last of them come
            // before `WorkerGone`.
            let core_stopped = self.worker.is_stopped();
            // Before the snapshot: the jobs publish a change before they report
            // it, so the index left here holds every change these events report.
            let reported = self.bridge.drain();
            // At once: a later unwind would drop these notices, and a dead
            // worker restarts only once its death is reported.
            for event in &reported {
                match event {
                    LibraryEvent::WorkerGone { worker: LibraryWorker::Job } => {
                        // Here, not at the restart: the request that restarts it may be a cover's.
                        self.covers.lock_unpoisoned().clear();
                        self.jobs.reported();
                    }
                    LibraryEvent::WorkerGone { worker: LibraryWorker::Import } => self.import_jobs.reported(),
                    _ => {}
                }
            }
            let mut events = Vec::new();
            {
                let mut state = self.state.lock_unpoisoned();
                let saves = self.store.book_saves();
                if let Some(snapshot) = self.worker.take() {
                    self.waker.wake(dirty::BOOKS_CHANGED);
                    let since = std::mem::replace(&mut state.saves, saves);
                    // A dead thread has every book's pairs to find again once it is back.
                    let _ = self.jobs.send(LibraryJob::Published {
                        index: (!snapshot.partial).then(|| snapshot.index.clone()),
                        since,
                    });
                    let record = (!while_reading).then(|| LibrarySnapshot::from_snapshot(&snapshot));
                    state.index = Some(snapshot.index);
                    state.collections = snapshot
                        .collections
                        .map(|(_, collections)| without_bookless_root(collections, &self.books_dir));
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
            events.extend(reported);
            // Whoever has the book open or listed looks again.
            if events.iter().any(|event| matches!(event, LibraryEvent::Deleted { .. })) {
                self.waker.wake(dirty::ALL);
            }
            if while_reading {
                for event in &mut events {
                    if let LibraryEvent::Linked { books, .. } = event {
                        books.clear();
                    }
                }
            }
            if core_stopped && !std::mem::replace(&mut self.core_loss.lock_unpoisoned().reported, true) {
                events.push(LibraryEvent::WorkerGone { worker: LibraryWorker::Core });
            }
            Ok(events)
        })
    }

    /// Asks the library worker to scan the library roots again.
    pub fn rescan(&self) -> Result<(), MobileError> {
        self.guarded("Library::rescan", || {
            self.core()?.rescan();
            Ok(())
        })
    }

    /// Names the folders Rust labels in the interface language `code` from the next listing on.
    pub fn set_language(&self, code: String) -> Result<(), MobileError> {
        self.guarded("Library::set_language", || {
            *self.language.lock_unpoisoned() = code;
            Ok(())
        })
    }

    /// Reads Home and the opened order again and rebuilds Home: a closed book
    /// may have changed them, or a failed drain lost the last
    /// [`LibraryEvent::Home`]. The next drains bring it.
    pub fn reload_home(&self) -> Result<(), MobileError> {
        self.guarded("Library::reload_home", || self.jobs.send(LibraryJob::LoadHome { rebuild: true }))
    }

    /// Shows Home as saved, after a book it has got a new place. Unlike
    /// [`Self::reload_home`] this reads no book records, so it is cheap enough
    /// for every pause; a changed status needs the other.
    pub(crate) fn show_home(&self) {
        let _ = self.jobs.send(LibraryJob::LoadHome { rebuild: false });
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

    /// The cover for the player (`covers::player_cover`): `576 × 576` for a
    /// square one, else `576 × 864`, made on first use. Answered by
    /// [`LibraryEvent::Cover`], without a PNG for a book without art, and
    /// dropped by [`Self::cancel_cover`] like any cover.
    pub fn request_player_cover(&self, book_id: String) -> Result<u64, MobileError> {
        self.guarded("Library::request_player_cover", || {
            let index = self.state.lock_unpoisoned().index.clone().ok_or(MobileError::NotReady)?;
            let book = index
                .books
                .iter()
                .find(|book| book.id == book_id && book.available)
                .ok_or_else(|| MobileError::InvalidInput { message: format!("no such book: {book_id}") })?;
            let request_id = self.next_request();
            self.covers.lock_unpoisoned().insert(request_id);
            if let Err(e) = self.jobs.send(LibraryJob::PlayerCover { request_id, book: Box::new(book.clone()) }) {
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
