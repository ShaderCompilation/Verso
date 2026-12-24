//! Laying books out ahead of time, as the book thread sees it. The app gives
//! the thread a [`BackgroundLayout`] (the Kindle's is `prelayout::Runner`,
//! which runs a child process); here are the trait and what crosses it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{CreEngine, Layout};
use crate::document::typography::Typography;
use crate::library::Stamp;
use crate::page_layout::PageLayout;

/// Lays out books in the background, sharing crengine's cache with the book
/// thread, which owns it and makes every call.
pub trait BackgroundLayout {
    /// Called before any book is opened: nothing else may write the cache from
    /// here on, and `engine` must have read what was written to it.
    fn before_open(&mut self, engine: &CreEngine);
    /// The app laid `path` out at `key` (an open or a settings change).
    fn laid_out(&mut self, key: &str, path: &Path, layout_ms: u32);
    /// Starts a run at `job`'s settings. `events` may be called from another
    /// thread; each event comes back through [`Self::on_event`].
    fn start(&mut self, job: &Job, events: Box<dyn Fn(Event) + Send>);
    /// Stops a run at once, so it writes nothing more.
    fn stop(&mut self, why: &str);
    fn on_event(&mut self, event: Event);
    /// The book thread is ending.
    fn shutdown(&mut self);
}

/// Everything the child needs to lay books out exactly as the reader opens
/// them (`Books::open_settings`), so the cached layout is reused.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub layout: Layout,
    pub typography: Typography,
    pub page: PageLayout,
    pub dpi: u32,
    /// The book thread's `CreEngine::font_hash`: the child registers the same
    /// fonts, but chooses its books before starting an engine, and stops if
    /// its engine's hash differs.
    pub font_hash: u32,
}

impl Job {
    /// The run's settings; each book's own key adds its shaping and language.
    pub fn key(&self) -> String {
        key(&self.layout, &self.typography, &self.page, self.dpi, self.font_hash, "")
    }
}

