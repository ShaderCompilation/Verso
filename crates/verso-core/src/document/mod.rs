//! Books. The rest of the app talks to the `Document` trait and never to an
//! engine directly: crengine lays out books, MuPDF draws PDFs (`pdf`).
//!
//! `crengine` owns the C++ wrapper and `fonts.list` registration cache (every
//! discovered font must register so crengine's `font_list_hash` stays stable
//! across runs); `thread` serializes all engine work on `verso-book`;
//! `background` is the trait an app's background process implements to warm
//! `.cr3` layouts in crengine's disk cache.
//!
//! Page labels resolve through `PageNumbering`, built in one place
//! (`Reader::page_numbering` / `notes_numbering`): publisher page list
//! first, then generated pages (`StablePages`: one page per N characters,
//! a division on text offsets, so no labels move with the layout), then
//! screen pages. A point with no known offset shows no generated label.

pub mod background;
mod crengine;
pub mod pdf;
pub mod thread;
pub mod typography;

use std::path::PathBuf;

use anyhow::Result;

use crate::reader::hidden::Hidden;

use crate::document::typography::{TextShaping, Typography};
use crate::page_layout::{PageLayout, PageNumbers};
use crate::paths::CorePaths;
pub use crengine::{CreDocument, CreEngine};

/// One link rectangle on a rendered page, for tap hit-testing (`Command::Link`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageLink {
    /// The link's index on the page, for `CreDocument::link`.
    pub id: usize,
    pub rect: crate::geom::Rect,
    /// True when the link leaves the book (`http://`, `https://`, `mailto:`, `tel:`).
    pub external: bool,
}

/// Current page's metadata collected in a single engine snapshot.
pub struct PageInfo {
    pub page: usize,
    pub position: Position,
    pub progress: u32,
    pub offset: Option<u64>,
    pub has_images: bool,
    /// A PDF page shown as a panel (Panels view on a comic).
    pub panels: bool,
    /// A PDF page shown as a Grid quarter (Grid view, Panels off).
    pub grid: bool,
    pub links: Vec<PageLink>,
    /// Where each image is drawn; the index is the image's number for
    /// `CreDocument::image`.
    pub images: Vec<crate::geom::Rect>,
}

/// The most pixels an image decodes to for the viewer: 4 MiB as gray,
/// 12 MiB as RGB. Larger raster images are averaged down to fit.
pub const MAX_IMAGE_PIXELS: u32 = 4_000_000;

/// A book image decoded for the image viewer, on opaque white paper.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewerImage {
    pub width: u32,
    pub height: u32,
    pub pixels: ViewerPixels,
}

/// Packed rows: one byte a pixel on gray panels, three (RGB) on color ones.
#[derive(Clone, Debug, PartialEq)]
pub enum ViewerPixels {
    Gray8(Vec<u8>),
    Rgb8(Vec<u8>),
}

/// Why a book can't be opened although its file may be whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A DRM-protected EPUB.
    Drm,
    /// A PDF that needs a password.
    Password,
    /// A linked book that changed since it was added.
    Changed,
}

impl Refused {
    /// The reason in `error`, when it is one of these.
    pub fn of(error: &anyhow::Error) -> Option<Self> {
        if error.is::<crate::library::epub::DrmProtected>() {
            Some(Self::Drm)
        } else if crate::library::source::is_stale(error) {
            Some(Self::Changed)
        } else {
            error.is::<pdf::PasswordProtected>().then_some(Self::Password)
        }
    }
}

/// Text and background colours a colour screen draws a book page in. The
/// book thread applies them only to `ColorMode::Color32`; Gray8 keeps the
/// engine's default black on white.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeColors {
    pub text: crate::gfx::Color,
    pub background: crate::gfx::Color,
    /// Link colour used when `override_book` is set (falls back to `text`
    /// when `None`). Ignored when `override_book` is false.
    pub link: Option<crate::gfx::Color>,
    /// Override the book's own CSS text and link colours with `text` and
    /// `link`, so dark text or navy links stay readable on dark themes.
    pub override_book: bool,
}

