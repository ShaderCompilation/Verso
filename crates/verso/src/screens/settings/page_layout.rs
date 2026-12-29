//! Settings → Reading → Page layout: full-screen `LayoutView` (bars, slots,
//! progress line, chapter marks, margins and Reset) over sample page data.
//! It opens on the layout books of text use, and its selector only chooses
//! which of the two layouts to edit: which one a kind of book uses is switched
//! in the reader. Changes save immediately on tap (or on lift after a held
//! margin stepper), to that layout alone, and apply to every kind of book
//! that uses it.
use std::time::Instant;

use crate::app_store::{BookGroup, LayoutSlot, Settings, Store};
use crate::i18n::L10n;
use crate::screens::reader::layout::{LayoutEvent, LayoutView, sample_data, sample_toc};
use crate::screens::{Action, EventCx, RelayoutState, Screen};
use crate::ui::gesture::Gesture;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use verso_core::document::TocEntry;
use verso_core::geom::Rect;
use verso_core::page_layout::ProgressLine;

use super::{PageId, PendingSave, SettingsScreen};

/// The bars books of text show, for Reading's link row and Settings search.
pub(super) fn summary(s: &Settings, l10n: L10n) -> String {
    let l = s.page_layout_for(BookGroup::Books);
    let key = match (l.top.on, l.bottom.on) {
        (true, true) => "page-layout-top-bottom",
        (true, false) => "page-layout-top",
        (false, true) => "page-layout-bottom",
        (false, false) if l.progress != ProgressLine::Off => "page-layout-progress-only",
        (false, false) => "page-layout-none",
    };
    l10n.t(key).into_owned()
}

pub(super) struct PageLayoutScreen {
    store: Store,
    view: LayoutView,
    sample_toc: Vec<TocEntry>,
    /// The layout with an edit still to be saved. The selector may have moved
    /// on from it by then.
    pending: PendingSave<LayoutSlot>,
}

/// Saves the view's layout in `slot`, and nothing else.
fn save_slot(view: &LayoutView, slot: LayoutSlot, s: &mut Settings) {
    s.set_page_layout(slot, view.layouts().get(slot));
}

impl PageLayoutScreen {
    pub(super) fn new(t: &Theme, screen: Rect, store: Store) -> Self {
        let settings = store.settings();
        let pending = PendingSave::new(&store);
        let slot = settings.layout_for.get(BookGroup::Books);
        let view = LayoutView::new(t, screen, &settings.page_layouts(), slot, &settings.typography, store.l10n());
        Self { store, view, sample_toc: sample_toc(), pending }
    }

    fn flush_save(&mut self, cx: &mut EventCx) {
        let view = &self.view;
        if !self.pending.flush(&self.store, cx, "settings-what-page-layout", |slot, s| save_slot(view, slot, s)) {
            self.view.reset(self.store.settings().page_layouts());
        }
    }
}

