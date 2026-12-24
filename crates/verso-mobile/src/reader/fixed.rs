//! Fixed-page zoom, pan and overlapping-region stepping (PDFs and comics).
//!
//! Pan coordinates are stored as fractions of available travel (`0..=1`) so
//! rotating the screen keeps the same edge in view. In Continuous mode, `pan.1`
//! is the fractional vertical offset within the leading page's slot (`tall + gap`)
//! and `continuous.rs` moves and draws it. Every stop grid spaces stops evenly
//! edge to edge with at least 15% overlap (`pdf::fixed_stops`). No panel
//! detection is run on mobile.

use std::sync::Arc;

use verso_core::document::pdf::{self, FixedFrame, FixedPageMetrics, PdfView, View};
use verso_core::document::thread::{Command, PixelBuf};
use verso_core::store::FixedOffset;
use verso_core::store::position::Status;

use super::types::{FixedViewport, ReaderEvent};
use super::{Phase, Session};
use crate::settings::FixedFit;

/// How the reader last moved forward in a fixed-page book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Advance {
    /// By a turn, a step at a time.
    Step,
    /// By scrolling, which ends at the page's bottom whatever its width.
    Scroll,
}

/// Ephemeral zoom, pan and region state for the open fixed-page book.
#[derive(Default)]
pub(super) struct FixedState {
    /// Fractional pan position across available travel (`0..=1`). In Continuous
    /// mode, `pan.1` is the fractional offset within the leading page's slot.
    pub(super) pan: (f32, f32),
    /// True once `pan` has been initialized for this session or rotation.
    pub(super) pan_set: bool,
    /// When turning pages from `step_fixed`, rotating, or restoring a saved
    /// continuous offset, keep `pan` instead of resetting on `announce`.
    pub(super) keep_pan_on_announce: bool,
    /// Last offset written to `verso-position` (or restored on open), so
    /// scrolling within the same leading page triggers a position save.
    pub(super) saved_offset: Option<FixedOffset>,
    /// Monotonic counter for `Command::FixedRegion`.
    next_request: u64,
    /// Latest in-flight request: `(generation, request_id, page, emit_page)`.
    active_request: Option<(u64, u64, usize, bool)>,
    /// Latest viewport geometry: `(generation, page, frame)`.
    frame: Option<(u64, usize, FixedFrame)>,
    /// Latest crisp rendered viewport pixels, shared with whoever copies them:
    /// `(generation, page, pixels)`.
    region: Option<(u64, usize, Arc<PixelBuf>)>,
    /// The last move, if it was forward and hasn't finished the book yet.
    pub(super) advance: Option<Advance>,
    /// The `FixedRegion` that moved `verso-book` to another fit or zoom: pages
    /// arriving before its reply were drawn at the old one.
    resync: Option<u64>,
    /// The page shown when the fit or zoom changed. Its cached page has the old
    /// one, but presenting it still needs it, so it goes with the next page.
    outdated_page: Option<usize>,
}

impl FixedState {
    /// Restores a persisted continuous offset on open so `fixed_page_announced`
    /// preserves it instead of resetting to `(entry_x, 0.0)`.
    pub(super) fn restore_saved_offset(&mut self, offset: FixedOffset) {
        let o = offset.clamped();
        self.pan = (o.x, o.y);
        self.pan_set = true;
        self.keep_pan_on_announce = true;
        self.saved_offset = Some(o);
    }

    /// Whether `shown`, the offset on the screen, still has to be saved.
    pub(super) fn offset_dirty(&self, shown: Option<FixedOffset>) -> bool {
        match (self.saved_offset, shown) {
            (Some(saved), Some(shown)) => (saved.x - shown.x).abs() > 1e-4 || (saved.y - shown.y).abs() > 1e-4,
            (None, shown) => shown.is_some(),
            (Some(_), None) => false,
        }
    }

    pub(super) fn mark_offset_saved(&mut self, offset: Option<FixedOffset>) {
        self.saved_offset = offset;
    }

    /// Whether `verso-book` hasn't answered the latest fit or zoom change.
    pub(super) fn resyncing(&self) -> bool {
        self.resync.is_some()
    }

    /// Ends the wait for `verso-book` to draw at the new fit or zoom.
    pub(super) fn end_resync(&mut self) {
        self.resync = None;
    }

    /// Drops cached pixels and geometry from a previous layout generation.
    pub(super) fn clear_for_layout(&mut self, keep_pan: bool) {
        self.resync = None;
        self.outdated_page = None;
        self.active_request = None;
        self.frame = None;
        self.region = None;
        if keep_pan {
            self.keep_pan_on_announce = self.pan_set;
        } else {
            self.pan_set = false;
            self.keep_pan_on_announce = false;
            self.saved_offset = None;
        }
    }

