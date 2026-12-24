//! Panels on a comic page, found on the device by cutting the page at its
//! gutters (see `Pdf::panels` in `pdf.rs`, which renders the page small and
//! gray, and [`panels`] here, which reads the picture).
//!
//! A page is split by recursive XY-cut: a gutter is a run of rows or
//! columns, at least [`MIN_GUTTER`] of the page (of a spread half inside
//! a spread), with under [`SPECK`] of their pixels ink (different from
//! the page's border colour by more than [`INK_DELTA`]). A side-by-side
//! spread is first cut down its middle gutter, so each printed page
//! reads whole. Each box is then trimmed to its ink and padded a
//! little; inked slivers merge into their nearest neighbour, and more
//! than [`MAX_PANELS`] merge down, within bands else within a column,
//! never dropping art. A page that cuts into more than [`MAX_PIECES`] pieces,
//! ends with one box, whose boxes hold under half the page's ink, or
//! whose median box is sparse and thin (text, not panels), has no panels.
//!
//! The order comes from the cuts: bands top to bottom, panels left to
//! right within a band, a spread's left page first (right to left and the
//! right page first when `rtl`). Boxes are [`CropBox`] fractions of the
//! page, independent of the screen and the crop.

use super::CropBox;

/// A pixel is ink when it differs from the background by more than this,
/// which allows for JPEG noise and halftone.
const INK_DELTA: i16 = 48;
/// A row or column is empty when under this share of its pixels is ink, so
/// specks and thin rules don't hold a gutter open.
const SPECK: f32 = 0.005;
/// A gutter is at least this share of the width or height being cut
/// (a spread half's inside a spread).
const MIN_GUTTER: f32 = 0.01;
/// Cutting stops after this many rounds.
const MAX_DEPTH: u32 = 6;
/// A box holding under this share of the page's ink is a sliver and
/// merges into its nearest neighbour.
const MIN_PANEL: f32 = 0.005;
/// Panels merge down to at most this many.
const MAX_PANELS: usize = 16;
/// A page cut into more pieces than this has no panels.
const MAX_PIECES: usize = 4 * MAX_PANELS;
/// Trimmed boxes grow by this share of the page on each side.
const PANEL_PAD: f32 = 0.01;
/// A spread's middle gutter lies within this share of the page's centre.
const SPREAD_CENTRE: f32 = 0.15;
/// The boxes must hold at least this share of the page's ink.
const MIN_COVERAGE: f64 = 0.5;
/// A page whose median box holds under this share of its pixels ink and
/// whose median box is thinner than this share of the page is text
/// (a contents page cut into letter strips), not panels.
const TEXT_DENSITY: f32 = 0.28;
const TEXT_THIN: f32 = 0.12;

