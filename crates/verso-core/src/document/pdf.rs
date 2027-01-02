//! PDFs through MuPDF (`mupdf-sys`): fixed pages shown cropped and cut into
//! parts that fit the screen.
//!
//! A `PdfDocument` owns its own MuPDF context and lives on `verso-book`; the
//! context's resource store is capped (`STORE_BYTES`) and freed with it.
//!
//! - **Crop:** one box per book for odd pages and one for even pages, as
//!   fractions of the page, from up to `CROP_SAMPLES` pages drawn small on
//!   first open (`Crop`, stored with the view). A crop per page would make
//!   the text size jump between pages.
//! - **Views and parts:** `Page` fits the cropped page in the viewport;
//!   `Width` fits its width and slices it into screen-high parts that
//!   overlap a little, the last one aligned to the bottom; `Columns` does
//!   that for the left half, then the right; `Grid` shows the page in
//!   four overlapping quarters, row by row ([`grid_cells`]), a fixed zoom
//!   for comics where panel detection fails. With `panels` on (comics
//!   only), each part is one detected panel ([`panels`]), zoomed into the
//!   viewport and capped at [`MAX_PANEL_ZOOM`] times the whole-page scale;
//!   a page without panels is one `Page` part. See [`page_parts`].
//!   Panels are found only while Panels is on or for a long-press, once
//!   per page and direction, and kept in memory with the document for the
//!   `PANEL_PAGES` pages nearest the last one found.
//! - **Direction:** a comic reads right to left when its `PdfView` says so,
//!   or else its ComicInfo `Manga` is `YesAndRightToLeft`; that orders
//!   panels and puts the right half first in `Columns`.
//! - **Positions:** `pdf:<page>` or `pdf:<page>.<part>` (0-based), the same
//!   for any view, crop or screen. A part that no longer exists reads as the
//!   page's first. The screen and the bars change how many parts a page
//!   has, so a relayout or reopening that knows the layout a part was named
//!   in finds the part now showing its top ([`PdfDocument::go_to_same_place`]).
//! - **Drawing:** the part is rendered straight into the screen buffer, gray
//!   or RGBA, in light polarity (dark mode flips it like text, so photos
//!   become negatives; a comic's pages are drawn pre-flipped, so they show
//!   as they are), then the contrast is applied as a gamma table. A gray
//!   part of a page that draws images is dithered to the panel's grays.
//! - **Search:** a hit's position names the part that shows it (valid for
//!   the view it was found in); its rects come back through
//!   `SelectionQuery::Boxes`, mapped through crop, scale and part.
//! - **Library:** [`info`], [`cover`] and [`sample_text`] open the file
//!   with a context of their own on the calling thread (the library worker,
//!   the upload check, language detection), dropped before they return.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
#[cfg(unix)]
use std::os::fd::IntoRawFd;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use mupdf_sys as sys;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::{
    Document, Metadata, Opening, PageInfo, Position, SearchBatch, SearchHit, SearchStatus, Selection, SelectionQuery,
    TextRange, ThemeColors, TocEntry,
};
use crate::document::typography::{Steps, Typography};
mod panels;

use crate::geom::{Point, Rect};
use crate::gfx::dither_row;
use crate::page_layout::PageLayout;

/// The resource store (decoded images, fonts, glyphs) of the open PDF's context.
const STORE_BYTES: usize = 32 << 20;
/// The store of a context opened for the library, for one file.
const LIBRARY_STORE_BYTES: usize = 8 << 20;
/// Pages read for a language sample, at most.
const SAMPLE_PAGES: usize = 16;
/// Pages drawn to find the book's crop, and how wide.
const CROP_SAMPLES: usize = 8;
const CROP_SAMPLE_WIDTH: f32 = 300.0;
/// A page drawn to find its panels is about this many pixels, sized by
/// area: a spread's halves keep enough pixels each.
const PANEL_SAMPLE_AREA: f32 = 300.0 * 450.0;
/// A panel is never shown larger than this many times the scale its whole
/// page gets in Page view, so a tiny panel doesn't blow up into mush.
pub const MAX_PANEL_ZOOM: f32 = 3.0;
/// A sampled page is drawn at most this many rows tall: a taller page is
/// scaled down to fit instead of being cut off.
const SAMPLE_MAX_ROWS: i32 = 4000;
/// Pixels darker than this are content when finding the crop.
const INK: u8 = 200;
/// A row or column is content when more than this share of it is ink, so
/// specks don't stretch the box.
const SPECK: f32 = 0.005;
/// White kept around the content, as a share of the page.
const CROP_PADDING: f32 = 0.015;
/// Odd and even boxes whose edges all lie closer than this share one box.
const SAME_BOX: f32 = 0.02;
/// A box keeping more of the page than this isn't worth cropping.
const KEEP_WHOLE: f32 = 0.97;
/// How much consecutive parts of a page overlap, as a share of the viewport
/// height: about two lines.
const OVERLAP: f32 = 0.03;
/// How much Grid quarters overlap, as a share of the cropped page, so art
/// or a balloon on a seam shows whole in one of them.
pub const GRID_OVERLAP: f32 = 0.08;
/// Search stops after this many hits, like crengine's.
const SEARCH_MAX_HITS: usize = 500;
/// Quads read per page per search; more hits on one page are dropped.
const SEARCH_PAGE_QUADS: usize = 512;
/// How many pages' panels `PdfDocument` keeps (per direction): far more
/// than reading back and forth visits, bounded on a huge comic.
const PANEL_PAGES: usize = 256;
/// Characters of context around a search hit.
const SNIPPET_BEFORE: usize = 80;
const SNIPPET_AFTER: usize = 160;
/// Info values are cut to this many bytes: a title is one line, and a
/// hostile one would otherwise be copied whole into the library's files.
const METADATA_BYTES: usize = 1024;
/// Contents entries kept from a PDF's outline, and the bytes kept of each
/// title: a hostile outline of millions of entries would otherwise be copied
/// whole, several times, on the book thread. Above any real book's outline
/// (verse-level Bibles reach about 31,000).
const OUTLINE_ENTRIES: usize = 50_000;

/// Minimum overlap between consecutive fixed-page viewport stops (step ≤ 85% of screen).
pub const FIXED_OVERLAP: f32 = 0.15;
/// Upper bound on fixed-page stops per axis, matching [`MAX_SLICES`].
const MAX_FIXED_STOPS: usize = 256;
/// Maximum pages retained or composed in a Continuous fixed-page window, even
/// for hostile PDFs with tiny 1pt pages.
pub const MAX_CONTINUOUS_WINDOW: usize = 16;
/// Screens of pixels one Continuous drawing may hold; the reader also caps its
/// bytes (`Command::FixedContinuous`). Up to four such buffers exist at a time,
/// two here and two bitmaps on the reader's side, whatever the zoom and page
/// sizes, besides the copies the graphics driver keeps of the bitmaps drawn.
const AREA_SCREENS: usize = 2;
/// Vertical gap between consecutive pages in Continuous mode, in dp.
pub const CONTINUOUS_GAP_DP: f32 = 12.0;

/// How a page is fit to the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    /// The whole cropped page, fit inside the viewport.
    #[default]
    Page,
    /// Fit to the width, read in parts from top to bottom.
    Width,
    /// Two columns, each fit to the width: the left one, then the right.
    Columns,
    /// The page in quarters that overlap by [`GRID_OVERLAP`], each fit
    /// inside the viewport, read row by row (comics only in the sheet).
    Grid,
    /// Scaled relative to Page fit by `PdfView::zoom_percent` (`100..=500`),
    /// panned by fractions of available travel or stepped with ≥15% overlap.
    Zoom,
    /// A value written by a newer build: reads as [`View::Page`], so an old
    /// build keeps the book's place instead of moving its file aside.
    #[serde(other)]
    Unknown,
}

/// Where a long-press on a comic zooms: a detected panel, or on a page
/// without panels the Grid quarter under it (indexes in reading order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom {
    Panel(usize),
    Quarter(usize),
}

/// A box on a page, as fractions of its width and height.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CropBox {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl CropBox {
    fn union(self, o: CropBox) -> CropBox {
        CropBox {
            left: self.left.min(o.left),
            top: self.top.min(o.top),
            right: self.right.max(o.right),
            bottom: self.bottom.max(o.bottom),
        }
    }
    fn close_to(self, o: CropBox) -> bool {
        [self.left - o.left, self.top - o.top, self.right - o.right, self.bottom - o.bottom]
            .iter()
            .all(|d| d.abs() < SAME_BOX)
    }
    fn valid(self) -> bool {
        self.left.is_finite()
            && self.top.is_finite()
            && self.right.is_finite()
            && self.bottom.is_finite()
            && (0.0..1.0).contains(&self.left)
            && (0.0..1.0).contains(&self.top)
            && self.right <= 1.0
            && self.bottom <= 1.0
            && self.right > self.left
            && self.bottom > self.top
    }
}

/// How a fixed-page book trims its margins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CropMode {
    Off,
    #[default]
    Auto,
    Manual,
    /// A value written by a newer build: reads as unset so an old build keeps
    /// the book's place and falls back to `PdfView::crop`.
    #[serde(other)]
    Unknown,
}

/// Manual margin trims as integer percentages of each side (`0..=24`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ManualCrop {
    pub left: u8,
    pub top: u8,
    pub right: u8,
    pub bottom: u8,
}

impl Default for ManualCrop {
    fn default() -> Self {
        Self { left: 4, top: 4, right: 4, bottom: 4 }
    }
}

impl ManualCrop {
    pub const MAX_PERCENT: u8 = 24;

    pub fn clamped(self) -> Self {
        Self {
            left: self.left.min(Self::MAX_PERCENT),
            top: self.top.min(Self::MAX_PERCENT),
            right: self.right.min(Self::MAX_PERCENT),
            bottom: self.bottom.min(Self::MAX_PERCENT),
        }
    }

    pub fn to_crop_box(self) -> CropBox {
        let c = self.clamped();
        CropBox {
            left: f32::from(c.left) / 100.0,
            top: f32::from(c.top) / 100.0,
            right: 1.0 - f32::from(c.right) / 100.0,
            bottom: 1.0 - f32::from(c.bottom) / 100.0,
        }
    }
}

/// The book's crop: a box for odd pages (1, 3, ...; indexes 0, 2, ...) and
/// one for even pages, or None where the whole page shows.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Crop {
    /// The page count it was computed for: another count means another file.
    pub pages: usize,
    pub odd: Option<CropBox>,
    pub even: Option<CropBox>,
}

impl Crop {
    /// The box for page `page` (0-based).
    pub fn for_page(&self, page: usize) -> Option<CropBox> {
        if page.is_multiple_of(2) { self.odd } else { self.even }
    }
}

/// How one PDF is shown, remembered per book.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PdfView {
    pub view: View,
    /// Show one detected panel at a time (comics only; acts as off for PDFs).
    /// A separate field, not a [`View`] value, so a build without it ignores
    /// it and keeps the book's place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub panels: bool,
    /// Crop the margins.
    pub crop: bool,
    /// This book's reading direction override (comics only; `None` reads
    /// ComicInfo's `Manga`, else left to right). A separate field like
    /// `panels`, so a build without it ignores it. Read leniently: an
    /// unknown value (a newer build's) reads as `None` rather than
    /// failing the whole `books/<id>.json`.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "lenient_direction")]
    pub direction: Option<crate::library::PageProgression>,
    /// Steps darker (positive) or lighter; see [`PdfView::CONTRAST`].
    pub contrast: i32,
    /// Explicit crop mode (`Off`, `Auto`, `Manual`). `None` defers to `crop`
    /// so Kindle files and older saves behave unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "lenient_crop_mode")]
    pub crop_mode: Option<CropMode>,
    /// Per-side trim percentages when `crop_mode` is `Manual`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_crop: Option<ManualCrop>,
    /// Percentage contrast (`60..=180`, 100 = normal). When `Some`, overrides
    /// the step-based `contrast` gamma.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contrast_percent: Option<u16>,
    /// Percentage zoom relative to Page fit (`100..=500`, default 180) when
    /// `view` is [`View::Zoom`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom_percent: Option<u16>,
    /// Invert rendered page colors and margins (white on black).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub invert: bool,
    /// Continuous vertical scrolling across fixed pages (mobile; default false = Single).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continuous: bool,
    /// True when a phone user customized this book's view instead of
    /// following the shared PDF and comic defaults.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub customized: bool,
    /// Computed on first open.
    pub boxes: Option<Crop>,
}

impl Default for PdfView {
    fn default() -> Self {
        Self {
            view: View::Page,
            panels: false,
            crop: true,
            direction: None,
            contrast: 0,
            crop_mode: None,
            manual_crop: None,
            contrast_percent: None,
            zoom_percent: None,
            invert: false,
            continuous: false,
            customized: false,
            boxes: None,
        }
    }
}

impl PdfView {
    /// Gamma 1.25^-3 (lighter) to 1.25^5 (darker).
    pub const CONTRAST: Steps = Steps::new(-3, 5, 1);
    /// Percentage gamma contrast range (0.60 to 1.80; 100 = unchanged).
    pub const CONTRAST_PERCENT: Steps = Steps::new(60, 180, 1);
    /// Percentage zoom range relative to Page fit (`100..=500`).
    pub const ZOOM_PERCENT: Steps = Steps::new(100, 500, 1);
    /// Default zoom percentage when entering Zoom mode from settings.
    pub const DEFAULT_ZOOM_PERCENT: u16 = 180;

    pub fn effective_crop_mode(&self) -> CropMode {
        match self.crop_mode {
            Some(CropMode::Off) => CropMode::Off,
            Some(CropMode::Auto) => CropMode::Auto,
            Some(CropMode::Manual) => CropMode::Manual,
            Some(CropMode::Unknown) | None => {
                if self.crop {
                    CropMode::Auto
                } else {
                    CropMode::Off
                }
            }
        }
    }

    pub fn effective_manual_crop(&self) -> ManualCrop {
        self.manual_crop.unwrap_or_default().clamped()
    }

    pub fn effective_contrast_percent(&self) -> u16 {
        let raw = self
            .contrast_percent
            .unwrap_or_else(|| (1.25f32.powi(Self::CONTRAST.clamp(self.contrast)) * 100.0).round() as u16);
        Self::CONTRAST_PERCENT.clamp(i32::from(raw)) as u16
    }

    pub fn effective_zoom_percent(&self) -> u16 {
        let raw = self.zoom_percent.unwrap_or(Self::DEFAULT_ZOOM_PERCENT);
        Self::ZOOM_PERCENT.clamp(i32::from(raw)) as u16
    }
}

/// `PdfView::crop_mode` as read: anything but a known mode reads as `None`
/// (defer to `crop`), so a newer build's value never fails `books/<id>.json`.
fn lenient_crop_mode<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<CropMode>, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Mode {
        Known(CropMode),
        Other(serde::de::IgnoredAny),
    }
    Ok(match <Mode as serde::Deserialize<'_>>::deserialize(d)? {
        Mode::Known(CropMode::Unknown) | Mode::Other(_) => None,
        Mode::Known(mode) => Some(mode),
    })
}

/// `PdfView::direction` as read: anything but a known progression reads
/// as `None` (follow ComicInfo), so a newer build's value never fails
/// the whole `books/<id>.json`.
fn lenient_direction<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<crate::library::PageProgression>, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Direction {
        Progression(crate::library::PageProgression),
        Other(serde::de::IgnoredAny),
    }
    Ok(match <Direction as serde::Deserialize<'_>>::deserialize(d)? {
        Direction::Progression(p) => Some(p),
        Direction::Other(_) => None,
    })
}

/// The error of a PDF that needs a password, which Verso can't ask for.
#[derive(Debug)]
pub struct PasswordProtected;

impl std::fmt::Display for PasswordProtected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("This PDF is password-protected")
    }
}

impl std::error::Error for PasswordProtected {}

/// One screenful of a page: the `src` pixels of the page drawn at `scale`
/// pixels per point, placed at `at` in the viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub scale: f32,
    pub src: Rect,
    pub at: Point,
}

/// The parts of a `size` (points) page cropped to `crop`, for a viewport
/// of `(width, height)` pixels. `panels` is the page's detected panels
/// (fractions of the whole page) when Panels view is on, else empty: each
/// is one part, fit inside the viewport like Page with the panel as its
/// box, centred, its zoom capped at [`MAX_PANEL_ZOOM`] times the
/// whole-page scale. A page without panels is its one Page-view part.
/// `rtl` puts Columns' right half first.
pub fn page_parts(
    size: (f32, f32),
    crop: Option<CropBox>,
    view: View,
    panels: &[CropBox],
    rtl: bool,
    (vw, vh): (i32, i32),
) -> Vec<Part> {
    let (pw, ph) = size;
    let b = crop.filter(|b| b.valid()).unwrap_or(CropBox { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 });
    let (x0, y0, bw, bh) = (b.left * pw, b.top * ph, (b.right - b.left) * pw, (b.bottom - b.top) * ph);
    if !pw.is_finite()
        || !ph.is_finite()
        || !bw.is_finite()
        || !bh.is_finite()
        || !(bw > 0.0 && bh > 0.0)
        || vw <= 0
        || vh <= 0
    {
        return vec![Part { scale: 1.0, src: Rect::new(0, 0, 1, 1), at: Point::default() }];
    }
    let clamp_i32 = |v: f64| v.round().clamp((i32::MIN / 2) as f64, (i32::MAX / 2) as f64) as i32;
    let round = |v: f32| clamp_i32(f64::from(v));
    if !panels.is_empty() {
        let whole = (vw as f64 / bw as f64).min(vh as f64 / bh as f64);
        return panels
            .iter()
            .filter(|p| p.valid())
            .map(|p| {
                let (px0, py0) = (f64::from(p.left) * f64::from(pw), f64::from(p.top) * f64::from(ph));
                let (pbw, pbh) =
                    (f64::from(p.right - p.left) * f64::from(pw), f64::from(p.bottom - p.top) * f64::from(ph));
                // No floor at `whole`: a panel inside the cropped page fits at
                // least that large anyway, and one bleeding past the crop
                // (taken from other pages) must fit whole, not be cut off.
                let scale64 = (vw as f64 / pbw).min(vh as f64 / pbh).min(whole * f64::from(MAX_PANEL_ZOOM));
                let scale = if scale64.is_finite() && scale64 > 0.0 { scale64 } else { 1.0 };
                let (w, h) = (clamp_i32(pbw * scale).clamp(1, vw), clamp_i32(pbh * scale).clamp(1, vh));
                let src = Rect::new(clamp_i32(px0 * scale), clamp_i32(py0 * scale), w, h);
                Part { scale: scale as f32, src, at: Point::new((vw - w) / 2, (vh - h) / 2) }
            })
            .collect();
    }
    match view {
        View::Page | View::Unknown => {
            let scale64 = (vw as f64 / bw as f64).min(vh as f64 / bh as f64);
            let scale = if scale64.is_finite() && scale64 > 0.0 { scale64 as f32 } else { 1.0 };
            let (w, h) = (round(bw * scale).clamp(1, vw), round(bh * scale).clamp(1, vh));
            let src = Rect::new(round(x0 * scale), round(y0 * scale), w, h);
            vec![Part { scale, src, at: Point::new((vw - w) / 2, (vh - h) / 2) }]
        }
        View::Zoom => zoom_parts(size, crop, PdfView::DEFAULT_ZOOM_PERCENT, rtl, (vw, vh)),
        View::Width => slices(x0, y0, bw, bh, (vw, vh)),
        View::Grid => grid_cells(b, rtl)
            .iter()
            .map(|c| {
                let (cx0, cy0, cw, ch) = (c.left * pw, c.top * ph, (c.right - c.left) * pw, (c.bottom - c.top) * ph);
                let scale64 = (vw as f64 / cw as f64).min(vh as f64 / ch as f64);
                let scale = if scale64.is_finite() && scale64 > 0.0 { scale64 as f32 } else { 1.0 };
                let (w, h) = (round(cw * scale).clamp(1, vw), round(ch * scale).clamp(1, vh));
                let src = Rect::new(round(cx0 * scale), round(cy0 * scale), w, h);
                Part { scale, src, at: Point::new((vw - w) / 2, (vh - h) / 2) }
            })
            .collect(),
        View::Columns => {
            let halves = if rtl {
                [(x0 + bw / 2.0, bw / 2.0), (x0, bw / 2.0)]
            } else {
                [(x0, bw / 2.0), (x0 + bw / 2.0, bw / 2.0)]
            };
            let mut parts = Vec::new();
            for (hx, hw) in halves {
                parts.extend(slices(hx, y0, hw, bh, (vw, vh)));
            }
            parts
        }
    }
}

/// Geometry for rendering one viewport-sized region of a fixed-page book at
/// fractional pan coordinates `(0..=1, 0..=1)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedFrame {
    pub base: f32,
    pub scale: f32,
    pub wide: f32,
    pub tall: f32,
    pub dx: f32,
    pub dy: f32,
    pub cols: usize,
    pub rows: usize,
    pub src: Rect,
    pub at: Point,
}

impl FixedFrame {
    pub fn part(self) -> Part {
        Part { scale: self.scale, src: self.src, at: self.at }
    }

    /// True when fitting to the viewport width makes the page larger than Page fit.
    pub fn can_fit_width(self, vw: i32) -> bool {
        let page_fit_w = if self.scale > 0.0 { self.wide * (self.base / self.scale) } else { 0.0 };
        vw as f32 > page_fit_w + 1.0
    }
}

/// Number of evenly spaced stops across `travel` pixels in a `screen`-pixel
/// viewport so consecutive stops overlap by at least [`FIXED_OVERLAP`] (15%).
/// Less than 1 pixel of travel is 1 stop.
pub fn fixed_stops(travel: f32, screen: f32) -> usize {
    if !travel.is_finite() || !screen.is_finite() || travel < 1.0 || screen <= 0.0 {
        1
    } else {
        let step_max = f64::from(screen) * 0.85;
        let extra = (f64::from(travel) / step_max).ceil().clamp(1.0, (MAX_FIXED_STOPS - 1) as f64);
        (1 + extra as usize).min(MAX_FIXED_STOPS)
    }
}

/// Entry pan fraction when arriving on a page while stepping `forward`.
/// Forward enters at top-left (LTR) or top-right (RTL); backward enters at
/// bottom-right (LTR) or bottom-left (RTL).
pub fn fixed_entry_pan(forward: bool, rtl: bool) -> (f32, f32) {
    let x = if forward == rtl { 1.0 } else { 0.0 };
    let y = if forward { 0.0 } else { 1.0 };
    (x, y)
}