/// Identifies the layout settings crengine caches a book for. A book laid out
/// at another key is laid out again when opened. Contrast and hanging
/// punctuation, and the font hinting mode, only redraw, so they aren't part
/// of it. The font hash is:
/// adding or removing a font file (a font pack) changes crengine's cache key
/// for every book, though no setting changed. So is `language`, the one the
/// book is opened with: crengine's main language for a book that declares
/// none, whose hyphenation settings are in its cache key.
pub fn key(
    layout: &Layout,
    typography: &Typography,
    page: &PageLayout,
    dpi: u32,
    font_hash: u32,
    language: &str,
) -> String {
    let mut t = typography.clone();
    t.normalize();
    let mut p = page.clone();
    p.normalize();
    let px = t.font_px(dpi as f32);
    let g = p.geometry(layout.width as i32, layout.height as i32, dpi as f32);
    let mut text = format!(
        "{}|{font_hash:08x}|{}x{}@{dpi}|{:?}|{:?}|{}|{}|{px}|{}|{}|{}|{:?}|{}|{}|{:?}|{}|{}|{}|{},{},{}|{language}",
        env!("CARGO_PKG_VERSION"),
        layout.width,
        layout.height,
        layout.shaping,
        layout.margins,
        layout.font_size,
        t.font,
        t.weight,
        t.line_spacing,
        t.word_spacing,
        t.paragraphs,
        t.spaced_indent,
        t.paragraph_spacing,
        t.alignment,
        t.hyphenate,
        t.book_styles,
        t.book_margins,
        g.side,
        g.top,
        g.bottom
    );
    // Only the effective decision goes in, and only when it shows two
    // pages: layouts that show one (the setting off, portrait, a huge
    // font, right-to-left) keep the key they had before the setting.
    if p.effective_two_pages(layout.width as i32, layout.height as i32, px, layout.rtl) {
        text.push_str("|two-pages");
    }
    if p.text_reaches_footer() {
        text.push_str("|text-to-footer");
    }
    if !t.book_line_spacing {
        text.push_str("|no-book-line-spacing");
    }
    let mut hash = 0xcbf29ce484222325u64;
    for byte in text.bytes() {
        hash = (hash ^ byte as u64).wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// What the child tells the book thread, one JSON line each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Report {
    /// About to start crengine, which writes its cache index as it starts.
    Engine,
    /// About to lay out `path`: if the process dies now, this book is why.
    Started {
        path: PathBuf,
        #[serde(default)]
        key: String,
    },
    Prepared {
        key: String,
        path: PathBuf,
        stamp: Stamp,
        parse_ms: u32,
        layout_ms: u32,
        close_ms: u32,
        pages: usize,
    },
    Failed {
        key: String,
        path: PathBuf,
        stamp: Stamp,
        error: String,
    },
}

/// Messages from the thread reading a run's reports.
pub enum Event {
    Report { run: u64, report: Report },
    Ended { run: u64 },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::typography::{Alignment, Paragraphs, TextShaping};

    #[test]
    fn key_follows_what_changes_the_layout() {
        let layout = Layout {
            width: 1272,
            height: 1696,
            margins: [83; 4],
            font_size: 42,
            shaping: TextShaping::Light,
            rtl: false,
            hanging_punctuation: true,
        };
        let (t, p) = (Typography::default(), PageLayout::default());
        let k = key(&layout, &t, &p, 300, 7, "en");
        assert_eq!(k, key(&layout, &t, &p, 300, 7, "en"));
        for changed in [
            Typography { size_pt: 11.0, ..t.clone() },
            Typography { weight: 450, ..t.clone() },
            Typography { line_spacing: 125, ..t.clone() },
            Typography { word_spacing: 90, ..t.clone() },
            Typography { paragraphs: Paragraphs::Spaced, ..t.clone() },
            Typography { spaced_indent: true, ..t.clone() },
            Typography { paragraph_spacing: 100, ..t.clone() },
            Typography { alignment: Alignment::Left, ..t.clone() },
            Typography { alignment: Alignment::Justify, ..t.clone() },
            Typography { hyphenate: false, ..t.clone() },
            Typography { book_styles: false, ..t.clone() },
            Typography { book_margins: false, ..t.clone() },
            Typography { book_line_spacing: false, ..t.clone() },
        ] {
            assert_ne!(k, key(&layout, &changed, &p, 300, 7, "en"), "{changed:?}");
        }
        // These only redraw.
        assert_eq!(k, key(&layout, &Typography { contrast: 4, ..t.clone() }, &p, 300, 7, "en"));
        assert_eq!(k, key(&Layout { hanging_punctuation: false, ..layout.clone() }, &t, &p, 300, 7, "en"));
        assert_ne!(k, key(&Layout { width: 1696, height: 1272, ..layout.clone() }, &t, &p, 300, 7, "en"));
        assert_ne!(k, key(&Layout { shaping: TextShaping::Full, ..layout.clone() }, &t, &p, 300, 7, "en"));
        let to_footer = PageLayout { text_to_footer: true, ..p.clone() };
        assert_ne!(k, key(&layout, &t, &to_footer, 300, 7, "en"));
        // Only the effective two-page decision enters the key: in
        // portrait, at a huge font or right-to-left it stays off and the
        // key is the one-page key (before the setting existed).
        let two_pages = PageLayout { two_pages: true, ..p.clone() };
        let landscape = Layout { width: 1696, height: 1272, ..layout.clone() };
        assert_eq!(k, key(&layout, &t, &two_pages, 300, 7, "en"), "portrait keeps the old key");
        assert_ne!(
            key(&landscape, &t, &two_pages, 300, 7, "en"),
            key(&landscape, &t, &p, 300, 7, "en"),
            "landscape with two pages is another layout"
        );
        assert_eq!(
            key(&Layout { rtl: true, ..landscape.clone() }, &t, &two_pages, 300, 7, "en"),
            key(&landscape, &t, &p, 300, 7, "en"),
            "right-to-left shows one page"
        );
        let huge = Typography { size_pt: 24.0, ..t.clone() };
        assert_eq!(
            key(&landscape, &huge, &two_pages, 300, 7, "en"),
            key(&landscape, &huge, &p, 300, 7, "en"),
            "over the font limit shows one page"
        );
        assert_ne!(k, key(&layout, &t, &p, 300, 8, "en"), "a font file added or removed");
        assert_ne!(k, key(&layout, &t, &p, 300, 7, "ar"), "a detected language crengine hyphenates in");
        let job_key = key(&layout, &t, &p, 300, 7, "");
        let job = Job { layout, typography: t, page: p, dpi: 300, font_hash: 7 };
        assert_eq!(job.key(), job_key);
        let json = serde_json::to_string(&job).unwrap();
        assert_eq!(serde_json::from_str::<Job>(&json).unwrap(), job);
    }

    #[test]
    fn reports_round_trip_as_lines() {
        let report = Report::Prepared {
            key: "k".into(),
            path: "/a b.epub".into(),
            stamp: Stamp::default(),
            parse_ms: 1,
            layout_ms: 2,
            close_ms: 3,
            pages: 4,
        };
        let line = serde_json::to_string(&report).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<Report>(&line).unwrap(), report);
    }
}