/// Page layout settings, in pixels.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    /// Left, top, right, bottom.
    pub margins: [u32; 4],
    pub font_size: u32,
    pub shaping: TextShaping,
    /// The book reads right-to-left (its declared page progression, else
    /// its language's script), whatever the flip-page-turns setting says:
    /// it bars two pages side by side. Resolved per book like `shaping`.
    #[serde(default)]
    pub rtl: bool,
    /// Punctuation hangs into the margin. Settings → Advanced; doesn't move
    /// page breaks, so it isn't part of the pre-layout key.
    pub hanging_punctuation: bool,
}

/// Whether a book reads right-to-left: its declared page progression
/// when it has one, else whether its language's script is right-to-left.
/// The direction itself, without the flip-page-turns setting: the reader
/// gates page turns on that setting, but the two-page decision, opens and
/// pre-layout always use this.
pub fn book_is_rtl(progression: Option<crate::library::PageProgression>, language: &str) -> bool {
    match progression {
        Some(crate::library::PageProgression::Rtl) => true,
        Some(crate::library::PageProgression::Ltr) => false,
        None => crate::gfx::script_for_language(language).is_some_and(crate::gfx::is_rtl_script),
    }
}

/// Stable DOM positions, with an exclusive end. Never pixel offsets or page numbers.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TextRange {
    pub start: Position,
    pub end: Position,
}

/// A page's opening words, for a page bookmark (`CreDocument::page_opening`).
/// The range runs from where the page starts to the end of `text`; on a page
/// without text the end and the text are empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub range: TextRange,
    pub text: String,
    /// Characters of text before the start, for generated page labels.
    /// None until the book's text offsets have been collected, and for PDFs.
    pub offset: Option<u64>,
}

/// A screen page's extractable text in logical reading order, for screen
/// readers and accessible text selection. Empty on blank or image-only pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageText {
    /// Paragraph-separated text in logical reading order (empty when none).
    pub text: String,
    /// True when the page's text was cut at the extraction bound.
    pub truncated: bool,
    /// True when the page holds at least one image (distinguishes image-only
    /// pages from blank ones when `text` is empty).
    pub has_images: bool,
}

/// Normalizes extracted page text while preserving paragraph/line breaks in
/// logical order, stripping soft hyphens, and bounding at `max_chars`.
pub(super) fn normalize_page_text(raw: &str, max_chars: usize) -> (String, bool) {
    let mut out = String::new();
    let mut truncated = false;
    let mut count = 0usize;
    for line in raw.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let cleaned: String = line.chars().filter(|&c| c != '\u{AD}').collect();
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            continue;
        }
        let line_chars = trimmed.chars().count();
        let sep = usize::from(!out.is_empty());
        if count + sep + line_chars > max_chars {
            if out.is_empty() {
                out.extend(trimmed.chars().take(max_chars));
            }
            truncated = true;
            break;
        }
        if sep > 0 {
            out.push('\n');
            count += 1;
        }
        out.push_str(trimmed);
        count += line_chars;
    }
    (out, truncated)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub range: TextRange,
    pub text: String,
    /// Screen coordinates on the explicitly requested page.
    pub rects: Vec<crate::geom::Rect>,
    pub start_page: usize,
    /// The inclusive page holding the selection's last character (equal to
    /// `start_page` for single-page selections).
    pub end_page: usize,
    pub start_visible: bool,
    pub end_visible: bool,
    /// Whether the character at the start, and the last one before the end,
    /// were laid out right to left: each handle sits on its endpoint's logical edge.
    pub start_rtl: bool,
    pub end_rtl: bool,
    /// What a long-press ([`SelectionQuery::Word`]) found around the selected
    /// unit, for dictionary lookup to find a longer match; `None` for other
    /// queries and documents without it.
    pub context: Option<LookupContext>,
    /// Characters of text before the selection's start, for generated page
    /// labels on a new highlight. None until the book's text offsets have
    /// been collected, and for PDFs.
    pub offset: Option<u64>,
}

