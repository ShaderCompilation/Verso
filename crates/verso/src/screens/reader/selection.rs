//! The temporary selection's touches and drawing. The selection itself (one
//! engine request in flight, the queued focus, the release's quotation) is
//! `verso_core::reader::selection`'s `Selecting`, which this derefs to.
use crate::platform::RefreshMode;
use crate::screens::EventCx;
use crate::ui::{gesture::Gesture, widget::DrawCx};
use verso_core::document::{
    Selection,
    thread::{SelectionRequest, Worker},
};
use verso_core::geom::{Point, Rect};
use verso_core::reader::selection::{Received, Selecting};

#[derive(Default)]
pub(super) struct SelectionState {
    selecting: Selecting,
    captured: bool,
    moved: bool,
    offset: Point,
}

impl std::ops::Deref for SelectionState {
    type Target = Selecting;
    fn deref(&self) -> &Selecting {
        &self.selecting
    }
}

impl std::ops::DerefMut for SelectionState {
    fn deref_mut(&mut self) -> &mut Selecting {
        &mut self.selecting
    }
}

impl SelectionState {
    /// The current touch is the selection's, as one that dismissed it is.
    pub fn owns_touch(&self) -> bool {
        self.captured
    }

    pub fn adjusting(&self, g: Gesture, theme: &crate::ui::theme::Theme, cover: Option<Rect>) -> bool {
        if self.captured {
            return !matches!(g, Gesture::Down(_));
        }
        matches!(g, Gesture::Down(p) if self.on_handle(p, theme, cover))
    }

    /// Whether a touch at `p` would grab one of the selection's handles.
    /// `cover` is an overlay over the page: see `handles`.
    pub fn on_handle(&self, p: Point, theme: &crate::ui::theme::Theme, cover: Option<Rect>) -> bool {
        self.handles(theme.mm(1.2).max(2), cover)
            .is_some_and(|handles| handles.iter().any(|(center, _)| center.distance(p) <= theme.mm(4.0) as f32))
    }

    /// `Selecting::fit`, but not while a touch holds the selection.
    pub fn fit(&mut self, units: std::ops::Range<usize>, context: SelectionRequest, worker: &Worker) -> bool {
        !self.captured && self.selecting.fit(units, context, worker)
    }

    pub fn sleep(&mut self) {
        self.clear();
        self.captured = false;
    }

    /// Each handle's dot and the point on its line it drags. A handle whose
    /// line is under `cover` is hidden like one off the page: its dot sits
    /// outside the line and would otherwise stick out of the overlay.
    fn handles(&self, radius: i32, cover: Option<Rect>) -> Option<[(Point, Point); 2]> {
        let selection = self.selected.as_ref()?;
        let first = selection.rects.first()?;
        let last = selection.rects.last()?;
        let shown = |line: &Rect| cover.is_none_or(|c| !c.contains(line.center()));
        let (start_x, start_target_x) =
            if selection.start_rtl { (first.right(), first.right() - 1) } else { (first.x, first.x + 1) };
        let (end_x, end_target_x) =
            if selection.end_rtl { (last.x, last.x + 1) } else { (last.right(), last.right() - 1) };
        Some([
            (
                if selection.start_visible && shown(first) {
                    Point::new(start_x, first.y - radius)
                } else {
                    Point::new(-10000, -10000)
                },
                Point::new(start_target_x, first.center().y),
            ),
            (
                if selection.end_visible && shown(last) {
                    Point::new(end_x, last.bottom() + radius)
                } else {
                    Point::new(-10000, -10000)
                },
                Point::new(end_target_x, last.center().y),
            ),
        ])
    }

    pub fn draw(&self, cx: &mut DrawCx, cover: Option<Rect>) {
        let Some(selection) = &self.selected else { return };
        for rect in &selection.rects {
            cx.canvas.invert_rect(*rect);
        }
        let radius = cx.theme.mm(1.2).max(2);
        if let Some(handles) = self.handles(radius, cover) {
            for (center, target) in handles {
                if center.x < 0 {
                    continue;
                }
                cx.fill(Rect::new(center.x - 1, target.y.min(center.y), 3, (center.y - target.y).abs()), 0);
                cx.canvas.fill_circle(center.x as f32, center.y as f32, radius as f32, 0);
            }
        }
        if self.dragging() {
            // Fast (DU) updates keep drag feedback responsive; App draws
            // them in black and white and cleans them up once the touch ends.
            cx.hint(cx.canvas.bounds(), RefreshMode::Fast);
        }
    }

