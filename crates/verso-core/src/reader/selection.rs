//! A temporary selection as the engine makes it, for every reader: at most
//! one engine request is in flight, and movement while waiting replaces a
//! single queued focus point. Replies for another request, layout or page
//! are dropped. When the touch ends the passage's quotation is asked for
//! once more (`SelectionQuery::Range`), and only after that reply is the
//! release taken (`take_released`). The app turns its touches into
//! `word`, `grab`, `drag_from`, `focus` and `release`, and draws the
//! selection and its handles.
use crate::document::{
    Selection, SelectionQuery, TextRange,
    thread::{Command, SelectionRequest, Worker},
};
use crate::geom::Point;

/// A selection's range, text and anchor from before `fit` changed them.
struct Fitted {
    range: TextRange,
    text: String,
    anchor: Option<TextRange>,
}

#[derive(Default)]
pub struct Selecting {
    pub selected: Option<Selection>,
    /// The selection grows from a touch anywhere on the page, across pages.
    pub extending: bool,
    needs_quote: bool,
    pending: Option<SelectionRequest>,
    next_id: u64,
    anchor: Option<TextRange>,
    queued: Option<Point>,
    /// A touch is dragging the selection's end (or the word it started on).
    dragging: bool,
    /// A handle was dragged or the selection extended since it was seeded:
    /// an untouched Adjust saves nothing, whatever form crengine rewrote
    /// the seeded range into.
    pub edited: bool,
    released: bool,
    /// The `Geometry` request that resizes a long-pressed word to a
    /// dictionary match (`fit`): its reply keeps the text and context. With
    /// it, the range, text and anchor to restore if the engine finds nothing.
    fitting: Option<(u64, Fitted)>,
    /// The `adjust` request: the passage it answers with is what extends next,
    /// unless a touch took a handle or began a drag before the answer came.
    adjusting: Option<u64>,
}

/// What an engine reply did (`Selecting::receive`).
#[derive(Debug, PartialEq)]
pub enum Received {
    /// For another request, layout or page: dropped.
    Stale,
    /// A selection to show.
    Selected,
    /// Blank space: the last valid selection stays.
    Blank,
    /// The engine failed; the selection stays.
    Failed(String),
}

