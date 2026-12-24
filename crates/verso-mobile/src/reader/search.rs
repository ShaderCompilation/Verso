//! Book search on the phone: the core `Search` state machine, batch
//! snapshots on `drain`, cancellation and stale-reply drops, and opening a
//! hit at its text position, marked with its rectangles on the page.
//!
//! A search asked for while a layout is under way waits for that layout's
//! first page, so the book thread receives `Layout` before `Search`. A
//! relayout or close resets the search and advances its id, so replies from
//! the old search or layout never reach Kotlin.

use verso_core::document::pdf;
use verso_core::document::thread::{Command, SearchRequest, SelectionRequest};
use verso_core::document::{Position, SearchBatch, SearchStatus, Selection, SelectionQuery};
use verso_core::geom::Rect;
use verso_core::reader::chapter_title;
use verso_core::reader::hidden::PageNumber;
use verso_core::reader::search::Search;

use super::history::Leave;
use super::types::{ReaderEvent, SearchHitMark, SearchMatch, SearchSnapshot, SelectionRect};
use super::{Phase, Session};

/// Marks a selection request as a search hit's rectangles, not a text
/// selection; the selection state's own ids start at 1.
pub(super) const HIT_ID: u64 = 1 << 63;

#[derive(Clone)]
struct HitRequest {
    request: SelectionRequest,
    /// Where the hit sits, for a PDF's part.
    at: Position,
    search_id: u64,
    index: u32,
}

#[derive(Default)]
struct HitMark {
    next_id: u64,
    pending: Option<HitRequest>,
    found: Option<(HitRequest, Vec<Rect>)>,
}

impl HitMark {
    fn reset(&mut self) {
        self.pending = None;
        self.found = None;
    }
}

#[derive(Default)]
pub(super) struct SearchState {
    core: Search,
    next_id: u64,
    /// The id of the current search (also one past the last after a clear).
    id: u64,
    /// A query waiting for a layout's first page.
    pending: Option<String>,
    hit: HitMark,
}

impl SearchState {
    pub(super) fn active(&self) -> bool {
        self.pending.is_some() || !self.core.query.is_empty() || self.core.status.is_some()
    }

    fn query(&self) -> String {
        self.pending.clone().unwrap_or_else(|| self.core.query.clone())
    }
}

impl Session {
    /// Starts a new search, replacing any running one; false when closed or
    /// the query is blank (which clears the search).
    pub(super) fn search(&mut self, query: String) -> bool {
        if self.phase != Phase::Open {
            return false;
        }
        let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
        if query.is_empty() {
            self.clear_search();
            return false;
        }
        self.search.hit.reset();
        self.search.next_id += 1;
        self.search.id = self.search.next_id;
        if self.layout_two_pages {
            // Search falls back from two facing pages to one; run it once that
            // single-page layout's first page arrives.
            self.cancel_core_search();
            self.search.core.clear();
            self.search.pending = Some(query);
            self.relayout_with(true, false);
        } else if !self.laid_out() {
            // The thread must see Layout before Search; start once that page arrives.
            self.cancel_core_search();
            self.search.core.clear();
            self.search.pending = Some(query);
        } else {
            self.search.pending = None;
            self.start_core_search(&query);
        }
        let snapshot = self.search_snapshot();
        self.push_search_event(snapshot);
        true
    }

    /// Stops any running search and clears its results; true when there was
    /// a search to clear. Emits a cleared snapshot with a fresh id, and
    /// restores facing pages when search had forced a single-page layout.
    pub(super) fn clear_search(&mut self) -> bool {
        let cleared = self.clear_search_state(true);
        if self.phase == Phase::Open && self.two_pages() != self.layout_two_pages {
            self.relayout();
        }
        cleared
    }

    /// Clears the search on a relayout, telling Kotlin when there was one.
    pub(super) fn reset_search_for_layout(&mut self) {
        self.clear_search_state(true);
    }

    /// Clears the search on close without adding an event.
    pub(super) fn reset_search_for_close(&mut self) {
        self.clear_search_state(false);
    }

