//! Temporary mid-page reading mark: a dot in the left or right margin placed by
//! long-pressing the margin, snapped to the optical middle of the nearest text
//! line from the rendered page pixels, optionally dragged while holding,
//! toggled off by long-pressing the same line, and auto-cleared on page turn.
use super::*;
use verso_core::document::thread::SelectionRequest;
use verso_core::document::{Selection, SelectionQuery};
use verso_core::geom::Point;
use verso_core::gfx::ColorMode;
use verso_core::page_layout::{PageGeometry, PageLayout};
use verso_core::store::{MarginSide, ReadingMark};

/// Dot radius in millimetres (~2.2 mm diameter at 300 DPI).
const DOT_RADIUS_MM: f32 = 1.1;
/// Maximum distance from the text column to the dot centre, so wide margins
/// keep the dot close to the text rather than floating near the screen edge.
const DOT_TEXT_GAP_MM: f32 = 3.5;
/// Fallback vertical hit slop for toggling off an unsnapped dot (blank/image pages).
const TOGGLE_HIT_MM: f32 = 4.5;
/// Minimum luminance difference from the page background to count as text ink.
const INK_DELTA: u8 = 64;
/// Minimum ink band height to count as a text line (filters out isolated specks/accents).
const MIN_LINE_MM: f32 = 0.8;
/// Maximum ink band height to count as a text line (skips illustrations/images).
const MAX_LINE_MM: f32 = 18.0;
/// Maximum distance from touch `y` to snap to a text line (keeps touches beside
/// tall skipped illustrations from jumping far away).
const MAX_SNAP_MM: f32 = 15.0;
/// Horizontal pixel sampling interval when scanning rows for text ink.
const SAMPLE_STEP_MM: f32 = 0.25;

/// Monotonic request ID offset so reading-mark `SelectionRequest`s never
/// collide with `SelectionState` or search highlight requests.
const REQUEST_ID_BASE: u64 = 1 << 62;

#[derive(Clone, Copy, Debug)]
struct DetectedLine {
    y: i32,
    x_min: i32,
    x_max: i32,
}

#[derive(Clone, Copy, Debug)]
struct MarkTouch {
    side: MarginSide,
    dragging: bool,
    /// The press removed the mark: the rest of the touch leaves it removed,
    /// since a held finger always jitters a little.
    removed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LinesKey {
    generation: u64,
    number: usize,
    part: usize,
    side: i32,
    top: i32,
    bottom: i32,
    /// The page (of two side by side) and column count the lines were
    /// scanned from: the other page's lines must not snap this side's dot.
    margin: MarginSide,
    columns: u32,
}

enum PendingQuery {
    /// Capturing a text anchor (`SelectionQuery::Word`) for a newly placed or moved mark.
    Anchor {
        request: SelectionRequest,
        page_position: Position,
        y_bp: u16,
        y: i32,
        /// Remaining candidate `x` coordinates on the snapped line if `Word` hits punctuation/space.
        remaining_xs: Vec<i32>,
    },
    /// Relocating an anchored mark (`SelectionQuery::Geometry`) after rotation or relayout.
    Relocate { request: SelectionRequest },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResolvedMark {
    /// Already resolved (or unresolvable) for this layout generation.
    OnGeneration(u64),
    /// In this layout generation, the anchor lives on `page` (not the currently viewed one).
    AtPage { generation: u64, page: usize },
}

#[derive(Default)]
pub(super) struct ReadingMarkState {
    pub mark: Option<ReadingMark>,
    touch: Option<MarkTouch>,
    /// True after a drag moved the mark; flushed on release or sleep/close.
    dirty: bool,
    /// Cached detected text lines for the page currently being marked.
    lines_cache: Option<(LinesKey, Vec<DetectedLine>)>,
    /// In-flight anchor capture or post-relayout relocation query.
    pending: Option<PendingQuery>,
    /// Layout generation where `mark` was placed or last resolved.
    resolved: Option<ResolvedMark>,
    /// Monotonic counter for `SelectionRequest::id`.
    next_id: u64,
}

impl ReadingMarkState {
    fn next_request_id(&mut self) -> u64 {
        self.next_id = self.next_id.wrapping_add(1);
        REQUEST_ID_BASE | self.next_id
    }

