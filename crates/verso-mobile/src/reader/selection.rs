//! Selection with handles for the phone reader: the core
//! `Selecting` state machine driven by Kotlin's long press and handle drags,
//! snapshots as flat records, clearing with the page and layout, and the
//! highlight/hit-test helpers around the annotations state.
//!
//! `Selecting::fit` leaves "not while a touch holds the selection" to the app:
//! `SelectionState::touch_holds` records that for it.

use std::collections::VecDeque;

use unicode_script::{Script, UnicodeScript};
use verso_core::document::thread::{Command, PageWordsRequest, SelectionRequest};
use verso_core::document::{Position, Selection, SelectionQuery, TextRange};
use verso_core::geom::{Point, Rect};
use verso_core::reader::selection::{Received, Selecting};

use super::types::{
    HighlightColor, HighlightStyle, ReaderEvent, ReaderPageWords, ReaderSelection, SelectionAdjust, SelectionHandle,
    SelectionHandleGeometry, SelectionRect,
};
use super::{Phase, Session};

#[derive(Clone)]
struct DragOrigin {
    /// The layout `page` counts in; a two-page fallback starts another.
    generation: u64,
    page: usize,
    position: Position,
    range: Option<TextRange>,
}

#[derive(Default)]
pub(super) struct SelectionState {
    selecting: Selecting,
    /// The layout generation and page whose coordinates the selected rects use.
    generation: Option<u64>,
    page: Option<usize>,
    /// A handle drag began with this handle and hasn't ended.
    held: Option<SelectionHandle>,
    /// Selection forced a fallback from two facing pages to one.
    fallback: bool,
    /// The finger lifted while a two-page selection request was still in flight.
    fallback_on_reply: bool,
    /// Range to select again once the single-page fallback layout arrives.
    pending_restore: Option<TextRange>,
    /// Original page and range before the current drag started, for pointer cancellation.
    drag_origin: Option<DragOrigin>,
    /// Preserve the selection across the next `go_to_with_share` initiated by selection itself.
    keep_on_turn: bool,
    /// Edge continuation waiting for `(target_page, forward, release_when_done)` to present.
    pending_edge_turn: Option<(usize, bool, bool)>,
    /// Edge continuation waiting for a two-to-one fallback layout to settle first.
    pending_fallback_edge: Option<(bool, bool)>,
    /// Show start/end waiting for `target_page` to present before fetching geometry.
    pending_show_page: Option<usize>,
    /// Follow the selection's `end_page` when the next adjustment reply lands.
    follow_end_on_reply: bool,
    /// Steps tapped while an earlier one was still on its way, run in order
    /// once it is done, so each starts from the range the last one made.
    steps: VecDeque<SelectionAdjust>,
    /// Monotonic id for on-demand `PageWords` requests.
    next_words_id: u64,
    pending_words_id: Option<u64>,
}

impl SelectionState {
    pub(super) fn selected(&self) -> Option<&Selection> {
        self.selecting.selected.as_ref()
    }

    pub(super) fn busy(&self) -> bool {
        self.selecting.busy()
    }

    pub(super) fn active(&self) -> bool {
        self.selecting.active() || self.pending_restore.is_some() || self.has_pending_turn()
    }

    pub(super) fn suppressed(&self) -> bool {
        self.fallback || self.pending_restore.is_some()
    }

    pub(super) fn has_pending_restore(&self) -> bool {
        self.pending_restore.is_some()
    }

    pub(super) fn has_pending_turn(&self) -> bool {
        self.pending_edge_turn.is_some() || self.pending_fallback_edge.is_some() || self.pending_show_page.is_some()
    }

    pub(super) fn take_keep_on_turn(&mut self) -> bool {
        std::mem::take(&mut self.keep_on_turn)
    }

    /// A touch holds the selection: a handle drag, or a drag extending the
    /// word. `Selecting::fit` leaves this check to the app.
    fn touch_holds(&self) -> bool {
        self.held.is_some() || self.selecting.dragging()
    }