/// The panels of a `w` × `h` gray page: boxes as fractions of the page, in
/// reading order (right to left within a band when `rtl`). Empty when the
/// page has no panels: one splash, borderless art, text, or too little ink
/// for the boxes to hold.
pub(super) fn panels(px: &[u8], w: usize, h: usize, rtl: bool) -> Vec<CropBox> {
    if w == 0 || h == 0 || px.len() < w * h {
        return Vec::new();
    }
    let background = background(px, w, h);
    let ink: Vec<bool> = px[..w * h].iter().map(|&v| (v as i16 - background as i16).abs() > INK_DELTA).collect();
    let total: usize = ink.iter().filter(|&&i| i).count();
    if total == 0 {
        return Vec::new();
    }
    let region = Region { x0: 0, x1: w, y0: 0, y1: h, span_w: w, span_h: h, axis: Axis::Row };
    let region = trimmed(&ink, w, region);
    let mut boxes = Vec::new();
    // A spread: cut at the full-height gutter near the centre first, so
    // each printed page is read whole, then cut each side.
    // The widest such gutter wins, the first on a tie; a wider gutter
    // inside one printed page doesn't hide the spine.
    let halves = if w > h {
        gutters(&ink, w, h, Region { axis: Axis::Column, ..region })
            .into_iter()
            .filter(|&(s, l)| ((s + l / 2) as f32 - w as f32 / 2.0).abs() < w as f32 * SPREAD_CENTRE)
            .rev()
            .max_by_key(|&(_, l)| l)
    } else {
        None
    };
    match halves {
        Some((s, len)) => {
            // Each half is cut against its own width: the half-width
            // gutter share is what a gutter inside one printed page
            // must clear, not the whole spread's.
            let left = trimmed(&ink, w, Region { x1: s, span_w: s, axis: Axis::Row, ..region });
            let right = trimmed(&ink, w, Region { x0: s + len, span_w: w - s - len, axis: Axis::Row, ..region });
            let (first, second) = if rtl { (right, left) } else { (left, right) };
            cut(&ink, w, h, first, MAX_DEPTH, rtl, &mut boxes);
            cut(&ink, w, h, second, MAX_DEPTH, rtl, &mut boxes);
        }
        None => cut(&ink, w, h, region, MAX_DEPTH, rtl, &mut boxes),
    }
    // A page cut into this many pieces (text, a pattern) is no panel
    // layout; it also bounds the clean-up's cost.
    if boxes.len() <= 1 || boxes.len() > MAX_PIECES {
        return Vec::new();
    }
    merge_slivers(&ink, w, h, &mut boxes);
    while boxes.len() > MAX_PANELS {
        // Merge neighbours in their band first; a stack of single-column
        // panels (no two side by side) merges down its column instead,
        // so a long strip still reads in panels.
        let Some(pair) = mergeable(&boxes, same_band).or_else(|| mergeable(&boxes, same_column)) else {
            return Vec::new();
        };
        merge_pair(&mut boxes, pair);
    }
    if boxes.len() <= 1 {
        return Vec::new();
    }
    let covered: usize = boxes.iter().map(|b| ink_in(&ink, w, h, *b)).sum();
    if (covered as f64 / total as f64) < MIN_COVERAGE {
        return Vec::new();
    }
    if text_like(&ink, w, h, &boxes) {
        return Vec::new();
    }
    // Reading order comes from the cut tree: bands top to bottom, panels
    // left to right within a band (right to left when `rtl`), a spread's
    // left page first (its right page when `rtl`).
    boxes
}

/// The median of the page's border pixels: white and black gutters both
/// work.
fn background(px: &[u8], w: usize, h: usize) -> u8 {
    let mut border: Vec<u8> = px[..w].to_vec();
    border.extend_from_slice(&px[(h - 1) * w..h * w]);
    for y in 0..h {
        border.push(px[y * w]);
        border.push(px[y * w + w - 1]);
    }
    border.sort_unstable();
    border[border.len() / 2]
}

fn frac(v: f32, len: usize) -> usize {
    (v * len as f32).floor().clamp(0.0, len as f32) as usize
}

impl CropBox {
    fn area(self) -> f32 {
        (self.right - self.left) * (self.bottom - self.top)
    }
    fn width(self) -> f32 {
        self.right - self.left
    }
    fn height(self) -> f32 {
        self.bottom - self.top
    }
}

/// The ink in a page-fraction box.
fn ink_in(ink: &[bool], w: usize, h: usize, b: CropBox) -> usize {
    let (x0, x1) = (frac(b.left, w), frac(b.right, w));
    let (y0, y1) = (frac(b.top, h), frac(b.bottom, h));
    (y0..y1).map(|y| ink[y * w + x0..y * w + x1].iter().filter(|&&i| i).count()).sum()
}

