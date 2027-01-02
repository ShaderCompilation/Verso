//! Phone settings: `<data>/settings.json` holds the core's typography and
//! page-layout types plus phone-only fields (theme, tap behaviour, language,
//! progress sync's server and options). Unknown top-level keys are kept when
//! the file is rewritten. Every load and save pushes the core's
//! [`CoreConfig`].
//!
//! The file is backed up, so secrets aren't kept in it: sync's logins, the
//! Storyteller token and the DeepL key are in [`crate::credentials`], and
//! [`SavedSettings::set_logins`] joins sync's to what the core reads. A file
//! from before that may still hold some until the store has them
//! ([`SavedSettings::forget_secrets`]).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use verso_core::annotations::mark::{Color, Mark};
use verso_core::config::{CoreConfig, SharedConfig};
use verso_core::document::typography::{Steps, Typography};
use verso_core::library::format::TextFiles;
use verso_core::lock::MutexExt;
use verso_core::online::translate::{self, Provider, parse_deepl_key};
use verso_core::page_layout::{Bar, BarItem as CoreBarItem, Margins, PageLayout, ProgressLine};
use verso_core::paths::CorePaths;
use verso_core::stats::goal::GoalKind;
use verso_core::store::audio::SPEEDS;
use verso_core::store::{atomic, installed_before, read_to_edit};
use verso_core::sync::config::Config as SyncConfig;

use crate::credentials::{Secrets, StorytellerLogin, SyncLogins};
use crate::error::MobileError;
use crate::online::TranslationProvider;

/// The style and colour a new highlight saves with: the reader's highlight
/// palette and Settings → Reading → Highlights share it.
#[derive(Clone, Copy, Debug, Default, PartialEq, uniffi::Record)]
pub struct HighlightMark {
    pub style: crate::reader::HighlightStyle,
    pub color: crate::reader::HighlightColor,
}

impl HighlightMark {
    pub(crate) fn to_core(self) -> verso_core::annotations::mark::Mark {
        verso_core::annotations::mark::Mark { style: self.style.into(), color: self.color.into() }
    }
    pub(crate) fn from_core(mark: verso_core::annotations::mark::Mark) -> Self {
        Self { style: mark.style.into(), color: mark.color.into() }
    }
}

/// A phone reader's colour theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    // The aliases are themes that were removed: a saved one keeps its
    // lightness.
    #[default]
    #[serde(alias = "solarized_light", alias = "gruvbox_light", alias = "catppuccin_latte")]
    Light,
    Sepia,
    #[serde(alias = "solarized_dark", alias = "gruvbox_dark", alias = "catppuccin_mocha")]
    Dark,
    Black,
    NordLight,
    Nord,
    DraculaAlucard,
    Dracula,
    GithubLight,
    GithubDark,
    TokyoNightLight,
    TokyoNight,
}

impl Theme {
    pub(crate) fn is_dark(self) -> bool {
        match self {
            Self::Light
            | Self::Sepia
            | Self::NordLight
            | Self::DraculaAlucard
            | Self::GithubLight
            | Self::TokyoNightLight => false,
            Self::Dark | Self::Black | Self::Nord | Self::Dracula | Self::GithubDark | Self::TokyoNight => true,
        }
    }
}

/// The app interface's colour palette.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum AppearancePalette {
    /// The aliases are removed themes.
    #[default]
    #[serde(alias = "solarized", alias = "gruvbox", alias = "catppuccin")]
    Modern,
    Warm,
    Nord,
    Dracula,
    Github,
    TokyoNight,
}

/// How group previews draw their sample covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum CollectionPreviews {
    #[default]
    Mosaics,
    Stacks,
}

/// The app interface's light or dark appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum AppearanceMode {
    #[default]
    System,
    Light,
    Dark,
    Black,
}

/// Whether the app's own movement follows the phone's animation setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Animations {
    #[default]
    FollowPhone,
    Off,
}

/// How a readaloud marks the sentence being spoken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReadaloudHighlight {
    #[default]
    Tint,
    /// Its letters change color.
    Text,
    Underline,
    /// The rest of the page fades instead.
    Dim,
}

/// How long that mark slides to the next sentence, in milliseconds; 0 shows it
/// there at once.
const MOTION_MS: std::ops::RangeInclusive<u32> = 0..=1500;
const DEFAULT_MOTION_MS: u32 = 700;

/// [`SettingsFile::readaloud_motion`] as saved: a number, or the preset names
/// older versions wrote.
fn saved_motion_ms<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Millis(u32),
        Name(String),
    }
    match Saved::deserialize(deserializer)? {
        Saved::Millis(ms) => Ok(ms),
        Saved::Name(name) => match name.as_str() {
            "off" => Ok(0),
            "fast" => Ok(300),
            "normal" => Ok(DEFAULT_MOTION_MS),
            "slow" => Ok(1000),
            _ => Err(serde::de::Error::custom("unknown readaloud motion")),
        },
    }
}

/// The longest auto-rewind on resume, in seconds; 0 turns it off.
const REWIND_SECS: std::ops::RangeInclusive<u32> = 2..=15;
/// The skip buttons' step, in seconds.
const SKIP_SECS: std::ops::RangeInclusive<u32> = 5..=60;

/// How the page is divided into tap zones. Book direction is separate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum TapZone {
    /// Edges: left 30% goes back in a left-to-right book.
    #[default]
    Standard,
    /// Left-handed: the edges mirror, independently of the book's direction.
    /// Older prototype files called this "reversed".
    #[serde(alias = "reversed")]
    Mirrored,
    /// Halves: left half goes back in a left-to-right book.
    Halves,
    /// Swipe only: taps never turn pages.
    SwipeOnly,
}

/// The first-launch screen a new install is on, in the order they're shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum FirstLaunchStep {
    Welcome,
    Look,
    Reading,
    Lookup,
    Readaloud,
    Guide,
}

/// How the reader's screen turns while reading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    /// Follow the phone and its rotation lock.
    #[default]
    FollowPhone,
    Portrait,
    Landscape,
}

/// How paragraphs are set apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum ParagraphsMode {
    #[default]
    Book,
    Indented,
    Spaced,
}

impl From<ParagraphsMode> for verso_core::document::typography::Paragraphs {
    fn from(value: ParagraphsMode) -> Self {
        match value {
            ParagraphsMode::Book => Self::Book,
            ParagraphsMode::Indented => Self::Indented,
            ParagraphsMode::Spaced => Self::Spaced,
        }
    }
}

impl From<verso_core::document::typography::Paragraphs> for ParagraphsMode {
    fn from(value: verso_core::document::typography::Paragraphs) -> Self {
        match value {
            verso_core::document::typography::Paragraphs::Book => Self::Book,
            verso_core::document::typography::Paragraphs::Indented => Self::Indented,
            verso_core::document::typography::Paragraphs::Spaced => Self::Spaced,
        }
    }
}

/// Text alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum TextAlignment {
    #[default]
    Book,
    Left,
    Justify,
}

impl From<TextAlignment> for verso_core::document::typography::Alignment {
    fn from(value: TextAlignment) -> Self {
        match value {
            TextAlignment::Book => Self::Book,
            TextAlignment::Left => Self::Left,
            TextAlignment::Justify => Self::Justify,
        }
    }
}

impl From<verso_core::document::typography::Alignment> for TextAlignment {
    fn from(value: verso_core::document::typography::Alignment) -> Self {
        match value {
            verso_core::document::typography::Alignment::Book => Self::Book,
            verso_core::document::typography::Alignment::Left => Self::Left,
            verso_core::document::typography::Alignment::Justify => Self::Justify,
        }
    }
}

/// Which bar edge shows the reading progress line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum ProgressLineMode {
    #[default]
    Off,
    Top,
    Bottom,
}

impl From<ProgressLineMode> for ProgressLine {
    fn from(value: ProgressLineMode) -> Self {
        match value {
            ProgressLineMode::Off => Self::Off,
            ProgressLineMode::Top => Self::Top,
            ProgressLineMode::Bottom => Self::Bottom,
        }
    }
}

impl From<ProgressLine> for ProgressLineMode {
    fn from(value: ProgressLine) -> Self {
        match value {
            ProgressLine::Off => Self::Off,
            ProgressLine::Top => Self::Top,
            ProgressLine::Bottom => Self::Bottom,
        }
    }
}

/// Whether the phone's progress line fills with the whole book or the current chapter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProgressScope {
    #[default]
    Book,
    Chapter,
}

/// What page numbers the phone shows outside its bars (Contents, Go-to, search).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageNumberSource {
    #[default]
    Screen,
    Book,
}

impl From<PageNumberSource> for verso_core::page_layout::PageNumbers {
    fn from(value: PageNumberSource) -> Self {
        match value {
            PageNumberSource::Screen => Self::Screen,
            PageNumberSource::Book => Self::Book,
        }
    }
}

