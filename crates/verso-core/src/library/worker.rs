//! One coalescing library worker. Progress/errors and index content are published
//! separately: status is small and always delivered, while an index is cloned,
//! published and saved only after its content actually changed.
//!
//! `Worker` is the UI's handle, with `CoverPause` and the `WorkerInner` the
//! store keeps weakly; `StopOnExit` marks the thread stopped. `Background` is
//! the worker thread's state; its methods live in `background`, `cover_work`
//! and `warm`. `types` holds the shared types and `scan` the folder scan.
use super::collections::{self, Collections, Navigation};
use super::groups::{self, Browse, Groups};
use super::home::Summary;
use super::previews;
use super::sort::{self, Sort};
use super::{
    Book, Cover, LibraryIndex, Metadata, PathChange, Stamp, app_work, assign_ids, covers, read_metadata, source,
};
use crate::device::Waker;
use crate::library::format::{BookFormat, TextFiles};
use crate::library::preview::FolderPreview;
use crate::lock::MutexExt;
use crate::store::{BookState, Store, book_id_with_size};
use anyhow::Result;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, UNIX_EPOCH};

pub mod audio_folders;
mod background;
mod cover_work;
pub mod scan;
mod types;
mod warm;

use scan::StoreBooks;
pub use scan::stamp;
#[cfg(all(test, feature = "audio"))]
pub(crate) use scan::{Scan, scan_roots};
#[cfg(any(test, feature = "test-support"))]
pub use scan::{fingerprint_for_test, scan};
pub use types::LISTED_STATES;
use types::{Channel, Shared, SyncState};
pub use types::{
    DeleteOperation, DeleteRequest, DeleteResult, MarkFinishedRequest, MarkFinishedResult, Snapshot, Status,
    WarmRequest, WarmResult, WarmTile,
};

const REPAIR_LIMIT: usize = 32;
/// A page of book covers plus a page of folder previews (8 tiles × 4) and
/// the Continue cover.
const PRIORITY_LIMIT: usize = 48;

/// How many timeouts in a row mean that a provider hangs, rather than one book.
pub const PROVIDER_TIMEOUTS: usize = 3;

struct Background {
    channel: Channel,
    store: Store,
    roots: Vec<PathBuf>,
    /// Which `.txt` files are books.
    text_files: TextFiles,
    /// The device store's book folder (Kobo's `.kobo/kepub`), fixed for the
    /// worker's life, and whether its books are listed.
    store_books: Option<PathBuf>,
    show_store_books: bool,
    /// Stretch covers to fill their 2:3 frame without margins.
    stretch_covers: bool,
    /// The sizes tile thumbnails are kept at, most recently drawn first.
    tile_sizes: Vec<(u32, u32)>,
    index: LibraryIndex,
    /// Why `library.json` couldn't be read (a passing I/O failure, or a newer
    /// Verso's index). `index` is then a rebuild whose book ids were never
    /// matched against the file, so it's shown but never saved, and each pass
    /// reads the file again first.
    index_unread: Option<String>,
    /// Content changes not yet delivered to the UI / written to `library.json`.
    unpublished: bool,
    unsaved: bool,
    /// Displayed metadata or covers changed since the Home summary was refreshed.
    home_stale: bool,
    /// Pending full cover pass (from new tile sizes, stretch change, or an
    /// interrupted cover pass), run once cover work isn't paused, without a scan.
    covers_needed: bool,
    /// Book ids added through `PathChange::Add` whose covers are generated from
    /// each book's own shard listing, without a full cover pass or orphan sweep.
    pending_covers: VecDeque<String>,
    /// Linked books whose provider timed out while their cover was made, to
    /// try again after the others.
    late_covers: Vec<String>,
    /// Timeouts in a row. At [`PROVIDER_TIMEOUTS`] linked covers wait for the
    /// next scan or listing.
    provider_timeouts: usize,
    /// The last status sent to the UI; identical updates are not resent.
    status: Status,
    last_errors: Vec<String>,
    /// The library folders the last finished scan couldn't find.
    missing: Vec<PathBuf>,
    /// Each cover key is repaired at most once per session; repeated failures
    /// keep the title cover instead of looping.
    attempted: HashSet<String>,
    /// Books a read for overlays failed on, not read again this run.
    #[cfg(feature = "audio")]
    readaloud_failed: HashSet<String>,
    /// When the thread started, until the first finished identity work logs it.
    startup: Option<Instant>,
    revision: u64,
    /// Whether any index went to the UI yet.
    published: bool,
    /// The last hierarchy built, keyed by a hash of what it depends on, so
    /// cover and metadata changes reuse it.
    collections: Option<(u64, Arc<Collections>)>,
    /// The last groups built, keyed like `collections` plus the metadata
    /// they read.
    groups: Option<(u64, Arc<Groups>)>,
    /// Roots or the text-file rule changed via Settings: refresh Home's cached
    /// library counts even if the book index itself is unchanged.
    roots_changed: bool,
    /// The app's own work, where it has any.
    app: Option<Box<dyn app_work::AppWork>>,
    /// An app pass is due (asked for, or interrupted), run once cover work
    /// isn't paused, without a scan.
    app_needed: bool,
    /// The startup pass returned before its identity step finished; the idle
    /// cover branches owe `finish_identities` once it has.
    identities_owed: bool,
    /// Shard listing built by the startup `covers::sweep`, reused once by the
    /// first cover pass so the shard folders aren't walked twice.
    startup_listing: Option<covers::Listing>,
}

