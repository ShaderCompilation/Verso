//! Continuous scrolling of a fixed-page book (PDFs and comics).
//!
//! - **The place** is the leading page (`Session::target`) and the pan
//!   (`FixedState::pan`): fractions of that page's horizontal travel and of its
//!   slot (its height and the gap after it). The screen moves it while a finger
//!   or a fling does and only tells of it (`move_fixed_place`). Jumps, steps and
//!   zooms set it here under a new `place_id`, which the screen then takes over;
//!   a move from the place before is refused.
//! - **The area** (`pdf::ContinuousArea`) is what `verso-book` draws: larger
//!   than the screen, ahead in the direction of travel. A place inside it only
//!   moves the drawing. One request is under way at a time, and its reply asks
//!   again for the latest place if that runs out of the area. The pixels are
//!   handed over once (`area_pixels`), so two buffers of a fixed size are all
//!   there ever are.
//! - **Presenting.** Nothing here saves or counts a place. The screen says which
//!   place of which area it showed (`presented_place`): once at rest, and now and
//!   then on the way. Only that one is saved, timed and judged for the end of the
//!   book, and only when all of it was drawn.
//! - **The end.** Scrolling stops at the end of the last page. Only a pull made
//!   from rest there (`pull_past_end`) goes past it.

use std::sync::Arc;

use verso_core::document::pdf::{self, ContinuousArea, ContinuousFrame, FixedFrame};
use verso_core::document::thread::{Command, Page, PixelBuf};
use verso_core::geom::Rect;
use verso_core::gfx::ColorMode;
use verso_core::stats::tracker::Moment;
use verso_core::store::FixedOffset;

use super::fixed::Advance;
use super::lent::LentPixels;
use super::types::{FixedArea, FixedAreaPage, ReaderEvent};
use super::{Phase, Session};
use crate::settings::FixedLayout;

/// The most the search bar takes at the bottom of the screen, with system text
/// at twice its size (`searchBarHeight` in ReaderSearchBar.kt).
const SEARCH_BAR_DP: f32 = 60.0;

/// A leading page and pan.
type Place = (usize, (f32, f32));

/// A drawn area, and its pixels until the screen takes them.
struct DrawnArea {
    id: u64,
    generation: u64,
    zoom_id: u64,
    area: ContinuousArea,
    pixels: Option<PixelBuf>,
    taken: bool,
}

/// The one request under way.
#[derive(Clone, Copy)]
struct Request {
    id: u64,
    zoom_id: u64,
    /// `ContinuousState::place_id` when it was sent.
    place_id: u64,
    place: Place,
    travel: (f32, f32),
}

/// What the screen showed last.
#[derive(Clone, Copy)]
struct Presented {
    generation: u64,
    place: Place,
    at_end: bool,
}

#[derive(Default)]
pub(super) struct ContinuousState {
    /// The latest area.
    area: Option<DrawnArea>,
    /// The one the screen had before it, and may still show.
    before: Option<DrawnArea>,
    request: Option<Request>,
    next_id: u64,
    /// Grows with each change of fit or zoom, which no older area suits.
    zoom_id: u64,
    /// Grows when the place is set here rather than moved by the screen, which
    /// owns it from there on.
    place_id: u64,
    /// The last one the screen was told of.
    told: Option<u64>,
    /// The last direction of travel, by its signs.
    travel: (f32, f32),
    /// How far the finger has gone back against `travel`.
    back: (f32, f32),
    /// A `Page` event is due with the next place, also on the same page.
    page_owed: bool,
    presented: Option<Presented>,
    /// The page last reported as failed.
    failed: Option<usize>,
    /// The place is at the end of the last page.
    pub(super) at_end: bool,
    /// The screen came to rest there, so that a pull goes past it.
    end_armed: bool,
}

impl ContinuousState {
    /// The place is set anew: moves from the one before no longer count.
    pub(super) fn place_set(&mut self) {
        self.place_id += 1;
        self.travel = (0.0, 0.0);
        self.back = (0.0, 0.0);
        self.at_end = false;
        self.end_armed = false;
    }

    /// Nothing drawn for the layout before counts any more.
    pub(super) fn clear_for_layout(&mut self) {
        self.place_set();
        self.area = None;
        self.before = None;
        self.request = None;
        self.presented = None;
        self.failed = None;
    }

    /// The offset the screen shows, the only one to save.
    pub(super) fn presented_offset(&self) -> Option<FixedOffset> {
        let (_, (x, y)) = self.presented?.place;
        Some(FixedOffset { x, y }.clamped())
    }