/// What one of a bar's three slots can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum BarItem {
    ChapterTitle,
    ChapterPagesLeft,
    BookTitle,
    Author,
    PagesLeft,
    PageInChapter,
    TimeLeftChapter,
    Percent,
    /// The current page's number alone.
    Page,
    PageTotal,
    BookPage,
    TimeLeftBook,
    Clock24h,
    Clock12h,
    Battery,
}

impl From<BarItem> for CoreBarItem {
    fn from(item: BarItem) -> Self {
        match item {
            BarItem::ChapterTitle => Self::ChapterTitle,
            BarItem::ChapterPagesLeft => Self::ChapterPagesLeft,
            BarItem::BookTitle => Self::BookTitle,
            BarItem::Author => Self::Author,
            BarItem::PagesLeft => Self::PagesLeft,
            BarItem::PageInChapter => Self::PageInChapter,
            BarItem::TimeLeftChapter => Self::TimeLeftChapter,
            BarItem::Percent => Self::Percent,
            BarItem::Page => Self::Page,
            BarItem::PageTotal => Self::PageTotal,
            BarItem::BookPage => Self::BookPage,
            BarItem::TimeLeftBook => Self::TimeLeftBook,
            BarItem::Clock24h => Self::Clock24,
            BarItem::Clock12h => Self::Clock12,
            BarItem::Battery => Self::Battery,
        }
    }
}

impl From<CoreBarItem> for BarItem {
    fn from(item: CoreBarItem) -> Self {
        match item {
            CoreBarItem::ChapterTitle => Self::ChapterTitle,
            CoreBarItem::ChapterPagesLeft => Self::ChapterPagesLeft,
            CoreBarItem::BookTitle => Self::BookTitle,
            CoreBarItem::Author => Self::Author,
            CoreBarItem::PagesLeft => Self::PagesLeft,
            CoreBarItem::PageInChapter => Self::PageInChapter,
            CoreBarItem::TimeLeftChapter => Self::TimeLeftChapter,
            CoreBarItem::Percent => Self::Percent,
            CoreBarItem::Page => Self::Page,
            CoreBarItem::PageTotal => Self::PageTotal,
            CoreBarItem::BookPage => Self::BookPage,
            CoreBarItem::TimeLeftBook => Self::TimeLeftBook,
            CoreBarItem::Clock24 => Self::Clock24h,
            CoreBarItem::Clock12 => Self::Clock12h,
            CoreBarItem::Battery => Self::Battery,
        }
    }
}

/// One bar's settings.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BarSettings {
    pub on: bool,
    pub left: Option<BarItem>,
    pub center: Option<BarItem>,
    pub right: Option<BarItem>,
}

impl From<&Bar> for BarSettings {
    fn from(bar: &Bar) -> Self {
        Self {
            on: bar.on,
            left: bar.slots[0].map(BarItem::from),
            center: bar.slots[1].map(BarItem::from),
            right: bar.slots[2].map(BarItem::from),
        }
    }
}

impl BarSettings {
    pub(crate) fn to_core(&self) -> Bar {
        Bar {
            on: self.on,
            slots: [
                self.left.map(CoreBarItem::from),
                self.center.map(CoreBarItem::from),
                self.right.map(CoreBarItem::from),
            ],
        }
    }
}

/// Typography settings as the UI edits them.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct TypographySettings {
    pub font: String,
    pub size_pt: f32,
    pub weight: i32,
    pub contrast: i32,
    pub line_spacing: i32,
    pub word_spacing: i32,
    pub paragraphs: ParagraphsMode,
    pub spaced_indent: bool,
    pub paragraph_spacing: i32,
    pub alignment: TextAlignment,
    pub hyphenate: bool,
    pub book_styles: bool,
    pub book_margins: bool,
}

impl From<&Typography> for TypographySettings {
    fn from(t: &Typography) -> Self {
        Self {
            font: t.font.clone(),
            size_pt: t.size_pt,
            weight: t.weight,
            contrast: t.contrast,
            line_spacing: t.line_spacing,
            word_spacing: t.word_spacing,
            paragraphs: t.paragraphs.into(),
            spaced_indent: t.spaced_indent,
            paragraph_spacing: t.paragraph_spacing,
            alignment: t.alignment.into(),
            hyphenate: t.hyphenate,
            book_styles: t.book_styles,
            book_margins: t.book_margins,
        }
    }
}

impl TypographySettings {
    /// The core typography these fields set, contrast included. The legacy
    /// migration fields are left at their defaults: a saved file is
    /// normalized before this runs.
    pub(crate) fn to_core(&self) -> Typography {
        Typography {
            font: self.font.clone(),
            size_pt: self.size_pt,
            weight: self.weight,
            contrast: self.contrast,
            line_spacing: self.line_spacing,
            word_spacing: self.word_spacing,
            paragraphs: self.paragraphs.into(),
            spaced_indent: self.spaced_indent,
            paragraph_spacing: self.paragraph_spacing,
            alignment: self.alignment.into(),
            hyphenate: self.hyphenate,
            book_styles: self.book_styles,
            book_margins: self.book_margins,
            ..Typography::default()
        }
    }
}

/// Page layout settings as the UI edits them.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PageLayoutSettings {
    pub top: BarSettings,
    pub bottom: BarSettings,
    pub progress: ProgressLineMode,
    pub chapter_marks: bool,
    pub two_pages: bool,
    pub margins_sides: u32,
    pub margins_top: u32,
    pub margins_bottom: u32,
}

impl From<&PageLayout> for PageLayoutSettings {
    fn from(p: &PageLayout) -> Self {
        Self {
            top: (&p.top).into(),
            bottom: (&p.bottom).into(),
            progress: p.progress.into(),
            chapter_marks: p.chapter_marks,
            two_pages: p.two_pages,
            margins_sides: p.margins.sides,
            margins_top: p.margins.top,
            margins_bottom: p.margins.bottom,
        }
    }
}

/// How a fixed-page book (PDF or comic) fits the screen on the phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum FixedFit {
    #[default]
    Page,
    Width,
    Zoom,
}

/// How a fixed-page book trims its margins on the phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum FixedCrop {
    #[default]
    Off,
    Auto,
    Manual,
}

/// How pages of a fixed-page book (PDF or comic) flow on the phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum FixedLayout {
    #[default]
    Single,
    Continuous,
}

/// Shared defaults or one book's view settings for PDFs and comics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(default)]
pub struct FixedPageView {
    pub fit: FixedFit,
    pub layout: FixedLayout,
    pub crop: FixedCrop,
    pub crop_left: u32,
    pub crop_top: u32,
    pub crop_right: u32,
    pub crop_bottom: u32,
    /// Contrast percentage (`60..=180`, 100 = unchanged).
    pub contrast: u32,
    pub invert: bool,
    /// Zoom percentage relative to Page fit (`100..=500`, default 180).
    pub zoom: u32,
}

impl Default for FixedPageView {
    fn default() -> Self {
        Self {
            fit: FixedFit::Page,
            layout: FixedLayout::Single,
            crop: FixedCrop::Off,
            crop_left: 4,
            crop_top: 4,
            crop_right: 4,
            crop_bottom: 4,
            contrast: 100,
            invert: false,
            zoom: u32::from(verso_core::document::pdf::PdfView::DEFAULT_ZOOM_PERCENT),
        }
    }
}

impl FixedPageView {
    pub(crate) fn normalize(self) -> Self {
        let max_trim = u32::from(verso_core::document::pdf::ManualCrop::MAX_PERCENT);
        Self {
            fit: self.fit,
            layout: self.layout,
            crop: self.crop,
            crop_left: self.crop_left.min(max_trim),
            crop_top: self.crop_top.min(max_trim),
            crop_right: self.crop_right.min(max_trim),
            crop_bottom: self.crop_bottom.min(max_trim),
            contrast: verso_core::document::pdf::PdfView::CONTRAST_PERCENT.clamp(self.contrast as i32) as u32,
            invert: self.invert,
            zoom: verso_core::document::pdf::PdfView::ZOOM_PERCENT.clamp(self.zoom as i32) as u32,
        }
    }

    pub(crate) fn to_pdf_view(
        self,
        existing: Option<&verso_core::document::pdf::PdfView>,
        customized: bool,
    ) -> verso_core::document::pdf::PdfView {
        use verso_core::document::pdf::{CropMode, ManualCrop, PdfView, View};
        let v = self.normalize();
        let view = match v.fit {
            FixedFit::Page => View::Page,
            FixedFit::Width => View::Width,
            FixedFit::Zoom => View::Zoom,
        };
        let crop_mode = match v.crop {
            FixedCrop::Off => CropMode::Off,
            FixedCrop::Auto => CropMode::Auto,
            FixedCrop::Manual => CropMode::Manual,
        };
        PdfView {
            view,
            panels: existing.is_some_and(|e| e.panels),
            crop: v.crop != FixedCrop::Off,
            direction: existing.and_then(|e| e.direction),
            contrast: 0,
            crop_mode: Some(crop_mode),
            manual_crop: Some(ManualCrop {
                left: v.crop_left as u8,
                top: v.crop_top as u8,
                right: v.crop_right as u8,
                bottom: v.crop_bottom as u8,
            }),
            contrast_percent: Some(v.contrast as u16),
            zoom_percent: Some(v.zoom as u16),
            invert: v.invert,
            continuous: v.layout == FixedLayout::Continuous,
            customized,
            boxes: existing.and_then(|e| e.boxes),
        }
    }

