//! Reading-furniture values shared by every Verso reader: the chapter around
//! a page, the main pages and characters left in it, chapter progress over
//! screen pages, chapter ticks, and the time-left fallback used until a
//! reader's own speed is known. Text, localization and what stands in for a
//! missing offset or speed stay with each app.
use crate::document::TocEntry;
use crate::reader::hidden::{Hidden, PageNumber};
use crate::reader::{TextMap, next_chapter};

/// Basis points in a whole (0..=10_000).
const WHOLE: u32 = 10_000;

/// The chapter around `page` as screen-page bounds `[start, end)`: before the
/// first chapter, the book before that chapter runs from page 0 to it.
pub fn chapter_range(toc: &[TocEntry], page: usize, pages: usize) -> (usize, usize) {
    if pages == 0 {
        return (0, 0);
    }
    let page = page.min(pages - 1);
    let next = toc.partition_point(|c| c.page <= page);
    let start = next.checked_sub(1).map_or(0, |i| toc[i].page);
    let end = toc.get(next).map_or(pages, |c| c.page.min(pages));
    (start, end)
}

/// Main pages after `page` and before page `end`: the chapter's end, or the
/// page count for the whole book.
pub fn main_pages_left(hidden: &Hidden, page: usize, end: usize) -> usize {
    hidden.main_before(end).saturating_sub(hidden.main_before(page + 1))
}

/// Where a page stands in its chapter, or a hidden page in its run of
/// hidden pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChapterPage {
    /// 1-based.
    pub number: usize,
    pub count: usize,
    pub hidden: bool,
}

/// The place of `page` (raw, 0-based) among its chapter's main pages.
pub fn chapter_page(toc: &[TocEntry], hidden: &Hidden, page: usize, pages: usize) -> ChapterPage {
    let page = page.min(pages.saturating_sub(1));
    match hidden.page_number(page) {
        PageNumber::Main(number) => {
            let (start, end) = chapter_range(toc, page, pages);
            let before = hidden.main_before(start);
            let count = hidden.main_before(end).saturating_sub(before).max(1);
            ChapterPage { number: number - before, count, hidden: false }
        }
        PageNumber::Hidden { index, run } => ChapterPage { number: index, count: run, hidden: true },
    }
}

/// Characters of main text from `here` to the end of the chapter around
/// `page` (`chapter`) or of the book. `here` is a main offset
/// (`Hidden::main_offset`), not a raw one. None until the text map has text.
pub fn chars_left(
    toc: &[TocEntry],
    text: Option<&TextMap>,
    hidden: &Hidden,
    page: usize,
    here: u64,
    chapter: bool,
) -> Option<u64> {
    let text = text.filter(|t| t.length > 0)?;
    let next = if chapter { next_chapter(toc, page) } else { None };
    // An entry without an offset gives way to the one after it.
    let end = next.and_then(|next| toc[next..].iter().find_map(|c| text.starts.get(&c.position.0).copied()));
    Some(hidden.main_offset(end.unwrap_or(text.length)).saturating_sub(here))
}

/// Position in the current chapter over screen pages that count toward
/// progress, in basis points. A chapter left out whole counts its own pages.
/// `page` is raw 0-based; `pages` is the layout's page count.
pub fn chapter_progress(toc: &[TocEntry], hidden: &Hidden, page: usize, pages: usize) -> u32 {
    if pages == 0 {
        return 0;
    }
    let page = page.min(pages.saturating_sub(1));
    let (start, end) = chapter_range(toc, page, pages);
    let counted = |to: usize| hidden.main_before(to).saturating_sub(hidden.main_before(start));
    let (here, span) = match counted(end) {
        0 => (page.saturating_sub(start) + 1, end.saturating_sub(start).max(1)),
        span => (counted(page + 1), span),
    };
    let (here, span) = (here as u64, span as u64);
    ((here * u64::from(WHOLE)) / span).min(u64::from(WHOLE)) as u32
}

/// The prototype's fallback: one and a half minutes per page left, rounded up.
pub fn fallback_minutes(pages_left: usize) -> u32 {
    let half = (pages_left as u64 * 3).div_ceil(2);
    half.min(u64::from(u32::MAX)) as u32
}

/// Time left, either measured from the reader's speed (characters per
/// second over the text left) or the page-based fallback while no speed is
/// known yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeLeft {
    pub minutes: u32,
    /// True when calculated from the reader's own speed; false for the fallback.
    pub measured: bool,
}

pub fn time_left(chars_left: Option<u64>, pages_left: usize, speed: Option<f32>) -> TimeLeft {
    if let (Some(chars), Some(speed)) = (chars_left, speed.filter(|s| s.is_finite() && *s > 0.0)) {
        let minutes = (chars as f32 / speed / 60.0).round().max(0.0) as u32;
        return TimeLeft { minutes, measured: true };
    }
    TimeLeft { minutes: fallback_minutes(pages_left), measured: false }
}