    /// The range is still changing: a touch holds it, a reply is due or steps wait.
    pub(super) fn unsettled(&self) -> bool {
        self.busy() || self.touch_holds() || !self.steps.is_empty()
    }

    /// A step has to wait: a reply, a page or a layout is still on its way.
    fn step_waits(&self) -> bool {
        self.busy() || self.has_pending_turn() || self.has_pending_restore()
    }

    fn clear(&mut self) {
        self.selecting.clear();
        self.generation = None;
        self.page = None;
        self.held = None;
        self.fallback = false;
        self.fallback_on_reply = false;
        self.pending_restore = None;
        self.drag_origin = None;
        self.keep_on_turn = false;
        self.pending_edge_turn = None;
        self.pending_fallback_edge = None;
        self.pending_show_page = None;
        self.follow_end_on_reply = false;
        self.steps.clear();
    }
}

fn handle_geometry(selection: &Selection, handle: SelectionHandle) -> SelectionHandleGeometry {
    let start = handle == SelectionHandle::Start;
    let rtl = if start { selection.start_rtl } else { selection.end_rtl };
    let visible = if start { selection.start_visible } else { selection.end_visible };
    let rect = if start { selection.rects.first() } else { selection.rects.last() };
    let Some(rect) = rect else {
        return SelectionHandleGeometry {
            anchor_x: 0,
            anchor_y: 0,
            edge_x: 0,
            edge_y: 0,
            above: start,
            visible: false,
            rtl,
        };
    };
    let (edge_x, anchor_x) = match (start, rtl) {
        (true, true) => (rect.right(), rect.right() - 1),
        (true, false) => (rect.x, rect.x + 1),
        (false, true) => (rect.x, rect.x + 1),
        (false, false) => (rect.right(), rect.right() - 1),
    };
    let (edge_y, anchor_y) = if start { (rect.y, rect.center().y) } else { (rect.bottom(), rect.center().y) };
    SelectionHandleGeometry {
        anchor_x,
        anchor_y,
        edge_x,
        edge_y,
        above: start,
        visible: visible && !rect.is_empty(),
        rtl,
    }
}

/// Whether `text` has more than one of the units a long press selects: words,
/// or characters in the scripts written without spaces (`no_space_letter` in
/// `verso_cre.cpp`). A vowel sign there counts as one more, which at worst
/// offers a Shorten that changes nothing.
pub(super) fn several_words(text: &str) -> bool {
    let spaceless = |c: char| {
        matches!(
            c.script(),
            Script::Han
                | Script::Hiragana
                | Script::Katakana
                | Script::Thai
                | Script::Lao
                | Script::Khmer
                | Script::Myanmar
        )
    };
    text.split_whitespace().count() > 1
        || text.chars().any(spaceless) && text.chars().filter(|c| c.is_alphanumeric()).count() > 1
}

impl Session {
    /// The page a drag starts on, to go back to when it is cancelled.
    fn drag_origin(&self, range: Option<TextRange>) -> Option<DragOrigin> {
        self.shown.as_ref().map(|page| DragOrigin {
            generation: page.generation,
            page: page.number,
            position: page.position.clone(),
            range,
        })
    }

    /// Takes the released passage once the phone's touch handling consumed
    /// it, for the session tests.
    #[cfg(test)]
    pub(super) fn take_released_for_test(&mut self) -> Option<String> {
        self.selection.selecting.take_released()
    }

    /// The page the selection may run on: the displayed current-generation
    /// page of a reflowable book, and not while a layout is under way.
    pub(super) fn selection_context(&self) -> Option<SelectionRequest> {
        if self.phase != Phase::Open || self.laying_out || self.fixed || self.pdf.is_some() {
            return None;
        }
        self.shown.as_ref().filter(|page| page.generation == self.cache.generation).map(|page| SelectionRequest {
            generation: page.generation,
            page: page.number,
            id: 0,
        })
    }