    pub(crate) fn from_pdf_view(pdf: &verso_core::document::pdf::PdfView) -> Self {
        use verso_core::document::pdf::{CropMode, View};
        let fit = match pdf.view {
            View::Width => FixedFit::Width,
            View::Zoom => FixedFit::Zoom,
            _ => FixedFit::Page,
        };
        let layout = if pdf.continuous { FixedLayout::Continuous } else { FixedLayout::Single };
        let crop = match pdf.effective_crop_mode() {
            CropMode::Off => FixedCrop::Off,
            CropMode::Manual => FixedCrop::Manual,
            CropMode::Auto | CropMode::Unknown => FixedCrop::Auto,
        };
        let manual = pdf.effective_manual_crop();
        Self {
            fit,
            layout,
            crop,
            crop_left: u32::from(manual.left),
            crop_top: u32::from(manual.top),
            crop_right: u32::from(manual.right),
            crop_bottom: u32::from(manual.bottom),
            contrast: u32::from(pdf.effective_contrast_percent()),
            invert: pdf.invert,
            zoom: u32::from(pdf.effective_zoom_percent()),
        }
        .normalize()
    }
}

/// Ranges, steps and defaults for fixed-page (PDF and comic) controls.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FixedPageLimits {
    pub trim: SettingLimits,
    pub contrast: SettingLimits,
    pub zoom: SettingLimits,
}

#[uniffi::export]
pub fn fixed_page_limits() -> FixedPageLimits {
    let d = FixedPageView::default();
    let c = verso_core::document::pdf::PdfView::CONTRAST_PERCENT;
    let z = verso_core::document::pdf::PdfView::ZOOM_PERCENT;
    FixedPageLimits {
        trim: SettingLimits {
            min: 0,
            max: i32::from(verso_core::document::pdf::ManualCrop::MAX_PERCENT),
            step: 1,
            coarse_from: 0,
            coarse_step: 1,
            default: d.crop_left as i32,
        },
        contrast: SettingLimits {
            min: c.min,
            max: c.max,
            step: c.step,
            coarse_from: c.coarse_from,
            coarse_step: c.coarse_step,
            default: d.contrast as i32,
        },
        zoom: SettingLimits {
            min: z.min,
            max: z.max,
            step: z.step,
            coarse_from: z.coarse_from,
            coarse_step: z.coarse_step,
            default: d.zoom as i32,
        },
    }
}

/// The phone settings crossing the bridge.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PhoneSettings {
    pub typography: TypographySettings,
    pub page_layout: PageLayoutSettings,
    pub tap_zones: TapZone,
    /// Reading theme used while the app is in light mode.
    pub theme: Theme,
    /// Reading theme used while the app is in dark or black mode.
    pub theme_dark: Theme,
    pub app_palette: AppearancePalette,
    pub app_mode: AppearanceMode,
    /// Turns the app's movement off, page turns included, or leaves it to the phone.
    pub animations: Animations,
    pub language: String,
    pub crash_reports: bool,
    pub first_launch_done: bool,
    /// Where a new install stopped. None outside first launch, also on every
    /// install that predates the steps, so those never see its pages.
    pub first_launch_step: Option<FirstLaunchStep>,
    /// Show the weekly statistics card on Home. Hiding it keeps history and the goal.
    pub show_reading_stats: bool,
    /// Library group previews: a mosaic of covers or a stack.
    pub collection_previews: CollectionPreviews,
    /// Stretch covers to fill their frame, without margins.
    pub stretch_covers: bool,
    /// Show series numbers from metadata on Library covers and lists.
    pub series_badges: bool,
    /// Show non-EPUB formats on Library covers and lists.
    pub format_badges: bool,
    /// Tap the top-right corner of a page to add or remove a bookmark.
    pub bookmark_corner: bool,
    /// Slide the page in the reading direction when turning.
    pub page_animation: bool,
    /// How the screen turns while reading.
    pub rotation: Rotation,
    /// Keep the screen awake while reading.
    pub keep_screen_on: bool,
    /// Turn pages with the volume buttons while reading.
    pub volume_buttons: bool,
    /// Leave marked non-linear notes out of progress for books without their own choice.
    pub hide_notes: bool,
    /// Page turns jump over sections left out of progress.
    pub skip_hidden: bool,
    /// Whether the phone progress line fills with the whole book or the chapter.
    pub progress_scope: ProgressScope,
    /// Screen pages or publisher/generated book pages on the phone.
    pub page_numbers: PageNumberSource,
    /// Reading brightness in percent (25–100): the dimmer over the page.
    pub brightness: u32,
    /// Shared view defaults for PDFs and comics not customized per book.
    pub fixed_view: FixedPageView,
    /// What a new highlight saves with; the reader's palette changes it too.
    pub highlight: HighlightMark,
    /// Show definitions in larger text.
    pub large_definitions: bool,
    /// The language to translate into; None until the reader chooses one.
    pub translate_language: Option<String>,
    /// The translation service chosen. Without a DeepL key Google answers.
    pub translate_provider: TranslationProvider,
    /// Move to the newest position on another device by itself, when the
    /// server can say which position that is. A phone setting: the Kindle
    /// has no such switch.
    pub sync_auto: bool,
    /// Sync reading and listening positions with the signed-in Storyteller server.
    pub storyteller_sync: bool,
    /// Count listening time toward a time goal.
    pub count_listening_in_goal: bool,
    /// The speed of books without their own, 0.5–3.0.
    pub playback_speed: f32,
    /// Skip over silences while playing.
    pub skip_silence: bool,
    /// Play louder than the phone's volume allows.
    pub volume_boost: bool,
    /// Let the phone's audio chip decode audiobooks while the screen is off.
    pub audio_offload: bool,
    /// The most a resume after a pause rewinds, 2–15 seconds; 0 is off.
    pub auto_rewind_secs: u32,
    /// The skip-back button's step, 5–60 seconds.
    pub skip_back_secs: u32,
    /// The skip-forward button's step, 5–60 seconds.
    pub skip_forward_secs: u32,
    /// Shaking the phone extends the sleep timer as it runs out.
    pub sleep_shake_extend: bool,
    /// Color the player after the book's cover.
    pub player_cover_color: bool,
    /// Double-tap a sentence of a readaloud to play from there, while the
    /// player has the book.
    pub readaloud_double_tap: bool,
    /// How a readaloud marks the spoken sentence.
    pub readaloud_highlight: ReadaloudHighlight,
    /// The color of that mark; None is the app's accent.
    pub readaloud_color: Option<crate::reader::HighlightColor>,
    /// How long it slides to the next sentence, 0–1500 ms; 0 is not at all.
    pub readaloud_motion_ms: u32,
    /// The kind of book the Library shows.
    pub library_media: crate::library::LibraryMediaFilter,
}

/// The reading settings a Reset covers: the Text settings, the reading paper
/// for both the app's light and dark modes, brightness, Page layout and the
/// reader's turn and screen choices. App appearance, language, library, sync
/// and goal settings are not part of it, and neither are a book's own choices
/// (direction, exclusions, per-book PDF view), which live in `books/<id>.json`.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ReadingSettings {
    pub typography: TypographySettings,
    pub page_layout: PageLayoutSettings,
    pub theme: Theme,
    pub theme_dark: Theme,
    pub brightness: u32,
    pub tap_zones: TapZone,
    pub bookmark_corner: bool,
    pub page_animation: bool,
    pub rotation: Rotation,
    pub keep_screen_on: bool,
    pub volume_buttons: bool,
    pub hide_notes: bool,
    pub skip_hidden: bool,
    pub progress_scope: ProgressScope,
    pub page_numbers: PageNumberSource,
    pub fixed_view: FixedPageView,
    pub highlight: HighlightMark,
}

/// What a reading-settings reset changed, for Undo: the covered settings as
/// they were before it. Undo restores only fields the reset changed whose
/// current value is still the fresh-install default.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ReadingReset {
    /// Names this reset; a newer reset makes an older record do nothing.
    pub id: u64,
    pub before: ReadingSettings,
}

impl ReadingSettings {
    /// The covered fields of `file`, as they stand.
    fn of(file: &SettingsFile) -> Self {
        Self {
            typography: TypographySettings::from(&file.typography),
            page_layout: PageLayoutSettings::from(&file.page_layout),
            theme: file.theme,
            theme_dark: file.theme_dark,
            brightness: file.brightness,
            tap_zones: file.tap_zones,
            bookmark_corner: file.bookmark_corner,
            page_animation: file.page_animation,
            rotation: file.rotation,
            keep_screen_on: file.keep_screen_on,
            volume_buttons: file.volume_buttons,
            hide_notes: file.hide_notes,
            skip_hidden: file.skip_hidden,
            progress_scope: file.progress_scope,
            page_numbers: file.page_numbers,
            fixed_view: file.fixed_view,
            highlight: HighlightMark::from_core(file.highlight),
        }
    }

