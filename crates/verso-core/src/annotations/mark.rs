//! How a highlight looks: its style, its colour, and the pair a new one saves
//! with.
use serde::{Deserialize, Serialize};

/// How a saved highlight marks its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// A fill behind the text.
    #[default]
    Highlight,
    Underline,
    Strikethrough,
}
impl Style {
    pub const ALL: [Style; 3] = [Self::Highlight, Self::Underline, Self::Strikethrough];
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Highlight => "Highlight",
            Self::Underline => "Underline",
            Self::Strikethrough => "Strikethrough",
        }
    }
    /// The line this style draws for a painted rectangle, `thickness` pixels
    /// thick. With the `text` line under it: at the font's underline offset
    /// below the baseline for an underline, through the middle of the
    /// x-height for a strikethrough. Without it: along the rectangle's bottom
    /// or through its middle. None for a fill. A line that falls outside the
    /// rectangle is dropped from a band cut from a taller one (the band
    /// holding it draws it), but kept inside a `whole` rectangle, its only
    /// band: a subscript's lowered baseline or a tight line height can put
    /// the font's line below the line box.
    pub fn line(
        self,
        rect: crate::geom::Rect,
        thickness: i32,
        text: Option<crate::document::TextLine>,
        whole: bool,
    ) -> Option<crate::geom::Rect> {
        let thickness = thickness.clamp(1, rect.h.max(1));
        let y = match (self, text) {
            (Self::Highlight, _) => return None,
            (Self::Underline, Some(t)) => t.baseline + t.underline.max(1),
            (Self::Strikethrough, Some(t)) if t.x_height > 0 => t.baseline - (t.x_height + thickness) / 2,
            (Self::Underline, _) => rect.bottom() - thickness,
            (Self::Strikethrough, _) => rect.y + (rect.h - thickness) / 2,
        };
        if !whole && !(rect.y..rect.bottom()).contains(&y) {
            return None;
        }
        Some(crate::geom::Rect::new(rect.x, y.clamp(rect.y, rect.bottom() - thickness), rect.w, thickness))
    }
}
/// A saved highlight's colour, shown on colour screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    #[default]
    Yellow,
    Orange,
    Blue,
    Pink,
    Green,
}
impl Color {
    pub const ALL: [Color; 5] = [Self::Yellow, Self::Orange, Self::Blue, Self::Pink, Self::Green];
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Yellow => "Yellow",
            Self::Orange => "Orange",
            Self::Blue => "Blue",
            Self::Pink => "Pink",
            Self::Green => "Green",
        }
    }
}
/// The style and colour a new highlight saves with: the last of each picked
/// in a highlight's details, the style picker or Settings
/// (`Settings::highlight`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub style: Style,
    pub color: Color,
}