    /// The selection as Kotlin sees it, without waiting for the engine.
    pub(super) fn selection_snapshot(&self) -> Option<ReaderSelection> {
        let selection = self.selection.selected()?;
        let page = self.selection.page.unwrap_or(selection.start_page) as u32;
        let generation = self.selection.generation.unwrap_or(self.cache.generation);
        let rects = selection.rects.iter().map(|r| SelectionRect { x: r.x, y: r.y, width: r.w, height: r.h }).collect();
        let can_save = self.phase == Phase::Open
            && self.annotations.can_save()
            && !self.selection.unsettled()
            && !selection.text.is_empty()
            && !selection.range.start.0.is_empty()
            && !selection.range.end.0.is_empty();
        let end_page = selection.end_page.max(selection.start_page) as u32;
        let can_shorten = end_page > selection.start_page as u32 || several_words(&selection.text);
        Some(ReaderSelection {
            generation,
            page,
            text: selection.text.clone(),
            rects,
            start_visible: selection.start_visible,
            end_visible: selection.end_visible,
            start_rtl: selection.start_rtl,
            end_rtl: selection.end_rtl,
            start_position: selection.range.start.0.clone(),
            end_position: selection.range.end.0.clone(),
            start_page: selection.start_page as u32,
            end_page,
            can_shorten,
            start_handle: handle_geometry(selection, SelectionHandle::Start),
            end_handle: handle_geometry(selection, SelectionHandle::End),
            can_save,
        })
    }

    pub(super) fn emit_selection(&mut self) {
        let selection = self.selection_snapshot();
        self.events.push(ReaderEvent::Selection { selection });
    }

    /// Clears the active selection (the public `clear_selection`), restoring
    /// facing pages when selection had forced a single-page layout.
    pub(super) fn clear_selection(&mut self) -> bool {
        if self.adjusting.is_some() {
            return self.cancel_highlight_adjust();
        }
        let cleared = self.clear_selection_state();
        if self.phase == Phase::Open && self.two_pages() != self.layout_two_pages {
            self.relayout();
        }
        cleared
    }

    /// `drop_selection`, ending the range adjustment the selection belonged to:
    /// without it the highlight would stay hidden and new selections refused.
    pub(super) fn clear_selection_state(&mut self) -> bool {
        let active = self.drop_selection();
        if self.adjusting.as_ref().is_some_and(|adjust| adjust.seeded) {
            self.stop_adjusting(true);
        }
        active
    }

    /// Drops the selection (and any request in flight) and tells Kotlin when
    /// there was one. True when one was active.
    fn drop_selection(&mut self) -> bool {
        let active = self.selection.active();
        self.selection.clear();
        if active {
            self.events.push(ReaderEvent::Selection { selection: None });
        }
        active
    }

    /// Long-press word select at `(x, y)` on the displayed page. The touch
    /// holds the selection until `end_handle_drag`, so a drag can extend it
    /// and nothing saves it under the finger. Refused while a saved
    /// highlight's range is being adjusted: that selection is the edit.
    pub(super) fn start_selection(&mut self, x: i32, y: i32) -> bool {
        if self.adjusting.is_some() {
            return false;
        }
        let Some(context) = self.selection_context() else {
            self.clear_selection_state();
            return false;
        };
        let before = self.selection_snapshot();
        let origin = self.drag_origin(None);
        let selecting = &mut self.selection.selecting;
        let thread = &self.thread;
        thread.with_worker(|worker| selecting.word(Point::new(x, y), context, worker));
        self.selection.steps.clear();
        self.selection.generation = None;
        self.selection.page = None;
        self.selection.held = None;
        self.selection.drag_origin = origin;
        if self.selection_snapshot() != before {
            self.emit_selection();
        }
        true
    }