    /// Puts back the fields the reset changed whose current value is still the
    /// fresh default; true when it changed anything. Contrast is not covered.
    fn restore(&self, file: &mut SettingsFile) -> bool {
        let defaults = SettingsFile::new_install(false);
        let mut changed = false;
        {
            let t = &mut file.typography;
            let d = &defaults.typography;
            let b = &self.typography;
            restore_field(&mut changed, &mut t.font, &b.font, &d.font);
            restore_field(&mut changed, &mut t.size_pt, &b.size_pt, &d.size_pt);
            restore_field(&mut changed, &mut t.weight, &b.weight, &d.weight);
            restore_field(&mut changed, &mut t.line_spacing, &b.line_spacing, &d.line_spacing);
            restore_field(&mut changed, &mut t.word_spacing, &b.word_spacing, &d.word_spacing);
            // One control sets both, so a later choice there keeps both.
            let mut style = (t.paragraphs, t.spaced_indent);
            let before = (b.paragraphs.into(), b.spaced_indent);
            restore_field(&mut changed, &mut style, &before, &(d.paragraphs, d.spaced_indent));
            (t.paragraphs, t.spaced_indent) = style;
            restore_field(&mut changed, &mut t.paragraph_spacing, &b.paragraph_spacing, &d.paragraph_spacing);
            restore_field(&mut changed, &mut t.alignment, &b.alignment.into(), &d.alignment);
            restore_field(&mut changed, &mut t.hyphenate, &b.hyphenate, &d.hyphenate);
            restore_field(&mut changed, &mut t.book_styles, &b.book_styles, &d.book_styles);
            restore_field(&mut changed, &mut t.book_margins, &b.book_margins, &d.book_margins);
        }
        {
            let p = &mut file.page_layout;
            let d = &defaults.page_layout;
            let b = &self.page_layout;
            restore_field(&mut changed, &mut p.top, &b.top.to_core(), &d.top);
            restore_field(&mut changed, &mut p.bottom, &b.bottom.to_core(), &d.bottom);
            // The progress bar's style is one control over both.
            let mut bar = (p.progress, p.chapter_marks);
            let before = (b.progress.into(), b.chapter_marks);
            restore_field(&mut changed, &mut bar, &before, &(d.progress, d.chapter_marks));
            (p.progress, p.chapter_marks) = bar;
            restore_field(&mut changed, &mut p.two_pages, &b.two_pages, &d.two_pages);
            restore_field(&mut changed, &mut p.margins.sides, &b.margins_sides, &d.margins.sides);
            restore_field(&mut changed, &mut p.margins.top, &b.margins_top, &d.margins.top);
            restore_field(&mut changed, &mut p.margins.bottom, &b.margins_bottom, &d.margins.bottom);
        }
        restore_field(&mut changed, &mut file.theme, &self.theme, &defaults.theme);
        restore_field(&mut changed, &mut file.theme_dark, &self.theme_dark, &defaults.theme_dark);
        restore_field(&mut changed, &mut file.brightness, &self.brightness, &defaults.brightness);
        restore_field(&mut changed, &mut file.tap_zones, &self.tap_zones, &defaults.tap_zones);
        restore_field(&mut changed, &mut file.bookmark_corner, &self.bookmark_corner, &defaults.bookmark_corner);
        restore_field(&mut changed, &mut file.page_animation, &self.page_animation, &defaults.page_animation);
        restore_field(&mut changed, &mut file.rotation, &self.rotation, &defaults.rotation);
        restore_field(&mut changed, &mut file.keep_screen_on, &self.keep_screen_on, &defaults.keep_screen_on);
        restore_field(&mut changed, &mut file.volume_buttons, &self.volume_buttons, &defaults.volume_buttons);
        restore_field(&mut changed, &mut file.hide_notes, &self.hide_notes, &defaults.hide_notes);
        restore_field(&mut changed, &mut file.skip_hidden, &self.skip_hidden, &defaults.skip_hidden);
        restore_field(&mut changed, &mut file.progress_scope, &self.progress_scope, &defaults.progress_scope);
        restore_field(&mut changed, &mut file.page_numbers, &self.page_numbers, &defaults.page_numbers);
        restore_field(&mut changed, &mut file.fixed_view, &self.fixed_view, &defaults.fixed_view);
        restore_field(&mut changed, &mut file.highlight, &self.highlight.to_core(), &defaults.highlight);
        changed
    }
}

/// The Phase 14 Undo rule: a field the reset changed goes back only while its
/// current value is still the one the reset left there.
fn restore_field<T: PartialEq + Clone>(changed: &mut bool, current: &mut T, before: &T, after: &T) {
    if before != after && *current == *after {
        *current = before.clone();
        *changed = true;
    }
}

/// Puts the covered reading settings back to the fresh install's, keeping
/// contrast (the prototype has no control for it) and everything a reset
/// doesn't cover.
fn apply_reading_defaults(file: &mut SettingsFile) {
    let defaults = SettingsFile::new_install(false);
    {
        let t = &mut file.typography;
        let d = &defaults.typography;
        t.font = d.font.clone();
        t.size_pt = d.size_pt;
        t.weight = d.weight;
        t.line_spacing = d.line_spacing;
        t.word_spacing = d.word_spacing;
        t.paragraphs = d.paragraphs;
        t.spaced_indent = d.spaced_indent;
        t.paragraph_spacing = d.paragraph_spacing;
        t.alignment = d.alignment;
        t.hyphenate = d.hyphenate;
        t.book_styles = d.book_styles;
        t.book_margins = d.book_margins;
    }
    file.page_layout = defaults.page_layout;
    file.theme = defaults.theme;
    file.theme_dark = defaults.theme_dark;
    file.brightness = defaults.brightness;
    file.tap_zones = defaults.tap_zones;
    file.bookmark_corner = defaults.bookmark_corner;
    file.page_animation = defaults.page_animation;
    file.rotation = defaults.rotation;
    file.keep_screen_on = defaults.keep_screen_on;
    file.volume_buttons = defaults.volume_buttons;
    file.hide_notes = defaults.hide_notes;
    file.skip_hidden = defaults.skip_hidden;
    file.progress_scope = defaults.progress_scope;
    file.page_numbers = defaults.page_numbers;
    file.fixed_view = defaults.fixed_view;
    file.highlight = defaults.highlight;
}

/// One setting's range, step and fresh-install default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SettingLimits {
    pub min: i32,
    pub max: i32,
    pub step: i32,
    /// From `coarse_from` up, steps of `coarse_step` instead.
    pub coarse_from: i32,
    pub coarse_step: i32,
    pub default: i32,
}

/// The engine's ranges, steps and fresh-install defaults for the phone's text
/// settings, so Kotlin doesn't keep its own bounds.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct TextSettingsLimits {
    pub size: SettingLimits,
    pub weight: SettingLimits,
    pub line_spacing: SettingLimits,
    pub word_spacing: SettingLimits,
    pub paragraph_spacing: SettingLimits,
    pub brightness: SettingLimits,
    /// The fresh install's typeface.
    pub default_font: String,
}

/// The ranges, steps and fresh-install defaults of the phone's text settings:
/// the engine's for typography, the phone's own for brightness. The size
/// limits (`size`) are in half points (12..96 = 6..48 pt, step 1, coarse
/// from 48 step 2), unlike the other settings' whole units.
#[uniffi::export]
pub fn text_settings_limits() -> TextSettingsLimits {
    let defaults = SettingsFile::new_install(false);
    let t = &defaults.typography;
    let limits = |steps: Steps, default: i32| SettingLimits {
        min: steps.min,
        max: steps.max,
        step: steps.step,
        coarse_from: steps.coarse_from,
        coarse_step: steps.coarse_step,
        default,
    };
    TextSettingsLimits {
        size: limits(Typography::SIZE_HALF_PT, (t.size_pt * 2.0).round() as i32),
        weight: limits(Typography::WEIGHT, t.weight),
        line_spacing: limits(Typography::LINE_SPACING, t.line_spacing),
        word_spacing: limits(Typography::WORD_SPACING, t.word_spacing),
        paragraph_spacing: limits(Typography::PARAGRAPH_SPACING, t.paragraph_spacing),
        brightness: limits(BRIGHTNESS, defaults.brightness as i32),
        default_font: t.font.clone(),
    }
}

