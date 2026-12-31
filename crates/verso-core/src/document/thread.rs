//! The only thread that touches crengine and the open PDF's MuPDF context
//! (`Book`). Results carry a book/layout generation.
//!
//! Font discovery and registration wait for `Command::Start` (sent after
//! the first frame) or an earlier request such as `Command::Open`.
//! Rendered pages reuse buffers from a bounded `PixelPool`
//! (at most 4 buffers within the device's page budget) and closing a book drops
//! pooled buffers and asks the allocator to return free pages to the OS. Before any
//! book open, `prelayout.before_open` (the app's `BackgroundLayout`) kills any
//! idle pre-layout child and reloads crengine's cache index if a run started
//! laying out a book. An open
//! or relayout sends `Reply::Opened` and the first page. `Opened` carries the
//! publisher's page map, empty when the book has none: Verso never builds a
//! synthetic one (on a huge book it takes minutes on the Kindle). Contents
//! whose pages take longer than `CONTENTS_BEFORE_PAGE` to work out (a huge
//! book's take seconds on the Kindle) are left out of `Opened`
//! (`contents_pending`) and follow the first page in slices as
//! `Reply::Contents`, then the open's text map. The text map's offsets
//! also feed generated page labels (`StablePages`): a division on offsets
//! the reader already has, so no label work happens per layout, and
//! search hits carry their offset only once offsets are collected —
//! search never starts the offset walk. Search and
//! annotation resolution run in bounded slices so user turns stay responsive. Checked annotations survive a
//! relayout (crengine keeps them as DOM positions): pages keep painting them,
//! and resolving the same records again only finds their new pages.
//! `Command::Hide` leaves one record (the highlight being adjusted) off pages
//! rendered after it, under a fresh annotation revision so the reader can
//! tell pages cached with the old paint apart.
//! Text previews (`Command::Layout` with `preview`) use crengine's partial
//! layout where the book allows it; the next full layout ends it, and any other
//! command for that layout gets that full layout first. A prefetched page
//! yields to a turn queued behind it (dropped; the reader asks again) and
//! to a `Close`, `Layout`, `Contrast`, `Hinting`, `Hide`, `Position` or `Panel` (a
//! long-press's panel query) waiting behind the prefetches, and to what
//! answers about the shown page: `Select`, `Link`, `Image`, `Opening`, a
//! readaloud's timeline and `PageCues`, and the start of a `Search` (see
//! `schedule`). A `Position` drops the prefetches it overtook; the others
//! leave them queued.
//!
//! This file holds `Worker`, `Command`, `Reply` and the command loop
//! (`EngineLoop`, with `schedule` picking what runs next);
//! `pool.rs` the page buffer pool, `paint.rs` pages, highlight bands and
//! requests, `render.rs` the open book and page drawing, and
//! `placement.rs` checking saved annotations.
mod paint;
mod placement;
mod pool;
mod render;

// Empty types keep a common construction API when workspace builds unify
// features. A reader with audio disabled stores nothing for these fields.
#[cfg(feature = "audio")]
pub type Readaloud = Option<Arc<crate::audio::smil::SmilTimeline>>;
#[cfg(feature = "audio")]
/// None on a page drawn before the book had its timeline (`Command::PageCues`
/// gives them), or in a book without one.
pub type CueRects = Option<Vec<super::readaloud::ReadaloudCueGeometry>>;
#[cfg(not(feature = "audio"))]
#[derive(Default)]
pub struct Readaloud;
#[cfg(not(feature = "audio"))]
#[derive(Clone, Debug, Default)]
pub struct CueRects;
#[cfg(feature = "audio")]
pub type StorytellerLocator = Option<crate::storyteller::sync::ReadiumLocator>;
#[cfg(not(feature = "audio"))]
#[derive(Clone, Debug, Default)]
pub struct StorytellerLocator;

use super::background::{self, BackgroundLayout, Job};
use super::pdf::{self, PdfDocument, PdfView};
use super::{
    CreDocument, CreEngine, Document, FontFace, Layout, Link, Metadata, Opening, PageMap, PageText, Paths, Position,
    Refused, SearchBatch, SearchStatus, Selection, SelectionQuery, ThemeColors, TocEntry, ViewerImage,
};
use crate::annotations::mark::{Color as MarkColor, Style};
use crate::annotations::{Annotation, Kind};
use crate::device::Waker;
use crate::document::TextLine;
use crate::document::typography::{FontHinting, TextShaping, Typography};
use crate::geom::{Point, Rect};
use crate::gfx::ColorMode;
use crate::gfx::highlight_gray;
use crate::library::format::BookFormat;
use crate::library::{Stamp, source};
use crate::lock::MutexExt;
use crate::page_layout::PageLayout;
use anyhow::Result;
pub use paint::{
    ImageRequest, LinkRequest, LocateRequest, LocatedPage, MarkLook, OpeningRequest, Page, PageTextRequest,
    PageWordsRequest, Paint, PanelRequest, Resolved, SearchRequest, SelectionRequest, SharedFonts,
};
use placement::{Painted, resolve_pdf, restyle, same_checks};
pub(in crate::document) use placement::{holds, place};
pub use pool::PixelBuf;
use pool::{PixelPool, pixel_bytes};
pub(in crate::document) use render::image_reply;
use render::{Book, render};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Engine time per search step before the queue is checked again.
const SEARCH_SLICE: Duration = Duration::from_millis(60);
/// How long the contents' pages may hold the first page of an open or
/// relayout; the rest are worked out after it, in `CONTENTS_SLICE`s.
const CONTENTS_BEFORE_PAGE: Duration = Duration::from_millis(200);
const CONTENTS_SLICE: Duration = Duration::from_millis(30);
/// About how many characters of a page's opening words a page bookmark keeps.
pub const OPENING_CHARS: usize = 80;
/// Maximum characters extracted per page for screen readers.
pub const PAGE_TEXT_CHARS: usize = 16_384;
/// Hitless progress replies are sent at most this often.
const SEARCH_PROGRESS: Duration = Duration::from_millis(300);
/// In `Command::Page`, the last part of the page, whatever its part count.
pub const LAST_PART: usize = usize::MAX;