    /// Starts dragging `handle` of the active selection.
    pub(super) fn begin_handle_drag(&mut self, handle: SelectionHandle) -> bool {
        if self.selection_context().is_none() {
            self.clear_selection_state();
            return false;
        }
        let Some((visible, has_rects, origin_range)) = self.selection.selected().map(|selected| {
            let visible = if handle == SelectionHandle::Start { selected.start_visible } else { selected.end_visible };
            (visible, !selected.rects.is_empty(), selected.range.clone())
        }) else {
            return false;
        };
        if !visible || !has_rects {
            return false;
        }
        let before = self.selection_snapshot();
        let index = if handle == SelectionHandle::Start { 0 } else { 1 };
        self.selection.selecting.grab(index);
        self.selection.steps.clear();
        self.selection.held = Some(handle);
        self.selection.drag_origin = self.drag_origin(Some(origin_range));
        if self.selection_snapshot() != before {
            self.emit_selection();
        }
        true
    }

    /// Moves the dragged end to `(x, y)`. `Selecting::focus` keeps at most one
    /// focus point queued while a request is in flight, coalescing touch moves.
    pub(super) fn drag_selection(&mut self, x: i32, y: i32) -> bool {
        let Some(context) = self.selection_context() else {
            if self.selection.has_pending_restore() {
                // The page is being laid out for this very selection.
                return true;
            }
            self.clear_selection_state();
            return false;
        };
        if !self.selection.active() {
            return false;
        }
        let p = Point::new(x, y);
        let held = self.selection.held;
        let selecting = &mut self.selection.selecting;
        let thread = &self.thread;
        if held.is_some() || selecting.dragging() {
            thread.with_worker(|worker| selecting.focus(p, context, worker));
        } else {
            // A drag on the selection without a grabbed handle extends from
            // the word the selection started on, as the Kindle's drag_from.
            thread.with_worker(|worker| selecting.drag_from(p, context, worker));
        }
        true
    }

    /// Ends the touch holding the selection (a handle drag or the long-press
    /// extension): `Selecting::release` asks for the final quotation once its
    /// last reply arrives. The release is consumed once here when no reply is
    /// pending, otherwise when the final reply is received.
    pub(super) fn end_handle_drag(&mut self) -> bool {
        // A page turn under way finishes the selection once its page shows. A
        // two-page fallback has already let go of the touch.
        let mut continuing = false;
        if let Some((.., release_when_done)) = &mut self.selection.pending_edge_turn {
            continuing = !std::mem::replace(release_when_done, true);
        }
        if let Some((_, release_when_done)) = &mut self.selection.pending_fallback_edge {
            continuing |= !std::mem::replace(release_when_done, true);
        }
        if self.selection.held.is_none() && !self.selection.selecting.dragging() {
            if continuing {
                self.selection.drag_origin = None;
            }
            return continuing;
        }
        let Some(context) = self.selection_context() else {
            self.clear_selection_state();
            return false;
        };
        let before = self.selection_snapshot();
        let selecting = &mut self.selection.selecting;
        let thread = &self.thread;
        thread.with_worker(|worker| selecting.release(None, context, worker));
        let _ = selecting.take_released();
        self.selection.held = None;
        self.selection.drag_origin = None;
        if self.layout_two_pages {
            if !self.selection.busy() {
                if let Some(range) = self.selection.selected().map(|s| s.range.clone()) {
                    self.enter_selection_fallback(range);
                    return true;
                }
            } else {
                self.selection.fallback_on_reply = true;
            }
        }
        if self.selection_snapshot() != before {
            self.emit_selection();
        }
        true
    }

