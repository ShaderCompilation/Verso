//! What the reader session hands over the bridge: the screen it draws for,
//! layouts, contents, pages and events.

use verso_core::annotations::Kind as CoreAnnotationKind;
use verso_core::annotations::mark::{Color as CoreHighlightColor, Style as CoreHighlightStyle};
use verso_core::document::ThemeColors;
use verso_core::gfx::Color;

use crate::error::MobileError;
use crate::settings::Theme;

/// The longest side a page may have, in pixels.
const MAX_SIDE: u32 = 8192;

/// The page area in device pixels, and its density.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderScreen {
    pub width: u32,
    pub height: u32,
    /// Turns point sizes and millimetre margins into pixels. The first book
    /// opened sets it for as long as the app runs.
    pub dpi: u32,
    /// The app draws the header above the page area, beside the camera, so
    /// pages are laid out as if the header were off.
    pub header_outside: bool,
}

impl ReaderScreen {
    pub(crate) fn check(self) -> Result<(), MobileError> {
        let side = 1..=MAX_SIDE;
        if side.contains(&self.width) && side.contains(&self.height) && (50..=2000).contains(&self.dpi) {
            return Ok(());
        }
        Err(MobileError::InvalidInput { message: format!("reader screen {self:?}") })
    }

    /// Bytes in one RGBA page.
    pub(crate) fn page_bytes(self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

/// This book's reading direction. Automatic follows the book's own declared
/// progression, else its language's script.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum ReadingDirection {
    #[default]
    Automatic,
    LeftToRight,
    RightToLeft,
}

impl ReadingDirection {
    pub(super) fn progression(self) -> Option<verso_core::library::PageProgression> {
        match self {
            Self::Automatic => None,
            Self::LeftToRight => Some(verso_core::library::PageProgression::Ltr),
            Self::RightToLeft => Some(verso_core::library::PageProgression::Rtl),
        }
    }

    pub(super) fn of(progression: Option<verso_core::library::PageProgression>) -> Self {
        match progression {
            None => Self::Automatic,
            Some(verso_core::library::PageProgression::Ltr) => Self::LeftToRight,
            Some(verso_core::library::PageProgression::Rtl) => Self::RightToLeft,
        }
    }
}

/// The book as laid out now. Page numbers count from 0 and hold for this
/// generation only.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderLayout {
    pub generation: u64,
    pub title: String,
    pub authors: String,
    pub pages: u32,
    /// Pages that count toward progress (main pages) in this layout.
    pub main_pages: u32,
    /// Pages in the active page numbering (screen pages, or publisher/generated book pages).
    pub numbered_pages: u32,
    /// Book pages side by side on each page: 2 with two pages, else 1.
    pub columns: u32,
    /// A PDF or comic: text settings and themes don't apply.
    pub fixed: bool,
    /// Active view settings for a fixed-page book; `None` for reflowable books.
    pub fixed_view: Option<crate::settings::FixedPageView>,
    /// True when this fixed-page book has its own saved override instead of
    /// following the shared PDF and comic defaults.
    pub fixed_customized: bool,
    /// The book turns pages right to left now: its direction override or
    /// its own direction. Page-turn taps, swipes and progress follow this.
    pub rtl: bool,
    /// The reading direction chosen for this book.
    pub direction: ReadingDirection,
    /// The book's own right-to-left direction when `direction` is Automatic.
    pub auto_rtl: bool,
    /// The book's language tag: metadata or detection, empty when unknown.
    pub language: String,
    /// The book has embedded fonts of its own: "Publisher font" is offered
    /// only then. A saved publisher font stays saved without them.
    pub publisher_fonts: bool,
    /// The colours pages are drawn in, as 0xAARRGGBB.
    pub text_color: u32,
    pub background_color: u32,
}