    fn turn_travel(&mut self, delta: (f32, f32), slop: f32) {
        let axis = |travel: &mut f32, back: &mut f32, delta: f32| {
            if delta == 0.0 {
                return;
            }
            if *travel == 0.0 || delta.signum() == *travel {
                (*travel, *back) = (delta.signum(), 0.0);
                return;
            }
            // A finger is never quite still: a real turn back takes a little way.
            *back += delta.abs();
            if *back >= slop {
                (*travel, *back) = (delta.signum(), 0.0);
            }
        };
        axis(&mut self.travel.0, &mut self.back.0, delta.0);
        axis(&mut self.travel.1, &mut self.back.1, delta.1);
    }

    #[cfg(test)]
    pub(super) fn drawing(&self) -> bool {
        self.request.is_some()
    }

    #[cfg(test)]
    pub(super) fn area_id(&self) -> Option<u64> {
        self.area.as_ref().map(|a| a.id)
    }

    #[cfg(test)]
    pub(super) fn requests(&self) -> u64 {
        self.next_id
    }

    /// The height of a slot in the latest area.
    #[cfg(test)]
    pub(super) fn slot(&self) -> f32 {
        self.area.as_ref().map_or(1.0, |a| a.area.pages[0].slot)
    }
}

impl Session {
    pub(super) fn is_fixed_continuous(&self) -> bool {
        if !self.fixed {
            return false;
        }
        match &self.pdf {
            Some(v) => v.continuous,
            None => self.applied.fixed_view.layout == FixedLayout::Continuous,
        }
    }

    pub(super) fn continuous_gap_px(&self) -> f32 {
        (pdf::CONTINUOUS_GAP_DP * self.screen.dpi.max(1) as f32 / 160.0).round().max(1.0)
    }

    /// Page metadata for `presented`, whose pixels are the area's.
    pub(super) fn continuous_shown_page(&self, generation: u64, number: usize) -> Arc<Page> {
        let number = number.min(self.pages.saturating_sub(1));
        Arc::new(Page {
            generation,
            number,
            part: 0,
            parts: 1,
            color: ColorMode::Color32,
            pixels: Vec::new().into(),
            position: pdf::position(number, 0),
            progress: pdf::page_progress(number, self.pages),
            offset: None,
            images: false,
            panels: false,
            grid: false,
            part_at: None,
            fixed_frame: None,
            annotation_revision: 0,
            cue_rects: Default::default(),
            storyteller_locator: Default::default(),
            contrast: 0,
            hinting: Default::default(),
            dark: false,
            annotations: Vec::new(),
            painted: Vec::new(),
            links: Vec::new(),
            image_rects: Vec::new(),
        })
    }

    /// The latest area, if it has the current layout and zoom.
    fn current_area(&self) -> Option<&DrawnArea> {
        let state = &self.continuous;
        state.area.as_ref().filter(|a| a.generation == self.cache.generation && a.zoom_id == state.zoom_id)
    }

    fn place(&self) -> Place {
        (self.target.0, self.fixed_state.pan)
    }

    /// The leading page's frame, once an area holds it.
    pub(super) fn continuous_frame(&self) -> Option<FixedFrame> {
        self.current_area()?.area.page(self.target.0).map(|p| p.frame)
    }

    /// The place's id, and the zoom of the areas that can show it.
    pub(super) fn continuous_ids(&self) -> (u64, u64) {
        (self.continuous.place_id, self.continuous.zoom_id)
    }

    /// The most `pan.1` may be on `frame`'s page.
    pub(super) fn continuous_max_pan(&self, frame: &FixedFrame) -> f32 {
        if self.target.0 + 1 < self.pages {
            return 1.0;
        }
        let viewport = self.current_area().map_or(self.screen.height as i32, |a| a.area.viewport.h);
        pdf::continuous_max_pan_y(frame.tall, frame.dy, viewport)
    }

    /// Goes to the place set in `target` and `pan` by a jump, a step or a zoom.
    /// With `page`, a `Page` event follows even on the same page.
    pub(super) fn show_continuous(&mut self, page: bool) {
        self.continuous.place_set();
        self.continuous.page_owed |= page;
        self.place_moved();
        self.draw_continuous();
    }

    /// The same for a change of fit or zoom, which every area drawn is too old for.
    pub(super) fn zoom_continuous(&mut self) {
        self.continuous.zoom_id += 1;
        self.show_continuous(true);
    }

