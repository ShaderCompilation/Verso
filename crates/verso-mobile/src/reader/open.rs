//! The book thread, the one-book-at-a-time hold, and opening: the session's
//! own thread reads the saved state, then the book thread gets the book.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use crate::turns::Writer;
use verso_core::annotations::worker::Worker as AnnotationWorker;
use verso_core::audio::smil::SmilTimeline;
use verso_core::device;
use verso_core::document::background::{BackgroundLayout, Event, Job as LayoutJob};
use verso_core::document::thread::{Command, Reply, Worker};
use verso_core::document::typography::TextShaping;
use verso_core::document::{CreEngine, FontFace, Layout, Metadata, PageMap, Paths, Position, TocEntry};
use verso_core::gfx::ColorMode;
use verso_core::library::format::BookFormat;
use verso_core::library::source::{self, Held, Staging};
use verso_core::library::{Book, Metadata as LibraryMetadata, Stamp, epub};
use verso_core::lock::MutexExt;
use verso_core::paths::CorePaths;
use verso_core::reader::annotations::Annotations;
use verso_core::reader::language::BookLanguage;
use verso_core::reader::speed::{ReadingSpeed, Turn};
use verso_core::reader::status::ReadStatus;
use verso_core::stats::Title;
use verso_core::store::{BookState, Store};
use verso_core::sync::service::{Job as SyncJob, Trigger};

use super::layout::TextSettings;
use super::narration;
use super::pages::Pages;
use super::presented::FlushAck;
use super::selection::SelectionState;
use super::types::{ReaderEvent, ReaderFailure, ReaderScreen, theme_colors};
use super::{Phase, ReaderSession, Session};
use crate::bridge::{Bridge, Waker, dirty};
use crate::error::MobileError;
use crate::handoff::{Ask, Chapters, Found, Places, Request};
use crate::jobs::JobWorker;
use crate::library::Library;
use crate::settings::SavedSettings;
use crate::storyteller::StorytellerSyncHub;
use crate::turns::{Claim, Ticket, Turns};

/// The phone lays nothing out ahead of opening.
struct NoPrelayout;

impl BackgroundLayout for NoPrelayout {
    fn before_open(&mut self, _: &CreEngine) {}
    fn laid_out(&mut self, _: &str, _: &std::path::Path, _: u32) {}
    fn start(&mut self, _: &LayoutJob, _: Box<dyn Fn(Event) + Send>) {}
    fn stop(&mut self, _: &str) {}
    fn on_event(&mut self, _: Event) {}
    fn shutdown(&mut self) {}
}

/// The app's book thread, which every session uses in turn. Generations
/// grow across sessions, so one never takes an earlier one's late replies,
/// and only the latest session drains it.
pub(crate) struct BookThread {
    worker: Mutex<Worker>,
    generation: AtomicU64,
    /// The latest session's number.
    lease: AtomicU64,
    gone: AtomicBool,
    dpi: AtomicU32,
    page_budget: AtomicUsize,
    /// The most one Continuous area may take (`set_low_ram`).
    area_budget: AtomicUsize,
}

/// What one Continuous area may take, up to two screens, and the same on a
/// phone Android calls low on memory (`pdf::area_bytes`).
const AREA_BYTES: usize = 40 << 20;
const AREA_BYTES_LOW_RAM: usize = 24 << 20;

/// The placeholder density for a worker started only to load fonts; the first
/// session configures the real screen before opening its book.
const FONT_DPI: u32 = 160;

impl BookThread {
    pub(crate) fn start(paths: Arc<CorePaths>, screen: ReaderScreen, waker: device::Waker) -> Self {
        let setup =
            move || -> (Paths, Box<dyn BackgroundLayout>) { (Paths::for_device(&paths), Box::new(NoPrelayout)) };
        // The pool keeps buffers no page holds: one, since a turn drops a
        // page and draws one. The page cache has its own budget.
        let worker = Worker::new(setup, screen.dpi, ColorMode::Color32, screen.page_bytes(), waker);
        Self::over(worker, screen)
    }