/// Values for the phone's reading furniture: header and footer items, both
/// progress fractions, chapter ticks and time left. Kotlin words and lays them out.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderChrome {
    pub generation: u64,
    pub title: String,
    pub authors: String,
    pub chapter: String,
    /// Current raw screen page (0-based) and the layout's page count.
    pub page: u32,
    pub pages: u32,
    /// The current page's number in the active numbering, and page and total.
    pub page_label: String,
    pub page_total_label: String,
    /// The current page's place in its chapter, and the chapter's main page count.
    pub chapter_page: u32,
    pub chapter_pages: u32,
    /// Pages left in the current chapter and in the book, after this page.
    pub pages_left_chapter: u32,
    pub pages_left_book: u32,
    /// Minutes left in the chapter and book: measured from speed, else one and a half minutes a page.
    pub chapter_minutes: u32,
    pub book_minutes: u32,
    /// Whole-book percentage (0..=100) and progress fractions in basis points.
    pub percent: u32,
    pub book_progress: u32,
    pub chapter_progress: u32,
    /// Chapter starts along the book in basis points (0..=10_000), for the progress bar's ticks.
    pub ticks: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ContentsEntry {
    pub title: String,
    pub level: u32,
    pub page: u32,
    /// For `go_to_position`.
    pub position: String,
    /// Index of the enclosing entry in `entries`; `None` at the top level.
    pub parent: Option<u32>,
    /// Whether entries sit under it.
    pub has_children: bool,
    /// The page number shown for it: main page number, or `"[i]"` on an excluded page.
    pub label: String,
    /// This entry is in the book's left-out list.
    pub left_out: bool,
    /// Its page counts toward progress now.
    pub counted: bool,
}

/// The table of contents, with the layout's page numbers.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderContents {
    pub generation: u64,
    /// A huge book's contents are still being worked out and follow.
    pub pending: bool,
    pub entries: Vec<ContentsEntry>,
    /// Pages that count toward progress.
    pub main_pages: u32,
    /// Marked notes are left out of progress now (the book's choice or the default).
    pub hide_notes: bool,
    /// The book has marked non-linear notes that can be left out (not fixed).
    pub hide_notes_available: bool,
}

/// What changing what counts toward progress did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ExclusionChange {
    /// The book's state changed; `Contents`, `Layout` and `Page` events follow.
    Changed,
    /// It already was that way, or nothing changed.
    Unchanged,
    /// The change would leave no page counting toward progress.
    RefusedLast,
    /// Fixed pages have no exclusions, the entry doesn't resolve, or the book has no marked notes.
    Unavailable,
}

/// A drawn page, without its pixels.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderPage {
    pub generation: u64,
    /// Grows whenever this page's pixels are drawn again (a new contrast or
    /// annotation paint), so the same page can be told apart.
    pub revision: u64,
    pub page: u32,
    /// The part of a PDF page, of `parts`; books have one.
    pub part: u32,
    pub parts: u32,
    /// Main progress in basis points (`0..=10_000`).
    pub progress: u32,
    /// The percentage to show: 100 from the last main page on.
    pub percent: u32,
    /// The page number shown: `"12 / 340"`, or `"[1 / 5]"` on an excluded page.
    pub label: String,
    /// True when this page is left out of progress (marked notes or a left-out section).
    pub excluded: bool,
    /// The last page that counts, or the book's last: a forward turn from here
    /// (on a fixed page, from its last step) brings `EndReached`, not a page;
    /// past the last that counts, only when the book is finished.
    pub at_end: bool,
}

/// One finish made in this reading session, for taking back just that one:
/// with `ReaderSession::undo_finish` while the book is open, and with
/// `Library::undo_finish` once `Closed` came.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FinishUndo {
    pub book_id: String,
    /// When the book was marked finished (Unix seconds).
    pub finished_at: u64,
    /// The earlier finish of the re-read this one ended; None for a first read.
    pub reread_since: Option<u64>,
}

/// Extractable text of the displayed page in logical reading order, for
/// TalkBack and accessible text selection.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderPageText {
    pub generation: u64,
    pub page: u32,
    pub part: u32,
    /// True when the page's progression is right to left.
    pub rtl: bool,
    /// Paragraph-separated text in logical reading order; empty when unavailable.
    pub text: String,
    /// True when the page holds at least one image (distinguishes image-only
    /// pages from blank ones when `text` is empty).
    pub has_images: bool,
    /// True when this is a fixed-layout page (PDF or comic).
    pub fixed: bool,
    /// True when the text was cut at the extraction bound.
    pub truncated: bool,
}