/// A box in pixel coordinates.
#[derive(Clone, Copy, Debug)]
struct Region {
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    /// The axis the next cut runs along: `Row` splits by a horizontal
    /// gutter into bands, `Column` by a vertical one within a band.
    axis: Axis,
    /// The width and height [`MIN_GUTTER`] is measured against: the
    /// page's, or a spread half's inside a spread. A cut piece keeps
    /// its region's, since a band's panels are cut against that width.
    span_w: usize,
    span_h: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Axis {
    Row,
    Column,
}

/// Whether a line with `ink` ink pixels in a span of `len` counts as
/// empty: under [`SPECK`] of it, so specks don't hold a gutter open.
fn empty(ink: usize, len: usize) -> bool {
    (ink as f32) < (len as f32 * SPECK).max(1.0)
}

/// Whether the boxes read as text (a contents page in letter strips):
/// the median box holds under [`TEXT_DENSITY`] of its pixels ink and
/// the median box is thinner than [`TEXT_THIN`] of the page. Both must
/// hold, so a page of thin but dense panels (a strip) still reads.
fn text_like(ink: &[bool], w: usize, h: usize, boxes: &[CropBox]) -> bool {
    let mut density: Vec<f32> = boxes
        .iter()
        .map(|b| {
            let area = ((b.right - b.left) * w as f32).max(1.0) * ((b.bottom - b.top) * h as f32).max(1.0);
            ink_in(ink, w, h, *b) as f32 / area
        })
        .collect();
    let mut thin: Vec<f32> = boxes.iter().map(|b| b.width().min(b.height())).collect();
    density.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    thin.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = boxes.len();
    density[n / 2] < TEXT_DENSITY && thin[n / 2] < TEXT_THIN
}

/// The first and last ink-bearing lines of `[lo, hi)` along `axis`
/// (`true`: columns within rows `l0..l1`; `false`: rows within columns
/// `l0..l1`), or the ends when the span holds no ink.
fn span(ink: &[bool], w: usize, lo: usize, hi: usize, l0: usize, l1: usize, columns: bool) -> (usize, usize) {
    let count = |i: usize| match columns {
        true => (l0..l1).map(|y| ink[y * w + i] as usize).sum::<usize>(),
        false => ink[i * w + l0..i * w + l1].iter().filter(|&&v| v).count(),
    };
    let len = l1 - l0;
    let first = (lo..hi).find(|&i| !empty(count(i), len)).unwrap_or(lo);
    let last = (lo..hi).rev().find(|&i| !empty(count(i), len)).unwrap_or(hi.saturating_sub(1));
    (first, (last + 1).min(hi))
}

/// `region` trimmed to its ink on both axes.
fn trimmed(ink: &[bool], w: usize, region: Region) -> Region {
    let (x0, x1) = span(ink, w, region.x0, region.x1, region.y0, region.y1, true);
    let (y0, y1) = span(ink, w, region.y0, region.y1, x0, x1, false);
    Region { x0, x1, y0, y1, span_w: region.span_w, span_h: region.span_h, axis: region.axis }
}

/// The empty runs in `region` along its axis, each at least
/// [`MIN_GUTTER`] of the region's span: start and length, in order.
fn gutters(ink: &[bool], w: usize, _h: usize, region: Region) -> Vec<(usize, usize)> {
    let (lo, hi, span_len, min_len) = match region.axis {
        Axis::Row => (region.y0, region.y1, region.x1 - region.x0, (region.span_h as f32 * MIN_GUTTER) as usize),
        Axis::Column => (region.x0, region.x1, region.y1 - region.y0, (region.span_w as f32 * MIN_GUTTER) as usize),
    };
    if span_len == 0 {
        return Vec::new();
    }
    let threshold = (span_len as f32 * SPECK).max(1.0);
    let ink_at = |i: usize| match region.axis {
        Axis::Row => ink[i * w + region.x0..i * w + region.x1].iter().filter(|&&v| v).count(),
        Axis::Column => (region.y0..region.y1).map(|y| ink[y * w + i] as usize).sum(),
    };
    let mut found = Vec::new();
    let mut start: Option<usize> = None;
    for i in lo..=hi {
        let gutter = i < hi && (ink_at(i) as f32) < threshold;
        match (gutter, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= min_len.max(1) {
                    found.push((s, i - s));
                }
                start = None;
            }
            _ => {}
        }
    }
    found
}