    /// Cancels an active selection drag (e.g. `pointercancel`): restores the
    /// pre-drag page and selection if one existed, or clears selection and
    /// exits any two-page fallback cleanly.
    pub(super) fn cancel_selection_drag(&mut self) -> bool {
        let Some(origin) = self.selection.drag_origin.take() else {
            return self.clear_selection();
        };
        self.selection.held = None;
        self.selection.pending_edge_turn = None;
        self.selection.pending_fallback_edge = None;
        self.selection.pending_show_page = None;
        self.selection.follow_end_on_reply = false;
        self.selection.fallback_on_reply = false;
        self.selection.steps.clear();
        let current_page = self.shown.as_ref().map(|p| p.number);
        if self.laying_out || origin.generation != self.cache.generation {
            // Dropped to one page since: `origin.page` counts spreads.
            let restore = origin.range.is_some();
            if restore {
                self.drop_selection();
            } else {
                self.clear_selection_state();
            }
            self.selection.fallback = restore;
            self.selection.pending_restore = origin.range;
            self.anchor = origin.position;
            self.anchor_held = None;
            self.relayout_with(false, true);
            return true;
        }
        match origin.range {
            Some(range) => {
                self.selection.selecting.extend();
                self.selection.selecting.set_anchor(range.clone());
                // A continuation's page may still be on its way.
                if self.target.0 != origin.page {
                    self.selection.keep_on_turn = true;
                    self.go_to(origin.page, 0, false);
                }
                if current_page == Some(origin.page)
                    && let Some(context) = self.selection_context()
                {
                    let selecting = &mut self.selection.selecting;
                    let thread = &self.thread;
                    thread.with_worker(|worker| selecting.select_range(range, context, worker));
                    return true;
                }
                self.selection.pending_restore = Some(range);
                true
            }
            None => {
                let had_fallback = self.selection.fallback;
                self.clear_selection_state();
                if self.target.0 != origin.page {
                    self.go_to(origin.page, 0, false);
                } else if had_fallback && self.phase == Phase::Open && self.two_pages() != self.layout_two_pages {
                    self.relayout();
                }
                true
            }
        }
    }

    /// Turns one page forward or backward while keeping the selection anchor,
    /// extending onto the first word of the next page (or last word of the
    /// previous page). Used by edge continuation during drag and by the
    /// "Continue on next page" adjustment action.
    pub(super) fn continue_selection_page(&mut self, forward: bool) -> bool {
        let Some(context) = self.selection_context() else {
            return false;
        };
        let Some(selected) = self.selection.selected() else {
            return false;
        };
        if self.pages <= 1 {
            return false;
        }
        let target = if forward {
            if context.page + 1 >= self.pages {
                return false;
            }
            context.page + 1
        } else {
            if context.page == 0 {
                return false;
            }
            context.page - 1
        };
        // Avoid turning forward while dragging Start or backward while dragging End.
        if matches!(self.selection.held, Some(SelectionHandle::Start)) && forward {
            return false;
        }
        if matches!(self.selection.held, Some(SelectionHandle::End)) && !forward {
            return false;
        }
        let release_when_done = !self.selection.touch_holds();
        if self.layout_two_pages {
            let range = selected.range.clone();
            self.selection.selecting.extend();
            self.selection.pending_fallback_edge = Some((forward, release_when_done));
            self.enter_selection_fallback(range);
            return true;
        }
        self.selection.selecting.extend();
        self.selection.pending_edge_turn = Some((target, forward, release_when_done));
        self.selection.keep_on_turn = true;
        self.go_to(target, 0, true);
        true
    }

    /// Runs a precise adjustment action on the active selection, after the
    /// ones still on their way.
    pub(super) fn adjust_selection(&mut self, action: SelectionAdjust) -> bool {
        if self.selection.step_waits() {
            self.selection.steps.push_back(action);
            return true;
        }
        self.run_step(action)
    }