/// A preview's opaque RGBA pixels, without row padding. A page's are lent
/// (`LentPixels`).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PagePixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Why a book didn't open. Kotlin words it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ReaderFailure {
    /// DRM-protected.
    Drm,
    /// A PDF that needs a password.
    Password,
    /// The file is gone.
    Missing,
    /// The engine can't read the file.
    Damaged,
    /// Its saved place can't be read, so it isn't written over.
    StateUnreadable,
    /// The book engine didn't start.
    Engine,
    /// A linked book's file isn't in its folder any more.
    LinkedMissing,
    /// Android no longer lets Verso read the linked folder.
    LinkedAccess,
    /// A linked book's file changed since it was listed: list its folder again.
    LinkedChanged,
    /// The linked folder's storage or provider failed or doesn't answer.
    LinkedUnavailable,
    /// A linked book that must be copied while open doesn't fit.
    LinkedNoSpace,
}

/// How a highlight marks its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum HighlightStyle {
    #[default]
    Highlight,
    Underline,
    Strikethrough,
}

impl From<HighlightStyle> for CoreHighlightStyle {
    fn from(value: HighlightStyle) -> Self {
        match value {
            HighlightStyle::Highlight => Self::Highlight,
            HighlightStyle::Underline => Self::Underline,
            HighlightStyle::Strikethrough => Self::Strikethrough,
        }
    }
}

impl From<CoreHighlightStyle> for HighlightStyle {
    fn from(value: CoreHighlightStyle) -> Self {
        match value {
            CoreHighlightStyle::Highlight => Self::Highlight,
            CoreHighlightStyle::Underline => Self::Underline,
            CoreHighlightStyle::Strikethrough => Self::Strikethrough,
        }
    }
}

/// A highlight's colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum HighlightColor {
    #[default]
    Yellow,
    Orange,
    Blue,
    Pink,
    Green,
}

impl From<HighlightColor> for CoreHighlightColor {
    fn from(value: HighlightColor) -> Self {
        match value {
            HighlightColor::Yellow => Self::Yellow,
            HighlightColor::Orange => Self::Orange,
            HighlightColor::Blue => Self::Blue,
            HighlightColor::Pink => Self::Pink,
            HighlightColor::Green => Self::Green,
        }
    }
}

impl From<CoreHighlightColor> for HighlightColor {
    fn from(value: CoreHighlightColor) -> Self {
        match value {
            CoreHighlightColor::Yellow => Self::Yellow,
            CoreHighlightColor::Orange => Self::Orange,
            CoreHighlightColor::Blue => Self::Blue,
            CoreHighlightColor::Pink => Self::Pink,
            CoreHighlightColor::Green => Self::Green,
        }
    }
}

/// Whether a saved annotation is a highlight or a page bookmark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum AnnotationKind {
    Highlight,
    Bookmark,
}

impl From<CoreAnnotationKind> for AnnotationKind {
    fn from(value: CoreAnnotationKind) -> Self {
        match value {
            CoreAnnotationKind::Highlight => Self::Highlight,
            CoreAnnotationKind::Bookmark => Self::Bookmark,
        }
    }
}

/// One highlight or page bookmark in the open book's list.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AnnotationItem {
    pub id: String,
    pub kind: AnnotationKind,
    pub style: HighlightStyle,
    pub color: HighlightColor,
    /// Highlighted text, or a bookmark's opening words (empty on a textless page).
    pub quotation: String,
    pub note: Option<String>,
    pub chapter: String,
    /// Creation time converted to local wall-clock time, to the minute.
    pub created: String,
    /// 0-based start page in the current layout, or `None` while resolving / unresolved.
    pub page: Option<u32>,
    /// 0-based last page covered by a multi-page highlight, or `None` while resolving / unresolved.
    pub last_page: Option<u32>,
    /// The start page's number as the footer shows it in the active numbering
    /// (screen pages, publisher pages or generated book pages); `None` until
    /// the entry resolves or when the numbering can't name the page yet.
    pub page_label: Option<String>,
    /// The same for `last_page`, when it is another page and its label is known.
    pub last_page_label: Option<String>,
    /// Start position for `go_to_position`.
    pub start_position: String,
    pub end_position: String,
}

/// The open book's highlights and bookmarks in reading order (unresolved last).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AnnotationsSnapshot {
    pub generation: u64,
    pub ready: bool,
    pub resolving: bool,
    pub items: Vec<AnnotationItem>,
    /// Sorted, deduplicated 0-based pages with a bookmark in the current layout.
    pub bookmarked_pages: Vec<u32>,
    pub can_export: bool,
}

/// What toggling the bookmark on a page did or needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum BookmarkToggle {
    /// Asked the engine for the page's opening words; the bookmark arrives as an `Annotations` event.
    Requested,
    /// Removed every bookmark on the page.
    Removed,
    /// A bookmark on the page has a note: ask the reader and call again with `confirmed = true`.
    ConfirmNote,
    /// Annotations or the layout aren't ready, or a save is still running.
    NotReady,
}

