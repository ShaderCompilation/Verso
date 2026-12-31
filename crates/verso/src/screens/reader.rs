//! A book screen. Only displayed pages are persisted; speculative renders never are.
//!
//! Children: `replies` (engine replies and requests), `paging` (turns, jumps,
//! links), `gesture` (touches), `screen` (`impl Screen`, `draw`), `marks`
//! (highlights, notes, bookmarks), `reading_mark` (temporary margin dot),
//! `menu_sync` (menu and text sheets), `lookup`, `search`, `offer` (the card
//! offering KOReader's or the server's newer position), `server_sync`
//! (progress sync's triggers) and `lifecycle`; `rg -n '^//!'` lists the rest.
mod annotations;
pub(super) mod bars;
mod book_language;
mod draw;
mod end;
mod gesture;
mod image_viewer;
pub(crate) mod layout;
mod lifecycle;
mod lookup;
mod marks;
mod menu_sync;
mod offer;
mod paging;
mod reading_mark;
mod replies;
mod screen;
mod search;
mod selection;
mod server_sync;
mod sync_pill;
use crate::app_store::{BookGroup, LayoutSlot, PageLayouts, Settings, Store};
use crate::gfx::{HAlign, Icon};
#[cfg(test)]
use crate::i18n::L10n;
use crate::platform::{KeyAction, RefreshMode, TurnDirection};
use crate::reader::hidden::Hidden;
use crate::reader::{self, PageCache, Refresh, TextMap, Zone};
use crate::screens::books::ConfirmDelete;
use crate::screens::contents::{Contents, ContentsEvent};
use crate::screens::dictionary::{
    Languages, Lookup, LookupEvent, SelectionAction, SelectionActions, Tab, Tabs, TextSize,
};
use crate::screens::downloads::ModuleSheet;
use crate::screens::footnote::{Footnote, FootnoteEvent};
use crate::screens::page_view::{PageViewEvent, PageViewSheet};
use crate::screens::reader_menu::{BookKind, MenuBook, MenuEvent, ReaderMenu};
use crate::screens::text_sheet::{FirstFont, FontEvent, FontList, MoreFonts, TextEvent, TextSheet};
use crate::screens::update::UpdateScreen;
use crate::screens::{Action, EventCx, Screen, TopDrawerBook, TopDrawerBookAction};
use crate::ui::gesture::{Direction, Gesture};
use crate::ui::theme::{INK, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{BusyDots, Toast};
use end::{EndEvent, EndSheet};
use image_viewer::ImageViewer;
use layout::{LayoutEvent, LayoutView};
use menu_sync::{notes_numbering_for, page_numbering_for, stable_pages};
use search::{Origin, SearchBar, SearchView, Session};
use selection::SelectionState;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use verso_core::document::typography::Typography;
use verso_core::document::{
    FontFace, Link, Metadata, PageMap, PageNumbering, Position, SelectionQuery, TocEntry,
    pdf::{self, PdfView},
    thread::{Command, ImageRequest, LinkRequest, Page, PanelRequest, Reply, SelectionRequest, Worker},
};
use verso_core::geom::Rect;
use verso_core::page_layout::PageLayout;
use verso_core::reader::language::BookLanguage;
use verso_core::reader::speed::{ReadingSpeed, Sampler, Turn};
use verso_core::reader::status::ReadStatus;
use verso_core::stats::tracker::{Moment, ReadingTracker};
use verso_core::store::{HiddenSection, position::Writer};

/// The settings this reader changed and hasn't saved. Only these are written,
/// and only these keep out what other screens save.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Unsaved {
    typography: bool,
    first_layout: bool,
    second_layout: bool,
    /// The layout chosen for this book's group.
    group_slot: bool,
}
impl Unsaved {
    fn any(self) -> bool {
        self != Self::default()
    }
}