/// Chapter starts along the whole book as fractions 0..=1, by text offset
/// once known else by page. The first page gets no tick.
pub fn chapter_starts(toc: &[TocEntry], text: Option<&TextMap>, hidden: &Hidden, pages: usize) -> Vec<f32> {
    let mut starts = if let Some(text) = text.filter(|t| t.length > 0) {
        let main_len = hidden.main_length(text.length);
        if main_len == 0 {
            return Vec::new();
        }
        let mut starts: Vec<f32> = toc
            .iter()
            .filter(|c| c.page > 0)
            .filter_map(|c| text.starts.get(&c.position.0))
            .map(|&offset| hidden.main_offset(offset))
            .filter(|&offset| offset > 0 && offset < main_len)
            .map(|offset| offset as f32 / main_len as f32)
            .collect();
        starts.dedup();
        starts
    } else {
        if pages < 2 {
            return Vec::new();
        }
        let mut starts: Vec<f32> =
            toc.iter().filter(|c| c.page > 0 && c.page < pages).map(|c| c.page as f32 / pages as f32).collect();
        starts.dedup();
        starts
    };
    starts.retain(|s| *s > 0.0 && *s < 1.0);
    starts
}

/// [`chapter_starts`] in basis points (0..=10_000), for the phone bridge.
pub fn chapter_tick_points(toc: &[TocEntry], text: Option<&TextMap>, hidden: &Hidden, pages: usize) -> Vec<u32> {
    let mut out: Vec<u32> =
        chapter_starts(toc, text, hidden, pages).into_iter().map(|s| (s * WHOLE as f32).round() as u32).collect();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Position;

    fn toc() -> Vec<TocEntry> {
        let entry = |title: &str, page| TocEntry {
            title: title.into(),
            level: 1,
            page,
            position: Position(title.into()),
            y: None,
        };
        vec![entry("one", 0), entry("two", 20), entry("three", 80)]
    }

    #[test]
    fn a_chapter_runs_to_the_next_page_with_a_start() {
        // Two entries start on page 20.
        let mut toc = toc();
        toc.insert(1, TocEntry { position: Position("part".into()), ..toc[1].clone() });
        for (page, range) in [(0, (0, 20)), (19, (0, 20)), (20, (20, 80)), (79, (20, 80)), (80, (80, 100))] {
            assert_eq!(chapter_range(&toc, page, 100), range, "page {page}");
        }
        assert_eq!(chapter_range(&toc, 99, 100), (80, 100), "the last one runs to the book's end");
        assert_eq!(chapter_range(&toc[1..], 5, 100), (0, 20), "before the first one, the book up to it");
        assert_eq!(chapter_range(&[], 5, 100), (0, 100));
        assert_eq!(chapter_range(&toc, 0, 0), (0, 0));
    }

    #[test]
    fn chapter_pages_and_pages_left_count_main_pages() {
        let toc = toc();
        // Notes at the end of chapter one and of the book.
        let notes = Hidden::default().with_pages(100, [15..20, 95..100]);
        // Chapter two left out whole.
        let excluded = Hidden::default().with_pages(100, std::iter::once(20..80));
        for (hidden, page, number, count, is_hidden, left, left_in_book) in [
            (&notes, 9, 10, 15, false, 5, 80),
            (&notes, 14, 15, 15, false, 0, 75),
            (&notes, 16, 2, 5, true, 0, 75),
            (&notes, 20, 1, 60, false, 59, 74),
            (&notes, 94, 15, 15, false, 0, 0),
            (&notes, 99, 5, 5, true, 0, 0),
            (&excluded, 19, 20, 20, false, 0, 20),
            (&excluded, 30, 11, 60, true, 0, 20),
            (&excluded, 80, 1, 20, false, 19, 19),
        ] {
            let place = ChapterPage { number, count, hidden: is_hidden };
            assert_eq!(chapter_page(&toc, hidden, page, 100), place, "page {page}");
            let (_, end) = chapter_range(&toc, page, 100);
            assert_eq!(main_pages_left(hidden, page, end), left, "left in the chapter from page {page}");
            assert_eq!(main_pages_left(hidden, page, 100), left_in_book, "left in the book from page {page}");
        }
    }

    #[test]
    fn chars_left_run_to_the_next_chapter_or_the_book_end() {
        let mut toc = toc();
        // Two entries on the same page, only the second with an offset.
        toc.insert(1, TocEntry { position: Position("part".into()), ..toc[1].clone() });
        let starts = [("one", 0), ("two", 4_000), ("three", 9_000)].map(|(p, o)| (p.to_owned(), o)).into();
        let map = TextMap { length: 10_000, starts, ..TextMap::default() };
        let left = |hidden, page, here, chapter| chars_left(&toc, Some(&map), hidden, page, here, chapter);
        let none = Hidden::none();
        assert_eq!(left(none, 5, 1_000, true), Some(3_000), "the entry with no offset is skipped");
        assert_eq!(left(none, 20, 4_000, true), Some(5_000), "both starts on this page are behind");
        assert_eq!(left(none, 5, 1_000, false), Some(9_000));
        assert_eq!(left(none, 90, 9_500, true), Some(500), "the last chapter runs to the book's end");
        // Never negative, even if offsets disagree with page numbers.
        assert_eq!(left(none, 5, 4_500, true), Some(0));
        // Hidden: 500 characters in chapter one and all of chapter three.
        let hidden = Hidden::new([(3_000, 3_500), (9_000, 10_000)]);
        assert_eq!(left(&hidden, 5, 1_000, true), Some(2_500));
        assert_eq!(left(&hidden, 5, 1_000, false), Some(7_500));
        // Nothing to count before the map arrives, or in a book with no text.
        assert_eq!(chars_left(&toc, None, none, 5, 0, true), None);
        assert_eq!(chars_left(&toc, Some(&TextMap::default()), none, 5, 0, true), None);
    }

    #[test]
    fn chapter_progress_counts_screen_pages_of_the_current_chapter() {
        let toc = toc();
        let none = Hidden::none();
        // Chapter one pages 0..20: first page 1/20, last page 20/20.
        assert_eq!(chapter_progress(&toc, none, 0, 100), 500);
        assert_eq!(chapter_progress(&toc, none, 9, 100), 5_000);
        assert_eq!(chapter_progress(&toc, none, 19, 100), 10_000);
        // Chapter two pages 20..80: page 20 starts 1/60, page 79 is full.
        assert_eq!(chapter_progress(&toc, none, 20, 100), 166);
        assert_eq!(chapter_progress(&toc, none, 79, 100), 10_000);
        // The last chapter runs to the end of the layout.
        assert_eq!(chapter_progress(&toc, none, 80, 100), 500);
        // Before the first entry the book stands in, up to the first chapter.
        let late = vec![TocEntry { page: 5, ..toc[0].clone() }];
        assert_eq!(chapter_progress(&late, none, 0, 10), 2_000);
        // No contents: the whole book is one chapter.
        assert_eq!(chapter_progress(&[], none, 4, 10), 5_000);
        assert_eq!(chapter_progress(&toc, none, 0, 0), 0);
        // Left-out pages at a chapter's end don't count: page 9 is its last.
        let notes = Hidden::default().with_pages(100, std::iter::once(10..20));
        assert_eq!(chapter_progress(&toc, &notes, 9, 100), 10_000);
        // A chapter left out whole counts its own pages.
        assert_eq!(chapter_progress(&toc, &Hidden::default().with_pages(100, std::iter::once(0..20)), 9, 100), 5_000);
    }

    #[test]
    fn time_left_uses_measured_speed_else_one_and_a_half_minutes_a_page() {
        // No speed: ceil(pages * 1.5).
        assert_eq!(time_left(None, 0, None), TimeLeft { minutes: 0, measured: false });
        assert_eq!(time_left(None, 1, None), TimeLeft { minutes: 2, measured: false });
        assert_eq!(time_left(Some(1_000), 2, None), TimeLeft { minutes: 3, measured: false });
        // Measured speed: characters / chars-per-second, to the nearest minute.
        assert_eq!(time_left(Some(1_200), 99, Some(20.0)), TimeLeft { minutes: 1, measured: true });
        assert_eq!(time_left(Some(36_000), 99, Some(20.0)), TimeLeft { minutes: 30, measured: true });
        // A zero or missing char count at a known speed is measured as zero.
        assert_eq!(time_left(Some(0), 99, Some(20.0)), TimeLeft { minutes: 0, measured: true });
        // Missing chars or an invalid speed falls back.
        assert_eq!(time_left(None, 4, Some(20.0)), TimeLeft { minutes: 6, measured: false });
        assert_eq!(time_left(Some(1_200), 4, Some(0.0)), TimeLeft { minutes: 6, measured: false });
    }

    #[test]
    fn chapter_ticks_use_text_offsets_once_known_else_screen_pages() {
        let toc = toc();
        let hidden = Hidden::none();
        assert_eq!(chapter_tick_points(&toc, None, hidden, 100), vec![2_000, 8_000]);
        let mut map = TextMap { length: 10_000, ..TextMap::default() };
        map.starts.insert("two".into(), 4_000);
        map.starts.insert("three".into(), 9_000);
        assert_eq!(chapter_tick_points(&toc, Some(&map), hidden, 100), vec![4_000, 9_000]);
        // Two entries at one place make one tick.
        let mut repeated = toc.clone();
        repeated.insert(1, toc[1].clone());
        assert_eq!(chapter_starts(&repeated, None, hidden, 100), vec![0.2, 0.8]);
        assert_eq!(chapter_starts(&repeated, Some(&map), hidden, 100), vec![0.4, 0.9]);
        // Ticks run over the main text: 1 000 characters of chapter one and
        // all of chapter three are left out, so three gets none.
        let left_out = Hidden::new([(1_000, 2_000), (9_000, 10_000)]);
        assert_eq!(chapter_starts(&toc, Some(&map), &left_out, 100), vec![3_000.0 / 8_000.0]);
        // A short layout has no room for ticks.
        assert!(chapter_tick_points(&toc, None, hidden, 1).is_empty());
    }
}