/// Contents whose pages are still being worked out after the first page.
struct ContentsTask {
    started: Instant,
    generation: u64,
    /// The open's text map waits for the contents' positions.
    text_map: bool,
}
struct Resolution {
    started: Instant,
    generation: u64,
    revision: u64,
    records: Vec<Annotation>,
    fingerprint: String,
    next: usize,
    found: Vec<Resolved>,
    /// A preview's page bookmarks that resolved, with their opening words.
    openings: Vec<(usize, Opening)>,
    preview: bool,
    /// The records are the ones the last full check accepted in this open
    /// book: their kept ranges are only located again.
    reuse: bool,
}
pub enum Command {
    /// Locate a clip, or find the clip at a page or selection XPointer.
    #[cfg(feature = "audio")]
    Narration {
        generation: u64,
        request_id: u64,
        cue: Option<usize>,
        /// How far the clip has played, up to `readaloud::WHOLE`: a sentence
        /// over several pages is at the one reached by then. None is its start.
        progress: Option<u32>,
        position: Position,
    },
    /// Resolves a remote Storyteller Readium locator onto the open EPUB.
    #[cfg(feature = "audio")]
    ResolveStorytellerLocator {
        generation: u64,
        request_id: u64,
        locator: crate::storyteller::sync::ReadiumLocator,
    },
    /// Checks saved annotations against the current layout. A bookmark on a
    /// page without text holds only while the book's content `fingerprint`
    /// matches the one it was saved with.
    Resolve {
        generation: u64,
        revision: u64,
        records: Vec<Annotation>,
        fingerprint: String,
        preview: bool,
    },
    /// Hides one highlight record from painted pages (while adjusting its
    /// range), or clears the hide when `id` is None; pages rendered afterwards
    /// carry `revision`, or keep the current one when None (a check is
    /// running: its end sets the revision).
    Hide {
        id: Option<String>,
        revision: Option<u64>,
    },
    /// A page's opening words for a new page bookmark; replies with `Reply::Opening`.
    Opening(OpeningRequest),
    /// A page's extractable text for screen readers; replies with `Reply::PageText`.
    PageText(PageTextRequest),
    /// A page's selectable words matching `SelectionQuery::PageWord` indices.
    PageWords(PageWordsRequest),
    Select {
        request: SelectionRequest,
        query: SelectionQuery,
    },
    /// Where a tapped link leads; replies with `Reply::Link`.
    Link(LinkRequest),
    /// Decodes an image for the viewer; replies with `Reply::Image`.
    Image(ImageRequest),
    /// Where a long-press on a comic page zooms (its panel, else its Grid
    /// quarter); replies with `Reply::Panel`.
    Panel(PanelRequest),
    /// The page holding `position`, else the one `percent` (0–1) of the
    /// book falls on; replies with `Reply::Located`.
    Locate {
        request: LocateRequest,
        position: Option<Position>,
        percent: Option<f64>,
    },
    /// Replaces any running search. Steps interleave with other commands.
    Search {
        request: SearchRequest,
        query: String,
    },
    CancelSearch,
    /// Gives the open book its narration, read after it opened. Its pages drawn
    /// from now on carry `Page::cue_rects`; the book at another `path` is left
    /// alone.
    #[cfg(feature = "audio")]
    AttachReadaloud {
        path: PathBuf,
        timeline: Arc<crate::audio::smil::SmilTimeline>,
    },
    /// What a page drawn before the timeline came would carry as its
    /// `cue_rects`, without drawing it again; replies with `Reply::PageCues`.
    #[cfg(feature = "audio")]
    PageCues {
        generation: u64,
        number: usize,
    },
    Open {
        readaloud: Readaloud,
        storyteller: bool,
        generation: u64,
        path: PathBuf,
        /// The library's language for the book, for hyphenation when the
        /// book declares none.
        language: String,
        layout: Layout,
        typography: Typography,
        page: PageLayout,
        /// Theme colours on a color screen; None keeps the default.
        colors: Option<ThemeColors>,
        position: Position,
        /// Prefer this text location after reflow. Keep the original page
        /// for fallback and for reusing its progress without counting text.
        preferred_position: Option<Position>,
        /// As in `Layout`, for a PDF's `preferred_position`.
        position_layout: Option<pdf::PartsLayout>,
        /// The progress saved with `position`.
        progress: u32,
        /// How a PDF is shown (the defaults when None); ignored for books.
        pdf: Option<PdfView>,
        /// The `source::file_stamp` of the EPUB when it was found free of DRM.
        /// While the file still has it, it isn't checked again. None checks.
        drm_verified: Option<Stamp>,
    },
    /// Lays the book out again at `position` (its current place when
    /// empty) and replies with `Reply::Opened` and `Reply::Page`.
    Layout {
        generation: u64,
        typography: Typography,
        page: PageLayout,
        /// Theme colours on a color screen; None keeps the default.
        colors: Option<ThemeColors>,
        position: Position,
        /// The screen and page layout a PDF `position` was named in, when
        /// pages may have other parts now: the part showing the same place
        /// opens. None takes the part's number as it is.
        position_layout: Option<pdf::PartsLayout>,
        /// A PDF's new view, crop or contrast; ignored for books.
        pdf: Option<PdfView>,
        /// Trying text settings: where the book allows partial layout, lays
        /// out only the section shown, anchored at `position`, and replies
        /// with `Reply::Preview` alone. The next `preview: false` layout (or
        /// any other command for this layout) ends it with one full layout.
        preview: bool,
        /// Updated effective shaping (e.g. `Full` after language detection).
        shaping: Option<TextShaping>,
        /// Updated resolved book language for fallback font selection.
        language: Option<String>,
        /// Updated book direction (`Layout::rtl`), for the two-page
        /// decision; `None` keeps the open book's.
        rtl: Option<bool>,
    },
    Page {
        generation: u64,
        number: usize,
        /// The part of a PDF page (0 for books); `LAST_PART` for its last.
        part: usize,
        dark: bool,
        /// A neighbour drawn ahead of a turn. It yields to a turn queued
        /// behind it (dropped, with `Reply::PrefetchDropped`) and to the
        /// commands `schedule` lets go first (a `Position` drops it).
        prefetch: bool,
    },
    /// Renders one viewport-sized region of a fixed-page book at `view`,
    /// `zoom_percent` and fractional pan `(0..=1, 0..=1)` without changing
    /// layout generation. Later `Page` commands draw at this view too, so the
    /// reader drops pages that arrive before this command's reply when it
    /// changes the view.
    FixedRegion {
        generation: u64,
        request_id: u64,
        page: usize,
        view: pdf::View,
        zoom_percent: u16,
        pan_x: f32,
        pan_y: f32,
        dark: bool,
    },
    /// Draws an area larger than the screen for Continuous fixed pages, around
    /// `leading` and fractional `(pan_x, pan_y)` and ahead in the direction of
    /// `travel` (`pdf::ContinuousArea`). The reader sends one at
    /// a time, so at most two area buffers of up to `max_bytes` exist: one
    /// here, one it holds. `ContinuousFailed` answers when it can't be drawn.
    FixedContinuous {
        generation: u64,
        request_id: u64,
        leading: usize,
        view: pdf::View,
        zoom_percent: u16,
        pan_x: f32,
        pan_y: f32,
        travel: (f32, f32),
        gap_px: f32,
        max_bytes: usize,
        dark: bool,
    },
    /// Memory is short: frees the area and page buffers not in use.
    Trim,
    /// Whether page buffers are kept for the next page drawn. `false` also
    /// frees the ones kept now, and lasts until `true`, also for other books.
    KeepSpares(bool),
    /// Draws the following pages at this `Typography::contrast`, in the
    /// same layout and generation.
    Contrast(i32),
    /// Draws the following pages in this hinting, and opens books in it. Like
    /// `Contrast`: the layout stays, so the reader draws its pages again.
    Hinting(FontHinting),
    /// Replies with `Jumped` carrying `jump`, whatever page holds the position.
    Position {
        generation: u64,
        position: Position,
        jump: u64,
    },
    /// Replies with `Jumped` carrying `jump` on the first screen page whose
    /// text offset is at least `offset` (reflowable books).
    Offset {
        generation: u64,
        offset: u64,
        jump: u64,
    },
    Close,
    /// Lays out the books likely to be opened next in a background process
    /// at these settings. Closes the open book first; a
    /// run at other settings is replaced. Send only while no reader is open.
    Prelayout {
        layout: Layout,
        typography: Typography,
        page: PageLayout,
    },
    /// Stops a background layout at once (sleep).
    StopPrelayout,
    /// From the thread reading a background layout's reports.
    PrelayoutEvent(background::Event),
    /// Updates the screen density and page buffer budget before a session opens.
    Configure {
        dpi: u32,
        page_budget: usize,
    },
    /// Loads fonts and hyphenation, once the first frame is on screen. A
    /// command sent before it, such as opening a book at once, loads them first.
    Start,
    Shutdown,
}
pub enum Reply {
    #[cfg(feature = "audio")]
    Narration {
        generation: u64,
        request_id: u64,
        cue: Option<usize>,
        page: Option<usize>,
    },
    #[cfg(feature = "audio")]
    PageCues {
        generation: u64,
        number: usize,
        cue_rects: Vec<super::readaloud::ReadaloudCueGeometry>,
    },
    #[cfg(feature = "audio")]
    StorytellerResolved {
        generation: u64,
        request_id: u64,
        resolved: Option<crate::storyteller::sync::ResolvedLocator>,
    },
    Resolved {
        generation: u64,
        revision: u64,
        entries: Vec<Resolved>,
        /// The page bookmarks that took their opening words (by index into
        /// the records): a preview's that resolved, or saved ones that
        /// awaited them (`Annotation::awaits_opening`).
        openings: Vec<(usize, Opening)>,
        preview: bool,
        /// The `Page::annotation_revision` of pages painted with these
        /// records: the revision of the resolution that last checked them.
        /// Resolving the same records again (after a relayout) only locates
        /// them, so pages painted since that check stay current.
        painted: u64,
    },
    Selection {
        request: SelectionRequest,
        result: Result<Option<Selection>, String>,
    },
    Link {
        request: LinkRequest,
        result: Result<Option<Link>, String>,
    },
    Image {
        request: ImageRequest,
        result: Result<ViewerImage, String>,
    },
    /// Where a long-press zooms: the panel under it, the Grid quarter on a
    /// page without panels, or None when it was off the page.
    Panel {
        request: PanelRequest,
        zoom: Option<pdf::Zoom>,
    },
    Opening {
        request: OpeningRequest,
        result: Result<Opening, String>,
    },
    PageText {
        request: PageTextRequest,
        result: Result<PageText, String>,
    },
    PageWords {
        request: PageWordsRequest,
        result: Result<Vec<String>, String>,
    },
    /// None when the position isn't in the book and there was no percentage.
    Located {
        request: LocateRequest,
        found: Option<LocatedPage>,
    },
    Fonts(Vec<FontFace>),
    Opened {
        generation: u64,
        metadata: Metadata,
        toc: Arc<[TocEntry]>,
        /// The publisher's; empty when the book has none.
        page_map: PageMap,
        pages: usize,
        /// Book pages each of `pages` shows side by side: 2 when this layout
        /// has two pages per screen, else 1.
        columns: u32,
        current: usize,
        /// The part of `current` shown first (0 for books).
        part: usize,
        /// Opening: the saved position isn't in the book, so it opened at
        /// the start. Always false after a relayout.
        lost: bool,
        /// A PDF's view, with its crop computed if it had none; None for books.
        pdf: Option<PdfView>,
        /// `toc` is empty because its pages take long (a huge book):
        /// `Reply::Contents` brings them after the first page.
        contents_pending: bool,
        /// Each page's flow in this layout (`PageList::flows`); empty
        /// when every page is main text.
        flows: Vec<u16>,
        /// Where each page starts (`PageList::starts`); empty for a PDF.
        starts: Vec<u16>,
    },
    /// The contents an `Opened` with `contents_pending` left out, once their
    /// pages are worked out (empty if that failed).
    Contents {
        generation: u64,
        toc: Arc<[TocEntry]>,
    },
    /// Sent once per open, after the first page: the book's text length and
    /// the text offsets of chapter starts, by position.
    TextMap {
        generation: u64,
        map: Arc<crate::reader::TextMap>,
    },
    Page(Arc<Page>),
    /// One viewport-sized region drawn in answer to `Command::FixedRegion`.
    FixedRegion {
        generation: u64,
        request_id: u64,
        page: usize,
        frame: pdf::FixedFrame,
        pixels: pool::PixelBuf,
    },
    /// One Continuous area drawn in answer to `Command::FixedContinuous`.
    FixedContinuous {
        generation: u64,
        request_id: u64,
        continuous: pdf::ContinuousFrame,
        pixels: pool::PixelBuf,
    },
    /// That area couldn't be drawn at all.
    ContinuousFailed {
        generation: u64,
        request_id: u64,
        page: usize,
        message: String,
    },
    /// The page at the anchor in a partial layout (`Command::Layout` with
    /// `preview`): its number, position and progress belong to no full
    /// layout, so it doesn't move the reader.
    Preview(Arc<Page>),
    PageFailed {
        generation: u64,
        number: usize,
        /// As asked for (`LAST_PART` stays one), so only that request is released.
        part: usize,
        message: String,
    },
    /// A prefetch dropped for a turn or a `Position` queued behind it: not
    /// drawn, so the reader can ask for it again.
    PrefetchDropped {
        generation: u64,
        number: usize,
        part: usize,
    },
    Jumped {
        jump: u64,
        page: Arc<Page>,
    },
    Search {
        request: SearchRequest,
        result: Result<SearchBatch, String>,
    },
    Error {
        generation: u64,
        message: String,
        /// The book itself can't be opened, for an app that words it.
        refused: Option<Refused>,
        /// The `Command::Position` jump that failed, when the error came
        /// from one; other commands' errors carry None.
        jump: Option<u64>,
    },
}
pub struct Worker {
    waker: Waker,
    tx: mpsc::Sender<Command>,
    rx: RefCell<mpsc::Receiver<Reply>>,
    join: Option<JoinHandle<()>>,
    fonts: RefCell<Vec<FontFace>>,
    shared_fonts: SharedFonts,
    dark: Arc<AtomicBool>,
    /// The book thread ended: `drain` found its reply channel closed.
    gone: Cell<bool>,
}
impl Worker {
    /// `setup` gives the engine's folders and the app's background layout;
    /// it runs on the book thread, once that thread is asked for something.
    pub fn new(
        setup: impl FnOnce() -> (Paths, Box<dyn BackgroundLayout>) + Send + 'static,
        dpi: u32,
        color: ColorMode,
        page_budget: usize,
        waker: Waker,
    ) -> Self {
        Self::spawn(setup, dpi, color, page_budget, waker, None)
    }
    /// A book thread on an engine already started (crengine is one per process).
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_engine(
        engine: CreEngine,
        setup: impl FnOnce() -> (Paths, Box<dyn BackgroundLayout>) + Send + 'static,
        dpi: u32,
        color: ColorMode,
        page_budget: usize,
        waker: Waker,
    ) -> Self {
        Self::spawn(setup, dpi, color, page_budget, waker, Some(engine))
    }
    fn spawn(
        setup: impl FnOnce() -> (Paths, Box<dyn BackgroundLayout>) + Send + 'static,
        dpi: u32,
        color: ColorMode,
        page_budget: usize,
        waker: Waker,
        engine: Option<CreEngine>,
    ) -> Self {
        let (tx, commands) = mpsc::channel();
        let (results, rx) = mpsc::channel();
        let out = Replies { results: Some(results), waker: waker.clone() };
        // For the background layout's report reader.
        let own = tx.clone();
        let dark = Arc::new(AtomicBool::new(false));
        let worker_dark = dark.clone();
        let shared_fonts: SharedFonts = Arc::new(Mutex::new(None));
        let worker_fonts = shared_fonts.clone();
        let join = std::thread::Builder::new()
            .name("verso-book".into())
            .spawn(move || {
                // Registering the fonts takes 0.5–0.8 s on the Kindle; waiting
                // for the first frame keeps it from competing with drawing it.
                let first = match commands.recv() {
                    Ok(Command::Start) => None,
                    Ok(Command::Shutdown) | Err(_) => return,
                    Ok(command) => Some(command),
                };
                let (paths, prelayout) = setup();
                let engine = engine.map_or_else(|| CreEngine::new(paths, dpi), Ok);
                let engine = match engine {
                    Ok(e) => e,
                    Err(e) => {
                        *worker_fonts.lock_unpoisoned() = Some(Vec::new());
                        out.send(Reply::Error {
                            generation: 0,
                            message: format!("Book engine: {e:#}"),
                            refused: None,
                            jump: None,
                        });
                        return;
                    }
                };
                let fonts = engine.fonts().to_vec();
                *worker_fonts.lock_unpoisoned() = Some(fonts.clone());
                out.send(Reply::Fonts(fonts));
                EngineLoop {
                    font_hash: engine.font_hash(),
                    engine,
                    prelayout,
                    commands,
                    own,
                    out,
                    dark: worker_dark,
                    dpi,
                    color,
                    page_budget,
                    doc: None,
                    pool: None,
                    spares: true,
                    area_pool: None,
                    open_book: None,
                    fallback_language: String::new(),
                    generation: 0,
                    dimensions: (0, 0),
                    pending: first.into_iter().collect(),
                    partial: None,
                    resolution: None,
                    annotations: Painted::default(),
                    annotation_revision: 0,
                    hidden_annotation: None,
                    checked_fingerprint: String::new(),
                    search: None,
                    contents: Arc::default(),
                    contents_task: None,
                    text_map_owed: false,
                    #[cfg(feature = "audio")]
                    storyteller: None,
                }
                .run();
            })
            .expect("start book thread");
        Self {
            waker,
            tx,
            rx: RefCell::new(rx),
            join: Some(join),
            fonts: RefCell::new(Vec::new()),
            shared_fonts,
            dark,
            gone: Cell::new(false),
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn stub() -> Self {
        Self::recording_stub().0
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn recording_stub() -> (Self, mpsc::Receiver<Command>) {
        let (tx, commands) = mpsc::channel();
        let (_, rx) = mpsc::channel();
        (
            Self {
                waker: Waker::new(|| {}),
                tx,
                rx: RefCell::new(rx),
                join: None,
                fonts: RefCell::new(Vec::new()),
                shared_fonts: Arc::new(Mutex::new(Some(Vec::new()))),
                dark: Arc::new(AtomicBool::new(false)),
                gone: Cell::new(false),
            },
            commands,
        )
    }
    pub fn shared_fonts(&self) -> SharedFonts {
        self.shared_fonts.clone()
    }
    pub fn set_dark(&self, dark: bool) {
        self.dark.store(dark, Ordering::Release);
    }
    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }
    /// Lets the book thread load fonts; see [`Command::Start`].
    pub fn start(&self) {
        self.send(Command::Start);
    }
    pub fn send(&self, c: Command) {
        if self.tx.send(c).is_err() {
            log::error!("book thread stopped");
        }
    }
    pub fn fonts(&self) -> Vec<FontFace> {
        let drained = self.fonts.borrow();
        if !drained.is_empty() {
            return drained.clone();
        }
        self.shared_fonts.lock_unpoisoned().clone().unwrap_or_default()
    }
    pub fn drain(&self) -> Vec<Reply> {
        let mut replies = Vec::new();
        let rx = self.rx.borrow_mut();
        loop {
            match rx.try_recv() {
                Ok(reply) => replies.push(reply),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.gone.set(true);
                    break;
                }
            }
        }
        for reply in &replies {
            if let Reply::Fonts(fonts) = reply {
                *self.fonts.borrow_mut() = fonts.clone();
            }
        }
        replies
    }
    /// The book thread ended, as the last `drain` found it: the engine didn't
    /// start, or the thread panicked in an app that unwinds. Its end wakes the app.
    pub fn is_gone(&self) -> bool {
        self.gone.get()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
/// Where the book thread sends replies; each wakes the UI.
struct Replies {
    /// None only while dropping.
    results: Option<mpsc::Sender<Reply>>,
    waker: Waker,
}
impl Replies {
    fn send(&self, reply: Reply) {
        if let Some(results) = &self.results {
            let _ = results.send(reply);
        }
        self.waker.wake();
    }
}
impl Drop for Replies {
    /// The thread ends: the app wakes to a closed channel (`Worker::is_gone`).
    fn drop(&mut self) {
        self.results = None;
        self.waker.wake();
    }
}
/// The text settings of the last preview while partial layout is on.
struct Partial {
    typography: Typography,
    page: PageLayout,
    colors: Option<ThemeColors>,
}
/// A running search.
struct SearchTask {
    request: SearchRequest,
    /// When the last reply went out.
    sent: Instant,
    started: Instant,
    hits: usize,
}
/// The book thread after startup: the open book and the commands' state.
struct EngineLoop {
    engine: CreEngine,
    font_hash: u32,
    prelayout: Box<dyn BackgroundLayout>,
    commands: mpsc::Receiver<Command>,
    /// For the background layout's report reader.
    own: mpsc::Sender<Command>,
    out: Replies,
    dark: Arc<AtomicBool>,
    dpi: u32,
    color: ColorMode,
    /// Maximum pixel bytes the page buffer pool keeps (the app's device value).
    page_budget: usize,
    doc: Option<Book>,
    pool: Option<Arc<PixelPool>>,
    /// `Command::KeepSpares`.
    spares: bool,
    /// Buffers of `pdf::area_bytes` for Continuous pages, made on first use.
    area_pool: Option<(usize, Arc<PixelPool>)>,
    /// The open book's file, page size and the language it was opened with
    /// (crengine's main language until it is opened again), for the
    /// pre-layout record.
    open_book: Option<(PathBuf, Layout, String)>,
    /// The language the open book's fallback faces were chosen for: reading
    /// the book's own metadata again on every layout (each preview step)
    /// costs its title, authors and embedded fonts.
    fallback_language: String,
    generation: u64,
    dimensions: (u32, u32),
    /// Commands taken from the queue ahead of their turn.
    pending: VecDeque<Command>,
    partial: Option<Partial>,
    resolution: Option<Resolution>,
    /// The records the last full check accepted, painted on pages as
    /// `annotation_revision`. A relayout keeps them: crengine's kept ranges
    /// are DOM positions, valid in any layout.
    annotations: Painted,
    annotation_revision: u64,
    /// A highlight id left out of painted pages while its range is being
    /// adjusted; kept beside `annotations` so resolutions don't forget it.
    hidden_annotation: Option<String>,
    checked_fingerprint: String,
    search: Option<SearchTask>,
    /// The open book's contents: a PDF's page numbers don't change with its
    /// view, so its relayouts reuse them. Shared with the replies.
    contents: Arc<[TocEntry]>,
    contents_task: Option<ContentsTask>,
    /// A layout overtook the open's contents task: its text map is still owed.
    text_map_owed: bool,
    /// Cached EPUB spine map for Storyteller Readium locator conversion.
    #[cfg(feature = "audio")]
    storyteller: Option<render::Storyteller>,
}
impl EngineLoop {
    fn run(mut self) {
        while let Some(command) = self.next_command() {
            let dark = self.dark.load(Ordering::Acquire);
            let mut dropped = Vec::new();
            let scheduled = schedule(
                command,
                &self.commands,
                &mut self.pending,
                dark,
                self.generation,
                self.partial.as_ref(),
                &mut dropped,
            );
            for (generation, number, part) in dropped {
                self.out.send(Reply::PrefetchDropped { generation, number, part });
            }
            let Some(command) = scheduled else { continue };
            if matches!(command, Command::Shutdown) {
                break;
            }
            if matches!(
                command,
                Command::Open { .. } | Command::Layout { .. } | Command::Close | Command::Prelayout { .. }
            ) {
                self.search = None;
                self.resolution = None;
                let task = self.contents_task.take();
                self.text_map_owed |= task.is_some_and(|t| t.text_map);
                if !matches!(command, Command::Layout { .. }) {
                    self.text_map_owed = false;
                    // The book closes: its partial layout was never saved,
                    // and a PDF relayout must not reuse its contents.
                    self.partial = None;
                    self.contents = Arc::default();
                    self.annotations = Painted::default();
                    self.annotation_revision = 0;
                    self.checked_fingerprint.clear();
                }
            }
            let jump = match &command {
                Command::Position { jump, .. } | Command::Offset { jump, .. } => Some(*jump),
                _ => None,
            };
            if let Err(e) = self.handle(command) {
                let refused = Refused::of(&e);
                self.out.send(Reply::Error { generation: self.generation, message: format!("{e:#}"), refused, jump });
            }
        }
        self.close_pools();
        self.prelayout.shutdown();
    }
    /// The next command (from `pending`, then the channel), or None once the
    /// channel closed. A running annotation check or search steps only while
    /// no command waits.
    fn next_command(&mut self) -> Option<Command> {
        loop {
            if let Some(command) = self.pending.pop_front() {
                return Some(command);
            }
            if self.search.is_none() && self.resolution.is_none() && self.contents_task.is_none() {
                return self.commands.recv().ok();
            }
            match self.commands.try_recv() {
                Ok(command) => return Some(command),
                Err(mpsc::TryRecvError::Disconnected) => return None,
                Err(mpsc::TryRecvError::Empty) => {
                    if !self.step_resolution() && !self.step_contents() {
                        self.step_search();
                    }
                }
            }
        }
    }
    /// Works out contents pages for `CONTENTS_SLICE`; replies with them
    /// (then the open's text map) once all are known. False when there are
    /// none to work out.
    fn step_contents(&mut self) -> bool {
        let (Some(task), Some(d)) = (&self.contents_task, self.doc.as_mut()) else { return false };
        let generation = task.generation;
        let toc: Arc<[TocEntry]> = match d.doc().resolve_toc(false, CONTENTS_SLICE).and_then(|done| match done {
            true => d.doc().toc().map(Some),
            false => Ok(None),
        }) {
            Ok(None) => return true,
            Ok(Some(toc)) => Arc::from(toc),
            Err(e) => {
                log::warn!("contents: {e:#}");
                Arc::default()
            }
        };
        let task = self.contents_task.take().expect("stepped above");
        log::info!("contents after the first page: {:?} ({} entries)", task.started.elapsed(), toc.len());
        self.contents = Arc::clone(&toc);
        self.out.send(Reply::Contents { generation, toc });
        if task.text_map {
            send_text_map(d, &self.out, generation, &self.contents, self.annotations.records());
        }
        true
    }
    /// Checks annotations for about 12 ms; replies once all are checked.
    /// False when there is no check to step in a crengine book.
    fn step_resolution(&mut self) -> bool {
        let (Some(task), Some(d)) = (&mut self.resolution, self.doc.as_mut().and_then(Book::cre)) else {
            return false;
        };
        let started = Instant::now();
        while task.reuse && task.next < task.records.len() && started.elapsed() < Duration::from_millis(12) {
            match d.annotation_kept(task.next) {
                Some((index, page, last, offset)) => {
                    task.next += 1;
                    task.found.push(Resolved { index, page: Some(page), last, offset });
                }
                None => task.next = task.records.len(),
            }
        }
        while !task.reuse && task.next < task.records.len() && started.elapsed() < Duration::from_millis(12) {
            let i = task.next;
            task.next += 1;
            // No place in the text to check or mark.
            if task.records[i].is_audio() {
                task.found.push(Resolved { index: i, page: None, last: 0, offset: None });
                continue;
            }
            // A bulk-imported page bookmark takes its opening words now and
            // is then checked like any other.
            if !task.preview && task.records[i].awaits_opening() {
                match place(d, &mut task.records[i], &task.fingerprint) {
                    Some(o) => {
                        task.openings.push((i, o));
                    }
                    None => {
                        task.found.push(Resolved { index: i, page: None, last: 0, offset: None });
                        continue;
                    }
                }
            }
            let a = &task.records[i];
            // An imported page bookmark has only its position: it resolves
            // when the position is in this book, and takes its opening words
            // from there.
            if task.preview && a.kind == Kind::Bookmark {
                let opening = d.opening_at(&a.range.start, OPENING_CHARS).ok();
                let page =
                    opening.as_ref().and_then(|_| d.go_to_position(&a.range.start).ok().map(|_| d.current_page()));
                let offset = opening.as_ref().and_then(|o| o.offset);
                if let (Some(o), Some(_)) = (opening, page) {
                    task.openings.push((i, o));
                }
                task.found.push(Resolved { index: i, page, last: page.unwrap_or(0), offset });
                continue;
            }
            let pages = holds(d, a, &task.fingerprint)
                .then(|| {
                    if task.preview {
                        d.go_to_position(&a.range.start).ok().map(|_| {
                            let page = d.current_page();
                            (page, page, None)
                        })
                    } else {
                        d.annotation_keep(i, a.kind == Kind::Highlight).ok()
                    }
                })
                .flatten();
            task.found.push(Resolved {
                index: i,
                page: pages.map(|p| p.0),
                last: pages.map_or(0, |p| p.1),
                offset: pages.and_then(|p| p.2),
            });
        }
        if task.next < task.records.len() {
            return true;
        }
        let mut task = self.resolution.take().expect("stepped above");
        if task.reuse {
            restyle(&task.records, task.revision, &mut self.annotations, &mut self.annotation_revision);
            // Already in reading order; the records the check rejected
            // follow, unresolved.
            let mut held = vec![false; task.records.len()];
            for e in &task.found {
                held[e.index] = true;
            }
            task.found.extend((0..held.len()).filter(|&i| !held[i]).map(|index| Resolved {
                index,
                page: None,
                last: 0,
                offset: None,
            }));
        } else if !task.preview {
            let order = d.annotation_finish(task.records.len());
            let mut ranks = vec![usize::MAX; task.records.len()];
            for (rank, index) in order.into_iter().enumerate() {
                ranks[index] = rank;
            }
            task.found.sort_by_key(|e| ranks[e.index]);
            self.annotation_revision = task.revision;
            self.annotations = Painted::new(task.records);
            self.checked_fingerprint = task.fingerprint;
        }
        log::info!(
            "annotation resolution: count={} unresolved={} preview={} reused={} elapsed_us={}",
            task.found.len(),
            task.found.iter().filter(|e| e.page.is_none()).count(),
            task.preview,
            task.reuse,
            task.started.elapsed().as_micros()
        );
        self.out.send(Reply::Resolved {
            generation: task.generation,
            revision: task.revision,
            entries: task.found,
            openings: task.openings,
            preview: task.preview,
            painted: self.annotation_revision,
        });
        true
    }
    /// Searches for `SEARCH_SLICE`; replies with hits, at the end, or every
    /// `SEARCH_PROGRESS`.
    fn step_search(&mut self) {
        let (Some(s), Some(d)) = (&mut self.search, self.doc.as_mut().map(Book::doc)) else {
            self.search = None;
            return;
        };
        let result = d.search_step(SEARCH_SLICE).map_err(|e| format!("{e:#}"));
        let running = matches!(&result, Ok(b) if b.status == SearchStatus::Searching);
        let hits = result.as_ref().map_or(0, |b| b.hits.len());
        s.hits += hits;
        if !running {
            log::info!("search finished: {} hits over {} pages in {:?}", s.hits, d.page_count(), s.started.elapsed());
        }
        if !running || hits > 0 || s.sent.elapsed() >= SEARCH_PROGRESS {
            s.sent = Instant::now();
            self.out.send(Reply::Search { request: s.request, result });
        }
        if !running {
            self.search = None;
        }
    }
    fn handle(&mut self, command: Command) -> Result<()> {
        match command {
            Command::Resolve { generation, revision, records, fingerprint, preview } => {
                self.resolve(generation, revision, records, fingerprint, preview);
            }
            Command::Hide { id, revision } => {
                self.hidden_annotation = id;
                if let Some(revision) = revision {
                    self.annotation_revision = revision;
                }
            }
            Command::Search { request, query } => {
                self.search = None;
                if request.generation == self.generation
                    && let Some(d) = &mut self.doc
                {
                    match d.doc().search_start(&query) {
                        Ok(()) => {
                            let now = Instant::now();
                            self.search = Some(SearchTask { request, sent: now, started: now, hits: 0 });
                        }
                        Err(e) => self.out.send(Reply::Search { request, result: Err(format!("{e:#}")) }),
                    }
                }
            }
            Command::Contrast(contrast) => {
                if let Some(d) = &mut self.doc {
                    d.doc().set_contrast(contrast);
                }
            }
            Command::Hinting(hinting) => {
                self.engine.set_hinting(hinting);
                if let Some(d) = self.doc.as_mut().and_then(Book::cre) {
                    d.set_hinting(hinting);
                }
            }
            Command::CancelSearch => self.search = None,
            Command::Link(request) => {
                if request.generation == self.generation
                    && let Some(d) = &mut self.doc
                {
                    let result = match d {
                        Book::Cre(d) => d.link(request.page, request.link).map_err(|e| format!("{e:#}")),
                        Book::Pdf(_) => Ok(None),
                    };
                    self.out.send(Reply::Link { request, result });
                }
            }
            Command::Image(request) => {
                let cre = self.doc.as_mut().and_then(Book::cre);
                if let Some(reply) = image_reply(cre, self.generation, request, self.color) {
                    self.out.send(reply);
                }
            }
            Command::Panel(request) => {
                if request.generation == self.generation
                    && let Some(Book::Pdf(d)) = &mut self.doc
                {
                    let zoom = d.zoom_at_screen(request.page, request.part, request.at);
                    self.out.send(Reply::Panel { request, zoom });
                }
            }
            Command::Locate { request, position, percent } => {
                if request.generation == self.generation
                    && let Some(d) = &mut self.doc
                {
                    // Renders always go to their page, so the engine's place
                    // can move here.
                    let at = position.and_then(|position| match &mut *d {
                        Book::Cre(d) => d.go_to_position(&position).ok().map(|()| {
                            let page = d.current_page();
                            d.go_to_page(page);
                            (page, d.page_progress())
                        }),
                        Book::Pdf(d) => d.locate(&position),
                    });
                    let by_progress = at.is_none();
                    let pages = d.doc().page_count();
                    let at = at.or_else(|| Some(crate::reader::offer::page_by_progress(percent?, pages)));
                    let found = at.map(|(page, progress)| {
                        let offset = d.cre().and_then(|d| {
                            d.go_to_page(page);
                            d.text_offset()
                        });
                        LocatedPage { page, progress, offset, by_progress }
                    });
                    self.out.send(Reply::Located { request, found });
                }
            }
            Command::Opening(request) => {
                if request.generation == self.generation
                    && let Some(d) = &mut self.doc
                {
                    let result = match d {
                        Book::Cre(d) => {
                            let last = d.page_count().saturating_sub(1);
                            d.go_to_page(request.page.min(last));
                            if d.current_page() == request.page {
                                d.page_opening(OPENING_CHARS).map_err(|e| format!("{e:#}"))
                            } else {
                                Err("The page is no longer in the book.".into())
                            }
                        }
                        Book::Pdf(d) => d.page_opening(request.page, OPENING_CHARS).map_err(|e| format!("{e:#}")),
                    };
                    self.out.send(Reply::Opening { request, result });
                }
            }
            #[cfg(feature = "audio")]
            Command::Narration { generation, request_id, cue, progress, position } => {
                if generation == self.generation
                    && let Some(Book::Cre(doc)) = &mut self.doc
                {
                    let cue = cue.or_else(|| doc.nearest_cue(&position));
                    let page = cue.and_then(|index| doc.cue_page(index, progress));
                    self.out.send(Reply::Narration { generation, request_id, cue, page });
                }
            }
            #[cfg(feature = "audio")]
            Command::AttachReadaloud { path, timeline } => {
                if self.open_book.as_ref().is_some_and(|(open, ..)| *open == path)
                    && let Some(Book::Cre(doc)) = &mut self.doc
                {
                    doc.readaloud = Some(timeline);
                }
            }
            #[cfg(feature = "audio")]
            Command::PageCues { generation, number } => {
                if generation == self.generation
                    && let Some(Book::Cre(doc)) = &mut self.doc
                    && number < doc.page_count()
                {
                    // Renders always go to their page, so the engine's place
                    // can move here.
                    doc.go_to_page(number);
                    if let Some(cue_rects) = doc.cue_rects(number) {
                        self.out.send(Reply::PageCues { generation, number, cue_rects });
                    }
                }
            }
            #[cfg(feature = "audio")]
            Command::ResolveStorytellerLocator { generation, request_id, locator } => {
                if generation == self.generation {
                    let resolved =
                        if let (Some(Book::Cre(doc)), Some(storyteller)) = (&mut self.doc, &mut self.storyteller) {
                            crate::storyteller::sync::resolve_readium_locator(doc, storyteller.spine(), &locator)
                        } else {
                            None
                        };
                    self.out.send(Reply::StorytellerResolved { generation, request_id, resolved });
                }
            }
            Command::PageText(request) => {
                if request.generation == self.generation
                    && let Some(d) = &mut self.doc
                {
                    let result = match d {
                        Book::Cre(d) => {
                            let last = d.page_count().saturating_sub(1);
                            d.go_to_page(request.page.min(last));
                            if d.current_page() == request.page {
                                d.page_text(PAGE_TEXT_CHARS).map_err(|e| format!("{e:#}"))
                            } else {
                                Err("The page is no longer in the book.".into())
                            }
                        }
                        Book::Pdf(d) => d.page_text(request.page, PAGE_TEXT_CHARS).map_err(|e| format!("{e:#}")),
                    };
                    self.out.send(Reply::PageText { request, result });
                }
            }
            Command::PageWords(request) => {
                if request.generation == self.generation
                    && let Some(d) = &mut self.doc
                {
                    let result = match d {
                        Book::Cre(d) => d.page_words(request.page, 256).map_err(|e| format!("{e:#}")),
                        Book::Pdf(_) => Ok(Vec::new()),
                    };
                    self.out.send(Reply::PageWords { request, result });
                }
            }
            Command::Select { request, query } => {
                if request.generation == self.generation
                    && let Some(d) = &mut self.doc
                {
                    let result = d.doc().select(request.page, &query).map_err(|e| format!("{e:#}"));
                    self.out.send(Reply::Selection { request, result });
                }
            }
            Command::Open {
                readaloud,
                storyteller,
                generation,
                path,
                language,
                layout,
                typography,
                page,
                colors,
                position,
                preferred_position,
                position_layout,
                progress,
                pdf,
                drm_verified,
            } => {
                self.generation = generation;
                let lost = self.open(
                    path,
                    &language,
                    layout,
                    &typography,
                    &page,
                    colors,
                    &position,
                    preferred_position.as_ref(),
                    position_layout.as_ref(),
                    progress,
                    pdf,
                    drm_verified,
                )?;
                #[cfg(feature = "audio")]
                if let Some(Book::Cre(doc)) = self.doc.as_mut() {
                    doc.readaloud = readaloud;
                    if storyteller && let Some((path, ..)) = &self.open_book {
                        self.storyteller = Some(render::Storyteller::new(path.clone()));
                    }
                }
                #[cfg(not(feature = "audio"))]
                let _ = (readaloud, storyteller);
                self.finish_open_or_layout(true, lost)?;
            }
            Command::Layout {
                generation,
                typography,
                page,
                colors,
                position,
                position_layout,
                pdf,
                preview,
                shaping,
                language,
                rtl,
            } => {
                self.generation = generation;
                if self.layout(
                    typography,
                    page,
                    colors,
                    &position,
                    position_layout.as_ref(),
                    pdf,
                    preview,
                    shaping,
                    language.as_deref(),
                    rtl,
                )? {
                    self.finish_open_or_layout(false, false)?;
                }
            }
            Command::Page { generation: g, number, part, dark: req_dark, .. } => {
                let dark = self.dark.load(Ordering::Acquire);
                if g == self.generation
                    && req_dark == dark
                    && let (Some(d), Some(p)) = (&mut self.doc, &self.pool)
                {
                    let at = Some((number, part));
                    match render(
                        d,
                        #[cfg(feature = "audio")]
                        self.storyteller.as_mut(),
                        g,
                        at,
                        self.dimensions,
                        self.color,
                        p,
                        self.annotation_revision,
                        &self.annotations,
                        self.hidden_annotation.as_deref(),
                        dark,
                    ) {
                        Ok(page) => self.out.send(Reply::Page(page)),
                        Err(e) => {
                            self.out.send(Reply::PageFailed { generation: g, number, part, message: format!("{e:#}") })
                        }
                    }
                }
            }
            Command::FixedRegion {
                generation: g,
                request_id,
                page,
                view,
                zoom_percent,
                pan_x,
                pan_y,
                dark: req_dark,
            } => {
                let dark = self.dark.load(Ordering::Acquire);
                if g == self.generation
                    && req_dark == dark
                    && let (Some(Book::Pdf(d)), Some(p)) = (&mut self.doc, &self.pool)
                {
                    let n = match self.color {
                        ColorMode::Gray8 => 1,
                        ColorMode::Color32 => 4,
                    };
                    let stride = self.dimensions.0 as usize * n;
                    let mut pixels = p.take();
                    d.set_fixed_mode(view, zoom_percent);
                    match d.draw_fixed_region(
                        page,
                        view,
                        zoom_percent,
                        (pan_x, pan_y),
                        pixels.as_mut_slice(),
                        stride,
                        n,
                        dark,
                    ) {
                        Ok(frame) => {
                            self.out.send(Reply::FixedRegion { generation: g, request_id, page, frame, pixels })
                        }
                        Err(e) => {
                            log::warn!("fixed region page {}: {e:#}", page + 1);
                            self.out.send(Reply::PageFailed {
                                generation: g,
                                number: page,
                                part: 0,
                                message: format!("{e:#}"),
                            });
                        }
                    }
                }
            }
            Command::FixedContinuous {
                generation: g,
                request_id,
                leading,
                view,
                zoom_percent,
                pan_x,
                pan_y,
                travel,
                gap_px,
                max_bytes,
                dark: req_dark,
            } => {
                let dark = self.dark.load(Ordering::Acquire);
                if g == self.generation
                    && req_dark == dark
                    && let Some(Book::Pdf(d)) = &mut self.doc
                {
                    let n = match self.color {
                        ColorMode::Gray8 => 1,
                        ColorMode::Color32 => 4,
                    };
                    let bytes = pdf::area_bytes(self.dimensions, n, max_bytes);
                    if self.area_pool.as_ref().is_none_or(|(size, _)| *size != bytes) {
                        self.area_pool = Some((bytes, PixelPool::new(bytes, bytes)));
                    }
                    let Some((_, pool)) = &self.area_pool else { return Ok(()) };
                    let mut pixels = pool.take();
                    match d.draw_fixed_continuous(
                        leading,
                        view,
                        zoom_percent,
                        (pan_x, pan_y),
                        travel,
                        gap_px,
                        pixels.as_mut_slice(),
                        n,
                        dark,
                    ) {
                        Ok(continuous) => {
                            self.out.send(Reply::FixedContinuous { generation: g, request_id, continuous, pixels })
                        }
                        Err(e) => {
                            self.out.send(Reply::ContinuousFailed {
                                generation: g,
                                request_id,
                                page: leading,
                                message: format!("{e:#}"),
                            });
                        }
                    }
                }
            }
            Command::Trim => {
                if self.close_area_pool() | self.renew_page_pool() {
                    crate::memory::release_freed_memory();
                }
            }
            Command::KeepSpares(keep) => {
                self.spares = keep;
                self.renew_page_pool();
            }
            Command::Position { generation: g, position, jump } => {
                if g == self.generation
                    && let (Some(d), Some(p)) = (&mut self.doc, &self.pool)
                {
                    d.doc().go_to_position(&position)?;
                    let at = Some(d.here());
                    let dark = self.dark.load(Ordering::Acquire);
                    let page = render(
                        d,
                        #[cfg(feature = "audio")]
                        self.storyteller.as_mut(),
                        g,
                        at,
                        self.dimensions,
                        self.color,
                        p,
                        self.annotation_revision,
                        &self.annotations,
                        self.hidden_annotation.as_deref(),
                        dark,
                    )?;
                    self.out.send(Reply::Jumped { jump, page });
                }
            }
            Command::Offset { generation: g, offset, jump } => {
                if g == self.generation
                    && let (Some(d), Some(p)) = (&mut self.doc, &self.pool)
                {
                    let Book::Cre(cre) = d else { return Ok(()) };
                    let target = cre.page_for_offset(offset);
                    let dark = self.dark.load(Ordering::Acquire);
                    let page = render(
                        d,
                        #[cfg(feature = "audio")]
                        self.storyteller.as_mut(),
                        g,
                        Some((target, 0)),
                        self.dimensions,
                        self.color,
                        p,
                        self.annotation_revision,
                        &self.annotations,
                        self.hidden_annotation.as_deref(),
                        dark,
                    )?;
                    self.out.send(Reply::Jumped { jump, page });
                }
            }
            Command::Close => self.close_book(),
            Command::Prelayout { layout, typography, page } => {
                // Its cache file is final before another process may touch it.
                self.close_book();
                let own = self.own.clone();
                let job = Job { layout, typography, page, dpi: self.dpi, font_hash: self.font_hash };
                let events = move |event| {
                    let _ = own.send(Command::PrelayoutEvent(event));
                };
                self.prelayout.start(&job, Box::new(events));
            }
            Command::StopPrelayout => self.prelayout.stop("asked to"),
            Command::PrelayoutEvent(event) => self.prelayout.on_event(event),
            Command::Configure { dpi, page_budget } => {
                self.dpi = dpi;
                self.page_budget = page_budget;
                self.engine.set_dpi(dpi);
            }
            Command::Start | Command::Shutdown => {}
        }
        Ok(())
    }
    /// Frees the page buffers; one still lent out goes when it is dropped.
    fn close_pools(&mut self) {
        if let Some(pool) = self.pool.take() {
            pool.close();
        }
        self.close_area_pool();
    }
    /// The same for the Continuous areas; false when there were none.
    fn close_area_pool(&mut self) -> bool {
        let Some((_, pool)) = self.area_pool.take() else { return false };
        pool.close();
        true
    }
    /// Drops the open book and its page buffers.
    fn close_book(&mut self) {
        self.close_pools();
        if self.doc.take().is_some() {
            crate::memory::release_freed_memory();
        }
        self.open_book = None;
        #[cfg(feature = "audio")]
        {
            self.storyteller = None;
        }
        self.hidden_annotation = None;
    }
    fn resolve(&mut self, g: u64, revision: u64, mut records: Vec<Annotation>, fingerprint: String, preview: bool) {
        if g != self.generation {
            return;
        }
        if let Some(Book::Pdf(d)) = &mut self.doc {
            let (entries, openings) = resolve_pdf(d, &mut records, &fingerprint, preview);
            if !preview {
                self.annotation_revision = revision;
                self.annotations = Painted::new(records);
                self.checked_fingerprint = fingerprint;
            }
            self.out.send(Reply::Resolved {
                generation: g,
                revision,
                entries,
                openings,
                preview,
                painted: self.annotation_revision,
            });
        } else if let Some(d) = self.doc.as_mut().and_then(Book::cre) {
            let reuse = !preview
                && fingerprint == self.checked_fingerprint
                && same_checks(&records, self.annotations.records());
            if !preview && !reuse {
                // Until it finishes, the engine holds none of the checked
                // records: pages paint none, and a resolution dropped
                // half-way can't be reused.
                d.annotation_clear();
                self.annotations = Painted::default();
                self.annotation_revision = 0;
                self.checked_fingerprint.clear();
            }
            self.resolution = Some(Resolution {
                started: Instant::now(),
                generation: g,
                revision,
                records,
                fingerprint,
                next: 0,
                found: vec![],
                openings: vec![],
                preview,
                reuse,
            });
        }
    }
    /// Opens a book in place of the open one; true when the saved position
    /// isn't in it (it opens at the start).
    #[allow(clippy::too_many_arguments)]
    fn open(
        &mut self,
        path: PathBuf,
        language: &str,
        layout: Layout,
        typography: &Typography,
        page: &PageLayout,
        colors: Option<ThemeColors>,
        position: &Position,
        preferred_position: Option<&Position>,
        position_layout: Option<&pdf::PartsLayout>,
        progress: u32,
        pdf: Option<PdfView>,
        drm_verified: Option<Stamp>,
    ) -> Result<bool> {
        self.close_book();
        self.prelayout.before_open(&self.engine);
        self.dimensions = (layout.width, layout.height);
        let format = BookFormat::from_path(&path);
        let mut book = if matches!(format, Some(BookFormat::Pdf | BookFormat::Comic)) {
            let near = pdf::parse_position(position).map_or(0, |(page, _)| page);
            Book::Pdf(Box::new(PdfDocument::open(&path, self.dimensions, self.dpi, page, pdf, near)?))
        } else {
            // Compared only here, so a file replaced since is checked.
            let verified = || drm_verified.is_some_and(|v| source::file_stamp(&path).is_ok_and(|now| now == v));
            if format == Some(BookFormat::Epub) && !verified() {
                crate::library::epub::refuse_drm(&path)?;
            }
            let colors = colors.filter(|_| self.color == ColorMode::Color32);
            let mut d =
                self.engine.open_with_language(&path, language, &layout, Some((typography, page)), colors.as_ref())?;
            let key = background::key(&layout, typography, page, self.dpi, self.font_hash, language);
            self.prelayout.laid_out(&key, &path, d.stats.layout_ms);
            self.open_book = Some((path, layout, language.to_owned()));
            self.fallback_language = language.to_owned();
            d.remember_progress(position.clone(), progress);
            Book::Cre(d)
        };
        let preferred = preferred_position.is_some_and(|p| match (&mut book, position_layout) {
            (Book::Pdf(d), Some(named_in)) => d.go_to_same_place(p, self.dpi, named_in).is_ok(),
            (book, _) => book.doc().go_to_position(p).is_ok(),
        });
        let mut lost = false;
        if !preferred
            && !position.0.is_empty()
            && let Err(e) = book.doc().go_to_position(position)
        {
            log::warn!("{e}");
            lost = true;
        }
        self.pool = Some(self.page_pool());
        self.doc = Some(book);
        Ok(lost)
    }
    /// Frees the page buffers not lent out; those that are go when they are
    /// dropped. False when no book is open.
    fn renew_page_pool(&mut self) -> bool {
        let Some(old) = self.pool.take() else { return false };
        self.pool = Some(self.page_pool());
        old.close();
        true
    }
    /// An empty pool for the open book's pages.
    fn page_pool(&self) -> Arc<PixelPool> {
        let pool = PixelPool::new(pixel_bytes(self.dimensions, self.color), self.page_budget);
        if !self.spares {
            // It still lends buffers, but takes none back.
            pool.close();
        }
        pool
    }
    /// Lays the open book out again; false for a preview in partial layout,
    /// which replies with `Reply::Preview` alone.
    #[allow(clippy::too_many_arguments)]
    fn layout(
        &mut self,
        typography: Typography,
        page: PageLayout,
        colors: Option<ThemeColors>,
        position: &Position,
        position_layout: Option<&pdf::PartsLayout>,
        pdf: Option<PdfView>,
        preview: bool,
        shaping: Option<TextShaping>,
        language: Option<&str>,
        rtl: Option<bool>,
    ) -> Result<bool> {
        let colors = colors.filter(|_| self.color == ColorMode::Color32);
        let Some(d) = &mut self.doc else { return Ok(true) };
        if let Some(c) = d.cre() {
            if let Some(shaping) = shaping {
                c.set_shaping(shaping);
            }
            if let Some(rtl) = rtl {
                c.set_rtl(rtl);
            }
            if let Some(language) = language
                && language != self.fallback_language
            {
                self.engine.set_fallback_language(c, language);
                self.fallback_language = language.to_owned();
            }
        }
        // A preview in partial layout: no contents (reading them would save
        // the partial layout in the cache file) and no pre-layout record.
        let previewed = match d.cre().filter(|_| preview) {
            // Partial layout keeps the page width: a preview crossing the
            // two-page decision (a font size over the limit) halves or
            // doubles it, so it lays out in full instead.
            Some(c) if c.two_pages_for(&typography, self.dpi, &page) != c.two_pages() => false,
            Some(c) => {
                let anchor = if position.0.is_empty() { c.position()? } else { position.clone() };
                let partial_on = c.begin_partial(&anchor).unwrap_or_else(|e| {
                    log::warn!("full layout for the preview: {e:#}");
                    false
                });
                if partial_on {
                    c.set_typography_partial(&typography, self.dpi, &page, colors.as_ref())?;
                }
                partial_on
            }
            None => false,
        };
        if previewed {
            // The document already carries this layout's shaping and
            // direction (set above): keep the stored layout matching, so
            // the full layout a later command forces keys its cache
            // record (and a forced layout passes neither).
            if let Some((_, layout, _)) = &mut self.open_book {
                if let Some(shaping) = shaping {
                    layout.shaping = shaping;
                }
                if let Some(rtl) = rtl {
                    layout.rtl = rtl;
                }
            }
            self.partial = Some(Partial { typography, page, colors });
            if let Some(p) = &self.pool {
                let dark = self.dark.load(Ordering::Acquire);
                let (dimensions, color) = (self.dimensions, self.color);
                let preview = render(
                    d,
                    #[cfg(feature = "audio")]
                    self.storyteller.as_mut(),
                    self.generation,
                    None,
                    dimensions,
                    color,
                    p,
                    self.annotation_revision,
                    &self.annotations,
                    self.hidden_annotation.as_deref(),
                    dark,
                )?;
                self.out.send(Reply::Preview(preview));
            }
            return Ok(false);
        }
        let layout_started = Instant::now();
        if let Some(c) = d.cre().filter(|c| c.is_partial()) {
            // Moves the anchor; the full layout returns to it.
            if !position.0.is_empty()
                && let Err(e) = c.begin_partial(position)
            {
                log::warn!("relayout keeps the preview's place: {e:#}");
            }
            self.partial = None;
            c.finish_partial(&typography, self.dpi, &page, colors.as_ref())?;
        } else {
            if let Book::Pdf(d) = d
                && let Some(view) = pdf
            {
                if !view.continuous
                    && let Some((_, pool)) = self.area_pool.take()
                {
                    pool.close();
                }
                d.set_view(view);
            }
            // Before the opening page reached the reader, its anchor is
            // empty (or a lost saved place): keep the place it opened at.
            if !position.0.is_empty()
                && let Err(e) = d.doc().go_to_position(position)
            {
                log::warn!("relayout keeps the current place: {e}");
            }
            d.doc().set_typography(&typography, self.dpi, &page, colors.as_ref())?;
            if let (Book::Pdf(d), Some(named_in)) = (&mut *d, position_layout)
                && !position.0.is_empty()
                && let Err(e) = d.go_to_same_place(position, self.dpi, named_in)
            {
                log::warn!("relayout keeps the part's number: {e:#}");
            }
            // The engine carried over the start of the old layout's page, up
            // to a page before the anchor: go to the anchor itself.
            if !position.0.is_empty()
                && let Some(c) = d.cre()
                && let Err(e) = c.go_to_position(position)
            {
                log::warn!("relayout keeps the current place: {e:#}");
            }
        }
        let layout_ms = layout_started.elapsed().as_millis() as u32;
        if let Some((path, layout, opened_in)) = &mut self.open_book {
            if let Some(shaping) = shaping {
                layout.shaping = shaping;
            }
            if let Some(rtl) = rtl {
                layout.rtl = rtl;
            }
            let key = background::key(layout, &typography, &page, self.dpi, self.font_hash, opened_in);
            self.prelayout.laid_out(&key, path, layout_ms);
        }
        Ok(true)
    }
    /// After an open (`opened`) or a full layout: replies with `Opened` and
    /// the page shown, then once per open the text map. Continuous pages have
    /// no such page: the reader asks for an area.
    fn finish_open_or_layout(&mut self, opened: bool, lost: bool) -> Result<()> {
        let (Some(d), Some(p)) = (&mut self.doc, &self.pool) else { return Ok(()) };
        let generation = self.generation;
        let (current, part) = d.here();
        let pdf = d.pdf_view();
        let pages = d.doc().page_count();
        let columns = if d.cre().is_some_and(|c| c.two_pages()) { 2 } else { 1 };
        let metadata = d.doc().metadata();
        log::info!("book language {:?}", metadata.language);
        let started = Instant::now();
        let text_map = opened || std::mem::take(&mut self.text_map_owed);
        let mut contents_pending = false;
        if opened || matches!(d, Book::Cre(_)) {
            // A huge book's contents pages take seconds on the Kindle: past
            // a short wait they follow the first page (`step_contents`).
            if d.doc().resolve_toc(true, CONTENTS_BEFORE_PAGE)? {
                self.contents = d.doc().toc()?.into();
            } else {
                self.contents = Arc::default();
                contents_pending = true;
            }
        }
        let toc = Arc::clone(&self.contents);
        let toc_took = started.elapsed();
        log::info!("toc() {toc_took:?} ({} entries, pending {contents_pending})", toc.len());
        let started = Instant::now();
        let page_map = d.doc().page_map();
        log::info!("page_map() {:?} ({} entries)", started.elapsed(), page_map.entries.len());
        let super::PageList { starts, flows } = d.doc().page_list();
        let continuous = pdf.as_ref().is_some_and(|view| view.continuous);
        self.out.send(Reply::Opened {
            generation,
            metadata,
            toc,
            page_map,
            pages,
            columns,
            current,
            part,
            lost,
            pdf,
            contents_pending,
            flows,
            starts,
        });
        if !continuous {
            let dark = self.dark.load(Ordering::Acquire);
            let at = Some((current, part));
            let page = render(
                d,
                #[cfg(feature = "audio")]
                self.storyteller.as_mut(),
                generation,
                at,
                self.dimensions,
                self.color,
                p,
                self.annotation_revision,
                &self.annotations,
                self.hidden_annotation.as_deref(),
                dark,
            )?;
            self.out.send(Reply::Page(page));
        }
        if contents_pending {
            self.contents_task = Some(ContentsTask { started, generation, text_map });
        } else if text_map {
            send_text_map(d, &self.out, generation, &self.contents, self.annotations.records());
        }
        Ok(())
    }
}
/// Text offsets don't depend on the layout: sent once per open, after the
/// first page is on its way and the contents are known. A relayout that
/// overtakes the contents sends it under the layout's generation, so the
/// reader accepts any generation from the open on.
fn send_text_map(d: &mut Book, out: &Replies, generation: u64, contents: &[TocEntry], annotations: &[Annotation]) {
    let started = Instant::now();
    let mut positions: Vec<_> = contents.iter().map(|e| e.position.clone()).collect();
    let chapters = positions.len();
    // The saved page opens without counting, so its offset joins this batch:
    // same walk, no new one.
    if let Some(saved) = d.cre().and_then(|c| c.saved_position().cloned()) {
        positions.push(saved);
    }
    let opened_end = positions.len();
    // The saved annotations' starts join it too, for the Notes list's labels.
    // (`annotations` are the painted records of the last full check; until
    // the first check finishes the batch is empty and their resolution
    // reply carries the offsets instead.)
    positions.extend(annotations.iter().filter(|a| !a.is_audio()).map(|a| a.range.start.clone()));
    if let Some((offsets, length)) = d.doc().text_offsets(&positions) {
        let mut offsets = offsets.into_iter();
        let starts =
            positions[..chapters].iter().cloned().zip(offsets.by_ref()).filter_map(|(p, o)| Some((p.0, o?))).collect();
        let opened = positions[chapters..opened_end]
            .iter()
            .cloned()
            .zip(offsets.by_ref())
            .filter_map(|(p, o)| Some((p.0, o?)))
            .collect();
        let annotations =
            positions[opened_end..].iter().cloned().zip(offsets).filter_map(|(p, o)| Some((p.0, o?))).collect();
        log::info!("chapter offsets in {:?}", started.elapsed());
        let marked_hidden = d.doc().hidden_ranges();
        let has_non_linear_flows = d.doc().has_non_linear_flows();
        let map = Arc::new(crate::reader::TextMap {
            length,
            starts,
            marked_hidden,
            has_non_linear_flows,
            opened,
            annotations,
        });
        out.send(Reply::TextMap { generation, map });
    }
}
/// Picks what runs next, given the command taken off the queue (`pending`,
/// then `rx`), or None: skips intermediate layouts, stale-polarity pages and
/// page maps of an old layout; a prefetch yields to a newer turn (dropped,
/// added to `dropped`) and to the first other command behind the queued
/// prefetches when it is one of those matched below (it goes first; a
/// `Position` drops the prefetches of this layout it overtook, as its page
/// moves the reader elsewhere, while the others leave them queued). Partial
/// layout serves only previews: any other command about this layout first
/// gets the full layout a closing preview would.
fn schedule(
    c: Command,
    rx: &mpsc::Receiver<Command>,
    pending: &mut VecDeque<Command>,
    dark: bool,
    generation: u64,
    partial: Option<&Partial>,
    dropped: &mut Vec<(u64, usize, usize)>,
) -> Option<Command> {
    let mut c = coalesce(c, rx, pending, dark)?;
    if let Command::Page { generation: g, number, part, prefetch: true, .. } = c
        && g == generation
    {
        pending.extend(rx.try_iter());
        let turn = |p: &Command| matches!(p, Command::Page { generation, prefetch: false, dark: d, .. } if *generation == g && *d == dark);
        if pending.iter().any(turn) {
            dropped.push((g, number, part));
            return None;
        }
        let yields_to = pending.iter().position(|p| !matches!(p, Command::Page { prefetch: true, .. })).filter(|&i| {
            #[cfg(feature = "audio")]
            if matches!(pending[i], Command::AttachReadaloud { .. } | Command::PageCues { .. }) {
                return true;
            }
            matches!(
                pending[i],
                Command::Close
                    | Command::Layout { .. }
                    | Command::Contrast(_)
                    | Command::Hinting(_)
                    | Command::Hide { .. }
                    | Command::Position { .. }
                    | Command::Offset { .. }
                    | Command::FixedRegion { .. }
                    | Command::FixedContinuous { .. }
                    | Command::Panel(_)
                    // Answers about the shown page: they don't move the
                    // reader, so the prefetches they overtake stay useful.
                    | Command::Select { .. }
                    | Command::Link(_)
                    | Command::Image(_)
                    | Command::Opening(_)
                    | Command::PageText(_)
                    | Command::PageWords(_)
                    | Command::Search { .. }
            )
        });
        if let Some(i) = yields_to {
            // Coalesced with the layouts right behind it.
            let mut rest = pending.split_off(i);
            let first = rest.pop_front().expect("found at i");
            let first = coalesce(first, rx, &mut rest, dark).expect("only pages are skipped");
            pending.push_front(c);
            if matches!(first, Command::Position { .. } | Command::Offset { .. }) {
                pending.retain(|p| match *p {
                    Command::Page { generation, number, part, prefetch: true, .. } if generation == g => {
                        dropped.push((generation, number, part));
                        false
                    }
                    _ => true,
                });
            }
            pending.append(&mut rest);
            c = first;
        }
    }
    match partial {
        Some(Partial { typography, page, colors }) if needs_full_layout(&c, generation) => {
            pending.push_front(c);
            Some(Command::Layout {
                generation,
                typography: typography.clone(),
                page: page.clone(),
                colors: *colors,
                position: Position::default(),
                position_layout: None,
                pdf: None,
                preview: false,
                shaping: None,
                language: None,
                rtl: None,
            })
        }
        _ => Some(c),
    }
}
/// Skips a page render of the other polarity, and layouts followed by another
/// (in `pending`, then `rx`): the latest wins, preview or not. The command
/// read past a layout waits in `pending`.
fn coalesce(
    mut c: Command,
    rx: &mpsc::Receiver<Command>,
    pending: &mut VecDeque<Command>,
    dark: bool,
) -> Option<Command> {
    if let Command::Page { dark: req_dark, .. } = &c
        && *req_dark != dark
    {
        return None;
    }
    while matches!(c, Command::Layout { .. }) {
        if matches!(pending.front(), Some(Command::Layout { .. })) {
            c = pending.pop_front().unwrap();
            continue;
        }
        if !pending.is_empty() {
            break;
        }
        match rx.try_recv() {
            Ok(next @ Command::Layout { .. }) => c = next,
            Ok(next) => {
                pending.push_back(next);
                break;
            }
            Err(_) => break,
        }
    }
    while matches!(c, Command::PageText(_)) {
        if matches!(pending.front(), Some(Command::PageText(_))) {
            c = pending.pop_front().unwrap();
            continue;
        }
        if !pending.is_empty() {
            break;
        }
        match rx.try_recv() {
            Ok(next @ Command::PageText(_)) => c = next,
            Ok(next) => {
                pending.push_back(next);
                break;
            }
            Err(_) => break,
        }
    }
    while matches!(c, Command::FixedRegion { .. }) {
        if matches!(pending.front(), Some(Command::FixedRegion { .. })) {
            c = pending.pop_front().unwrap();
            continue;
        }
        if !pending.is_empty() {
            break;
        }
        match rx.try_recv() {
            Ok(next @ Command::FixedRegion { .. }) => c = next,
            Ok(next) => {
                pending.push_back(next);
                break;
            }
            Err(_) => break,
        }
    }
    while matches!(c, Command::FixedContinuous { .. }) {
        if matches!(pending.front(), Some(Command::FixedContinuous { .. })) {
            c = pending.pop_front().unwrap();
            continue;
        }
        if !pending.is_empty() {
            break;
        }
        match rx.try_recv() {
            Ok(next @ Command::FixedContinuous { .. }) => c = next,
            Ok(next) => {
                pending.push_back(next);
                break;
            }
            Err(_) => break,
        }
    }
    Some(c)
}
/// Whether the command reads or moves through the current layout (`generation`),
/// which a partial layout can't serve.
fn needs_full_layout(c: &Command, generation: u64) -> bool {
    let g = match c {
        Command::Resolve { generation, .. }
        | Command::Page { generation, .. }
        | Command::FixedRegion { generation, .. }
        | Command::FixedContinuous { generation, .. }
        | Command::Position { generation, .. }
        | Command::Offset { generation, .. } => *generation,
        Command::Opening(r) => r.generation,
        #[cfg(feature = "audio")]
        Command::Narration { generation, .. }
        | Command::PageCues { generation, .. }
        | Command::ResolveStorytellerLocator { generation, .. } => *generation,
        Command::PageText(r) => r.generation,
        Command::PageWords(r) => r.generation,
        Command::Select { request, .. } => request.generation,
        Command::Link(r) => r.generation,
        Command::Image(r) => r.generation,
        Command::Panel(r) => r.generation,
        Command::Locate { request, .. } => request.generation,
        Command::Search { request, .. } => request.generation,
        _ => return false,
    };
    g == generation
}
#[cfg(test)]
mod tests;