impl Screen for PageLayoutScreen {
    fn name(&self) -> &'static str {
        PageId::PageLayout.log_name()
    }

    fn relayout_state(&self, state: &mut RelayoutState) {
        state.settings.push(SettingsScreen::Page(PageId::PageLayout));
    }

    fn can_auto_turn(&self) -> bool {
        !self.pending.is_pending() && !self.view.picker_open()
    }

    /// The selector takes the battery's place in the top bar.
    fn shows_live_battery(&self) -> bool {
        false
    }

    fn deadline(&self) -> Option<Instant> {
        self.view.deadline()
    }

    fn draw(&mut self, cx: &mut DrawCx) {
        let data = sample_data(&self.sample_toc, cx.l10n);
        self.view.draw(cx, &data);
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        let data = sample_data(&self.sample_toc, cx.l10n);
        let before = self.view.visual_state();
        let before_layouts = self.view.layouts().clone();
        let event = self.view.on_gesture(&g, cx.theme, &data);
        if event.is_some() || self.view.visual_state() != before {
            cx.redraw();
        }
        // Choosing a layout to edit changes neither, so it saves nothing.
        if *self.view.layouts() != before_layouts {
            self.pending.mark(self.view.editing());
        }
        if self.view.deadline().is_none() {
            self.flush_save(cx);
        }
        if matches!(event, Some(LayoutEvent::Close)) {
            self.flush_save(cx);
            return Action::Pop;
        }
        Action::None
    }

    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.view.on_tick(cx.now) {
            self.pending.mark(self.view.editing());
            cx.redraw();
        }
        Action::None
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        if self.pending.changed_elsewhere(&self.store) {
            self.view.reset(self.store.settings().page_layouts());
            cx.redraw();
        }
    }

    fn on_sleep(&mut self) {
        self.pending.flush_on_sleep(&self.store, "page layout", |slot, s| save_slot(&self.view, slot, s));
    }

    fn on_quit(&mut self) -> anyhow::Result<()> {
        self.pending.flush_on_quit(&self.store, |slot, s| save_slot(&self.view, slot, s))
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::tests::{back, draw, tap, with_cx};
    use super::*;
    use verso_core::page_layout::{BarItem, Margins};

    const PW: Rect = Rect { x: 0, y: 0, w: 1272, h: 1696 };

    #[test]
    fn bars_slots_margins_and_back_save_and_pop() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = Theme::for_dpi(300);
        let mut s = PageLayoutScreen::new(&t, PW, store.clone());
        draw(&mut s, &t, PW);
        assert_eq!(summary(&store.settings(), L10n::default()), "Bottom bar");

        // Turn top bar on.
        let top_toggle = s.view.bar_toggle(0);
        tap(&mut s, &t, PW, top_toggle);
        assert!(store.settings().page_layout.top.on);
        assert_eq!(summary(&store.settings(), L10n::default()), "Top & bottom bars");

        // Open a slot picker and pick Battery.
        let slot = s.view.slot(&t, 0, 1);
        tap(&mut s, &t, PW, slot);
        assert!(s.view.picker_open());
        assert!(!s.can_auto_turn());
        let battery = s.view.picker_item(&t, BarItem::Battery);
        tap(&mut s, &t, PW, battery);
        assert!(!s.view.picker_open());
        assert_eq!(store.settings().page_layout.top.slots[1], Some(BarItem::Battery));

        // Tap Side margin + saves immediately.
        let side_more = s.view.margin_more(0);
        let default_sides = Margins::default().sides;
        tap(&mut s, &t, PW, side_more);
        assert_eq!(store.settings().page_layout.margins.sides, default_sides + 1);

        // Hold-to-repeat on Side margin saves once on lift.
        let saves_before = store.settings_saves();
        let p = side_more.center();
        let mut redraw = false;
        with_cx(&t, PW, &mut redraw, |cx| {
            s.on_gesture(Gesture::Down(p), cx);
            s.on_gesture(Gesture::LongPress(p), cx);
        });
        assert!(s.pending.is_pending());
        assert_eq!(store.settings_saves(), saves_before);
        let due = s.deadline().expect("repeat deadline");
        with_cx(&t, PW, &mut redraw, |cx| {
            cx.now = due;
            s.on_tick(cx);
        });
        with_cx(&t, PW, &mut redraw, |cx| {
            s.on_gesture(Gesture::End(p), cx);
        });
        assert!(!s.pending.is_pending());
        assert_eq!(store.settings_saves(), saves_before + 1);
        assert_eq!(store.settings().page_layout.margins.sides, default_sides + 3);

        // Reset restores default margins.
        let reset = s.view.reset_rect();
        tap(&mut s, &t, PW, reset);
        assert_eq!(store.settings().page_layout.margins, Margins::default());

        // Back pops cleanly.
        assert!(matches!(tap(&mut s, &t, PW, back(&t)).0, Action::Pop));
    }

    #[test]
    fn the_selector_only_chooses_what_to_edit() {
        use LayoutSlot::{First, Second};
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store.update_settings(|s| s.layout_for.books = Second).unwrap();
        let first = store.settings().page_layout;
        let t = Theme::for_dpi(300);
        let mut s = PageLayoutScreen::new(&t, PW, store.clone());
        assert_eq!(s.view.editing(), Second, "opens on the Books layout");

        // Looking at both saves nothing.
        let saves = store.settings_saves();
        for slot in [First, Second, First] {
            let p = s.view.selector_rect(slot).unwrap();
            tap(&mut s, &t, PW, p);
            assert_eq!(s.view.editing(), slot);
        }
        assert_eq!(store.settings_saves(), saves);

        // A held stepper whose lift never came, then the other layout: the
        // step is saved where it was made.
        let p = s.view.margin_more(0).center();
        with_cx(&t, PW, &mut false, |cx| {
            s.on_gesture(Gesture::Down(p), cx);
            s.on_gesture(Gesture::LongPress(p), cx);
        });
        assert_eq!(store.settings_saves(), saves);
        let second = s.view.selector_rect(Second).unwrap();
        tap(&mut s, &t, PW, second);
        assert!(s.view.editing() == Second && s.deadline().is_none() && !s.pending.is_pending());
        let saved = store.settings();
        assert_eq!(saved.page_layout.margins.sides, first.margins.sides + 1);
        assert_eq!(saved.second_layout, None);

        // Layout 2's first edit saves it, and only it; the choice stays.
        let toggle = s.view.bar_toggle(0);
        tap(&mut s, &t, PW, toggle);
        let now = store.settings();
        assert!(now.second_layout.is_some_and(|l| l.top.on));
        assert_eq!((now.page_layout, now.layout_for), (saved.page_layout, saved.layout_for));
    }
}