/// A rectangle in page pixels (0, 0 at the page's top-left).
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SelectionRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Which end of a selection a handle drag moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SelectionHandle {
    Start,
    End,
}

/// A precise adjustment action on the active selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SelectionAdjust {
    ExtendWord,
    ShortenWord,
    SelectSentence,
    ShowStart,
    ShowEnd,
    ContinueNextPage,
}

/// Selectable words on the displayed page for More → Select text.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderPageWords {
    pub generation: u64,
    pub page: u32,
    pub words: Vec<String>,
}

/// Where a selection handle attaches to its line, derived in Rust so the UI
/// doesn't duplicate the edge and RTL rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SelectionHandleGeometry {
    /// The point on the line a drag adjusts (page pixels).
    pub anchor_x: i32,
    pub anchor_y: i32,
    /// The logical edge x where the handle's dot sits (page pixels).
    pub edge_x: i32,
    /// The line's top for the start handle, or bottom for the end handle.
    pub edge_y: i32,
    /// True for the start handle above its line; false for the end below it.
    pub above: bool,
    /// False when the handle's endpoint is on another page.
    pub visible: bool,
    /// Whether the endpoint was laid out right to left.
    pub rtl: bool,
}

/// The active temporary selection on the current page, in page pixels.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderSelection {
    pub generation: u64,
    /// The page whose coordinates `rects` and handles use.
    pub page: u32,
    pub text: String,
    /// The selected line rectangles on `page`, in reading order.
    pub rects: Vec<SelectionRect>,
    pub start_visible: bool,
    pub end_visible: bool,
    pub start_rtl: bool,
    pub end_rtl: bool,
    pub start_position: String,
    pub end_position: String,
    /// Where the selection starts, which may be an earlier page.
    pub start_page: u32,
    /// Where the selection ends (inclusive), which may be a later page.
    pub end_page: u32,
    /// Whether `ShortenWord` can shorten the selection (more than one word).
    pub can_shorten: bool,
    pub start_handle: SelectionHandleGeometry,
    pub end_handle: SelectionHandleGeometry,
    /// Whether `highlight_selection` can save it as a highlight now.
    pub can_save: bool,
}

/// One match from book search, with the text around it in the same block.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SearchMatch {
    /// 0-based page in the search's layout.
    pub page: u32,
    /// The page number shown in results: main number, or `"[i]"` when excluded.
    pub label: String,
    /// True when the hit's page is left out of progress.
    pub excluded: bool,
    /// The chapter the page is in, or empty when the book has no contents entry.
    pub chapter: String,
    pub before: String,
    pub matched: String,
    pub after: String,
    /// The match's start and end positions, for `go_to_position`.
    pub start_position: String,
    pub end_position: String,
}

/// A search's state after the latest batch (or when it started or was cleared).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SearchSnapshot {
    /// Grows with each search or clear; replies for an older id are dropped.
    pub id: u64,
    /// The layout generation the hits belong to.
    pub generation: u64,
    pub query: String,
    /// All matches found so far, in reading order.
    pub matches: Vec<SearchMatch>,
    pub searching: bool,
    /// The search ended (finished, hit its limit, failed or was cleared).
    pub done: bool,
    /// Stopped at the engine's hit limit.
    pub limited: bool,
    pub searched_pages: u32,
    pub pages: u32,
    pub error: Option<String>,
}

/// The opened search hit's line rectangles on its page.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SearchHitMark {
    /// The search this mark belongs to.
    pub search_id: u64,
    /// The match's index in the search's results.
    pub index: u32,
    /// The layout generation the rectangles belong to.
    pub generation: u64,
    /// 0-based page the rectangles are on.
    pub page: u32,
    /// The part of a PDF page, 0 for books.
    pub part: u32,
    /// The rectangles are in 10,000ths of the page's width and height, to be
    /// placed where the page is drawn, as in Continuous.
    pub of_page: bool,
    /// The matched text's rectangles in screen pixels, unless `of_page`.
    pub rects: Vec<SelectionRect>,
}

/// What one tap on the displayed page hit, in the order a tap is handled.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ReaderTap {
    /// A painted highlight is under the tap; open its menu.
    Highlight { id: String },
    /// A link is under the tap; its event follows.
    Link,
    /// Neither: the tap belongs to the page's zones.
    None,
}