    /// Drops cached pixels for a page change while optionally keeping `pan`.
    pub(super) fn clear_for_page(&mut self, keep_pan: bool) {
        self.active_request = None;
        self.frame = None;
        self.region = None;
        if keep_pan {
            self.keep_pan_on_announce = true;
        } else {
            self.pan_set = false;
            self.keep_pan_on_announce = false;
        }
    }

    #[cfg(test)]
    pub(super) fn drawn(&self) -> bool {
        self.active_request.is_none()
    }

    pub(super) fn region_pixels(&self, generation: u64, page: usize) -> Option<Arc<PixelBuf>> {
        let (g, p, pixels) = self.region.as_ref()?;
        (*g == generation && *p == page).then(|| Arc::clone(pixels))
    }
}

impl Session {
    pub(super) fn active_fixed_mode(&self) -> (View, u16) {
        match &self.pdf {
            Some(v) => (v.view, v.effective_zoom_percent()),
            None => {
                let d = self.applied.fixed_view;
                let view = match d.fit {
                    FixedFit::Page => View::Page,
                    FixedFit::Width => View::Width,
                    FixedFit::Zoom => View::Zoom,
                };
                (view, PdfView::ZOOM_PERCENT.clamp(d.zoom as i32) as u16)
            }
        }
    }

    fn current_fixed_frame(&self) -> Option<FixedFrame> {
        if self.is_fixed_continuous() {
            return self.continuous_frame();
        }
        let (g, p, frame) = self.fixed_state.frame?;
        (g == self.cache.generation && p == self.target.0).then_some(frame)
    }

    /// Called after a fixed page is announced in `Session::announce`.
    pub(super) fn fixed_page_announced(&mut self) {
        if !self.fixed {
            return;
        }
        let keep = std::mem::take(&mut self.fixed_state.keep_pan_on_announce);
        if !keep || !self.fixed_state.pan_set {
            self.fixed_state.pan = pdf::fixed_entry_pan(true, self.turns_rtl());
            self.fixed_state.pan_set = true;
        }
        if self.is_fixed_continuous() {
            self.show_continuous(true);
        } else {
            let (view, _) = self.active_fixed_mode();
            let emit_page = view != View::Page;
            self.request_fixed_region(emit_page);
        }
    }

    /// Sends a bounded viewport-sized render request for the current page.
    pub(super) fn request_fixed_region(&mut self, emit_page: bool) {
        if !self.fixed || self.phase != Phase::Open || self.pages == 0 {
            return;
        }
        if self.is_fixed_continuous() {
            return self.show_continuous(emit_page);
        }
        let (view, zoom_percent) = self.active_fixed_mode();
        self.fixed_state.next_request += 1;
        let request_id = self.fixed_state.next_request;
        let generation = self.cache.generation;
        let page = self.target.0.min(self.pages - 1);
        let (pan_x, pan_y) = self.fixed_state.pan;
        self.fixed_state.active_request = Some((generation, request_id, page, emit_page));
        self.send(Command::FixedRegion {
            generation,
            request_id,
            page,
            view,
            zoom_percent,
            pan_x: pan_x.clamp(0.0, 1.0),
            pan_y: pan_y.clamp(0.0, 1.0),
            dark: false,
        });
    }

    /// Draws the pages beside this one again once `verso-book` draws at the new
    /// fit or zoom. Called for every region reply, also for a page left since:
    /// replies come in order, so later pages have the new view.
    pub(super) fn fixed_view_synced(&mut self, generation: u64, request_id: u64) {
        if generation == self.cache.generation && self.fixed_state.resync.is_some_and(|id| request_id >= id) {
            self.fixed_state.end_resync();
            self.prefetch_settled();
        }
    }

    /// Drops the page whose cached pixels predate a fit or zoom change, once
    /// another page is announced.
    pub(super) fn drop_outdated_page(&mut self, announced: usize) {
        if let Some(page) = self.fixed_state.outdated_page.take_if(|page| *page != announced) {
            self.cache.evict(|cached| cached.number == page);
        }
    }

