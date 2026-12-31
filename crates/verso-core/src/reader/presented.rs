//! What the position writer saves for a page that reached the screen.
//! Progress is main progress: hidden sections don't count.
use super::hidden::{Hidden, HiddenSection};
use super::speed::ReadingSpeed;
use super::text::TextMap;
use crate::document::thread::Page;
use crate::store::position::Presented;

/// Main progress in basis points (`0..=10_000`) at a raw `progress`, or at
/// the raw character `offset` when known; the raw progress while no hidden
/// ranges apply or the book's text isn't mapped.
pub fn main_progress(hidden: &Hidden, text: Option<&TextMap>, progress: u32, offset: Option<u64>) -> u32 {
    if hidden.is_empty() {
        return progress;
    }
    let Some(text) = text.filter(|t| t.length > 0) else {
        return progress;
    };
    let raw_offset =
        offset.unwrap_or_else(|| (u128::from(text.length) * u128::from(progress.min(10_000)) / 10_000) as u64);
    hidden.main_progress(raw_offset, text.length)
}

/// The book percentage of zero-based `page` at `progress` (basis points
/// of the main text); from `last_main`, the last main page, on it always
/// reads 100%. The bars, the Reader Menu and Home show this same number.
pub fn book_percent(page: usize, last_main: usize, progress: u32) -> u32 {
    if page >= last_main { 100 } else { (progress / 100).min(100) }
}

/// The save for `page`, shown at `at` (Unix seconds). It carries the raw
/// progress only when it differs from the main one, the hidden sections
/// only when some were dropped (`pruned`), and the book's reading speed
/// once it has samples.
pub fn presented(
    page: &Page,
    hidden: &Hidden,
    text: Option<&TextMap>,
    pruned: Option<Vec<HiddenSection>>,
    speed: ReadingSpeed,
    at: u64,
) -> Presented {
    let progress = main_progress(hidden, text, page.progress, page.offset);
    Presented {
        position: page.position.clone(),
        page: page.number,
        progress,
        raw_progress: (page.progress != progress).then_some(page.progress),
        hidden_sections: pruned,
        speed: (speed.samples > 0).then_some(speed),
        fixed_offset: None,
        reading_info: None,
        untouched: false,
        at,
    }
}