/// The file's shape: core settings plus phone-only fields. Unknown top-level
/// keys stay in `extra` and are written back unchanged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SettingsFile {
    pub typography: Typography,
    pub page_layout: PageLayout,
    /// Reading brightness in percent (25–100): the dimmer over the page.
    pub brightness: u32,
    /// Shared view defaults for PDFs and comics not customized per book.
    pub fixed_view: FixedPageView,
    pub tap_zones: TapZone,
    pub theme: Theme,
    pub theme_dark: Theme,
    pub app_palette: AppearancePalette,
    pub app_mode: AppearanceMode,
    pub animations: Animations,
    pub language: String,
    pub crash_reports: bool,
    pub first_launch_done: bool,
    pub first_launch_step: Option<FirstLaunchStep>,
    pub show_reading_stats: bool,
    pub collection_previews: CollectionPreviews,
    pub stretch_covers: bool,
    pub series_badges: bool,
    pub format_badges: bool,
    pub bookmark_corner: bool,
    pub page_animation: bool,
    pub rotation: Rotation,
    pub keep_screen_on: bool,
    pub volume_buttons: bool,
    pub hide_notes: bool,
    pub skip_hidden: bool,
    pub progress_scope: ProgressScope,
    pub page_numbers: PageNumberSource,
    /// Characters per generated book page; the Kindle's default.
    pub page_chars: u32,
    pub progress_sync: SyncConfig,
    /// Move to the newest position on another device by itself, when the
    /// server can say which position that is. Beside progress sync but not
    /// part of the core's config: the Kindle has no such switch.
    pub sync_auto: bool,
    /// Sync was turned off with its switch, so *Test connection* leaves it off.
    /// Written with `progress_sync.on`.
    pub sync_turned_off: bool,
    /// The Storyteller server signed in to last. It stays when signed out, and
    /// the token for it is in the secrets.
    pub storyteller_address: String,
    /// Sync reading and listening positions with the signed-in Storyteller server.
    pub storyteller_sync: bool,
    /// What the daily reading goal counts, with the Kindle's key names; the
    /// other kind's value is kept. Read and written by `Stats`.
    pub daily_goal_kind: GoalKind,
    pub daily_reading_goal_mins: u32,
    pub daily_reading_goal_pages: u32,
    /// What a new highlight saves with; the phone's `Settings::highlight`.
    pub highlight: Mark,
    pub large_definitions: bool,
    /// The language to translate into, unset until the reader chooses one, and
    /// the service to ask; the Kindle's key names.
    pub translate_language: Option<String>,
    pub translate_provider: Provider,
    // The audio settings, as [`PhoneSettings`] describes them.
    pub count_listening_in_goal: bool,
    pub playback_speed: f32,
    pub skip_silence: bool,
    pub volume_boost: bool,
    pub audio_offload: bool,
    pub auto_rewind_secs: u32,
    pub skip_back_secs: u32,
    pub skip_forward_secs: u32,
    pub sleep_shake_extend: bool,
    pub player_cover_color: bool,
    pub readaloud_double_tap: bool,
    pub readaloud_highlight: ReadaloudHighlight,
    pub readaloud_color: Option<Color>,
    #[serde(deserialize_with = "saved_motion_ms")]
    pub readaloud_motion: u32,
    pub library_media: crate::library::LibraryMediaFilter,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
    /// The file as read has old secrets, among them any that don't parse.
    #[serde(skip)]
    has_secrets: bool,
}

/// The Kindle's name for its DeepL key; the phone never had a field for it.
const DEEPL_KEY: &str = "deepl_api_key";

/// Whether the raw fields hold a secret, valid or not.
fn holds_secrets(fields: &Map<String, Value>) -> bool {
    fn is_set(value: &Value) -> bool {
        match value {
            Value::Null => false,
            Value::String(text) => !text.is_empty(),
            Value::Array(values) => values.iter().any(is_set),
            Value::Object(fields) => fields.values().any(is_set),
            Value::Bool(_) | Value::Number(_) => true,
        }
    }
    let sync = fields.get("progress_sync");
    let logins = ["username", "key", "readest"].into_iter().filter_map(|name| sync?.get(name));
    fields.get(DEEPL_KEY).into_iter().chain(logins).any(is_set)
}

/// The typeface [`Default`] and the engine keep, which a file without one reads as.
pub(crate) const DEFAULT_BOOK_FONT: &str = "Lora";
/// A new install's typeface, and the one a reading reset goes back to.
const NEW_INSTALL_FONT: &str = "Literata";
/// A new install's text size. [`Default`] keeps the core's, which suits an e-reader's larger page.
const NEW_INSTALL_SIZE_PT: f32 = 7.0;

impl SettingsFile {
    /// What a phone with no settings file starts with, and what a reading
    /// reset goes back to. [`Default`] keeps the older values, which a saved
    /// file's missing and invalid keys read as, so an update never moves the
    /// pages of a book someone is reading.
    pub(crate) fn new_install(default_crash_reports: bool) -> Self {
        let mut settings = Self::default();
        settings.typography.font = NEW_INSTALL_FONT.into();
        settings.typography.size_pt = NEW_INSTALL_SIZE_PT;
        settings.typography.book_margins = false;
        settings.page_layout.margins = Margins { sides: 3, top: 3, bottom: 7 };
        settings.page_numbers = PageNumberSource::Book;
        settings.hide_notes = true;
        settings.volume_buttons = true;
        settings.stretch_covers = true;
        settings.app_palette = AppearancePalette::Github;
        // The dark page matches the app around it. Light already does, and unlike
        // GitHub Light it keeps the book's own colours.
        settings.theme_dark = Theme::GithubDark;
        settings.first_launch_step = Some(FirstLaunchStep::Welcome);
        settings.crash_reports = default_crash_reports;
        settings
    }
}

impl Default for SettingsFile {
    fn default() -> Self {
        Self {
            typography: Typography { font: DEFAULT_BOOK_FONT.into(), ..Typography::default() },
            page_layout: phone_page_layout(),
            brightness: MAX_BRIGHTNESS,
            fixed_view: FixedPageView::default(),
            tap_zones: TapZone::default(),
            theme: Theme::Light,
            theme_dark: Theme::Dark,
            app_palette: AppearancePalette::default(),
            app_mode: AppearanceMode::default(),
            animations: Animations::default(),
            language: crate::strings::FOLLOW_PHONE.to_owned(),
            crash_reports: false,
            first_launch_done: false,
            first_launch_step: None,
            show_reading_stats: true,
            collection_previews: CollectionPreviews::Mosaics,
            stretch_covers: false,
            series_badges: true,
            format_badges: true,
            bookmark_corner: true,
            page_animation: true,
            rotation: Rotation::default(),
            keep_screen_on: true,
            volume_buttons: false,
            hide_notes: false,
            skip_hidden: false,
            progress_scope: ProgressScope::Book,
            page_numbers: PageNumberSource::Screen,
            page_chars: DEFAULT_PAGE_CHARS,
            progress_sync: SyncConfig::default(),
            sync_auto: false,
            sync_turned_off: false,
            storyteller_address: String::new(),
            storyteller_sync: true,
            daily_goal_kind: GoalKind::default(),
            daily_reading_goal_mins: 0,
            daily_reading_goal_pages: 0,
            highlight: Mark::default(),
            large_definitions: false,
            translate_language: None,
            translate_provider: Provider::default(),
            count_listening_in_goal: true,
            playback_speed: 1.0,
            skip_silence: false,
            volume_boost: false,
            audio_offload: false,
            auto_rewind_secs: 15,
            skip_back_secs: 10,
            skip_forward_secs: 10,
            sleep_shake_extend: false,
            player_cover_color: false,
            readaloud_double_tap: true,
            readaloud_highlight: ReadaloudHighlight::Tint,
            readaloud_color: None,
            readaloud_motion: DEFAULT_MOTION_MS,
            library_media: crate::library::LibraryMediaFilter::All,
            extra: Map::new(),
            has_secrets: false,
        }
    }
}

/// The phone's page layout: no running title, Chapter and Chapter time in the
/// footer, a thin whole-book line, and 7 mm on every side.
fn phone_page_layout() -> PageLayout {
    PageLayout {
        top: Bar { on: false, slots: [None, None, None] },
        bottom: Bar { on: true, slots: [Some(CoreBarItem::ChapterTitle), None, Some(CoreBarItem::TimeLeftChapter)] },
        progress: ProgressLine::Bottom,
        chapter_marks: false,
        two_pages: false,
        text_to_footer: false,
        margins: Margins { sides: 7, top: 7, bottom: 7 },
        standalone_line: true,
    }
}

impl SettingsFile {
    /// Moves every secret out of the settings, with the usernames that belong
    /// to them.
    fn take_secrets(&mut self) -> Secrets {
        self.has_secrets = false;
        let deepl_key = self.extra.remove(DEEPL_KEY);
        let deepl_key = deepl_key.as_ref().and_then(Value::as_str);
        let sync = &mut self.progress_sync;
        Secrets {
            deepl_key: deepl_key.and_then(|key| parse_deepl_key(key).ok().flatten()),
            sync: SyncLogins {
                username: std::mem::take(&mut sync.username),
                key: std::mem::take(&mut sync.key),
                server: String::new(),
                readest: std::mem::take(&mut sync.readest),
            },
            storyteller: Default::default(),
        }
    }

    /// The reading theme for the app's current light or dark (including black) mode.
    pub(crate) fn reading_theme(&self, app_dark: bool) -> Theme {
        if app_dark { self.theme_dark } else { self.theme }
    }