    fn run_step(&mut self, action: SelectionAdjust) -> bool {
        let Some(context) = self.selection_context() else {
            return false;
        };
        let Some(selected) = self.selection.selected() else {
            return false;
        };
        let range = selected.range.clone();
        let start_page = selected.start_page;
        let end_page = selected.end_page.max(start_page);
        match action {
            SelectionAdjust::ContinueNextPage => self.continue_selection_page(true),
            SelectionAdjust::ShowStart => {
                if start_page == context.page {
                    // The menu comes back with the selection's event.
                    self.emit_selection();
                    return true;
                }
                self.selection.selecting.extend();
                self.selection.pending_show_page = Some(start_page);
                self.selection.keep_on_turn = true;
                self.go_to(start_page, 0, false);
                true
            }
            SelectionAdjust::ShowEnd => {
                if end_page == context.page {
                    self.emit_selection();
                    return true;
                }
                self.selection.selecting.extend();
                self.selection.pending_show_page = Some(end_page);
                self.selection.keep_on_turn = true;
                self.go_to(end_page, 0, false);
                true
            }
            SelectionAdjust::ExtendWord | SelectionAdjust::ShortenWord | SelectionAdjust::SelectSentence => {
                let query = match action {
                    SelectionAdjust::ExtendWord => SelectionQuery::ExtendWord(range),
                    SelectionAdjust::ShortenWord => SelectionQuery::ShortenWord(range),
                    SelectionAdjust::SelectSentence => SelectionQuery::Sentence(range),
                    _ => unreachable!(),
                };
                self.selection.follow_end_on_reply =
                    matches!(action, SelectionAdjust::ExtendWord | SelectionAdjust::ShortenWord);
                let before = self.selection_snapshot();
                let selecting = &mut self.selection.selecting;
                let thread = &self.thread;
                thread.with_worker(|worker| selecting.adjust(query, context, worker));
                if self.selection_snapshot() != before {
                    self.emit_selection();
                }
                true
            }
        }
    }

    /// Requests selectable words for the displayed page (for More → Select text).
    pub(super) fn request_page_words(&mut self) -> bool {
        let Some(context) = self.selection_context() else {
            return false;
        };
        self.selection.next_words_id += 1;
        let id = self.selection.next_words_id;
        self.selection.pending_words_id = Some(id);
        self.thread.send(Command::PageWords(PageWordsRequest {
            generation: context.generation,
            page: context.page,
            id,
        }));
        true
    }

    /// Handles the book thread's answer to `Command::PageWords`.
    pub(super) fn receive_page_words(&mut self, request: PageWordsRequest, result: Result<Vec<String>, String>) {
        if self.selection.pending_words_id != Some(request.id) {
            return;
        }
        let Some(context) = self.selection_context() else {
            return;
        };
        if request.generation != context.generation || request.page != context.page {
            return;
        }
        self.selection.pending_words_id = None;
        match result {
            Ok(words) => {
                self.events.push(ReaderEvent::PageWordsReady {
                    words: ReaderPageWords { generation: request.generation, page: request.page as u32, words },
                });
            }
            Err(message) => log::warn!("page words: {message}"),
        }
    }

    /// Selects the `index`-th word on the displayed page (matching `PageWordsReady`).
    pub(super) fn select_page_word(&mut self, index: u32) -> bool {
        if self.adjusting.is_some() {
            return false;
        }
        let Some(context) = self.selection_context() else {
            self.clear_selection_state();
            return false;
        };
        let before = self.selection_snapshot();
        let selecting = &mut self.selection.selecting;
        let thread = &self.thread;
        thread.with_worker(|worker| selecting.page_word(index as usize, context, worker));
        self.selection.steps.clear();
        self.selection.generation = None;
        self.selection.page = None;
        self.selection.held = None;
        self.selection.drag_origin = None;
        if self.layout_two_pages {
            self.selection.fallback_on_reply = true;
        }
        if self.selection_snapshot() != before {
            self.emit_selection();
        }
        true
    }

    /// Drops facing pages to a single page anchored on the selected passage,
    /// and re-selects `range` once that layout arrives.
    fn enter_selection_fallback(&mut self, range: TextRange) {
        self.selection.selecting.clear();
        self.selection.generation = None;
        self.selection.page = None;
        self.selection.held = None;
        self.selection.fallback = true;
        self.selection.fallback_on_reply = false;
        self.selection.pending_restore = Some(range.clone());
        self.anchor = range.start;
        self.anchor_held = None;
        self.relayout_with(false, true);
    }