    /// Starts the book thread early to register fonts for the Settings list.
    pub(crate) fn start_fonts(paths: Arc<CorePaths>, waker: device::Waker) -> Self {
        let setup =
            move || -> (Paths, Box<dyn BackgroundLayout>) { (Paths::for_device(&paths), Box::new(NoPrelayout)) };
        let screen = ReaderScreen { width: 1, height: 1, dpi: FONT_DPI, header_outside: false };
        let worker = Worker::new(setup, screen.dpi, ColorMode::Color32, screen.page_bytes(), waker);
        Self::over(worker, screen)
    }

    pub(super) fn over(worker: Worker, screen: ReaderScreen) -> Self {
        Self {
            worker: Mutex::new(worker),
            generation: AtomicU64::new(0),
            lease: AtomicU64::new(0),
            gone: AtomicBool::new(false),
            dpi: AtomicU32::new(screen.dpi),
            page_budget: AtomicUsize::new(screen.page_bytes()),
            area_budget: AtomicUsize::new(AREA_BYTES),
        }
    }

    pub(crate) fn set_low_ram(&self, low: bool) {
        self.area_budget.store(if low { AREA_BYTES_LOW_RAM } else { AREA_BYTES }, Ordering::SeqCst);
    }

    pub(super) fn area_budget(&self) -> usize {
        self.area_budget.load(Ordering::SeqCst)
    }

    /// As if a session had used the thread, so only a session finds it gone.
    #[cfg(test)]
    pub(super) fn used_for_test(self) -> Self {
        self.lease.store(1, Ordering::SeqCst);
        self
    }

    pub(super) fn send(&self, command: Command) {
        self.worker.lock_unpoisoned().send(command);
    }

    pub(super) fn with_worker<T>(&self, f: impl FnOnce(&Worker) -> T) -> T {
        f(&self.worker.lock_unpoisoned())
    }

    /// Hands the thread to a new session, with no reply of the last one left.
    pub(super) fn lease(&self) -> u64 {
        let lease = self.lease.fetch_add(1, Ordering::SeqCst) + 1;
        self.drain(lease);
        lease
    }

    pub(super) fn drain(&self, lease: u64) -> Vec<Reply> {
        // Checked under the lock, so a newer session's replies can't be taken.
        let worker = self.worker.lock_unpoisoned();
        if lease != self.lease.load(Ordering::SeqCst) {
            return Vec::new();
        }
        let replies = worker.drain();
        if worker.is_gone() {
            self.gone.store(true, Ordering::SeqCst);
        }
        replies
    }

    /// The thread ended, as a session's drain found it. Before the first
    /// session nobody drains it, so this does.
    pub(crate) fn is_gone(&self) -> bool {
        if self.lease.load(Ordering::SeqCst) == 0 {
            self.drain(0);
        }
        self.gone.load(Ordering::SeqCst)
    }