    /// The dragged point at `p`, where the touch is.
    fn focus(&mut self, p: Point, context: SelectionRequest, worker: &Worker) {
        let focus = Point::new(p.x - self.offset.x, p.y - self.offset.y);
        self.selecting.focus(focus, context, worker);
    }

    /// Returns true for every event in a touch owned by selection, including
    /// touches dismissing a selection and blank-area long presses.
    pub fn on_gesture(&mut self, g: Gesture, context: SelectionRequest, worker: &Worker, cx: &mut EventCx) -> bool {
        // A timer missed until finger-up can deliver LongPress without End.
        // Every fresh Down still starts a fresh contact.
        if matches!(g, Gesture::Down(_)) {
            self.captured = false;
            self.selecting.touch();
        }
        match g {
            Gesture::Down(p) if self.selected.is_some() || self.busy() => {
                self.captured = true;
                self.moved = false;
                let radius = cx.theme.mm(1.2).max(2);
                let handle = self.handles(radius, None).and_then(|handles| {
                    handles
                        .into_iter()
                        .enumerate()
                        .filter(|(_, (center, _))| center.distance(p) <= cx.theme.mm(4.0) as f32)
                        .min_by(|(_, (a, _)), (_, (b, _))| a.distance(p).total_cmp(&b.distance(p)))
                });
                if let Some((index, (_, target))) = handle {
                    self.selecting.grab(index);
                    self.offset = Point::new(p.x - target.x, p.y - target.y);
                } else if self.extending {
                    self.offset = Point::default();
                    self.selecting.drag_from(p, context, worker);
                } else {
                    self.clear();
                    cx.redraw();
                }
                true
            }
            Gesture::LongPress(p) if !self.captured => {
                self.captured = true;
                self.moved = false;
                self.offset = Point::default();
                self.selecting.word(p, context, worker);
                true
            }
            Gesture::Move(p) if self.captured => {
                if self.dragging() {
                    self.moved = true;
                    self.focus(p, context, worker);
                }
                true
            }
            _ if self.captured => {
                if g.ends_touch() {
                    let last = (self.dragging() && (self.moved || matches!(g, Gesture::Swipe { .. }))).then(|| {
                        let p = g.pos();
                        Point::new(p.x - self.offset.x, p.y - self.offset.y)
                    });
                    self.selecting.release(last, context, worker);
                    self.captured = false;
                }
                true
            }
            _ => false,
        }
    }