/// A book footnote to show over the page its marker is on.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderFootnote {
    /// The marker's text without brackets: "12", "*", or a linked phrase.
    pub label: String,
    /// The note's text, one entry per paragraph.
    pub paragraphs: Vec<String>,
    /// Where the note sits in the book, for `go_to_position`.
    pub target_position: String,
}

/// A decoded page image, opaque RGBA without row padding.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Current viewport geometry and fractional pan for a fixed-page book.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct FixedViewport {
    pub generation: u64,
    pub page: u32,
    pub base_scale: f32,
    pub scale: f32,
    pub page_width: f32,
    pub page_height: f32,
    pub travel_x: f32,
    pub travel_y: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub cols: u32,
    pub rows: u32,
    pub view_index: u32,
    pub view_count: u32,
    pub zoom: u32,
    pub can_fit_width: bool,
    pub draw_x: i32,
    pub draw_y: i32,
    pub draw_width: i32,
    pub draw_height: i32,
    /// True when this fixed-page book is in Continuous scrolling mode.
    pub continuous: bool,
    /// Leading page's slot height (page height + gap) in viewport pixels.
    pub slot_height: f32,
    /// In Continuous, names the place: a new one replaces the screen's own,
    /// and the same one again tells only of the page. `move_fixed_place` takes
    /// it back.
    pub place_id: u64,
    /// The zoom this place belongs to: it can only be shown with a `FixedArea`
    /// of the same one.
    pub zoom_id: u64,
}

/// What is drawn of a Continuous fixed-page book: a stretch of its pages larger
/// than the screen. To show a place (`FixedViewport::page`, `pan_x`, `pan_y`),
/// the row `top + pan_y * slot_height` of its page goes to the viewport's top,
/// so another place in it only moves it. Its pixels come from `area_pixels`.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FixedArea {
    /// Names it in `area_pixels` and `presented_place`; later ones are higher.
    pub id: u64,
    pub generation: u64,
    pub zoom_id: u64,
    pub width: u32,
    pub height: u32,
    /// The part of the screen the pages show in, between the bars.
    pub view_left: i32,
    pub view_top: i32,
    pub view_width: i32,
    pub view_height: i32,
    /// ARGB: outside that part, and between and beside the pages in it.
    pub margin_color: u32,
    pub gap_color: u32,
    /// How many pages the book has: scrolling ends with the last one.
    pub book_pages: u32,
    /// The drawn pages in order, and one more at either end.
    pub pages: Vec<FixedAreaPage>,
}

/// One page of a `FixedArea`, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct FixedAreaPage {
    pub page: u32,
    /// The page's top from the area's first row; negative above it.
    pub top: f32,
    /// From this page's top to the next one's.
    pub slot_height: f32,
    pub width: f32,
    pub height: f32,
    /// How far the page moves sideways: `pan_x` 1 shows its right edge.
    pub travel_x: f32,
    /// The drawn part starts at the area's left edge and this row, and this far
    /// into the page's width. Its height is 0 when none of the page is drawn.
    pub drawn_x: i32,
    pub drawn_top: i32,
    pub drawn_width: i32,
    pub drawn_height: i32,
}