    /// A margin touch is under way or a drag is still unsaved.
    pub fn active(&self) -> bool {
        self.touch.is_some() || self.dirty
    }

    /// An anchor or relocation query is in flight on `verso-book`.
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Whether `request` belongs to this state's in-flight query.
    pub fn is_pending(&self, request: SelectionRequest) -> bool {
        match &self.pending {
            Some(PendingQuery::Anchor { request: r, .. } | PendingQuery::Relocate { request: r }) => *r == request,
            None => false,
        }
    }

    /// Drops an in-flight query whose layout generation moved on.
    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }

    /// Clears any active mark and persists the removal if one was set.
    pub fn clear(&mut self, persistence: &Writer) {
        self.touch = None;
        self.dirty = false;
        self.lines_cache = None;
        self.pending = None;
        self.resolved = None;
        if self.mark.take().is_some() {
            persistence.save_reading_mark(None);
        }
    }

    /// Ends an active touch on sleep/close/quit and flushes any unsaved drag.
    pub fn stop_pending(&mut self, persistence: &Writer) {
        self.touch = None;
        self.lines_cache = None;
        self.pending = None;
        if std::mem::take(&mut self.dirty) {
            persistence.save_reading_mark(self.mark.clone());
        }
    }

    /// Snaps `raw_y` to the optical vertical center of the nearest text line on
    /// `page`, caching the page's detected lines while a gesture is active.
    /// Returns `(y, snapped)`.
    #[allow(clippy::too_many_arguments)]
    fn snap_y(
        &mut self,
        raw_y: i32,
        page: &Page,
        screen: Rect,
        geometry: &PageGeometry,
        t: &Theme,
        margin: MarginSide,
        columns: u32,
        font_px: i32,
    ) -> (i32, bool) {
        let key = LinesKey {
            generation: page.generation,
            number: page.number,
            part: page.part,
            side: geometry.side,
            top: geometry.top,
            bottom: geometry.bottom,
            margin,
            columns,
        };
        let needs_scan = self.lines_cache.as_ref().is_none_or(|(k, _)| *k != key);
        if needs_scan {
            let scan = text_scan_range(screen, geometry, margin, columns, font_px);
            let lines = detect_lines(page, screen, geometry, t, scan);
            self.lines_cache = Some((key, lines));
        }
        let lines = &self.lines_cache.as_ref().expect("populated above").1;
        snap_to_nearest_line(raw_y, lines, t.mm(MAX_SNAP_MM)).map_or((raw_y, false), |line| (line.y, true))
    }

    /// Requests a text anchor (`SelectionQuery::Word`) on the snapped line for
    /// the current mark so screen rotation or relayout can follow the same line.
    fn request_anchor(&mut self, page: &Page, screen: Rect, geometry: &PageGeometry, t: &Theme, worker: &Worker) {
        let Some(mark) = &self.mark else { return };
        let center_y = dot_center(mark, screen, geometry, t).y;
        let page_position = mark.page_position.clone();
        let y_bp = mark.y_bp;
        let line =
            self.lines_cache.as_ref().and_then(|(_, lines)| snap_to_nearest_line(center_y, lines, t.mm(MAX_SNAP_MM)));
        let Some(line) = line else { return };
        let mut xs = line_sample_xs(line);
        if xs.is_empty() {
            return;
        }
        let first_x = xs.remove(0);
        let request = SelectionRequest { generation: page.generation, page: page.number, id: self.next_request_id() };
        self.pending = Some(PendingQuery::Anchor { request, page_position, y_bp, y: line.y, remaining_xs: xs });
        worker.send(Command::Select { request, query: SelectionQuery::Word(Point::new(first_x, line.y)) });
    }