    /// Handles a `Reply::FixedRegion`, rejecting stale generations, pages or
    /// superseded request IDs.
    pub(super) fn receive_fixed_region(
        &mut self,
        generation: u64,
        request_id: u64,
        page: usize,
        frame: FixedFrame,
        pixels: PixelBuf,
    ) {
        if !self.fixed || self.is_fixed_continuous() || generation != self.cache.generation || page != self.target.0 {
            return;
        }
        let Some((req_g, req_id, req_p, emit_page)) = self.fixed_state.active_request else {
            return;
        };
        if req_g != generation || req_id != request_id || req_p != page {
            return;
        }
        self.fixed_state.active_request = None;
        self.fixed_state.frame = Some((generation, page, frame));
        self.fixed_state.region = Some((generation, page, Arc::new(pixels)));
        self.announce_fixed_viewport();
        if emit_page {
            self.next_revision += 1;
            self.revisions.insert((generation, page, 0), self.next_revision);
            let described = self.cache.get(page, 0).map(|cached| self.describe(&cached)).or_else(|| {
                self.shown.as_ref().filter(|s| s.generation == generation && s.number == page).map(|s| self.describe(s))
            });
            if let Some(page_desc) = described {
                self.events.push(ReaderEvent::Page { page: page_desc });
            }
        }
    }

    pub(super) fn fixed_viewport(&self) -> Option<FixedViewport> {
        if !self.fixed {
            return None;
        }
        let frame = self.current_fixed_frame()?;
        let continuous = self.is_fixed_continuous();
        let (view_index, view_count) = if continuous {
            pdf::continuous_stop_index(frame.cols, frame.rows, self.fixed_state.pan, self.turns_rtl())
        } else {
            pdf::fixed_stop_index(frame.cols, frame.rows, self.fixed_state.pan, self.turns_rtl())
        };
        let (_, zoom) = self.active_fixed_mode();
        let (place_id, zoom_id) = if continuous { self.continuous_ids() } else { (0, 0) };
        Some(FixedViewport {
            generation: self.cache.generation,
            page: self.target.0 as u32,
            base_scale: frame.base,
            scale: frame.scale,
            page_width: frame.wide,
            page_height: frame.tall,
            travel_x: frame.dx,
            travel_y: frame.dy,
            pan_x: self.fixed_state.pan.0.clamp(0.0, 1.0),
            pan_y: self.fixed_state.pan.1.clamp(0.0, 1.0),
            cols: frame.cols as u32,
            rows: frame.rows as u32,
            view_index: view_index as u32,
            view_count: view_count as u32,
            zoom: u32::from(zoom),
            can_fit_width: frame.can_fit_width(self.screen.width as i32),
            draw_x: frame.at.x,
            draw_y: frame.at.y,
            draw_width: frame.src.w,
            draw_height: frame.src.h,
            continuous,
            slot_height: if continuous { frame.dy } else { frame.tall },
            place_id,
            zoom_id,
        })
    }

    pub(super) fn announce_fixed_viewport(&mut self) {
        if let Some(viewport) = self.fixed_viewport() {
            // Only the latest matters: a drag makes several a frame.
            if matches!(self.events.last(), Some(ReaderEvent::FixedViewport { .. })) {
                self.events.pop();
            }
            self.events.push(ReaderEvent::FixedViewport { viewport });
        }
    }

    /// Whether the end of the last page is drawn: its last step, and in
    /// Continuous its bottom, on the screen (in the last column, when stepping).
    pub(super) fn fixed_end_drawn(&self) -> bool {
        let state = &self.fixed_state;
        if self.is_fixed_continuous() {
            return self.continuous_end_shown()
                && (state.advance == Some(Advance::Scroll)
                    || self.continuous_shown_pan().is_some_and(|pan| self.in_last_column(pan)));
        }
        // A whole page has one step, and its region brings no new `Page` event.
        self.active_fixed_mode().0 == View::Page
            || state.active_request.is_none() && self.current_fixed_frame().is_some() && !self.steps_within_page(true)
    }

    fn in_last_column(&self, pan: (f32, f32)) -> bool {
        self.current_fixed_frame().is_none_or(|frame| {
            let (stop, _) = pdf::continuous_stop_index(frame.cols, frame.rows, pan, self.turns_rtl());
            (stop + 1).is_multiple_of(frame.cols.max(1))
        })
    }

    /// The status change for the page or step just presented; `moved_on`: it
    /// is a later page than the one before. A step whose region isn't drawn yet
    /// waits for its own presentation.
    pub(super) fn fixed_presented(&mut self, moved_on: bool, last: usize, now: u64) -> Option<Status> {
        self.fixed_state.advance?;
        let number = self.shown.as_ref()?.number;
        let at_end = number >= last;
        if at_end {
            if self.target.0 != number || !self.fixed_end_drawn() {
                return None;
            }
            // Judged once: the same page drawn again, after Undo say, isn't reading.
            self.fixed_state.advance = None;
        } else if !moved_on {
            return None;
        }
        self.status.turned_forward_onto(number, at_end, last, &self.book.id, now)
    }