/// Events returned by `ReaderSession::drain`.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum ReaderEvent {
    /// A layout is ready; its first page follows.
    Layout {
        layout: ReaderLayout,
    },
    Contents {
        contents: ReaderContents,
    },
    /// The target page is drawn. It comes again when its progress changed or
    /// its pixels were drawn again under a higher `revision`.
    Page {
        page: ReaderPage,
    },
    /// Updated zoom/pan/stop geometry for the displayed fixed page.
    FixedViewport {
        viewport: FixedViewport,
    },
    /// More of a Continuous fixed-page book is drawn. `area_pixels` gives its
    /// pixels; the last `FixedViewport` says which place to show.
    FixedArea {
        area: FixedArea,
    },
    /// Feedback after stepping between overlapping views within one fixed page.
    FixedViewStep {
        page: u32,
        view: u32,
        views: u32,
    },
    /// This session marked the book finished: the reader read onto its last
    /// counted page, or went forward from it.
    Finished {
        undo: FinishUndo,
    },
    /// The reader went forward from the end, so the finish screen should open:
    /// a turn from the last page or its last step, or a separate pull after
    /// settling at the end in Continuous. Once for each such advance, after
    /// `Finished` if it marked the book. `notes_follow`: `continue_to_notes`
    /// has pages to show.
    EndReached {
        notes_follow: bool,
    },
    /// The current passage laid out with unsaved text settings, in answer to
    /// `preview_typography` and carrying its `request_id`. A preview is never
    /// presented, cached or saved: it changes nothing of the reader.
    Preview {
        request_id: u64,
        pixels: PagePixels,
    },
    /// The current page's reading furniture values changed (page, numbering,
    /// exclusions or phone layout settings).
    Chrome {
        chrome: ReaderChrome,
    },
    /// A page beside the target is drawn (`neighbour`).
    NeighbourReady {
        page: ReaderPage,
    },
    /// Accessible text for the displayed page, fresh for `(generation, page, part)`.
    PageTextReady {
        text: ReaderPageText,
    },
    /// The book's highlights and bookmarks loaded, resolved, or changed.
    Annotations {
        annotations: AnnotationsSnapshot,
    },
    /// The temporary selection was made, changed, or cleared.
    Selection {
        selection: Option<ReaderSelection>,
    },
    /// A saved highlight's range is being adjusted (`Some`), or the edit
    /// ended — saved, cancelled, or dropped by a relayout (`None`).
    HighlightAdjust {
        id: Option<String>,
    },
    /// Selectable words for the displayed page (for More → Select text).
    PageWordsReady {
        words: ReaderPageWords,
    },
    /// Search state changed: started, a batch of matches arrived, finished or
    /// was cleared. Snapshots are cumulative and carry the search `id`.
    Search {
        search: SearchSnapshot,
    },
    /// The opened search hit's rectangles on its page are ready to mark.
    SearchHit {
        hit: SearchHitMark,
    },
    /// A tapped link points at a footnote; show it over the page.
    Footnote {
        footnote: ReaderFootnote,
    },
    /// A tapped link leaves the book; Kotlin may ask and open `url`.
    ExternalLink {
        url: String,
    },
    /// A tapped link jumps inside the book; a `Page` follows at `position`.
    LinkJump {
        position: String,
    },
    /// What another device's newer position is now for the open book; None once
    /// it was answered or doesn't count any more.
    SyncOffer {
        offer: Option<ReaderSyncOffer>,
    },
    /// The back stack changed: `go_back()` can return to where a jump left.
    Back {
        can_go_back: bool,
    },
    /// An inspected page image decoded to opaque RGBA pixels.
    Image {
        image: ReaderImage,
    },
    /// The image couldn't be decoded.
    ImageFailed {
        detail: String,
    },
    /// Loading the book's annotations failed; nothing can be saved.
    AnnotationsLoadFailed {
        detail: String,
    },
    /// An annotation save (or retry) committed durably to disk.
    AnnotationsSaved,
    /// Saving annotations failed; the snapshot stays pending for retry or flush.
    AnnotationsSaveFailed {
        detail: String,
    },
    /// Reading the page's opening words for a new bookmark failed.
    BookmarkFailed {
        detail: String,
    },
    /// Markdown export wrote the file at `path`.
    AnnotationsExported {
        path: String,
    },
    /// Markdown export failed.
    AnnotationsExportFailed {
        detail: String,
    },
    /// The book didn't open; `Closed` follows. `detail` is for the log.
    OpenFailed {
        reason: ReaderFailure,
        detail: String,
    },
    /// A layout or jump failed; the book stays open.
    Failed {
        detail: String,
    },
    /// The target page couldn't be drawn; the target is the page before it.
    PageFailed {
        page: u32,
        detail: String,
    },
    /// The place couldn't be saved; it is tried again at the next flush.
    SaveFailed {
        detail: String,
    },
    SaveRecovered,
    /// `background`'s saves are written, or failed.
    Flushed {
        request_id: u64,
        saved: bool,
    },
    /// The session ended and another book can open.
    Closed {
        saved: bool,
    },
    /// The book thread or the session's own died; `Closed` follows.
    WorkerGone,
}

/// How another device's newer position reaches the reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SyncOfferForm {
    /// It came before the reader did anything: a card asks.
    Card,
    /// It came later: a small pill offers it.
    Pill,
    /// The reader was moved there. `go_back` returns to where it was.
    Moved,
}