    /// Relocates an anchored mark onto `page` after a rotation or relayout.
    pub fn maybe_relocate(&mut self, page: &Page, worker: &Worker) {
        if self.touch.is_some() {
            return;
        }
        let Some(anchor) = self.mark.as_ref().and_then(|m| m.anchor.clone()) else { return };
        let already_resolved = match self.resolved {
            Some(ResolvedMark::OnGeneration(generation)) => generation == page.generation,
            Some(ResolvedMark::AtPage { generation, page: p }) => generation == page.generation && p != page.number,
            None => false,
        };
        if already_resolved {
            return;
        }
        if matches!(
            self.pending,
            Some(PendingQuery::Relocate { request }) if request.generation == page.generation && request.page == page.number
        ) {
            return;
        }
        let request = SelectionRequest { generation: page.generation, page: page.number, id: self.next_request_id() };
        self.pending = Some(PendingQuery::Relocate { request });
        worker.send(Command::Select { request, query: SelectionQuery::Geometry(anchor) });
    }

    /// Handles a `Reply::Selection` for an in-flight anchor or relocation query.
    #[allow(clippy::too_many_arguments)]
    pub fn receive_selection(
        &mut self,
        request: SelectionRequest,
        result: Result<Option<Selection>, String>,
        page: Option<&Page>,
        screen: Rect,
        geometry: &PageGeometry,
        persistence: &Writer,
        worker: &Worker,
        cx: &mut EventCx,
        columns: u32,
        font_px: i32,
    ) {
        let Some(pending) = self.pending.take() else { return };
        match pending {
            PendingQuery::Anchor { request: expected, page_position, y_bp, y, mut remaining_xs }
                if expected == request =>
            {
                let matches_mark =
                    self.mark.as_ref().is_some_and(|m| m.page_position == page_position && m.y_bp == y_bp);
                if !matches_mark {
                    return;
                }
                match result {
                    Ok(Some(sel)) => {
                        if let Some(mark) = &mut self.mark {
                            mark.anchor = Some(sel.range);
                            persistence.save_reading_mark(self.mark.clone());
                        }
                    }
                    Ok(None) if !remaining_xs.is_empty() => {
                        let next_x = remaining_xs.remove(0);
                        let next_req = SelectionRequest {
                            generation: request.generation,
                            page: request.page,
                            id: self.next_request_id(),
                        };
                        self.pending =
                            Some(PendingQuery::Anchor { request: next_req, page_position, y_bp, y, remaining_xs });
                        worker.send(Command::Select {
                            request: next_req,
                            query: SelectionQuery::Word(Point::new(next_x, y)),
                        });
                    }
                    Ok(None) => {}
                    Err(message) => log::warn!("reading mark anchor: {message}"),
                }
            }
            PendingQuery::Relocate { request: expected } if expected == request => {
                let Some(page) = page.filter(|p| p.generation == request.generation && p.number == request.page) else {
                    return;
                };
                match result {
                    Ok(Some(sel)) if !sel.rects.is_empty() => {
                        self.resolved = Some(ResolvedMark::OnGeneration(request.generation));
                        let first = sel.rects[0];
                        let raw_y = first.y + first.h / 2;
                        let margin = if columns >= 2 {
                            if first.x + first.w / 2 < screen.w / 2 { MarginSide::Left } else { MarginSide::Right }
                        } else {
                            self.mark.as_ref().map_or(MarginSide::Left, |m| m.side)
                        };
                        let (y, _) = self.snap_y(raw_y, page, screen, geometry, cx.theme, margin, columns, font_px);
                        let y_bp = y_to_bp(y, screen, geometry);
                        if let Some(mark) = &mut self.mark {
                            mark.side = margin;
                            mark.y_bp = y_bp;
                            mark.page_position = page.position.clone();
                            persistence.save_reading_mark(self.mark.clone());
                            cx.redraw();
                        }
                    }
                    Ok(Some(sel)) => {
                        self.resolved =
                            Some(ResolvedMark::AtPage { generation: request.generation, page: sel.start_page });
                    }
                    Ok(None) => {
                        self.resolved = Some(ResolvedMark::OnGeneration(request.generation));
                    }
                    Err(message) => {
                        log::warn!("reading mark relocate: {message}");
                        self.resolved = Some(ResolvedMark::OnGeneration(request.generation));
                    }
                }
            }
            other => self.pending = Some(other),
        }
    }

