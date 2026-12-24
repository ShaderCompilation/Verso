//! How the app's canvas is turned relative to the panel.

use crate::geom::Rect;

/// Which way the user holds the device, named after where its top edge is.
/// The Paperwhite's panel is portrait and can't rotate in hardware, so the
/// app draws on a canvas the way the reader sees it and the copy to the
/// screen turns it (`Canvas::copy_gray_oriented`).
///
/// An unknown saved value (a newer build's, after a rollback) fails only
/// this field: `settings.json` is read field by field then.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    #[default]
    Portrait,
    /// The device turned a quarter turn clockwise: its top edge on the right.
    /// Canvas pixel (x, y) is panel pixel (y, canvas width - 1 - x).
    Landscape,
    /// Upside down. Canvas pixel (x, y) is panel pixel (w - 1 - x, h - 1 - y).
    PortraitFlipped,
    /// A quarter turn counter-clockwise: the top edge on the left. Canvas
    /// pixel (x, y) is panel pixel (canvas height - 1 - y, x).
    LandscapeFlipped,
}

/// An edge of the screen as the reader sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Right,
    Bottom,
    Left,
}

impl Edge {
    pub const ALL: [Self; 4] = [Self::Top, Self::Right, Self::Bottom, Self::Left];
}

impl Orientation {
    pub const ALL: [Self; 4] = [Self::Portrait, Self::Landscape, Self::PortraitFlipped, Self::LandscapeFlipped];

    pub fn is_landscape(self) -> bool {
        matches!(self, Self::Landscape | Self::LandscapeFlipped)
    }

    /// Turned 180° from `Portrait` or `Landscape`.
    pub fn is_flipped(self) -> bool {
        matches!(self, Self::PortraitFlipped | Self::LandscapeFlipped)
    }

    /// The orientation in which `edge` of this one's canvas, as the reader
    /// sees it now, becomes the top. From `Portrait`, the left edge gives
    /// `Landscape` (the device turned clockwise).
    pub fn with_top(self, edge: Edge) -> Self {
        // Quarter turns clockwise, for both.
        let turns = |o| match o {
            Self::Portrait => 0,
            Self::Landscape => 1,
            Self::PortraitFlipped => 2,
            Self::LandscapeFlipped => 3,
        };
        let by = match edge {
            Edge::Top => 0,
            Edge::Left => 1,
            Edge::Bottom => 2,
            Edge::Right => 3,
        };
        match (turns(self) + by) % 4 {
            0 => Self::Portrait,
            1 => Self::Landscape,
            2 => Self::PortraitFlipped,
            _ => Self::LandscapeFlipped,
        }
    }

    /// The app's screen size for a panel of `width`×`height` (its native,
    /// unrotated size). Also the panel's size for a canvas of that size.
    pub fn screen_size(self, width: u32, height: u32) -> (u32, u32) {
        if self.is_landscape() { (height, width) } else { (width, height) }
    }

    /// The panel rectangle showing canvas rectangle `r` of a `cw`×`ch` canvas.
    pub fn canvas_to_panel(self, r: Rect, cw: i32, ch: i32) -> Rect {
        match self {
            Self::Portrait => r,
            Self::Landscape => Rect::new(r.y, cw - r.right(), r.h, r.w),
            Self::PortraitFlipped => Rect::new(cw - r.right(), ch - r.bottom(), r.w, r.h),
            Self::LandscapeFlipped => Rect::new(ch - r.bottom(), r.x, r.h, r.w),
        }
    }

    /// The canvas rectangle (canvas `cw`×`ch`) that panel rectangle `r`
    /// shows: the inverse of `canvas_to_panel`.
    pub fn panel_to_canvas(self, r: Rect, cw: i32, ch: i32) -> Rect {
        match self {
            Self::Portrait => r,
            Self::Landscape => Rect::new(cw - r.bottom(), r.x, r.h, r.w),
            Self::PortraitFlipped => Rect::new(cw - r.right(), ch - r.bottom(), r.w, r.h),
            Self::LandscapeFlipped => Rect::new(r.y, ch - r.right(), r.h, r.w),
        }
    }
}
