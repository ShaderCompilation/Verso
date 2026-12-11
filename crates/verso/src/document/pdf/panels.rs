//! Panels on a comic page, found on the device by cutting the page at its
//! gutters (see `Pdf::panels` in `pdf.rs`, which renders the page small and
//! gray, and [`panels`] here, which reads the picture).
//!
//! A page is split by recursive XY-cut: a gutter is a run of rows or
//! columns, at least [`MIN_GUTTER`] of the page, with under [`SPECK`] of
//! their pixels ink (different from the page's border colour by more than
//! [`INK_DELTA`]). A side-by-side spread is first cut down its middle
//! gutter, so each printed page reads whole. Each box is then trimmed to
//! its ink and padded a little; inked slivers merge into a neighbour,
//! blank boxes drop, and more than [`MAX_PANELS`] merge down, never
//! dropping art. A page that ends with one box, or whose boxes hold under
//! half the page's ink, has no panels.
//!
//! The order is reading order: bands top to bottom, panels left to right
//! (right to left within a band when `rtl`). Boxes are [`CropBox`]
//! fractions of the page, independent of the screen and the crop.

use super::CropBox;

/// A pixel is ink when it differs from the background by more than this,
/// which allows for JPEG noise and halftone.
const INK_DELTA: i16 = 48;
/// A row or column is empty when under this share of its pixels is ink, so
/// specks and thin rules don't hold a gutter open.
const SPECK: f32 = 0.005;
/// A gutter is at least this share of the page's width or height.
const MIN_GUTTER: f32 = 0.01;
/// Cutting stops after this many rounds.
const MAX_DEPTH: u32 = 6;
/// A box holding under this share of the page's ink is a sliver and
/// merges into its neighbour in the same band; so is a box narrower than
/// this share of the page's width or shorter than this share of its
/// height.
const MIN_PANEL: f32 = 0.005;
/// Panels merge down to at most this many.
const MAX_PANELS: usize = 16;
/// Trimmed boxes grow by this share of the page on each side.
const PANEL_PAD: f32 = 0.01;
/// A spread's middle gutter lies within this share of the page's centre.
const SPREAD_CENTRE: f32 = 0.15;
/// The boxes must hold at least this share of the page's ink.
const MIN_COVERAGE: f64 = 0.5;

/// The panels of a `w` × `h` gray page: boxes as fractions of the page, in
/// reading order (right to left within a band when `rtl`). Empty when the
/// page has no panels: one splash, borderless art, or too little ink for
/// the boxes to hold.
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
    let region = Region { x0: 0, x1: w, y0: 0, y1: h, axis: Axis::Row };
    let region = trimmed(&ink, w, region);
    let mut boxes = Vec::new();
    // A spread: cut at the full-height gutter near the centre first, so
    // each printed page is read whole, then cut each side.
    let halves = if w > h {
        widest_gutter(&ink, w, h, Region { axis: Axis::Column, ..region }).filter(|&(s, l)| {
            let c = s + l / 2;
            (c as f32 - w as f32 / 2.0).abs() < w as f32 * SPREAD_CENTRE
        })
    } else {
        None
    };
    match halves {
        Some((s, len)) => {
            let left = trimmed(&ink, w, Region { x1: s, axis: Axis::Row, ..region });
            let right = trimmed(&ink, w, Region { x0: s + len, axis: Axis::Row, ..region });
            cut(&ink, w, h, left, MAX_DEPTH, &mut boxes);
            cut(&ink, w, h, right, MAX_DEPTH, &mut boxes);
        }
        None => cut(&ink, w, h, region, MAX_DEPTH, &mut boxes),
    }
    if boxes.len() <= 1 {
        return Vec::new();
    }
    merge_slivers(&ink, w, h, &mut boxes);
    drop_blank(&ink, w, h, &mut boxes);
    while boxes.len() > MAX_PANELS {
        let Some(pair) = mergeable(&boxes, same_band) else { return Vec::new() };
        merge_pair(&mut boxes, pair);
    }
    if boxes.len() <= 1 {
        return Vec::new();
    }
    let covered: usize = boxes.iter().map(|b| ink_in(&ink, w, h, *b)).sum();
    if (covered as f64 / total as f64) < MIN_COVERAGE {
        return Vec::new();
    }
    // Reading order comes from the cut tree: bands top to bottom, panels
    // left to right within a band, a spread's left page first.
    if rtl {
        reorder_rtl(&mut boxes);
    }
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
    Region { x0, x1, y0, y1, axis: region.axis }
}