    /// Steps in reading order; `None` while the zoom is being drawn, when
    /// there is no telling where a step goes.
    pub(super) fn continuous_step_ready(&mut self) -> bool {
        let ready = self.current_area().is_some() || self.continuous.request.is_none();
        self.continuous.page_owed |= !ready;
        ready
    }

    /// Keeps the place inside the last page and says so to Kotlin, once the
    /// area knows its page. Until then the screen goes on showing the last one.
    fn place_moved(&mut self) {
        let Some(frame) = self.continuous_frame() else { return };
        let page = self.target.0;
        let max = self.continuous_max_pan(&frame);
        self.fixed_state.pan.1 = self.fixed_state.pan.1.clamp(0.0, max);
        self.continuous.at_end = page + 1 >= self.pages && (max - self.fixed_state.pan.1) * frame.dy <= 1.0;
        if !self.continuous.at_end {
            self.continuous.end_armed = false;
        }
        let generation = self.cache.generation;
        let turned = self.announced.replace((generation, page, 0)) != Some((generation, page, 0));
        self.target_share = self.share_of_page(page);
        self.anchor = pdf::position(page, 0);
        self.anchor_progress = pdf::page_progress(page, self.pages);
        // The screen knows of its own moves; a new page may have another size.
        if self.continuous.told.replace(self.continuous.place_id) != Some(self.continuous.place_id) || turned {
            self.announce_fixed_viewport();
        }
        if std::mem::take(&mut self.continuous.page_owed) || turned {
            self.next_revision += 1;
            self.revisions.insert((generation, page, 0), self.next_revision);
            let page = self.continuous_shown_page(generation, page);
            let described = self.describe(&page);
            self.events.push(ReaderEvent::Page { page: described });
            self.emit_chrome_for(&page);
        }
    }

    /// Asks for an area around the latest place when the one there is runs out
    /// of it, unless a request is under way: its reply asks again.
    pub(super) fn draw_continuous(&mut self) {
        if !self.is_fixed_continuous() || self.phase != Phase::Open || self.pages == 0 {
            return;
        }
        let state = &self.continuous;
        if state.request.is_some() {
            return;
        }
        let (page, pan) = self.place();
        if let Some(drawn) = self.current_area() {
            // The screen takes the last one before the next is worth drawing.
            let waiting = drawn.pixels.is_some() && drawn.area.covers(page, pan);
            if waiting || !drawn.area.runs_out(page, pan, state.travel) {
                return;
            }
        }
        self.send_continuous();
    }

    fn send_continuous(&mut self) {
        let (view, zoom_percent) = self.active_fixed_mode();
        let place = (self.target.0.min(self.pages - 1), self.fixed_state.pan);
        let gap_px = self.continuous_gap_px();
        let state = &mut self.continuous;
        state.next_id += 1;
        let request = Request {
            id: state.next_id,
            zoom_id: state.zoom_id,
            place_id: state.place_id,
            place,
            travel: state.travel,
        };
        state.request = Some(request);
        // Pixels nobody took are too old now: the next area goes into their buffer.
        if let Some(area) = &mut state.area {
            area.pixels = None;
        }
        self.send(Command::FixedContinuous {
            generation: self.cache.generation,
            request_id: request.id,
            leading: place.0,
            view,
            zoom_percent,
            pan_x: place.1.0.clamp(0.0, 1.0),
            pan_y: place.1.1.clamp(0.0, 1.0),
            travel: request.travel,
            gap_px,
            max_bytes: self.thread.area_budget(),
            dark: false,
        });
    }

    /// Takes the drawn area, and asks for the next one if the latest place
    /// already runs out of this.
    pub(super) fn receive_fixed_continuous(
        &mut self,
        generation: u64,
        request_id: u64,
        frame: ContinuousFrame,
        pixels: PixelBuf,
    ) {
        if generation != self.cache.generation {
            return;
        }
        let Some(request) = self.continuous.request.take_if(|r| r.id == request_id) else { return };
        if !self.is_fixed_continuous() {
            return;
        }
        if request.zoom_id != self.continuous.zoom_id {
            return self.draw_continuous();
        }
        if request.place_id == self.continuous.place_id && request.place == self.place() {
            // Kept inside the book.
            self.target = (frame.leading, 0);
            self.fixed_state.pan = (frame.pan_x, frame.pan_y);
        }
        if frame.area.page(self.target.0).is_none() {
            // Drawn for a place the reader has left by now.
            return self.draw_continuous();
        }
        let area = DrawnArea {
            id: request_id,
            generation,
            zoom_id: request.zoom_id,
            area: frame.area,
            pixels: Some(pixels),
            taken: false,
        };
        let described = self.describe_area(&area);
        if let Some(old) = self.continuous.area.replace(area).filter(|old| old.taken) {
            self.continuous.before = Some(old);
        }
        if let Some((page, detail)) = frame.failed {
            log::error!("page {}: {detail}", page + 1);
            if self.continuous.failed.replace(page) != Some(page) {
                self.events.push(ReaderEvent::PageFailed { page: page as u32, detail });
            }
        }
        self.place_moved();
        // After its place, which Kotlin needs to show it.
        self.events.push(ReaderEvent::FixedArea { area: described });
        self.draw_continuous();
    }