/// Another device's newer position in the open book.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderSyncOffer {
    pub form: SyncOfferForm,
    /// The device's name as the server has it; may be empty.
    pub device: String,
    /// Unix seconds, by the server's clock; 0 when it gave no time.
    pub left_at: u64,
    /// Where its page is in the book, in basis points of its main pages.
    pub progress: u32,
    /// Its page in the phone's page numbering.
    pub label: Option<String>,
    /// The page shown here, or after a move the page it left.
    pub from_label: Option<String>,
}

/// Why the reader jumps to a position, which decides what the return
/// history keeps of the place it leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ReaderJump {
    /// Contents, chapter arrows, the slider or Go to page: consecutive seeks
    /// keep one place until a page is turned.
    Seek,
    /// A link in the book.
    Link,
    /// A footnote or other reference opened in the book.
    Reference,
    /// A saved passage: a highlight, note or bookmark.
    Passage,
    /// A place from another device.
    Sync,
}

/// The return history of the open book, for the Return button.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReturnHistory {
    /// Places remembered, at most 50.
    pub places: u32,
    /// The newest place's page in the current layout; `None` when there is no
    /// place, or for the moment after a relayout until it is found again.
    pub page: Option<u32>,
    /// The newest place's page label in the active numbering; `None` only when
    /// there is no place or a relayout is still finding its page. A `Back`
    /// event follows once it is known.
    pub label: Option<String>,
    /// Pages turned since the last jump or return.
    pub turns: u32,
}

/// The colours a theme draws books in; `None` is the engine's black on white.
/// Themes other than Light and Sepia override the book's own CSS text and link
/// colours so their own text and link colours stay readable; Light and Sepia
/// leave book CSS alone.
pub(super) fn theme_colors(theme: Theme) -> Option<ThemeColors> {
    let color = |[r, g, b]: [u8; 3]| Color { r, g, b };
    let colour = |text: [u8; 3], background: [u8; 3], link: [u8; 3]| {
        Some(ThemeColors {
            text: color(text),
            background: color(background),
            link: Some(color(link)),
            override_book: true,
        })
    };
    match theme {
        Theme::Light => None,
        Theme::Sepia => Some(ThemeColors {
            text: color([0x4A, 0x38, 0x28]),
            background: color([0xF6, 0xEC, 0xD9]),
            link: None,
            override_book: false,
        }),
        Theme::Dark => Some(ThemeColors {
            text: color([0xD1, 0xD5, 0xDE]),
            // The app's own dark background in its Modern theme.
            background: color([0x14, 0x19, 0x26]),
            link: Some(color([0x8A, 0xB4, 0xF8])),
            override_book: true,
        }),
        Theme::Black => Some(ThemeColors {
            text: color([0xC4, 0xC4, 0xC4]),
            background: color([0, 0, 0]),
            link: Some(color([0x7C, 0xA6, 0xE8])),
            override_book: true,
        }),
        Theme::NordLight => colour([0x2E, 0x34, 0x40], [0xEC, 0xEF, 0xF4], [0x4D, 0x66, 0x86]),
        Theme::Nord => colour([0xD8, 0xDE, 0xE9], [0x2E, 0x34, 0x40], [0x88, 0xC0, 0xD0]),
        Theme::DraculaAlucard => colour([0x1F, 0x1F, 0x1F], [0xFF, 0xFB, 0xEB], [0x64, 0x4A, 0xC9]),
        Theme::Dracula => colour([0xF8, 0xF8, 0xF2], [0x28, 0x2A, 0x36], [0xBD, 0x93, 0xF9]),
        Theme::GithubLight => colour([0x1F, 0x23, 0x28], [0xFF, 0xFF, 0xFF], [0x09, 0x69, 0xDA]),
        Theme::GithubDark => colour([0xF0, 0xF6, 0xFC], [0x0D, 0x11, 0x17], [0x44, 0x93, 0xF8]),
        Theme::TokyoNightLight => colour([0x34, 0x3B, 0x59], [0xE6, 0xE7, 0xED], [0x29, 0x59, 0xAA]),
        // The theme's own link #6183bb gives 4.45:1 here; this gives 4.50.
        Theme::TokyoNight => colour([0xA9, 0xB1, 0xD6], [0x1A, 0x1B, 0x26], [0x61, 0x84, 0xBC]),
    }
}

pub(super) fn argb(color: Color) -> u32 {
    u32::from_be_bytes([0xFF, color.r, color.g, color.b])
}