impl Selecting {
    pub fn clear(&mut self) {
        self.extending = false;
        self.needs_quote = false;
        self.selected = None;
        self.pending = None;
        self.anchor = None;
        self.queued = None;
        self.dragging = false;
        self.edited = false;
        self.released = false;
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// A selection is shown, asked for, or still under the finger.
    pub fn active(&self) -> bool {
        self.selected.is_some() || self.busy() || self.dragging
    }

    /// The selected text once a drag was released and its last reply came.
    pub fn take_released(&mut self) -> Option<String> {
        if !self.released || self.busy() {
            return None;
        }
        self.released = false;
        self.selected.as_ref().map(|s| s.text.clone())
    }

    fn finish(&mut self, context: SelectionRequest, worker: &Worker) {
        if self.released
            && !self.busy()
            && self.needs_quote
            && let Some(s) = &self.selected
        {
            let range = s.range.clone();
            self.needs_quote = false;
            self.request(context, SelectionQuery::Range(range), worker);
        }
    }
    /// Resizes a long-pressed word's selection to `units` of its lookup
    /// context, the span the dictionary shown matched: the range and text at
    /// once, the rectangles when the engine replies. Not while a request is
    /// in flight or while extending (nor, the app adds, while a touch holds
    /// the selection); true when it asked.
    pub fn fit(&mut self, units: std::ops::Range<usize>, context: SelectionRequest, worker: &Worker) -> bool {
        if self.busy() || self.extending {
            return false;
        }
        let Some(selection) = &mut self.selected else { return false };
        let Some(lookup) = &selection.context else { return false };
        let (Some(first), Some(last)) =
            (lookup.units.get(units.start), units.end.checked_sub(1).and_then(|i| lookup.units.get(i)))
        else {
            return false;
        };
        let range = TextRange { start: first.range.start.clone(), end: last.range.end.clone() };
        if range == selection.range {
            return false;
        }
        let Some(text) = lookup.text.get(first.span.start..last.span.end) else { return false };
        let previous = Fitted {
            range: std::mem::replace(&mut selection.range, range.clone()),
            text: std::mem::replace(&mut selection.text, text.to_owned()),
            anchor: self.anchor.replace(range.clone()),
        };
        self.request(context, SelectionQuery::Geometry(range), worker);
        self.fitting = self.pending.map(|p| (p.id, previous));
        true
    }
    /// Seeds a selection with a saved highlight's range and quotation, on
    /// `start_page`: the start of an Adjust, before its rectangles arrive.
    pub fn seed(&mut self, range: TextRange, text: String, start_page: usize) {
        self.clear();
        self.selected = Some(Selection {
            range: range.clone(),
            text,
            rects: vec![],
            start_page,
            end_page: start_page,
            start_visible: false,
            end_visible: false,
            start_rtl: false,
            end_rtl: false,
            context: None,
            offset: None,
        });
        self.anchor = Some(range);
    }
    pub fn extend(&mut self) {
        self.extending = true;
        self.released = false;
        // A dragged handle left the anchor at the other end only: the
        // passage selected so far is what extends.
        if let Some(s) = &self.selected {
            self.anchor = Some(s.range.clone());
        }
    }
    /// Another page is shown: an extending selection asks for its
    /// rectangles there; any other goes.
    pub fn page(&mut self, context: SelectionRequest, worker: &Worker) {
        if !self.extending {
            self.clear();
            return;
        }
        self.pending = None;
        self.queued = None;
        self.released = false;
        if let Some(s) = &mut self.selected {
            s.rects.clear();
            s.start_visible = false;
            s.end_visible = false;
            let range = s.range.clone();
            self.request(context, SelectionQuery::Geometry(range), worker);
        }
    }

    /// A new touch: nothing is dragged until it grabs something.
    pub fn touch(&mut self) {
        self.dragging = false;
    }

    /// A long press at `p`: a new selection of the word there, which the
    /// touch drags on from.
    pub fn word(&mut self, p: Point, context: SelectionRequest, worker: &Worker) {
        self.clear();
        self.dragging = true;
        self.request(context, SelectionQuery::Word(p), worker);
    }

    /// Selects `range` directly on `context`, e.g. to restore an active
    /// selection after falling back from two pages to one.
    pub fn select_range(&mut self, range: TextRange, context: SelectionRequest, worker: &Worker) {
        self.clear();
        self.anchor = Some(range.clone());
        self.request(context, SelectionQuery::Range(range), worker);
    }

    /// Selects the `index`-th word on the displayed page (for Select text sheets).
    /// Unlike `word`, no touch holds the selection.
    pub fn page_word(&mut self, index: usize, context: SelectionRequest, worker: &Worker) {
        self.clear();
        self.request(context, SelectionQuery::PageWord { index }, worker);
    }

    /// Runs a range adjustment query (`ExtendWord`, `ShortenWord`, `Sentence`)
    /// keeping `extending` active.
    pub fn adjust(&mut self, query: SelectionQuery, context: SelectionRequest, worker: &Worker) {
        self.edited = true;
        self.needs_quote = false;
        self.queued = None;
        self.released = false;
        self.request(context, query, worker);
        self.adjusting = self.pending.map(|p| p.id);
    }

    /// Extends the active selection across a page turn toward `focus` on the
    /// new page while preserving `anchor`. When `quote_after` is true, asks
    /// for the full multi-page text as soon as the extend reply lands; else a
    /// touch still holds the selection, and its `release` asks.
    pub fn continue_edge(&mut self, focus: Point, quote_after: bool, context: SelectionRequest, worker: &Worker) {
        self.extending = true;
        self.edited = true;
        self.needs_quote = true;
        self.released = quote_after;
        self.dragging = !quote_after;
        self.pending = None;
        self.queued = None;
        if let Some(anchor) = self.anchor.clone().or_else(|| self.selected.as_ref().map(|s| s.range.clone())) {
            self.anchor = Some(anchor.clone());
            self.request(context, SelectionQuery::Extend { anchor, focus }, worker);
        }
    }

    /// The current fixed anchor range, if any.
    pub fn anchor(&self) -> Option<&TextRange> {
        self.anchor.as_ref()
    }

    /// Sets the anchor range (used when restoring a selection after cancelling a drag).
    pub fn set_anchor(&mut self, anchor: TextRange) {
        self.anchor = Some(anchor);
    }

    /// The touch took handle `index` (0 the start, 1 the end): the other
    /// end stays where it is while the touch drags this one.
    pub fn grab(&mut self, index: usize) {
        let Some(s) = &self.selected else { return };
        let fixed = if index == 0 { &s.range.end } else { &s.range.start }.clone();
        self.released = false;
        self.anchor = Some(TextRange { start: fixed.clone(), end: fixed });
        self.adjusting = None;
        self.queued = None;
        self.dragging = true;
    }

    /// While extending, a touch on the page drags the selection's end from `p`.
    pub fn drag_from(&mut self, p: Point, context: SelectionRequest, worker: &Worker) {
        self.released = false;
        self.dragging = true;
        self.focus(p, context, worker);
    }

    /// The dragged end moved to `p` (page coordinates): asked for at once,
    /// or queued while a request is in flight, replacing the one queued.
    pub fn focus(&mut self, p: Point, context: SelectionRequest, worker: &Worker) {
        self.edited = true;
        self.needs_quote = true;
        self.adjusting = None;
        if self.pending.is_some() {
            self.queued = Some(p);
        } else if let Some(anchor) = self.anchor.clone() {
            self.request(context, SelectionQuery::Extend { anchor, focus: p }, worker);
        }
    }

    /// The touch ended, at `last` when the drag moved there.
    pub fn release(&mut self, last: Option<Point>, context: SelectionRequest, worker: &Worker) {
        self.released = self.dragging;
        if let Some(p) = last {
            self.focus(p, context, worker);
        }
        self.dragging = false;
        self.finish(context, worker);
    }

    fn request(&mut self, mut context: SelectionRequest, query: SelectionQuery, worker: &Worker) {
        self.next_id += 1;
        context.id = self.next_id;
        self.pending = Some(context);
        worker.send(Command::Select { request: context, query });
    }

    /// The engine's reply to `request`; `context` is the page shown now
    /// (None when there is none to select on). Then the queued focus, or
    /// the released passage's quotation, is asked for.
    pub fn receive(
        &mut self,
        request: SelectionRequest,
        result: Result<Option<Selection>, String>,
        context: Option<SelectionRequest>,
        worker: &Worker,
    ) -> Received {
        if self.pending != Some(request)
            || context.is_none_or(|c| c.generation != request.generation || c.page != request.page)
        {
            return Received::Stale;
        }
        self.pending = None;
        let fitted = self.fitting.take().filter(|(id, _)| *id == request.id).map(|(_, previous)| previous);
        if !matches!(result, Ok(Some(_)))
            && let Some(previous) = fitted.as_ref()
            && let Some(s) = &mut self.selected
        {
            // The range and text change only with the rectangles that show them.
            s.range = previous.range.clone();
            s.text = previous.text.clone();
            self.anchor = previous.anchor.clone();
        }
        let adjusted = self.adjusting.take() == Some(request.id);
        let received = match result {
            Ok(Some(mut selection)) => {
                if fitted.is_some()
                    && let Some(previous) = self.selected.take()
                {
                    selection.text = previous.text;
                    selection.context = previous.context;
                }
                if selection.text.is_empty() {
                    selection.text = self.selected.as_ref().map(|s| s.text.clone()).unwrap_or_default();
                }
                // The initial word remains fixed while extending in either direction,
                // so that a nearer touch makes the passage shorter again.
                if self.anchor.is_none() || adjusted {
                    self.anchor = Some(selection.range.clone());
                }
                self.selected = Some(selection);
                Received::Selected
            }
            Ok(None) => Received::Blank,
            Err(message) => {
                log::warn!("selection: {message}");
                Received::Failed(message)
            }
        };
        if let Some(focus) = self.queued.take()
            && let Some(anchor) = self.anchor.clone()
        {
            self.request(request, SelectionQuery::Extend { anchor, focus }, worker);
        }
        self.finish(request, worker);
        received
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Position;
    use crate::geom::Rect;
    use std::sync::mpsc::Receiver;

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
    fn next(commands: &Receiver<Command>) -> (SelectionRequest, SelectionQuery) {
        match commands.try_recv().unwrap() {
            Command::Select { request, query } => (request, query),
            _ => panic!("expected selection request"),
        }
    }

    #[test]
    fn movement_before_word_reply_is_bounded_and_release_keeps_final_focus() {
        let (worker, commands) = Worker::recording_stub();
        let mut state = Selecting::default();
        state.word(Point::new(120, 110), CONTEXT, &worker);
        let (word, _) = next(&commands);
        for x in 121..300 {
            state.focus(Point::new(x, 110), CONTEXT, &worker);
        }
        assert!(commands.try_recv().is_err(), "only one request can be in flight");
        state.release(Some(Point::new(310, 110)), CONTEXT, &worker);
        state.receive(word, Ok(Some(selected("word"))), Some(CONTEXT), &worker);
        let (extension, query) = next(&commands);
        assert!(matches!(query, SelectionQuery::Extend { focus: Point { x: 310, y: 110 }, .. }));
        assert_eq!((extension.generation, extension.page), (7, 3));
        assert!(extension.id > word.id);
        assert_eq!(state.receive(word, Ok(Some(selected("obsolete"))), Some(CONTEXT), &worker), Received::Stale);
        assert_eq!(state.selected.as_ref().unwrap().text, "word");
        state.receive(extension, Ok(Some(selected("passage"))), Some(CONTEXT), &worker);
        assert_eq!(state.selected.as_ref().unwrap().text, "passage");
        let (quote, query) = next(&commands);
        assert!(matches!(query, SelectionQuery::Range(_)));
        state.receive(quote, Ok(Some(selected("passage"))), Some(CONTEXT), &worker);
        assert!(!state.busy());
    }

    #[test]
    fn a_nearer_touch_shortens_an_extended_passage() {
        let at = |start: &str, end: &str| TextRange { start: Position(start.into()), end: Position(end.into()) };
        let passage = |range: &TextRange| Selection { range: range.clone(), ..selected("text") };
        let (worker, commands) = Worker::recording_stub();
        let mut state = Selecting::default();
        let word = at("b", "c");
        state.word(Point::new(120, 110), CONTEXT, &worker);
        state.receive(next(&commands).0, Ok(Some(passage(&word))), Some(CONTEXT), &worker);
        state.release(None, CONTEXT, &worker);
        state.extend();
        // Too far, with the reply to the lift and the quotation after it.
        let far = at("b", "z");
        state.drag_from(Point::new(300, 400), CONTEXT, &worker);
        state.release(None, CONTEXT, &worker);
        for _ in 0..2 {
            state.receive(next(&commands).0, Ok(Some(passage(&far))), Some(CONTEXT), &worker);
        }
        state.drag_from(Point::new(200, 200), CONTEXT, &worker);
        let (near, query) = next(&commands);
        assert!(matches!(query, SelectionQuery::Extend { anchor, .. } if anchor == word));
        state.receive(near, Ok(Some(passage(&at("b", "m")))), Some(CONTEXT), &worker);
        // A step by a word is what the next touch extends.
        state.release(None, CONTEXT, &worker);
        state.receive(next(&commands).0, Ok(Some(passage(&at("b", "m")))), Some(CONTEXT), &worker);
        let longer = at("b", "n");
        state.adjust(SelectionQuery::ExtendWord(at("b", "m")), CONTEXT, &worker);
        state.receive(next(&commands).0, Ok(Some(passage(&longer))), Some(CONTEXT), &worker);
        assert_eq!(state.anchor(), Some(&longer));
        // A touch before a step's reply keeps its own fixed end: the one a
        // grabbed handle leaves, or the one a drag began with.
        state.adjust(SelectionQuery::ExtendWord(longer.clone()), CONTEXT, &worker);
        state.grab(1);
        state.receive(next(&commands).0, Ok(Some(passage(&at("b", "o")))), Some(CONTEXT), &worker);
        assert_eq!(state.anchor(), Some(&at("b", "b")));
        state.adjust(SelectionQuery::ExtendWord(at("b", "o")), CONTEXT, &worker);
        state.drag_from(Point::new(220, 200), CONTEXT, &worker);
        state.receive(next(&commands).0, Ok(Some(passage(&at("b", "p")))), Some(CONTEXT), &worker);
        assert!(matches!(next(&commands).1, SelectionQuery::Extend { anchor, .. } if anchor == at("b", "b")));
    }

    #[test]
    fn obsolete_book_layout_page_request_and_sleep_replies_are_ignored() {
        let (worker, commands) = Worker::recording_stub();
        let mut state = Selecting::default();
        let p = Point::new(120, 110);
        state.word(p, CONTEXT, &worker);
        let (request, _) = next(&commands);
        for context in
            [None, Some(SelectionRequest { page: 4, ..CONTEXT }), Some(SelectionRequest { generation: 8, ..CONTEXT })]
        {
            state.receive(request, Ok(Some(selected("wrong"))), context, &worker);
            assert!(state.selected.is_none());
        }
        state.clear(); // Sleep, typography, displayed-page changes and close.
        state.receive(request, Ok(Some(selected("slept"))), Some(CONTEXT), &worker);
        assert!(state.selected.is_none());
        state.word(p, CONTEXT, &worker);
        let (new, _) = next(&commands);
        assert!(new.id > request.id, "IDs must not be reused after sleep");
        state.receive(request, Ok(Some(selected("old"))), Some(CONTEXT), &worker);
        assert!(state.selected.is_none());
        state.receive(new, Ok(Some(selected("new"))), Some(CONTEXT), &worker);
        assert_eq!(state.selected.as_ref().unwrap().text, "new");
        state.clear();
        state.receive(new, Ok(Some(selected("late"))), Some(CONTEXT), &worker);
        assert!(state.selected.is_none());
    }

    #[test]
    fn release_waits_for_the_final_reply_and_is_consumed_once() {
        let (worker, commands) = Worker::recording_stub();
        let mut state = Selecting::default();
        state.word(Point::new(120, 110), CONTEXT, &worker);
        let (request, _) = next(&commands);
        assert!(state.take_released().is_none());
        state.release(None, CONTEXT, &worker);
        assert!(state.take_released().is_none());
        state.receive(request, Ok(Some(selected("word"))), Some(CONTEXT), &worker);
        assert_eq!(state.take_released().as_deref(), Some("word"));
        assert!(state.take_released().is_none());
        state.clear();
        assert!(state.take_released().is_none());
    }
}