/// Computes the bounded viewport region and stop grid for a fixed-page book.
pub fn fixed_frame(
    size: (f32, f32),
    crop: Option<CropBox>,
    view: View,
    zoom_percent: u16,
    pan: (f32, f32),
    (vw, vh): (i32, i32),
) -> FixedFrame {
    let (pw, ph) = size;
    let b = crop.filter(|b| b.valid()).unwrap_or(CropBox { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 });
    let (x0, y0, bw, bh) = (b.left * pw, b.top * ph, (b.right - b.left) * pw, (b.bottom - b.top) * ph);
    if !pw.is_finite()
        || !ph.is_finite()
        || !bw.is_finite()
        || !bh.is_finite()
        || !(bw > 0.0 && bh > 0.0)
        || vw <= 0
        || vh <= 0
    {
        return FixedFrame {
            base: 1.0,
            scale: 1.0,
            wide: 1.0,
            tall: 1.0,
            dx: 0.0,
            dy: 0.0,
            cols: 1,
            rows: 1,
            src: Rect::new(0, 0, 1, 1),
            at: Point::default(),
        };
    }
    let vw64 = vw as f64;
    let vh64 = vh as f64;
    let bw64 = f64::from(bw);
    let bh64 = f64::from(bh);
    let base64 = (vw64 / bw64).min(vh64 / bh64);
    let base = if base64.is_finite() && base64 > 0.0 { base64 } else { 1.0 };
    let scale64 = match view {
        View::Width => vw64 / bw64,
        View::Zoom => base * (PdfView::ZOOM_PERCENT.clamp(i32::from(zoom_percent)) as f64 / 100.0),
        _ => base,
    };
    let scale = if scale64.is_finite() && scale64 > 0.0 { scale64 } else { base };
    let wide = bw64 * scale;
    let tall = bh64 * scale;
    let dx = (wide - vw64).max(0.0);
    let dy = (tall - vh64).max(0.0);
    let cols = fixed_stops(dx as f32, vw as f32);
    let rows = fixed_stops(dy as f32, vh as f32);
    let px = if pan.0.is_finite() { f64::from(pan.0.clamp(0.0, 1.0)) } else { 0.0 };
    let py = if pan.1.is_finite() { f64::from(pan.1.clamp(0.0, 1.0)) } else { 0.0 };
    let clamp_i32 = |v: f64| v.round().clamp((i32::MIN / 2) as f64, (i32::MAX / 2) as f64) as i32;
    let w = wide.round().clamp(1.0, vw64) as i32;
    let h = tall.round().clamp(1.0, vh64) as i32;
    let src_x = clamp_i32(f64::from(x0) * scale + px * dx);
    let src_y = clamp_i32(f64::from(y0) * scale + py * dy);
    let at_x = ((vw64 - wide) / 2.0).max(0.0).round().clamp(0.0, (vw - w) as f64) as i32;
    let at_y = ((vh64 - tall) / 2.0).max(0.0).round().clamp(0.0, (vh - h) as f64) as i32;
    FixedFrame {
        base: base as f32,
        scale: scale as f32,
        wide: wide as f32,
        tall: tall as f32,
        dx: dx as f32,
        dy: dy as f32,
        cols,
        rows,
        src: Rect::new(src_x, src_y, w, h),
        at: Point::new(at_x, at_y),
    }
}

/// The current 0-based reading-order stop index `(index, total)` for `pan`.
pub fn fixed_stop_index(cols: usize, rows: usize, pan: (f32, f32), rtl: bool) -> (usize, usize) {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let x = if pan.0.is_finite() { pan.0.clamp(0.0, 1.0) } else { 0.0 };
    let y = if pan.1.is_finite() { pan.1.clamp(0.0, 1.0) } else { 0.0 };
    let logical_x = if rtl { 1.0 - x } else { x };
    let col = ((logical_x * cols.saturating_sub(1) as f32).round() as usize).min(cols - 1);
    let row = ((y * rows.saturating_sub(1) as f32).round() as usize).min(rows - 1);
    (row * cols + col, cols.saturating_mul(rows))
}

/// Steps through the stop grid in reading order (`dir = +1` or `-1`).
/// Returns `Ok((pan_x, pan_y, next_index, total))` when staying on the page,
/// or `Err((enter_x, enter_y))` when crossing onto the adjacent page.
pub fn fixed_step(
    cols: usize,
    rows: usize,
    pan: (f32, f32),
    dir: i32,
    rtl: bool,
) -> std::result::Result<(f32, f32, usize, usize), (f32, f32)> {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let (current, total) = fixed_stop_index(cols, rows, pan, rtl);
    let next = current as i64 + i64::from(dir);
    if next < 0 || next >= total as i64 {
        return Err(fixed_entry_pan(dir > 0, rtl));
    }
    let next = next as usize;
    let next_col = next % cols;
    let next_row = next / cols;
    let raw_x = (next_col as f32) / (cols.saturating_sub(1).max(1) as f32);
    let next_x = if rtl { 1.0 - raw_x } else { raw_x };
    let next_y = (next_row as f32) / (rows.saturating_sub(1).max(1) as f32);
    Ok((next_x, next_y, next, total))
}

/// Computes `(zoom_percent, pan_x, pan_y)` when scaling from `before` by
/// `factor` around viewport point `from` and placing that content point at `to`.
pub fn fixed_zoom_around(
    before: FixedFrame,
    pan: (f32, f32),
    viewport: (i32, i32),
    from: (f32, f32),
    to: (f32, f32),
    factor: f32,
) -> (u16, f32, f32) {
    let finite = |(x, y): (f32, f32)| (if x.is_finite() { x } else { 0.0 }, if y.is_finite() { y } else { 0.0 });
    let (pan, from, to) = (finite(pan), finite(from), finite(to));
    let (vw, vh) = (viewport.0.max(1) as f32, viewport.1.max(1) as f32);
    let old_scale = before.scale.max(f32::EPSILON);
    let base = before.base.max(f32::EPSILON);
    let factor = if factor.is_finite() && factor > 0.0 { factor } else { 1.0 };
    let ratio = (old_scale / base) * factor * 100.0;
    let next_zoom = PdfView::ZOOM_PERCENT.clamp(ratio.round() as i32) as u16;
    let new_scale = base * (f32::from(next_zoom) / 100.0);
    let scale_ratio = new_scale / old_scale;
    let new_wide = before.wide * scale_ratio;
    let new_tall = before.tall * scale_ratio;
    let new_dx = (new_wide - vw).max(0.0);
    let new_dy = (new_tall - vh).max(0.0);
    let content_x = pan.0.clamp(0.0, 1.0) * before.dx + from.0 - before.at.x as f32;
    let content_y = pan.1.clamp(0.0, 1.0) * before.dy + from.1 - before.at.y as f32;
    let next_x = if new_dx > 0.0 { ((content_x * scale_ratio - to.0) / new_dx).clamp(0.0, 1.0) } else { 0.0 };
    let next_y = if new_dy > 0.0 { ((content_y * scale_ratio - to.1) / new_dy).clamp(0.0, 1.0) } else { 0.0 };
    (next_zoom, next_x, next_y)
}

/// Viewport metrics for one page in Continuous fixed-page mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedPageMetrics {
    pub page: usize,
    pub base: f32,
    pub scale: f32,
    pub wide: f32,
    pub tall: f32,
    pub dx: f32,
    /// Vertical distance from this page's top to the next page's top (`tall + gap_px`).
    pub slot: f32,
}

/// The buffer size of one Continuous drawing for a `w` by `h` screen at `n`
/// bytes per pixel: the same for every zoom, and at most `max_bytes`. Never less
/// than a screen and a quarter, so there is always something ahead.
pub fn area_bytes((w, h): (u32, u32), n: usize, max_bytes: usize) -> usize {
    let screen = w as usize * h as usize;
    (screen * AREA_SCREENS).min(max_bytes / n.max(1)).max(screen + screen / 4) * n
}

/// One page of a Continuous window, placed in a [`ContinuousArea`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaPage {
    pub page: usize,
    /// Its top, in pixels from the area's first row; negative above it.
    pub top: f32,
    /// From this page's top to the next one's (`tall + gap`).
    pub slot: f32,
    /// Its size and stops; `dy` is `slot`, and `src` and `at` mean nothing.
    pub frame: FixedFrame,
    /// Where its drawn part lies in the area; empty when none of it does.
    pub drawn: Rect,
    /// How far into the page's width the drawn part starts, in pixels.
    pub drawn_x: i32,
}

/// What one Continuous drawing holds: a stretch of consecutive pages, more
/// than the screen shows, from one vertical origin. A *place* in it is a
/// leading page and pan fractions (`x` of the page's horizontal travel, `y` of
/// its slot), so showing another place only moves the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct ContinuousArea {
    pub width: i32,
    pub height: i32,
    /// Where on the screen the pages show.
    pub viewport: Rect,
    /// The drawn pages and one more at either end, in order.
    pub pages: Vec<AreaPage>,
    /// Nothing lies above it in the book.
    pub starts: bool,
    /// Nothing lies below it in the book.
    pub ends: bool,
    /// It holds as many pages as it may, though the book goes on.
    pub capped: bool,
    /// The page, pan and travel it was drawn for.
    drawn_for: (usize, (f32, f32), (f32, f32)),
}

impl ContinuousArea {
    pub fn page(&self, page: usize) -> Option<&AreaPage> {
        self.pages.iter().find(|p| p.page == page)
    }

    /// The area's row at the top of the viewport for a place.
    fn row(&self, page: usize, pan_y: f32) -> Option<f32> {
        self.page(page).map(|p| (p.top + pan_y * p.slot).round())
    }

    /// The drawn pages showing with the viewport's top at `row`.
    fn showing(&self, row: f32) -> impl Iterator<Item = &AreaPage> {
        let bottom = row + self.viewport.h as f32;
        self.pages.iter().filter(move |p| p.drawn.h > 0 && p.top < bottom && p.top + p.frame.tall > row)
    }

    /// Whether everything the viewport shows at this place is drawn.
    pub fn covers(&self, page: usize, pan: (f32, f32)) -> bool {
        let Some(row) = self.row(page, pan.1) else { return false };
        let below = self.ends || self.capped || row + self.viewport.h as f32 <= self.height as f32 + 1.0;
        row >= -1.0
            && row <= self.height as f32
            && below
            && self.showing(row).filter(|p| p.frame.dx > 0.5).all(|p| {
                let x = pan.0 * p.frame.dx;
                x >= p.drawn_x as f32 - 1.0 && x + self.viewport.w as f32 <= (p.drawn_x + p.drawn.w) as f32 + 1.0
            })
    }

    /// Whether to draw again for this place: it isn't covered, or less than
    /// half of what an area has ahead is left in the direction of travel.
    /// Never for what it was drawn for, as the same would come again: a
    /// `capped` one can be short of that from the start.
    pub fn runs_out(&self, page: usize, pan: (f32, f32), travel: (f32, f32)) -> bool {
        let (drawn_page, drawn_pan, drawn_travel) = self.drawn_for;
        // Scrolling by nothing may still round the pan.
        let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
        if page == drawn_page && near(pan.0, drawn_pan.0) && near(pan.1, drawn_pan.1) && travel == drawn_travel {
            return false;
        }
        if !self.covers(page, pan) {
            return true;
        }
        let Some(row) = self.row(page, pan.1) else { return true };
        let (w, h) = (self.viewport.w as f32, self.viewport.h as f32);
        let half = (self.height as f32 - h) / 2.0;
        if travel.1 > 0.0 && !self.ends && self.height as f32 - (row + h) < half
            || travel.1 < 0.0 && !self.starts && row < half
        {
            return true;
        }
        travel.0 != 0.0
            && self.showing(row).filter(|p| p.frame.dx > 0.5).any(|p| {
                let (x, half) = (pan.0 * p.frame.dx, (p.drawn.w as f32 - w) / 2.0);
                let (left, right) = (p.drawn_x as f32, (p.drawn_x + p.drawn.w) as f32);
                if travel.0 > 0.0 {
                    right < p.frame.wide - 1.0 && right - (x + w) < half
                } else {
                    left > 1.0 && x - left < half
                }
            })
    }
}

/// One Continuous drawing: the place it was drawn for, once kept inside the
/// book, and what it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct ContinuousFrame {
    pub leading: usize,
    pub pan_x: f32,
    pub pan_y: f32,
    pub area: ContinuousArea,
    /// A page that couldn't be drawn, left blank, and why.
    pub failed: Option<(usize, String)>,
}

/// How `extra` pixels split before and after the viewport: most of them ahead
/// in the direction of `travel`, and forward when it hasn't moved yet.
fn ahead(extra: f64, travel: f32) -> (f64, f64) {
    let before = if travel > 0.0 {
        extra / 8.0
    } else if travel < 0.0 {
        extra * 7.0 / 8.0
    } else {
        extra / 4.0
    };
    (before, extra - before)
}

/// Consecutive pages with their tops, and each one's frame and slot.
type Placed = std::collections::VecDeque<(usize, f64, (FixedFrame, f32))>;

/// Places the pages around a place in an area of at most `pixels` pixels:
/// what the viewport shows, and more ahead in the direction of `travel`. Never
/// more than [`MAX_CONTINUOUS_WINDOW`] pages, whatever their heights.
/// `frame_for` gives a page's frame and slot.
#[allow(clippy::too_many_arguments)]
pub fn continuous_area(
    leading: usize,
    pan: (f32, f32),
    travel: (f32, f32),
    pages: usize,
    viewport: Rect,
    pixels: usize,
    mut frame_for: impl FnMut(usize) -> (FixedFrame, f32),
) -> ContinuousArea {
    let (vw, vh) = (viewport.w.max(1), viewport.h.max(1));
    let last = pages.max(1) - 1;
    let leading = leading.min(last);
    let first = frame_for(leading);
    // Rows count from the leading page's top, until the area's own is known.
    let view = f64::from((pan.1.clamp(0.0, 1.0) * first.1).round());
    let view_end = view + f64::from(vh);
    let mut window = Placed::from([(leading, 0.0, first)]);
    // One more at either end is placed but not drawn.
    let most = MAX_CONTINUOUS_WINDOW - 2;
    let bottom = |w: &Placed| w.back().map_or(0.0, |(_, top, (_, slot))| top + f64::from(*slot));
    let mut frames = |window: &mut Placed, forward: bool| {
        if forward {
            let (page, top) = (window.back().map_or(0, |(p, ..)| p + 1), bottom(window));
            window.push_back((page, top, frame_for(page)));
        } else {
            let (page, top) = window.front().map_or((0, 0.0), |(p, top, _)| (p - 1, *top));
            let frame = frame_for(page);
            window.push_front((page, top - f64::from(frame.1), frame));
        }
    };
    let after = |w: &Placed| w.back().is_some_and(|w| w.0 < last);
    while after(&window) && window.len() < most && bottom(&window) < view_end {
        frames(&mut window, true);
    }
    // Wider than the viewport only to have something beside it when zoomed.
    let widest = window.iter().map(|(_, _, (f, _))| f.wide).fold(1.0, f32::max);
    let width = if widest <= vw as f32 + 0.5 { vw } else { (widest.ceil() as i32).min(vw + vw / 4) };
    let height = ((pixels / width as usize) as i32).max(vh);
    let extra = f64::from(height - vh);
    for forward in if travel.1 < 0.0 { [false, true] } else { [true, false] } {
        while forward && after(&window) && window.len() < most && bottom(&window) < view_end + extra {
            frames(&mut window, true);
        }
        while !forward && window[0].0 > 0 && window.len() < most && window[0].1 > view - extra {
            frames(&mut window, false);
        }
    }
    let highest = window[0].1.floor();
    let (at_start, at_last) = (window[0].0 == 0, !after(&window));
    let lowest = match window.back() {
        Some((_, top, (frame, _))) if at_last => top + f64::from(frame.tall),
        _ => bottom(&window),
    }
    .ceil();
    let (above, _) = ahead(extra, travel.1);
    // What one side has no pages for goes to the other.
    let start = (view - above).floor().min(lowest - f64::from(height)).max(highest);
    let end = (start + f64::from(height)).min(lowest);
    let height = ((end - start) as i32).max(1);
    if after(&window) {
        frames(&mut window, true);
    }
    if window[0].0 > 0 {
        frames(&mut window, false);
    }
    let place = |(page, top, (frame, slot)): (usize, f64, (FixedFrame, f32))| {
        let top = (top - start) as f32;
        let y = top.max(0.0).round() as i32;
        let h = (top + frame.tall).min(height as f32).round() as i32 - y;
        let (mut w, mut drawn_x) = ((frame.wide.round() as i32).clamp(1, width), 0);
        if frame.dx > 0.5 {
            w = (frame.wide.ceil() as i32).min(width.max(vw));
            let (left, _) = ahead(f64::from(w - vw), travel.0);
            let x = f64::from(pan.0.clamp(0.0, 1.0) * frame.dx) - left;
            drawn_x = x.min(f64::from(frame.wide) - f64::from(w)).max(0.0).round() as i32;
        }
        let drawn = if h > 0 && y < height { Rect::new(0, y, w, h) } else { Rect::default() };
        AreaPage { page, top, slot, frame, drawn, drawn_x }
    };
    ContinuousArea {
        width,
        height,
        viewport,
        starts: at_start && start <= highest,
        ends: at_last && end >= lowest,
        capped: !at_last && end >= lowest,
        drawn_for: (leading, pan, travel),
        pages: window.into_iter().map(place).collect(),
    }
}

/// The gray around Continuous pages: outside the viewport, and between pages.
pub fn continuous_shades(invert: bool) -> (u8, u8) {
    if invert { (0, 24) } else { (255, 236) }
}

/// Progress in basis points (`0..=10_000`) at the top of 0-based `page` of
/// `pages`, the same in every layout.
pub fn page_progress(page: usize, pages: usize) -> u32 {
    progress_at(page as f64, pages)
}

fn progress_at(at: f64, pages: usize) -> u32 {
    (at / pages.max(1) as f64 * 10000.0).round().clamp(0.0, 10000.0) as u32
}

/// Computes viewport metrics for `page` in Continuous mode, handling variable
/// page aspect ratios cleanly.
pub fn fixed_page_metrics(
    page: usize,
    size: (f32, f32),
    crop: Option<CropBox>,
    view: View,
    zoom_percent: u16,
    gap_px: f32,
    viewport: (i32, i32),
) -> FixedPageMetrics {
    let f = fixed_frame(size, crop, view, zoom_percent, (0.0, 0.0), viewport);
    let gap = if gap_px.is_finite() { gap_px.max(0.0) } else { 0.0 };
    FixedPageMetrics {
        page,
        base: f.base,
        scale: f.scale,
        wide: f.wide,
        tall: f.tall,
        dx: f.dx,
        slot: (f.tall + gap).max(1.0),
    }
}

/// Maximum fractional `pan_y` on the last page so scrolling stops when the
/// bottom of the last page reaches the bottom of the viewport (or `0.0` when
/// the last page fits inside the viewport).
pub fn continuous_max_pan_y(tall: f32, slot: f32, vh: i32) -> f32 {
    if !tall.is_finite() || !slot.is_finite() || slot <= 0.0 || vh <= 0 {
        return 0.0;
    }
    ((tall - vh as f32).max(0.0) / slot).clamp(0.0, 1.0)
}

/// Number of vertical stops across `slot` pixels in Continuous mode, spacing
/// steps by at most 85% of the viewport height (`rows = ceil(slot / (vh * 0.85))`).
pub fn continuous_rows(slot: f32, vh: i32) -> usize {
    if !slot.is_finite() || slot < 1.0 || vh <= 0 {
        1
    } else {
        let step_max = f64::from(vh) * 0.85;
        (f64::from(slot) / step_max).ceil().clamp(1.0, MAX_FIXED_STOPS as f64) as usize
    }
}

/// Current 0-based reading-order stop index `(index, total)` in Continuous mode.
pub fn continuous_stop_index(cols: usize, rows: usize, pan: (f32, f32), rtl: bool) -> (usize, usize) {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let x = if pan.0.is_finite() { pan.0.clamp(0.0, 1.0) } else { 0.0 };
    let y = if pan.1.is_finite() { pan.1.clamp(0.0, 1.0) } else { 0.0 };
    let logical_x = if rtl { 1.0 - x } else { x };
    let col = ((logical_x * cols.saturating_sub(1) as f32).round() as usize).min(cols - 1);
    let row = ((y * rows as f32).round() as usize).min(rows - 1);
    (row * cols + col, cols.saturating_mul(rows))
}

/// Steps through the stop grid in reading order in Continuous mode (`dir = +1` or `-1`).
/// Returns `Ok((pan_x, pan_y, next_index, total))` when staying on the page,
/// or `Err((enter_x, enter_y))` when crossing onto the adjacent page.
pub fn continuous_step(
    cols: usize,
    rows: usize,
    pan: (f32, f32),
    dir: i32,
    rtl: bool,
) -> std::result::Result<(f32, f32, usize, usize), (f32, f32)> {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let (current, total) = continuous_stop_index(cols, rows, pan, rtl);
    let next = current as i64 + i64::from(dir);
    if next < 0 || next >= total as i64 {
        let enter_x = if (dir > 0) == rtl { 1.0 } else { 0.0 };
        let enter_y = if dir > 0 { 0.0 } else { (rows.saturating_sub(1) as f32) / (rows as f32) };
        return Err((enter_x, enter_y));
    }
    let next = next as usize;
    let next_col = next % cols;
    let next_row = next / cols;
    let raw_x = (next_col as f32) / (cols.saturating_sub(1).max(1) as f32);
    let next_x = if rtl { 1.0 - raw_x } else { raw_x };
    let next_y = (next_row as f32) / (rows as f32);
    Ok((next_x, next_y, next, total))
}

/// Computes `(zoom_percent, pan_x, pan_y)` when pinching in Continuous mode,
/// keeping the content point under `from` anchored at `to`.
pub fn continuous_zoom_around(
    before: FixedPageMetrics,
    pan: (f32, f32),
    viewport: (i32, i32),
    from: (f32, f32),
    to: (f32, f32),
    factor: f32,
    gap_px: f32,
) -> (u16, f32, f32) {
    let finite = |(x, y): (f32, f32)| (if x.is_finite() { x } else { 0.0 }, if y.is_finite() { y } else { 0.0 });
    let (pan, from, to) = (finite(pan), finite(from), finite(to));
    let vw = viewport.0.max(1) as f32;
    let old_scale = before.scale.max(f32::EPSILON);
    let base = before.base.max(f32::EPSILON);
    let factor = if factor.is_finite() && factor > 0.0 { factor } else { 1.0 };
    let ratio = (old_scale / base) * factor * 100.0;
    let next_zoom = PdfView::ZOOM_PERCENT.clamp(ratio.round() as i32) as u16;
    let new_scale = base * (f32::from(next_zoom) / 100.0);
    let scale_ratio = new_scale / old_scale;
    let new_wide = before.wide * scale_ratio;
    let new_tall = before.tall * scale_ratio;
    let new_dx = (new_wide - vw).max(0.0);
    let gap = if gap_px.is_finite() { gap_px.max(0.0) } else { 0.0 };
    let new_slot = (new_tall + gap).max(1.0);
    let content_x = pan.0.clamp(0.0, 1.0) * before.dx + from.0 - ((vw - before.wide) / 2.0).max(0.0);
    let content_y = pan.1.clamp(0.0, 1.0) * before.slot + from.1;
    let next_x = if new_dx > 0.0 { ((content_x * scale_ratio - to.0) / new_dx).clamp(0.0, 1.0) } else { 0.0 };
    let next_y = ((content_y * scale_ratio - to.1) / new_slot).clamp(0.0, 1.0);
    (next_zoom, next_x, next_y)
}