    /// Handles a touch continuation (`Move`, `End`, `Cancel`) while a margin
    /// long-press is active, and clears stale touch state on a fresh `Down`.
    /// Returns `true` when the gesture was consumed.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_active_touch(
        &mut self,
        g: &Gesture,
        screen: Rect,
        geometry: &PageGeometry,
        page: Option<&Page>,
        is_pdf: bool,
        persistence: &Writer,
        worker: &Worker,
        cx: &mut EventCx,
        columns: u32,
        font_px: i32,
    ) -> bool {
        if matches!(g, Gesture::Down(_)) {
            self.stop_pending(persistence);
            return false;
        }
        let Some(mut touch) = self.touch else {
            return false;
        };
        match *g {
            Gesture::Move(p) if !touch.removed => {
                if let Some(page) = page {
                    let (y, _) = self.snap_y(p.y, page, screen, geometry, cx.theme, touch.side, columns, font_px);
                    let y_bp = y_to_bp(y, screen, geometry);
                    let moved = self.mark.as_ref().is_none_or(|m| m.side != touch.side || m.y_bp != y_bp);
                    if moved {
                        self.pending = None;
                        self.resolved = Some(ResolvedMark::OnGeneration(page.generation));
                        self.mark = Some(ReadingMark {
                            side: touch.side,
                            y_bp,
                            page_position: page.position.clone(),
                            anchor: None,
                        });
                        touch.dragging = true;
                        self.touch = Some(touch);
                        self.dirty = true;
                        cx.redraw();
                    }
                }
            }
            // The drag's Fast trail gets its Ui pass from the app's fast debt
            // when the finger lifts; nothing to redraw here.
            Gesture::End(_) | Gesture::Cancel(_) => {
                if !touch.removed {
                    if std::mem::take(&mut self.dirty) {
                        persistence.save_reading_mark(self.mark.clone());
                    }
                    if !is_pdf
                        && let Some(page) = page
                        && let Some(mark) = &self.mark
                        && mark.anchor.is_none()
                        && mark.page_position == page.position
                    {
                        self.request_anchor(page, screen, geometry, cx.theme, worker);
                    }
                }
                self.touch = None;
                self.lines_cache = None;
            }
            _ => {}
        }
        true
    }

    /// Handles a `Gesture::LongPress` over a bare page. Returns `true` when
    /// the point fell in the left or right margin and placed or removed a mark.
    #[allow(clippy::too_many_arguments)]
    pub fn long_press(
        &mut self,
        p: Point,
        screen: Rect,
        geometry: &PageGeometry,
        page: &Page,
        persistence: &Writer,
        cx: &mut EventCx,
        columns: u32,
        font_px: i32,
    ) -> bool {
        let Some(side) = margin_side(p, screen, geometry) else {
            return false;
        };
        let (y, snapped) = self.snap_y(p.y, page, screen, geometry, cx.theme, side, columns, font_px);
        let hit_existing = self.mark.as_ref().is_some_and(|m| {
            m.page_position == page.position && m.side == side && {
                let c = dot_center(m, screen, geometry, cx.theme);
                let tol = if snapped { 2 } else { cx.theme.mm(TOGGLE_HIT_MM) };
                (y - c.y).abs() <= tol
            }
        });
        self.pending = None;
        if hit_existing {
            self.mark = None;
            self.resolved = None;
        } else {
            let y_bp = y_to_bp(y, screen, geometry);
            self.mark = Some(ReadingMark { side, y_bp, page_position: page.position.clone(), anchor: None });
            self.resolved = Some(ResolvedMark::OnGeneration(page.generation));
        }
        self.touch = Some(MarkTouch { side, dragging: false, removed: hit_existing });
        self.dirty = false;
        persistence.save_reading_mark(self.mark.clone());
        cx.redraw();
        true
    }