    /// Steps to the previous or next overlapping region in reading order
    /// (respecting RTL), turning to the adjacent page entering at its far edge
    /// when crossing past the first or last stop.
    pub(super) fn step_fixed(&mut self, forward: bool, now: u64) -> bool {
        if !self.fixed || !self.laid_out() {
            return false;
        }
        let advance = forward.then_some(Advance::Step);
        // Continuous stops at the last page's bottom, short of its last row of
        // stops: what is left there is the columns beside this one.
        let continuous = self.is_fixed_continuous();
        let bottom = forward && continuous && self.continuous.at_end;
        if bottom && self.in_last_column(self.fixed_state.pan) {
            return self.advance_past_end(now);
        }
        if continuous && !self.continuous_step_ready() {
            // The zoom under way is drawn first; its page answers this turn.
            return true;
        }
        let rtl = self.turns_rtl();
        let dir = if forward { 1 } else { -1 };
        let step_result = if let Some(frame) = self.current_fixed_frame() {
            if continuous {
                pdf::continuous_step(frame.cols, frame.rows, self.fixed_state.pan, dir, rtl)
            } else {
                pdf::fixed_step(frame.cols, frame.rows, self.fixed_state.pan, dir, rtl)
            }
        } else {
            Err(pdf::fixed_entry_pan(forward, rtl))
        };
        match step_result {
            Ok((next_x, next_y, index, total)) => {
                let next_y = if bottom { self.fixed_state.pan.1 } else { next_y };
                self.fixed_state.pan = (next_x, next_y);
                self.fixed_state.pan_set = true;
                self.fixed_state.advance = advance;
                if continuous {
                    // A step, even within the page, is a turn for the history.
                    self.stepping = true;
                } else {
                    self.announce_fixed_viewport();
                }
                self.request_fixed_region(true);
                if total > 1 {
                    self.events.push(ReaderEvent::FixedViewStep {
                        page: self.target.0 as u32 + 1,
                        view: index as u32 + 1,
                        views: total as u32,
                    });
                }
                true
            }
            Err(enter_pan) => {
                let next_page = if forward {
                    self.target.0.checked_add(1).filter(|&p| p < self.pages)
                } else {
                    self.target.0.checked_sub(1)
                };
                let Some(next_page) = next_page else {
                    return forward && self.advance_past_end(now);
                };
                self.fixed_state.pan = enter_pan;
                self.fixed_state.clear_for_page(true);
                self.fixed_state.pan_set = true;
                if continuous {
                    // A step onto the next page is a turn for the history.
                    self.stepping = true;
                    self.target = (next_page, 0);
                    self.anchor = pdf::position(next_page, 0);
                    self.fixed_state.advance = advance;
                    self.show_continuous(true);
                    true
                } else {
                    let moved = self.go_to(next_page, 0, true);
                    self.fixed_state.advance = advance.filter(|_| moved);
                    moved
                }
            }
        }
    }

    /// Whether a turn from here stays on this page, at another region.
    pub(super) fn steps_within_page(&self, forward: bool) -> bool {
        if forward && self.is_fixed_continuous() && self.continuous.at_end {
            return !self.in_last_column(self.fixed_state.pan);
        }
        self.current_fixed_frame().is_some_and(|frame| {
            let step = if self.is_fixed_continuous() { pdf::continuous_step } else { pdf::fixed_step };
            step(frame.cols, frame.rows, self.fixed_state.pan, if forward { 1 } else { -1 }, self.turns_rtl()).is_ok()
        })
    }

    /// Updates fractional pan (`0..=1`) on the current page without changing
    /// fit/zoom or triggering a full relayout.
    pub(super) fn set_fixed_pan(&mut self, pan_x: f32, pan_y: f32) -> bool {
        if !self.fixed || !self.laid_out() {
            return false;
        }
        let next = (
            if pan_x.is_finite() { pan_x.clamp(0.0, 1.0) } else { self.fixed_state.pan.0 },
            if pan_y.is_finite() { pan_y.clamp(0.0, 1.0) } else { self.fixed_state.pan.1 },
        );
        self.fixed_state.pan = next;
        self.fixed_state.pan_set = true;
        self.not_forward();
        self.announce_fixed_viewport();
        self.request_fixed_region(true);
        true
    }