/// The tight box of `region`'s ink, padded by [`PANEL_PAD`] of the page
/// on each side. A region whose ink is only specks keeps its own box.
fn leaf(ink: &[bool], w: usize, h: usize, region: Region) -> CropBox {
    let (x0, x1) = span(ink, w, region.x0, region.x1, region.y0, region.y1, true);
    let (y0, y1) = span(ink, w, region.y0, region.y1, x0, x1, false);
    let pad_x = (w as f32 * PANEL_PAD).ceil() as usize;
    let pad_y = (h as f32 * PANEL_PAD).ceil() as usize;
    CropBox {
        left: x0.saturating_sub(pad_x) as f32 / w as f32,
        top: y0.saturating_sub(pad_y) as f32 / h as f32,
        right: (x1 + pad_x).min(w) as f32 / w as f32,
        bottom: (y1 + pad_y).min(h) as f32 / h as f32,
    }
}

impl Axis {
    fn other(self) -> Axis {
        match self {
            Axis::Row => Axis::Column,
            Axis::Column => Axis::Row,
        }
    }
}

/// Cuts `region` (trimmed to its ink) at every gutter along its axis
/// (into bands, or panels within a band), or along the other axis when
/// this one has none (a tall panel beside a stack), then cuts each piece
/// the other way, to `depth` rounds. Pieces come in reading order, a
/// band's right to left when `rtl`; a region with no gutter left is one
/// panel.
fn cut(ink: &[bool], w: usize, h: usize, mut region: Region, depth: u32, rtl: bool, out: &mut Vec<CropBox>) {
    let mut found = Vec::new();
    if depth > 0 {
        found = gutters(ink, w, h, region);
        if found.is_empty() {
            region.axis = region.axis.other();
            found = gutters(ink, w, h, region);
        }
    }
    if found.is_empty() {
        out.push(leaf(ink, w, h, region));
        return;
    }
    let (axis, next) = (region.axis, region.axis.other());
    let end = if axis == Axis::Row { region.y1 } else { region.x1 };
    let mut pieces = Vec::new();
    let mut from = if axis == Axis::Row { region.y0 } else { region.x0 };
    for (s, len) in found.into_iter().chain([(end, 0)]) {
        if s > from {
            pieces.push(match axis {
                Axis::Row => Region { y0: from, y1: s, axis: next, ..region },
                Axis::Column => Region { x0: from, x1: s, axis: next, ..region },
            });
        }
        from = s + len;
    }
    if rtl && axis == Axis::Column {
        pieces.reverse();
    }
    for piece in pieces {
        cut(ink, w, h, trimmed(ink, w, piece), depth - 1, rtl, out);
    }
}

/// Whether two boxes stand in one band: their vertical spans overlap by
/// more than half the shorter.
fn same_band(a: &CropBox, b: &CropBox) -> bool {
    let overlap = a.bottom.min(b.bottom) - a.top.max(b.top);
    overlap > 0.5 * a.height().min(b.height())
}

/// Whether two boxes stack in one column: their horizontal spans overlap
/// by more than half the narrower.
fn same_column(a: &CropBox, b: &CropBox) -> bool {
    let overlap = a.right.min(b.right) - a.left.max(b.left);
    overlap > 0.5 * a.width().min(b.width())
}