pub struct Reader {
    screen: Rect,
    /// The display density the book engine lays out at: turns the font
    /// size into pixels for the two-page decision, which the engine
    /// makes with the same density.
    dpi: u32,
    worker: Rc<Worker>,
    store: Store,
    id: String,
    settings: Settings,
    dark: bool,
    pub fonts: Vec<FontFace>,
    metadata: Metadata,
    toc: Arc<[TocEntry]>,
    /// `toc` is empty while the book thread works out its pages after the
    /// first page (`Reply::Contents` brings it).
    contents_pending: bool,
    /// The publisher's page numbers; empty when the book has none, and then
    /// book pages show as screen pages.
    page_map: PageMap,
    /// Screens in the layout on hand.
    pages: usize,
    /// Book pages each of those screens shows: two in two-page landscape,
    /// else one. The engine's answer for that layout, not the settings',
    /// which can be ahead of it while a relayout is under way. Counts that
    /// mean book pages (statistics, characters per page) multiply by this.
    columns: u32,
    target: usize,
    /// The part of `target` to show: 0 for books; `LAST_PART` for a PDF
    /// page turned back onto, until it arrives.
    target_part: usize,
    /// How the open PDF is shown; None for books.
    pdf: Option<PdfView>,
    /// The PDF view in `books/<id>.json`, or queued for it.
    saved_pdf: Option<PdfView>,
    /// This book's own leave-notes-out-of-progress switch; `None` follows
    /// `settings.hide_notes`.
    hide_notes: Option<bool>,
    /// The Contents entries left out of progress
    /// (`BookState::hidden_sections`).
    hidden_sections: Vec<HiddenSection>,
    /// Entries that no longer resolve were dropped from `hidden_sections`:
    /// the next position save writes the list.
    sections_pruned: bool,
    cache: PageCache,
    shown: Option<Arc<Page>>,
    refresh: Refresh,
    overlay: Overlay,
    layout: LayoutState,
    /// Where layouts keep the reader's place: the page shown last, except
    /// that relayouts leave it put (a PDF's only when they change the page
    /// layout or the screen turned), so steps back and forth don't drift. A
    /// turn or jump moves it on.
    anchor: Position,
    /// The book reopened after the screen turned, at the `anchor` its reader
    /// had: the first page leaves it put, as a relayout's does.
    anchor_held: bool,
    /// The screen and page layout a PDF's `anchor` names a part of, since a
    /// turn of the screen or a switch to another layout; None when they are
    /// the ones shown.
    anchor_layout: Option<pdf::PartsLayout>,
    turn_pending: bool,
    /// The way the pending turn goes, for its animation; `None` for a jump.
    turn_direction: Option<TurnDirection>,
    /// True while draining a batch of already-queued input events.
    batching: bool,
    /// A page turn queued during the current event batch, committed on `finish_batch`.
    pending_turn: bool,
    /// A page turn was drawn since the last `take_page_turn`.
    turned: bool,
    /// A page was turned or jumped to since the book opened, once any offer
    /// had arrived: the book is being read (`BookState::read_at`).
    read_on: bool,
    save_pending: bool,
    persistence: Writer,
    save_error: Option<String>,
    /// Which page layout this book uses, from its file's format
    /// (`annotations`): `kind` needs the opened PDF, too late for the first
    /// layout.
    group: BookGroup,
    unsaved: Unsaved,
    /// When text sheet changes are saved, once its steppers rest.
    settings_save_at: Option<Instant>,
    /// `Store::settings_saves` when settings were last synced.
    settings_seen: u64,
    error: Option<String>,
    opened_at: Option<Instant>,
    /// Grace period before painting `"Opening book…"` so cached books land
    /// straight on their first page without flashing white.
    opening_notice_at: Option<Instant>,
    /// Delayed animated dots for `"Opening book…"` when opening takes 5+ seconds.
    opening_dots: BusyDots,
    selection: SelectionState,
    dictionary: Option<Rc<verso_core::dictionary::worker::Worker>>,
    language: BookLanguage,
    /// Reading direction declared by the book's metadata (`page-progression-direction`).
    page_progression: Option<verso_core::library::PageProgression>,
    /// A comic's direction from ComicInfo (`Manga`); the PDF view's
    /// `direction` override wins over it in `is_rtl`.
    comic_progression: Option<verso_core::library::PageProgression>,
    /// The book file, for language detection and the next book in its folder.
    book_path: Option<std::path::PathBuf>,
    /// The book as progress sync may name it to the server.
    sync_details: verso_core::sync::Details,
    /// When to open the dictionaries' indexes in the background: a moment
    /// after the first page is on screen, once per open book.
    dictionary_prepare_at: Option<Instant>,
    search: Session,
    search_bar: Option<SearchBar>,
    search_redraw: Option<Instant>,
    /// The opened search hit on the displayed page, drawn inverted.
    highlight: Option<(SelectionRequest, Vec<Rect>)>,
    /// The ribbon while text previews are on screen (`page_bookmarked`).
    preview_bookmarked: bool,
    highlight_pending: Option<SelectionRequest>,
    /// A hit's rectangles that arrived before its page was on screen (the
    /// page is drawn again after a polarity change); `display` applies them.
    highlight_found: Option<(SelectionRequest, Position, Vec<Rect>)>,
    /// A hit opened during a relayout: marked once its jump lands.
    hit_queued: Option<(Position, SelectionQuery)>,
    next_highlight: u64,
    /// A `Command::Position` whose reply decides the target page; 0 = none.
    jump: u64,
    next_jump: u64,
    jump_destination: Option<Position>,
    pending_position: Option<Position>,
    annotations: annotations::State,
    /// The saved highlight being adjusted in the reader, by record id (its
    /// index can move); `adjust_pending` until its page is displayed.
    adjusting: Option<String>,
    adjust_pending: bool,
    extension: Option<annotations::ExtendBar>,
    bars: BarState,
    /// Where the reader was before the last jump (Contents, highlights,
    /// chapter buttons, the progress slider), offered back until the next
    /// page turn or the pill's ×. Jumps made while it is offered keep the first place.
    back: Option<Origin>,
    /// Where the back pill was drawn last; empty when it wasn't.
    back_rect: Rect,
    /// The current touch started on the back pill.
    back_touch: bool,
    /// A tapped link waiting for the book thread, and where it is on the page.
    link_pending: Option<(LinkRequest, Rect)>,
    next_link: u64,
    /// A held image waiting for the book thread to decode it.
    image_pending: Option<ImageRequest>,
    next_image: u64,
    /// The current touch held an image: its moves and lift are spent.
    image_touch: bool,
    /// A long-press on a comic waiting for the panel under it.
    panel_pending: Option<PanelRequest>,
    next_panel: u64,
    /// The current touch was a comic long-press: its lift is spent.
    panel_touch: bool,
    /// A long-press on a comic page without panels switched to Grid from
    /// this view; the next long-press outside Panels goes back to it.
    grid_return: Option<verso_core::document::pdf::View>,
    /// Temporary mid-page reading mark (margin dot), auto-cleared on page turn.
    reading_mark: reading_mark::ReadingMarkState,
    /// The bookmark mark changed over the bare page: the next draw updates
    /// just its corner, with the fast black-and-white waveform.
    /// A newer position for this book from KOReader or the server, offered
    /// on open.
    offer: offer::Check,
    /// Progress sync with a server: what to pull and push for this open.
    sync: server_sync::State,
    /// The reading status as this reader loaded or last wrote it, and the
    /// change the page or sheet on its way to the screen makes, sent from
    /// `after_present` once it is there.
    status: ReadStatus,
    /// The next book in the folder, for the end-of-book sheet; filled by
    /// `Books` from an in-memory library index when opened or when a complete
    /// snapshot arrives.
    next_book: Option<verso_core::library::Book>,
    /// What to show once the book closes (`take_leave`).
    leave: Leave,
    /// Reading time for the statistics, written at barriers and checkpoints.
    stats: ReadingTracker,
    /// The book's statistics as this open loaded them; with `stats`'
    /// sittings, what it has read so far.
    stats_saved: verso_core::stats::BookStats,
    /// How the page shown last came, for the statistics.
    stats_turn: Turn,
    /// The app shows something over this screen (`Screen::set_covered`).
    covered: bool,
}
/// Where the reader goes when it closes.
#[derive(Default)]
pub enum Leave {
    /// Back to Home or the Library, wherever the book was opened from.
    #[default]
    Back,
    /// Home, from the end-of-book sheet.
    Home,
    /// The next book in the folder, from the end-of-book sheet.
    Next(Box<verso_core::library::Book>),
}
/// What the bars show beyond the page itself: chapter offsets, reading
/// speed, and the clock and battery as of the last reader redraw.
#[derive(Default)]
struct BarState {
    /// The generation the book was opened with; its text map carries it.
    opened: u64,
    text: Option<Arc<TextMap>>,
    /// Picture-book keep-screen-pages decision made when this open's text map arrived; None until then. Later page counts don't re-evaluate it.
    stable_screen: Option<bool>,
    /// The place whose generated number survives reflow until navigation.
    /// A reopened page may still be waiting for its offset in the text map.
    label_anchor: Option<(Position, Option<u64>)>,
    /// Active hidden character ranges for main progress, ticks and time left,
    /// and hidden pages for main page numbers.
    hidden: reader::hidden::Hidden,
    /// Each page's flow in the current layout (`Reply::Opened`); empty when
    /// every page is main text.
    flows: Vec<u16>,
    /// Where each page starts in the current layout (`Reply::Opened`), for
    /// where left-out Contents entries begin and end mid-page.
    starts: Vec<u16>,
    /// The progress line's chapter ticks, worked out at a draw from the
    /// contents, page count and `text`; None again when one of those changes.
    ticks: Option<Vec<f32>>,
    speed: ReadingSpeed,
    /// The global reading speed across books, updated alongside `speed` so a
    /// freshly seeded book never overwrites the global history with 5 samples.
    global_speed: ReadingSpeed,
    sampler: Sampler,
    /// The next page shown came from a single step (`go`), not a jump.
    stepping: bool,
    /// A sample was added since the global average was last written.
    unsaved_seed: bool,
    clock: Option<verso_core::clock::LocalTime>,
    battery: Option<verso_core::device::Battery>,
    /// Clock and battery are read again at the next draw.
    live_due: bool,
    /// The last draw showed the bare page, with no overlay.
    drawn_bare: bool,
    /// A PDF or comic is open.
    fixed: bool,
    /// The page on screen is a preview in partial layout: the page count,
    /// page numbers and contents are the layout's before, until the full
    /// layout lands, so the bars hide the items built on them.
    pages_stale: bool,
}
impl BarState {
    fn anchor_offset(&self) -> Option<u64> {
        let (position, offset) = self.label_anchor.as_ref()?;
        offset.or_else(|| self.text.as_ref()?.opened.get(&position.0).copied())
    }