/// Advances `(leading, pan_y)` vertically by `delta_y` pixels across variable
/// page heights, returning `(new_leading, new_pan_y, at_end, overscroll)`.
pub fn scroll_continuous(
    leading: usize,
    pan_y: f32,
    delta_y: f32,
    pages: usize,
    vh: i32,
    mut metrics_for: impl FnMut(usize) -> FixedPageMetrics,
) -> (usize, f32, bool, f32) {
    if pages == 0 || vh <= 0 {
        return (0, 0.0, true, 0.0);
    }
    let last = pages - 1;
    let mut page = leading.min(last);
    let mut m = metrics_for(page);
    let delta = if delta_y.is_finite() { delta_y } else { 0.0 };
    let mut y = (if pan_y.is_finite() { pan_y.clamp(0.0, 1.0) } else { 0.0 }) * m.slot + delta;
    while y >= m.slot && page < last {
        y -= m.slot;
        page += 1;
        m = metrics_for(page);
    }
    while y < 0.0 && page > 0 {
        page -= 1;
        m = metrics_for(page);
        y += m.slot;
    }
    if page == 0 && y < 0.0 {
        y = 0.0;
    }
    let mut at_end = false;
    let mut overscroll = 0.0;
    if page == last {
        let end = (m.tall - vh as f32).max(0.0);
        if y >= end {
            overscroll = y - end;
            y = end;
            at_end = true;
        } else if y >= end - 1.0 {
            at_end = true;
        }
    }
    let next_pan_y = if m.slot > 0.0 { (y / m.slot).clamp(0.0, 1.0) } else { 0.0 };
    (page, next_pan_y, at_end, overscroll)
}

/// The parts of a page in [`View::Zoom`], in reading order, with at least
/// 15% overlap between consecutive stops.
fn zoom_parts(
    size: (f32, f32),
    crop: Option<CropBox>,
    zoom_percent: u16,
    rtl: bool,
    viewport: (i32, i32),
) -> Vec<Part> {
    let first = fixed_frame(size, crop, View::Zoom, zoom_percent, (0.0, 0.0), viewport);
    let total = first.cols.saturating_mul(first.rows).max(1);
    let mut parts = Vec::with_capacity(total);
    for row in 0..first.rows {
        let py = if first.rows <= 1 { 0.0 } else { row as f32 / (first.rows - 1) as f32 };
        for c in 0..first.cols {
            let raw_x = if first.cols <= 1 { 0.0 } else { c as f32 / (first.cols - 1) as f32 };
            let px = if rtl { 1.0 - raw_x } else { raw_x };
            parts.push(fixed_frame(size, crop, View::Zoom, zoom_percent, (px, py), viewport).part());
        }
    }
    parts
}

/// The Grid quarters of the cropped page `b`, in reading order: the top
/// row, then the bottom one, each left to right (right to left when
/// `rtl`). Each is a little over half the box each way, so neighbours
/// overlap by [`GRID_OVERLAP`].
pub fn grid_cells(b: CropBox, rtl: bool) -> [CropBox; 4] {
    let (w, h) = ((b.right - b.left) * (1.0 + GRID_OVERLAP) / 2.0, (b.bottom - b.top) * (1.0 + GRID_OVERLAP) / 2.0);
    let cell = |col: usize, row: usize| {
        let left = if col == 0 { b.left } else { b.right - w };
        let top = if row == 0 { b.top } else { b.bottom - h };
        CropBox { left, top, right: left + w, bottom: top + h }
    };
    let cols = if rtl { [1, 0] } else { [0, 1] };
    [cell(cols[0], 0), cell(cols[1], 0), cell(cols[0], 1), cell(cols[1], 1)]
}

/// The index of the Grid quarter of the cropped page `b` holding `point`
/// (fractions of the page): the one whose half of the box it is in, so a
/// point in an overlap goes to the nearer quarter.
fn grid_cell_at(b: CropBox, (x, y): (f32, f32), rtl: bool) -> usize {
    let right = x >= (b.left + b.right) / 2.0;
    let bottom = y >= (b.top + b.bottom) / 2.0;
    usize::from(right != rtl) + 2 * usize::from(bottom)
}

/// Upper bound on vertical slices for one page (or column), so a malformed
/// page box with an extreme aspect ratio can't OOM.
const MAX_SLICES: i32 = 256;

/// The box (x0, y0, bw, bh points) fit to the viewport's width and cut into
/// viewport-high slices that overlap by `OVERLAP`, the last one aligned to
/// the box's bottom. A box shorter than the viewport is one part, centred.
fn slices(x0: f32, y0: f32, bw: f32, bh: f32, (vw, vh): (i32, i32)) -> Vec<Part> {
    let scale64 = vw as f64 / bw as f64;
    if !scale64.is_finite() || scale64 <= 0.0 {
        return vec![Part { scale: 1.0, src: Rect::new(0, 0, 1, 1), at: Point::default() }];
    }
    let scale = scale64 as f32;
    let clamp_i32 = |v: f64| v.round().clamp((i32::MIN / 2) as f64, (i32::MAX / 2) as f64) as i32;
    let (x, top) = (clamp_i32(f64::from(x0) * scale64), clamp_i32(f64::from(y0) * scale64));
    let height = (f64::from(bh) * scale64).round().clamp(1.0, (i32::MAX / 2) as f64) as i32;
    let src = |y: i32, h: i32| Rect::new(x, top.saturating_add(y), vw, h);
    if height <= vh {
        return vec![Part { scale, src: src(0, height.max(1)), at: Point::new(0, (vh - height) / 2) }];
    }
    let step = (vh - (vh as f32 * OVERLAP).round() as i32).max(1);
    let count = (((height as i64 - vh as i64 + step as i64 - 1) / step as i64 + 1).clamp(1, MAX_SLICES as i64)) as i32;
    (0..count)
        .map(|i| {
            let y = if i + 1 == count { height - vh } else { i * step };
            Part { scale, src: src(y, vh), at: Point::default() }
        })
        .collect()
}

/// The index of the part of `parts` to read on from the top of `from`, a part
/// of the same page and view cut for another viewport: the last one, in
/// `from`'s column, that starts no lower. Compared in points, as the scale
/// can differ, with two pixels of slack for rounding.
fn part_at_top_of(from: &Part, parts: &[Part], rtl: bool) -> usize {
    // Where a part starts across the page, growing in reading direction.
    let across = |p: &Part| if rtl { -((p.src.x + p.src.w) as f32) } else { p.src.x as f32 } / p.scale;
    let down = |p: &Part| p.src.y as f32 / p.scale;
    let slack = 2.0 / from.scale;
    let (x, y) = (across(from) + slack, down(from) + slack);
    parts
        .iter()
        .enumerate()
        .filter(|(_, p)| across(p) <= x && down(p) <= y)
        .max_by(|(_, a), (_, b)| across(a).total_cmp(&across(b)).then(down(a).total_cmp(&down(b))))
        .map_or(0, |(i, _)| i)
}

/// `pdf:<page>` for a page's first part, else `pdf:<page>.<part>`.
pub fn position(page: usize, part: usize) -> Position {
    Position(if part == 0 { format!("pdf:{page}") } else { format!("pdf:{page}.{part}") })
}

/// The page and part of a PDF position.
pub fn parse_position(p: &Position) -> Option<(usize, usize)> {
    let rest = p.0.strip_prefix("pdf:")?;
    let (page, part) = rest.split_once('.').unwrap_or((rest, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(page) || !digits(part) {
        return None;
    }
    Some((page.parse().ok()?, part.parse().ok()?))
}

/// What pages were cut into parts for, besides the view: a position's part
/// number means another part on another screen or between other bars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartsLayout {
    /// Width and height.
    pub screen: (u32, u32),
    pub page: PageLayout,
}

/// The area of a `width` × `height` screen pages are drawn in: all of its
/// width, and between any enabled top and bottom bars or progress line
/// (ignoring reflowable text margins).
pub fn viewport(width: u32, height: u32, dpi: u32, layout: &PageLayout) -> Rect {
    let (w, h) = (width as i32, height as i32);
    let g = layout.fixed_geometry(w, h, dpi as f32);
    let (top, bottom) = (g.top.clamp(0, h / 4), g.bottom.clamp(0, h / 4));
    Rect::new(0, top, w, h - top - bottom)
}

/// Fills `out` (rows of `stride` bytes, `n` bytes per pixel) with `margin`,
/// except the `w` × `h` bytes from byte `x` of row `y`. RGBA keeps alpha opaque.
fn fill_around(out: &mut [u8], stride: usize, n: usize, (x, y): (usize, usize), (w, h): (usize, usize), margin: u8) {
    let fill_slice = |slice: &mut [u8]| {
        if margin == 255 || n != 4 {
            slice.fill(margin);
        } else {
            for px in slice.as_chunks_mut::<4>().0 {
                px[0] = margin;
                px[1] = margin;
                px[2] = margin;
                px[3] = 255;
            }
        }
    };
    let (above, rest) = out.split_at_mut(y.saturating_mul(stride).min(out.len()));
    if margin == 255 || n != 4 {
        above.fill(margin);
    } else {
        for row in above.chunks_mut(stride) {
            fill_slice(row);
        }
    }
    for row in rest.chunks_mut(stride).take(h) {
        let (start, end) = (x.min(row.len()), x.saturating_add(w).min(row.len()));
        fill_slice(&mut row[..start]);
        fill_slice(&mut row[end..]);
    }
    let below = y.saturating_add(h).saturating_mul(stride).min(out.len());
    if margin == 255 || n != 4 {
        out[below..].fill(margin);
    } else {
        for row in out[below..].chunks_mut(stride) {
            fill_slice(row);
        }
    }
}

/// Maps the colour channels of `n`-byte pixels (gray, or RGB before a
/// fourth byte) through `table`.
fn apply_table(line: &mut [u8], n: usize, table: &[u8; 256]) {
    if n == 1 {
        line.iter_mut().for_each(|v| *v = table[*v as usize]);
        return;
    }
    for px in line.chunks_exact_mut(n) {
        for v in &mut px[..3] {
            *v = table[*v as usize];
        }
    }
}

/// Inverts the first three bytes of each 4-byte pixel, leaving the fourth.
fn flip_rgb(line: &mut [u8]) {
    for px in line.as_chunks_mut::<4>().0 {
        *px = (u32::from_le_bytes(*px) ^ 0x00ff_ffff).to_le_bytes();
    }
}

/// The scale and pixel size a `pw` × `ph` points page is drawn at for
/// sampling: at most `width` pixels wide and [`SAMPLE_MAX_ROWS`] tall,
/// and never wider than that either (an extreme width:height page),
/// scaled down to fit both rather than cut off. The page fills the size
/// to within half a pixel each way.
fn sample_size((pw, ph): (f32, f32), width: f32) -> (f32, i32, i32) {
    if !pw.is_finite() || !ph.is_finite() || pw <= 0.0 || ph <= 0.0 || !width.is_finite() || width <= 0.0 {
        return (1.0, 1, 1);
    }
    let scale = (width.min(SAMPLE_MAX_ROWS as f32) / pw).min(SAMPLE_MAX_ROWS as f32 / ph);
    if !scale.is_finite() || scale <= 0.0 {
        return (1.0, 1, 1);
    }
    (
        scale,
        ((pw * scale).round() as i32).clamp(1, SAMPLE_MAX_ROWS),
        ((ph * scale).round() as i32).clamp(1, SAMPLE_MAX_ROWS),
    )
}

/// The ink box of a `w` × `h` gray picture, or None when it has no ink.
fn content_box(px: &[u8], w: usize, h: usize) -> Option<CropBox> {
    let mut rows = vec![0u32; h];
    let mut cols = vec![0u32; w];
    for (y, row) in px.chunks_exact(w).take(h).enumerate() {
        for (x, &v) in row.iter().enumerate() {
            if v < INK {
                rows[y] += 1;
                cols[x] += 1;
            }
        }
    }
    let span = |counts: &[u32], len: usize| {
        let min = (len as f32 * SPECK).max(1.0);
        let first = counts.iter().position(|&c| c as f32 > min)?;
        let last = counts.iter().rposition(|&c| c as f32 > min)?;
        Some((first as f32 / counts.len() as f32, (last + 1) as f32 / counts.len() as f32))
    };
    let (left, right) = span(&cols, h)?;
    let (top, bottom) = span(&rows, w)?;
    Some(CropBox { left, top, right, bottom })
}

/// A search hit's rectangles (`boxes`, page points) as pixels of `part`, in
/// the part's own frame and clipped to it.
fn part_rects(part: &Part, boxes: &[[f32; 4]]) -> Vec<Rect> {
    let frame = Rect::new(0, 0, part.src.w, part.src.h);
    boxes
        .iter()
        .filter_map(|&[x0, y0, x1, y1]| {
            let px = |v: f32, round: fn(f32) -> f32| round(v * part.scale) as i32;
            let (left, top) = (px(x0, f32::floor) - part.src.x, px(y0, f32::floor) - part.src.y);
            let (right, bottom) = (px(x1, f32::ceil) - part.src.x, px(y1, f32::ceil) - part.src.y);
            Rect::new(left, top, right - left, bottom - top).intersect(&frame)
        })
        .collect()
}

/// The same in 10,000ths of the page's width and height, as cropped to `crop`.
fn page_shares((w, h): (f32, f32), crop: Option<CropBox>, boxes: &[[f32; 4]]) -> Vec<Rect> {
    let b = crop.unwrap_or(CropBox { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 });
    let share = |v: f32, size: f32, from: f32, to: f32| {
        ((v / size - from) / (to - from) * 10_000.0).round().clamp(0.0, 10_000.0) as i32
    };
    boxes
        .iter()
        .map(|&[x0, y0, x1, y1]| {
            let (left, top) = (share(x0, w, b.left, b.right), share(y0, h, b.top, b.bottom));
            let (right, bottom) = (share(x1, w, b.left, b.right), share(y1, h, b.top, b.bottom));
            Rect::new(left, top, right - left, bottom - top)
        })
        .filter(|r| r.w > 0 && r.h > 0)
        .collect()
}

/// The part that shows most of a search hit's first rectangle; the first of
/// those when the parts overlap.
fn hit_part(parts: &[Part], boxes: &[[f32; 4]]) -> usize {
    let first = &boxes[..boxes.len().min(1)];
    let mut best = (0, 0);
    for (i, part) in parts.iter().enumerate() {
        let area: i64 = part_rects(part, first).iter().map(|r| i64::from(r.w) * i64::from(r.h)).sum();
        if area > best.1 {
            best = (i, area);
        }
    }
    best.0
}

/// The book's crop from the content boxes of sample pages, by page index
/// (None for a blank page).
fn book_crop(pages: usize, samples: &[(usize, Option<CropBox>)]) -> Crop {
    let union =
        |parity: usize| samples.iter().filter(|(p, _)| p % 2 == parity).filter_map(|(_, b)| *b).reduce(CropBox::union);
    let (mut odd, mut even) = (union(0), union(1));
    match (odd, even) {
        (Some(a), Some(b)) if a.close_to(b) => (odd, even) = (Some(a.union(b)), Some(a.union(b))),
        // A parity without samples crops like the other.
        (Some(_), None) => even = odd,
        (None, Some(_)) => odd = even,
        _ => {}
    }
    let finish = |b: Option<CropBox>| {
        let b = b?;
        let b = CropBox {
            left: (b.left - CROP_PADDING).max(0.0),
            top: (b.top - CROP_PADDING).max(0.0),
            right: (b.right + CROP_PADDING).min(1.0),
            bottom: (b.bottom + CROP_PADDING).min(1.0),
        };
        ((b.right - b.left) * (b.bottom - b.top) <= KEEP_WHOLE && b.valid()).then_some(b)
    };
    Crop { pages, odd: finish(odd), even: finish(even) }
}

/// The pages sampled for the crop: a few around `near` and the rest spread
/// over the book, skipping the first page (usually a cover) when there are
/// others.
fn crop_samples(pages: usize, near: usize) -> Vec<usize> {
    if pages <= 1 {
        return vec![0; pages];
    }
    let mut out = Vec::with_capacity(CROP_SAMPLES);
    let add = |out: &mut Vec<usize>, p: usize| {
        if (1..pages).contains(&p) && !out.contains(&p) && out.len() < CROP_SAMPLES {
            out.push(p);
        }
    };
    for p in [Some(near), near.checked_add(1), near.checked_sub(1), near.checked_add(2)].into_iter().flatten() {
        add(&mut out, p);
    }
    // The rest evenly spread; finer steps where they land on taken pages.
    let spread = CROP_SAMPLES - out.len();
    for slots in [spread, spread * 2, spread * 4] {
        for i in 0..slots {
            add(&mut out, 1 + (2 * i + 1) * (pages - 1) / (2 * slots));
        }
    }
    out.sort_unstable();
    out
}

/// `max_chars` or so of `text` from its start, whitespace collapsed,
/// ending on a word boundary.
fn opening_words(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        let len = out.chars().count();
        if len > 0 && len + 1 + word.chars().count() > max_chars {
            break;
        }
        if len > 0 {
            out.push(' ');
        }
        out.extend(word.chars().take(max_chars));
    }
    out
}

/// Whether `query` also finds words written with marks it leaves out, the
/// rule EPUB search has (`query_marks` in the crengine shim): not when it
/// types a mark itself, is kana, or is in a script whose marks are vowels and
/// tones (Indic, Thai, Lao, Tibetan, Myanmar, Khmer).
fn ignores_marks(query: &str) -> bool {
    !query.chars().any(|c| {
        matches!(c, '\u{0900}'..='\u{109F}' | '\u{1780}'..='\u{17FF}' | '\u{A8E0}'..='\u{A8FF}'
            | '\u{A9E0}'..='\u{A9FF}' | '\u{AA60}'..='\u{AA7F}')
            || matches!(c, '\u{3040}'..='\u{30FF}' | '\u{FF65}'..='\u{FF9F}')
            || std::iter::once(c).nfkd().any(is_combining_mark)
    })
}

/// `c` as `find_caseless` compares it: in lower case, and without its marks
/// when they are ignored (nothing for a mark on its own).
fn plain(c: char, ignore_marks: bool) -> impl Iterator<Item = char> {
    let parts: Vec<char> =
        if ignore_marks { std::iter::once(c).nfkd().filter(|c| !is_combining_mark(*c)).collect() } else { vec![c] };
    parts.into_iter().flat_map(char::to_lowercase)
}

/// The byte ranges of `needle` in `hay`, ignoring case (and marks, as
/// `ignores_marks` says), without overlaps. A whitespace run matches any
/// whitespace run, line breaks included, as in MuPDF's search.
fn find_caseless(hay: &str, needle: &str, ignore_marks: bool) -> Vec<std::ops::Range<usize>> {
    // None stands for a whitespace run.
    let mut want: Vec<Option<char>> = Vec::new();
    for c in needle.trim().chars() {
        if !c.is_whitespace() {
            want.extend(plain(c, ignore_marks).map(Some));
        } else if want.last() != Some(&None) {
            want.push(None);
        }
    }
    let mut found = Vec::new();
    if want.is_empty() {
        return found;
    }
    let mut from = 0;
    while let Some(first) = hay[from..].chars().next() {
        // A match doesn't start on a mark that is ignored.
        let starts = first.is_whitespace() || plain(first, ignore_marks).next().is_some();
        match starts.then(|| match_caseless(hay, from, &want, ignore_marks)).flatten() {
            Some(end) => {
                found.push(from..end);
                from = end;
            }
            None => from += first.len_utf8(),
        }
    }
    found
}

/// The end of `want` (from `find_caseless`) matched at `start` in `hay`.
fn match_caseless(hay: &str, start: usize, want: &[Option<char>], ignore_marks: bool) -> Option<usize> {
    let mut want = want.iter();
    let mut chars = hay[start..].char_indices().peekable();
    let mut end = start;
    let ignored = |&(_, c): &(usize, char)| ignore_marks && is_combining_mark(c);
    while let Some(w) = want.next() {
        // Marks written apart from their letters.
        while chars.next_if(ignored).is_some() {}
        let (i, c) = chars.next()?;
        end = start + i + c.len_utf8();
        match w {
            None => {
                if !c.is_whitespace() {
                    return None;
                }
                while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {}
            }
            Some(w) => {
                let mut lower = plain(c, ignore_marks);
                if lower.next() != Some(*w) {
                    return None;
                }
                // A letter lowercasing to several must match them all.
                for l in lower {
                    if want.next() != Some(&Some(l)) {
                        return None;
                    }
                }
            }
        }
    }
    while let Some((i, c)) = chars.next_if(ignored) {
        end = start + i + c.len_utf8();
    }
    Some(end)
}

/// Up to `max` characters of `text` (one line) next to a hit, cut on a
/// word boundary: the end of it when `before`, else the start.
fn snippet(text: &str, max: usize, before: bool) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    if before {
        let cut: String = text.chars().skip(count - max).collect();
        match cut.find(char::is_whitespace) {
            Some(i) if i + 1 < cut.len() => cut[i..].trim_start().to_string(),
            _ => cut,
        }
    } else {
        let cut: String = text.chars().take(max).collect();
        match cut.rfind(char::is_whitespace) {
            Some(i) if i > 0 => cut[..i].to_string(),
            _ => cut,
        }
    }
}

/// An open MuPDF document and its own context. Every call goes through the
/// shim, which keeps MuPDF's longjmps on the C side.
struct Pdf {
    ctx: *mut sys::VmCtx,
    doc: *mut sys::VmDoc,
}

/// What the file is called in messages: a comic, else a PDF.
fn noun(path: &Path) -> &'static str {
    match crate::library::format::BookFormat::from_path(path) {
        Some(crate::library::format::BookFormat::Comic) => "comic",
        _ => "PDF",
    }
}

impl Pdf {
    fn open(path: &Path, max_store: usize) -> Result<Self> {
        Self::open_as(path, max_store, noun(path))
    }

    /// [`Self::open`], calling the file `noun` in errors.
    fn open_as(path: &Path, max_store: usize, noun: &str) -> Result<Self> {
        let c_path = CString::new(path.as_os_str().as_encoded_bytes()).context("the file name has a NUL byte")?;
        let fd = crate::library::source::descriptor(path)?;
        // SAFETY: a new context, owned by the returned value or dropped here.
        let ctx = unsafe { sys::vm_ctx_new(max_store) };
        ensure!(!ctx.is_null(), "out of memory opening the {noun}");
        let mut doc = std::ptr::null_mut();
        // SAFETY: ctx is valid; doc is written only on success. The engine
        // owns the descriptor, and takes the display path as the file's name.
        let code = match fd {
            None => unsafe { sys::vm_open(ctx, c_path.as_ptr(), &mut doc) },
            #[cfg(unix)]
            Some(fd) => unsafe { sys::vm_open_fd(ctx, fd.into_raw_fd(), c_path.as_ptr(), &mut doc) },
            #[cfg(windows)]
            Some(never) => match never {},
        };
        if code != sys::VM_OK {
            // SAFETY: the message is copied before the context is dropped.
            let message = unsafe { CStr::from_ptr(sys::vm_error(ctx)) }.to_string_lossy().into_owned();
            unsafe { sys::vm_ctx_drop(ctx) };
            if code == sys::VM_PASSWORD {
                return Err(PasswordProtected.into());
            }
            bail!("Couldn't open the {noun}: {message}");
        }
        Ok(Self { ctx, doc })
    }

    fn check(&self, code: c_int) -> Result<()> {
        if code == sys::VM_OK {
            return Ok(());
        }
        // SAFETY: vm_error returns a NUL-terminated string owned by the context.
        bail!("{}", unsafe { CStr::from_ptr(sys::vm_error(self.ctx)) }.to_string_lossy())
    }

    fn page_count(&self) -> Result<usize> {
        let mut n = 0;
        self.check(unsafe { sys::vm_page_count(self.ctx, self.doc, &mut n) })?;
        Ok(n.max(0) as usize)
    }