/// The widest empty run in `region` along its axis, at least
/// [`MIN_GUTTER`] of the page: start and length, or None. The widest
/// wins, the first on a tie (so a spread's middle gutter, usually the
/// widest, wins).
fn widest_gutter(ink: &[bool], w: usize, h: usize, region: Region) -> Option<(usize, usize)> {
    let (lo, hi, span_len, min_len) = match region.axis {
        Axis::Row => (region.y0, region.y1, region.x1 - region.x0, (h as f32 * MIN_GUTTER) as usize),
        Axis::Column => (region.x0, region.x1, region.y1 - region.y0, (w as f32 * MIN_GUTTER) as usize),
    };
    if span_len == 0 {
        return None;
    }
    let threshold = (span_len as f32 * SPECK).max(1.0);
    let ink_at = |i: usize| match region.axis {
        Axis::Row => ink[i * w + region.x0..i * w + region.x1].iter().filter(|&&v| v).count(),
        Axis::Column => (region.y0..region.y1).map(|y| ink[y * w + i] as usize).sum(),
    };
    let mut best: Option<(usize, usize)> = None;
    let mut start: Option<usize> = None;
    for i in lo..hi {
        let gutter = (ink_at(i) as f32) < threshold;
        match (gutter, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= min_len.max(1) && best.is_none_or(|(_, l)| i - s > l) {
                    best = Some((s, i - s));
                }
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start
        && hi - s >= min_len.max(1)
        && best.is_none_or(|(_, l)| hi - s > l)
    {
        best = Some((s, hi - s));
    }
    best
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

/// Cuts `region` (trimmed to its ink) at its widest gutter across
/// `axis`, alternating axes, to `depth` rounds; a region with no gutter
/// left is one panel.
fn cut(ink: &[bool], w: usize, h: usize, region: Region, depth: u32, out: &mut Vec<CropBox>) {
    let found = if depth == 0 { None } else { widest_gutter(ink, w, h, region) };
    let Some((start, len)) = found else {
        out.push(leaf(ink, w, h, region));
        return;
    };
    let other = match region.axis {
        Axis::Row => Axis::Column,
        Axis::Column => Axis::Row,
    };
    let (a, b) = match region.axis {
        Axis::Row => (Region { y1: start, axis: other, ..region }, Region { y0: start + len, axis: other, ..region }),
        Axis::Column => {
            (Region { x1: start, axis: other, ..region }, Region { x0: start + len, axis: other, ..region })
        }
    };
    cut(ink, w, h, trimmed(ink, w, a), depth - 1, out);
    cut(ink, w, h, trimmed(ink, w, b), depth - 1, out);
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

/// Merges slivers (holding under [`MIN_PANEL`] of the page's ink, or
/// narrower or shorter than it) into the nearest neighbour in the same
/// band, else in the same column, leftmost first.
fn merge_slivers(ink: &[bool], w: usize, h: usize, boxes: &mut Vec<CropBox>) {
    let total = ink.iter().filter(|&&i| i).count().max(1) as f32;
    loop {
        let sliver = boxes.iter().position(|b| {
            (ink_in(ink, w, h, *b) > 0 && (ink_in(ink, w, h, *b) as f32) < MIN_PANEL * total)
                || b.width() < MIN_PANEL
                || b.height() < MIN_PANEL
        });
        let Some(i) = sliver else { break };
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
                continue;
            };
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((j, d));
            }
        }
        match best {
            Some((j, _)) => merge_pair(boxes, (i.min(j), i.max(j))),
            None => break,
        }
    }
}

/// Drops boxes with no ink at all (blank cut pieces).
fn drop_blank(ink: &[bool], w: usize, h: usize, boxes: &mut Vec<CropBox>) {
    boxes.retain(|b| ink_in(ink, w, h, *b) > 0);
}

/// Reverses each band's order, grouping by overlapping vertical spans.
fn reorder_rtl(boxes: &mut [CropBox]) {
    let mut i = 0;
    while i < boxes.len() {
        let mut j = i + 1;
        while j < boxes.len() && same_band(&boxes[i], &boxes[j]) {
            j += 1;
        }
        boxes[i..j].reverse();
        i = j;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Ink rectangles of a 2×2 grid on a portrait page: panel centres
    /// (0.2167, 0.2125), (0.6167, 0.2125), (0.2167, 0.7125), (0.6167, 0.7125).
    fn grid_2x2() -> Vec<(usize, usize, usize, usize, u8)> {
        let mut rects: Vec<(usize, usize, usize, usize, u8)> = Vec::new();
        for row in 0..2 {
            for col in 0..2 {
                rects.push((20 + col * 120, 20 + row * 200, 110 + col * 120, 150 + row * 200, 0));
            }
        }
        rects
    }

    #[test]
    fn white_and_black_gutters_give_panels_in_reading_order() {
        // A 2×2 grid on white gutters.
        let rects = grid_2x2();
        let px = page(300, 400, 255, &rects);
        let found = panels(&px, 300, 400, false);
        assert_eq!(found.len(), 4, "{found:?}");
        let got = centers(&found);
        let want = [(0.2167, 0.2125), (0.6167, 0.2125), (0.2167, 0.7125), (0.6167, 0.7125)];
        for (g, wn) in got.iter().zip(want) {
            near(g.0, wn.0, "x");
            near(g.1, wn.1, "y");
        }
        // The same grid in black, inked dark gray on black gutters: the
        // border median is the black gutter, the ink differs from it.
        let px = page(300, 400, 0, &rects.iter().map(|&(a, b, c, d, _)| (a, b, c, d, 120)).collect::<Vec<_>>());
        let on_black = panels(&px, 300, 400, false);
        assert_eq!(on_black.len(), 4, "{on_black:?}");
        for (g, wn) in centers(&on_black).iter().zip(want) {
            near(g.0, wn.0, "x");
            near(g.1, wn.1, "y");
        }
    }

    #[test]
    fn rtl_reverses_within_bands_only() {
        let px = page(300, 400, 255, &grid_2x2());
        let found = panels(&px, 300, 400, true);
        assert_eq!(found.len(), 4, "{found:?}");
        let got = centers(&found);
        // Right panel first in each band; the bands stay top to bottom.
        near(got[0].0, 0.6167, "first x");
        near(got[0].1, 0.2125, "first y");
        near(got[1].0, 0.2167, "second x");
        near(got[1].1, 0.2125, "second y");
        near(got[2].0, 0.6167, "third x");
        near(got[2].1, 0.7125, "third y");
    }

    #[test]
    fn a_spread_reads_its_left_page_whole_then_its_right() {
        // Two printed pages side by side, each a 1×2 stack, gutters white.
        let rects = [(20, 20, 180, 140, 0), (20, 160, 180, 280, 0), (220, 20, 380, 140, 0), (220, 160, 380, 280, 0)];
        let px = page(400, 300, 255, &rects);
        let found = panels(&px, 400, 300, false);
        assert_eq!(found.len(), 4, "{found:?}");
        let got = centers(&found);
        // Left page's two panels, then the right page's.
        near(got[0].0, 0.25, "x0");
        near(got[1].0, 0.25, "x1");
        near(got[2].0, 0.75, "x2");
        near(got[3].0, 0.75, "x3");
        assert!(got[0].1 < got[1].1 && got[2].1 < got[3].1, "each page top to bottom: {got:?}");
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
    fn inked_slivers_merge_and_blank_boxes_drop() {
        // A tiny inked panel in the top band merges into its neighbour;
        // a wholly blank band between them drops out.
        let rects = [(20, 20, 180, 100, 0), (200, 24, 202, 28, 0), (20, 180, 180, 280, 0)];
        let px = page(300, 300, 255, &rects);
        let found = panels(&px, 300, 300, false);
        assert_eq!(found.len(), 2, "{found:?}");
        // The merged top panel spans both rects (plus padding).
        near(found[0].left, 20.0 / 300.0 - PANEL_PAD, "left");
        near(found[0].right, 202.0 / 300.0 + PANEL_PAD, "right");
        near(found[1].top, 180.0 / 300.0 - PANEL_PAD, "second top");
    }

    #[test]
    fn more_than_sixteen_panels_merge_without_losing_ink() {
        // A 5×5 grid: 25 panels.
        let mut rects: Vec<(usize, usize, usize, usize, u8)> = Vec::new();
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
    fn a_very_tall_page_is_detected_over_its_whole_height() {
        // 200×4000: panels near the top and near the bottom. Detected
        // directly on the buffer; the render-side scaling (sample_size)
        // is what keeps a real tall page's bottom in the buffer at all.
        let (w, h) = (200usize, 4000usize);
        let px = page(w, h, 255, &[(20, 40, 180, 200, 0), (20, 3800, 180, 3960, 0)]);
        let found = panels(&px, w, h, false);
        assert_eq!(found.len(), 2, "{found:?}");
        near(found[1].bottom, 3960.0 / 4000.0 + PANEL_PAD, "bottom panel reaches the foot");
        near(found[0].top, 40.0 / 4000.0 - PANEL_PAD, "top panel near the head");
    }
}
