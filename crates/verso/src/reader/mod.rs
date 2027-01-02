//! Reader logic independent of widgets and crengine.
pub mod bars;
use crate::platform::RefreshMode;
use std::time::{Duration, Instant};
pub use verso_core::reader::hidden;
pub use verso_core::reader::reading_info;
pub use verso_core::reader::{
    BOOKMARK_CORNER_MM, ChapterName, PageCache, TapZones, TextMap, Turning, Zone, book_percent, bookmark_corner,
    bookmark_mark, chapter, chapter_name, chapter_title, shows, step_between, tap_zone,
};
/// The height of the bottom edge strip that switches page layouts when
/// `Settings::footer_layout_tap` is on: about the default footer, and the same
/// on both layouts, whatever their margins and bars, so the same spot
/// switches back.
pub const FOOTER_TAP_MM: f32 = 7.0;

/// Turns closer together than this are rapid flipping: a periodic flash
/// due then waits (see [`Refresh::turn`]).
pub const RAPID_TURN: Duration = Duration::from_millis(400);

/// Counts page turns between full flashes. Pages with images always get a
/// `Clean` (in dark mode `Settings::dark_pictures` decides how it looks), and
/// chapter starts flash in light mode, and in dark mode only with
/// `dark_chapter_flash` (text on black ghosts little, so by default a dark
/// chapter start isn't worth the white flash); `every` (0 = never) adds a
/// periodic one, and `dark_every` replaces it in dark mode. Light and dark
/// share the count, so switching mid-book doesn't restart it.
pub struct Refresh {
    since_flash: u32,
    every: u32,
    dark_every: Option<u32>,
    dark_chapter_flash: bool,
    last_turn: Option<Instant>,
}
impl Refresh {
    pub fn new(every: u32) -> Self {
        Self { since_flash: 0, every, dark_every: None, dark_chapter_flash: false, last_turn: None }
    }
    /// A new full-refresh interval (0: only images and chapter starts).
    pub fn set_every(&mut self, every: u32) {
        self.every = every;
    }
    /// The dark-mode interval (`None`: as light) and whether dark chapter
    /// starts flash.
    pub fn set_dark(&mut self, every: Option<u32>, chapter_flash: bool) {
        self.dark_every = every;
        self.dark_chapter_flash = chapter_flash;
    }
    /// The refresh for a page turn shown at `now`. A periodic flash that falls
    /// due while turns come less than [`RAPID_TURN`] apart waits for the first
    /// slower turn, up to `2 × every` turns since the last flash: a ~300 ms
    /// flash would hold up the taps queued behind it.
    pub fn turn(&mut self, image: bool, chapter_start: bool, dark: bool, now: Instant) -> RefreshMode {
        self.since_flash += 1;
        let rapid = self.last_turn.is_some_and(|t| now.saturating_duration_since(t) < RAPID_TURN);
        self.last_turn = Some(now);
        let every = if dark { self.dark_every.unwrap_or(self.every) } else { self.every };
        let due = every > 0 && self.since_flash >= every;
        let deferred = rapid && self.since_flash < every.saturating_mul(2);
        if chapter_start && (!dark || self.dark_chapter_flash) || due && !deferred {
            self.since_flash = 0;
            RefreshMode::Full
        } else if image {
            self.since_flash = 0;
            RefreshMode::Clean
        } else {
            RefreshMode::Page
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use verso_core::document::{Position, TocEntry};
    #[test]
    fn chapter_lookup_equals_the_linear_scan() {
        // Levels 1 to 3, several entries on one page, gaps between pages.
        let pages = [0, 0, 2, 2, 2, 5, 9, 9, 10, 14, 14, 20];
        let levels = [3, 1, 2, 3, 1, 3, 2, 3, 3, 1, 2, 3];
        let toc: Vec<TocEntry> = pages
            .iter()
            .zip(levels)
            .map(|(&page, level)| TocEntry {
                title: String::new(),
                level,
                page,
                position: Position("/p".into()),
                y: None,
            })
            .collect();
        for len in 0..=toc.len() {
            let toc = &toc[..len];
            for page in 0..23 {
                let linear = toc.iter().rposition(|c| c.page <= page);
                assert_eq!(chapter(toc, page), linear, "{len} entries, page {page}");
                let next = toc.iter().position(|c| c.page > page);
                assert_eq!(verso_core::reader::next_chapter(toc, page), next, "{len} entries, page {page}");
            }
        }
    }
    #[test]
    fn numbered_chapters_are_named_with_their_part() {
        let toc: Vec<TocEntry> = [
            // An omnibus with numbered chapters (GitHub #40).
            ("Весь Гарднер", 1),
            ("Дело о поющей девушке", 2),
            ("Глава 1", 3),
            ("Глава 2", 3),
            ("Дело о бархатных коготках", 2),
            ("Глава первая", 3),
            ("Глава вторая", 3),
            ("Глава третья", 3),
            ("Глава двадцать первая", 3),
            ("Часть II", 2),
            ("IV", 3),
            ("V", 3),
            // Named chapters, even with their numbers, and short named ones.
            ("Book Five", 2),
            ("Chapter 1: Minas Tirith", 3),
            ("Chapter 2: The Grey Company", 3),
            ("The Siege", 3),
            ("The Ride", 3),
            ("Interlude", 2),
            ("* * *", 3),
            // A numbered part leads with its own part.
            ("Book One", 1),
            ("I", 2),
            ("1", 3),
            ("2", 3),
            ("II", 2),
            // An untitled entry takes its part's name.
            ("January", 2),
            ("", 3),
            // Acronyms aren't numerals.
            ("XML", 2),
            ("JSON", 2),
            // Numbers with nothing around them stay alone, and a part that
            // is only a number (broken contents) leads nothing.
            ("Chapter 9", 1),
            ("Chapter 10", 1),
            ("9", 1),
            ("10", 2),
            ("11", 2),
        ]
        .into_iter()
        .enumerate()
        .map(|(page, (title, level))| TocEntry {
            title: title.into(),
            level,
            page,
            position: Position("/p".into()),
            y: None,
        })
        .collect();
        let names: Vec<_> = (0..toc.len()).map(|i| chapter_name(&toc, i).full()).collect();
        assert_eq!(
            names,
            [
                "Весь Гарднер",
                "Дело о поющей девушке",
                "Дело о поющей девушке · Глава 1",
                "Дело о поющей девушке · Глава 2",
                "Дело о бархатных коготках",
                "Дело о бархатных коготках · Глава первая",
                "Дело о бархатных коготках · Глава вторая",
                "Дело о бархатных коготках · Глава третья",
                "Дело о бархатных коготках · Глава двадцать первая",
                "Часть II",
                "Часть II · IV",
                "Часть II · V",
                "Book Five",
                "Chapter 1: Minas Tirith",
                "Chapter 2: The Grey Company",
                "The Siege",
                "The Ride",
                "Interlude",
                "* * *",
                "Book One",
                "Book One · I",
                "Book One · I · 1",
                "Book One · I · 2",
                "Book One · II",
                "January",
                "January",
                "XML",
                "JSON",
                "Chapter 9",
                "Chapter 10",
                "9",
                "10",
                "11",
            ]
        );
    }
    #[test]
    fn periodic_flash_waits_during_rapid_turns_but_images_and_chapters_do_not() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let (full, clean, page) = (RefreshMode::Full, RefreshMode::Clean, RefreshMode::Page);
        // Slow turns: every 3rd flashes.
        let mut r = Refresh::new(3);
        let modes: Vec<_> = (0..6).map(|i| r.turn(false, false, false, at(i * 1000))).collect();
        assert_eq!(modes, [page, page, full, page, page, full]);
        // Rapid turns (200 ms apart): the due flash waits until 2 × every.
        let mut r = Refresh::new(3);
        let modes: Vec<_> = (0..8).map(|i| r.turn(false, false, false, at(i * 200))).collect();
        assert_eq!(modes, [page, page, page, page, page, full, page, page]);
        // A pause after rapid turns flashes on the next turn.
        let mut r = Refresh::new(3);
        let mut modes: Vec<_> = (0..4).map(|i| r.turn(false, false, false, at(i * 200))).collect();
        modes.push(r.turn(false, false, false, at(600 + RAPID_TURN.as_millis() as u64)));
        assert_eq!(modes, [page, page, page, page, full]);
        // Images and chapter starts flash even mid-flip, and restart the count.
        let mut r = Refresh::new(3);
        let modes = [
            r.turn(false, false, false, at(0)),
            r.turn(true, false, false, at(200)),
            r.turn(false, true, false, at(400)),
            r.turn(false, false, false, at(600)),
        ];
        assert_eq!(modes, [page, clean, full, page]);
        // Dark: a chapter start neither flashes nor restarts the count; images
        // and the periodic flash still do.
        let mut r = Refresh::new(3);
        let turns = [(false, true), (true, false), (false, true), (false, false), (false, false)];
        let modes: Vec<_> = (0..5).map(|i| r.turn(turns[i].0, turns[i].1, true, at(i as u64 * 1000))).collect();
        assert_eq!(modes, [page, clean, page, page, full]);
        // A chapter start or a due flash on an image page beats its Clean.
        let mut r = Refresh::new(2);
        assert_eq!(r.turn(true, true, false, at(0)), full);
        assert_eq!([r.turn(false, false, true, at(1000)), r.turn(true, false, true, at(2000))], [page, full]);
        // No periodic flash: nothing to defer.
        let mut r = Refresh::new(0);
        assert!((0..20).all(|i| r.turn(false, false, false, at(i * 200)) == page));
        // Dark mode's own interval; light keeps its own, and they share the count.
        let mut r = Refresh::new(0);
        r.set_dark(Some(2), false);
        let modes: Vec<_> = (0..4).map(|i| r.turn(false, false, true, at(i * 1000))).collect();
        assert_eq!(modes, [page, full, page, full]);
        assert!((4..8).all(|i| r.turn(false, false, false, at(i * 1000)) == page), "light never flashes");
        // Unset, dark uses the light interval: 4 turns counted, 2 to go.
        r.set_every(6);
        r.set_dark(None, false);
        assert_eq!([r.turn(false, false, true, at(8000)), r.turn(false, false, true, at(9000))], [page, full]);
        // With the flag, a dark chapter start flashes and restarts the count.
        r.set_dark(None, true);
        assert_eq!([r.turn(false, true, true, at(10_000)), r.turn(false, false, true, at(11_000))], [full, page]);
    }
    #[test]
    fn flash_counter_resets() {
        // Slow turns, a second apart: never rapid.
        let start = Instant::now();
        let mut n = 0u32;
        let mut slow = || {
            n += 1;
            start + n * Duration::from_secs(1)
        };
        let mut f = Refresh::new(6);
        for _ in 0..5 {
            assert_eq!(f.turn(false, false, false, slow()), RefreshMode::Page);
        }
        assert_eq!(f.turn(false, false, false, slow()), RefreshMode::Full);
        assert_eq!(f.turn(false, false, false, slow()), RefreshMode::Page);
        assert_eq!(f.turn(true, false, false, slow()), RefreshMode::Clean);
        assert_eq!(f.turn(false, true, false, slow()), RefreshMode::Full);
        let mut every = Refresh::new(1);
        assert!((0..3).all(|_| every.turn(false, false, false, slow()) == RefreshMode::Full));
        let mut never = Refresh::new(0);
        assert!((0..50).all(|_| never.turn(false, false, false, slow()) == RefreshMode::Page));
        assert_eq!(never.turn(false, true, false, slow()), RefreshMode::Full);
    }
}