/// The units around a long-pressed word, in reading order within its
/// paragraph: grapheme clusters in scripts written without spaces (Chinese,
/// Japanese, Thai, Lao, Khmer, Burmese), where the selection is one cluster,
/// and words in the same clause otherwise. Furigana are left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupContext {
    /// The units' text: words joined by one space, clusters joined directly.
    pub text: String,
    pub units: Vec<ContextUnit>,
    /// The selected unit's index.
    pub anchor: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextUnit {
    /// Its bytes in [`LookupContext::text`].
    pub span: std::ops::Range<usize>,
    pub range: TextRange,
}

#[derive(Clone, Debug)]
pub enum SelectionQuery {
    Word(crate::geom::Point),
    /// Union a word with the fixed anchor; a collapsed anchor adjusts a handle.
    Extend {
        anchor: TextRange,
        focus: crate::geom::Point,
    },
    #[allow(dead_code)] // Public extraction API for subsequent reading tools; exercised by engine tests.
    Range(TextRange),
    Geometry(TextRange),
    /// A PDF search hit's rectangles (page points) on the part `at` names;
    /// answered with their rects only (`PdfDocument::hit_rects`).
    Boxes {
        at: Position,
        boxes: Vec<[f32; 4]>,
    },
    /// Extend `range` forward by one word/cluster.
    ExtendWord(TextRange),
    /// Shorten `range` from the end by one word/cluster (None when single word).
    ShortenWord(TextRange),
    /// Expand `range` outward to sentence boundaries in its paragraph(s).
    Sentence(TextRange),
    /// Select the `index`-th selectable word on `page` (matching `page_words`).
    PageWord {
        index: usize,
    },
}

/// Where a link in the book leads (see `CreDocument::link`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Where the link goes in the book; empty for an external link.
    pub target: Position,
    /// Set when the target is a footnote to show in place rather than jump to.
    pub note: Option<Note>,
    /// Set when the link leaves the book (an http, https, mailto or tel URL).
    pub external: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The marker's text without brackets: "12", "*", or a linked phrase.
    pub label: String,
    /// The note as simple HTML: blocks, line breaks, bold, italic, scripts.
    pub html: String,
}

/// One match from book search, with the text around it in the same block.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    pub range: TextRange,
    /// Valid for the layout that produced it.
    pub page: usize,
    pub before: String,
    pub matched: String,
    pub after: String,
    /// A PDF hit's rectangles on its page, in points (`[x0, y0, x1, y1]`,
    /// one per line it spans). Empty for books.
    pub boxes: Vec<[f32; 4]>,
    /// Characters of text before the match, for generated page labels.
    /// None until the book's text offsets have been collected, and for
    /// PDFs.
    pub offset: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchStatus {
    #[default]
    Searching,
    Finished,
    /// Stopped at the engine's hit limit.
    Limited,
}

/// The hits found by one bounded search step.
#[derive(Clone, Debug, Default)]
pub struct SearchBatch {
    pub hits: Vec<SearchHit>,
    pub searched_pages: usize,
    pub pages: usize,
    pub status: SearchStatus,
}

/// The pages of a layout, for main page numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageList {
    /// Where each page starts, in ten-thousandths of the book's height.
    pub starts: Vec<u16>,
    /// Each page's flow (0 main text, above 0 a non-linear flow); empty when
    /// every page is main text.
    pub flows: Vec<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageMapEntry {
    pub label: String,
    pub page: usize,
}

/// The publisher's page numbers (EPUB page-list / pageMap / NCX pageList),
/// sorted by screen page. Empty when the book has none: everything that
/// would show book pages shows screen pages then.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageMap {
    pub entries: Vec<PageMapEntry>,
}

impl PageMap {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The last entry's label when it is a plain ASCII number (e.g. `"340"`).
    pub fn total_label(&self) -> Option<&str> {
        let last = strip_label_prefix(self.entries.last()?.label.as_str());
        (!last.is_empty() && last.len() <= MAX_PAGE_LABEL_CHARS && last.bytes().all(|b| b.is_ascii_digit()))
            .then_some(last)
    }

    /// First and last book-page labels visible on 0-based `screen_page`,
    /// assuming `entries` is sorted by `page`.
    pub fn labels_on(&self, screen_page: usize) -> Option<(&str, &str)> {
        let start = self.entries.partition_point(|e| e.page < screen_page);
        let end = self.entries.partition_point(|e| e.page <= screen_page);
        if start < end {
            Some((self.entries[start].label.as_str(), self.entries[end - 1].label.as_str()))
        } else if start > 0 {
            let label = self.entries[start - 1].label.as_str();
            Some((label, label))
        } else {
            None
        }
    }