    /// Main progress for `page` in basis points (`0..=10_000`), or its raw
    /// progress while no hidden ranges apply.
    pub(super) fn progress(&self, page: &Page) -> u32 {
        self.main_progress(page.progress, page.offset)
    }
    /// Main progress at a raw `progress` (basis points), or at the raw
    /// character `offset` when known.
    pub(super) fn main_progress(&self, progress: u32, offset: Option<u64>) -> u32 {
        verso_core::reader::main_progress(&self.hidden, self.text.as_deref(), progress, offset)
    }
}
/// Where the book's layout stands. The open starts one; new text or page
/// settings start another, and its first page ends it. While one is under
/// way or due (`busy`), page numbers are about to change, so turns, jumps
/// and lookups wait. `trying`: text settings were previewed in the Text
/// sheet or Font list since the last full layout, so closing them lays the
/// book out in full.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LayoutState {
    /// Laid out; nothing under way or due.
    Idle { trying: bool },
    /// Settings changed: the layout goes out at `at`, so quick changes make
    /// one. `running`: the layout before it hasn't replied yet.
    Debouncing { at: Instant, running: bool, trying: bool, notice: Notice },
    /// A layout is under way: the book opening, a relayout, or a preview of
    /// tried text settings.
    Running { trying: bool, notice: Notice },
    /// The full layout after closing the Text sheet, under way without
    /// "Laying out…" unless a page turn (1 or -1) waits for it, made once
    /// the layout lands.
    Finalizing { pending_step: Option<isize> },
}
/// "Laying out…" over the Text sheet, for a preview still under way at
/// `LAYOUT_NOTICE_DELAY`; quick previews never show it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Notice {
    Hidden,
    At(Instant),
    Shown,
}
impl LayoutState {
    /// A layout's reply is awaited.
    fn running(&self) -> bool {
        matches!(self, Self::Running { .. } | Self::Finalizing { .. } | Self::Debouncing { running: true, .. })
    }
    /// When the debounced layout goes out.
    fn due(&self) -> Option<Instant> {
        match self {
            Self::Debouncing { at, .. } => Some(*at),
            _ => None,
        }
    }
    /// A layout is under way or due.
    fn busy(&self) -> bool {
        !matches!(self, Self::Idle { .. })
    }
    fn trying(&self) -> bool {
        match self {
            Self::Idle { trying } | Self::Debouncing { trying, .. } | Self::Running { trying, .. } => *trying,
            Self::Finalizing { .. } => false,
        }
    }
    fn notice(&self) -> Notice {
        match self {
            Self::Debouncing { notice, .. } | Self::Running { notice, .. } => *notice,
            _ => Notice::Hidden,
        }
    }
    #[cfg(test)]
    fn pending_step(&self) -> Option<isize> {
        match self {
            Self::Finalizing { pending_step } => *pending_step,
            _ => None,
        }
    }
    /// New settings: the layout goes out at `at`. One under way is stale
    /// (its pages belong to the old generation), so a turn waiting for a
    /// finalizing layout goes with it.
    fn debounce(&mut self, at: Instant) {
        *self = match *self {
            Self::Idle { trying } => Self::Debouncing { at, running: false, trying, notice: Notice::Hidden },
            Self::Debouncing { running, trying, notice, .. } => Self::Debouncing { at, running, trying, notice },
            Self::Running { trying, notice } => Self::Debouncing { at, running: true, trying, notice },
            Self::Finalizing { .. } => Self::Debouncing { at, running: true, trying: false, notice: Notice::Hidden },
        };
    }
    /// The layout under way replied: no "Laying out…" is due for it, nor a
    /// turn waiting. `full`: the latest layout in full, not a preview.
    fn landed(&mut self, full: bool) {
        let trying = self.trying() && !full;
        *self = match *self {
            Self::Debouncing { at, .. } => Self::Debouncing { at, running: false, trying, notice: Notice::Hidden },
            _ => Self::Idle { trying },
        };
    }
}
/// Highlight requests share the selection reply; this bit keeps their IDs apart.
const HIGHLIGHT_ID: u64 = 1 << 63;
/// A longer selection isn't taken for one word: without spaces it is more
/// likely a passage, and gets the bar.
const LONGEST_WORD: usize = 120;
/// How long after a book's first page the dictionaries' indexes open in the
/// background: past the first page's neighbours and the chapter offsets.
const DICTIONARY_PREPARE_DELAY: std::time::Duration = std::time::Duration::from_secs(2);
/// Delay before showing `"Opening book…"` so cached books land directly on
/// their first page without an intermediate white screen.
const OPENING_NOTICE_DELAY: std::time::Duration = std::time::Duration::from_millis(150);
/// How long text sheet changes wait to be saved: each save is a synced
/// write (up to most of a second on the Kindle), and steppers repeat.
const TEXT_SAVE_DELAY: std::time::Duration = std::time::Duration::from_secs(1);
/// How long a layout over the Text sheet runs before "Laying out…" shows:
/// partial previews (55-145 ms on the Kindle) never show it, full layouts do.
const LAYOUT_NOTICE_DELAY: std::time::Duration = std::time::Duration::from_millis(400);
enum Overlay {
    None,
    Menu(Box<ReaderMenu>),
    Text(Box<TextSheet>),
    PageView(Box<PageViewSheet>),
    Layout(Box<LayoutView>),
    Fonts(Box<FontList>),
    Contents(Box<Contents>),
    Lookup(Box<Lookup>),
    SelectionActions(Box<SelectionActions>),
    Search(Box<SearchView>),
    Highlights(Box<annotations::View>),
    Footnote(Box<Footnote>),
    /// "Remove bookmark and its note?", for a toggle on a page whose
    /// bookmark has a note; true when it came from the menu, which returns.
    RemoveBookmark(Box<ConfirmDelete<bool>>),
    /// After a forward tap on the last page.
    End(Box<EndSheet>),
    /// A held picture, full screen.
    ImageViewer(Box<ImageViewer>),
    /// Installing a module a lookup offered.
    Install(Box<ModuleSheet>),
}
/// Where a reader was when the screen turned, for the one that reopens its
/// book at the new size (`Reader::held_place`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldPlace {
    /// The place read, or where a jump still under way leads.
    pub position: Position,
    /// For a PDF, what `position` names a part of.
    pub parts: Option<pdf::PartsLayout>,
    /// `position` is a jump's.
    pub jump: bool,
    /// Where the back pill leads.
    pub back: Option<Position>,
}
impl Reader {
    pub fn book_id(&self) -> &str {
        &self.id
    }
    #[allow(clippy::too_many_arguments)] // screen services and the restored book state
    pub fn new(
        screen: Rect,
        dpi: u32,
        worker: Rc<Worker>,
        store: Store,
        id: String,
        generation: u64,
        settings: Settings,
        fonts: Vec<FontFace>,
        anchor: Position,
    ) -> Self {
        let mut cache = PageCache::with_max_bytes(crate::PAGE_BUDGET);
        cache.reset(generation);
        let dark = settings.dark_mode;
        let mut refresh = Refresh::new(settings.page_flash);
        refresh.set_dark(settings.dark_page_flash, settings.dark_chapter_flash);
        let now = Instant::now();
        Self {
            settings_seen: store.settings_saves(),
            screen,
            dpi,
            persistence: Writer::new(store.core().clone(), id.clone(), worker.waker()),
            worker,
            store,
            id,
            settings,
            dark,
            fonts,
            metadata: Metadata::default(),
            toc: Arc::default(),
            contents_pending: false,
            page_map: PageMap::default(),
            pages: 0,
            columns: 1,
            target: 0,
            target_part: 0,
            pdf: None,
            saved_pdf: None,
            hide_notes: None,
            hidden_sections: Vec::new(),
            sections_pruned: false,
            cache,
            shown: None,
            refresh,
            overlay: Overlay::None,
            layout: LayoutState::Running { trying: false, notice: Notice::Hidden },
            anchor,
            anchor_held: false,
            anchor_layout: None,
            turn_pending: false,
            turn_direction: None,
            batching: false,
            pending_turn: false,
            turned: false,
            read_on: false,
            save_pending: false,
            save_error: None,
            group: BookGroup::default(),
            unsaved: Unsaved::default(),
            settings_save_at: None,
            error: None,
            opened_at: Some(now),
            opening_notice_at: Some(now + OPENING_NOTICE_DELAY),
            opening_dots: BusyDots::start(now),
            selection: SelectionState::default(),
            dictionary: None,
            language: BookLanguage::default(),
            page_progression: None,
            comic_progression: None,
            book_path: None,
            sync_details: verso_core::sync::Details::default(),
            dictionary_prepare_at: None,
            search: Session::default(),
            search_bar: None,
            search_redraw: None,
            highlight: None,
            preview_bookmarked: false,
            highlight_pending: None,
            highlight_found: None,
            hit_queued: None,
            next_highlight: 0,
            jump: 0,
            next_jump: 0,
            jump_destination: None,
            pending_position: None,
            annotations: annotations::State::default(),
            adjusting: None,
            adjust_pending: false,
            extension: None,
            bars: BarState { opened: generation, live_due: true, ..BarState::default() },
            back: None,
            back_rect: Rect::default(),
            back_touch: false,
            link_pending: None,
            next_link: 0,
            image_pending: None,
            next_image: 0,
            image_touch: false,
            panel_pending: None,
            next_panel: 0,
            panel_touch: false,
            grid_return: None,
            reading_mark: reading_mark::ReadingMarkState::default(),
            offer: offer::Check::default(),
            sync: server_sync::State::default(),
            status: ReadStatus::default(),
            next_book: None,
            leave: Leave::Back,
            stats: ReadingTracker::default(),
            stats_saved: Default::default(),
            stats_turn: Turn::Jump,
            covered: false,
        }
    }
    /// Keeps the reader's place across a turn of the screen (`held_place`).
    pub fn hold_place(&mut self, place: HeldPlace) {
        self.anchor = place.position;
        self.anchor_layout = place.parts;
        self.anchor_held = true;
        // From a layout that is gone (generations start at 1): only the
        // position still says where it is.
        self.back = place.back.map(|position| Origin { position, page: 0, generation: 0, offset: None });
    }
    /// The place to come back to when the screen turns: the page at the new
    /// size can start earlier, so taking that page's start instead would
    /// drift back through the book with each turn. A PDF's pages don't move,
    /// but the parts it cuts them into do. None before a page showed, unless
    /// a jump waits for one.
    pub fn held_place(&self) -> Option<HeldPlace> {
        let jump = if self.jump != 0 { self.jump_destination.as_ref() } else { self.pending_position.as_ref() };
        let position = jump
            .or((self.shown.is_some() || self.anchor_held).then_some(&self.anchor))
            .filter(|position| !position.0.is_empty())?;
        // A jump's part is one of the layout shown.
        let parts = self
            .anchor_layout
            .clone()
            .filter(|_| jump.is_none())
            .or_else(|| self.pdf.is_some().then(|| self.parts_layout(self.active_layout())));
        Some(HeldPlace {
            position: position.clone(),
            parts,
            jump: jump.is_some(),
            back: self.back.as_ref().map(|origin| origin.position.clone()),
        })
    }
    /// The book's saved reading speed and the average carried over from
    /// previous books, for the time-left items.
    pub fn reading_speed(&mut self, book: Option<ReadingSpeed>, global: Option<ReadingSpeed>) {
        self.bars.speed = ReadingSpeed::start(book, global);
        self.bars.global_speed = global.filter(ReadingSpeed::valid).unwrap_or_default();
    }
    /// The book's saved leave-notes-out-of-progress choice (`None` follows
    /// `Settings::hide_notes`).
    pub fn hide_notes(&mut self, hide: Option<bool>) {
        self.hide_notes = hide;
        self.rebuild_hidden();
    }
    /// Toggles the book's own leave-notes-out-of-progress switch, persisting it,
    /// recounting main progress at once, and queueing a position save.
    pub(super) fn set_hide_notes(&mut self, hide: bool) {
        self.hide_notes = Some(hide);
        self.persistence.save_hide_notes(hide);
        self.rebuild_hidden();
        self.save_pending = true;
    }
    /// The book's saved left-out Contents entries.
    pub fn hidden_sections(&mut self, sections: Vec<HiddenSection>) {
        self.hidden_sections = sections;
        self.rebuild_hidden();
    }
    /// Leaves the Contents entry `section` out of progress (`hide`) or
    /// counts it in again: saves the book's list, recounts at once with no
    /// relayout, and queues a position save. False when nothing changed: it
    /// already was, no Contents entry has that position and level, or (once
    /// the text map is known) the entry has no place in the text.
    pub(super) fn set_section_hidden(&mut self, section: &HiddenSection, hide: bool) -> bool {
        let listed = self.hidden_sections.contains(section);
        // A length-0 map (a book with no text) resolves nothing, like one
        // that hasn't arrived yet.
        let resolves = || {
            !section.position.is_empty()
                && self.toc.iter().any(|e| e.position.0 == section.position && e.level == section.level)
                && self.bars.text.as_ref().is_none_or(|t| t.length == 0 || t.starts.contains_key(&section.position))
        };
        if listed == hide || (hide && !resolves()) {
            return false;
        }
        if hide {
            self.hidden_sections.push(section.clone());
        } else {
            self.hidden_sections.retain(|s| s != section);
        }
        self.persistence.save_hidden_sections(self.hidden_sections.clone());
        self.sections_pruned = false;
        self.rebuild_hidden();
        self.save_pending = true;
        true
    }
    /// Whether marked non-linear notes are currently left out of progress:
    /// the book's own value, else the Settings default.
    pub(super) fn effective_hide_notes(&self) -> bool {
        self.hide_notes.unwrap_or(self.settings.hide_notes)
    }
    /// Recomputes `bars.hidden` from the active switch, text map, page flows
    /// and left-out Contents entries, dropping entries that no longer
    /// resolve. When it changes: clears cached chapter ticks, renumbers an
    /// open Contents, updates the menu slider bounds, and asks for the pages
    /// turns now land on. Returns whether `bars.hidden` changed.
    pub(super) fn rebuild_hidden(&mut self) -> bool {
        let (hidden, pruned) =
            reader::hidden::left_out(self.effective_hide_notes(), &self.hidden_sections, &self.laid());
        if let Some(kept) = pruned {
            self.hidden_sections = kept;
            self.sections_pruned = true;
        }
        let changed = self.bars.hidden != hidden;
        if changed {
            self.bars.hidden = hidden;
            self.bars.ticks = None;
            // Skipping turns land elsewhere now.
            self.prefetch_settled();
            let shown_off = self.shown_offset();
            if let Overlay::Contents(contents) = &mut self.overlay {
                let numbering = page_numbering_for(&self.page_map, &self.bars, &self.settings, self.pdf.is_some());
                contents.refresh_labels(
                    numbering,
                    self.bars.text.as_deref(),
                    shown_off,
                    self.target,
                    self.pages,
                    self.bars.pages_stale,
                );
            } else if let Overlay::Menu(menu) = &mut self.overlay
                && !menu.progress.is_dragging()
            {
                menu.progress.value = self.bars.hidden.main_index(self.target, self.pages) as f32;
                menu.progress.max = self.bars.hidden.main_total(self.pages).saturating_sub(1) as f32;
            }
        }
        changed
    }
    /// The open book in its current layout, for what progress leaves out.
    fn laid(&self) -> reader::hidden::Laid<'_> {
        reader::hidden::Laid {
            toc: &self.toc,
            text: self.bars.text.as_deref(),
            flows: &self.bars.flows,
            starts: &self.bars.starts,
            pages: self.pages,
            columns: self.columns as usize,
            fixed: self.pdf.is_some(),
        }
    }
    /// The Contents' notes switch. Refused when nothing would count toward
    /// progress, as on the phone.
    pub(super) fn contents_hide_notes(&mut self, on: bool, cx: &mut EventCx) {
        if on && reader::hidden::hides_all(true, &self.hidden_sections, &self.laid()) {
            if let Overlay::Contents(contents) = &mut self.overlay {
                contents.set_hide_notes(false);
            }
            cx.toast(cx.l10n.t("contents-keep-one").into_owned(), None);
        } else {
            self.set_hide_notes(on);
        }
    }
    /// The Contents' *Leave out of progress* and *Count in progress*, refusing
    /// the last section that counts.
    pub(super) fn contents_leave_out(&mut self, section: &HiddenSection, hide: bool, cx: &mut EventCx) {
        if hide {
            let mut sections = self.hidden_sections.clone();
            sections.push(section.clone());
            if reader::hidden::hides_all(self.effective_hide_notes(), &sections, &self.laid()) {
                cx.toast(cx.l10n.t("contents-keep-one").into_owned(), None);
                return;
            }
        }
        if self.set_section_hidden(section, hide)
            && let Overlay::Contents(contents) = &mut self.overlay
        {
            contents.set_left_out(section, hide);
        }
    }
    /// Asks again for the pages the next turns land on, once the target is on
    /// screen with no turn, jump or layout under way (else they ask anyway).
    pub(super) fn prefetch_settled(&mut self) {
        if !self.pending_turn
            && self.jump == 0
            && !self.layout.running()
            && self.shown.as_ref().is_some_and(|p| p.generation == self.cache.generation && self.is_target(p))
        {
            self.prefetch();
        }
    }
    /// Starts the book's I/O thread: annotations and, when the setting is
    /// on, the KOReader check against `saved`, the state this open loaded.
    pub fn annotations(&mut self, mut book: verso_core::library::Book, saved: &verso_core::store::BookState) {
        self.language.tag = book.metadata.language.clone();
        self.page_progression = book.metadata.page_progression;
        self.comic_progression = (verso_core::library::format::BookFormat::from_path(&book.path)
            == Some(verso_core::library::format::BookFormat::Comic))
        .then_some(book.metadata.page_progression)
        .flatten();
        self.language.title = book.metadata.title.clone();
        self.book_path = Some(book.path.clone());
        self.group = BookGroup::of(&book.path);
        self.sync_details = verso_core::sync::Details::of(&book.path, &book.metadata);
        if book.annotation_id.is_empty() {
            book.annotation_id = book.id.clone();
        }
        // Off, the sidecar isn't even looked at.
        let check = (self.settings.koreader_progress)
            .then(|| verso_core::koreader::metadata_path(&book.path))
            .flatten()
            .map(|path| verso_core::annotations::worker::KoreaderCheck { path, state: saved.clone() });
        self.offer = offer::Check::new(saved, check.is_some());
        self.start_sync(&book.path, saved);
        self.status = ReadStatus::opened(saved);
        self.stats_saved = saved.stats.clone().unwrap_or_default();
        self.persistence.stats_title(verso_core::stats::Title::of(&book));
        self.annotations.service = Some(verso_core::annotations::worker::Worker::new(
            self.store.core().clone(),
            book,
            self.worker.waker(),
            check,
        ));
    }
    /// The book after this one in its folder, for the end-of-book sheet.
    pub fn next_book(&mut self, next: Option<verso_core::library::Book>) {
        self.next_book = next;
    }
    /// The next book currently known for the end-of-book sheet, if any.
    pub fn cached_next_book(&self) -> Option<&verso_core::library::Book> {
        self.next_book.as_ref()
    }
    /// Why the book didn't open (a broken file, a password-protected PDF).
    pub fn open_error(&self) -> Option<&str> {
        self.error.as_deref().filter(|_| self.shown.is_none())
    }
    pub fn generation(&self) -> u64 {
        self.cache.generation
    }
    /// The book's direction itself, whatever the flip-page-turns setting
    /// says: its declared progression, else its language's script. The
    /// two-page decision and the layouts sent to the engine use this, so
    /// turning flipped page turns off cannot make the reader and the
    /// engine disagree about the pages shown.
    pub(super) fn book_rtl(&self) -> bool {
        verso_core::document::book_is_rtl(self.page_progression, &self.book_language())
    }
    /// The font size in pixels at this display's density, as the engine
    /// lays it out.
    pub(super) fn font_px(&self) -> i32 {
        self.settings.typography.font_px(self.dpi as f32)
    }
    /// The page layout this book uses.
    pub(super) fn active_layout(&self) -> PageLayout {
        self.settings.page_layout_for(self.group)
    }
    /// What a PDF's pages are cut into parts for on this screen in `page`.
    fn parts_layout(&self, page: PageLayout) -> pdf::PartsLayout {
        pdf::PartsLayout { screen: (self.screen.w as u32, self.screen.h as u32), page }
    }
    /// Whether this screen shows two pages for the current settings, book
    /// and screen: `PageLayout::effective_two_pages` with this reader's
    /// direction, font and size. A PDF or comic always shows one.
    pub(super) fn two_pages_now(&self) -> bool {
        self.pdf.is_none()
            && self.active_layout().effective_two_pages(self.screen.w, self.screen.h, self.font_px(), self.book_rtl())
    }
    /// Whether this book reads right-to-left (tap zones, swipes, wipe animation).
    /// A comic's direction is the sheet's override, else ComicInfo's; a
    /// book's is `book_rtl`, behind the flip-page-turns setting.
    pub(super) fn is_rtl(&self) -> bool {
        if !self.settings.rtl_page_turns {
            return false;
        }
        if self.kind() == BookKind::Comic {
            let declared = self.pdf.as_ref().and_then(|v| v.direction).or(self.comic_progression);
            return matches!(declared, Some(verso_core::library::PageProgression::Rtl));
        }
        self.book_rtl()
    }
    /// The interface font or language changed and this reader was kept
    /// through the rebuild: its sheets and menus were placed in the old font,
    /// so they close. The page and its layout stay. The bars still up are
    /// built again.
    pub fn interface_changed(&mut self, t: &Theme) {
        if self.trying_text() {
            self.close_text();
        }
        self.overlay = Overlay::None;
        let l10n = self.store.l10n();
        if let Some(bar) = &mut self.search_bar {
            let folded = bar.folded();
            *bar = SearchBar::new(t, self.screen, l10n);
            bar.set_folded(folded);
        }
        if let Some(bar) = &mut self.extension {
            *bar = annotations::ExtendBar::new(t, self.screen, l10n, self.adjusting.is_some());
        }
    }
    /// For the rebuild test in `books/tests`: shows the search bar, as a
    /// hit opened from search does.
    #[cfg(test)]
    pub(crate) fn show_search_bar(&mut self, t: &Theme) {
        self.search_bar = Some(SearchBar::new(t, self.screen, self.store.l10n()));
    }
    /// The search bar's Results label when the bar is up.
    #[cfg(test)]
    pub(crate) fn kept_text(&self) -> Option<String> {
        self.search_bar.as_ref().map(|b| b.results_label().to_owned())
    }
    /// What to show after this reader closed: Home, the Library or the next
    /// book. Asked once, by the screen that opened the book.
    pub fn take_leave(&mut self) -> Leave {
        std::mem::take(&mut self.leave)
    }
}
fn file_title(path: &std::path::Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The reader's own sheets, for `screens/fit_tests.rs`.
#[cfg(test)]
pub(super) fn fit_samples(
    t: &Theme,
    screen: Rect,
    text: &mut crate::gfx::TextRenderer,
    l10n: L10n,
) -> Vec<crate::ui::fit::Parts> {
    let mut samples = end::fit_samples(t, screen, l10n);
    samples.extend(offer::fit_samples(t, screen, l10n));
    samples.extend(SearchBar::new(t, screen, l10n).fit_samples(t, text));
    samples.extend(layout::fit_samples(t, screen, text, l10n));
    samples
}

#[cfg(test)]
mod tests;