    /// Draws the margin dot when the current page matches its saved position.
    pub fn draw(&self, cx: &mut DrawCx, screen: Rect, geometry: &PageGeometry, page: &Page) {
        let relocating = matches!(self.pending, Some(PendingQuery::Relocate { .. }));
        let elsewhere = matches!(
            self.resolved,
            Some(ResolvedMark::AtPage { generation, page: p }) if generation == page.generation && p != page.number
        );
        if !relocating
            && !elsewhere
            && let Some(mark) = &self.mark
            && mark.page_position == page.position
        {
            let t = cx.theme;
            let radius = dot_radius(t);
            let center = dot_center(mark, screen, geometry, t);
            cx.canvas.fill_circle(center.x as f32, center.y as f32, radius as f32, INK);
        }
        if let Some(touch) = self.touch
            && touch.dragging
        {
            let strip = margin_strip(touch.side, screen, geometry);
            cx.hint(strip, RefreshMode::Fast);
        }
    }
}

/// The horizontal span to scan for lines on `margin`'s side: the whole
/// text column, or with two pages per screen only that page's column
/// (the gutter between them is `PageLayout::two_page_gutter`).
pub(super) fn text_scan_range(
    screen: Rect,
    geometry: &PageGeometry,
    margin: MarginSide,
    columns: u32,
    font_px: i32,
) -> (i32, i32) {
    let (x0, x1) = (geometry.side, screen.w - geometry.side);
    if columns < 2 {
        return (x0, x1);
    }
    let mid = screen.w / 2;
    let half_gutter = PageLayout::two_page_gutter(geometry.side, font_px) / 2;
    match margin {
        MarginSide::Left => (x0, (mid - half_gutter).max(x0)),
        MarginSide::Right => ((mid + half_gutter).min(x1), x1),
    }
}

/// Finds the ink-weighted vertical centers of text lines inside `scan`
/// (one page's text column) from its already-rendered pixel buffer.
#[cfg(test)]
pub(super) fn detect_line_centers(
    page: &Page,
    screen: Rect,
    geometry: &PageGeometry,
    t: &Theme,
    scan: (i32, i32),
) -> Vec<i32> {
    detect_lines(page, screen, geometry, t, scan).into_iter().map(|l| l.y).collect()
}