    pub fn receive(
        &mut self,
        request: SelectionRequest,
        result: Result<Option<Selection>, String>,
        context: Option<SelectionRequest>,
        worker: &Worker,
        cx: &mut EventCx,
    ) {
        match self.selecting.receive(request, result, context, worker) {
            Received::Selected => cx.redraw(),
            Received::Failed(_) => cx.toast(cx.l10n.t("reader-select-text-error"), None),
            Received::Stale | Received::Blank => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{gesture::Direction, theme::Theme};
    use verso_core::document::{Position, SelectionQuery, TextRange, thread::Command};

    fn with_context(
        test: impl FnOnce(&mut SelectionState, &Worker, &std::sync::mpsc::Receiver<Command>, &mut EventCx),
    ) {
        let (worker, commands) = Worker::recording_stub();
        let mut state = SelectionState::default();
        let theme = Theme::for_dpi(150);
        let mut cx = EventCx {
            theme: &theme,
            screen: Rect::new(0, 0, 600, 800),
            now: std::time::Instant::now(),
            toast: &mut None,
            forced: &mut Vec::new(),
            needs_redraw: &mut false,
            swipe: &mut None,
            battery: None,
            dark: false,
            l10n: crate::i18n::L10n::default(),
        };
        test(&mut state, &worker, &commands, &mut cx);
    }
    const CONTEXT: SelectionRequest = SelectionRequest { generation: 7, page: 3, id: 0 };
    fn selected(text: &str) -> Selection {
        Selection {
            range: TextRange { start: Position("start".into()), end: Position("end".into()) },
            text: text.into(),
            rects: vec![Rect::new(100, 100, 200, 30)],
            start_page: 0,
            end_page: 0,
            start_visible: true,
            end_visible: true,
            start_rtl: false,
            end_rtl: false,
            context: None,
            offset: None,
        }
    }
    fn next(commands: &std::sync::mpsc::Receiver<Command>) -> (SelectionRequest, SelectionQuery) {
        match commands.try_recv().unwrap() {
            Command::Select { request, query } => (request, query),
            _ => panic!("expected selection request"),
        }
    }

    #[test]
    fn handles_keep_opposite_endpoint_and_consume_swipes_and_dismissal() {
        with_context(|state, worker, commands, cx| {
            state.selected = Some(selected("passage"));
            let end = state.handles(cx.theme.mm(1.2), None).unwrap()[1].0;
            assert!(state.on_gesture(Gesture::Down(end), CONTEXT, worker, cx));
            let to = Point::new(end.x - 250, end.y);
            assert!(state.on_gesture(Gesture::Move(to), CONTEXT, worker, cx));
            let (request, query) = next(commands);
            match query {
                SelectionQuery::Extend { anchor, focus } => {
                    assert_eq!(anchor.start, Position("start".into()));
                    assert_eq!(anchor.end, anchor.start);
                    assert_eq!(focus, Point::new(49, 115));
                }
                _ => panic!("expected handle adjustment"),
            }
            assert!(state.on_gesture(Gesture::Swipe { dir: Direction::Left, from: end, to }, CONTEXT, worker, cx));
            state.receive(request, Ok(None), Some(CONTEXT), worker, cx);
            assert_eq!(state.selected.as_ref().unwrap().text, "passage", "blank drag preserves selection");
            // The release's point, queued behind that reply, keeps the grab's offset.
            let (_, query) = next(commands);
            assert!(matches!(query, SelectionQuery::Extend { focus: Point { x: 49, y: 115 }, .. }));
            let outside = Point::new(590, 600);
            assert!(state.on_gesture(Gesture::Down(outside), CONTEXT, worker, cx));
            assert!(state.selected.is_none());
            assert!(state.on_gesture(Gesture::Tap(outside), CONTEXT, worker, cx));
            assert!(!state.on_gesture(Gesture::Down(outside), CONTEXT, worker, cx));
            assert!(!state.on_gesture(Gesture::Tap(outside), CONTEXT, worker, cx));

            // An RTL start handle drags its line's right edge and keeps the end
            // fixed; a drag reply (no text) moves the end handle to the edge its
            // new endpoint's direction gives.
            state.clear();
            while commands.try_recv().is_ok() {}
            state.selected = Some(Selection { start_rtl: true, ..selected("passage") });
            let first = state.selected.as_ref().unwrap().rects[0];
            let start = state.handles(cx.theme.mm(1.2), None).unwrap()[0].0;
            assert_eq!(start.x, first.right());
            assert!(state.on_gesture(Gesture::Down(start), CONTEXT, worker, cx));
            assert!(state.on_gesture(Gesture::Move(Point::new(start.x - 100, start.y)), CONTEXT, worker, cx));
            let (request, query) = next(commands);
            match query {
                SelectionQuery::Extend { anchor, focus } => {
                    assert_eq!((&anchor.start, &anchor.end), (&Position("end".into()), &Position("end".into())));
                    assert_eq!(focus, Point::new(first.right() - 1 - 100, first.center().y));
                }
                _ => panic!("expected handle adjustment"),
            }
            let reply = Selection { text: String::new(), start_rtl: true, end_rtl: true, ..selected("") };
            state.receive(request, Ok(Some(reply)), Some(CONTEXT), worker, cx);
            assert_eq!(state.handles(cx.theme.mm(1.2), None).unwrap()[1].0.x, first.x, "end handle follows the reply");
        });
    }

    #[test]
    fn blank_long_press_with_a_missed_release_does_not_capture_the_next_touch() {
        with_context(|state, worker, commands, cx| {
            let p = Point::new(590, 10);
            state.on_gesture(Gesture::LongPress(p), CONTEXT, worker, cx);
            let (request, _) = next(commands);
            state.receive(request, Ok(None), Some(CONTEXT), worker, cx);
            assert!(!state.on_gesture(Gesture::Down(p), CONTEXT, worker, cx));
            assert!(!state.on_gesture(Gesture::Tap(p), CONTEXT, worker, cx));
        });
    }

    #[test]
    fn extending_pages_preserves_endpoints_hides_false_and_covered_handles_and_rejects_old_replies() {
        with_context(|state, worker, commands, cx| {
            let initial = selected("passage");
            state.selected = Some(initial.clone());
            // As a dragged start handle leaves it.
            state.grab(0);
            state.extend();
            let next_page = SelectionRequest { page: 4, ..CONTEXT };
            state.page(next_page, worker);
            let (geometry, query) = next(commands);
            assert!(matches!(query,SelectionQuery::Geometry(ref r) if *r==initial.range));
            assert_eq!(state.selected.as_ref().unwrap().range, initial.range);
            assert!(state.handles(3, None).is_none());
            let mut visible = initial.clone();
            visible.start_visible = false;
            visible.text.clear();
            state.receive(geometry, Ok(Some(visible)), Some(next_page), worker, cx);
            assert_eq!(state.selected.as_ref().unwrap().text, "passage");
            assert!(state.handles(3, None).unwrap()[0].0.x < 0);
            let last = *state.selected.as_ref().unwrap().rects.last().unwrap();
            assert!(state.handles(3, None).unwrap()[1].0.x >= 0);
            assert!(state.handles(3, Some(last)).unwrap()[1].0.x < 0, "its line is under an overlay");
            state.on_gesture(Gesture::Down(Point::new(350, 110)), next_page, worker, cx);
            let (request, query) = next(commands);
            assert!(matches!(query,SelectionQuery::Extend{anchor,..} if anchor==initial.range));
            state.receive(request, Ok(Some(selected("wrong"))), Some(CONTEXT), worker, cx);
            assert_eq!(state.selected.as_ref().unwrap().text, "passage");
            state.sleep();
            assert!(!state.extending);
            state.receive(request, Ok(Some(selected("late"))), Some(next_page), worker, cx);
            assert!(state.selected.is_none());
        });
    }

    #[test]
    fn dragging_hints_fast_refresh_and_release_clears_it() {
        with_context(|state, worker, commands, cx| {
            let mut canvas = crate::gfx::Canvas::new(600, 800);
            let mut text = crate::gfx::TextRenderer::new();
            let mut icons = crate::gfx::IconRenderer::default();
            state.on_gesture(Gesture::LongPress(Point::new(120, 110)), CONTEXT, worker, cx);
            let (word, _) = next(commands);
            state.receive(word, Ok(Some(selected("word"))), Some(CONTEXT), worker, cx);
            let mut hints = Vec::new();
            state.draw(&mut DrawCx::english(&mut canvas, &mut text, &mut icons, cx.theme, &mut hints), None);
            assert!(hints.iter().any(|h| h.mode == RefreshMode::Fast), "dragging should hint Fast refresh");
            state.on_gesture(Gesture::End(Point::new(120, 110)), CONTEXT, worker, cx);
            hints.clear();
            state.draw(&mut DrawCx::english(&mut canvas, &mut text, &mut icons, cx.theme, &mut hints), None);
            assert!(hints.is_empty(), "releasing should stop hinting Fast refresh");
        });
    }

    #[test]
    fn handles_place_center_and_target_by_endpoint_direction() {
        let r = 6;
        let first = Rect::new(100, 100, 120, 30);
        let last = Rect::new(80, 140, 140, 30);
        let ltr_start = (Point::new(first.x, first.y - r), Point::new(first.x + 1, first.center().y));
        let rtl_start = (Point::new(first.right(), first.y - r), Point::new(first.right() - 1, first.center().y));
        let ltr_end = (Point::new(last.right(), last.bottom() + r), Point::new(last.right() - 1, last.center().y));
        let rtl_end = (Point::new(last.x, last.bottom() + r), Point::new(last.x + 1, last.center().y));

        let mut state = SelectionState::default();
        for ((start_rtl, end_rtl), expected) in [
            ((false, false), [ltr_start, ltr_end]),
            ((true, true), [rtl_start, rtl_end]),
            ((true, false), [rtl_start, ltr_end]),
            ((false, true), [ltr_start, rtl_end]),
        ] {
            state.selected = Some(Selection { rects: vec![first, last], start_rtl, end_rtl, ..selected("text") });
            assert_eq!(state.handles(r, None), Some(expected), "{start_rtl} {end_rtl}");
        }
    }
}