    fn clear_search_state(&mut self, emit: bool) -> bool {
        let active = self.search.active();
        self.cancel_core_search();
        self.search.core.clear();
        self.search.pending = None;
        self.search.hit.reset();
        self.end_search_trip();
        if active {
            self.search.next_id += 1;
            self.search.id = self.search.next_id;
            if emit && self.phase == Phase::Open {
                let snapshot = self.cleared_snapshot();
                self.push_search_event(snapshot);
            }
        }
        active
    }

    fn cancel_core_search(&mut self) {
        if !self.search.core.running() {
            return;
        }
        let Session { thread, search, .. } = self;
        thread.with_worker(|worker| search.core.cancel(worker));
    }

    fn start_core_search(&mut self, query: &str) {
        let generation = self.cache.generation;
        let Session { thread, search, .. } = self;
        thread.with_worker(|worker| search.core.start(query, generation, worker));
    }

    /// A query asked during a layout starts once its first page is drawn.
    pub(super) fn start_pending_search(&mut self) {
        if self.phase != Phase::Open || self.laying_out {
            return;
        }
        let Some(query) = self.search.pending.take() else { return };
        self.start_core_search(&query);
    }

    /// A search batch arrived from the book thread. Only the current search's
    /// reply is accepted; the rest are dropped.
    pub(super) fn receive_search(&mut self, request: SearchRequest, result: Result<SearchBatch, String>) {
        if self.phase != Phase::Open || !self.search.core.receive(request, result) {
            return;
        }
        let snapshot = self.search_snapshot();
        self.push_search_event(snapshot);
    }

    /// Replaces any queued snapshot for the same search `id`, so multiple
    /// batches arriving before `drain()` don't queue duplicate cumulative lists.
    fn push_search_event(&mut self, snapshot: SearchSnapshot) {
        if let Some(ReaderEvent::Search { search }) = self
            .events
            .iter_mut()
            .rev()
            .find(|event| matches!(event, ReaderEvent::Search { search } if search.id == snapshot.id))
        {
            *search = snapshot;
        } else {
            self.events.push(ReaderEvent::Search { search: snapshot });
        }
    }

    /// Jumps to match `index` of search `search_id`, with the way back, and
    /// asks the engine for its rectangles to mark on the page.
    pub(super) fn go_to_search_hit(&mut self, search_id: u64, index: u32) -> bool {
        if self.phase != Phase::Open || !self.laid_out() || self.search.id != search_id {
            return false;
        }
        if self.search.core.stale(self.cache.generation) {
            return false;
        }
        let Some(hit) = self.search.core.hits.get(index as usize).cloned() else {
            return false;
        };
        let generation = self.cache.generation;
        let query = if self.pdf.is_some() {
            SelectionQuery::Boxes { at: hit.range.start.clone(), boxes: hit.boxes.clone() }
        } else {
            SelectionQuery::Range(hit.range.clone())
        };
        self.reader_moves(true);
        self.remember(Leave::Search(search_id));
        self.jump_to(hit.range.start.clone());
        self.search.hit.next_id += 1;
        let request = SelectionRequest { generation, page: hit.page, id: HIT_ID | self.search.hit.next_id };
        self.search.hit.found = None;
        self.search.hit.pending = Some(HitRequest { request, at: hit.range.start, search_id, index });
        self.send(Command::Select { request, query });
        true
    }

    /// Drops a hit mark request in flight when the page or layout changes.
    pub(super) fn cancel_search_hit(&mut self) {
        self.search.hit.reset();
    }

    /// Handles the book thread's rectangle reply for an opened hit.
    pub(super) fn receive_search_hit(&mut self, request: SelectionRequest, result: Result<Option<Selection>, String>) {
        let Some(pending) = self.search.hit.pending.take_if(|p| p.request == request) else {
            return;
        };
        if self.phase != Phase::Open || request.generation != self.cache.generation {
            return;
        }
        match result {
            Ok(Some(selection)) if !selection.rects.is_empty() => {
                if let Some(part) = self.search_hit_part(&pending) {
                    self.emit_search_hit(&pending, part, selection.rects);
                } else {
                    self.search.hit.found = Some((pending, selection.rects));
                }
            }
            Ok(_) => {}
            Err(message) => log::warn!("search hit: {message}"),
        }
    }