fn detect_lines(page: &Page, screen: Rect, geometry: &PageGeometry, t: &Theme, scan: (i32, i32)) -> Vec<DetectedLine> {
    let w = screen.w.max(0) as usize;
    let h = screen.h.max(0) as usize;
    let bpp = match page.color {
        ColorMode::Gray8 => 1,
        ColorMode::Color32 => 4,
    };
    if w == 0 || h == 0 || page.pixels.len() != w * h * bpp {
        return Vec::new();
    }
    let top = geometry.top.clamp(0, screen.h) as usize;
    let bottom = (screen.h - geometry.bottom).clamp(geometry.top, screen.h) as usize;
    let x0 = scan.0.clamp(0, screen.w) as usize;
    let x1 = scan.1.clamp(0, screen.w) as usize;
    if bottom <= top || x1 <= x0 {
        return Vec::new();
    }

    let luma = |x: usize, y: usize| -> u8 {
        let idx = (y * w + x) * bpp;
        match page.color {
            ColorMode::Gray8 => page.pixels[idx],
            ColorMode::Color32 => {
                let r = u32::from(page.pixels[idx]);
                let g = u32::from(page.pixels[idx + 1]);
                let b = u32::from(page.pixels[idx + 2]);
                ((r * 77 + g * 150 + b * 29) >> 8) as u8
            }
        }
    };

    // Sample the left margin at five heights to determine page background luminance.
    let margin_x = (geometry.side / 2).clamp(0, screen.w - 1) as usize;
    let mut bg_samples = [255u8; 5];
    for (i, sample) in bg_samples.iter_mut().enumerate() {
        let sy = top + (bottom - top) * (i + 1) / 6;
        *sample = luma(margin_x, sy.min(h - 1));
    }
    bg_samples.sort_unstable();
    let bg = bg_samples[2];

    let step = t.mm(SAMPLE_STEP_MM).max(1) as usize;
    let min_h = t.mm(MIN_LINE_MM).max(3) as usize;
    let max_h = t.mm(MAX_LINE_MM).max(min_h as i32 + 1) as usize;

    let mut lines = Vec::new();
    let mut band_start: Option<usize> = None;
    let mut sum_wy: u64 = 0;
    let mut sum_w: u64 = 0;
    let mut band_min_x: usize = usize::MAX;
    let mut band_max_x: usize = 0;

    let finish_band =
        |start: usize, end: usize, wy: u64, sw: u64, min_x: usize, max_x: usize, out: &mut Vec<DetectedLine>| {
            let height = end - start + 1;
            if height >= min_h && height <= max_h && sw > 0 && min_x <= max_x {
                out.push(DetectedLine { y: ((wy + sw / 2) / sw) as i32, x_min: min_x as i32, x_max: max_x as i32 });
            }
        };

    for y in top..bottom {
        let mut row_w: u64 = 0;
        let mut hits: u32 = 0;
        let mut row_min_x: usize = usize::MAX;
        let mut row_max_x: usize = 0;
        let mut x = x0;
        while x < x1 {
            let d = bg.abs_diff(luma(x, y));
            if d > INK_DELTA {
                row_w += u64::from(d);
                hits += 1;
                row_min_x = row_min_x.min(x);
                row_max_x = row_max_x.max(x);
            }
            x += step;
        }
        // Require at least two sampled ink hits so stray 1 px specks don't bridge lines.
        if hits >= 2 {
            if band_start.is_none() {
                band_start = Some(y);
                sum_wy = 0;
                sum_w = 0;
                band_min_x = usize::MAX;
                band_max_x = 0;
            }
            sum_wy += row_w * (y as u64);
            sum_w += row_w;
            band_min_x = band_min_x.min(row_min_x);
            band_max_x = band_max_x.max(row_max_x);
        } else if let Some(start) = band_start.take() {
            finish_band(start, y - 1, sum_wy, sum_w, band_min_x, band_max_x, &mut lines);
        }
    }
    if let Some(start) = band_start.take() {
        finish_band(start, bottom - 1, sum_wy, sum_w, band_min_x, band_max_x, &mut lines);
    }
    lines
}