    /// Book page label(s) for `screen_page`: `"12"` or `"12–13"`.
    pub fn format_page(&self, screen_page: usize) -> Option<String> {
        let (first, last) = self.labels_on(screen_page)?;
        let first = clean_label(first);
        let last = clean_label(last);
        if first.is_empty() || last.is_empty() {
            return None;
        }
        Some(if first == last { first } else { format!("{first}–{last}") })
    }

    /// Status-bar form for `screen_page`: `"12 / 340"`, `"12–13 / 340"`, or
    /// `"iv"` when the active label or total is non-numeric.
    pub fn format_bar(&self, screen_page: usize) -> Option<String> {
        let (first, last) = self.labels_on(screen_page)?;
        let first = clean_label(first);
        let last = clean_label(last);
        if first.is_empty() || last.is_empty() {
            return None;
        }
        let page = if first == last { first } else { format!("{first}–{last}") };
        if let Some(total) = self.total_label()
            && last.bytes().all(|b| b.is_ascii_digit())
        {
            Some(format!("{page} / {total}"))
        } else {
            Some(page)
        }
    }

    /// Label for one point (Contents entry, search hit, highlight, return
    /// label): 1-based screen page in `Screen` mode or with an empty map;
    /// the first cleaned book-page label on `screen_page` in `Book` mode
    /// (`None` before the first marker).
    pub fn point_label(&self, mode: PageNumbers, screen_page: usize) -> Option<String> {
        if mode == PageNumbers::Screen || self.is_empty() {
            return Some((screen_page + 1).to_string());
        }
        let (first, _) = self.labels_on(screen_page)?;
        let label = clean_label(first);
        (!label.is_empty()).then_some(label)
    }

    /// The screen page that reads book number `number` in this publisher map:
    /// the first marker whose cleaned numeric label is at least `number`, or
    /// the last marker's page when none is. `None` for an empty map, a map
    /// with no numeric label, or `number == 0`.
    pub fn screen_page_for_number(&self, number: u32) -> Option<usize> {
        if number == 0 {
            return None;
        }
        let mut any_numeric = false;
        for entry in &self.entries {
            if let Ok(label) = clean_label(&entry.label).parse::<u32>() {
                any_numeric = true;
                if label >= number {
                    return Some(entry.page);
                }
            }
        }
        any_numeric.then(|| self.entries.last().map(|entry| entry.page)).flatten()
    }

    /// Label for the current reading position (Contents header, Reader Menu):
    /// `"N / total"` in `Screen` mode or with an empty map; `format_bar`
    /// (`"12–13 / 340"` or `"iv"`, `None` before the first marker) in `Book`
    /// mode. Returns `None` while `screen_pages == 0`.
    pub fn position_label(&self, mode: PageNumbers, screen_page: usize, screen_pages: usize) -> Option<String> {
        if screen_pages == 0 {
            return None;
        }
        let page = screen_page.min(screen_pages - 1);
        if mode == PageNumbers::Screen || self.is_empty() {
            return Some(format!("{} / {screen_pages}", page + 1));
        }
        self.format_bar(page)
    }
}

/// Generated pages for a book with no publisher page list: one page per
/// `chars` characters of its text, so a label is a division on a text
/// offset and doesn't move with font, size, margins or spacing. The total
/// counts all of the book's text, notes included, so leaving notes out of
/// progress can't move it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StablePages {
    /// Characters of text before a page.
    pub length: u64,
    /// Characters per generated page.
    pub chars: u32,
}

impl StablePages {
    /// Total generated pages: `max(1, ceil(length / chars))`.
    pub fn total(self) -> u64 {
        let chars = u64::from(self.chars.max(1));
        (self.length.div_ceil(chars)).max(1)
    }

    /// The generated page a point at text offset `offset` is on:
    /// `offset / chars + 1`, clamped to the total.
    pub fn page_at(self, offset: u64) -> u64 {
        let chars = u64::from(self.chars.max(1));
        (offset / chars + 1).min(self.total())
    }