    pub(crate) fn normalize(mut self) -> Self {
        self.typography.normalize();
        self.page_layout.normalize();
        self.language = if self.language.trim().eq_ignore_ascii_case(crate::strings::FOLLOW_PHONE) {
            crate::strings::FOLLOW_PHONE.to_owned()
        } else {
            crate::strings::normalize_code(&self.language).to_owned()
        };
        self.daily_reading_goal_mins = self.daily_reading_goal_mins.min(crate::stats::MAX_GOAL_MINS);
        self.daily_reading_goal_pages = self.daily_reading_goal_pages.min(crate::stats::MAX_GOAL_PAGES);
        self.page_chars = self.page_chars.clamp(MIN_PAGE_CHARS, MAX_PAGE_CHARS);
        self.brightness = BRIGHTNESS.clamp(self.brightness as i32) as u32;
        self.fixed_view = self.fixed_view.normalize();
        self.translate_language = self.translate_language.as_deref().and_then(translate::language).map(str::to_owned);
        // What is no speed at all reads as the normal one.
        self.playback_speed = if self.playback_speed.is_finite() && self.playback_speed > 0.0 {
            self.playback_speed.clamp(*SPEEDS.start(), *SPEEDS.end())
        } else {
            1.0
        };
        if self.auto_rewind_secs > 0 {
            self.auto_rewind_secs = self.auto_rewind_secs.clamp(*REWIND_SECS.start(), *REWIND_SECS.end());
        }
        self.skip_back_secs = self.skip_back_secs.clamp(*SKIP_SECS.start(), *SKIP_SECS.end());
        self.skip_forward_secs = self.skip_forward_secs.clamp(*SKIP_SECS.start(), *SKIP_SECS.end());
        self.readaloud_motion = self.readaloud_motion.clamp(*MOTION_MS.start(), *MOTION_MS.end());
        self
    }
}

impl From<&SettingsFile> for PhoneSettings {
    fn from(settings: &SettingsFile) -> Self {
        Self {
            typography: TypographySettings::from(&settings.typography),
            page_layout: PageLayoutSettings::from(&settings.page_layout),
            tap_zones: settings.tap_zones,
            theme: settings.theme,
            theme_dark: settings.theme_dark,
            app_palette: settings.app_palette,
            app_mode: settings.app_mode,
            animations: settings.animations,
            language: settings.language.clone(),
            crash_reports: settings.crash_reports,
            first_launch_done: settings.first_launch_done,
            first_launch_step: settings.first_launch_step,
            show_reading_stats: settings.show_reading_stats,
            collection_previews: settings.collection_previews,
            stretch_covers: settings.stretch_covers,
            series_badges: settings.series_badges,
            format_badges: settings.format_badges,
            bookmark_corner: settings.bookmark_corner,
            page_animation: settings.page_animation,
            rotation: settings.rotation,
            keep_screen_on: settings.keep_screen_on,
            volume_buttons: settings.volume_buttons,
            hide_notes: settings.hide_notes,
            skip_hidden: settings.skip_hidden,
            progress_scope: settings.progress_scope,
            page_numbers: settings.page_numbers,
            brightness: settings.brightness,
            fixed_view: settings.fixed_view,
            highlight: HighlightMark::from_core(settings.highlight),
            large_definitions: settings.large_definitions,
            translate_language: settings.translate_language.clone(),
            translate_provider: settings.translate_provider.into(),
            sync_auto: settings.sync_auto,
            storyteller_sync: settings.storyteller_sync,
            count_listening_in_goal: settings.count_listening_in_goal,
            playback_speed: settings.playback_speed,
            skip_silence: settings.skip_silence,
            volume_boost: settings.volume_boost,
            audio_offload: settings.audio_offload,
            auto_rewind_secs: settings.auto_rewind_secs,
            skip_back_secs: settings.skip_back_secs,
            skip_forward_secs: settings.skip_forward_secs,
            sleep_shake_extend: settings.sleep_shake_extend,
            player_cover_color: settings.player_cover_color,
            readaloud_double_tap: settings.readaloud_double_tap,
            readaloud_highlight: settings.readaloud_highlight,
            readaloud_color: settings.readaloud_color.map(Into::into),
            readaloud_motion_ms: settings.readaloud_motion,
            library_media: settings.library_media,
        }
    }
}

impl SettingsFile {
    pub(crate) fn apply(&mut self, settings: &PhoneSettings) {
        self.typography = settings.typography.to_core();
        self.page_layout.top = settings.page_layout.top.to_core();
        self.page_layout.bottom = settings.page_layout.bottom.to_core();
        self.page_layout.progress = settings.page_layout.progress.into();
        self.page_layout.chapter_marks = settings.page_layout.chapter_marks;
        self.page_layout.two_pages = settings.page_layout.two_pages;
        self.page_layout.margins.sides = settings.page_layout.margins_sides;
        self.page_layout.margins.top = settings.page_layout.margins_top;
        self.page_layout.margins.bottom = settings.page_layout.margins_bottom;
        self.tap_zones = settings.tap_zones;
        self.theme = settings.theme;
        self.theme_dark = settings.theme_dark;
        self.app_palette = settings.app_palette;
        self.app_mode = settings.app_mode;
        self.animations = settings.animations;
        self.language = settings.language.clone();
        self.crash_reports = settings.crash_reports;
        self.first_launch_done = settings.first_launch_done;
        self.first_launch_step = settings.first_launch_step;
        self.show_reading_stats = settings.show_reading_stats;
        self.collection_previews = settings.collection_previews;
        self.stretch_covers = settings.stretch_covers;
        self.series_badges = settings.series_badges;
        self.format_badges = settings.format_badges;
        self.bookmark_corner = settings.bookmark_corner;
        self.page_animation = settings.page_animation;
        self.rotation = settings.rotation;
        self.keep_screen_on = settings.keep_screen_on;
        self.volume_buttons = settings.volume_buttons;
        self.hide_notes = settings.hide_notes;
        self.skip_hidden = settings.skip_hidden;
        self.progress_scope = settings.progress_scope;
        self.page_numbers = settings.page_numbers;
        self.brightness = settings.brightness;
        self.fixed_view = settings.fixed_view;
        self.highlight = settings.highlight.to_core();
        self.large_definitions = settings.large_definitions;
        self.translate_language = settings.translate_language.clone();
        self.translate_provider = settings.translate_provider.into();
        self.sync_auto = settings.sync_auto;
        // Not storyteller_sync: its switch writes it here, and Kotlin's copy goes stale.
        self.count_listening_in_goal = settings.count_listening_in_goal;
        self.playback_speed = settings.playback_speed;
        self.skip_silence = settings.skip_silence;
        self.volume_boost = settings.volume_boost;
        self.audio_offload = settings.audio_offload;
        self.auto_rewind_secs = settings.auto_rewind_secs;
        self.skip_back_secs = settings.skip_back_secs;
        self.skip_forward_secs = settings.skip_forward_secs;
        self.sleep_shake_extend = settings.sleep_shake_extend;
        self.player_cover_color = settings.player_cover_color;
        self.readaloud_double_tap = settings.readaloud_double_tap;
        self.readaloud_highlight = settings.readaloud_highlight;
        self.readaloud_color = settings.readaloud_color.map(Into::into);
        self.readaloud_motion = settings.readaloud_motion_ms;
        self.library_media = settings.library_media;
    }
}

const DEFAULT_PAGE_CHARS: u32 = 1_800;
const MIN_PAGE_CHARS: u32 = 500;
const MAX_PAGE_CHARS: u32 = 5_000;

/// Reading brightness in percent, 25–100; the fresh install starts at the top.
const BRIGHTNESS: Steps = Steps::new(25, 100, 1);
const MAX_BRIGHTNESS: u32 = BRIGHTNESS.max as u32;

const KNOWN_KEYS: [&str; 56] = [
    "typography",
    "page_layout",
    "brightness",
    "fixed_view",
    "tap_zones",
    "theme",
    "theme_dark",
    "app_palette",
    "app_mode",
    "animations",
    "language",
    "crash_reports",
    "first_launch_done",
    "first_launch_step",
    "show_reading_stats",
    "collection_previews",
    "stretch_covers",
    "series_badges",
    "format_badges",
    "bookmark_corner",
    "page_animation",
    "rotation",
    "keep_screen_on",
    "volume_buttons",
    "hide_notes",
    "skip_hidden",
    "progress_scope",
    "page_numbers",
    "page_chars",
    "progress_sync",
    "sync_auto",
    "sync_turned_off",
    "storyteller_address",
    "storyteller_sync",
    "daily_goal_kind",
    "daily_reading_goal_mins",
    "daily_reading_goal_pages",
    "highlight",
    "large_definitions",
    "translate_language",
    "translate_provider",
    "count_listening_in_goal",
    "playback_speed",
    "skip_silence",
    "volume_boost",
    "audio_offload",
    "auto_rewind_secs",
    "skip_back_secs",
    "skip_forward_secs",
    "sleep_shake_extend",
    "player_cover_color",
    "readaloud_double_tap",
    "readaloud_highlight",
    "readaloud_color",
    "readaloud_motion",
    "library_media",
];