fn line_sample_xs(line: DetectedLine) -> Vec<i32> {
    let span = (line.x_max - line.x_min).max(0);
    let candidates = [line.x_min + span / 8, line.x_min + span / 2, line.x_max - span / 8];
    let mut out = Vec::with_capacity(3);
    for x in candidates {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

fn snap_to_nearest_line(raw_y: i32, lines: &[DetectedLine], max_snap: i32) -> Option<DetectedLine> {
    let best = match lines.binary_search_by_key(&raw_y, |l| l.y) {
        Ok(i) => Some(lines[i]),
        Err(i) => {
            let before = i.checked_sub(1).map(|j| lines[j]);
            let after = lines.get(i).copied();
            match (before, after) {
                (Some(a), Some(b)) => Some(if (raw_y - a.y).abs() <= (b.y - raw_y).abs() { a } else { b }),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            }
        }
    };
    best.filter(|line| (line.y - raw_y).abs() <= max_snap)
}

pub(super) fn dot_radius(t: &Theme) -> i32 {
    t.mm(DOT_RADIUS_MM).max(3)
}

pub(super) fn margin_side(p: Point, screen: Rect, geometry: &PageGeometry) -> Option<MarginSide> {
    let bottom = screen.h - geometry.bottom;
    if p.y < geometry.top || p.y > bottom || geometry.side <= 0 {
        return None;
    }
    if p.x < geometry.side {
        Some(MarginSide::Left)
    } else if p.x >= screen.w - geometry.side {
        Some(MarginSide::Right)
    } else {
        None
    }
}

fn margin_strip(side: MarginSide, screen: Rect, geometry: &PageGeometry) -> Rect {
    let h = (screen.h - geometry.top - geometry.bottom).max(0);
    let x = match side {
        MarginSide::Left => 0,
        MarginSide::Right => (screen.w - geometry.side).max(0),
    };
    Rect::new(x, geometry.top, geometry.side.max(0), h)
}

pub(super) fn y_to_bp(y: i32, screen: Rect, geometry: &PageGeometry) -> u16 {
    let top = geometry.top;
    let height = (screen.h - geometry.bottom - top).max(1);
    let clamped = (y - top).clamp(0, height);
    ((clamped as f32 / height as f32) * 10_000.0).round() as u16
}

pub(super) fn dot_center(mark: &ReadingMark, screen: Rect, geometry: &PageGeometry, t: &Theme) -> Point {
    let radius = dot_radius(t);
    let offset = (geometry.side / 2).min(t.mm(DOT_TEXT_GAP_MM));
    let x = match mark.side {
        MarginSide::Left => (geometry.side - offset).max(radius + 2),
        MarginSide::Right => (screen.w - geometry.side + offset).min(screen.w - radius - 2),
    };
    let top = geometry.top;
    let bottom = screen.h - geometry.bottom;
    let height = (bottom - top).max(1);
    let raw_y = top + ((mark.y_bp.min(10_000) as f32 / 10_000.0) * height as f32).round() as i32;
    let max_y = (bottom - radius).max(top + radius);
    let y = raw_y.clamp(top + radius, max_y);
    Point::new(x, y)
}

impl Reader {
    /// Restores the book's saved temporary reading mark on open.
    pub fn reading_mark(&mut self, mark: Option<ReadingMark>) {
        self.reading_mark.mark = mark;
        self.reading_mark.resolved = None;
        self.reading_mark.cancel_pending();
    }

    pub(super) fn clear_reading_mark(&mut self) {
        self.reading_mark.clear(&self.persistence);
    }

    pub(super) fn reading_mark_touch(&mut self, g: &Gesture, cx: &mut EventCx) -> bool {
        if !self.reading_mark.active() {
            return false;
        }
        let geometry = self.page_geometry(cx.theme.dpi);
        let page = self.shown.as_deref().filter(|p| p.dark == self.dark);
        let is_pdf = self.pdf.is_some();
        self.reading_mark.handle_active_touch(
            g,
            self.screen,
            &geometry,
            page,
            is_pdf,
            &self.persistence,
            &self.worker,
            cx,
            self.columns,
            self.font_px(),
        )
    }

    pub(super) fn margin_long_press(&mut self, p: Point, cx: &mut EventCx) -> bool {
        if self.layout.busy() {
            return false;
        }
        let Some(page) = self.shown.as_deref().filter(|p| p.dark == self.dark) else {
            return false;
        };
        let geometry = self.page_geometry(cx.theme.dpi);
        self.reading_mark.long_press(
            p,
            self.screen,
            &geometry,
            page,
            &self.persistence,
            cx,
            self.columns,
            self.font_px(),
        )
    }

    pub(super) fn relocate_reading_mark(&mut self, page: &Page) {
        if self.pdf.is_some() || !self.settings.reading_mark || self.trying_text() || self.layout.running() {
            return;
        }
        self.reading_mark.maybe_relocate(page, &self.worker);
    }

    pub(super) fn reading_mark_selection(
        &mut self,
        request: SelectionRequest,
        result: Result<Option<Selection>, String>,
        cx: &mut EventCx,
    ) {
        let geometry = self.page_geometry(cx.theme.dpi);
        let page = self.shown.as_deref();
        self.reading_mark.receive_selection(
            request,
            result,
            page,
            self.screen,
            &geometry,
            &self.persistence,
            &self.worker,
            cx,
            self.columns,
            self.font_px(),
        );
    }
}