    /// Point label for a point at `offset`: its generated page.
    pub fn point_label(self, offset: u64) -> String {
        self.page_at(offset).to_string()
    }

    /// Position label for a screen page starting at `offset`: `"N / total"`.
    /// The book's last screen page (`last`) reads the total even before the
    /// last generated page starts.
    pub fn position_label(self, offset: u64, last: bool) -> String {
        let total = self.total();
        format!("{} / {total}", if last { total } else { self.page_at(offset) })
    }
}

/// Whether a book with no publisher page list gets generated pages, screen
/// pages, or neither yet. While the text map is unknown the book may still
/// turn out to have generated pages, so labels wait blank instead of
/// showing screen pages and then flipping when the map arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GeneratedPages {
    /// Screen pages: a PDF, a book with no text, or a picture book.
    #[default]
    Screen,
    /// The text map hasn't arrived yet.
    Waiting,
    /// Generated pages from the book's text length.
    Generated(StablePages),
}

/// Page-number inputs shared by UI that formats page labels.
#[derive(Clone, Copy)]
pub struct PageNumbering<'a> {
    pub map: &'a PageMap,
    pub mode: PageNumbers,
    /// Hidden pages: screen page numbers count main pages only, and a hidden
    /// page shows its place in its run. `Hidden::none()` for raw numbers
    /// (highlights and exports).
    pub hidden: &'a Hidden,
    /// Generated pages for a book with no publisher page list: screen
    /// pages, the text map still to come, or generated pages.
    pub stable: GeneratedPages,
}

impl PageNumbering<'_> {
    pub fn uses_generated(self) -> bool {
        self.mode == PageNumbers::Book && self.map.is_empty() && matches!(self.stable, GeneratedPages::Generated(_))
    }

    /// Screen pages: `Screen` mode.
    fn screen_mode(self) -> bool {
        self.mode == PageNumbers::Screen
    }

    /// `PageMap::point_label`, with main screen page numbers (`"[i]"` on a
    /// hidden page). A generated page needs the point's text offset; a point
    /// with none shows no label, as front matter before the first publisher
    /// page already does. While the text map is outstanding there is no
    /// label either; screen pages show where generated pages don't apply
    /// (a PDF, a picture book, a book with no text), offset or not.
    pub fn point_label(self, screen_page: usize, offset: Option<u64>) -> Option<String> {
        if self.screen_mode() {
            return Some(self.hidden.point_label(screen_page));
        }
        if !self.map.is_empty() {
            return self.map.point_label(self.mode, screen_page);
        }
        match self.stable {
            GeneratedPages::Screen => Some(self.hidden.point_label(screen_page)),
            GeneratedPages::Waiting => None,
            GeneratedPages::Generated(stable) => Some(stable.point_label(offset?)),
        }
    }

    /// `PageMap::position_label`, with main screen page numbers and total
    /// (`"[i / n]"` on a hidden page). On the book's last screen page a
    /// generated label reads the total even before the last generated page
    /// starts; pass the point's text offset where known.
    pub fn position_label(self, screen_page: usize, offset: Option<u64>, screen_pages: usize) -> Option<String> {
        if self.screen_mode() {
            if screen_pages == 0 {
                return None;
            }
            return Some(self.hidden.label(screen_page.min(screen_pages - 1), screen_pages));
        }
        if !self.map.is_empty() {
            return self.map.position_label(self.mode, screen_page, screen_pages);
        }
        if screen_pages == 0 {
            return None;
        }
        match self.stable {
            GeneratedPages::Screen => Some(self.hidden.label(screen_page.min(screen_pages - 1), screen_pages)),
            GeneratedPages::Waiting => None,
            GeneratedPages::Generated(stable) => Some(stable.position_label(offset?, screen_page + 1 >= screen_pages)),
        }
    }
}

/// Maximum characters kept in a cleaned publisher page label.
const MAX_PAGE_LABEL_CHARS: usize = 12;

/// Maximum raw UTF-8 bytes inspected when cleaning a publisher page label.
const MAX_RAW_PAGE_LABEL_BYTES: usize = 256;