/// The adjacent pair (by index) with the smallest combined area that
/// `related` accepts, or None.
fn mergeable(boxes: &[CropBox], related: fn(&CropBox, &CropBox) -> bool) -> Option<(usize, usize)> {
    boxes
        .windows(2)
        .enumerate()
        .filter(|(_, w)| related(&w[0], &w[1]))
        .min_by(|(_, a), (_, b)| {
            (a[0].area() + a[1].area()).partial_cmp(&(b[0].area() + b[1].area())).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| (i, i + 1))
}

fn merge_pair(boxes: &mut Vec<CropBox>, (a, b): (usize, usize)) {
    let merged = boxes[a].union(boxes[b]);
    boxes[a] = merged;
    boxes.remove(b);
}

/// Merges slivers (holding under [`MIN_PANEL`] of the page's ink) into
/// their nearest neighbour, in reading order.
fn merge_slivers(ink: &[bool], w: usize, h: usize, boxes: &mut Vec<CropBox>) {
    let total = ink.iter().filter(|&&i| i).count().max(1) as f32;
    let sliver = |b: &CropBox| {
        let held = ink_in(ink, w, h, *b);
        held > 0 && (held as f32) < MIN_PANEL * total
    };
    // A sliver with no neighbour stays, and doesn't stop the ones after it.
    while let Some((i, j)) =
        (0..boxes.len()).filter(|&i| sliver(&boxes[i])).find_map(|i| nearest(boxes, i).map(|j| (i, j)))
    {
        merge_pair(boxes, (i.min(j), i.max(j)));
    }
}

/// The box nearest box `i`: in its band if one is there, else in its
/// column, else whichever box is nearest regardless (a page number in
/// a corner is never its own step). None only when `i` stands alone.
fn nearest(boxes: &[CropBox], i: usize) -> Option<usize> {
    let centre = |a: &CropBox, b: &CropBox| {
        ((a.left + a.right) - (b.left + b.right)).abs() + ((a.top + a.bottom) - (b.top + b.bottom)).abs()
    };
    let mut best: Option<(usize, f32)> = None;
    for (j, b) in boxes.iter().enumerate() {
        if j == i {
            continue;
        }
        let (a, o) = (boxes[i], *b);
        let d = if same_band(&a, &o) {
            (a.left - o.left).abs() + (a.right - o.right).abs()
        } else if same_column(&a, &o) {
            (a.top - o.top).abs() + (a.bottom - o.bottom).abs()
        } else {
            // Off band and off column: still the neighbour, just the
            // farther kind.
            centre(&a, &o)
        };
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((j, d));
        }
    }
    best.map(|(j, _)| j)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ink rectangles `(x0, y0, x1, y1, ink)`.
    type Rects = Vec<(usize, usize, usize, usize, u8)>;

    /// A gray page of `bg` with ink rectangles `(x0, y0, x1, y1, ink)`
    /// painted on it.
    fn page(w: usize, h: usize, bg: u8, rects: &[(usize, usize, usize, usize, u8)]) -> Vec<u8> {
        let mut px = vec![bg; w * h];
        for &(x0, y0, x1, y1, ink) in rects {
            for y in y0..y1.min(h) {
                px[y * w + x0.min(w)..y * w + x1.min(w)].fill(ink);
            }
        }
        px
    }

    fn near(a: f32, b: f32, what: &str) {
        assert!((a - b).abs() < 0.03, "{what}: {a} vs {b}");
    }

    fn centers(boxes: &[CropBox]) -> Vec<(f32, f32)> {
        boxes.iter().map(|b| ((b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0)).collect()
    }

    /// Ink rectangles of a 3×3 grid on a 300×450 page, in reading order,
    /// and their centres as page fractions.
    fn grid_3x3() -> (Rects, Vec<(f32, f32)>) {
        let mut rects: Rects = Vec::new();
        for row in 0..3 {
            for col in 0..3 {
                rects.push((10 + col * 95, 10 + row * 145, 95 + col * 95, 145 + row * 145, 0));
            }
        }
        let centres = rects.iter().map(|&(a, b, c, d, _)| ((a + c) as f32 / 600.0, (b + d) as f32 / 900.0)).collect();
        (rects, centres)
    }

    #[test]
    fn white_and_black_gutters_give_panels_in_reading_order() {
        // A 3×3 grid on white gutters: each band whole, left to right.
        let (rects, want) = grid_3x3();
        let px = page(300, 450, 255, &rects);
        let found = panels(&px, 300, 450, false);
        assert_eq!(found.len(), 9, "{found:?}");
        let got = centers(&found);
        for (g, wn) in got.iter().zip(&want) {
            near(g.0, wn.0, "x");
            near(g.1, wn.1, "y");
        }
        // The same grid in black, inked dark gray on black gutters: the
        // border median is the black gutter, the ink differs from it.
        let px = page(300, 450, 0, &rects.iter().map(|&(a, b, c, d, _)| (a, b, c, d, 120)).collect::<Vec<_>>());
        let on_black = panels(&px, 300, 450, false);
        assert_eq!(on_black.len(), 9, "{on_black:?}");
        for (g, wn) in centers(&on_black).iter().zip(&want) {
            near(g.0, wn.0, "x");
            near(g.1, wn.1, "y");
        }
    }

    #[test]
    fn rtl_reverses_within_bands_only() {
        let (rects, centres) = grid_3x3();
        let px = page(300, 450, 255, &rects);
        let found = panels(&px, 300, 450, true);
        assert_eq!(found.len(), 9, "{found:?}");
        // Right panel first in each band; the bands stay top to bottom.
        for (g, i) in centers(&found).iter().zip([2, 1, 0, 5, 4, 3, 8, 7, 6]) {
            near(g.0, centres[i].0, "x");
            near(g.1, centres[i].1, "y");
        }
    }

    #[test]
    fn a_tall_panel_beside_a_stack_is_cut_down_first() {
        // No gutter runs across the page, so it is cut down instead.
        let rects = [(10, 10, 140, 440, 0), (160, 10, 290, 140, 0), (160, 160, 290, 290, 0), (160, 310, 290, 440, 0)];
        let px = page(300, 450, 255, &rects);
        let got = centers(&panels(&px, 300, 450, false));
        assert_eq!(got.len(), 4, "{got:?}");
        for (g, &(x0, y0, x1, y1, _)) in got.iter().zip(&rects) {
            near(g.0, (x0 + x1) as f32 / 600.0, "x");
            near(g.1, (y0 + y1) as f32 / 900.0, "y");
        }
    }

    #[test]
    fn a_spread_reads_each_page_whole_in_reading_order() {
        // Two printed pages side by side with their bands level: a 2×2 grid
        // whose middle gutter is wider than the spine, and a 1×2 stack.
        let rects = [
            (10, 20, 60, 140, 0),
            (100, 20, 190, 140, 0),
            (10, 160, 60, 280, 0),
            (100, 160, 190, 280, 0),
            (200, 20, 390, 140, 0),
            (200, 160, 390, 280, 0),
        ];
        let px = page(400, 300, 255, &rects);
        // Left page whole, then the right; the right page first in RTL.
        for (rtl, order) in [(false, [0, 1, 2, 3, 4, 5]), (true, [4, 5, 1, 0, 3, 2])] {
            let got = centers(&panels(&px, 400, 300, rtl));
            assert_eq!(got.len(), 6, "rtl {rtl}: {got:?}");
            for (g, i) in got.iter().zip(order) {
                let (x0, y0, x1, y1, _) = rects[i];
                near(g.0, (x0 + x1) as f32 / 800.0, "x");
                near(g.1, (y0 + y1) as f32 / 600.0, "y");
            }
        }
    }

    #[test]
    fn noise_specks_and_thin_rules_do_not_split_a_panel() {
        // Two panels with a white gutter between them, JPEG-like noise
        // (values within INK_DELTA of the background) sprinkled in the
        // gutter, one-pixel specks, and a 2px rule inside the top panel.
        let (w, h) = (300usize, 240usize);
        let mut px = page(w, h, 255, &[(20, 20, 130, 100, 0), (20, 140, 130, 220, 0)]);
        let mut seed = 7u32;
        for y in 104..136 {
            for x in 0..w {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                px[y * w + x] = 255 - (seed % 41) as u8;
            }
        }
        for &(x, y) in &[(50, 118), (200, 118), (290, 110)] {
            px[y * w + x] = 0;
        }
        for x in 20..130 {
            px[60 * w + x] = 0;
        }
        let found = panels(&px, w, h, false);
        assert_eq!(found.len(), 2, "{found:?}");
        near(found[0].top, 20.0 / 240.0 - PANEL_PAD, "top of first");
        near(found[1].bottom, 220.0 / 240.0 + PANEL_PAD, "bottom of second");
    }

    #[test]
    fn inked_slivers_merge_into_their_nearest_box() {
        // A tiny inked panel in the top band merges into its neighbour.
        // The corner mark shares no band or column with anything, so it
        // merges into its nearest box: it must not end up a zoomed step
        // of its own.
        let rects = [(285, 2, 289, 5, 0), (20, 20, 180, 100, 0), (200, 24, 202, 28, 0), (20, 180, 180, 280, 0)];
        let px = page(300, 300, 255, &rects);
        let found = panels(&px, 300, 300, false);
        assert_eq!(found.len(), 2, "{found:?}");
        // The merged top panel spans the corner mark and the tiny panel
        // (plus padding); nothing of the top band stands alone.
        near(found[0].left, 20.0 / 300.0 - PANEL_PAD, "left");
        near(found[0].right, 289.0 / 300.0 + PANEL_PAD, "right");
        near(found[0].top, 2.0 / 300.0 - PANEL_PAD, "top");
        near(found[1].top, 180.0 / 300.0 - PANEL_PAD, "second top");
        // Every inked rect still sits inside some panel: nothing dropped.
        for &(x0, y0, x1, y1, _) in &rects {
            let (cx, cy) = ((x0 + x1) as f32 / 600.0, (y0 + y1) as f32 / 600.0);
            assert!(
                found.iter().any(|b| b.left <= cx && cx <= b.right && b.top <= cy && cy <= b.bottom),
                "rect centre ({cx}, {cy}) uncovered"
            );
        }
    }

    #[test]
    fn more_than_sixteen_panels_merge_without_losing_ink() {
        // A 5×5 grid: 25 panels.
        let mut rects: Rects = Vec::new();
        for row in 0..5 {
            for col in 0..5 {
                rects.push((20 + col * 60, 20 + row * 80, 60 + col * 60, 60 + row * 80, 0));
            }
        }
        let (w, h) = (340usize, 440usize);
        let px = page(w, h, 255, &rects);
        let found = panels(&px, w, h, false);
        assert!(found.len() <= MAX_PANELS && found.len() > 1, "{} panels: {found:?}", found.len());
        // Every inked rect still sits inside some panel (union of the
        // merged boxes covers the ink: coverage check inside `panels`
        // already guarantees half; here check all rects are covered).
        for &(x0, y0, x1, y1, _) in &rects {
            let (cx, cy) = ((x0 + x1) as f32 / 2.0 / w as f32, (y0 + y1) as f32 / 2.0 / h as f32);
            assert!(
                found.iter().any(|b| b.left <= cx && cx <= b.right && b.top <= cy && cy <= b.bottom),
                "rect centre ({cx}, {cy}) uncovered"
            );
        }
    }

    #[test]
    fn one_box_low_coverage_or_no_ink_means_no_panels() {
        // One splash panel.
        let px = page(300, 300, 255, &[(20, 20, 280, 280, 0)]);
        assert!(panels(&px, 300, 300, false).is_empty());
        // A blank page.
        let px = page(300, 300, 255, &[]);
        assert!(panels(&px, 300, 300, false).is_empty());
        // More pieces than MAX_PIECES (a 9×9 grid): no panel layout.
        let mut rects = Vec::new();
        for row in 0..9 {
            for col in 0..9 {
                rects.push((5 + col * 33, 5 + row * 50, 25 + col * 33, 40 + row * 50, 0));
            }
        }
        assert!(panels(&page(300, 450, 255, &rects), 300, 450, false).is_empty());
        // One big panel plus a speck: the speck is a sliver, not a panel,
        // and is merged away leaving one box.
        let mut px = page(300, 300, 255, &[(20, 20, 280, 280, 0)]);
        px[290 * 300 + 290] = 0;
        assert!(panels(&px, 300, 300, false).is_empty());
        // Too little ink: a thin frame around the page (ink only at the
        // border) splits nothing and holds nothing.
        let mut px = vec![255u8; 300 * 300];
        for x in 0..300 {
            px[x] = 0;
            px[299 * 300 + x] = 0;
        }
        for y in 0..300 {
            px[y * 300] = 0;
            px[y * 300 + 299] = 0;
        }
        assert!(panels(&px, 300, 300, false).is_empty());
    }

    #[test]
    fn a_long_column_of_panels_still_merges_down_to_the_cap() {
        // 20 stacked panels on a tall page: no two share a band, so the
        // same-band merge finds nothing; neighbours merge down the
        // column instead and the strip still reads in panels.
        let (w, h) = (300usize, 660usize);
        let mut rects: Rects = Vec::new();
        for i in 0..20 {
            rects.push((20, 5 + i * 32, 280, 28 + i * 32, 0));
        }
        let px = page(w, h, 255, &rects);
        let found = panels(&px, w, h, false);
        assert!(found.len() <= MAX_PANELS && found.len() > 1, "{} panels: {found:?}", found.len());
        for &(x0, y0, x1, y1, _) in &rects {
            let (cx, cy) = ((x0 + x1) as f32 / 600.0, (y0 + y1) as f32 / 1320.0);
            assert!(
                found.iter().any(|b| b.left <= cx && cx <= b.right && b.top <= cy && cy <= b.bottom),
                "rect centre ({cx}, {cy}) uncovered"
            );
        }
    }

    #[test]
    fn a_speckled_page_whose_boxes_hold_too_little_ink_has_no_panels() {
        // Two small panels on a 300×600 page, with a speck on nearly
        // every other row, at the page edges. Each speck row is empty
        // (under SPECK of its pixels), so the specks sit in the gutters
        // the cut removes and no box covers them: the boxes hold well
        // under half the page's ink, so there are no panels. Without
        // the coverage check the two solid panels would pass on their
        // own. (No blank-box case exists to test: every cut piece
        // holds a non-empty line, so its box always holds ink.)
        let (w, h) = (300usize, 600usize);
        let mut px = page(w, h, 255, &[(100, 100, 110, 110, 0), (100, 300, 110, 310, 0)]);
        let mut edge = 0usize;
        for y in 0..h {
            if !(100..110).contains(&y) && !(300..310).contains(&y) {
                px[y * w + edge] = 0;
                edge = if edge == 0 { w - 1 } else { 0 };
            }
        }
        assert!(panels(&px, w, h, false).is_empty(), "{:?}", panels(&px, w, h, false));
    }

    #[test]
    fn a_text_page_has_no_panels() {
        // A contents page: lines of words with page numbers. It cuts
        // into letter strips, but the strips hold little ink and are
        // thin, so the page has no panels and falls back whole.
        let (w, h) = (300usize, 450usize);
        let mut px = vec![255u8; w * h];
        let mut seed = 13u32;
        for line in 0..12usize {
            let y0 = 30 + line * 34;
            // words as short letter-like dashes with gaps between them
            let mut x = 30usize;
            while x < 250 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let letter_w = 4 + (seed % 7) as usize;
                for y in y0..y0 + 12 {
                    for xx in x..(x + letter_w).min(w - 8) {
                        px[y * w + xx] = 0;
                    }
                }
                x += letter_w + 2 + (seed % 5) as usize;
            }
            // a page number at the right edge
            for y in y0..y0 + 12 {
                for x in 262..274 {
                    px[y * w + x] = 0;
                }
            }
        }
        assert!(panels(&px, w, h, false).is_empty(), "{:?}", panels(&px, w, h, false));
    }

    #[test]
    fn a_spread_splits_on_gutters_of_its_own_pages() {
        // A spread whose inner gutters are ~1.2% of the whole render
        // but ~2.4% of each printed page: they clear the gutter share
        // only measured against the half being cut.
        let rects = [
            (10, 20, 55, 140, 0),
            (58, 20, 110, 140, 0),
            (10, 160, 55, 280, 0),
            (58, 160, 110, 280, 0),
            (210, 20, 255, 140, 0),
            (258, 20, 310, 140, 0),
            (210, 160, 255, 280, 0),
            (258, 160, 310, 280, 0),
        ];
        let px = page(400, 300, 255, &rects);
        let got = centers(&panels(&px, 400, 300, false));
        assert_eq!(got.len(), 8, "{got:?}");
        for (g, &(x0, y0, x1, y1, _)) in got.iter().zip(&rects) {
            near(g.0, (x0 + x1) as f32 / 800.0, "x");
            near(g.1, (y0 + y1) as f32 / 600.0, "y");
        }
    }
}