    /// The page's size in points; not positive (an empty rectangle) for a
    /// comic page whose image can't be loaded.
    fn page_size(&self, page: usize) -> Result<(f32, f32)> {
        let (mut w, mut h) = (0.0, 0.0);
        self.check(unsafe { sys::vm_page_size(self.ctx, self.doc, c_int::try_from(page)?, &mut w, &mut h) })?;
        Ok((w, h))
    }

    /// Renders `src` of page `page` at `scale` into `out` from byte
    /// `offset`, `n` bytes per pixel (1 gray, 4 RGBA) and `stride` bytes per
    /// row. Returns whether the page draws images.
    #[allow(clippy::too_many_arguments)]
    fn render(
        &self,
        page: usize,
        scale: f32,
        src: Rect,
        n: usize,
        out: &mut [u8],
        offset: usize,
        stride: usize,
    ) -> Result<bool> {
        ensure!(scale.is_finite() && scale > 0.0, "invalid render scale");
        ensure!(src.w > 0 && src.h > 0, "empty part");
        let row_bytes = (src.w as usize).checked_mul(n).context("part width overflow")?;
        let end = (src.h as usize - 1)
            .checked_mul(stride)
            .and_then(|rows| rows.checked_add(row_bytes))
            .and_then(|size| offset.checked_add(size))
            .context("part size overflow")?;
        ensure!(end <= out.len() && stride >= row_bytes, "part outside the page buffer");
        let mut images = 0;
        // SAFETY: the rectangle's rows lie inside `out`, checked above.
        let code = unsafe {
            sys::vm_render(
                self.ctx,
                self.doc,
                c_int::try_from(page)?,
                scale,
                src.x,
                src.y,
                src.w,
                src.h,
                n as c_int,
                out.as_mut_ptr().add(offset),
                c_int::try_from(stride)?,
                &mut images,
            )
        };
        self.check(code)?;
        Ok(images != 0)
    }

    /// The panels of page `page` (of `size` points), drawn small and gray
    /// into `buf` before any contrast. Sized by area, then scaled down to
    /// fit [`SAMPLE_MAX_ROWS`]. Empty when the page has none.
    fn panels(&self, page: usize, (pw, ph): (f32, f32), rtl: bool, buf: &mut Vec<u8>) -> Result<Vec<CropBox>> {
        let width = (PANEL_SAMPLE_AREA * pw / ph).sqrt();
        let (scale, w, h) = sample_size((pw, ph), width);
        buf.clear();
        buf.resize(w as usize * h as usize, 255);
        self.render(page, scale, Rect::new(0, 0, w, h), 1, buf, 0, w as usize)?;
        Ok(panels::panels(buf, w as usize, h as usize, rtl))
    }

    /// The ink box of page `page` (of `size` points), drawn small into `buf`.
    fn content_box(&self, page: usize, (pw, ph): (f32, f32), buf: &mut Vec<u8>) -> Result<Option<CropBox>> {
        let (scale, w, h) = sample_size((pw, ph), CROP_SAMPLE_WIDTH);
        buf.clear();
        buf.resize(w as usize * h as usize, 255);
        self.render(page, scale, Rect::new(0, 0, w, h), 1, buf, 0, w as usize)?;
        Ok(content_box(buf, w as usize, h as usize))
    }

    /// (depth, title, page) per outline entry, depth first.
    fn outline(&self) -> Result<Vec<(usize, String, Option<usize>)>> {
        extern "C" fn entry(user: *mut c_void, depth: c_int, title: *const c_char, page: c_int) {
            // SAFETY: `user` is the Vec below; the title is NUL-terminated.
            let out = unsafe { &mut *(user as *mut Vec<(usize, String, Option<usize>)>) };
            push_outline_entry(out, depth, unsafe { CStr::from_ptr(title) }.to_bytes(), page);
        }
        let mut out: Vec<(usize, String, Option<usize>)> = Vec::new();
        let user = &mut out as *mut _ as *mut c_void;
        self.check(unsafe { sys::vm_outline(self.ctx, self.doc, entry, user) })?;
        Ok(out)
    }

    /// The Info value `key`, cut to [`METADATA_BYTES`].
    fn metadata(&self, key: &CStr) -> Option<String> {
        let mut buf = [0 as c_char; METADATA_BYTES];
        let n = unsafe { sys::vm_metadata(self.ctx, self.doc, key.as_ptr(), buf.as_mut_ptr(), buf.len() as c_int) };
        if n < 0 {
            return None;
        }
        // SAFETY: MuPDF NUL-terminates what it copies, even when it cuts.
        let bytes = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_bytes();
        let value = cut_text(bytes).trim().to_string();
        (!value.is_empty()).then_some(value)
    }

    fn page_text(&self, page: usize) -> Result<String> {
        let (mut text, mut len) = (std::ptr::null_mut(), 0usize);
        self.check(unsafe { sys::vm_page_text(self.ctx, self.doc, c_int::try_from(page)?, &mut text, &mut len) })?;
        Ok(take_text(text, len))
    }

    /// The hits of `needle` on the page, each as its rectangles in points
    /// (`[x0, y0, x1, y1]`, one per line it spans), and the page's text
    /// when there are any (from the same pass, so hyphenated line ends are
    /// joined as the search joins them).
    /// `scratch` holds MuPDF's quads and marks, kept across a search's
    /// pages; only the first `count` of each are read back.
    fn search(
        &self,
        page: usize,
        needle: &CStr,
        ignore_marks: bool,
        scratch: &mut SearchScratch,
    ) -> Result<(Vec<Vec<[f32; 4]>>, String)> {
        let SearchScratch { quads, marks } = scratch;
        quads.resize(SEARCH_PAGE_QUADS * 8, 0.0);
        marks.resize(SEARCH_PAGE_QUADS, 0);
        let mut count = 0;
        let (mut text, mut len) = (std::ptr::null_mut(), 0usize);
        let code = unsafe {
            sys::vm_search(
                self.ctx,
                self.doc,
                c_int::try_from(page)?,
                needle.as_ptr(),
                c_int::from(ignore_marks),
                quads.as_mut_ptr(),
                marks.as_mut_ptr(),
                SEARCH_PAGE_QUADS as c_int,
                &mut count,
                &mut text,
                &mut len,
            )
        };
        self.check(code)?;
        let text = take_text(text, len);
        let mut hits: Vec<Vec<[f32; 4]>> = Vec::new();
        for (q, &mark) in quads.as_chunks::<8>().0.iter().zip(marks.iter()).take(count.max(0) as usize) {
            let xs = [q[0], q[2], q[4], q[6]];
            let ys = [q[1], q[3], q[5], q[7]];
            let rect = [
                xs.iter().copied().fold(f32::INFINITY, f32::min),
                ys.iter().copied().fold(f32::INFINITY, f32::min),
                xs.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                ys.iter().copied().fold(f32::NEG_INFINITY, f32::max),
            ];
            match hits.get_mut(mark.max(0) as usize) {
                Some(hit) => hit.push(rect),
                None => hits.push(vec![rect]),
            }
        }
        Ok((hits, text))
    }
}

/// The text a `vm_` call returned (`len` bytes, or null), freed.
fn take_text(text: *mut c_char, len: usize) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: a non-null `text` holds `len` bytes, malloc'ed by the shim.
    let s = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text as *const u8, len) }).into_owned();
    unsafe { sys::vm_free(text.cast()) };
    s
}

impl Drop for Pdf {
    fn drop(&mut self) {
        // SAFETY: both were created by `open` and are dropped once, the
        // document first.
        unsafe {
            sys::vm_doc_drop(self.ctx, self.doc);
            sys::vm_ctx_drop(self.ctx);
        }
    }
}

/// What the library shows of a PDF: the Info title and author, empty when
/// missing.
#[derive(Debug, Default, PartialEq)]
pub struct Info {
    pub title: String,
    pub authors: String,
}

/// The entry called `name` (any case) in the ZIP or TAR archive at `path`, or
/// None when there is none or it is larger than `limit` bytes. Opens a
/// context of its own like [`info`].
pub fn archive_entry(path: &Path, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
    let c_path = CString::new(path.as_os_str().as_encoded_bytes()).context("the file name has a NUL byte")?;
    let c_name = CString::new(name).context("the entry name has a NUL byte")?;
    let fd = crate::library::source::descriptor(path)?;
    // SAFETY: a new context, dropped before returning.
    let ctx = unsafe { sys::vm_ctx_new(LIBRARY_STORE_BYTES) };
    ensure!(!ctx.is_null(), "out of memory opening the archive");
    let (mut data, mut len) = (std::ptr::null_mut(), 0usize);
    // SAFETY: ctx is valid; on success data is null or holds len bytes, freed below.
    let code = match fd {
        None => unsafe { sys::vm_archive_entry(ctx, c_path.as_ptr(), c_name.as_ptr(), limit, &mut data, &mut len) },
        #[cfg(windows)]
        Some(never) => match never {},
        #[cfg(unix)]
        Some(fd) => unsafe {
            sys::vm_archive_entry_fd(ctx, fd.into_raw_fd(), c_name.as_ptr(), limit, &mut data, &mut len)
        },
    };
    let result = if code == sys::VM_OK {
        // SAFETY: as above; the bytes are copied before they are freed.
        Ok((!data.is_null()).then(|| unsafe { std::slice::from_raw_parts(data, len) }.to_vec()))
    } else {
        Err(anyhow::anyhow!("{}", unsafe { CStr::from_ptr(sys::vm_error(ctx)) }.to_string_lossy()))
    };
    unsafe {
        sys::vm_free(data.cast());
        sys::vm_ctx_drop(ctx);
    }
    result
}

/// The title and author of the PDF or comic at `path` (`noun` names it in
/// errors; a comic has neither). Fails for files MuPDF can't
/// open or repair, with [`PasswordProtected`] for locked ones.
pub fn info(path: &Path, noun: &str) -> Result<Info> {
    let pdf = Pdf::open_as(path, LIBRARY_STORE_BYTES, noun)?;
    ensure!(pdf.page_count()? > 0, "The {noun} has no pages");
    Ok(Info {
        title: pdf.metadata(c"info:Title").unwrap_or_default(),
        authors: pdf.metadata(c"info:Author").unwrap_or_default(),
    })
}

/// The PDF's cover: page 1 cropped to its content like a book page, fit
/// inside `width` × `height`, or filling it cropped centred when `fill` is
/// true. Returns its size and RGBA pixels.
pub fn cover(path: &Path, width: u32, height: u32, fill: bool) -> Result<(u32, u32, Vec<u8>)> {
    let pdf = Pdf::open(path, LIBRARY_STORE_BYTES)?;
    let (pw, ph) = pdf.page_size(0)?;
    ensure!(pw.is_finite() && ph.is_finite() && pw > 0.0 && ph > 0.0, "page 1 has no size");
    let found = pdf.content_box(0, (pw, ph), &mut Vec::new())?;
    let b = book_crop(1, &[(0, found)]).odd.unwrap_or(CropBox { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 });
    let (bw, bh) = ((b.right - b.left) * pw, (b.bottom - b.top) * ph);
    let (sx, sy) = (width as f32 / bw, height as f32 / bh);
    let scale = if fill { sx.max(sy) } else { sx.min(sy) };
    ensure!(scale.is_finite() && scale > 0.0, "page 1 has invalid scale");
    let w = ((bw * scale).round() as u32).clamp(1, width);
    let h = ((bh * scale).round() as u32).clamp(1, height);
    // Fill's overflow is cut off centred.
    let x = b.left * pw * scale + ((bw * scale - w as f32) / 2.0).max(0.0);
    let y = b.top * ph * scale + ((bh * scale - h as f32) / 2.0).max(0.0);
    let src = Rect::new(x.round() as i32, y.round() as i32, w as i32, h as i32);
    let mut px = vec![255; w as usize * h as usize * 4];
    pdf.render(0, scale, src, 4, &mut px, 0, w as usize * 4)?;
    Ok((w, h, px))
}

/// The text of the first pages, whitespace collapsed, until it holds
/// `limit` bytes: empty for scans. Pages whose text can't be read are skipped.
pub fn sample_text(path: &Path, limit: usize) -> Result<String> {
    let pdf = Pdf::open(path, LIBRARY_STORE_BYTES)?;
    let mut text = String::new();
    for page in 0..pdf.page_count()?.min(SAMPLE_PAGES) {
        let Ok(page_text) = pdf.page_text(page) else { continue };
        for word in page_text.split_whitespace() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(word);
        }
        if text.len() >= limit {
            break;
        }
    }
    Ok(text)
}

struct Search {
    query: String,
    needle: CString,
    next: usize,
    found: usize,
    status: SearchStatus,
    scratch: SearchScratch,
}

/// [`Pdf::search`]'s buffers (about 18 KiB), allocated once per search.
#[derive(Default)]
struct SearchScratch {
    quads: Vec<f32>,
    marks: Vec<c_int>,
}

/// What a page's parts depend on besides the page: its crop, the view,
/// Panels on a comic, the direction and the viewport's size.
type PartsKey = (usize, Option<CropBox>, View, bool, bool, (i32, i32));

/// An open PDF on `verso-book`: the view it is shown in and the page and
/// part on screen.
pub struct PdfDocument {
    pdf: Pdf,
    pages: usize,
    screen: (u32, u32),
    viewport: Rect,
    view: PdfView,
    page: usize,
    part: usize,
    sizes: HashMap<usize, (f32, f32)>,
    /// Panels found per page and direction (empty where there are none),
    /// beside `sizes`. At most `panel_cap` entries: the page farthest
    /// from a new one makes room (found again if it comes back).
    panel_boxes: HashMap<(usize, bool), Vec<CropBox>>,
    panel_cap: usize,
    /// The last parts worked out, with what they came from: drawing a page
    /// asks for its parts several times.
    parts_memo: Option<(PartsKey, Arc<[Part]>)>,
    /// Whether a page drew images, for the pages drawn so far.
    images: HashMap<usize, bool>,
    /// ComicInfo's `Manga` direction, read at open (comics only); the
    /// view's `direction` override wins over it.
    comic_rtl: Option<crate::library::PageProgression>,
    gamma: Option<[u8; 256]>,
    search: Option<Search>,
    /// A comic: its pages are pictures, which dark mode leaves as they are.
    comic: bool,
    path: std::path::PathBuf,
    metadata: Option<Metadata>,
}

impl PdfDocument {
    /// Opens the PDF at `path` for a `screen`-sized display with `layout`'s
    /// bars, in `view` (the defaults when None). Computes the crop when the
    /// view has none for this file, sampling pages around `near`.
    pub fn open(
        path: &Path,
        screen: (u32, u32),
        dpi: u32,
        layout: &PageLayout,
        view: Option<PdfView>,
        near: usize,
    ) -> Result<Self> {
        let pdf = Pdf::open(path, STORE_BYTES)?;
        let pages = pdf.page_count()?;
        ensure!(pages > 0, "The PDF has no pages");
        let mut view = view.unwrap_or_default();
        view.contrast = PdfView::CONTRAST.clamp(view.contrast);
        view.contrast_percent = view.contrast_percent.map(|p| PdfView::CONTRAST_PERCENT.clamp(i32::from(p)) as u16);
        view.zoom_percent = view.zoom_percent.map(|z| PdfView::ZOOM_PERCENT.clamp(i32::from(z)) as u16);
        view.manual_crop = view.manual_crop.map(ManualCrop::clamped);
        let mut d = Self {
            pdf,
            pages,
            screen,
            viewport: viewport(screen.0, screen.1, dpi, layout),
            view,
            page: 0,
            part: 0,
            sizes: HashMap::new(),
            panel_boxes: HashMap::new(),
            panel_cap: PANEL_PAGES,
            parts_memo: None,
            images: HashMap::new(),
            comic_rtl: None,
            gamma: None,
            search: None,
            comic: crate::library::format::BookFormat::from_path(path)
                == Some(crate::library::format::BookFormat::Comic),
            path: path.to_owned(),
            metadata: None,
        };
        if d.comic {
            // The metadata `Reply::Opened` carries anyway, read once.
            d.comic_rtl = Document::metadata(&mut d).page_progression;
        }
        d.rebuild_gamma();
        if d.view.effective_crop_mode() == CropMode::Auto && d.view.boxes.is_none_or(|c| c.pages != pages) {
            let started = Instant::now();
            d.view.boxes = Some(d.compute_crop(near.min(pages - 1)));
            log::info!("pdf crop {:?} in {:?}", d.view.boxes, started.elapsed());
        }
        Ok(d)
    }

    /// The view the PDF is shown in, with its crop.
    pub fn view(&self) -> &PdfView {
        &self.view
    }

    /// Whether this book reads right to left: the view's `direction`
    /// override, else ComicInfo's `Manga`, else left to right. PDFs act
    /// left to right (their `direction` only ever comes from a comic).
    pub fn rtl(&self) -> bool {
        if !self.comic {
            return false;
        }
        matches!(self.view.direction.or(self.comic_rtl), Some(crate::library::PageProgression::Rtl))
    }

    /// Shows the PDF in `view`, keeping the computed crop when `view` has
    /// none for this file. The page stays; a part the new view lacks reads
    /// as the page's first. Switching Panels or direction resets to the
    /// page's first part, so a Width part 2 never lands on panel 2.
    pub fn set_view(&mut self, mut view: PdfView) {
        let grid = |v: &PdfView| v.view == View::Grid;
        let panels_changed =
            view.panels != self.view.panels || view.direction != self.view.direction || grid(&view) != grid(&self.view);
        if view.boxes.is_none_or(|c| c.pages != self.pages) {
            view.boxes = self.view.boxes;
        }
        view.contrast = PdfView::CONTRAST.clamp(view.contrast);
        view.contrast_percent = view.contrast_percent.map(|p| PdfView::CONTRAST_PERCENT.clamp(i32::from(p)) as u16);
        view.zoom_percent = view.zoom_percent.map(|z| PdfView::ZOOM_PERCENT.clamp(i32::from(z)) as u16);
        view.manual_crop = view.manual_crop.map(ManualCrop::clamped);
        self.view = view;
        self.rebuild_gamma();
        if self.view.effective_crop_mode() == CropMode::Auto && self.view.boxes.is_none_or(|c| c.pages != self.pages) {
            let started = Instant::now();
            self.view.boxes = Some(self.compute_crop(self.page.min(self.pages - 1)));
            log::info!("pdf crop {:?} in {:?}", self.view.boxes, started.elapsed());
        }
        if panels_changed {
            self.part = 0;
        }
        self.part();
    }

    /// Draws the following pages at a fit and zoom chosen by a gesture. The
    /// crop, contrast and page stay, unlike `set_view`.
    pub fn set_fixed_mode(&mut self, view: View, zoom_percent: u16) {
        let zoom_percent = Some(PdfView::ZOOM_PERCENT.clamp(i32::from(zoom_percent)) as u16);
        if (self.view.view, self.view.zoom_percent) != (view, zoom_percent) {
            self.view.view = view;
            self.view.zoom_percent = zoom_percent;
            self.part = 0;
        }
    }

    fn rebuild_gamma(&mut self) {
        let gamma = match self.view.contrast_percent {
            Some(pct) => {
                let p = PdfView::CONTRAST_PERCENT.clamp(i32::from(pct)) as u16;
                (p != 100).then_some(f32::from(p) / 100.0)
            }
            None => {
                let c = PdfView::CONTRAST.clamp(self.view.contrast);
                (c != 0).then(|| 1.25f32.powi(c))
            }
        };
        self.gamma = gamma.map(|g| std::array::from_fn(|v| (255.0 * (v as f32 / 255.0).powf(g)).round() as u8));
    }

    fn compute_crop(&mut self, near: usize) -> Crop {
        let mut samples = Vec::new();
        let mut buf = Vec::new();
        for page in crop_samples(self.pages, near) {
            let Ok(size) = self.size(page) else { continue };
            match self.pdf.content_box(page, size, &mut buf) {
                Ok(found) => samples.push((page, found)),
                Err(e) => log::warn!("pdf crop: page {}: {e:#}", page + 1),
            }
        }
        book_crop(self.pages, &samples)
    }

    fn size(&mut self, page: usize) -> Result<(f32, f32)> {
        if let Some(&size) = self.sizes.get(&page) {
            return Ok(size);
        }
        let size = match self.pdf.page_size(page)? {
            (w, h) if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 => (w, h),
            // A comic page whose image MuPDF can't load (or a malformed PDF
            // MediaBox) has no valid size: it shows blank, filling the
            // viewport, rather than failing.
            _ => {
                log::warn!("pdf: page {} has no valid size", page + 1);
                (self.viewport.w.max(1) as f32, self.viewport.h.max(1) as f32)
            }
        };
        self.sizes.insert(page, size);
        Ok(size)
    }

    /// The panels of page `page`, found once per direction and cached
    /// (empty where there are none, failures included), invalid boxes
    /// dropped here so every caller indexes the same list. `rtl` orders
    /// each band right to left, and a spread's right page first. Only
    /// Panels view and a long-press call this.
    pub fn panels(&mut self, page: usize, rtl: bool) -> Vec<CropBox> {
        if let Some(found) = self.panel_boxes.get(&(page, rtl)) {
            return found.clone();
        }
        let started = Instant::now();
        let found = self
            .size(page)
            .and_then(|size| self.pdf.panels(page, size, rtl, &mut Vec::new()))
            .unwrap_or_else(|e| {
                log::warn!("pdf panels: page {}: {e:#}", page + 1);
                Vec::new()
            })
            .into_iter()
            .filter(|b| b.valid())
            .collect::<Vec<_>>();
        log::info!("pdf panels: page {}: {} in {:?}", page + 1, found.len(), started.elapsed());
        if self.panel_boxes.len() >= self.panel_cap
            && let Some(&far) = self.panel_boxes.keys().max_by_key(|(p, _)| p.abs_diff(page))
        {
            self.panel_boxes.remove(&far);
        }
        self.panel_boxes.insert((page, rtl), found.clone());
        found
    }

    /// The index of the panel of page `page` under `point` (fractions of
    /// the page), or the nearest panel's when the point is in a gutter;
    /// None when the page has no panels, or the point is off the page.
    /// `rtl` orders the panels.
    pub fn panel_at(&mut self, page: usize, point: (f32, f32), rtl: bool) -> Option<usize> {
        let boxes = self.panels(page, rtl);
        let (x, y) = point;
        if boxes.is_empty() || !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return None;
        }
        let inside = |b: &CropBox| b.left <= x && x <= b.right && b.top <= y && y <= b.bottom;
        if let Some(i) = boxes.iter().position(inside) {
            return Some(i);
        }
        // In a gutter: the nearest box, by the gap to it.
        boxes
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let dx = (b.left - x).max(x - b.right).max(0.0);
                let dy = (b.top - y).max(y - b.bottom).max(0.0);
                (i, dx * dx + dy * dy)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The parts of page `page` in the current view. With Panels on a comic
    /// they are its panels in the book's direction; `panels` on a PDF acts
    /// as off, and Page, Width and Columns never detect.
    pub fn parts(&mut self, page: usize) -> Result<Arc<[Part]>> {
        let crop = self.crop(page);
        let rtl = self.rtl();
        let detect = self.view.panels && self.comic;
        let zoom = (self.view.view == View::Zoom).then(|| self.view.effective_zoom_percent());
        let key = (page, crop, self.view.view, detect, rtl, (self.viewport.w, self.viewport.h));
        if zoom.is_none()
            && let Some((k, parts)) = &self.parts_memo
            && *k == key
        {
            return Ok(parts.clone());
        }
        let size = self.size(page)?;
        let parts: Arc<[Part]> = if let Some(z) = zoom {
            zoom_parts(size, crop, z, rtl, key.5).into()
        } else {
            let panels = if detect { self.panels(page, rtl) } else { Vec::new() };
            page_parts(size, crop, self.view.view, &panels, rtl, key.5).into()
        };
        if zoom.is_none() {
            self.parts_memo = Some((key, parts.clone()));
        }
        Ok(parts)
    }