    pub(super) fn next_generation(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(super) fn dpi(&self) -> u32 {
        self.dpi.load(Ordering::SeqCst)
    }

    /// Asks the worker to register fonts and hyphenation without opening a book.
    pub(crate) fn load_fonts(&self) {
        self.with_worker(|worker| worker.start());
    }

    /// Configures the screen before a session opens on this thread; a worker
    /// started only for fonts gets the real density and page budget here.
    pub(crate) fn configure(&self, screen: ReaderScreen) {
        let budget = screen.page_bytes();
        let dpi_changed = self.dpi.swap(screen.dpi, Ordering::SeqCst) != screen.dpi;
        let budget_changed = self.page_budget.swap(budget, Ordering::SeqCst) != budget;
        if dpi_changed || budget_changed {
            self.send(Command::Configure { dpi: screen.dpi, page_budget: budget });
        }
    }

    /// The book engine's registered font faces; empty until it starts.
    pub(crate) fn fonts(&self) -> Vec<FontFace> {
        self.worker.lock_unpoisoned().fonts()
    }
}

/// Holds the app's one open book, with the library's background work paused
/// as behind the Kindle's reader; dropping it lets both go.
pub(crate) struct OpenBook {
    open: Arc<Mutex<Option<String>>>,
    pub(super) library: Arc<Library>,
    /// A linked book's descriptor.
    source: Option<Held>,
    /// The book's turn (`turns`). `Job::Close` drops it after the writer.
    pub(super) claim: Claim,
}

impl OpenBook {
    pub(crate) fn take(
        open: &Arc<Mutex<Option<String>>>,
        library: Arc<Library>,
        turns: &Arc<Turns>,
        id: &str,
    ) -> Result<Self, MobileError> {
        let mut slot = open.lock_unpoisoned();
        if let Some(id) = slot.as_ref() {
            return Err(MobileError::ReaderOpen { id: id.clone() });
        }
        *slot = Some(id.to_owned());
        library.worker().pause(true);
        Ok(Self { open: open.clone(), library, source: None, claim: turns.reader(id) })
    }
}

impl Drop for OpenBook {
    fn drop(&mut self) {
        // First, so the next book never finds this one's file.
        self.source = None;
        // Under the lock, so it can't undo the next book's pause.
        let mut slot = self.open.lock_unpoisoned();
        self.library.worker().pause(false);
        *slot = None;
    }
}

/// Work for the session's own thread.
pub(super) enum Job {
    /// Reads what the book opens with, once it is this session's turn.
    Load(Ticket),
    /// Reads the readaloud's timeline, once the book is on its way to the book
    /// thread. `Close` waits behind it, so the session's `stop` ends it.
    Timeline(Box<Book>),
    /// Waits for a background annotation flush and notifies sync if needed.
    FlushAnnotations {
        rx: mpsc::Receiver<Result<(), String>>,
        ack: Arc<FlushAck>,
        changed: bool,
    },
    Handoff {
        request_id: u64,
        ask: Ask,
        used: u64,
        chapters: Chapters<TocEntry>,
    },
    /// Writes everything queued, then lets the next book open.
    Close {
        writer: Option<Writer>,
        annotations: Option<Box<AnnotationWorker>>,
        annotations_changed: bool,
        hold: Option<OpenBook>,
    },
}

/// What the book opens with, read from disk.
pub(super) struct Loaded {
    verified: Option<Book>,
    saved: BookState,
    seed: Option<ReadingSpeed>,
    source: Option<Held>,
    /// See `Command::Open`.
    drm_verified: Option<Stamp>,
}

/// What the session's threads tell it.
pub(super) enum Note {
    Loaded(Box<Loaded>),
    LoadFailed(ReaderFailure, String),
    /// None when it can't be read.
    Timeline(Option<Arc<SmilTimeline>>),
    Flushed {
        request_id: u64,
        saved: bool,
    },
    Handoff {
        request_id: u64,
        found: Option<Found>,
    },
    Closed {
        saved: bool,
    },
    WorkerGone,
}

/// The most a streaming provider's book may take in the cache while open.
const STAGING_LIMIT: u64 = 512 * 1024 * 1024;

/// Why a linked book's descriptor didn't come.
fn linked_failure(error: &io::Error) -> ReaderFailure {
    match error.kind() {
        io::ErrorKind::NotFound => ReaderFailure::LinkedMissing,
        io::ErrorKind::PermissionDenied => ReaderFailure::LinkedAccess,
        io::ErrorKind::StaleNetworkFileHandle => ReaderFailure::LinkedChanged,
        io::ErrorKind::StorageFull | io::ErrorKind::FileTooLarge => ReaderFailure::LinkedNoSpace,
        _ => ReaderFailure::LinkedUnavailable,
    }
}

/// Verify a pending book before using its reading state. For a stream
/// this is the only time discovery can read the bytes, on the held copy.
fn verify_link(store: &Store, library: &Library, book: &Book, stop: &AtomicBool) -> Result<Book, Note> {
    use crate::import::{Unread, linked_book};
    let stored = library.worker().current();
    let read = linked_book(&book.path, &store.config().text_files, &stored.books, &|| stop.load(Ordering::Relaxed))
        .map_err(|error| match error {
            Unread::Provider(e) => Note::LoadFailed(linked_failure(&e), e.to_string()),
            Unread::Refused(e) => Note::LoadFailed(ReaderFailure::Damaged, e.to_string()),
            Unread::Stopped | Unread::Stream => {
                Note::LoadFailed(ReaderFailure::LinkedUnavailable, "reading interrupted".into())
            }
        })?;
    library
        .confirm_link(book, read)
        .map_err(|e| Note::LoadFailed(ReaderFailure::StateUnreadable, e.to_string()))?
        .ok_or_else(|| Note::LoadFailed(ReaderFailure::LinkedChanged, "linked book changed during open".into()))
}

/// The stamp of the file that `book`'s record says has no DRM, if the record
/// can say so: its metadata read looks for DRM as the opening does, and marks
/// the book rather than refusing it. `just_read`: the record comes from the
/// file a linked book is held on now.
fn drm_verified(book: &Book, just_read: bool) -> Option<Stamp> {
    let read = !book.metadata_pending && book.error.is_none() && book.metadata.version >= LibraryMetadata::VERSION;
    if book.format() != Some(BookFormat::Epub) || !read || book.drm_protected {
        return None;
    }
    if !source::is_linked(&book.path) {
        return Some(book.stamp.clone());
    }
    let file = source::file_stamp(&book.path).ok()?;
    // Providers list whole milliseconds, and 0 for a date they don't know.
    let ms = |stamp: &Stamp| (stamp.modified_secs, stamp.modified_nanos / 1_000_000);
    let listed = file.size == book.stamp.size && ms(&file) == ms(&book.stamp) && ms(&file) != (0, 0);
    (just_read || listed).then_some(file)
}

fn load(store: &Store, library: &Library, book: &Book, stop: &AtomicBool) -> Note {
    if book.format() == Some(BookFormat::Audio) {
        return Note::LoadFailed(ReaderFailure::Audiobook, "an audiobook has no pages".into());
    }
    let mut held = None;
    let mut verified = None;
    if source::is_linked(&book.path) {
        let dir = store.paths().cache.join("staging");
        let staging = Staging { dir: &dir, space: store.space(), limit: STAGING_LIMIT };
        let source = match source::hold(&book.path, &staging, stop) {
            Ok(source) => source,
            Err(e) => return Note::LoadFailed(linked_failure(&e), format!("{}: {e}", book.path.display())),
        };
        if book.metadata_pending || source.staged {
            match verify_link(store, library, book, stop) {
                Ok(read) => verified = Some(read),
                Err(failed) => return failed,
            }
        }
        held = Some(source);
    } else if !book.path.is_file() {
        return Note::LoadFailed(ReaderFailure::Missing, format!("{} isn't there", book.path.display()));
    }
    // Only an unreadable record is an error; one that doesn't parse is set
    // aside and the book opens fresh, as on the Kindle.
    match store.book_state_to_edit(&book.id) {
        Ok(saved) => Note::Loaded(Box::new(Loaded {
            drm_verified: drm_verified(verified.as_ref().unwrap_or(book), verified.is_some()),
            verified,
            saved: saved.unwrap_or_default(),
            seed: store.reading_speed(),
            source: held,
        })),
        Err(e) => Note::LoadFailed(ReaderFailure::StateUnreadable, format!("{e:#}")),
    }
}

/// [`Library::record_readaloud`] on a thread of its own, so a slow provider
/// keeps neither the book from opening nor the session from closing.
fn look_for_readaloud(library: Arc<Library>, book: Book, held: io::Result<source::Reader>) {
    let look = move || {
        let looked = held
            .map_err(|e| e.to_string())
            .and_then(|reader| library.record_readaloud(&book, reader).map_err(|e| e.to_string()));
        if let Err(e) = looked {
            log::warn!("looking for a readaloud in {}: {e}", book.path.display());
        }
    };
    if let Err(e) = std::thread::Builder::new().name("verso-mobile-readaloud".into()).spawn(look) {
        log::warn!("not looking for a readaloud: {e}");
    }
}

/// Highlights are saved: they go now, as the page went before them.
fn annotated(store: &Store, book_id: &str, trigger: Trigger) {
    store.sync().send(SyncJob::Annotated { book: book_id.to_owned() });
    store.sync().send(SyncJob::Flush { trigger, battery: None });
}

fn flush_annotations(
    store: &Store,
    book_id: &str,
    rx: mpsc::Receiver<Result<(), String>>,
    ack: Arc<FlushAck>,
    changed: bool,
) {
    match rx.recv() {
        Ok(Ok(())) => {
            if changed {
                annotated(store, book_id, Trigger::Sleep);
            }
            ack.annotations_written();
        }
        Ok(Err(e)) => log::error!("flushing annotations in the background: {e}"),
        Err(_) => log::error!("flushing annotations in the background: worker gone"),
    }
}

fn close(
    store: &Store,
    book_id: &str,
    writer: Option<Writer>,
    annotations: Option<Box<AnnotationWorker>>,
    annotations_changed: bool,
    hold: Option<OpenBook>,
) -> Note {
    let annotations_saved = annotations.is_none_or(|worker| {
        let ok = match worker.flush() {
            Ok(()) => true,
            Err(e) => {
                log::error!("closing annotations: {e:#}");
                false
            }
        };
        drop(worker);
        ok
    });
    if annotations_saved && annotations_changed {
        annotated(store, book_id, Trigger::Close);
    }
    let position_saved = writer.is_none_or(|writer| match writer.flush() {
        Ok(()) => true,
        Err(e) => {
            log::error!("closing the book: {e:#}");
            false
        }
    });
    // Home changed only with a place saved for this open, but reading it
    // again is one small file.
    if let Some(hold) = hold {
        let library = hold.library.clone();
        drop(hold);
        let _ = library.reload_home();
    }
    Note::Closed { saved: annotations_saved && position_saved }
}

impl ReaderSession {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn open(
        store: Store,
        settings: Arc<SavedSettings>,
        thread: Arc<BookThread>,
        hold: OpenBook,
        book: Book,
        screen: ReaderScreen,
        app_dark: bool,
        waker: Arc<dyn Waker>,
        dictionary: crate::dictionary::DictionarySlot,
        places: Arc<Places>,
        storyteller_sync: Arc<StorytellerSyncHub>,
    ) -> Result<Arc<Self>, MobileError> {
        let bridge = Arc::new(Bridge::new(waker, dirty::READER));
        let stop = Arc::new(AtomicBool::new(false));
        let jobs = {
            let library = hold.library.clone();
            let (store, book, bridge, stop) = (store.clone(), book.clone(), bridge.clone(), stop.clone());
            JobWorker::spawn("verso-mobile-reader", bridge.clone(), Note::WorkerGone, move |job| match job {
                Job::Load(turn) => {
                    // The session ended before its turn came.
                    if !turn.wait() {
                        return;
                    }
                    let note = load(&store, &library, &book, &stop);
                    // The file is held until the session has the note.
                    let look = matches!(note, Note::Loaded(_))
                        && source::is_linked(&book.path)
                        && epub::readaloud_outdated(&book);
                    let held = look.then(|| source::open(&book.path));
                    bridge.post_always(note);
                    if let Some(held) = held {
                        look_for_readaloud(library.clone(), book.clone(), held);
                    }
                }
                Job::Timeline(book) => bridge.post_always(Note::Timeline(narration::load(&store, &book, &stop))),
                Job::FlushAnnotations { rx, ack, changed } => flush_annotations(&store, &book.id, rx, ack, changed),
                Job::Handoff { request_id, ask, used, chapters } => {
                    let found = ask.look(&store, &book.id, used, || {
                        chapters.names();
                    });
                    bridge.post_always(Note::Handoff { request_id, found });
                }
                Job::Close { writer, annotations, annotations_changed, hold } => {
                    bridge.post_always(close(&store, &book.id, writer, annotations, annotations_changed, hold))
                }
            })
            .map_err(|e| MobileError::Io { message: format!("starting the reader's thread: {e}") })?
        };
        jobs.send(Job::Load(hold.claim.ticket()))?;
        let book_id = book.id.clone();
        let fixed = matches!(BookFormat::from_path(&book.path), Some(BookFormat::Pdf | BookFormat::Comic));
        let language = BookLanguage::new(book.metadata.language.clone(), book.metadata.title.clone());
        let lease = thread.lease();
        let session = Session {
            narration: Default::default(),
            lease,
            fixed,
            store,
            app_dark,
            applied: TextSettings::of(&settings.get(), app_dark),
            settings,
            thread,
            bridge: bridge.clone(),
            jobs,
            hold: Some(hold),
            drm_verified: None,
            stop,
            dictionary,
            dictionary_set: None,
            wikipedia_language: None,
            prepared_dictionary: None,
            phase: Phase::Loading,
            events: Vec::new(),
            writer: None,
            screen,
            opened: 0,
            laying_out: false,
            reopening: false,
            neighbours: true,
            metadata: Metadata::default(),
            toc: Arc::default(),
            chapters: Chapters::new(Arc::default()),
            page_map: PageMap::default(),
            contents_pending: false,
            annotations: Annotations::default(),
            adjusting: None,
            selection: SelectionState::default(),
            search: Default::default(),
            links: Default::default(),
            storyteller: Default::default(),
            storyteller_sync,
            images: Default::default(),
            pages: 0,
            columns: 1,
            layout_two_pages: false,
            flows: Vec::new(),
            starts: Vec::new(),
            text: None,
            pdf: None,
            saved_pdf: None,
            pdf_customized: false,
            fixed_state: super::fixed::FixedState::default(),
            continuous: super::continuous::ContinuousState::default(),
            reading_direction: None,
            hide_notes: None,
            hide_notes_default: false,
            skip_hidden: false,
            hidden_sections: Vec::new(),
            sections_pruned: false,
            hidden: Default::default(),
            stable_screen: None,
            numbering_pending: false,
            language,
            cache: Pages::with_max_bytes(0),
            revisions: Default::default(),
            next_revision: 0,
            target: (0, 0),
            target_share: 0,
            preview: Default::default(),
            next_preview: 0,
            anchor_held: None,
            pending_page: None,
            announced: None,
            anchor: Default::default(),
            anchor_progress: 0,
            stepping: false,
            forward: false,
            reread_start: false,
            jump: 0,
            next_jump: 0,
            jump_destination: None,
            pending_jump: None,
            shown: None,
            page_text_request: 0,
            page_text_sent: None,
            save_pending: false,
            status: ReadStatus::default(),
            speed: ReadingSpeed::default(),
            global_speed: ReadingSpeed::default(),
            unsaved_seed: false,
            sampler: Default::default(),
            stats: Default::default(),
            narrating: false,
            stats_turn: Turn::Jump,
            covered: false,
            background: false,
            unsettled: false,
            closed: false,
            flushes_at_close: Vec::new(),
            last_used: 0,
            handoff: Request::default(),
            offered: None,
            places: places.clone(),
            sync: Default::default(),
            book,
        };
        Ok(Arc::new(Self { book_id, bridge, state: Mutex::new(session), places, next_request: AtomicU64::new(0) }))
    }
}

impl Session {
    pub(super) fn note(&mut self, note: Note) {
        match note {
            Note::Loaded(loaded) if self.phase == Phase::Loading => self.open(*loaded),
            Note::LoadFailed(reason, detail) if self.phase == Phase::Loading => self.open_failed(reason, detail),
            // Closed before the state was read.
            Note::Loaded(_) | Note::LoadFailed(..) => {}
            Note::Timeline(timeline) => self.timeline_read(timeline),
            Note::Flushed { request_id, saved } => self.events.push(ReaderEvent::Flushed { request_id, saved }),
            Note::Handoff { request_id, found } => self.handoff_found(request_id, found),
            Note::Closed { saved } => self.closed(saved),
            // It died closing: its `Closed` never comes.
            Note::WorkerGone if self.phase == Phase::Ended => self.closed(false),
            Note::WorkerGone => self.lost(),
        }
    }

