//! The bar at the top of a screen: back arrow, title, and a line under it.

use crate::gfx::{HAlign, Icon, TextRenderer, TextStyle};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::button::{IconButton, shrink_to_fit};
use verso_core::geom::{Point, Rect};

pub struct TopBar {
    pub title: String,
    /// Shown instead of a title too long for the bar.
    pub short_title: Option<String>,
    /// Literata title (screen titles) or Inter SemiBold (book titles in menus).
    pub serif: bool,
    pub border: bool,
    pub show_battery: bool,
    /// Width kept clear at the right end for the caller's own controls.
    pub trailing: i32,
    back: Option<IconButton>,
    rect: Rect,
}

impl TopBar {
    pub fn new(title: impl Into<String>, back: bool) -> Self {
        Self {
            title: title.into(),
            short_title: None,
            serif: true,
            border: true,
            show_battery: false,
            trailing: 0,
            back: back.then(|| IconButton::new(Icon::ArrowLeft)),
            rect: Rect::default(),
        }
    }

    /// Whether the back arrow takes taps (drawn gray while it does not).
    pub fn set_back_enabled(&mut self, enabled: bool) {
        if let Some(back) = &mut self.back {
            back.enabled = enabled;
        }
    }

    /// Places the bar across the top of `screen`.
    pub fn place(&mut self, screen: Rect, theme: &Theme) {
        self.rect = screen.split_top(theme.top_bar).0;
        if let Some(b) = &mut self.back {
            b.place_at(
                Point::new(screen.x + theme.margin + theme.target / 2 - theme.mm(2.0), self.rect.center().y),
                theme,
            );
        }
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn is_pressed(&self) -> bool {
        self.back.as_ref().is_some_and(IconButton::is_pressed)
    }

    /// True when the back arrow was tapped.
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        self.back.as_mut().is_some_and(|b| b.on_gesture(g))
    }

    /// Where the title goes, clear of the battery when it shows.
    pub fn title_rect(&self, t: &Theme, battery: bool) -> Rect {
        let x = self.rect.x + t.margin + if self.back.is_some() { t.target - t.mm(1.0) } else { 0 };
        let trailing = if battery { t.mm(32.0) } else { 0 }.max(self.trailing);
        Rect::new(x, self.rect.y, self.rect.right() - t.margin - x - trailing, self.rect.h)
    }

    /// The title or, where it doesn't fit `room`, the short one.
    pub fn title_for(&self, text: &mut TextRenderer, style: TextStyle, room: Rect) -> &str {
        match &self.short_title {
            Some(short) if text.width(&self.title, style) > room.w as f32 => short,
            _ => &self.title,
        }
    }

    /// A screen's own title shrinks a little before it is cut short; a book's
    /// keeps its size.
    pub fn fit_style(&self, text: &mut TextRenderer, label: &str, style: TextStyle, room: Rect) -> TextStyle {
        if self.serif { shrink_to_fit(text, label, style, room.w) } else { style }
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        if let Some(b) = &self.back {
            b.draw(cx);
        }
        let style = if self.serif { t.title } else { t.button };
        let title = self.title_rect(t, self.show_battery && cx.battery.is_some());
        let label = self.title_for(cx.text, style, title);
        let style = self.fit_style(cx.text, label, style, title);
        cx.line(label, style, title, HAlign::Left);
        if self.show_battery {
            cx.battery_indicator_right(self.rect.right() - t.margin, self.rect.y, self.rect.h);
        }
        if self.border {
            cx.hline(self.rect.bottom(), self.rect.x, self.rect.right(), t.border, INK);
        }
    }
}