fn bound_raw_label(raw: &str) -> &str {
    if raw.len() <= MAX_RAW_PAGE_LABEL_BYTES {
        return raw;
    }
    let mut end = MAX_RAW_PAGE_LABEL_BYTES;
    while !raw.is_char_boundary(end) {
        end -= 1;
    }
    &raw[..end]
}

fn strip_label_prefix(raw: &str) -> &str {
    let mut s = bound_raw_label(raw).trim_matches(|c: char| c.is_whitespace() || c.is_control());
    loop {
        let mut stripped = false;
        for prefix in ["page", "p."] {
            if let Some(head) = s.get(..prefix.len())
                && head.eq_ignore_ascii_case(prefix)
                && s[prefix.len()..].chars().next().is_some_and(char::is_whitespace)
            {
                s = s[prefix.len()..].trim_start_matches(|c: char| c.is_whitespace() || c.is_control());
                stripped = true;
                break;
            }
        }
        if !stripped {
            return s;
        }
    }
}

fn clean_label(raw: &str) -> String {
    let mut out = String::new();
    let mut count = 0;
    let mut in_space = false;
    // Control characters are dropped before the prefix is stripped: dropping
    // them after could join a new prefix ("Pa\0ge 12"), and cleaning twice
    // (at build and at display) would then disagree.
    let kept: String = bound_raw_label(raw).chars().filter(|&c| c.is_whitespace() || !c.is_control()).collect();
    for ch in strip_label_prefix(&kept).chars() {
        if ch.is_whitespace() {
            in_space = !out.is_empty();
        } else if !ch.is_control() {
            if in_space {
                if count == MAX_PAGE_LABEL_CHARS {
                    return truncate_label(&out);
                }
                out.push(' ');
                count += 1;
                in_space = false;
            }
            if count == MAX_PAGE_LABEL_CHARS {
                return truncate_label(&out);
            }
            out.push(ch);
            count += 1;
        }
    }
    out
}

fn truncate_label(s: &str) -> String {
    let prefix: String = s.chars().take(MAX_PAGE_LABEL_CHARS - 1).collect();
    format!("{}…", prefix.trim_end())
}

#[derive(Clone, Debug, Default)]
pub struct Metadata {
    pub title: String,
    pub authors: String,
    pub language: String,
    pub publisher_fonts: bool,
    /// A comic's `Manga` in ComicInfo.xml; `None` for books and PDFs.
    pub page_progression: Option<crate::library::PageProgression>,
}

#[derive(Clone, Debug)]
pub struct FontFace {
    pub name: String,
    pub file: Option<PathBuf>,
    /// Index of this face in `file` (a `.ttc` collection; 0 for a single face).
    pub index: u32,
}

pub trait Document {
    fn select(&mut self, page: usize, query: &SelectionQuery) -> Result<Option<Selection>>;
    /// Starts a literal, case-insensitive search from the start of the book.
    fn search_start(&mut self, query: &str) -> Result<()>;
    /// Continues the search for about `budget`, returning only the new hits.
    fn search_step(&mut self, budget: std::time::Duration) -> Result<SearchBatch>;
    fn page_info(&mut self) -> Result<PageInfo>;
    fn go_to_position(&mut self, position: &Position) -> Result<()>;
    /// Text offsets of `positions` (e.g. chapter starts) and the book's
    /// text length — 0 for a book with no text, sent all the same so the
    /// empty book is told apart from one whose map hasn't arrived. None
    /// where offsets don't apply (e.g. PDF); such a book never gets a map.
    fn text_offsets(&mut self, positions: &[Position]) -> Option<(Vec<Option<u64>>, u64)>;
    /// Merged, sorted `[start, end)` character-offset ranges of marked
    /// non-linear blocks (footnotes, endnotes, `linear="no"` spine items).
    /// Empty when the format has none (e.g. PDF).
    fn hidden_ranges(&mut self) -> Vec<(u64, u64)> {
        Vec::new()
    }
    /// Where each page of the current layout starts and its flow, in one
    /// pass over the pages. Empty where the format has neither (e.g. PDF).
    fn page_list(&mut self) -> PageList {
        PageList::default()
    }
    /// Whether the engine recorded any non-linear flows for this document.
    fn has_non_linear_flows(&mut self) -> bool {
        false
    }
    fn toc(&mut self) -> Result<Vec<TocEntry>>;
    /// Works out the contents' pages for about `budget` (`restart` after a
    /// layout); true once `toc()` reads them without more work.
    fn resolve_toc(&mut self, _restart: bool, _budget: std::time::Duration) -> Result<bool> {
        Ok(true)
    }
    /// The publisher's page map; empty when the book has none.
    fn page_map(&mut self) -> PageMap {
        PageMap::default()
    }
    fn metadata(&mut self) -> Metadata;
    /// Sets text settings and, on a colour screen, the theme's text and
    /// background colours (None keeps the engine's default black on white).
    fn set_typography(
        &mut self,
        t: &Typography,
        dpi: u32,
        layout: &PageLayout,
        colors: Option<&ThemeColors>,
    ) -> Result<()>;
    /// Sets only `Typography::contrast`: pages draw lighter or darker in the
    /// same layout.
    fn set_contrast(&mut self, contrast: i32);
    /// The contrast pages are drawn with now.
    fn contrast(&self) -> i32;