    /// Changes fit/zoom and fractional pan together without tearing down the
    /// layout generation, persisting the per-book override and requesting a
    /// crisp viewport-sized render.
    pub(super) fn set_fixed_zoom_pan(&mut self, fit: FixedFit, zoom: u32, pan_x: f32, pan_y: f32) -> bool {
        if !self.fixed || !self.laid_out() {
            return false;
        }
        let zoom_clamped = PdfView::ZOOM_PERCENT.clamp(zoom as i32) as u16;
        let view = match fit {
            FixedFit::Page => View::Page,
            FixedFit::Width => View::Width,
            FixedFit::Zoom => View::Zoom,
        };
        let before = self.active_fixed_mode();
        let mut next = self.pdf.clone().unwrap_or_default();
        next.view = view;
        next.zoom_percent = Some(zoom_clamped);
        next.customized = true;
        self.pdf_customized = true;
        self.pdf = Some(next.clone());
        self.saved_pdf = Some(next.clone());
        if let Some(writer) = &self.writer {
            writer.save_pdf_view(next);
        }
        let pan = (
            if pan_x.is_finite() { pan_x.clamp(0.0, 1.0) } else { self.fixed_state.pan.0 },
            if pan_y.is_finite() { pan_y.clamp(0.0, 1.0) } else { self.fixed_state.pan.1 },
        );
        self.fixed_state.pan = pan;
        self.fixed_state.pan_set = true;
        self.not_forward();
        self.announce_layout();
        if self.is_fixed_continuous() {
            self.zoom_continuous();
            return true;
        }
        self.request_fixed_region(true);
        if self.active_fixed_mode() != before {
            // The pages drawn ahead have the old fit.
            let shown = self.target.0;
            self.cache.evict(|page| page.number != shown);
            self.fixed_state.outdated_page = Some(shown);
            self.fixed_state.resync = Some(self.fixed_state.next_request);
        }
        true
    }

    /// Double-tap rule matching the prototype:
    /// - If zoomed past Page fit (`scale > base * 1.01`) → fit `Page`.
    /// - Else if the page has horizontal slack in Page fit → fit `Width`.
    /// - Else zoom ×2 centered at `(tap_x, tap_y)` viewport pixels.
    ///
    /// In Continuous mode, preserves the leading page's vertical offset `pan.1`.
    pub(super) fn double_tap_fixed(&mut self, tap_x: f32, tap_y: f32) -> bool {
        if !self.fixed || !self.laid_out() {
            return false;
        }
        let Some(frame) = self.current_fixed_frame() else {
            return false;
        };
        let (_, zoom) = self.active_fixed_mode();
        let entry = pdf::fixed_entry_pan(true, self.turns_rtl());
        let keep_y = if self.is_fixed_continuous() { self.fixed_state.pan.1 } else { entry.1 };
        if frame.scale > frame.base * 1.01 {
            return self.set_fixed_zoom_pan(FixedFit::Page, u32::from(zoom), entry.0, keep_y);
        }
        if frame.can_fit_width(self.screen.width as i32) {
            return self.set_fixed_zoom_pan(FixedFit::Width, u32::from(zoom), entry.0, keep_y);
        }
        self.commit_fixed_pinch(tap_x, tap_y, tap_x, tap_y, 2.0)
    }

    /// Commits a pinch gesture keeping the content point at `(from_x, from_y)`
    /// positioned at `(to_x, to_y)` while scaling by `factor`, entering `Zoom`
    /// fit clamped to `100..=500%`.
    pub(super) fn commit_fixed_pinch(&mut self, from_x: f32, from_y: f32, to_x: f32, to_y: f32, factor: f32) -> bool {
        if !self.fixed || !self.laid_out() {
            return false;
        }
        let Some(frame) = self.current_fixed_frame() else {
            return false;
        };
        // Touches come in screen pixels, but the frame lies between the bars.
        let area =
            pdf::viewport(self.screen.width, self.screen.height, self.thread.dpi(), &self.effective_page_layout());
        let viewport = (area.w.max(1), area.h.max(1));
        let (from_y, to_y) = (from_y - area.y as f32, to_y - area.y as f32);
        let (next_zoom, next_x, next_y) = if self.is_fixed_continuous() {
            let metrics = FixedPageMetrics {
                page: self.target.0,
                base: frame.base,
                scale: frame.scale,
                wide: frame.wide,
                tall: frame.tall,
                dx: frame.dx,
                slot: frame.dy.max(1.0),
            };
            pdf::continuous_zoom_around(
                metrics,
                self.fixed_state.pan,
                viewport,
                (from_x, from_y),
                (to_x, to_y),
                factor,
                self.continuous_gap_px(),
            )
        } else {
            pdf::fixed_zoom_around(frame, self.fixed_state.pan, viewport, (from_x, from_y), (to_x, to_y), factor)
        };
        self.set_fixed_zoom_pan(FixedFit::Zoom, u32::from(next_zoom), next_x, next_y)
    }
}