    /// Marks the opened hit once its page reached the screen.
    pub(super) fn apply_search_hit_mark(&mut self) {
        let matched = self
            .search
            .hit
            .found
            .as_ref()
            .and_then(|(pending, _)| self.search_hit_part(pending).map(|part| (pending.clone(), part)));
        let Some((pending, part)) = matched else { return };
        if let Some((_, rects)) = self.search.hit.found.take() {
            self.emit_search_hit(&pending, part, rects);
        }
    }

    /// The part of the page the opened hit is on, when its page is shown now.
    fn search_hit_part(&self, pending: &HitRequest) -> Option<usize> {
        if self.phase != Phase::Open || self.laying_out {
            return None;
        }
        let shown = self.shown.as_ref()?;
        if shown.generation != pending.request.generation
            || shown.number != pending.request.page
            || shown.generation != self.cache.generation
        {
            return None;
        }
        // A Continuous page is shown whole, and the hit is moved into the view.
        if self.pdf.is_some() && !self.is_fixed_continuous() {
            let (_, part) = pdf::parse_position(&pending.at)?;
            if part != shown.part {
                return None;
            }
        }
        Some(shown.part)
    }

    fn emit_search_hit(&mut self, pending: &HitRequest, part: usize, rects: Vec<Rect>) {
        let of_page = self.is_fixed_continuous();
        if of_page && let Some(first) = rects.first() {
            self.show_on_page(pending.request.page, *first);
        }
        let rects = rects.into_iter().map(|r| SelectionRect { x: r.x, y: r.y, width: r.w, height: r.h }).collect();
        let hit = SearchHitMark {
            search_id: pending.search_id,
            index: pending.index,
            generation: pending.request.generation,
            page: pending.request.page as u32,
            part: part as u32,
            of_page,
            rects,
        };
        self.events.push(ReaderEvent::SearchHit { hit });
    }

    fn search_snapshot(&self) -> SearchSnapshot {
        let core = &self.search.core;
        let pending = self.search.pending.is_some();
        let ending =
            matches!(core.status, Some(SearchStatus::Finished | SearchStatus::Limited)) || core.error.is_some();
        SearchSnapshot {
            id: self.search.id,
            generation: self.cache.generation,
            query: self.search.query(),
            matches: {
                let numbering = self.page_numbering();
                core.hits
                    .iter()
                    .map(|hit| SearchMatch {
                        page: hit.page as u32,
                        label: numbering.point_label(hit.page, hit.offset).unwrap_or_default(),
                        excluded: matches!(self.hidden.page_number(hit.page), PageNumber::Hidden { .. }),
                        chapter: chapter_title(&self.toc, hit.page).map(|name| name.into_owned()).unwrap_or_default(),
                        before: hit.before.clone(),
                        matched: hit.matched.clone(),
                        after: hit.after.clone(),
                        start_position: hit.range.start.0.clone(),
                        end_position: hit.range.end.0.clone(),
                    })
                    .collect()
            },
            searching: pending || core.running(),
            done: !pending && (ending || core.status.is_none()),
            limited: core.status == Some(SearchStatus::Limited),
            searched_pages: core.searched_pages as u32,
            pages: core.pages as u32,
            error: core.error.clone(),
        }
    }

    /// Re-words an active search after page numbering changed.
    pub(super) fn refresh_search_labels(&mut self) {
        if !self.search.active() {
            return;
        }
        let snapshot = self.search_snapshot();
        self.push_search_event(snapshot);
    }

    fn cleared_snapshot(&self) -> SearchSnapshot {
        SearchSnapshot {
            id: self.search.id,
            generation: self.cache.generation,
            query: String::new(),
            matches: Vec::new(),
            searching: false,
            done: true,
            limited: false,
            searched_pages: 0,
            pages: 0,
            error: None,
        }
    }
}