/// Without a file, only a new install ([`installed_before`]) gets
/// [`SettingsFile::new_install`].
///
/// Reads settings field by field when the whole file doesn't parse, keeping
/// unknown top-level keys so a newer phone's settings survive a rollback.
pub(crate) fn read_settings(path: &std::path::Path, default_crash_reports: bool) -> anyhow::Result<SettingsFile> {
    let Some(mut fields) = read_to_edit::<Map<String, Value>>(path)? else {
        // A broken file was set aside just now or earlier, or stays in a
        // frozen data folder; the books of a restored backup count too.
        let before = installed_before(path.parent().unwrap_or(path))?;
        return Ok(if before { SettingsFile::default() } else { SettingsFile::new_install(default_crash_reports) });
    };
    // Removed settings, which would otherwise be kept in `extra`.
    for removed in ["definition_position", "readaloud_docked_bar"] {
        fields.remove(removed);
    }
    let has_secrets = holds_secrets(&fields);
    let has_theme = fields.contains_key("theme");
    let has_theme_dark = fields.contains_key("theme_dark");
    match serde_json::from_value::<SettingsFile>(Value::Object(fields.clone())) {
        Ok(mut settings) => {
            // Existing files saved one theme before dark mode got its own: copy it to both.
            if !has_theme_dark && has_theme {
                settings.theme_dark = settings.theme;
            }
            settings.has_secrets = has_secrets;
            Ok(settings)
        }
        Err(e) => {
            log::warn!("ignoring invalid {}: {e}", path.display());
            let mut settings = SettingsFile::default();
            let mut extra = Map::new();
            let mut theme_parsed = false;
            for (key, value) in fields {
                let known = KNOWN_KEYS.contains(&key.as_str());
                let parsed = match key.as_str() {
                    "typography" => serde_json::from_value(value.clone()).map(|v| settings.typography = v).is_ok(),
                    "page_layout" => serde_json::from_value(value.clone()).map(|v| settings.page_layout = v).is_ok(),
                    "brightness" => serde_json::from_value(value.clone()).map(|v| settings.brightness = v).is_ok(),
                    "fixed_view" => serde_json::from_value(value.clone()).map(|v| settings.fixed_view = v).is_ok(),
                    "tap_zones" => serde_json::from_value(value.clone()).map(|v| settings.tap_zones = v).is_ok(),
                    "theme" => {
                        let ok = serde_json::from_value(value.clone()).map(|v| settings.theme = v).is_ok();
                        theme_parsed = ok;
                        ok
                    }
                    "theme_dark" => serde_json::from_value(value.clone()).map(|v| settings.theme_dark = v).is_ok(),
                    "app_palette" => serde_json::from_value(value.clone()).map(|v| settings.app_palette = v).is_ok(),
                    "app_mode" => serde_json::from_value(value.clone()).map(|v| settings.app_mode = v).is_ok(),
                    "animations" => serde_json::from_value(value.clone()).map(|v| settings.animations = v).is_ok(),
                    "language" => serde_json::from_value(value.clone()).map(|v| settings.language = v).is_ok(),
                    "crash_reports" => {
                        serde_json::from_value(value.clone()).map(|v| settings.crash_reports = v).is_ok()
                    }
                    "first_launch_done" => {
                        serde_json::from_value(value.clone()).map(|v| settings.first_launch_done = v).is_ok()
                    }
                    "first_launch_step" => {
                        serde_json::from_value(value.clone()).map(|v| settings.first_launch_step = v).is_ok()
                    }
                    "show_reading_stats" => {
                        serde_json::from_value(value.clone()).map(|v| settings.show_reading_stats = v).is_ok()
                    }
                    "collection_previews" => {
                        serde_json::from_value(value.clone()).map(|v| settings.collection_previews = v).is_ok()
                    }
                    "stretch_covers" => {
                        serde_json::from_value(value.clone()).map(|v| settings.stretch_covers = v).is_ok()
                    }
                    "series_badges" => {
                        serde_json::from_value(value.clone()).map(|v| settings.series_badges = v).is_ok()
                    }
                    "format_badges" => {
                        serde_json::from_value(value.clone()).map(|v| settings.format_badges = v).is_ok()
                    }
                    "bookmark_corner" => {
                        serde_json::from_value(value.clone()).map(|v| settings.bookmark_corner = v).is_ok()
                    }
                    "page_animation" => {
                        serde_json::from_value(value.clone()).map(|v| settings.page_animation = v).is_ok()
                    }
                    "rotation" => serde_json::from_value(value.clone()).map(|v| settings.rotation = v).is_ok(),
                    "keep_screen_on" => {
                        serde_json::from_value(value.clone()).map(|v| settings.keep_screen_on = v).is_ok()
                    }
                    "volume_buttons" => {
                        serde_json::from_value(value.clone()).map(|v| settings.volume_buttons = v).is_ok()
                    }
                    "hide_notes" => serde_json::from_value(value.clone()).map(|v| settings.hide_notes = v).is_ok(),
                    "skip_hidden" => serde_json::from_value(value.clone()).map(|v| settings.skip_hidden = v).is_ok(),
                    "progress_scope" => {
                        serde_json::from_value(value.clone()).map(|v| settings.progress_scope = v).is_ok()
                    }
                    "page_numbers" => serde_json::from_value(value.clone()).map(|v| settings.page_numbers = v).is_ok(),
                    "page_chars" => serde_json::from_value(value.clone()).map(|v| settings.page_chars = v).is_ok(),
                    "daily_goal_kind" => {
                        serde_json::from_value(value.clone()).map(|v| settings.daily_goal_kind = v).is_ok()
                    }
                    "daily_reading_goal_mins" => {
                        serde_json::from_value(value.clone()).map(|v| settings.daily_reading_goal_mins = v).is_ok()
                    }
                    "daily_reading_goal_pages" => {
                        serde_json::from_value(value.clone()).map(|v| settings.daily_reading_goal_pages = v).is_ok()
                    }
                    "progress_sync" => {
                        serde_json::from_value(value.clone()).map(|v| settings.progress_sync = v).is_ok()
                    }
                    "highlight" => serde_json::from_value(value.clone()).map(|v| settings.highlight = v).is_ok(),
                    "large_definitions" => {
                        serde_json::from_value(value.clone()).map(|v| settings.large_definitions = v).is_ok()
                    }
                    "translate_language" => {
                        serde_json::from_value(value.clone()).map(|v| settings.translate_language = v).is_ok()
                    }
                    "translate_provider" => {
                        serde_json::from_value(value.clone()).map(|v| settings.translate_provider = v).is_ok()
                    }
                    "sync_auto" => serde_json::from_value(value.clone()).map(|v| settings.sync_auto = v).is_ok(),
                    "count_listening_in_goal" => {
                        serde_json::from_value(value.clone()).map(|v| settings.count_listening_in_goal = v).is_ok()
                    }
                    "playback_speed" => {
                        serde_json::from_value(value.clone()).map(|v| settings.playback_speed = v).is_ok()
                    }
                    "skip_silence" => serde_json::from_value(value.clone()).map(|v| settings.skip_silence = v).is_ok(),
                    "volume_boost" => serde_json::from_value(value.clone()).map(|v| settings.volume_boost = v).is_ok(),
                    "audio_offload" => {
                        serde_json::from_value(value.clone()).map(|v| settings.audio_offload = v).is_ok()
                    }
                    "auto_rewind_secs" => {
                        serde_json::from_value(value.clone()).map(|v| settings.auto_rewind_secs = v).is_ok()
                    }
                    "skip_back_secs" => {
                        serde_json::from_value(value.clone()).map(|v| settings.skip_back_secs = v).is_ok()
                    }
                    "skip_forward_secs" => {
                        serde_json::from_value(value.clone()).map(|v| settings.skip_forward_secs = v).is_ok()
                    }
                    "sleep_shake_extend" => {
                        serde_json::from_value(value.clone()).map(|v| settings.sleep_shake_extend = v).is_ok()
                    }
                    "player_cover_color" => {
                        serde_json::from_value(value.clone()).map(|v| settings.player_cover_color = v).is_ok()
                    }
                    "readaloud_double_tap" => {
                        serde_json::from_value(value.clone()).map(|v| settings.readaloud_double_tap = v).is_ok()
                    }
                    "readaloud_highlight" => {
                        serde_json::from_value(value.clone()).map(|v| settings.readaloud_highlight = v).is_ok()
                    }
                    "readaloud_color" => {
                        serde_json::from_value(value.clone()).map(|v| settings.readaloud_color = v).is_ok()
                    }
                    "readaloud_motion" => saved_motion_ms(value.clone()).map(|v| settings.readaloud_motion = v).is_ok(),
                    "library_media" => {
                        serde_json::from_value(value.clone()).map(|v| settings.library_media = v).is_ok()
                    }
                    "sync_turned_off" => {
                        serde_json::from_value(value.clone()).map(|v| settings.sync_turned_off = v).is_ok()
                    }
                    "storyteller_address" => {
                        serde_json::from_value(value.clone()).map(|v| settings.storyteller_address = v).is_ok()
                    }
                    "storyteller_sync" => {
                        serde_json::from_value(value.clone()).map(|v| settings.storyteller_sync = v).is_ok()
                    }
                    _ => false,
                };
                if known {
                    if !parsed {
                        log::warn!("ignoring invalid setting {key} in {}", path.display());
                    }
                } else {
                    extra.insert(key, value);
                }
            }
            if !has_theme_dark && theme_parsed {
                settings.theme_dark = settings.theme;
            }
            settings.extra = extra;
            settings.has_secrets = has_secrets;
            Ok(settings)
        }
    }
}