    /// The area couldn't be drawn: the place goes back to the one on the
    /// screen, or stays when there is none. With nothing drawn to go back to,
    /// no frame follows and the screen never hears of the place it can move,
    /// so the area is asked for once more; a page that failed before isn't
    /// asked for again by itself.
    pub(super) fn continuous_failed(&mut self, request_id: u64, page: usize, detail: String) {
        if self.continuous.request.take_if(|r| r.id == request_id).is_none() {
            return;
        }
        log::error!("continuous page {}: {detail}", page + 1);
        self.not_forward();
        if let Some(shown) = self.continuous.presented.filter(|p| p.generation == self.cache.generation) {
            self.target = (shown.place.0, 0);
            self.fixed_state.pan = shown.place.1;
        }
        let nothing_drawn = self.continuous_frame().is_none();
        self.continuous.place_set();
        self.continuous.page_owed = true;
        self.place_moved();
        self.events.push(ReaderEvent::PageFailed { page: page as u32, detail });
        if nothing_drawn && self.continuous.failed != Some(page) {
            self.continuous.failed = Some(page);
            self.draw_continuous();
        }
    }

    fn describe_area(&self, drawn: &DrawnArea) -> FixedArea {
        let area = &drawn.area;
        let (margin, gap) = pdf::continuous_shades(self.pdf.as_ref().is_some_and(|v| v.invert));
        let gray = |shade: u8| u32::from_be_bytes([255, shade, shade, shade]);
        FixedArea {
            id: drawn.id,
            generation: drawn.generation,
            zoom_id: drawn.zoom_id,
            width: area.width as u32,
            height: area.height as u32,
            view_left: area.viewport.x,
            view_top: area.viewport.y,
            view_width: area.viewport.w,
            view_height: area.viewport.h,
            margin_color: gray(margin),
            gap_color: gray(gap),
            book_pages: self.pages as u32,
            pages: area
                .pages
                .iter()
                .map(|p| FixedAreaPage {
                    page: p.page as u32,
                    top: p.top,
                    slot_height: p.slot,
                    width: p.frame.wide,
                    height: p.frame.tall,
                    travel_x: p.frame.dx,
                    drawn_x: p.drawn_x,
                    drawn_top: p.drawn.y,
                    drawn_width: p.drawn.w,
                    drawn_height: p.drawn.h,
                })
                .collect(),
        }
    }

    /// Hands over the pixels of area `id`, once; None when a newer area is on
    /// its way instead.
    pub(super) fn area_pixels(&mut self, id: u64) -> Option<Arc<LentPixels>> {
        let drawn = self.continuous.area.as_mut().filter(|a| a.id == id)?;
        let pixels = drawn.pixels.take()?;
        drawn.taken = true;
        let (width, height) = (drawn.area.width as u32, drawn.area.height as u32);
        self.draw_continuous();
        LentPixels::new(width, height, pixels)
    }

    /// Moves the place so that `hit`, in 10,000ths of page `page`, is in the
    /// view, a third down it: a jump goes only to the page's top. The search bar
    /// lies over the end of the view, so a hit there counts as outside.
    pub(super) fn show_on_page(&mut self, page: usize, hit: Rect) {
        let Some(view) = self.current_area().map(|a| a.area.viewport) else { return };
        let Some(frame) = self.continuous_frame().filter(|_| page == self.target.0) else { return };
        let of = |share: i32, size: f32| share as f32 / 10_000.0 * size;
        let (left, right) = (of(hit.x, frame.wide), of(hit.x + hit.w, frame.wide));
        let (top, bottom) = (of(hit.y, frame.tall), of(hit.y + hit.h, frame.tall));
        let (w, h) = (view.w as f32, view.h as f32);
        let bar = (SEARCH_BAR_DP * self.screen.dpi.max(1) as f32 / 160.0).min(h / 3.0);
        let mut pan = self.fixed_state.pan;
        let (x, y) = (pan.0 * frame.dx, pan.1 * frame.dy);
        if frame.dx > 0.5 && (left < x || right > x + w) {
            pan.0 = (((left + right - w) / 2.0) / frame.dx).clamp(0.0, 1.0);
        }
        if frame.dy > 0.0 && (top < y || bottom > y + h - bar) {
            pan.1 = ((top - h / 3.0) / frame.dy).clamp(0.0, 1.0);
        }
        if pan != self.fixed_state.pan {
            self.fixed_state.pan = pan;
            self.fixed_state.pan_set = true;
            self.show_continuous(false);
        }
    }

