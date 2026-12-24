//! Where taps turn pages and the page bookmark corner sits.

use crate::geom::{Point, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Back,
    Forward,
    Menu,
    /// The top-right corner, when tapping it bookmarks the page.
    Bookmark,
}
/// The side of the top-right square that toggles the page bookmark.
pub const BOOKMARK_CORNER_MM: f32 = 12.0;
/// The square in the top-right corner of `screen`, `size` pixels a side,
/// that toggles the page bookmark. It comes out of whichever page-turn zone
/// covers that corner, and stays top-right in right-to-left books.
pub fn bookmark_corner(screen: Rect, size: i32) -> Rect {
    Rect::new(screen.right() - size, screen.y, size, size)
}
/// Where the bookmark mark hangs from the top edge: centred in the right
/// margin `side` pixels wide when that is at least 5 mm, otherwise 1.5 mm
/// from the edge. `mm` converts millimetres to pixels.
pub fn bookmark_mark(screen: Rect, side: i32, mm: impl Fn(f32) -> i32) -> Rect {
    let (w, h) = (mm(3.4), mm(5.5));
    let x = if side >= mm(5.0) { screen.right() - side / 2 - w / 2 } else { screen.right() - mm(1.5) - w };
    Rect::new(x, screen.y, w, h)
}
/// Where taps turn pages. Every layout keeps the centre box for the menu.
/// The sides below are for left-to-right books; `back` mirrors them for
/// right-to-left ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TapZones {
    /// The left 30% goes back; the rest goes forward.
    #[default]
    Standard,
    /// The right 30% goes back; the rest goes forward (for the left hand).
    Mirrored,
    /// The left half goes back, the right half forward.
    Halves,
}
impl TapZones {
    pub const ALL: [TapZones; 3] = [TapZones::Standard, TapZones::Mirrored, TapZones::Halves];
    /// The menu box in the middle of `screen`.
    pub fn menu(screen: Rect) -> Rect {
        Rect::new(screen.x + screen.w * 3 / 10, screen.y + screen.h * 3 / 10, screen.w * 4 / 10, screen.h * 4 / 10)
    }
    /// The area that goes back (forward is everything else outside the menu).
    /// When `rtl` is true, horizontal zones mirror so forward is on the left.
    pub fn back(self, screen: Rect, rtl: bool) -> Rect {
        match (self, rtl) {
            (TapZones::Standard, false) | (TapZones::Mirrored, true) => screen.split_left(screen.w * 3 / 10).0,
            (TapZones::Mirrored, false) | (TapZones::Standard, true) => screen.split_right(screen.w * 3 / 10).0,
            (TapZones::Halves, false) => screen.split_left(screen.w / 2).0,
            (TapZones::Halves, true) => screen.split_right(screen.w / 2).0,
        }
    }
}
/// The zone a tap at `p` falls in. `corner` is the bookmark square's side in
/// pixels, when the corner tap is on.
pub fn tap_zone(screen: Rect, p: Point, zones: TapZones, corner: Option<i32>, rtl: bool) -> Zone {
    if corner.is_some_and(|size| bookmark_corner(screen, size).contains(p)) {
        Zone::Bookmark
    } else if TapZones::menu(screen).contains(p) {
        Zone::Menu
    } else if zones.back(screen, rtl).contains(p) {
        Zone::Back
    } else {
        Zone::Forward
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_prioritise_menu_and_leave_forward_accessible_on_both_edges() {
        let s = Rect::new(0, 0, 1000, 1400);
        let z = TapZones::Standard;
        assert_eq!(tap_zone(s, Point::new(500, 700), z, None, false), Zone::Menu);
        assert_eq!(tap_zone(s, Point::new(200, 700), z, None, false), Zone::Back);
        assert_eq!(tap_zone(s, Point::new(500, 50), z, None, false), Zone::Forward);
        assert_eq!(tap_zone(s, Point::new(990, 700), z, None, false), Zone::Forward);
    }
    #[test]
    fn mirrored_and_halves_keep_the_menu_in_the_middle() {
        let s = Rect::new(0, 0, 1000, 1400);
        for z in TapZones::ALL {
            assert_eq!(tap_zone(s, Point::new(500, 700), z, None, false), Zone::Menu, "{z:?}");
        }
        let m = TapZones::Mirrored;
        assert_eq!(tap_zone(s, Point::new(200, 700), m, None, false), Zone::Forward);
        assert_eq!(tap_zone(s, Point::new(800, 700), m, None, false), Zone::Back);
        assert_eq!(tap_zone(s, Point::new(500, 50), m, None, false), Zone::Forward);
        let h = TapZones::Halves;
        assert_eq!(tap_zone(s, Point::new(450, 50), h, None, false), Zone::Back);
        assert_eq!(tap_zone(s, Point::new(550, 50), h, None, false), Zone::Forward);
        assert_eq!(tap_zone(s, Point::new(200, 1300), h, None, false), Zone::Back);
    }
    #[test]
    fn rtl_mirrors_tap_zones_while_keeping_menu_and_bookmark_corner() {
        let s = Rect::new(0, 0, 1000, 1400);
        for z in TapZones::ALL {
            assert_eq!(tap_zone(s, Point::new(500, 700), z, None, true), Zone::Menu, "{z:?}");
            assert_eq!(tap_zone(s, Point::new(950, 50), z, Some(140), true), Zone::Bookmark, "{z:?}");
        }
        assert_eq!(tap_zone(s, Point::new(200, 700), TapZones::Standard, None, true), Zone::Forward);
        assert_eq!(tap_zone(s, Point::new(800, 700), TapZones::Standard, None, true), Zone::Back);
        assert_eq!(tap_zone(s, Point::new(500, 50), TapZones::Standard, None, true), Zone::Forward);

        assert_eq!(tap_zone(s, Point::new(200, 700), TapZones::Mirrored, None, true), Zone::Back);
        assert_eq!(tap_zone(s, Point::new(800, 700), TapZones::Mirrored, None, true), Zone::Forward);
        assert_eq!(tap_zone(s, Point::new(500, 50), TapZones::Mirrored, None, true), Zone::Forward);

        assert_eq!(tap_zone(s, Point::new(450, 50), TapZones::Halves, None, true), Zone::Forward);
        assert_eq!(tap_zone(s, Point::new(550, 50), TapZones::Halves, None, true), Zone::Back);
        assert_eq!(tap_zone(s, Point::new(800, 1300), TapZones::Halves, None, true), Zone::Back);
    }
    #[test]
    fn the_bookmark_corner_takes_the_top_right_square_of_either_page_turn_zone() {
        let s = Rect::new(0, 0, 1000, 1400);
        for z in TapZones::ALL {
            assert_eq!(tap_zone(s, Point::new(950, 50), z, Some(140), false), Zone::Bookmark, "{z:?}");
            assert_eq!(
                tap_zone(s, Point::new(950, 50), z, None, false),
                tap_zone(s, Point::new(950, 700), z, None, false)
            );
            // Just outside the square, the page-turn zone is as before.
            assert_ne!(tap_zone(s, Point::new(850, 50), z, Some(140), false), Zone::Bookmark);
            assert_ne!(tap_zone(s, Point::new(950, 150), z, Some(140), false), Zone::Bookmark);
            assert_eq!(tap_zone(s, Point::new(500, 700), z, Some(140), false), Zone::Menu);
        }
    }
    #[test]
    fn the_bookmark_mark_sits_in_the_right_margin_or_near_the_edge() {
        // 300 dpi: 1 mm is about 11.8 px.
        let mm = |v: f32| (v * 300.0 / 25.4).round() as i32;
        for screen in [Rect::new(0, 0, 1272, 1696), Rect::new(0, 0, 1696, 1272), Rect::new(0, 0, 600, 800)] {
            for sides in [0, 3, 5, 7, 15, 40] {
                let side = mm(sides as f32);
                let mark = bookmark_mark(screen, side, mm);
                assert_eq!((mark.y, mark.w, mark.h), (0, mm(3.4), mm(5.5)), "hangs from the top edge");
                assert!(mark.right() <= screen.right() && mark.x >= screen.right() - side.max(mm(5.0)));
                if sides >= 5 {
                    assert!((mark.center().x - (screen.right() - side / 2)).abs() <= 1, "centred in the margin");
                    assert!(mark.x >= screen.right() - side, "inside the margin, clear of the text");
                } else {
                    assert_eq!(mark.right(), screen.right() - mm(1.5));
                }
            }
        }
    }
}