    /// Gives the book to the book thread, at its saved place.
    fn open(&mut self, Loaded { verified, saved, seed, source, drm_verified }: Loaded) {
        if let Some(book) = verified {
            self.language = BookLanguage::new(book.metadata.language.clone(), book.metadata.title.clone());
            self.book = book;
        }
        self.phase = Phase::Open;
        self.drm_verified = drm_verified;
        if let Some(hold) = &mut self.hold {
            hold.source = source;
        }
        // Continue reading takes the book with its first saved place.
        self.store.select_home_book(&self.book);
        let writer = self.hold.as_ref().expect("opening book").claim.writer(
            &self.store,
            &saved,
            self.bridge.shared_waker(dirty::POSITION_WRITER),
        );
        writer.stats_title(Title::of(&self.book));
        self.writer = Some(writer);
        // The phone has no KOReader sidecars, so open without the KOReader check.
        let annotations = self.bridge.shared_waker(dirty::ANNOTATIONS);
        self.annotations.service =
            Some(AnnotationWorker::new(self.store.clone(), self.book.clone(), annotations, None));
        self.status = ReadStatus::opened(&saved);
        let (seen, last_read) = (saved.sync_seen.clone(), saved.text_at());
        self.last_used = saved.last_opened;
        self.speed = ReadingSpeed::start(saved.reading_speed, seed);
        self.global_speed = seed.filter(ReadingSpeed::valid).unwrap_or_default();
        // Read again: a finished book opens at its beginning rather than the
        // saved place, and the first page presented starts the re-read.
        self.reread_start &= saved.finished;
        self.anchor_progress = if self.reread_start { 0 } else { saved.raw_progress() };
        self.anchor = if self.reread_start { Position::default() } else { saved.position };
        self.dictionary_set = saved.dictionary_set.clone();
        self.wikipedia_language = saved.wikipedia_language.clone();
        self.language.detected = saved.language;
        self.hide_notes = saved.hide_notes;
        self.hidden_sections = saved.hidden_sections;
        self.reading_direction = saved.reading_direction;
        let settings = self.settings.get();
        self.hide_notes_default = settings.hide_notes;
        self.skip_hidden = settings.skip_hidden;
        self.applied = TextSettings::of(&settings, self.app_dark);
        self.saved_pdf = saved.pdf.clone();
        if self.fixed {
            let customized = saved.pdf.as_ref().is_some_and(|p| p.customized);
            self.pdf_customized = customized;
            self.pdf = if customized {
                saved.pdf
            } else {
                Some(self.applied.fixed_view.to_pdf_view(saved.pdf.as_ref(), false))
            };
            if !self.reread_start
                && self.pdf.as_ref().is_some_and(|p| p.continuous)
                && let Some(offset) = saved.fixed_offset.filter(|o| o.valid())
            {
                self.fixed_state.restore_saved_offset(offset);
            }
        } else {
            self.pdf_customized = false;
            self.pdf = saved.pdf;
        }
        self.send_open();
        self.open_narration(saved.audio);
        self.opened = self.cache.generation;
        self.start_sync(seen, last_read);
    }