    /// The screen moved the place it took over as `place_id` to `page` and
    /// `pan`, by `(dx, dy)` pixels since the last time, positive down and
    /// forward. False, with nothing changed, once the place was set anew.
    pub(super) fn move_fixed_place(
        &mut self,
        place_id: u64,
        page: usize,
        pan: (f32, f32),
        (dx, dy): (f32, f32),
    ) -> bool {
        if !self.is_fixed_continuous()
            || !self.laid_out()
            || place_id != self.continuous.place_id
            || page >= self.pages
            || ![pan.0, pan.1, dx, dy].iter().all(|v| v.is_finite())
        {
            return false;
        }
        self.continuous.turn_travel((dx, dy), self.screen.height as f32 / 64.0);
        // Moving sideways at the end isn't reading onto it.
        if dy < 0.0 {
            self.fixed_state.advance = None;
        } else if dy > 0.0 && !self.continuous.at_end {
            self.fixed_state.advance = Some(Advance::Scroll);
        }
        // Moving the leading page is a turn for the history and the statistics.
        if page != self.target.0 {
            self.stepping = true;
        }
        self.target = (page, 0);
        self.fixed_state.pan = (pan.0.clamp(0.0, 1.0), pan.1.clamp(0.0, 1.0));
        self.fixed_state.pan_set = true;
        self.place_moved();
        self.draw_continuous();
        true
    }

    /// A pull past the end of the last page, long enough to be meant and made
    /// from rest there. False when the screen hadn't come to rest at the end.
    pub(super) fn pull_past_end(&mut self, at: Moment) -> bool {
        if !std::mem::take(&mut self.continuous.end_armed) || !self.is_fixed_continuous() {
            return false;
        }
        if self.continuous_end_shown() && self.ends_at(self.target.0) {
            self.reach_end(at.unix);
        }
        true
    }

    /// Whether the screen shows the end of the last page, and the place is there.
    pub(super) fn continuous_end_shown(&self) -> bool {
        self.continuous.presented.is_some_and(|shown| {
            shown.generation == self.cache.generation && shown.at_end && shown.place.0 == self.target.0
        })
    }

    /// The pan the screen shows.
    pub(super) fn continuous_shown_pan(&self) -> Option<(f32, f32)> {
        self.continuous.presented.map(|shown| shown.place.1)
    }

    /// The screen showed this place of area `id`: the one way a Continuous
    /// place is saved or counted. False, with nothing written, for an area of
    /// an old layout or one long replaced, and while part of what the place
    /// shows isn't drawn. `settled`: the screen is at rest there, so its text is
    /// read, and a pull at the end goes past it.
    pub(super) fn presented_place(&mut self, id: u64, page: usize, pan: (f32, f32), settled: bool, at: Moment) -> bool {
        if self.phase != Phase::Open || !self.is_fixed_continuous() || !(pan.0.is_finite() && pan.1.is_finite()) {
            return false;
        }
        let state = &self.continuous;
        let drawn = [&state.area, &state.before].into_iter().flatten().find(|a| a.id == id);
        let Some(drawn) = drawn.filter(|a| a.generation == self.cache.generation && a.area.covers(page, pan)) else {
            return false;
        };
        let at_end = page + 1 >= self.pages
            && drawn
                .area
                .page(page)
                .is_some_and(|p| pan.1 * p.slot >= (p.frame.tall - drawn.area.viewport.h as f32).max(0.0) - 1.0);
        let generation = drawn.generation;
        self.continuous.presented = Some(Presented { generation, place: (page, pan), at_end });
        let presented = self.page_presented(generation, page, 0, settled, at);
        self.continuous.end_armed = settled && presented && self.continuous.at_end && self.continuous_end_shown();
        presented
    }
}