    /// Page `page`'s crop box in the active crop mode.
    fn crop(&self, page: usize) -> Option<CropBox> {
        match self.view.effective_crop_mode() {
            CropMode::Off => None,
            CropMode::Auto | CropMode::Unknown => self.view.boxes.and_then(|c| c.for_page(page)),
            CropMode::Manual => Some(self.view.effective_manual_crop().to_crop_box()),
        }
    }

    /// Moves to part `part` of page `page` (both clamped);
    /// `thread::LAST_PART` or any part past the end is the last one.
    pub fn go_to(&mut self, page: usize, part: usize) {
        self.page = page.min(self.pages - 1);
        let parts = self.parts(self.page).map_or(1, |p| p.len());
        self.part = part.min(parts - 1);
    }

    /// Moves to the part that shows the top of the one `p` named on the
    /// screen and with the bars of `named_in`. Panels and Grid quarters are
    /// the same ones in any viewport, so there the number stands.
    pub fn go_to_same_place(&mut self, p: &Position, dpi: u32, named_in: &PartsLayout) -> Result<()> {
        self.go_to_position(p)?;
        let now = self.viewport;
        let before = viewport(named_in.screen.0, named_in.screen.1, dpi, &named_in.page);
        if before == now || self.view.view == View::Grid || self.view.panels && self.comic {
            return Ok(());
        }
        self.viewport = before;
        let old = self.parts(self.page);
        self.viewport = now;
        let part = parse_position(p).map_or(0, |(_, part)| part);
        let old = old?;
        let from = old.get(part).or(old.first()).context("page without parts")?;
        let parts = self.parts(self.page)?;
        self.part = part_at_top_of(from, &parts, self.rtl());
        Ok(())
    }

    /// The current part and the current page's part count.
    pub fn part(&mut self) -> (usize, usize) {
        let parts = self.parts(self.page).map_or(1, |p| p.len());
        if self.part >= parts {
            self.part = 0;
        }
        (self.part, parts)
    }

    /// The current page and part.
    pub fn here(&mut self) -> (usize, usize) {
        (self.page, self.part().0)
    }

    /// The page and progress of `position`, without moving.
    pub fn locate(&mut self, position: &Position) -> Option<(usize, u32)> {
        let (page, _) = parse_position(position).filter(|(page, _)| *page < self.pages)?;
        Some((page, self.progress(page, 0, 1)))
    }

    fn progress(&self, page: usize, part: usize, parts: usize) -> u32 {
        progress_at(page as f64 + part as f64 / parts.max(1) as f64, self.pages)
    }

    /// The opening words of page `page`, for a page bookmark. A page
    /// without text gives an empty end and text.
    pub fn page_opening(&mut self, page: usize, max_chars: usize) -> Result<Opening> {
        ensure!(page < self.pages, "The page is no longer in the book.");
        let text = opening_words(&self.pdf.page_text(page)?, max_chars);
        let start = position(page, 0);
        let end = if text.is_empty() { Position::default() } else { start.clone() };
        Ok(Opening { range: TextRange { start, end }, text, offset: None })
    }

    /// Page `page`'s extractable text in logical reading order, preserving
    /// paragraph breaks and bounded at `max_chars`. Empty on image-only pages.
    pub fn page_text(&mut self, page: usize, max_chars: usize) -> Result<super::PageText> {
        ensure!(page < self.pages, "The page is no longer in the book.");
        let raw = self.pdf.page_text(page)?;
        let (text, truncated) = super::normalize_page_text(&raw, max_chars);
        let has_images = self.comic || self.images.get(&page).copied().unwrap_or(false);
        Ok(super::PageText { text, truncated, has_images })
    }

    /// A search hit's rectangles (`boxes`, page points) on screen, over the
    /// part `at` names (its page's first when the part no longer exists),
    /// mapped through the crop, scale and part.
    ///
    /// Continuous pages have no place on the screen of their own: there the
    /// rects are in 10,000ths of the page's width and height, as cropped.
    pub fn hit_rects(&mut self, at: &Position, boxes: &[[f32; 4]]) -> Result<Vec<Rect>> {
        let (page, part) =
            parse_position(at).filter(|(page, _)| *page < self.pages).context("The page is no longer in the book.")?;
        if self.view.continuous {
            let (w, h) = self.size(page)?;
            let crop = self.crop(page).filter(|b| b.valid());
            return Ok(page_shares((w, h), crop, boxes));
        }
        let parts = self.parts(page)?;
        let part = parts.get(part).or(parts.first()).context("page without parts")?;
        let (x, y) = (self.viewport.x + part.at.x, self.viewport.y + part.at.y);
        Ok(part_rects(part, boxes).into_iter().map(|r| Rect { x: r.x + x, y: r.y + y, ..r }).collect())
    }

    /// Where the current part is drawn: its screen offset (viewport plus
    /// its placement), its source rectangle, and its scale. None when the
    /// page has no parts.
    pub fn drawn_part(&mut self) -> Option<(i32, i32, Rect, f32)> {
        let parts = self.parts(self.page).ok()?;
        let part = parts.get(self.part().0)?;
        Some((self.viewport.x + part.at.x, self.viewport.y + part.at.y, part.src, part.scale))
    }

    /// The geometry of the current page when it is drawn whole, at Page fit;
    /// None in the other views and Panels, where a part shows only some of it.
    pub fn drawn_whole(&mut self) -> Option<FixedFrame> {
        if self.view.view != View::Page || self.view.panels && self.comic {
            return None;
        }
        self.fixed_geometry(self.page, View::Page, self.view.effective_zoom_percent(), (0.0, 0.0)).ok()
    }

    /// Where a long-press at screen point `at` zooms, on part `part` of
    /// page `page` as shown: mapped back through the viewport offset and
    /// the part's `at`, `src` and scale (the inverse of `hit_rects`). The
    /// panel under it (the nearest when the point is in a gutter), else,
    /// on a page without panels, the Grid quarter under it. None when the
    /// press is off the page.
    pub fn zoom_at_screen(&mut self, page: usize, part: usize, at: Point) -> Option<Zoom> {
        let parts = self.parts(page).ok()?;
        let part = parts.get(part).or_else(|| parts.first())?;
        let drawn = Rect::new(self.viewport.x + part.at.x, self.viewport.y + part.at.y, part.src.w, part.src.h);
        if !drawn.contains(at) {
            return None;
        }
        let (pw, ph) = self.size(page).ok()?;
        let point = (
            (part.src.x as f32 + (at.x - drawn.x) as f32) / part.scale / pw,
            (part.src.y as f32 + (at.y - drawn.y) as f32) / part.scale / ph,
        );
        let rtl = self.rtl();
        if let Some(panel) = self.panel_at(page, point, rtl) {
            return Some(Zoom::Panel(panel));
        }
        let whole = CropBox { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
        let b = self.crop(page).filter(|b| b.valid()).unwrap_or(whole);
        Some(Zoom::Quarter(grid_cell_at(b, point, rtl)))
    }

    /// `dark`: a comic's part is drawn pre-flipped, so the screen shows it
    /// as it is; a PDF's is flipped with the rest of the screen.
    fn draw_part(&mut self, out: &mut [u8], stride: usize, n: usize, dark: bool) -> Result<()> {
        let (index, _) = self.part();
        let part = self.parts(self.page)?[index];
        self.draw_frame(self.page, part, out, stride, n, dark)
    }

    /// Computes the viewport region geometry for `page` at `view`,
    /// `zoom_percent` and fractional `pan` (`0..=1`). At Page fit it lies where
    /// `draw` puts the page, which `fixed_frame` can round a pixel away: a
    /// region and the page's own pixels stand in for each other.
    pub fn fixed_geometry(
        &mut self,
        page: usize,
        view: View,
        zoom_percent: u16,
        pan: (f32, f32),
    ) -> Result<FixedFrame> {
        ensure!(page < self.pages, "The page is no longer in the book.");
        let size = self.size(page)?;
        let crop = self.crop(page);
        let viewport = (self.viewport.w, self.viewport.h);
        let mut frame = fixed_frame(size, crop, view, zoom_percent, pan, viewport);
        if view == View::Page
            && let [whole] = page_parts(size, crop, view, &[], false, viewport)[..]
        {
            (frame.src, frame.at) = (whole.src, whole.at);
        }
        Ok(frame)
    }

    /// Renders a viewport-sized region of `page` at `view`, `zoom_percent` and
    /// fractional `pan` (`0..=1`), reusing crop, contrast gamma, inversion and
    /// dithering without mutating `self.page` or `self.part`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_fixed_region(
        &mut self,
        page: usize,
        view: View,
        zoom_percent: u16,
        pan: (f32, f32),
        out: &mut [u8],
        stride: usize,
        n: usize,
        dark: bool,
    ) -> Result<FixedFrame> {
        let frame = self.fixed_geometry(page, view, zoom_percent, pan)?;
        self.draw_frame(page, frame.part(), out, stride, n, dark)?;
        Ok(frame)
    }

    /// Draws the pages around a place for Continuous mode, more than the
    /// screen shows and ahead in the direction of `travel`, from the start of
    /// `out` with rows of the area's width. The place is `leading` and `pan`,
    /// kept inside the book. Only the pages' own pixels are written: what
    /// is around them is the reader's to fill. A page that fails is left blank.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_fixed_continuous(
        &mut self,
        leading: usize,
        view: View,
        zoom_percent: u16,
        pan: (f32, f32),
        travel: (f32, f32),
        gap_px: f32,
        out: &mut [u8],
        n: usize,
        dark: bool,
    ) -> Result<ContinuousFrame> {
        let vp = (self.viewport.w, self.viewport.h);
        ensure!(vp.0 > 0 && vp.1 > 0, "empty viewport");
        let pan_x = if pan.0.is_finite() { pan.0.clamp(0.0, 1.0) } else { 0.0 };
        let pan_y = if pan.1.is_finite() { pan.1.clamp(0.0, 1.0) } else { 0.0 };
        let pages = self.pages;
        let size_of = |doc: &mut Self, p: usize| (doc.size(p).unwrap_or((600.0, 840.0)), doc.crop(p));
        let metrics_of = |doc: &mut Self, p: usize| -> FixedPageMetrics {
            let (size, crop) = size_of(doc, p);
            fixed_page_metrics(p, size, crop, view, zoom_percent, gap_px, vp)
        };
        // Keeps a place past the last page's bottom inside the book.
        let (leading, pan_y, ..) = scroll_continuous(leading, pan_y, 0.0, pages, vp.1, |p| metrics_of(self, p));
        let area = continuous_area(leading, (pan_x, pan_y), travel, pages, self.viewport, out.len() / n, |p| {
            let slot = metrics_of(self, p).slot;
            let (size, crop) = size_of(self, p);
            let mut frame = fixed_frame(size, crop, view, zoom_percent, (0.0, 0.0), vp);
            frame.dy = slot;
            frame.rows = continuous_rows(slot, vp.1);
            (frame, slot)
        });
        let stride = area.width as usize * n;
        ensure!(out.len() >= stride * area.height as usize, "area buffer too small");

        let flip = if (dark && self.comic) ^ self.view.invert { 0xff } else { 0 };
        let clamp_i32 = |v: f64| v.round().clamp((i32::MIN / 2) as f64, (i32::MAX / 2) as f64) as i32;
        let mut failed = None;
        for part in area.pages.iter().filter(|p| p.drawn.h > 0) {
            let (page, drawn, scale) = (part.page, part.drawn, part.frame.scale);
            let ((pw, ph), crop) = size_of(self, page);
            let (left, top) = crop.filter(|b| b.valid()).map_or((0.0, 0.0), |b| (b.left, b.top));
            let src = Rect::new(
                clamp_i32(f64::from(left) * f64::from(pw) * f64::from(scale)).saturating_add(part.drawn_x),
                clamp_i32(f64::from(top) * f64::from(ph) * f64::from(scale) + f64::from(-part.top.min(0.0))),
                drawn.w,
                drawn.h,
            );
            let offset = drawn.y as usize * stride;
            let images = self.pdf.render(page, scale, src, n, out, offset, stride);
            let rows =
                out[offset..].chunks_mut(stride).take(drawn.h as usize).map(|row| &mut row[..drawn.w as usize * n]);
            let images = match images {
                Ok(images) => images,
                Err(e) => {
                    rows.for_each(|line| line.fill(255));
                    if flip != 0 && n == 4 {
                        out[offset..].chunks_mut(stride).take(drawn.h as usize).for_each(|row| {
                            flip_rgb(&mut row[..drawn.w as usize * n]);
                        });
                    }
                    failed.get_or_insert((page, format!("{e:#}")));
                    continue;
                }
            };
            self.images.insert(page, images);
            let dither = images && n == 1;
            if self.gamma.is_none() && flip == 0 && !dither {
                continue;
            }
            if dither {
                for (row, line) in rows.enumerate() {
                    if let Some(gamma) = &self.gamma {
                        apply_table(line, 1, gamma);
                    }
                    dither_row(line, 0, drawn.y as usize + row);
                    if flip != 0 {
                        line.iter_mut().for_each(|v| *v ^= flip);
                    }
                }
            } else if n == 4 && self.gamma.is_none() {
                rows.for_each(flip_rgb);
            } else {
                let table = std::array::from_fn(|v| self.gamma.as_ref().map_or(v as u8, |g| g[v]) ^ flip);
                rows.for_each(|line| apply_table(line, n, &table));
            }
        }
        Ok(ContinuousFrame { leading, pan_x, pan_y, area, failed })
    }

    fn draw_frame(
        &mut self,
        page: usize,
        part: Part,
        out: &mut [u8],
        stride: usize,
        n: usize,
        dark: bool,
    ) -> Result<()> {
        let (screen_w, screen_h) = (self.screen.0 as usize, self.screen.1 as usize);
        ensure!(stride >= screen_w * n && out.len() >= stride * screen_h, "page buffer too small");
        ensure!(
            part.scale.is_finite()
                && part.scale > 0.0
                && part.src.w > 0
                && part.src.h > 0
                && part.src.w <= self.viewport.w
                && part.src.h <= self.viewport.h,
            "part outside viewport"
        );
        let (x, y) = (self.viewport.x + part.at.x, self.viewport.y + part.at.y);
        ensure!(
            x >= 0
                && y >= 0
                && x.saturating_add(part.src.w) <= self.screen.0 as i32
                && y.saturating_add(part.src.h) <= self.screen.1 as i32,
            "part outside the screen"
        );
        let offset = y as usize * stride + x as usize * n;
        let flip = if (dark && self.comic) ^ self.view.invert { 0xff } else { 0 };
        let margin = if self.view.invert { 0 } else { 255 };
        // MuPDF clears the part itself.
        fill_around(
            out,
            stride,
            n,
            (x as usize * n, y as usize),
            (part.src.w as usize * n, part.src.h as usize),
            margin,
        );
        let images = self.pdf.render(page, part.scale, part.src, n, out, offset, stride)?;
        self.images.insert(page, images);
        // Pictures on a gray screen are dithered to the panel's grays (the
        // whole part: MuPDF only says whether the page drew any).
        let dither = images && n == 1;
        if self.gamma.is_none() && flip == 0 && !dither {
            return Ok(());
        }
        let rows =
            out[offset..].chunks_mut(stride).take(part.src.h as usize).map(|row| &mut row[..part.src.w as usize * n]);
        if dither {
            for (row, line) in rows.enumerate() {
                if let Some(gamma) = &self.gamma {
                    apply_table(line, 1, gamma);
                }
                // Dither in light polarity, then flip dark comics.
                dither_row(line, x as usize, y as usize + row);
                if flip != 0 {
                    line.iter_mut().for_each(|v| *v ^= flip);
                }
            }
        } else if n == 4 && self.gamma.is_none() {
            rows.for_each(flip_rgb);
        } else {
            let table = std::array::from_fn(|v| self.gamma.as_ref().map_or(v as u8, |g| g[v]) ^ flip);
            rows.for_each(|line| apply_table(line, n, &table));
        }
        Ok(())
    }

    fn search_page(
        &mut self,
        page: usize,
        needle: &CStr,
        query: &str,
        scratch: &mut SearchScratch,
    ) -> Result<Vec<SearchHit>> {
        let marks = ignores_marks(query);
        let (boxes, text) = self.pdf.search(page, needle, marks, scratch)?;
        if boxes.is_empty() {
            return Ok(Vec::new());
        }
        // Context comes from the page's text: its hits, in the same order.
        let mut found = find_caseless(&text, query, marks);
        // Where the two disagree (MuPDF's caseless match isn't ours), pairing
        // by index would give later hits another hit's words: show none.
        if found.len() != boxes.len() {
            found.clear();
        }
        // A hit opens the part that shows it.
        let parts = self.parts(page)?;
        Ok(boxes
            .into_iter()
            .enumerate()
            .map(|(i, boxes)| {
                let (before, matched, after) = match found.get(i) {
                    Some(r) => {
                        let line_start = text[..r.start].rfind('\n').map_or(0, |i| i + 1);
                        let line_end = text[r.end..].find('\n').map_or(text.len(), |i| r.end + i);
                        (
                            snippet(&text[line_start..r.start], SNIPPET_BEFORE, true),
                            text[r.clone()].split_whitespace().collect::<Vec<_>>().join(" "),
                            snippet(&text[r.end..line_end], SNIPPET_AFTER, false),
                        )
                    }
                    None => (String::new(), query.to_string(), String::new()),
                };
                let at = position(page, hit_part(&parts, &boxes));
                SearchHit {
                    range: TextRange { start: at.clone(), end: at },
                    page,
                    before,
                    matched,
                    after,
                    boxes,
                    offset: None,
                }
            })
            .collect())
    }
}

impl Document for PdfDocument {
    /// Only a search hit's rectangles: PDFs have no text selection yet.
    fn select(&mut self, page: usize, query: &SelectionQuery) -> Result<Option<Selection>> {
        let SelectionQuery::Boxes { at, boxes } = query else { return Ok(None) };
        Ok(Some(Selection {
            range: TextRange { start: at.clone(), end: at.clone() },
            text: String::new(),
            rects: self.hit_rects(at, boxes)?,
            start_page: page,
            end_page: page,
            start_visible: true,
            end_visible: true,
            start_rtl: false,
            end_rtl: false,
            context: None,
            offset: None,
        }))
    }

    fn search_start(&mut self, query: &str) -> Result<()> {
        let query = query.trim().to_string();
        let needle = CString::new(query.as_str())?;
        let status = if query.is_empty() { SearchStatus::Finished } else { SearchStatus::Searching };
        self.search = Some(Search { query, needle, next: 0, found: 0, status, scratch: SearchScratch::default() });
        Ok(())
    }

    fn search_step(&mut self, budget: Duration) -> Result<SearchBatch> {
        let Some(mut s) = self.search.take() else { bail!("no search") };
        let started = Instant::now();
        let mut hits = Vec::new();
        while s.status == SearchStatus::Searching && started.elapsed() < budget {
            if s.next >= self.pages {
                s.status = SearchStatus::Finished;
                break;
            }
            let page = s.next;
            s.next += 1;
            let mut found = match self.search_page(page, &s.needle, &s.query, &mut s.scratch) {
                Ok(found) => found,
                Err(e) => {
                    log::warn!("pdf search: page {}: {e:#}", page + 1);
                    continue;
                }
            };
            if s.found + found.len() >= SEARCH_MAX_HITS {
                found.truncate(SEARCH_MAX_HITS - s.found);
                s.status = SearchStatus::Limited;
            }
            s.found += found.len();
            hits.append(&mut found);
            if s.next >= self.pages && s.status == SearchStatus::Searching {
                s.status = SearchStatus::Finished;
            }
        }
        let batch = SearchBatch { hits, searched_pages: s.next, pages: self.pages, status: s.status };
        self.search = Some(s);
        Ok(batch)
    }

    fn page_info(&mut self) -> Result<PageInfo> {
        let (part, parts) = self.part();
        Ok(PageInfo {
            page: self.page,
            position: position(self.page, part),
            progress: self.progress(self.page, part, parts),
            offset: None,
            has_images: self.images.get(&self.page).copied().unwrap_or(false),
            panels: self.view.panels && self.comic,
            grid: self.view.view == View::Grid && !(self.view.panels && self.comic),
            links: Vec::new(),
            images: Vec::new(),
        })
    }

    fn go_to_position(&mut self, p: &Position) -> Result<()> {
        let Some((page, part)) = parse_position(p).filter(|(page, _)| *page < self.pages) else {
            bail!("saved position isn't in this book");
        };
        self.page = page;
        // A part the view no longer has reads as the page's first.
        self.part = part;
        self.part();
        Ok(())
    }

    fn text_offsets(&mut self, _positions: &[Position]) -> Option<(Vec<Option<u64>>, u64)> {
        None
    }

    fn toc(&mut self) -> Result<Vec<TocEntry>> {
        let mut entries: Vec<TocEntry> = self
            .pdf
            .outline()?
            .into_iter()
            .filter_map(|(depth, title, page)| {
                let page = page?;
                Some(TocEntry { title, level: depth + 1, page, position: position(page, 0), y: None })
            })
            .collect();
        entries.sort_by_key(|e| e.page);
        Ok(entries)
    }

    fn metadata(&mut self) -> Metadata {
        self.metadata
            .get_or_insert_with(|| {
                // A comic's title and writers are in its ComicInfo.xml, as in the library.
                if self.comic {
                    let meta = crate::library::comic::read_metadata(&self.path).unwrap_or_default();
                    return Metadata {
                        title: meta.title,
                        authors: meta.authors,
                        language: meta.language,
                        publisher_fonts: false,
                        page_progression: meta.page_progression,
                    };
                }
                Metadata {
                    title: self.pdf.metadata(c"info:Title").unwrap_or_default(),
                    authors: self.pdf.metadata(c"info:Author").unwrap_or_default(),
                    language: String::new(),
                    publisher_fonts: false,
                    page_progression: None,
                }
            })
            .clone()
    }

    /// Only the page layout applies: its bars set the viewport.
    fn set_typography(
        &mut self,
        _t: &Typography,
        dpi: u32,
        layout: &PageLayout,
        _colors: Option<&ThemeColors>,
    ) -> Result<()> {
        self.viewport = viewport(self.screen.0, self.screen.1, dpi, layout);
        self.part();
        Ok(())
    }

    fn set_contrast(&mut self, contrast: i32) {
        self.view.contrast_percent = None;
        self.view.contrast = PdfView::CONTRAST.clamp(contrast);
        self.rebuild_gamma();
    }

    fn contrast(&self) -> i32 {
        self.view.contrast
    }

    fn page_count(&mut self) -> usize {
        self.pages
    }

    fn current_page(&mut self) -> usize {
        self.page
    }

    fn go_to_page(&mut self, page: usize) {
        self.go_to(page, 0);
    }

    fn draw(&mut self, out: &mut [u8], stride: usize, dark: bool) -> Result<()> {
        self.draw_part(out, stride, 1, dark)
    }

    fn draw_rgba(&mut self, out: &mut [u8], stride: usize, dark: bool) -> Result<()> {
        self.draw_part(out, stride, 4, dark)
    }
}