    fn page_count(&mut self) -> usize;
    /// 0-based.
    fn current_page(&mut self) -> usize;
    fn go_to_page(&mut self, page: usize);
    /// Draws the current page as 8-bit gray (0 = black), `stride` bytes per row.
    fn draw(&mut self, out: &mut [u8], stride: usize, dark: bool) -> Result<()>;
    /// Draws the current page as 32-bit opaque RGBA (`[R, G, B, 255]`), `stride` bytes per row.
    fn draw_rgba(&mut self, out: &mut [u8], stride: usize, dark: bool) -> Result<()>;
}

/// Where the engine finds its data and the books, per device.
#[derive(Clone, Debug)]
pub struct Paths {
    /// crengine's CSS files and `hyph/` patterns.
    pub engine_data: PathBuf,
    /// crengine's document cache (makes re-opening big books fast).
    pub cache: Option<PathBuf>,
    /// Folders scanned for .ttf/.otf files.
    pub font_dirs: Vec<PathBuf>,
    /// Individual font files registered by exact path (including .ttc collections).
    pub font_files: Vec<PathBuf>,
    /// Default reading font family.
    pub font_face: String,
    /// Optional bundled face to try before script-specific fallbacks.
    pub fallback_face: Option<&'static str>,
    /// Sizes the cache.
    pub free_space: crate::paths::FreeSpace,
}

impl Paths {
    /// The app's folders as the engine sees them.
    pub fn for_device(device: &CorePaths) -> Self {
        Self {
            engine_data: device.engine_data.clone(),
            cache: Some(device.cache.clone()),
            font_dirs: with_font_packs(&device.font_dirs, device.font_packs.as_deref()),
            font_files: device.font_files.clone(),
            font_face: device.font_face.clone(),
            fallback_face: device.fallback_face,
            free_space: device.free_space,
        }
    }
}

/// `dirs` with each subfolder of `packs` (sorted) right after it, so
/// installed font packs register.
fn with_font_packs(dirs: &[PathBuf], packs: Option<&std::path::Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in dirs {
        out.push(dir.clone());
        if Some(dir.as_path()) == packs {
            let mut subs: Vec<PathBuf> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            subs.sort();
            out.extend(subs);
        }
    }
    out
}

/// The text under a highlight rectangle, for placing underlines and
/// strikethroughs: its baseline (screen y), and its font's x-height and
/// underline offset below the baseline, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextLine {
    pub baseline: i32,
    pub x_height: i32,
    pub underline: i32,
}

/// A stable position in a book, or text in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Position(pub String);

/// One entry of the book's table of contents.
#[derive(Clone, Debug)]
pub struct TocEntry {
    pub title: String,
    pub level: usize,
    pub page: usize,
    pub position: Position,
    /// Where the entry starts, in ten-thousandths of the book's height (the
    /// units of `PageList::starts`); None when unknown.
    pub y: Option<u16>,
}

#[cfg(test)]
mod tests;