    /// Seeds the selection with a saved highlight's range and quotation on
    /// the shown `page` and asks for its rectangles; false when another
    /// page is shown.
    pub(super) fn seed_adjust_selection(&mut self, range: TextRange, text: String, page: usize) -> bool {
        let Some(context) = self.selection_context() else { return false };
        if context.page != page {
            return false;
        }
        self.selection.steps.clear();
        self.selection.selecting.seed(range, text, page);
        self.selection.selecting.extend();
        self.selection.generation = None;
        self.selection.page = None;
        let selecting = &mut self.selection.selecting;
        let thread = &self.thread;
        thread.with_worker(|worker| selecting.page(context, worker));
        true
    }

    /// Re-selects a passage carried across a two-to-one selection fallback.
    pub(super) fn restore_pending_selection(&mut self) {
        if self.phase != Phase::Open || self.laying_out {
            return;
        }
        let Some(range) = self.selection.pending_restore.take() else { return };
        let Some(context) = self.selection_context() else { return };
        let selecting = &mut self.selection.selecting;
        let thread = &self.thread;
        thread.with_worker(|worker| selecting.select_range(range, context, worker));
    }

    /// Completes an edge continuation or Show start/end once the target page is presented.
    pub(super) fn finish_pending_selection_turn(&mut self) {
        if self.phase != Phase::Open || self.laying_out {
            return;
        }
        let Some(context) = self.selection_context() else { return };
        if let Some((target, forward, release_when_done)) = self.selection.pending_edge_turn
            && context.page == target
        {
            self.selection.pending_edge_turn = None;
            let rtl = self.turns_rtl();
            let w = self.screen.width.max(1) as i32;
            let h = self.screen.height.max(1) as i32;
            let corner = match (forward, rtl) {
                (true, false) => Point::new(0, 0),
                (true, true) => Point::new(w - 1, 0),
                (false, false) => Point::new(w - 1, h - 1),
                (false, true) => Point::new(0, h - 1),
            };
            let selecting = &mut self.selection.selecting;
            let thread = &self.thread;
            thread.with_worker(|worker| {
                selecting.continue_edge(corner, release_when_done, context, worker);
            });
            return;
        }
        // Right after a two-page fallback the selection is still being asked
        // for: `receive_selection` goes on from there.
        if self.selection.selected().is_some()
            && let Some((forward, release_when_done)) = self.selection.pending_fallback_edge.take()
        {
            let target = if forward { context.page + 1 } else { context.page.saturating_sub(1) };
            if target != context.page && target < self.pages {
                self.selection.selecting.extend();
                self.selection.pending_edge_turn = Some((target, forward, release_when_done));
                self.selection.keep_on_turn = true;
                self.go_to(target, 0, true);
            }
            return;
        }
        if let Some(target) = self.selection.pending_show_page
            && context.page == target
        {
            self.selection.pending_show_page = None;
            let selecting = &mut self.selection.selecting;
            let thread = &self.thread;
            thread.with_worker(|worker| selecting.page(context, worker));
        }
    }