/// Adds one outline entry to `out`, up to [`OUTLINE_ENTRIES`], its title
/// cut to [`METADATA_BYTES`].
fn push_outline_entry(out: &mut Vec<(usize, String, Option<usize>)>, depth: c_int, title: &[u8], page: c_int) {
    if out.len() < OUTLINE_ENTRIES {
        let title = cut_text(&title[..title.len().min(METADATA_BYTES)]);
        out.push((depth.max(0) as usize, title, usize::try_from(page).ok()));
    }
}

/// `bytes` as text, without a partial character at the end (where a cut
/// to a byte count can land).
fn cut_text(bytes: &[u8]) -> String {
    let end = match std::str::from_utf8(bytes) {
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        _ => bytes.len(),
    };
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../verso/tests/fixtures");
    const LETTER: (f32, f32) = (612.0, 792.0);

    fn open(name: &str, view: View, screen: (u32, u32)) -> PdfDocument {
        let view = PdfView { view, ..PdfView::default() };
        PdfDocument::open(&Path::new(FIXTURES).join(name), screen, 150, &PageLayout::default(), Some(view), 0).unwrap()
    }

    fn crop(name: &str) -> Crop {
        open(name, View::Page, (600, 800)).view().boxes.unwrap()
    }

    fn near(a: f32, b: f32, what: &str) {
        assert!((a - b).abs() < 0.02, "{what}: {a} vs {b}");
    }

    #[test]
    fn long_info_values_are_cut_at_a_character() {
        // A 2000-character UTF-16 title of two-byte UTF-8 characters: the cut
        // at an odd byte count lands inside one.
        let title = format!("FEFF{}", "00E9".repeat(2000));
        let pdf = format!(
            "%PDF-1.4\n1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n\
             2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj\n\
             3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]>> endobj\n\
             4 0 obj <</Title <{title}>/Author (A. Writer)>> endobj\n\
             trailer <</Root 1 0 R/Info 4 0 R>>\n%%EOF\n"
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.pdf");
        std::fs::write(&path, pdf).unwrap();
        let info = info(&path, "PDF").unwrap();
        assert_eq!(info.title, "é".repeat((METADATA_BYTES - 1) / 2));
        assert_eq!(info.authors, "A. Writer");
    }

    #[test]
    fn outline_entries_and_titles_are_capped() {
        let mut out = Vec::new();
        let long = "é".repeat(METADATA_BYTES);
        push_outline_entry(&mut out, -1, long.as_bytes(), -1);
        assert_eq!(out[0], (0, "é".repeat(METADATA_BYTES / 2), None));
        for page in 0..OUTLINE_ENTRIES as c_int {
            push_outline_entry(&mut out, 1, b"x", page);
        }
        assert_eq!(out.len(), OUTLINE_ENTRIES);
        assert_eq!(out.last().unwrap().2, Some(OUTLINE_ENTRIES - 2));
    }

    #[test]
    fn crop_boxes_trim_margins_and_keep_odd_and_even_apart() {
        // 108 pt margins on a Letter page, the same on both sides.
        let text = crop("text.pdf");
        assert_eq!(text.pages, 8);
        let b = text.odd.expect("text pages are cropped");
        assert_eq!(text.even, Some(b), "matching odd and even boxes are shared");
        near(b.left, 108.0 / 612.0 - CROP_PADDING, "left");
        near(b.top, 108.0 / 792.0 - CROP_PADDING, "top");
        assert!(b.right < 1.0 - 108.0 / 612.0 + CROP_PADDING + 0.01, "right {}", b.right);
        assert!(b.bottom < 1.0 - 90.0 / 792.0, "bottom {}", b.bottom);

        // Inner margin 126 pt, outer 54 pt: odd pages have the wide one on the left.
        let mirrored = crop("odd-even.pdf");
        let (odd, even) = (mirrored.odd.unwrap(), mirrored.even.unwrap());
        near(odd.left, 126.0 / 612.0 - CROP_PADDING, "odd left");
        near(even.left, 54.0 / 612.0 - CROP_PADDING, "even left");
        assert!(odd.right > even.right + 0.05, "odd {odd:?} even {even:?}");

        assert!(crop("columns.pdf").odd.is_some());
        // One full-bleed picture: nothing to trim.
        assert_eq!(crop("image.pdf"), Crop { pages: 1, odd: None, even: None });
    }

    #[test]
    fn a_sample_scales_down_to_fit_the_row_cap_instead_of_cutting_the_page() {
        // A normal page is drawn at the sample width.
        assert_eq!(sample_size(LETTER, CROP_SAMPLE_WIDTH), (300.0 / 612.0, 300, 388));
        // A very tall page is scaled down so its whole height fits the cap,
        // filling it to within half a pixel (not cut off by a rounded width).
        let (pw, ph) = (612.0, 100_000.0);
        let (scale, w, h) = sample_size((pw, ph), CROP_SAMPLE_WIDTH);
        assert_eq!(h, SAMPLE_MAX_ROWS);
        assert!(w < 300 && w > 0, "width {w}");
        assert!((ph * scale - h as f32).abs() <= 0.5 && (pw * scale - w as f32).abs() <= 0.5, "scale {scale}");
        // A very wide page (the panel sample's width grows with the aspect
        // ratio) is scaled down so its width fits the cap too.
        let (pw, ph) = (100_000.0, 612.0);
        let width = (PANEL_SAMPLE_AREA * pw / ph).sqrt();
        let (scale, w, h) = sample_size((pw, ph), width);
        assert_eq!(w, SAMPLE_MAX_ROWS);
        assert!(h < SAMPLE_MAX_ROWS && h > 0, "height {h}");
        assert!((pw * scale - w as f32).abs() <= 0.5 && (ph * scale - h as f32).abs() <= 0.5, "scale {scale}");
    }

    #[test]
    fn content_boxes_skip_specks_and_whole_pages_stay_uncropped() {
        let (w, h) = (200, 300);
        let mut px = vec![255u8; w * h];
        for y in 60..240 {
            px[y * w + 40..y * w + 160].fill(0);
        }
        // A one-pixel speck in the margin.
        px[10 * w + 5] = 0;
        let b = content_box(&px, w, h).unwrap();
        assert_eq!((b.left, b.top, b.right, b.bottom), (0.2, 0.2, 0.8, 0.8));
        assert_eq!(content_box(&vec![255; w * h], w, h), None);

        let whole = CropBox { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
        let text = CropBox { left: 0.2, top: 0.2, right: 0.8, bottom: 0.8 };
        // A full-bleed page among text pages uncrops its parity; a blank one counts for nothing.
        let crop = book_crop(4, &[(1, Some(text)), (2, Some(whole)), (3, None), (4, Some(text))]);
        assert_eq!((crop.odd, crop.even.is_some()), (None, true));
        // A parity without samples crops like the other.
        assert_eq!(book_crop(3, &[(1, Some(text))]).odd, book_crop(3, &[(1, Some(text))]).even);
        assert_eq!(crop_samples(1, 0), [0]);
        let samples = crop_samples(300, 150);
        assert_eq!(samples.len(), CROP_SAMPLES);
        assert!(!samples.contains(&0) && samples.contains(&150) && samples.contains(&151));
        assert!(samples[0] < 50 && samples[CROP_SAMPLES - 1] > 250, "spread over the book: {samples:?}");
        assert_eq!(crop_samples(5, 0), [1, 2, 3, 4]);
    }

    /// Checks that the parts of one column cover its `height` pixels from
    /// `top`, in viewport-high slices overlapping by at least `OVERLAP`, the
    /// last ending at the bottom.
    fn covers(parts: &[Part], top: i32, height: i32, (vw, vh): (i32, i32)) {
        assert_eq!(parts[0].src.y, top);
        assert_eq!(parts.last().unwrap().src.bottom(), top + height, "the last part ends at the bottom");
        for p in parts {
            assert_eq!((p.src.w, p.src.h, p.at), (vw, vh, Point::default()));
        }
        for pair in parts.windows(2) {
            let overlap = pair[0].src.bottom() - pair[1].src.y;
            assert!(overlap >= (vh as f32 * OVERLAP).round() as i32, "overlap {overlap}");
            assert!(overlap < vh / 2 || pair[1].src.bottom() == top + height, "only the last part overlaps more");
        }
    }

    #[test]
    fn parts_slice_each_view() {
        let b = CropBox { left: 0.1, top: 0.05, right: 0.9, bottom: 0.95 };
        let portrait = (1072, 1300);
        // Page: the cropped page fit inside, centred.
        let [page] = page_parts(LETTER, Some(b), View::Page, &[], false, portrait)[..] else { panic!("one part") };
        assert_eq!(page.src.h, 1300);
        assert_eq!(page.at, Point::new((1072 - page.src.w) / 2, 0));
        assert_eq!(page.src.y, (0.05 * 792.0 * page.scale).round() as i32);

        // Width: fit to the width, then sliced.
        let width = page_parts(LETTER, Some(b), View::Width, &[], false, portrait);
        let scale: f32 = 1072.0 / (0.8 * 612.0);
        assert_eq!(width.len(), 2);
        assert!(width.iter().all(|p| p.scale == scale && p.src.x == (61.2 * scale).round() as i32));
        covers(&width, (0.05 * 792.0 * scale).round() as i32, (0.9 * 792.0 * scale).round() as i32, portrait);

        // Columns: the left half top to bottom, then the right half.
        let columns = page_parts(LETTER, Some(b), View::Columns, &[], false, portrait);
        let (left, right) = columns.split_at(columns.len() / 2);
        let scale: f32 = 1072.0 / (0.4 * 612.0);
        assert_eq!(left.len(), 3);
        assert!(left.iter().all(|p| p.src.x == (61.2 * scale).round() as i32));
        assert!(right.iter().all(|p| p.src.x == (306.0 * scale).round() as i32));
        for half in [left, right] {
            covers(half, (0.05 * 792.0 * scale).round() as i32, (0.9 * 792.0 * scale).round() as i32, portrait);
        }

        // Landscape: the same rules, with wider slices.
        let landscape = (1300, 1072);
        let wide = page_parts(LETTER, Some(b), View::Width, &[], false, landscape);
        let scale: f32 = 1300.0 / (0.8 * 612.0);
        assert_eq!(wide.len(), 2);
        covers(&wide, (0.05 * 792.0 * scale).round() as i32, (0.9 * 792.0 * scale).round() as i32, landscape);
        let [page] = page_parts(LETTER, Some(b), View::Page, &[], false, landscape)[..] else { panic!("one part") };
        assert_eq!((page.src.h, page.at.y), (1072, 0));

        // A page shorter than the screen is one part, centred.
        let [short] = page_parts((612.0, 300.0), None, View::Width, &[], false, portrait)[..] else {
            panic!("one part")
        };
        let height = (300.0 * 1072.0 / 612.0f32).round() as i32;
        assert_eq!((short.src, short.at), (Rect::new(0, 0, 1072, height), Point::new(0, (1300 - height) / 2)));

        // A malformed extreme aspect ratio is capped instead of OOMing.
        let extreme = page_parts((0.01, 10_000.0), None, View::Width, &[], false, portrait);
        assert_eq!(extreme.len(), MAX_SLICES as usize);

        // RTL Columns: the right half first, then the left.
        let rtl_columns = page_parts(LETTER, Some(b), View::Columns, &[], true, portrait);
        assert_eq!(rtl_columns.len(), columns.len());
        let (right, left) = rtl_columns.split_at(rtl_columns.len() / 2);
        let scale: f32 = 1072.0 / (0.4 * 612.0);
        assert!(right.iter().all(|p| p.src.x == (306.0 * scale).round() as i32), "right half first");
        assert!(left.iter().all(|p| p.src.x == (61.2 * scale).round() as i32), "then the left half");

        // Grid: four quarters of the cropped page, row by row, each fit
        // inside and centred, about twice Page view's zoom.
        let cells = grid_cells(b, false);
        let grid = page_parts(LETTER, Some(b), View::Grid, &[], false, portrait);
        assert_eq!(grid.len(), 4);
        for (part, c) in grid.iter().zip(&cells) {
            assert!(part.src.w <= 1072 && part.src.h <= 1300, "{part:?}");
            assert_eq!(part.at, Point::new((1072 - part.src.w) / 2, (1300 - part.src.h) / 2), "{part:?} centred");
            assert_eq!(part.src.x, (c.left * LETTER.0 * part.scale).round() as i32);
            assert_eq!(part.src.y, (c.top * LETTER.1 * part.scale).round() as i32);
            assert!(part.scale > 1.8 * page.scale, "{part:?} zooms in");
        }
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        let [tl, tr, bl, br] = cells;
        assert!(near(tl.left, b.left) && near(tl.top, b.top) && near(tr.right, b.right) && near(tr.top, b.top));
        assert!(
            near(bl.left, b.left) && near(bl.bottom, b.bottom) && near(br.right, b.right) && near(br.bottom, b.bottom)
        );
        // Neighbours overlap by GRID_OVERLAP of the box, across and down.
        assert!(near(tl.right - tr.left, GRID_OVERLAP * (b.right - b.left)));
        assert!(near(tl.bottom - bl.top, GRID_OVERLAP * (b.bottom - b.top)));
        // Right to left: the right quarter of each row first.
        assert_eq!(grid_cells(b, true), [tr, tl, br, bl]);
        // A point maps to the quarter whose half of the box it is in, also
        // inside an overlap.
        for rtl in [false, true] {
            for (i, c) in grid_cells(b, rtl).iter().enumerate() {
                let centre = ((c.left + c.right) / 2.0, (c.top + c.bottom) / 2.0);
                assert_eq!(grid_cell_at(b, centre, rtl), i, "quarter {i}, rtl {rtl}");
            }
        }
        let mid = (b.left + b.right) / 2.0;
        assert_eq!(grid_cell_at(b, (mid - 0.01, b.top), false), 0, "left of the middle, in the overlap");
    }

    #[test]
    fn a_part_named_under_other_bars_opens_where_its_top_shows() {
        // A Letter page on a Paperwhite 6, with bars and without: three parts
        // a column, then two.
        let (bars, bare) = ((1236, 1500), (1236, 1648));
        for rtl in [false, true] {
            let cut = |viewport| page_parts(LETTER, None, View::Columns, &[], rtl, viewport);
            let (from, to) = (cut(bars), cut(bare));
            assert_eq!((from.len(), to.len()), (6, 4));
            let found: Vec<_> = from.iter().map(|p| part_at_top_of(p, &to, rtl)).collect();
            assert_eq!(found, [0, 0, 1, 2, 2, 3], "rtl {rtl}");
            // The same cut gives the part itself.
            assert!(from.iter().enumerate().all(|(i, p)| part_at_top_of(p, &from, rtl) == i));
        }
        // Zoom is relative to the page fit in the viewport, so its scale
        // changes too, and its parts run row by row.
        for rtl in [false, true] {
            let (from, to) = (zoom_parts(LETTER, None, 300, rtl, bars), zoom_parts(LETTER, None, 300, rtl, bare));
            assert_ne!(from[0].scale, to[0].scale);
            for p in &from {
                let found = to[part_at_top_of(p, &to, rtl)];
                let x = if rtl { p.src.x + p.src.w - 1 } else { p.src.x } as f32 / p.scale;
                let y = p.src.y as f32 / p.scale;
                let slack = 2.0 / p.scale;
                let (left, top) = (found.src.x as f32 / found.scale, found.src.y as f32 / found.scale);
                let (w, h) = (found.src.w as f32 / found.scale, found.src.h as f32 / found.scale);
                assert!(left <= x + slack && x <= left + w + slack, "{p:?} in {found:?}");
                assert!(top <= y + slack && y <= top + h + slack, "{p:?} in {found:?}");
            }
        }
    }

    #[test]
    fn panel_parts_fit_the_viewport_centred_with_zoom_capped() {
        let panels = [
            CropBox { left: 0.05, top: 0.05, right: 0.45, bottom: 0.45 },
            // Tiny: uncapped, it would zoom far past MAX_PANEL_ZOOM.
            CropBox { left: 0.48, top: 0.5, right: 0.52, bottom: 0.55 },
            // A wide, short panel: fit by width.
            CropBox { left: 0.05, top: 0.6, right: 0.95, bottom: 0.7 },
        ];
        let whole = page_parts(LETTER, None, View::Page, &[], false, (600, 800))[0].scale;
        let parts = page_parts(LETTER, None, View::Page, &panels, false, (600, 800));
        assert_eq!(parts.len(), 3);
        for (part, panel) in parts.iter().zip(&panels) {
            assert!(part.src.w <= 600 && part.src.h <= 800, "{part:?}");
            assert_eq!(part.at, Point::new((600 - part.src.w) / 2, (800 - part.src.h) / 2), "{part:?} centred");
            assert!(part.scale >= whole, "{part:?} never smaller than Page view");
            assert!(part.scale <= whole * MAX_PANEL_ZOOM + 1e-6, "{part:?} zoom capped");
            // The part's box is the panel's, at its scale.
            assert_eq!(part.src.x, (panel.left * LETTER.0 * part.scale).round() as i32);
            assert_eq!(part.src.y, (panel.top * LETTER.1 * part.scale).round() as i32);
        }
        // The tiny panel sits at the cap, not at its fit size.
        assert!((parts[1].scale - whole * MAX_PANEL_ZOOM).abs() < 1e-6, "{:?}", parts[1]);
        assert!(parts[1].src.w < 600 && parts[1].src.h < 800, "tiny panel is capped, centred: {:?}", parts[1]);
        // Panels are parts whatever the underlying view.
        assert_eq!(page_parts(LETTER, None, View::Width, &panels, false, (600, 800)).len(), 3);
        // A panel wider than the cropped page (art bleeding past a crop
        // taken from other pages) fits whole instead of losing its right side.
        let crop = CropBox { left: 0.1, top: 0.1, right: 0.9, bottom: 0.9 };
        let bleed = CropBox { left: 0.0, top: 0.4, right: 1.0, bottom: 0.6 };
        let [part] = page_parts(LETTER, Some(crop), View::Page, &[bleed], false, (600, 800))[..] else {
            panic!("one part")
        };
        assert_eq!((part.src.x, part.src.w), (0, (LETTER.0 * part.scale).round() as i32), "{part:?}");
    }

    #[test]
    fn panels_fixture_pages_give_their_panel_parts() {
        let mut d = open("panels.cbz", View::Page, (600, 800));
        d.set_view(PdfView { panels: true, ..PdfView::default() });
        let counts: Vec<usize> = (0..d.page_count()).map(|p| d.parts(p).unwrap().len()).collect();
        // 3x3 white grid, 2x2 black grid, uneven rows (tiny panel merged),
        // the splash page whole, and the spread's 4 + 4.
        assert_eq!(counts, [9, 4, 4, 1, 8]);
        // The splash page (no panels) is its whole-page Page part, cropped
        // like any page.
        let whole = d.parts(3).unwrap()[0];
        let crop = d.view().boxes.and_then(|c| c.for_page(3));
        let page = page_parts(d.size(3).unwrap(), crop, View::Page, &[], false, (d.viewport.w, d.viewport.h))[0];
        assert_eq!((whole.scale, whole.src), (page.scale, page.src), "the splash page shows whole, as in Page view");
        // Steps walk the panels in reading order, then the next page.
        let boxes = d.panels(0, false);
        let first = d.parts(0).unwrap()[0];
        assert_eq!(first.src.x, (boxes[0].left * d.size(0).unwrap().0 * first.scale).round() as i32);
        d.go_to(0, 8);
        assert_eq!(d.here(), (0, 8));
        // Panels off again: Page parts, one per page.
        d.set_view(PdfView { panels: false, ..PdfView::default() });
        assert_eq!(d.parts(0).unwrap().len(), 1);
    }

    #[test]
    fn a_long_press_maps_back_to_its_panel_and_the_nearest_in_a_gutter() {
        let mut d = open("panels.cbz", View::Page, (600, 800));
        let boxes = d.panels(0, false);
        assert_eq!(boxes.len(), 9, "the 3x3 grid");
        // A point inside a panel is that panel's index; one in a gutter is
        // the nearest panel's; one off the page is none.
        let centre = |b: &CropBox| ((b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0);
        for (i, b) in boxes.iter().enumerate() {
            assert_eq!(d.panel_at(0, centre(b), false), Some(i), "panel {i}");
        }
        let (_, gy) = centre(&boxes[0]);
        let gutter = (boxes[0].right + boxes[1].left) / 2.0;
        assert!(gutter > boxes[0].right && gutter < boxes[1].left, "between panels 0 and 1");
        assert_eq!(d.panel_at(0, (gutter, gy), false), Some(0), "nearer panel 0");
        let gutter = boxes[0].right * 0.25 + boxes[1].left * 0.75;
        assert_eq!(d.panel_at(0, (gutter, gy), false), Some(1), "nearer panel 1");
        assert_eq!(d.panel_at(0, (-0.1, 0.5), false), None, "off the page");
        assert_eq!(d.panel_at(0, (1.1, 0.5), false), None, "off the page");
        // The splash page has no panels: none anywhere.
        assert_eq!(d.panel_at(3, (0.5, 0.5), false), None);
        // Screen points map through the viewport and the part, as drawn.
        let (pw, ph) = d.size(0).unwrap();
        let part = d.parts(0).unwrap()[0];
        let drawn = Rect::new(d.viewport.x + part.at.x, d.viewport.y + part.at.y, part.src.w, part.src.h);
        let on = |fx: f32, fy: f32| {
            Point::new(
                drawn.x + (fx * pw * part.scale - part.src.x as f32) as i32,
                drawn.y + (fy * ph * part.scale - part.src.y as f32) as i32,
            )
        };
        for (i, b) in boxes.iter().enumerate() {
            let (fx, fy) = centre(b);
            assert_eq!(d.zoom_at_screen(0, 0, on(fx, fy)), Some(Zoom::Panel(i)), "screen panel {i}");
        }
        // A gutter point on screen still picks the nearest panel.
        assert_eq!(d.zoom_at_screen(0, 0, on(gutter, gy)), Some(Zoom::Panel(1)));
        // Off the drawn part (in the bars' margin) is none.
        assert_eq!(d.zoom_at_screen(0, 0, Point::new(0, 0)), None);
        // Width parts map through their own slice too.
        d.set_view(PdfView { view: View::Width, ..d.view().clone() });
        let parts = d.parts(0).unwrap();
        let last = parts.len() - 1;
        let part = parts[last];
        let drawn = Rect::new(d.viewport.x + part.at.x, d.viewport.y + part.at.y, part.src.w, part.src.h);
        let (fx, fy) = centre(&boxes[8]);
        let p = Point::new(
            drawn.x + (fx * d.size(0).unwrap().0 * part.scale - part.src.x as f32) as i32,
            drawn.y + (fy * d.size(0).unwrap().1 * part.scale - part.src.y as f32) as i32,
        );
        assert_eq!(d.zoom_at_screen(0, last, p), Some(Zoom::Panel(8)), "the last Width part");
        // The splash page has no panels: a press zooms to the Grid quarter
        // under it instead.
        let part = d.parts(3).unwrap()[0];
        let drawn = Rect::new(d.viewport.x + part.at.x, d.viewport.y + part.at.y, part.src.w, part.src.h);
        let top_right = Point::new(drawn.right() - drawn.w / 5, drawn.y + drawn.h / 5);
        let bottom_left = Point::new(drawn.x + drawn.w / 5, drawn.bottom() - drawn.h / 5);
        assert_eq!(d.zoom_at_screen(3, 0, top_right), Some(Zoom::Quarter(1)));
        assert_eq!(d.zoom_at_screen(3, 0, bottom_left), Some(Zoom::Quarter(2)));
    }

    #[test]
    fn only_panels_on_a_comic_detects_and_switching_goes_to_part_zero() {
        // Page, Width and Columns never run detection.
        for view in [View::Page, View::Width, View::Columns] {
            let mut d = open("panels.cbz", view, (600, 800));
            d.parts(0).unwrap();
            assert!(d.panel_boxes.is_empty(), "{view:?} detected");
        }
        // `panels` on a PDF acts as off, and never detects either.
        let mut d = open("text.pdf", View::Page, (600, 800));
        d.set_view(PdfView { panels: true, ..d.view().clone() });
        assert_eq!(d.parts(0).unwrap().len(), 1);
        assert!(d.panel_boxes.is_empty(), "a PDF with panels on detected");

        // Switching Panels on or off goes to part 0; a contrast-only (or
        // underlying-view) change keeps it.
        let mut d = open("panels.cbz", View::Width, (600, 800));
        d.set_view(PdfView { panels: true, ..d.view().clone() });
        assert_eq!(d.parts(0).unwrap().len(), 9);
        d.go_to(0, 5);
        assert_eq!(d.here(), (0, 5));
        d.set_view(PdfView { contrast: 1, ..d.view().clone() });
        assert_eq!(d.here(), (0, 5), "contrast keeps the part");
        d.set_view(PdfView { panels: false, ..d.view().clone() });
        assert_eq!(d.here(), (0, 0), "Panels off goes to part 0");
        d.set_view(PdfView { panels: true, ..d.view().clone() });
        d.go_to(0, 3);
        d.set_view(PdfView { view: View::Page, ..d.view().clone() });
        assert_eq!(d.here(), (0, 3), "a view change with Panels on keeps the panel");
        assert_eq!(d.drawn_whole(), None, "a panel isn't the page");
    }

    #[test]
    fn a_saved_rtl_direction_orders_panels_and_columns_right_to_left() {
        // The reader's Flip-page-turns setting gates only `is_rtl`; the
        // document orders by the saved direction whatever it is.
        let mut d = open("panels.cbz", View::Page, (600, 800));
        d.set_view(PdfView { panels: true, direction: Some(crate::library::PageProgression::Rtl), ..d.view().clone() });
        assert!(d.rtl());
        let (pw, _) = d.size(0).unwrap();
        let centre_x = |b: &CropBox| (b.left + b.right) / 2.0 * pw;
        let ltr = d.panels(0, false);
        let rtl = d.panels(0, true);
        let parts = d.parts(0).unwrap();
        assert_eq!(parts.len(), rtl.len());
        for (part, b) in parts.iter().zip(&rtl) {
            assert_eq!(part.src.x, (b.left * pw * part.scale).round() as i32, "RTL panel order");
        }
        assert!(centre_x(&rtl[0]) > centre_x(&ltr[0]), "RTL starts on the right");
        // Columns likewise: the right half's first part comes first (the
        // cropped box's right half, so past the LTR first part's x).
        d.set_view(PdfView { view: View::Columns, panels: false, ..d.view().clone() });
        let rtl_first = d.parts(0).unwrap()[0];
        d.set_view(PdfView { direction: Some(crate::library::PageProgression::Ltr), ..d.view().clone() });
        let ltr_first = d.parts(0).unwrap()[0];
        assert!(
            rtl_first.src.x as f32 / rtl_first.scale > ltr_first.src.x as f32 / ltr_first.scale,
            "Columns starts on the right half: {rtl_first:?} vs {ltr_first:?}"
        );
    }

    #[test]
    fn positions_round_trip_and_a_missing_part_reads_as_the_first() {
        for (page, part, text) in [(0, 0, "pdf:0"), (3, 0, "pdf:3"), (12, 2, "pdf:12.2")] {
            assert_eq!(position(page, part).0, text);
            assert_eq!(parse_position(&Position(text.into())), Some((page, part)));
        }
        for bad in ["", "pdf:", "pdf:x", "pdf:3.", "pdf:-1", "pdf:1.2.3", "/body/DocFragment[3]"] {
            assert_eq!(parse_position(&Position(bad.into())), None, "{bad}");
        }

        let mut d = open("text.pdf", View::Width, (600, 800));
        d.go_to_position(&Position("pdf:2.1".into())).unwrap();
        assert_eq!(d.here(), (2, 1));
        let info = d.page_info().unwrap();
        assert_eq!(info.position, Position("pdf:2.1".into()));
        assert!(info.progress > 2 * 10000 / 8 && info.progress < 3 * 10000 / 8);
        d.go_to_position(&Position("pdf:4.9".into())).unwrap();
        assert_eq!(d.here(), (4, 0));
        assert!(d.go_to_position(&Position("pdf:8".into())).is_err());
        assert!(d.go_to_position(&Position("/body/p[1]".into())).is_err());
        assert_eq!(d.here(), (4, 0), "a failed jump stays put");
        // A view change keeps the page and the crop; a part the new view
        // lacks reads as the page's first.
        d.go_to_position(&Position("pdf:2.1".into())).unwrap();
        let boxes = d.view().boxes;
        d.set_view(PdfView { view: View::Page, boxes: None, ..d.view().clone() });
        d.go_to_position(&Position("pdf:2.1".into())).unwrap();
        assert_eq!((d.here(), d.view().boxes), ((2, 0), boxes));
    }

    #[test]
    fn draws_parts_in_the_viewport_with_contrast() {
        let (w, h) = (600usize, 800usize);
        let viewport = viewport(w as u32, h as u32, 150, &PageLayout::default());
        let mut d = open("text.pdf", View::Width, (w as u32, h as u32));
        d.go_to(1, 0);
        let mut gray = vec![0u8; w * h];
        d.draw(&mut gray, w, false).unwrap();
        let ink = |px: &[u8]| px.iter().map(|&v| 255 - v as u64).sum::<u64>();
        assert!(ink(&gray) > 0, "the page has text");
        // Around the part, the buffer is white whatever it held, in either
        // format (opaque in RGBA).
        let white_around = |d: &mut PdfDocument, px: &[u8], n: usize| {
            let part = d.parts(d.page).unwrap()[d.part().0];
            let drawn = Rect { x: d.viewport.x + part.at.x, y: d.viewport.y + part.at.y, ..part.src };
            assert!(drawn.y >= viewport.y && drawn.bottom() <= viewport.bottom());
            px.chunks_exact(n)
                .enumerate()
                .all(|(i, p)| drawn.contains(Point::new((i % w) as i32, (i / w) as i32)) || p.iter().all(|&v| v == 255))
        };
        assert!(white_around(&mut d, &gray, 1));
        let mut page = open("text.pdf", View::Page, (w as u32, h as u32));
        let mut sides = vec![0u8; w * h];
        page.draw(&mut sides, w, false).unwrap();
        let part = page.parts(0).unwrap()[0];
        assert!(part.src.w < w as i32, "Page view leaves room at the sides");
        assert!(white_around(&mut page, &sides, 1));
        // Only a page drawn whole says how it lies; a part shows some of it.
        assert_eq!(page.drawn_whole().map(FixedFrame::part), Some(part));
        assert_eq!(d.drawn_whole(), None);
        assert!(!d.page_info().unwrap().has_images);
        assert!(gray.iter().any(|v| v % 17 != 0), "text keeps its smoothing grays");

        let mut rgba = vec![0u8; w * h * 4];
        d.draw_rgba(&mut rgba, w * 4, false).unwrap();
        assert!(white_around(&mut d, &rgba, 4));
        for (g, px) in gray.iter().zip(rgba.as_chunks::<4>().0) {
            assert!(px[3] == 255 && px[0] == px[1] && px[1] == px[2] && px[0].abs_diff(*g) <= 2);
        }

        d.set_contrast(3);
        let mut darker = vec![0u8; w * h];
        d.draw(&mut darker, w, false).unwrap();
        assert!(ink(&darker) > ink(&gray) * 11 / 10, "darker");
        d.set_contrast(99);
        assert_eq!(d.contrast(), PdfView::CONTRAST.max);

        let mut image = open("image.pdf", View::Page, (w as u32, h as u32));
        image.draw(&mut gray, w, false).unwrap();
        assert!(image.page_info().unwrap().has_images);
        assert!(gray.iter().all(|v| v % 17 == 0), "a page with images is dithered to the panel's grays");
    }

    #[test]
    fn dark_mode_leaves_comic_pages_as_they_are_and_flips_pdf_pages() {
        let (w, h) = (600, 800);
        for (name, comic) in [("comic.cbz", true), ("image.pdf", false)] {
            let mut d = open(name, View::Page, (w as u32, h as u32));
            let (mut light, mut dark) = (vec![0u8; w * h * 4], vec![0u8; w * h * 4]);
            d.draw_rgba(&mut light, w * 4, false).unwrap();
            d.draw_rgba(&mut dark, w * 4, true).unwrap();
            let part = d.parts(0).unwrap()[0];
            let page = Rect { x: d.viewport.x + part.at.x, y: d.viewport.y + part.at.y, ..part.src };
            let inside = |i: usize| page.contains(Point::new((i % w) as i32, (i / w) as i32));
            for (i, (l, k)) in light.as_chunks::<4>().0.iter().zip(dark.as_chunks::<4>().0).enumerate() {
                // The writer flips the whole screen in dark mode: a comic
                // page is drawn pre-flipped, its surroundings are not.
                let flipped = [255 - k[0], 255 - k[1], 255 - k[2], k[3]];
                let shown = if comic && inside(i) { flipped } else { *k };
                assert_eq!(*l, shown, "{name}: pixel {i}");
            }
            // Compare against the raw image dithered at screen coordinates, including
            // a padded stride. Only a dark comic flips after dithering.
            let stride = w + 7;
            let mut raw = vec![255; stride * h];
            let offset = page.y as usize * stride + page.x as usize;
            assert!(d.pdf.render(0, part.scale, part.src, 1, &mut raw, offset, stride).unwrap());
            let mut actual = vec![0; stride * h];
            for contrast in [0, 3, -3] {
                d.set_contrast(contrast);
                let mut expected = raw.clone();
                for (y, line) in expected.chunks_exact_mut(stride).enumerate() {
                    if let Some(gamma) = &d.gamma {
                        line.iter_mut().for_each(|v| *v = gamma[*v as usize]);
                    }
                    dither_row(line, 0, y);
                }
                for dark in [false, true] {
                    d.draw(&mut actual, stride, dark).unwrap();
                    for (i, (&l, &k)) in expected.iter().zip(&actual).enumerate() {
                        let on_page = page.contains(Point::new((i % stride) as i32, (i / stride) as i32));
                        let shown = if dark && comic && on_page { 255 - k } else { k };
                        assert_eq!(l, shown, "{name}: contrast {contrast}, dark {dark}, gray pixel {i}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_comic_page_whose_image_cannot_load_draws_blank() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.cbz");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        let mut good = Vec::new();
        let mut fixture =
            zip::ZipArchive::new(std::fs::File::open(Path::new(FIXTURES).join("comic.cbz")).unwrap()).unwrap();
        std::io::Read::read_to_end(&mut fixture.by_name("page-1.jpg").unwrap(), &mut good).unwrap();
        zip.start_file("1.jpg", options).unwrap();
        std::io::Write::write_all(&mut zip, &good).unwrap();
        zip.start_file("2.jpg", options).unwrap();
        std::io::Write::write_all(&mut zip, b"\xff\xd8\xff\xe0 not really a JPEG").unwrap();
        zip.finish().unwrap();

        let (w, h) = (600, 800);
        for view in [View::Page, View::Width, View::Columns] {
            let mut d = PdfDocument::open(
                &path,
                (w, h),
                150,
                &PageLayout::default(),
                Some(PdfView { view, ..PdfView::default() }),
                1,
            )
            .unwrap();
            assert_eq!(d.page_count(), 2);
            let (pw, ph) = d.pdf.page_size(1).unwrap();
            assert!(!(pw > 0.0 && ph > 0.0), "MuPDF gives the broken page no size: {pw} x {ph}");
            d.go_to(1, usize::MAX);
            let mut gray = vec![0u8; (w * h) as usize];
            d.draw(&mut gray, w as usize, false).unwrap();
            assert!(gray.iter().all(|&v| v == 255), "{view:?}: blank");
            d.go_to(0, 0);
            d.draw(&mut gray, w as usize, false).unwrap();
            assert!(gray.iter().any(|&v| v < 128), "{view:?}: the good page still draws");
        }
    }

    #[test]
    fn page_openings_and_contents() {
        let mut d = open("text.pdf", View::Page, (600, 800));
        let o = d.page_opening(0, 80).unwrap();
        assert_eq!((o.range.start.0.as_str(), o.text.as_str()), ("pdf:0", "A Quiet Test Book Verso"));
        let o = d.page_opening(3, 40).unwrap();
        assert!(o.text.len() <= 40 && o.text.len() > 20 && !o.text.contains("  "), "{:?}", o.text);
        assert_eq!(o.range.end, o.range.start);
        assert!(d.page_opening(8, 80).is_err());
        let blank = open("image.pdf", View::Page, (600, 800)).page_opening(0, 80).unwrap();
        assert_eq!((blank.text.as_str(), blank.range.end.0.as_str()), ("", ""));

        let toc = d.toc().unwrap();
        let toc: Vec<_> = toc.iter().map(|e| (e.level, e.title.as_str(), e.page, e.position.0.as_str())).collect();
        assert_eq!(toc[..2], [(1, "Chapter One", 1, "pdf:1"), (2, "The River", 2, "pdf:2")]);
        assert_eq!(toc.last(), Some(&(1, "Afterword", 7, "pdf:7")));
        let m = d.metadata();
        assert_eq!((m.title.as_str(), m.authors.as_str()), ("A Quiet Test Book", "Verso Fixtures"));
    }

    #[test]
    fn search_finds_hits_on_their_pages() {
        let mut d = open("text.pdf", View::Page, (600, 800));
        let mut search = |query: &str| {
            d.search_start(query).unwrap();
            let mut hits = Vec::new();
            loop {
                let batch = d.search_step(Duration::from_millis(5)).unwrap();
                hits.extend(batch.hits);
                if batch.status != SearchStatus::Searching {
                    assert_eq!(batch.status, SearchStatus::Finished);
                    assert_eq!((batch.searched_pages, batch.pages), (if query.trim().is_empty() { 0 } else { 8 }, 8));
                    return hits;
                }
            }
        };
        // Only the title page has these; page numbers are at the foot of pages 2-8.
        let verso = search("verso");
        assert_eq!(verso.iter().map(|h| (h.page, h.matched.as_str())).collect::<Vec<_>>(), [(0, "Verso")]);
        let test = search(" test BOOK ");
        assert_eq!((test.len(), test[0].page, test[0].before.as_str()), (1, 0, "A Quiet "));
        assert_eq!(search("7").iter().map(|h| h.page).collect::<Vec<_>>(), [6]);
        // MuPDF numbers each box with its hit, so a hit broken across lines stays one hit.
        let wrapped: Vec<_> = search("r w").into_iter().filter(|h| h.page == 1).collect();
        assert_eq!(wrapped.len(), 6);
        assert!(wrapped.iter().any(|h| h.boxes.len() > 1));
        for [x0, y0, x1, y1] in verso[0].boxes.iter().copied() {
            assert!(0.0 <= x0 && x0 < x1 && x1 <= 612.0 && 0.0 <= y0 && y0 < y1 && y1 <= 792.0);
        }
        assert!(search("").is_empty());
        assert!(search("no such words here").is_empty());
    }

    #[test]
    fn an_unaccented_query_finds_accented_pdf_words() {
        // A one-page PDF (WinAnsi: e9 = \u{e9}, fc = \u{fc}) saying
        // "caf\u{e9} Z\u{fc}rich r\u{e9}sum\u{e9} plain".
        let content: &[u8] = b"BT /F1 24 Tf 72 700 Td (caf\xe9 Z\xfcrich r\xe9sum\xe9 plain) Tj ET";
        let mut pdf: Vec<u8> = Vec::new();
        pdf.extend(b"%PDF-1.4\n1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj\n3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<</Font<</F1 5 0 R>>>>/Contents 4 0 R>> endobj\n4 0 obj <</Length ");
        pdf.extend(content.len().to_string().as_bytes());
        pdf.extend(b">> stream\n");
        pdf.extend(content);
        pdf.extend(b"\nendstream endobj\n5 0 obj <</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>> endobj\ntrailer <</Root 1 0 R>>\n%%EOF\n");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accented.pdf");
        std::fs::write(&path, pdf).unwrap();
        let mut d = PdfDocument::open(
            &path,
            (600, 800),
            150,
            &PageLayout::default(),
            Some(PdfView { view: View::Page, ..PdfView::default() }),
            0,
        )
        .unwrap();
        for (query, found) in [("cafe", "caf\u{e9}"), ("Zurich", "Z\u{fc}rich"), ("caf\u{e9}", "caf\u{e9}")] {
            let hits = search_all(&mut d, query);
            assert_eq!(hits.iter().map(|h| h.matched.as_str()).collect::<Vec<_>>(), [found], "{query}");
        }
        assert!(search_all(&mut d, "pla\u{ef}n").is_empty(), "a typed accent wants that spelling");
    }

    #[test]
    fn a_search_reusing_its_buffers_finds_what_fresh_ones_find() {
        let mut d = open("text.pdf", View::Page, (600, 800));
        for query in ["the", "e", "r w"] {
            let reused = search_all(&mut d, query);
            let needle = CString::new(query).unwrap();
            let fresh: Vec<SearchHit> = (0..d.page_count())
                .flat_map(|p| d.search_page(p, &needle, query, &mut SearchScratch::default()).unwrap())
                .take(SEARCH_MAX_HITS)
                .collect();
            assert_eq!(reused, fresh, "{query:?}");
        }
        let pages: std::collections::BTreeSet<_> = search_all(&mut d, "e").iter().map(|h| h.page).collect();
        assert!(pages.len() > 2, "hits on several pages: {pages:?}");
    }

    #[test]
    fn the_panel_cache_stays_bounded_and_finds_evicted_pages_again() {
        let mut d = open("panels.cbz", View::Page, (600, 800));
        d.set_view(PdfView { panels: true, ..PdfView::default() });
        d.panel_cap = 3;
        let found: Vec<Vec<CropBox>> = (0..d.page_count()).map(|p| d.panels(p, false)).collect();
        assert_eq!(d.panel_boxes.len(), 3);
        assert!(!d.panel_boxes.contains_key(&(0, false)), "the farthest page made room");
        assert_eq!(d.panels(0, false), found[0]);
        assert_eq!(d.panel_boxes.len(), 3);
        assert_eq!(d.parts(0).unwrap().len(), 9);
    }

    fn search_all(d: &mut PdfDocument, query: &str) -> Vec<SearchHit> {
        d.search_start(query).unwrap();
        let mut hits = Vec::new();
        loop {
            let batch = d.search_step(Duration::from_millis(5)).unwrap();
            hits.extend(batch.hits);
            if batch.status != SearchStatus::Searching {
                return hits;
            }
        }
    }

    #[test]
    fn a_hit_at_the_foot_of_a_page_opens_its_last_part() {
        // Page 7's number is at its foot.
        let mut d = open("text.pdf", View::Width, (600, 800));
        let parts = d.parts(6).unwrap().len();
        assert!(parts > 1);
        let hits = search_all(&mut d, "7");
        assert_eq!((hits[0].page, &hits[0].range.start), (6, &position(6, parts - 1)));
        // In Page view the page is one part.
        d.set_view(PdfView { view: View::Page, ..d.view().clone() });
        assert_eq!(search_all(&mut d, "7")[0].range.start, position(6, 0));
    }

    #[test]
    fn hit_rects_line_up_with_the_drawn_text_after_cropping() {
        let (w, h) = (600, 800);
        for view in [View::Page, View::Width] {
            let mut d = open("text.pdf", view, (w as u32, h as u32));
            assert!(d.view().crop && d.view().boxes.is_some_and(|c| c.odd.is_some() && c.even.is_some()));
            // A page number alone at the foot of a page.
            let hit = search_all(&mut d, "7").remove(0);
            let rects = d.hit_rects(&hit.range.start, &hit.boxes).unwrap();
            let (page, part) = parse_position(&hit.range.start).unwrap();
            d.go_to(page, part);
            let mut out = vec![0u8; w * h];
            d.draw_part(&mut out, w, 1, false).unwrap();
            let ink = |r: Rect| {
                let r = r.intersect(&Rect::new(0, 0, w as i32, h as i32)).unwrap_or_default();
                (r.y..r.bottom())
                    .flat_map(|y| (r.x..r.right()).map(move |x| (x, y)))
                    .filter(|&(x, y)| out[y as usize * w + x as usize] < 128)
                    .count()
            };
            let [r] = rects[..] else { panic!("{view:?}: {rects:?}") };
            // All the ink around the number is under its rect.
            let around = Rect { x: r.x - 40, y: r.y - 40, w: r.w + 80, h: r.h + 80 };
            assert!(ink(r) > 0 && ink(r) == ink(around), "{view:?}: {r:?} is off the number");
        }
    }

    #[test]
    fn hit_shares_follow_the_crop() {
        let boxes = [[60.0, 84.0, 120.0, 168.0], [0.0, 0.0, 10.0, 10.0]];
        let size = (600.0, 840.0);
        assert_eq!(page_shares(size, None, &boxes)[0], Rect::new(1000, 1000, 1000, 1000));
        // What the crop leaves out has no rect.
        let crop = CropBox { left: 0.1, top: 0.1, right: 0.6, bottom: 0.35 };
        assert_eq!(page_shares(size, Some(crop), &boxes), [Rect::new(0, 0, 2000, 4000)]);
    }

    #[test]
    fn text_helpers() {
        assert_eq!(find_caseless("Straße, STRASSE, strasse", "strasse", true), [9..16, 18..25]);
        assert_eq!(find_caseless("cold\nharbour  slow, cold harbour", "cold  harbour", true), [0..12, 20..32]);
        assert!(find_caseless("coldharbour", "cold harbour", true).is_empty());
        let overlapping = find_caseless("aaa", "aa", true);
        // "é" written as one letter and as two.
        assert_eq!(find_caseless("Caf\u{e9}, cafe\u{301}.", "cafe", true), [0..5, 7..13]);
        assert!(ignores_marks("cafe") && ignores_marks("\u{5e9}\u{5dc}\u{5d5}\u{5dd}"));
        assert!(!ignores_marks("caf\u{e9}") && !ignores_marks("\u{915}") && !ignores_marks("\u{304b}"));
        assert_eq!((overlapping.len(), overlapping[0].clone()), (1, 0..2));
        assert_eq!(opening_words("  one\ntwo  three ", 9), "one two");
        assert_eq!(snippet("alpha beta gamma", 10, true), "gamma");
        assert_eq!(snippet("alpha beta gamma", 12, false), "alpha beta");
    }

    #[test]
    fn dark_comic_flip_equals_the_table() {
        let table: [u8; 256] = std::array::from_fn(|v| v as u8 ^ 0xff);
        let line: Vec<u8> = (0..64u32).map(|i| (i * 37 + 11) as u8).collect();
        let (mut fast, mut slow) = (line.clone(), line);
        flip_rgb(&mut fast);
        apply_table(&mut slow, 4, &table);
        assert_eq!(fast, slow);
    }

    #[test]
    fn manual_crop_bounds_contrast_percent_and_invert() {
        let (w, h) = (600usize, 800usize);
        let mut d = open("text.pdf", View::Page, (w as u32, h as u32));
        let whole_part = d.parts(0).unwrap()[0];

        // Off mode shows the whole uncropped page and skips auto boxes.
        d.set_view(PdfView { crop: false, crop_mode: Some(CropMode::Off), ..d.view().clone() });
        assert_eq!(d.crop(0), None);
        assert_eq!(d.parts(0).unwrap()[0].src, {
            let uncropped = page_parts(d.size(0).unwrap(), None, View::Page, &[], false, (d.viewport.w, d.viewport.h));
            uncropped[0].src
        });

        // Manual crop clamps oversized inputs to MAX_PERCENT (24%) so at least 52% remains.
        let huge = ManualCrop { left: 90, top: 80, right: 90, bottom: 80 };
        let clamped = huge.clamped();
        assert_eq!(clamped, ManualCrop { left: 24, top: 24, right: 24, bottom: 24 });
        let box_clamped = huge.to_crop_box();
        assert!(box_clamped.valid());
        near(box_clamped.left, 0.24, "manual left");
        near(box_clamped.right, 0.76, "manual right");

        d.set_view(PdfView {
            crop: true,
            crop_mode: Some(CropMode::Manual),
            manual_crop: Some(ManualCrop { left: 10, top: 15, right: 5, bottom: 10 }),
            ..d.view().clone()
        });
        let manual_box = d.crop(0).unwrap();
        near(manual_box.left, 0.10, "left");
        near(manual_box.top, 0.15, "top");
        near(manual_box.right, 0.95, "right");
        near(manual_box.bottom, 0.90, "bottom");

        // Auto crop lazily computes boxes when switching back from Off/Manual.
        let mut fresh = PdfDocument::open(
            &Path::new(FIXTURES).join("text.pdf"),
            (w as u32, h as u32),
            150,
            &PageLayout::default(),
            Some(PdfView { crop: false, crop_mode: Some(CropMode::Off), ..PdfView::default() }),
            0,
        )
        .unwrap();
        assert!(fresh.view().boxes.is_none(), "Off mode skips sampling on open");
        fresh.set_view(PdfView { crop: true, crop_mode: Some(CropMode::Auto), ..fresh.view().clone() });
        assert!(fresh.view().boxes.is_some_and(|b| b.odd.is_some()));
        let _ = whole_part;

        // Contrast percent clamps to 60..=180 and darkens faint text; set_contrast clears it.
        d.set_view(PdfView {
            crop: false,
            crop_mode: Some(CropMode::Off),
            contrast_percent: Some(100),
            ..d.view().clone()
        });
        let mut normal = vec![0u8; w * h * 4];
        d.draw_rgba(&mut normal, w * 4, false).unwrap();
        d.set_view(PdfView { contrast_percent: Some(300), ..d.view().clone() });
        assert_eq!(d.view().contrast_percent, Some(180));
        let mut high = vec![0u8; w * h * 4];
        d.draw_rgba(&mut high, w * 4, false).unwrap();
        let ink = |px: &[u8]| px.as_chunks::<4>().0.iter().map(|p| 255 - p[0] as u64).sum::<u64>();
        assert!(ink(&high) > ink(&normal), "180% contrast darkens ink");
        d.set_contrast(0);
        assert_eq!(d.view().contrast_percent, None);

        // Invert flips both page content and surrounding margins while keeping alpha opaque.
        d.set_view(PdfView { contrast_percent: Some(100), invert: true, ..d.view().clone() });
        let mut inverted = vec![0u8; w * h * 4];
        d.draw_rgba(&mut inverted, w * 4, false).unwrap();
        for (n, inv) in normal.as_chunks::<4>().0.iter().zip(inverted.as_chunks::<4>().0) {
            assert_eq!(inv[3], 255, "inverted pixel keeps opaque alpha");
            assert_eq!([inv[0], inv[1], inv[2]], [255 - n[0], 255 - n[1], 255 - n[2]]);
        }
        // Top-left margin pixel is opaque black when inverted.
        assert_eq!(&inverted[0..4], &[0, 0, 0, 255]);
    }

    #[test]
    fn fixed_stops_overlap_and_edges() {
        assert_eq!(fixed_stops(0.0, 400.0), 1);
        assert_eq!(fixed_stops(0.99, 400.0), 1);
        assert_eq!(fixed_stops(f32::NAN, 400.0), 1);
        // Exact 0.85 * screen travel gives 2 stops with exactly 15% overlap.
        assert_eq!(fixed_stops(340.0, 400.0), 2);
        // Just over 0.85 * screen requires 3 stops so overlap stays >= 15%.
        assert_eq!(fixed_stops(341.0, 400.0), 3);

        for (travel, screen) in [(100.0, 400.0), (500.0, 400.0), (1600.0, 400.0), (1234.5, 390.0)] {
            let stops = fixed_stops(travel, screen);
            assert!(stops >= 2);
            let step = travel / (stops - 1) as f32;
            let overlap = screen - step;
            assert!(
                overlap + 1e-3 >= screen * FIXED_OVERLAP,
                "travel={travel} screen={screen} stops={stops} overlap={overlap}"
            );
        }
        assert!(fixed_stops(1_000_000.0, 100.0) <= MAX_FIXED_STOPS);
    }

    #[test]
    fn fixed_step_ltr_rtl_reverse_and_every_edge() {
        let trace = |start: (f32, f32), dir: i32, rtl: bool| {
            let mut cur = start;
            let mut visited = vec![cur];
            loop {
                match fixed_step(3, 2, cur, dir, rtl) {
                    Ok((x, y, _, total)) => {
                        assert_eq!(total, 6);
                        cur = (x, y);
                        visited.push(cur);
                    }
                    Err(enter) => return (visited, enter),
                }
            }
        };
        let ltr_expected = vec![(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (0.0, 1.0), (0.5, 1.0), (1.0, 1.0)];
        let (fwd, enter_fwd) = trace((0.0, 0.0), 1, false);
        assert_eq!(fwd, ltr_expected);
        assert_eq!(enter_fwd, (0.0, 0.0));

        let (rev, enter_rev) = trace((1.0, 1.0), -1, false);
        let mut ltr_rev = ltr_expected.clone();
        ltr_rev.reverse();
        assert_eq!(rev, ltr_rev);
        assert_eq!(enter_rev, (1.0, 1.0));

        let rtl_expected = vec![(1.0, 0.0), (0.5, 0.0), (0.0, 0.0), (1.0, 1.0), (0.5, 1.0), (0.0, 1.0)];
        let (rtl_fwd, enter_rtl_fwd) = trace((1.0, 0.0), 1, true);
        assert_eq!(rtl_fwd, rtl_expected);
        assert_eq!(enter_rtl_fwd, (1.0, 0.0));

        let (rtl_rev, enter_rtl_rev) = trace((0.0, 1.0), -1, true);
        let mut rtl_rev_expected = rtl_expected.clone();
        rtl_rev_expected.reverse();
        assert_eq!(rtl_rev, rtl_rev_expected);
        assert_eq!(enter_rtl_rev, (0.0, 1.0));
    }

    #[test]
    fn fixed_zoom_around_rotation_and_serde() {
        let size = (600.0, 800.0);
        let portrait = (400, 800);
        let landscape = (800, 400);
        // Fractional edge (1.0, 1.0) maps to the exact bottom-right corner after rotation.
        for vp in [portrait, landscape] {
            let f = fixed_frame(size, None, View::Zoom, 250, (1.0, 1.0), vp);
            assert!(f.src.w <= vp.0 && f.src.h <= vp.1);
            assert!(f.at.x + f.src.w <= vp.0 && f.at.y + f.src.h <= vp.1);
            assert!((f.src.x + f.src.w - (size.0 * f.scale).round() as i32).abs() <= 1);
            assert!((f.src.y + f.src.h - (size.1 * f.scale).round() as i32).abs() <= 1);
        }

        // Pinching ×2 at the bottom-right clamps zoom <= 500 and keeps focal point inside bounds.
        let base_frame = fixed_frame(size, None, View::Page, 100, (0.0, 0.0), portrait);
        let (zoom, px, py) = fixed_zoom_around(base_frame, (0.0, 0.0), portrait, (300.0, 500.0), (300.0, 500.0), 2.0);
        assert_eq!(zoom, 200);
        assert!((0.0..=1.0).contains(&px) && (0.0..=1.0).contains(&py));
        let zoom_400 = fixed_frame(size, None, View::Zoom, 400, (0.5, 0.5), portrait);
        let (clamped_hi, _, _) = fixed_zoom_around(zoom_400, (0.5, 0.5), portrait, (200.0, 400.0), (200.0, 400.0), 3.0);
        assert_eq!(clamped_hi, 500);
        let zoom_120 = fixed_frame(size, None, View::Zoom, 120, (0.5, 0.5), portrait);
        let (clamped_lo, _, _) = fixed_zoom_around(zoom_120, (0.5, 0.5), portrait, (200.0, 400.0), (200.0, 400.0), 0.2);
        assert_eq!(clamped_lo, 100);
        // Non-finite touches or pans never reach the saved pan.
        let bad = (f32::NAN, f32::INFINITY);
        let metrics = fixed_page_metrics(0, size, None, View::Zoom, 400, 8.0, portrait);
        for (pan, from, to) in
            [(bad, (0.0, 0.0), (0.0, 0.0)), ((0.5, 0.5), bad, (0.0, 0.0)), ((0.5, 0.5), (0.0, 0.0), bad)]
        {
            let (_, fx, fy) = fixed_zoom_around(zoom_400, pan, portrait, from, to, 1.1);
            let (_, cx, cy) = continuous_zoom_around(metrics, pan, portrait, from, to, 1.1, 8.0);
            assert!([fx, fy, cx, cy].iter().all(|v| (0.0..=1.0).contains(v)), "{pan:?} {from:?} {to:?}");
        }

        // View::Zoom round-trips as "zoom" and old JSON without zoom_percent defaults to 180.
        let old: PdfView = serde_json::from_str(r#"{"view":"page","crop":true,"contrast":0,"boxes":null}"#).unwrap();
        assert_eq!(old.zoom_percent, None);
        assert_eq!(old.effective_zoom_percent(), PdfView::DEFAULT_ZOOM_PERCENT);
        let encoded =
            serde_json::to_string(&PdfView { view: View::Zoom, zoom_percent: Some(220), ..PdfView::default() })
                .unwrap();
        assert!(encoded.contains(r#""view":"zoom""#));
        assert!(encoded.contains(r#""zoom_percent":220"#));
    }

    #[test]
    fn oversized_and_malformed_pages_stay_capped_and_safe() {
        let viewport = (400, 600);
        for size in [
            (f32::NAN, 800.0),
            (600.0, f32::INFINITY),
            (-100.0, 800.0),
            (0.0, 0.0),
            (1e9, 1e9),
            (1e-4, 1e6),
            (1e6, 1e-4),
        ] {
            for view in [View::Page, View::Width] {
                let parts = page_parts(size, None, view, &[], false, viewport);
                assert!(!parts.is_empty() && parts.len() <= MAX_SLICES as usize, "{size:?} {view:?}");
                for part in &parts {
                    assert!(part.scale.is_finite() && part.scale > 0.0, "{size:?}: {part:?}");
                    assert!(part.src.w > 0 && part.src.w <= viewport.0, "{size:?}: {part:?}");
                    assert!(part.src.h > 0 && part.src.h <= viewport.1, "{size:?}: {part:?}");
                }
            }
            let (s, sw, sh) = sample_size(size, CROP_SAMPLE_WIDTH);
            assert!(
                s.is_finite() && s > 0.0 && (1..=SAMPLE_MAX_ROWS).contains(&sw) && (1..=SAMPLE_MAX_ROWS).contains(&sh)
            );
        }

        // Invalid CropBox with NaN / inverted edges is rejected.
        assert!(!(CropBox { left: f32::NAN, top: 0.0, right: 1.0, bottom: 1.0 }).valid());
        assert!(!(CropBox { left: 0.6, top: 0.0, right: 0.4, bottom: 1.0 }).valid());

        // Synthetic PDF with a huge 50,000 × 50,000 pt MediaBox renders capped to screen bounds.
        let pdf = "%PDF-1.4\n\
            1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n\
            2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj\n\
            3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 50000 50000]>> endobj\n\
            trailer <</Root 1 0 R>>\n%%EOF\n";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("huge.pdf");
        std::fs::write(&path, pdf).unwrap();
        let (w, h) = (400u32, 600u32);
        let mut d = PdfDocument::open(&path, (w, h), 160, &PageLayout::default(), None, 0).unwrap();
        let part = d.parts(0).unwrap()[0];
        assert!(part.src.w <= w as i32 && part.src.h <= h as i32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        d.draw_rgba(&mut rgba, w as usize * 4, false).unwrap();
        assert!(rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }

    #[test]
    fn an_area_holds_more_ahead_within_a_fixed_budget() {
        let screen = (1080, 2400);
        let viewport = Rect::new(0, 60, 1080, 2280);
        let budget = area_bytes(screen, 4, 40 << 20);
        assert_eq!(budget, 1080 * 2400 * 2 * 4);
        // A big screen's drawing is capped, but always larger than the screen.
        assert_eq!(area_bytes((1440, 3120), 4, 24 << 20), 24 << 20);
        assert_eq!(area_bytes((3000, 2000), 4, 24 << 20), 3000 * 2000 * 5);

        let area = |sizes: &[(f32, f32)], view, zoom, page, pan, travel| {
            continuous_area(page, pan, travel, 1000, viewport, budget / 4, |p| {
                let size = sizes[p % sizes.len()];
                let slot = fixed_page_metrics(p, size, None, view, zoom, 24.0, (viewport.w, viewport.h)).slot;
                (fixed_frame(size, None, view, zoom, (0.0, 0.0), (viewport.w, viewport.h)), slot)
            })
        };
        let mixed = [(600.0, 840.0), (1200.0, 400.0), (500.0, 1400.0), (600.0, 300.0)];
        let (huge, tiny) = ([(14_400.0, 14_400.0)], [(600.0, 10.0)]);
        let books = [&mixed[..], &huge[..], &tiny[..]];
        for (sizes, zoom) in books.iter().flat_map(|sizes| [100, 180, 500].map(|zoom| (*sizes, zoom))) {
            for travel in [(0.0, 0.0), (0.0, 1.0), (1.0, -1.0), (-1.0, 1.0)] {
                for (page, pan) in [(0, (0.0, 0.0)), (500, (0.4, 0.3)), (999, (1.0, 0.0))] {
                    let what = format!("{sizes:?} {zoom}% {travel:?} page {page}");
                    let a = area(sizes, View::Zoom, zoom, page, pan, travel);
                    assert!((a.width * a.height) as usize * 4 <= budget, "{what}");
                    assert!(a.pages.len() <= MAX_CONTINUOUS_WINDOW, "{what}");
                    assert!(a.covers(page, pan), "{what}: {a:?}");
                    // One drawing is enough until the place moves.
                    assert!(!a.runs_out(page, pan, travel), "{what}: {a:?}");
                }
            }
        }

        // Ahead of the travel, and again before that is used up.
        let slot = |a: &ContinuousArea| a.page(500).unwrap().slot;
        let down = area(&mixed, View::Width, 100, 500, (0.0, 0.0), (0.0, 1.0));
        let up = area(&mixed, View::Width, 100, 500, (0.0, 0.0), (0.0, -1.0));
        let extra = (down.height - viewport.h) as f32;
        assert!((down.page(500).unwrap().top - extra / 8.0).abs() < 2.0, "{down:?}");
        assert!((up.page(500).unwrap().top - extra * 7.0 / 8.0).abs() < 2.0, "{up:?}");
        let at = |pixels: f32| (0.0, pixels / slot(&down));
        assert!(!down.runs_out(500, at(extra * 0.3), (0.0, 1.0)));
        assert!(down.runs_out(500, at(extra * 0.5), (0.0, 1.0)) && down.covers(500, at(extra * 0.5)));
        assert!(!down.covers(500, at(extra)));
    }

    #[test]
    fn continuous_scrolls_mixed_sizes_and_serde_compat() {
        let vp = (400, 800);
        let gap = 12.0;
        // Mixed sizes: portrait, landscape, very tall, short strip.
        let sizes = [(600.0, 840.0), (1200.0, 400.0), (500.0, 1400.0), (600.0, 300.0)];
        let metrics = |p: usize| fixed_page_metrics(p, sizes[p % sizes.len()], None, View::Width, 100, gap, vp);

        // Scrolling across mixed page sizes walks each page's own slot height and stops at end.
        let m0 = metrics(0);
        let m1 = metrics(1);
        let (p, py, at_end, over) = scroll_continuous(0, 0.0, m0.slot + m1.slot * 0.5, 4, vp.1, metrics);
        assert_eq!(p, 1);
        assert!((py - 0.5).abs() < 1e-3);
        assert!(!at_end);
        assert_eq!(over, 0.0);

        // Scrolling past the end stops at the last page and reports overscroll.
        let (end_p, _, at_end, over) = scroll_continuous(0, 0.0, 50_000.0, 4, vp.1, metrics);
        assert_eq!(end_p, 3);
        assert!(at_end);
        assert!(over > 0.0);

        // Backwards compatibility: PdfView without `continuous` defaults to false and omits it when false.
        let old: PdfView = serde_json::from_str(r#"{"view":"page","crop":true,"contrast":0,"boxes":null}"#).unwrap();
        assert!(!old.continuous);
        let default_json = serde_json::to_string(&PdfView::default()).unwrap();
        assert!(!default_json.contains("continuous"), "{default_json}");
        let cont_json = serde_json::to_string(&PdfView { continuous: true, ..PdfView::default() }).unwrap();
        assert!(cont_json.contains(r#""continuous":true"#), "{cont_json}");

        // BookState::fixed_offset lenient deserialization: missing or invalid reads as None.
        let bad_offset: crate::store::BookState =
            serde_json::from_str(r#"{"position":"pdf:1","fixed_offset":{"x":2.5,"y":-0.1}}"#).unwrap();
        assert_eq!(bad_offset.fixed_offset, None);
        let good_offset: crate::store::BookState =
            serde_json::from_str(r#"{"position":"pdf:1","fixed_offset":{"x":0.25,"y":0.6}}"#).unwrap();
        assert_eq!(good_offset.fixed_offset, Some(crate::store::FixedOffset { x: 0.25, y: 0.6 }));
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn a_zip64_comic_over_4_gb_opens_reads_metadata_and_draws_its_last_page() {
        use crate::library::source;
        use std::io::{Read, Seek, SeekFrom, Write};

        const MAX32: u64 = u32::MAX as u64;
        const PAD: u64 = 1536 << 20; // 1.5 GiB per sparse entry (< MuPDF's 2 GiB per-entry cap)
        let short = |n: u64| (n.min(MAX32) as u32).to_le_bytes();
        let long = |fields: &[u64]| {
            let data: Vec<u8> = fields.iter().filter(|&&n| n >= MAX32).flat_map(|n| n.to_le_bytes()).collect();
            if data.is_empty() { data } else { [&[1, 0, data.len() as u8, 0][..], &data].concat() }
        };

        let mut fixture =
            zip::ZipArchive::new(std::fs::File::open(Path::new(FIXTURES).join("comic.cbz")).unwrap()).unwrap();
        let mut page = Vec::new();
        fixture.by_name("page-1.jpg").unwrap().read_to_end(&mut page).unwrap();
        let xml = b"<ComicInfo><Title>Omnibus</Title><Writer>Jane</Writer></ComicInfo>".to_vec();

        let entries: Vec<(&str, u64, &[u8])> = vec![
            ("page-1.jpg", page.len() as u64, &page),
            ("pad0.bin", PAD, &[]),
            ("pad1.bin", PAD, &[]),
            ("pad2.bin", PAD, &[]),
            ("page-2.jpg", page.len() as u64, &page),
            ("ComicInfo.xml", xml.len() as u64, &xml),
        ];

        let dir = tempfile::tempdir().unwrap();
        let huge = dir.path().join("omnibus.cbz");
        let mut out = std::fs::File::create(&huge).unwrap();
        let mut directory = Vec::new();
        for (name, size, bytes) in &entries {
            let at = out.stream_position().unwrap();
            let common = [&[45, 0, 0, 0, 0, 0, 0, 0, 33, 0][..], &[0; 4], &short(*size), &short(*size)].concat();
            let (name_len, extra) = ((name.len() as u16).to_le_bytes(), long(&[*size, *size]));
            let head = [b"PK\x03\x04", &common[..], &name_len, &(extra.len() as u16).to_le_bytes()].concat();
            out.write_all(&[&head, name.as_bytes(), &extra, bytes].concat()).unwrap();
            out.seek(SeekFrom::Current((size - bytes.len() as u64) as i64)).unwrap();
            let extra = long(&[*size, *size, at]);
            directory
                .extend([b"PK\x01\x02\x2d\0", &common[..], &name_len, &(extra.len() as u16).to_le_bytes()].concat());
            directory.extend([&[0; 10][..], &short(at), name.as_bytes(), &extra].concat());
        }
        let (at, count) = (out.stream_position().unwrap(), entries.len() as u64);
        assert!(at > MAX32, "central directory must sit past 4 GiB: {at}");
        let size = directory.len() as u64;
        out.write_all(&directory).unwrap();
        let fields = [count, count, size, at].map(u64::to_le_bytes).concat();
        let record = [b"PK\x06\x06", &44u64.to_le_bytes()[..], &[45, 0, 45, 0], &[0; 8], &fields].concat();
        let locator = [b"PK\x06\x07", &[0; 4][..], &(at + size).to_le_bytes(), &[1, 0, 0, 0]].concat();
        out.write_all(&[record, locator].concat()).unwrap();
        let count16 = (count as u16).to_le_bytes();
        out.write_all(&[b"PK\x05\x06", &[0; 4][..], &count16, &count16, &short(size), &short(at), &[0; 2]].concat())
            .unwrap();
        drop(out);

        struct Linked(std::path::PathBuf);
        impl source::Opener for Linked {
            fn open(&self, _: &Path) -> std::io::Result<std::fs::File> {
                std::fs::File::open(&self.0)
            }
            fn check(&self, _: &Path, _: &std::fs::File, _: u64, _: bool) -> std::io::Result<()> {
                Ok(())
            }
            fn stamp(&self, _: &Path) -> std::io::Result<crate::library::Stamp> {
                Ok(Default::default())
            }
        }
        let shelf = Path::new(source::ROOT).join("huge-cbz-checks");
        let _registered = source::register(shelf.clone(), Arc::new(Linked(huge.clone()))).unwrap();
        let linked = shelf.join("0/linked.cbz");

        let (w, h) = (600, 800);
        // Windows' engines take no descriptors, so no linked books.
        for path in if cfg!(windows) { vec![&huge] } else { vec![&huge, &linked] } {
            let meta = crate::library::comic::read_metadata(path).unwrap();
            assert_eq!(meta.title, "Omnibus", "{}", path.display());
            assert_eq!(meta.authors, "Jane", "{}", path.display());

            let mut d = PdfDocument::open(path, (w, h), 150, &PageLayout::default(), None, 1).unwrap();
            assert_eq!(d.page_count(), 2, "{}", path.display());
            d.go_to(1, 0);
            let mut gray = vec![255u8; (w * h) as usize];
            d.draw(&mut gray, w as usize, false).unwrap();
            assert!(gray.iter().any(|&v| v < 128), "{}: last page past 4 GiB draws", path.display());
        }
    }
}