pub(crate) struct WorkerInner {
    shared: Arc<SyncState>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for WorkerInner {
    fn drop(&mut self) {
        {
            let mut state = self.shared.state.lock_unpoisoned();
            state.stop = true;
            self.shared.wake.notify_all();
            self.shared.applied.notify_all();
        }
        if let Some(join) = self.join.lock_unpoisoned().take() {
            let _ = join.join();
        }
    }
}

/// Marks the worker stopped when its thread ends, even by a panic, so
/// `current` and `apply_sync` (Wi-Fi transfer's handler threads) stop
/// waiting for a thread that's gone. Wakes the app when nobody asked for the
/// end, so it finds the worker stopped without another event.
struct StopOnExit(Arc<SyncState>, Waker);

impl Drop for StopOnExit {
    fn drop(&mut self) {
        let asked = std::mem::replace(&mut self.0.state.lock_unpoisoned().stop, true);
        self.0.wake.notify_all();
        self.0.applied.notify_all();
        if !asked {
            self.1.wake();
        }
    }
}

/// Pauses background cover and fingerprint work while held (for example while
/// Wi-Fi transfer is open); dropping resumes it and wakes the worker so covers
/// for newly added books are generated without a scan pass.
pub struct CoverPause {
    shared: Arc<SyncState>,
}

impl Drop for CoverPause {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock_unpoisoned();
        state.covers_paused = state.covers_paused.saturating_sub(1);
        self.shared.wake.notify_all();
    }
}

#[derive(Clone)]
pub struct Worker {
    inner: Arc<WorkerInner>,
}