    /// Handles the book thread's answer to a selection request. Replies for
    /// an old request, layout or page are dropped by `Selecting::receive`.
    pub(super) fn receive_selection(&mut self, request: SelectionRequest, result: Result<Option<Selection>, String>) {
        let context = self.selection_context();
        let before = self.selection_snapshot();
        let selecting = &mut self.selection.selecting;
        let thread = &self.thread;
        let received = thread.with_worker(|worker| selecting.receive(request, result, context, worker));
        let _ = selecting.take_released();
        match received {
            Received::Stale => return,
            Received::Selected => {
                self.selection.generation = Some(request.generation);
                self.selection.page = Some(request.page);
                if let Some((forward, release_when_done)) = self.selection.pending_fallback_edge.take()
                    && !self.layout_two_pages
                {
                    let target = if forward { request.page + 1 } else { request.page.saturating_sub(1) };
                    if target != request.page && target < self.pages {
                        self.selection.selecting.extend();
                        self.selection.pending_edge_turn = Some((target, forward, release_when_done));
                        self.selection.keep_on_turn = true;
                        self.go_to(target, 0, true);
                        return;
                    }
                }
                let follow_end = std::mem::take(&mut self.selection.follow_end_on_reply);
                if follow_end
                    && let Some(selected) = self.selection.selected()
                    && !self.selection.touch_holds()
                    && !self.selection.busy()
                    && !self.selection.has_pending_turn()
                {
                    let end_page = selected.end_page.max(selected.start_page);
                    if end_page != request.page && !selected.end_visible {
                        self.selection.selecting.extend();
                        self.selection.pending_show_page = Some(end_page);
                        self.selection.keep_on_turn = true;
                        self.go_to(end_page, 0, false);
                    }
                }
            }
            Received::Blank | Received::Failed(_) => {}
        }
        if self.selection.selected().is_none() {
            self.selection.generation = None;
            self.selection.page = None;
        }
        if self.selection.fallback_on_reply && !self.selection.busy() {
            self.selection.fallback_on_reply = false;
            if self.layout_two_pages
                && let Some(range) = self.selection.selected().map(|s| s.range.clone())
            {
                self.enter_selection_fallback(range);
                return;
            }
        }
        let after = self.selection_snapshot();
        if after != before {
            self.events.push(ReaderEvent::Selection { selection: after });
        }
        if self.selection.selected().is_none()
            && !self.selection.busy()
            && !self.selection.has_pending_restore()
            && self.adjusting.as_ref().is_some_and(|adjust| adjust.seeded)
        {
            // The range couldn't be selected again: nothing is left to adjust.
            self.end_highlight_adjust(true);
            return;
        }
        if self.selection.selected().is_none() && !self.selection.busy() && self.selection.fallback {
            self.selection.fallback = false;
            if self.phase == Phase::Open && self.two_pages() != self.layout_two_pages {
                self.relayout();
            }
        }
        while !self.selection.step_waits()
            && let Some(step) = self.selection.steps.pop_front()
        {
            // The last one leaves the range settled, so it can be saved again.
            if !self.run_step(step) && self.selection.steps.is_empty() {
                self.emit_selection();
            }
        }
    }

    /// Saves the active selection as a highlight and clears it on success.
    pub(super) fn highlight_selection(
        &mut self,
        style: HighlightStyle,
        color: HighlightColor,
        note: Option<String>,
    ) -> Option<String> {
        if self.phase != Phase::Open || self.selection.unsettled() {
            return None;
        }
        let selection = self.selection.selected()?.clone();
        if selection.text.is_empty() || selection.range.start.0.is_empty() || selection.range.end.0.is_empty() {
            return None;
        }
        let id = self.create_highlight_from_selection(&selection, style, color, note)?;
        self.clear_selection_state();
        if self.phase == Phase::Open && self.two_pages() != self.layout_two_pages {
            self.relayout();
        }
        Some(id)
    }

    /// The id of the painted highlight under `(x, y)` on the displayed page.
    pub(super) fn annotation_at(&self, x: i32, y: i32) -> Option<String> {
        if self.phase != Phase::Open {
            return None;
        }
        let p = Point::new(x, y);
        let page = self.shown.as_ref().filter(|page| page.generation == self.cache.generation)?;
        if !self.annotations.paints_current(page.annotation_revision) {
            return None;
        }
        for (number, rects) in &page.annotations {
            if rects.iter().any(|rect: &Rect| rect.contains(p))
                && let Some(id) = self
                    .annotations
                    .highlight(*number)
                    .and_then(|index| self.annotations.collection.records.get(index))
                    .map(|record| record.id.clone())
            {
                return Some(id);
            }
        }
        None
    }
}