    /// Opens the book at the anchor, for the first time or at a new size.
    pub(super) fn send_open(&mut self) {
        self.begin_layout();
        let dpi = self.thread.dpi() as f32;
        let margin = (7.0 * dpi / 25.4).round() as u32;
        let typography = self.applied.typography.clone();
        let page = self.effective_page_layout();
        self.layout_two_pages = page.two_pages;
        self.send(Command::Open {
            storyteller: self.book.storyteller.is_some(),
            readaloud: self.narration.attached().cloned(),
            generation: self.cache.generation,
            path: self.book.path.clone(),
            language: self.language.resolve(),
            layout: Layout {
                width: self.screen.width,
                height: self.screen.height,
                margins: [margin; 4],
                font_size: typography.font_px(dpi) as u32,
                shaping: self.language.shaping(TextShaping::default()),
                rtl: self.book_rtl(),
                hanging_punctuation: true,
            },
            typography,
            page,
            colors: theme_colors(self.applied.theme),
            position: self.anchor.clone(),
            preferred_position: None,
            position_layout: None,
            progress: self.anchor_progress,
            pdf: self.pdf.clone(),
            drm_verified: self.drm_verified.clone(),
        });
    }

    /// The book can't be shown: says why and ends the session.
    pub(super) fn open_failed(&mut self, reason: ReaderFailure, detail: String) {
        log::warn!("not opening {}: {detail}", self.book.id);
        self.events.push(ReaderEvent::OpenFailed { reason, detail });
        self.end(verso_core::stats::tracker::Moment::now());
    }
}

/// Wakes the dispatcher for something the session reads in `receive`.
pub(super) fn bridge_waker(bridge: &Arc<Bridge<Note>>) -> device::Waker {
    let bridge = bridge.clone();
    device::Waker::new(move || bridge.wake())
}