impl Worker {
    /// A worker for an app without its own work.
    #[cfg(any(test, feature = "test-support"))]
    pub fn new(store: Store, roots: Vec<PathBuf>, waker: Waker) -> Self {
        Self::with_app(store, roots, None, waker)
    }
    pub fn with_app(store: Store, roots: Vec<PathBuf>, app: Option<Box<dyn app_work::AppWork>>, waker: Waker) -> Self {
        let config = store.config();
        let shared = Arc::new(SyncState {
            state: Mutex::new(Shared {
                requested: true,
                wanted: roots,
                wanted_text_files: config.text_files,
                wanted_show_store_books: config.show_store_books,
                wanted_stretch_covers: config.stretch_covers,
                ..Shared::default()
            }),
            wake: Condvar::new(),
            applied: Condvar::new(),
        });
        let join = Self::start(&shared, store, app, waker).expect("start library thread");
        Self { inner: Arc::new(WorkerInner { shared, join: Mutex::new(Some(join)) }) }
    }
    /// Starts the thread again after it died, for every clone of this worker, in
    /// an app without its own work. Returns whether it did. The dead thread is
    /// joined first, so two never write the same files; [`Self::is_stopped`]
    /// said that it had nothing left to do. What it was doing is lost, and a
    /// scan finds the files again. Queued deletes are dropped, and so are linked
    /// edits, whose callers were told that they failed.
    pub fn revive(&self, store: Store, waker: Waker) -> bool {
        let shared = &self.inner.shared;
        let mut join = self.inner.join.lock_unpoisoned();
        if !self.is_stopped() {
            return false;
        }
        // None when the last try couldn't start a thread.
        if let Some(dead) = join.take() {
            let _ = dead.join();
        }
        shared.state.clear_poison();
        {
            let mut state = self.state();
            state.stop = false;
            state.revivals += 1;
            state.requested = true;
            state.delete_requests.clear();
            state.changes.retain(|(_, change, _)| !matches!(change, PathChange::Linked { .. }));
        }
        match Self::start(shared, store, None, waker) {
            Ok(thread) => {
                *join = Some(thread);
                true
            }
            Err(error) => {
                log::warn!("starting the library thread again: {error}");
                false
            }
        }
    }
    fn start(
        shared: &Arc<SyncState>,
        store: Store,
        app: Option<Box<dyn app_work::AppWork>>,
        waker: Waker,
    ) -> std::io::Result<JoinHandle<()>> {
        let store_books = store.paths().store_books.as_deref().map(collections::normalize);
        let (roots, text_files, show_store_books, stretch_covers, revision) = {
            let state = shared.state.lock_unpoisoned();
            let covers = state.wanted_stretch_covers;
            let show_store_books = state.wanted_show_store_books;
            (state.wanted.clone(), state.wanted_text_files, show_store_books, covers, state.applied_revision)
        };
        let exit = StopOnExit(shared.clone(), waker.clone());
        let channel = Channel { shared: shared.clone(), waker, waited: Default::default() };
        std::thread::Builder::new().name("verso-library".into()).spawn(move || {
            let _exit = exit;
            let startup = Instant::now();
            let (index, index_unread) = match store.library_to_edit() {
                Ok(index) => (index, None),
                Err(e) => {
                    log::warn!("not saving the library index until it reads: {e:#}");
                    (LibraryIndex::default(), Some(format!("{e:#}")))
                }
            };
            Background {
                channel,
                store,
                roots,
                text_files,
                store_books,
                show_store_books,
                stretch_covers,
                tile_sizes: Vec::new(),
                index,
                index_unread,
                unpublished: false,
                unsaved: false,
                home_stale: false,
                covers_needed: false,
                pending_covers: VecDeque::new(),
                late_covers: Vec::new(),
                provider_timeouts: 0,
                status: Status::default(),
                last_errors: Vec::new(),
                missing: Vec::new(),
                attempted: HashSet::new(),
                #[cfg(feature = "audio")]
                readaloud_failed: HashSet::new(),
                startup: Some(startup),
                revision,
                published: false,
                collections: None,
                groups: None,
                roots_changed: false,
                app,
                app_needed: false,
                identities_owed: false,
                startup_listing: None,
            }
            .run()
        })
    }
    pub(crate) fn weak(&self) -> Weak<WorkerInner> {
        Arc::downgrade(&self.inner)
    }
    pub(crate) fn from_inner(inner: Arc<WorkerInner>) -> Self {
        Self { inner }
    }
    fn state(&self) -> MutexGuard<'_, Shared> {
        self.inner.shared.state.lock_unpoisoned()
    }
    /// Whether the worker thread has stopped (for example after a panic).
    pub fn is_stopped(&self) -> bool {
        self.state().stop
    }
    /// The worker's current index, readable without emptying the UI's `take()`
    /// mailbox. Waits briefly if the worker has not yet read `library.json`.
    pub fn current(&self) -> Arc<LibraryIndex> {
        self.wait_for_index().current.clone().unwrap_or_else(|| Arc::new(LibraryIndex::default()))
    }
    /// A temporary scan made while the persisted index is unreadable lacks
    /// prior identities. Never update a separate record of book locations from it.
    pub fn current_for_edit(&self) -> Result<Arc<LibraryIndex>> {
        let state = self.wait_for_index();
        anyhow::ensure!(!state.stop, "library worker stopped");
        anyhow::ensure!(!state.index_unread, "cannot read the saved library index");
        Ok(state.current.clone().expect("a running worker published its index"))
    }
    fn wait_for_index(&self) -> MutexGuard<'_, Shared> {
        let mut state = self.state();
        while state.current.is_none() && !state.stop {
            state = self.inner.shared.applied.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        state
    }
    /// The worker's current index when one has been published, without
    /// waiting for the first publish: the UI thread must never block here.
    pub fn current_nowait(&self) -> Option<Arc<LibraryIndex>> {
        self.state().current.clone()
    }
    /// Pauses cover and fingerprint work until the returned guard is dropped.
    pub fn pause_covers(&self) -> CoverPause {
        let mut state = self.state();
        state.covers_paused += 1;
        self.inner.shared.wake.notify_all();
        CoverPause { shared: self.inner.shared.clone() }
    }
    /// Applies index edits directly without triggering a filesystem scan pass,
    /// and waits until the worker has applied, persisted and published them.
    pub fn apply_sync(&self, changes: Vec<PathChange>) -> u64 {
        let mut state = self.state();
        if changes.is_empty() {
            return state.applied_revision;
        }
        for change in changes {
            state.revision += 1;
            let revision = state.revision;
            state.changes.push((revision, change, false));
        }
        let target = state.revision;
        self.inner.shared.wake.notify_all();
        // A thread that died may have taken the edits with it, and the next one
        // may run before this wakes.
        let life = state.revivals;
        while state.applied_revision < target && !state.stop && state.revivals == life {
            state = self.inner.shared.applied.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
        target
    }
    /// Inserts one newly received book through `PathChange::Add` without a scan
    /// pass, returning the entry with its assigned id and annotation id.
    pub fn add_book(&self, book: Book) -> Option<Book> {
        let path = collections::normalize(&book.path);
        self.apply_sync(vec![PathChange::Add(Box::new(book))]);
        self.current().books.iter().find(|b| b.path == path && b.available).cloned()
    }
    /// A worker without its background thread: requests are recorded but
    /// nothing processes them, exactly like a worker that never catches up.
    /// For tests that exercise the browsing UI, not background scanning.
    #[cfg(any(test, feature = "test-support"))]
    pub fn stub() -> Self {
        Self {
            inner: Arc::new(WorkerInner {
                shared: Arc::new(SyncState {
                    state: Mutex::new(Shared::default()),
                    wake: Condvar::new(),
                    applied: Condvar::new(),
                }),
                join: Mutex::new(None),
            }),
        }
    }
    /// Cover sizes the library drew, each once a session. The most recent
    /// [`covers::TILE_SIZES`] get thumbnails of their own, so paging decodes
    /// covers without resizing them.
    pub fn drew_cover_sizes(&self, sizes: Vec<(u32, u32)>) {
        let mut state = self.state();
        state.drawn_sizes.extend(sizes);
        self.inner.shared.wake.notify_all();
    }
    /// Returns the number its pass's [`Status::rescan`] reaches.
    pub fn rescan(&self) -> u64 {
        self.request_rescan(true)
    }
    /// A rescan that doesn't read books that failed before again, which a
    /// wake looking for a missing folder doesn't need.
    pub fn rescan_without_retry(&self) -> u64 {
        self.request_rescan(false)
    }
    fn request_rescan(&self, retry: bool) -> u64 {
        let mut state = self.state();
        state.requested = true;
        state.retry |= retry;
        state.rescans += 1;
        self.inner.shared.wake.notify_all();
        state.rescans
    }
    /// Scan a new folder list. A running pass stops at its next cover or
    /// identity check; books outside the new folders become unavailable but
    /// keep their entries, so adding a folder back restores them. The list
    /// already asked for starts no pass: returns whether this one did.
    pub fn set_roots(&self, roots: Vec<PathBuf>) -> bool {
        let mut state = self.state();
        if state.wanted == roots {
            return false;
        }
        state.wanted = roots.clone();
        state.roots = Some(roots);
        state.requested = true;
        self.inner.shared.wake.notify_all();
        true
    }
    /// Scan with a new text-file rule, like [`Self::set_roots`]: `.txt` books
    /// it hides become unavailable but keep their entries and reading state,
    /// so showing them again restores them. Returns whether a pass started.
    pub fn set_text_files(&self, text_files: TextFiles) -> bool {
        let mut state = self.state();
        if state.wanted_text_files == text_files {
            return false;
        }
        state.wanted_text_files = text_files;
        state.text_files = Some(text_files);
        state.requested = true;
        self.inner.shared.wake.notify_all();
        true
    }
    /// Scan with store books shown or hidden (`CoreConfig::show_store_books`),
    /// like [`Self::set_text_files`]: hidden ones become unavailable but keep
    /// their entries and reading state. Returns whether a pass started.
    pub fn set_show_store_books(&self, show: bool) -> bool {
        let mut state = self.state();
        if state.wanted_show_store_books == show {
            return false;
        }
        state.wanted_show_store_books = show;
        state.show_store_books = Some(show);
        state.requested = true;
        self.inner.shared.wake.notify_all();
        true
    }
    /// How many store books the library hides as DRM-protected, from the last
    /// index the worker published: the app's settings read it without
    /// touching the disk.
    pub fn hidden_store_books(&self) -> usize {
        self.state().hidden_store_books
    }
    /// Regenerate cached covers with a new stretch-to-fill setting, without a
    /// filesystem scan. Returns whether a cover pass started.
    pub fn set_stretch_covers(&self, stretch: bool) -> bool {
        let mut state = self.state();
        if state.wanted_stretch_covers == stretch {
            return false;
        }
        state.wanted_stretch_covers = stretch;
        state.stretch_covers = Some(stretch);
        self.inner.shared.wake.notify_all();
        true
    }
    /// The folders of the last scan pass that finished: `library.json`
    /// covers them.
    pub fn scanned(&self) -> Option<Vec<PathBuf>> {
        self.state().scanned.clone()
    }
    /// Paused behind an open book: a scan waits until it closes.
    pub fn paused(&self) -> bool {
        self.state().paused
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn covers_paused(&self) -> bool {
        self.state().covers_paused > 0
    }
    /// Recompute resume selection after finished/hidden flags change without a
    /// filesystem rescan. Authoritative book records stay on the save path.
    pub fn refresh_home(&self) {
        self.state().home_requested = true;
        self.inner.shared.wake.notify_all();
    }
    pub fn take_home(&self) -> Option<(Summary, u64)> {
        self.state().latest_home.take()
    }
    /// Whether [`Self::refresh_home`] is still to be run.
    #[cfg(any(test, feature = "test-support"))]
    pub fn home_requested(&self) -> bool {
        self.state().home_requested
    }
    /// Leaves `summary` for the UI, as a finished rebuild does.
    #[cfg(any(test, feature = "test-support"))]
    pub fn post_home(&self, summary: Summary, revision: u64) {
        self.state().latest_home = Some((summary, revision));
    }
    /// Leaves `status` for the UI, as a pass does.
    #[cfg(any(test, feature = "test-support"))]
    pub fn post_status(&self, status: Status) {
        self.state().status = Some(status);
    }
    /// Leaves a hidden store-book count for the UI, as a finished pass does.
    #[cfg(any(test, feature = "test-support"))]
    pub fn post_hidden_store_books(&self, count: usize) {
        self.state().hidden_store_books = count;
    }
    /// Marks `roots` as the last finished scan, as a pass does.
    #[cfg(any(test, feature = "test-support"))]
    pub fn post_scanned(&self, roots: Vec<PathBuf>) {
        self.state().scanned = Some(roots);
    }
    /// Marks `opened.json` changed for the UI, as a rebuild does.
    #[cfg(any(test, feature = "test-support"))]
    pub fn post_opened_changed(&self) {
        self.state().opened_changed = true;
    }
    /// True once after a rebuild changed `opened.json`; read it again then.
    pub fn take_opened_changed(&self) -> bool {
        std::mem::take(&mut self.state().opened_changed)
    }
    /// While paused (a book is opening or open), scan, cover, warm-up and
    /// identity work stops at its next check: between files, covers or 64 KiB
    /// fingerprint reads.
    pub fn pause(&self, paused: bool) {
        let mut state = self.state();
        state.paused = paused;
        if paused {
            state.warm_request = None;
        }
        self.inner.shared.wake.notify_all();
    }
    /// Prepares the remembered browsing page off the UI thread. Replaces any
    /// earlier pending request or unconsumed result.
    pub fn warm(&self, request: WarmRequest) {
        let mut state = self.state();
        state.warm_request = Some(request);
        state.warm_result = None;
        self.inner.shared.wake.notify_all();
    }
    /// Runs the app's pass without a scan (after its settings changed).
    pub fn request_app_pass(&self) {
        self.state().app_pass_requested = true;
        self.inner.shared.wake.notify_all();
    }
    /// Runs the app's job for an opening book off the UI thread. This one-shot
    /// request runs while scans and ordinary cover work are paused for reading.
    pub fn request_book_job(&self, book: Book) {
        self.request_app_job(app_work::AppJob::Book(Box::new(book)));
    }
    /// Runs the app's job for the last-read book.
    pub fn request_last_read_job(&self) {
        self.request_app_job(app_work::AppJob::LastRead);
    }
    fn request_app_job(&self, job: app_work::AppJob) {
        self.state().app_job_request = Some(job);
        self.inner.shared.wake.notify_all();
    }
    /// What the app's latest pass published: none before the first.
    pub fn app_results(&self) -> Arc<app_work::Pictures> {
        self.state().app_pictures.clone()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_app_results(&self, pictures: app_work::Pictures) {
        self.state().app_pictures = Arc::new(pictures);
    }
    /// Whether an app job is pending, as [`Self::request_last_read_job`] leaves it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn app_job_pending(&self) -> bool {
        self.state().app_job_request.is_some()
    }
    /// The book a pending app job is for, if it names one.
    #[cfg(any(test, feature = "test-support"))]
    pub fn app_job_book(&self) -> Option<String> {
        match &self.state().app_job_request {
            Some(app_work::AppJob::Book(book)) => Some(book.id.clone()),
            _ => None,
        }
    }
    /// Whether an app pass is pending, as [`Self::request_app_pass`] leaves it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn app_pass_pending(&self) -> bool {
        self.state().app_pass_requested
    }
    /// The finished Home warm-up, if any.
    pub fn take_warm(&self) -> Option<WarmResult> {
        self.state().warm_result.take()
    }
    /// Queues a finished-state batch off the UI thread. Unlike warm-up reads,
    /// batches aren't coalesced: every confirmed write runs and replies in order.
    pub fn mark_finished(&self, request: MarkFinishedRequest) {
        self.state().mark_finished_requests.push_back(request);
        self.inner.shared.wake.notify_all();
    }
    /// The oldest finished-state batch reply not yet applied by the UI.
    pub fn take_mark_finished(&self) -> Option<MarkFinishedResult> {
        self.state().mark_finished_results.pop_front()
    }
    /// Queues a recursive count or confirmed delete off the UI thread.
    pub fn delete_files(&self, request: DeleteRequest) {
        self.state().delete_requests.push_back(request);
        self.inner.shared.wake.notify_all();
    }
    /// The oldest delete reply not yet applied by the UI.
    pub fn take_delete(&self) -> Option<DeleteResult> {
        self.state().delete_results.pop_front()
    }
    pub fn change_paths(&self, changes: Vec<PathChange>) -> Vec<(u64, PathChange)> {
        let mut state = self.state();
        let mut queued = Vec::new();
        let mut rescan = false;
        for change in changes {
            let needs_scan = !matches!(change, PathChange::Add(_));
            rescan |= needs_scan;
            state.revision += 1;
            let rev = state.revision;
            state.changes.push((rev, change.clone(), needs_scan));
            queued.push((rev, change));
        }
        if rescan {
            // Wake/interrupt even a scan paused behind an open book.
            state.requested = true;
        }
        self.inner.shared.wake.notify_all();
        queued
    }
    pub fn move_paths(&self, paths: Vec<(PathBuf, PathBuf)>) -> Vec<(u64, PathChange)> {
        self.change_paths(paths.into_iter().map(|(from, to)| PathChange::Move(from, to)).collect())
    }
    pub fn remove_paths(&self, paths: Vec<PathBuf>) -> Vec<(u64, PathChange)> {
        self.change_paths(paths.into_iter().map(PathChange::Remove).collect())
    }
    pub fn add_empty_folder(&self, path: PathBuf) -> Vec<(u64, PathChange)> {
        self.change_paths(vec![PathChange::AddEmpty(path)])
    }
    pub fn prioritize(&self, ids: Vec<String>) {
        self.state().priority = ids.into_iter().take(PRIORITY_LIMIT).collect();
    }
    /// The newest changed index, if any.
    pub fn take(&self) -> Option<Snapshot> {
        self.state().latest.take()
    }
    /// The newest scan/cover status and errors, if they changed.
    pub fn take_status(&self) -> Option<Status> {
        self.state().status.take()
    }
    /// Request regeneration of thumbnails whose cache failed to load on screen.
    pub fn repair(&self, ids: impl IntoIterator<Item = String>) {
        let mut state = self.state();
        for id in ids {
            if state.repairs.len() < REPAIR_LIMIT && !state.repairs.contains(&id) {
                state.repairs.push(id);
            }
        }
        self.inner.shared.wake.notify_all();
    }
    /// Marks `ids` repaired for the UI, as a cover pass does.
    #[cfg(any(test, feature = "test-support"))]
    pub fn post_repaired(&self, ids: Vec<String>) {
        self.state().repaired.extend(ids);
    }
    /// Ids of repaired thumbnails; their visible load can be retried once.
    pub fn take_repaired(&self) -> Vec<String> {
        std::mem::take(&mut self.state().repaired)
    }
    /// Requests a high-resolution hero cover for Home's Continue reading card.
    /// Keeps only the latest request (there is only one Continue reading slot).
    pub fn request_hero(&self, id: String, width: u32, height: u32) {
        if !covers::needs_hero(width, height) {
            return;
        }
        let mut state = self.state();
        state.hero_request = Some((id, width, height));
        self.inner.shared.wake.notify_all();
    }
    /// Hero covers finished since the last poll: `(cover_key, width, height)`.
    pub fn take_hero_ready(&self) -> Vec<(String, u32, u32)> {
        std::mem::take(&mut self.state().hero_ready)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod folder_tests;