/// [`read_settings`] for the running app. A new install's values are saved at
/// once: the first book record would otherwise make the next start read the
/// older ones.
fn read_and_keep(path: &std::path::Path, default_crash_reports: bool) -> anyhow::Result<SettingsFile> {
    let new = matches!(installed_before(path.parent().unwrap_or(path)), Ok(false));
    let settings = read_settings(path, default_crash_reports)?.normalize();
    if new && let Err(e) = atomic(path, &settings) {
        log::warn!("saving a new install's settings: {e:#}");
    }
    Ok(settings)
}

#[derive(Default)]
struct SavedLogins {
    sync: SyncLogins,
    storyteller: StorytellerLogin,
}

/// Phone settings cached and written under one lock, pushing [`CoreConfig`].
pub(crate) struct SavedSettings {
    default_crash_reports: bool,
    paths: Arc<CorePaths>,
    config: SharedConfig,
    cache: Mutex<Option<SettingsFile>>,
    write: Mutex<()>,
    saves: AtomicU64,
    /// Counts reading-settings resets, so an older Undo record does nothing.
    resets: AtomicU64,
    /// Progress sync's and Storyteller's logins, from the credential store.
    /// Taken inside `cache`.
    logins: Mutex<SavedLogins>,
    /// The credential store has every secret, so no save writes one.
    secrets_moved: AtomicBool,
}

impl SavedSettings {
    #[cfg(test)]
    pub(crate) fn load(paths: Arc<CorePaths>) -> Self {
        Self::load_with_defaults(paths, false)
    }

    pub(crate) fn load_with_defaults(paths: Arc<CorePaths>, default_crash_reports: bool) -> Self {
        let read = read_and_keep(&paths.data.join("settings.json"), default_crash_reports);
        let (settings, cached) = match read {
            Ok(settings) => (settings.clone(), Some(settings)),
            Err(e) => {
                log::error!("reading phone settings, using the defaults: {e:#}");
                (SettingsFile::default(), None)
            }
        };
        Self {
            default_crash_reports,
            config: SharedConfig::new(core_config(&paths, &settings, &SavedLogins::default())),
            paths,
            cache: Mutex::new(cached),
            write: Mutex::new(()),
            saves: AtomicU64::new(0),
            resets: AtomicU64::new(0),
            logins: Mutex::default(),
            secrets_moved: AtomicBool::new(false),
        }
    }

    /// Progress sync's and Storyteller's logins as the credential store has them now.
    pub(crate) fn set_logins(&self, sync: SyncLogins, storyteller: StorytellerLogin) {
        let cache = self.cache.lock_unpoisoned();
        *self.logins.lock_unpoisoned() = SavedLogins { sync, storyteller };
        if let Some(settings) = cache.as_ref() {
            self.push_config(settings);
        }
    }

    /// The secrets an older version left in the settings file.
    pub(crate) fn old_secrets(&self) -> anyhow::Result<Secrets> {
        Ok(self.to_edit()?.take_secrets())
    }

    /// The credential store has the secrets durably: removes them from the
    /// settings file, now or, when that fails, with the next save.
    pub(crate) fn forget_secrets(&self) {
        self.secrets_moved.store(true, Ordering::SeqCst);
        let removed = self.update_if(|file| {
            let had_secrets = file.has_secrets;
            !file.take_secrets().is_empty() || had_secrets
        });
        if let Err(e) = removed {
            log::error!("removing old logins from the phone settings: {e:#}");
        }
    }

    pub(crate) fn config(&self) -> SharedConfig {
        self.config.clone()
    }

    pub(crate) fn get(&self) -> SettingsFile {
        self.to_edit().unwrap_or_else(|e| {
            log::error!("reading phone settings, using the defaults: {e:#}");
            SettingsFile::default()
        })
    }

    /// Like [`Self::get`], but an error while the file can't be read: the UI
    /// must not take the defaults for the reader's settings and save them.
    pub(crate) fn read(&self) -> anyhow::Result<SettingsFile> {
        self.to_edit()
    }

    pub(crate) fn retry_unread(&self) {
        if self.cache.lock_unpoisoned().is_none() {
            let _ = self.to_edit();
        }
    }

    fn to_edit(&self) -> anyhow::Result<SettingsFile> {
        let mut slot = self.cache.lock_unpoisoned();
        if let Some(cached) = slot.as_ref() {
            return Ok(cached.clone());
        }
        let settings = read_and_keep(&self.paths.data.join("settings.json"), self.default_crash_reports)?;
        self.cache_settings(&mut slot, settings.clone());
        Ok(settings)
    }

    fn cache_settings(&self, cache: &mut Option<SettingsFile>, settings: SettingsFile) {
        self.push_config(&settings);
        *cache = Some(settings);
    }

    fn push_config(&self, settings: &SettingsFile) {
        self.config.set(core_config(&self.paths, settings, &self.logins.lock_unpoisoned()));
    }

    pub(crate) fn update(&self, edit: impl FnOnce(&mut SettingsFile)) -> anyhow::Result<(u64, u64)> {
        let _guard = self.write.lock_unpoisoned();
        let mut settings = self.to_edit()?;
        edit(&mut settings);
        self.write_locked(settings)
    }

    /// Like [`Self::update`], but writes only when `edit` reports a change.
    pub(crate) fn update_if(&self, edit: impl FnOnce(&mut SettingsFile) -> bool) -> anyhow::Result<bool> {
        let _guard = self.write.lock_unpoisoned();
        let mut settings = self.to_edit()?;
        if !edit(&mut settings) {
            return Ok(false);
        }
        self.write_locked(settings)?;
        Ok(true)
    }

    /// Resets the reading settings to the fresh-install defaults in one save,
    /// and returns what Undo needs.
    pub(crate) fn reset_reading(&self) -> anyhow::Result<ReadingReset> {
        let mut reset = None;
        self.update(|file| {
            let before = ReadingSettings::of(file);
            reset = Some(ReadingReset { id: self.resets.fetch_add(1, Ordering::SeqCst) + 1, before });
            apply_reading_defaults(file);
        })?;
        Ok(reset.expect("the reset edit ran"))
    }

    /// Undoes `reset`: restores only the fields it changed whose current
    /// value nothing has changed since. False when a newer reset has taken
    /// its place or nothing was left to restore.
    pub(crate) fn undo_reading(&self, reset: &ReadingReset) -> anyhow::Result<bool> {
        self.update_if(|file| self.resets.load(Ordering::SeqCst) == reset.id && reset.before.restore(file))
    }

    fn write_locked(&self, settings: SettingsFile) -> anyhow::Result<(u64, u64)> {
        let mut settings = settings.normalize();
        if self.secrets_moved.load(Ordering::SeqCst) {
            settings.take_secrets();
        }
        atomic(&self.paths.data.join("settings.json"), &settings)?;
        self.cache_settings(&mut self.cache.lock_unpoisoned(), settings);
        let before = self.saves.fetch_add(1, Ordering::Release);
        Ok((before, before + 1))
    }

    pub(crate) fn saves(&self) -> u64 {
        self.saves.load(Ordering::Acquire)
    }
}

/// What the core reads of phone settings. Sync's logins come only from the
/// credential store, never from the settings file.
fn core_config(paths: &CorePaths, settings: &SettingsFile, logins: &SavedLogins) -> CoreConfig {
    let (username, key) = logins.sync.typed_for(&settings.progress_sync);
    let readest = logins.sync.readest.clone();
    let storyteller_sync = (settings.storyteller_sync
        && !logins.storyteller.token.is_empty()
        && !logins.storyteller.server_id.is_empty()
        && logins.storyteller.address == settings.storyteller_address)
        .then(|| logins.storyteller.server_id.clone());
    CoreConfig {
        library_folders: paths.library_folders.clone(),
        // The phone imports books explicitly; every imported text file should
        // be listed, while the ignored names (README, LICENSE…) stay hidden.
        text_files: TextFiles { show: true, min_kb: 0 },
        // The phone has no store folder (`CorePaths::store_books`).
        show_store_books: false,
        allow_audio: true,
        stretch_covers: settings.stretch_covers,
        catalog_folder: None,
        progress_sync: SyncConfig { username, key, readest, ..settings.progress_sync.clone() },
        storyteller_sync,
        online: Default::default(),
    }
}

/// The settings API error wrapper.
pub(crate) fn settings_error(e: anyhow::Error) -> MobileError {
    MobileError::Io { message: format!("{e:#}") }
}
