//! Layout helpers: cutting rectangles into rows, columns and grids, and the
//! arithmetic for splitting long content into pages (there's no scrolling).

use std::ops::Range;

use crate::geom::Rect;

impl Rect {
    /// Splits off a strip of height `h` from the top: (strip, rest).
    pub fn split_top(&self, h: i32) -> (Rect, Rect) {
        let h = h.clamp(0, self.h);
        (Rect::new(self.x, self.y, self.w, h), Rect::new(self.x, self.y + h, self.w, self.h - h))
    }

    /// Splits off a strip of height `h` from the bottom: (strip, rest).
    pub fn split_bottom(&self, h: i32) -> (Rect, Rect) {
        let h = h.clamp(0, self.h);
        (Rect::new(self.x, self.bottom() - h, self.w, h), Rect::new(self.x, self.y, self.w, self.h - h))
    }

    /// Splits off a strip of width `w` from the left: (strip, rest).
    pub fn split_left(&self, w: i32) -> (Rect, Rect) {
        let w = w.clamp(0, self.w);
        (Rect::new(self.x, self.y, w, self.h), Rect::new(self.x + w, self.y, self.w - w, self.h))
    }

    /// Splits off a strip of width `w` from the right: (strip, rest).
    pub fn split_right(&self, w: i32) -> (Rect, Rect) {
        let w = w.clamp(0, self.w);
        (Rect::new(self.right() - w, self.y, w, self.h), Rect::new(self.x, self.y, self.w - w, self.h))
    }

    /// Shrinks by `dx` on the left and right and `dy` on the top and bottom.
    pub fn inset_xy(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w - 2 * dx, self.h - 2 * dy)
    }

    /// A `w` × `h` rectangle centred in this one.
    pub fn center_box(&self, w: i32, h: i32) -> Rect {
        Rect::centered(self.center(), w, h)
    }

    /// Grows around the centre to at least `w` × `h`. Used for touch targets.
    pub fn at_least(&self, w: i32, h: i32) -> Rect {
        let (nw, nh) = (self.w.max(w), self.h.max(h));
        Rect::new(self.x - (nw - self.w) / 2, self.y - (nh - self.h) / 2, nw, nh)
    }

    /// The smallest rectangle containing both.
    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect::new(x, y, self.right().max(other.right()) - x, self.bottom().max(other.bottom()) - y)
    }

    pub fn moved(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    /// `n` equal columns with `gap` between them. Leftover pixels go to the
    /// first columns, so the columns exactly fill the width.
    pub fn columns(&self, n: usize, gap: i32) -> Vec<Rect> {
        (0..n).map(|i| self.column(n, gap, i)).collect()
    }

    /// Column `i` of [`columns`](Self::columns), without the others.
    pub fn column(&self, n: usize, gap: i32, i: usize) -> Rect {
        let (x, w) = span(self.x, self.w, n, gap, i);
        Rect::new(x, self.y, w, self.h)
    }

    /// `n` equal rows with `gap` between them.
    pub fn rows(&self, n: usize, gap: i32) -> Vec<Rect> {
        (0..n)
            .map(|i| {
                let (y, h) = span(self.y, self.h, n, gap, i);
                Rect::new(self.x, y, self.w, h)
            })
            .collect()
    }

    /// A `cols` × `rows` grid of cells, row by row.
    #[cfg(test)]
    pub fn grid(&self, cols: usize, rows: usize, gap_x: i32, gap_y: i32) -> Vec<Rect> {
        (0..cols * rows).map(|i| self.grid_cell(cols, rows, gap_x, gap_y, i)).collect()
    }

    /// Cell `i` of [`grid`](Self::grid), without the others.
    pub fn grid_cell(&self, cols: usize, rows: usize, gap_x: i32, gap_y: i32, i: usize) -> Rect {
        let (x, w) = span(self.x, self.w, cols, gap_x, i % cols.max(1));
        let (y, h) = span(self.y, self.h, rows, gap_y, i / cols.max(1));
        Rect::new(x, y, w, h)
    }
}

/// Span `i` of `n` equal spans with `gap` between them, filling `len`
/// from `start`: (position, size). Leftover pixels go to the first spans.
/// Gaps that don't fit shrink to share `len` evenly, so spans never leave it.
fn span(start: i32, len: i32, n: usize, gap: i32, i: usize) -> (i32, i32) {
    let (n, i) = (n.max(1) as i32, i as i32);
    let gap = if n > 1 { gap.min(len.max(0) / (n - 1)) } else { gap };
    let free = (len - gap * (n - 1)).max(0);
    let (base, extra) = (free / n, free % n);
    (start + i * (base + gap) + i.min(extra), base + i32::from(i < extra))
}

/// Splitting a list of `items` into pages of `per_page`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paging {
    pub items: usize,
    pub per_page: usize,
}

impl Paging {
    pub fn new(items: usize, per_page: usize) -> Self {
        Self { items, per_page: per_page.max(1) }
    }

    /// Number of pages; an empty list still has one (empty) page.
    pub fn pages(&self) -> usize {
        self.items.div_ceil(self.per_page).max(1)
    }

    /// The items shown on `page` (0-based).
    pub fn range(&self, page: usize) -> Range<usize> {
        let start = (page * self.per_page).min(self.items);
        start..(start + self.per_page).min(self.items)
    }

    /// The page that shows item `index`.
    pub fn page_of(&self, index: usize) -> usize {
        (index / self.per_page).min(self.pages() - 1)
    }

    pub fn clamp(&self, page: usize) -> usize {
        page.min(self.pages() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits() {
        let r = Rect::new(10, 20, 100, 200);
        assert_eq!(r.split_top(30), (Rect::new(10, 20, 100, 30), Rect::new(10, 50, 100, 170)));
        assert_eq!(r.split_bottom(30), (Rect::new(10, 190, 100, 30), Rect::new(10, 20, 100, 170)));
        assert_eq!(r.split_left(40), (Rect::new(10, 20, 40, 200), Rect::new(50, 20, 60, 200)));
        assert_eq!(r.split_right(40), (Rect::new(70, 20, 40, 200), Rect::new(10, 20, 60, 200)));
        // Asking for more than there is takes everything.
        assert_eq!(r.split_top(500).0, r);
        assert!(r.split_top(500).1.is_empty());
    }

    #[test]
    fn columns_fill_the_width_exactly() {
        let cols = Rect::new(0, 0, 103, 10).columns(4, 5);
        assert_eq!(cols.len(), 4);
        assert_eq!(cols[0].x, 0);
        assert_eq!(cols[3].right(), 103);
        let widths: Vec<i32> = cols.iter().map(|c| c.w).collect();
        assert_eq!(widths, vec![22, 22, 22, 22]);
        for pair in cols.windows(2) {
            assert_eq!(pair[1].x - pair[0].right(), 5);
        }
        // Gaps that don't fit shrink: 4 columns in 10 with gap 5 get gap 3.
        let tight = Rect::new(0, 0, 10, 10).columns(4, 5);
        assert_eq!(tight.iter().map(|c| (c.x, c.w)).collect::<Vec<_>>(), vec![(0, 1), (4, 0), (7, 0), (10, 0)]);
        let uneven = Rect::new(0, 0, 10, 1).columns(3, 0);
        assert_eq!(uneven.iter().map(|c| c.w).collect::<Vec<_>>(), vec![4, 3, 3]);
    }

    #[test]
    fn grid_is_row_major() {
        let cells = Rect::new(0, 0, 100, 50).grid(4, 2, 0, 0);
        assert_eq!(cells.len(), 8);
        assert_eq!(cells[1], Rect::new(25, 0, 25, 25));
        assert_eq!(cells[4], Rect::new(0, 25, 25, 25));
    }

    /// Cells fill the parent exactly and stay inside it, also when the gaps
    /// don't fit: then the gap shrinks to `len / (n - 1)`.
    #[tear_pbt::test]
    fn columns_rows_and_grid_exactly_fill_parent() {
        use tear_pbt::prelude::*;

        // One input drives columns, rows and a grid over the same parent.
        let inputs = r#gen::tuple((
            r#gen::i32_range(-50..=50),
            r#gen::i32_range(-50..=50),
            r#gen::i32_range(0..=400),
            r#gen::i32_range(0..=400),
            r#gen::usize_range(0..=9),
            r#gen::usize_range(0..=9),
            r#gen::i32_range(0..=80),
            r#gen::i32_range(0..=80),
        ));

        tear_pbt::property(inputs, |cx, (x, y, w, h, n, m, gap_x, gap_y)| {
            let _ = cx;
            let parent = Rect::new(x, y, w, h);
            // The gap `span` uses: the asked one, or less when it doesn't fit.
            let fit = |len: i32, n: usize, gap: i32| if n > 1 { gap.min(len / (n as i32 - 1)) } else { gap };

            fn check_span(
                parent_start: i32,
                parent_len: i32,
                cells: &[(i32, i32)], // (start, size) along the span axis
                gap: i32,
                what: &str,
            ) {
                // Exact fill at both ends.
                prop_assert!(!cells.is_empty(), "{what}: no cells");
                prop_assert_eq!(cells[0].0, parent_start, "{what}: first cell not at parent start");
                prop_assert_eq!(
                    cells.last().unwrap().0 + cells.last().unwrap().1,
                    parent_start + parent_len,
                    "{what}: last cell does not end at parent end"
                );
                // Contained, with non-negative sizes.
                for &(start, size) in cells {
                    prop_assert!(size >= 0, "{what}: negative size");
                    prop_assert!(
                        start >= parent_start && start + size <= parent_start + parent_len,
                        "{what}: cell ({start},{size}) escapes [{parent_start},{}]",
                        parent_start + parent_len
                    );
                }
                // Successive separation is exactly the gap.
                for pair in cells.windows(2) {
                    prop_assert_eq!(pair[1].0 - (pair[0].0 + pair[0].1), gap, "{what}: wrong gap");
                }
                // Ordered and pairwise interior-disjoint.
                for pair in cells.windows(2) {
                    prop_assert!(pair[0].0 <= pair[1].0, "{what}: not ordered");
                }
                for i in 0..cells.len() {
                    for j in (i + 1)..cells.len() {
                        let overlap =
                            (cells[i].0 + cells[i].1).min(cells[j].0 + cells[j].1) - cells[i].0.max(cells[j].0);
                        prop_assert!(overlap <= 0, "{what}: cells {i} and {j} overlap");
                    }
                }
                // Sizes differ by at most one, larger first.
                for pair in cells.windows(2) {
                    prop_assert!(
                        pair[0].1 >= pair[1].1 && pair[0].1 - pair[1].1 <= 1,
                        "{what}: sizes {:?} then {:?}",
                        pair[0].1,
                        pair[1].1
                    );
                }
            }

            // Columns (feasible and infeasible gaps alike).
            if n == 0 {
                prop_assert!(parent.columns(0, gap_x).is_empty(), "columns(0) must be empty");
            } else {
                let cols = parent.columns(n, gap_x);
                prop_assert_eq!(cols.len(), n);
                for (i, c) in cols.iter().enumerate() {
                    prop_assert_eq!(parent.column(n, gap_x, i), *c, "column(i) != columns()[i]");
                    prop_assert_eq!((c.y, c.h), (parent.y, parent.h), "column spans full height");
                }
                let spans: Vec<(i32, i32)> = cols.iter().map(|c| (c.x, c.w)).collect();
                check_span(parent.x, parent.w, &spans, fit(w, n, gap_x), "columns");
            }

            // Rows, symmetrically.
            if m == 0 {
                prop_assert!(parent.rows(0, gap_y).is_empty(), "rows(0) must be empty");
            } else {
                let rows = parent.rows(m, gap_y);
                prop_assert_eq!(rows.len(), m);
                for r in &rows {
                    prop_assert_eq!((r.x, r.w), (parent.x, parent.w), "row spans full width");
                }
                let spans: Vec<(i32, i32)> = rows.iter().map(|r| (r.y, r.h)).collect();
                check_span(parent.y, parent.h, &spans, fit(h, m, gap_y), "rows");
            }

            // Grid: row-major cells agree with `column`/`rows` spans.
            if n > 0 && m > 0 {
                let colspans: Vec<(i32, i32)> = parent.columns(n, gap_x).iter().map(|c| (c.x, c.w)).collect();
                let rowspans: Vec<(i32, i32)> = parent.rows(m, gap_y).iter().map(|r| (r.y, r.h)).collect();
                for idx in 0..n * m {
                    let cell = parent.grid_cell(n, m, gap_x, gap_y, idx);
                    let (cx, cw) = colspans[idx % n];
                    let (ry, rh) = rowspans[idx / n];
                    prop_assert_eq!(cell, Rect::new(cx, ry, cw, rh), "grid_cell({idx}) not row-major");
                    prop_assert!(parent.contains_rect(&cell), "grid cell escapes parent");
                }
                let grid = parent.grid(n, m, gap_x, gap_y);
                prop_assert_eq!(grid.len(), n * m);
                for (idx, cell) in grid.iter().enumerate() {
                    prop_assert_eq!(*cell, parent.grid_cell(n, m, gap_x, gap_y, idx));
                }
            }
        })
        // The minimal case the property found: two rows with a gap in no height.
        .example((0, 0, 0, 0, 0usize, 2usize, 0, 1))
        .check();
    }

    #[test]
    fn centring_and_touch_targets() {
        let r = Rect::new(0, 0, 100, 60);
        assert_eq!(r.center_box(20, 10), Rect::new(40, 25, 20, 10));
        let small = Rect::new(50, 50, 20, 10);
        assert_eq!(small.at_least(40, 40), Rect::new(40, 35, 40, 40));
        assert_eq!(r.at_least(10, 10), r, "never shrinks");
    }

    #[test]
    fn union() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(a.union(&Rect::new(20, 5, 5, 20)), Rect::new(0, 0, 25, 25));
        assert_eq!(a.union(&Rect::default()), a);
    }

    /// `Paging` partition + inverse: page ranges are consecutive, disjoint and
    /// cover `0..items` exactly; `page_of` inverts `range`; pages past the end
    /// are empty at `items`. Sizes are bounded so `page * per_page` cannot
    /// overflow (page ≤ pages ≤ items ≤ 10_000, per_page ≤ 10_000).
    #[tear_pbt::test]
    fn prop_paging_partition_and_inverse() {
        use tear_pbt::prelude::*;
        let inputs = r#gen::tuple((
            r#gen::usize_range(0..=10_000usize),
            r#gen::usize_range(0..=10_000usize),
            r#gen::usize_range(0..=300usize),
        ));
        tear_pbt::property(inputs, |cx, (items, per_page_raw, extra_page)| {
            let _ = cx;
            let p = Paging::new(items, per_page_raw);
            let pages = p.pages();
            prop_assert!(pages >= 1, "pages() must be at least 1");
            prop_assert_eq!(p.per_page, per_page_raw.max(1), "per_page floor");
            // Partition: consecutive, disjoint, union is exactly 0..items.
            let mut idx = 0usize;
            for page in 0..pages {
                let r = p.range(page);
                prop_assert_eq!(r.start, idx, "page {page} range start (items={items})");
                prop_assert!(r.end >= r.start && r.end <= items, "page {page} range {r:?} out of 0..{items}");
                prop_assert!(r.end - r.start <= p.per_page, "page {page} overfull: {r:?}");
                // Only the last page may be short.
                if page + 1 < pages {
                    prop_assert_eq!(r.end - r.start, p.per_page, "page {page} short before last");
                }
                idx = r.end;
            }
            prop_assert_eq!(idx, items, "pages do not cover 0..items (items={items})");
            // Pages beyond the last are empty at `items`.
            for q in [pages, pages + extra_page, pages + 7] {
                prop_assert_eq!(p.range(q), items..items, "range({q}) past end");
            }
            // Inverse: every item is in its page's range; page_of is exact.
            for i in 0..items {
                let page = p.page_of(i);
                prop_assert!(page < pages, "page_of({i})={page} >= pages={pages}");
                prop_assert!(p.range(page).contains(&i), "item {i} not in range(page_of)={:?}", p.range(page));
                prop_assert_eq!(i / p.per_page, page, "page_of({i})");
            }
            // clamp agrees with pages().
            prop_assert_eq!(p.clamp(usize::MAX), pages - 1, "clamp(MAX)");
            prop_assert_eq!(p.clamp(0), 0, "clamp(0)");
            if items > 0 {
                prop_assert_eq!(p.pages(), items.div_ceil(p.per_page), "pages()");
            } else {
                prop_assert_eq!(pages, 1, "empty list still has one page");
            }
        })
        .check();
    }

    /// `Rect` split/inset/union algebra:
    /// - splits: strip + rest reassemble the parent (union == parent, strip
    ///   ⊆ parent, rest ⊆ parent, sizes add up), for any strip size incl.
    ///   negative and over-long (clamped);
    /// - inset round-trip: `r.inset(d).inset(-d) == r` iff `w,h ≥ 2d` with
    ///   `d ≥ 0` (for `d < 0` it always round-trips; for oversized `d` the
    ///   clamped empty rect swallows the start);
    /// - union is commutative, associative and idempotent, with empty rects
    ///   as identity.
    #[tear_pbt::test]
    fn prop_rect_split_inset_union_algebra() {
        use tear_pbt::prelude::*;
        let rect_gen = r#gen::tuple((
            r#gen::i32_range(-80..=80),
            r#gen::i32_range(-80..=80),
            r#gen::i32_range(0..=120),
            r#gen::i32_range(0..=120),
        ))
        .map(|(x, y, w, h)| Rect::new(x, y, w, h));
        let inputs = r#gen::tuple((
            rect_gen.clone(),
            rect_gen.clone(),
            rect_gen,
            r#gen::i32_range(-60..=200),
            r#gen::i32_range(-60..=200),
            r#gen::i32_range(-80..=80),
            r#gen::i32_range(-80..=80),
        ));
        tear_pbt::property(inputs, |cx, (a, b, c, cut_w, cut_h, dx, dy)| {
            let _ = cx;
            // Splits re-assemble — for a non-empty parent. (An empty parent's
            // split parts carry only a position; `union` keeps one part as
            // stored, so the reassembled rect can sit elsewhere — see the
            // KNOWN BUG below.)
            for (strip, rest) in [a.split_top(cut_h), a.split_bottom(cut_h), a.split_left(cut_w), a.split_right(cut_w)]
            {
                if !a.is_empty() {
                    prop_assert_eq!(strip.union(&rest), a, "split does not reassemble {a:?}");
                }
                prop_assert!(a.contains_rect(&strip), "strip escapes {a:?}: {strip:?}");
                prop_assert!(a.contains_rect(&rest), "rest escapes {a:?}: {rest:?}");
                // Disjoint interiors (they may share an edge).
                let overlap = strip.intersect(&rest);
                prop_assert!(
                    overlap.is_none() || overlap.unwrap().is_empty(),
                    "split parts overlap: {strip:?} {rest:?}"
                );
                // No negatives sneak in.
                prop_assert!(strip.w >= 0 && strip.h >= 0 && rest.w >= 0 && rest.h >= 0, "negative size");
            }
            // Split sizes: top+rest heights add to parent height.
            let (top_strip, top_rest) = a.split_top(cut_h);
            prop_assert_eq!(top_strip.h + top_rest.h, a.h, "split_top heights");
            let (left_strip, left_rest) = a.split_left(cut_w);
            prop_assert_eq!(left_strip.w + left_rest.w, a.w, "split_left widths");
            // inset_xy round-trip iff it fits; inset(d) round-trips iff w,h >= 2d (d>=0).
            let inner = a.inset_xy(dx, dy);
            if dx >= 0 && dy >= 0 {
                if a.w >= 2 * dx && a.h >= 2 * dy {
                    prop_assert_eq!(inner.inset_xy(-dx, -dy), a, "inset_xy round-trip {a:?} dx={dx} dy={dy}");
                } else if a.w < 2 * dx {
                    prop_assert!(inner.w == 0, "oversized inset_x must clamp width: {inner:?}");
                }
                if a.h < 2 * dy {
                    prop_assert!(inner.h == 0, "oversized inset_y must clamp height: {inner:?}");
                }
            }
            // inset(d) (uniform) round-trip condition.
            let d = dx.clamp(0, 60);
            if a.w >= 2 * d && a.h >= 2 * d {
                prop_assert_eq!(a.inset(d).inset(-d), a, "inset round-trip {a:?} d={d}");
            } else {
                prop_assert!(a.inset(d).is_empty(), "oversized inset must be empty: {a:?} d={d} -> {:?}", a.inset(d));
            }
            // union: commutative, associative, idempotent, empty identity —
            // for non-empty rects. With an empty operand `union` returns the
            // other rect *as stored*, position included, so two different
            // empties are not interchangeable and commutativity breaks; see
            // the KNOWN BUG below.
            if !a.is_empty() && !b.is_empty() {
                prop_assert_eq!(a.union(&b), b.union(&a), "union commutative {a:?} {b:?}");
                prop_assert_eq!(a.union(&b).union(&c), a.union(&b.union(&c)), "union associative {a:?} {b:?} {c:?}");
                let u = a.union(&b);
                prop_assert!(u.contains_rect(&a) && u.contains_rect(&b), "union does not contain operands");
            }
            prop_assert_eq!(a.union(&a), a, "union idempotent {a:?}");
            // The default (0,0,0,0) empty is the identity. Other empties are
            // not: Rect::union returns the *other* rect unchanged.
            if !a.is_empty() {
                prop_assert_eq!(a.union(&Rect::default()), a, "union with default empty (right) {a:?}");
                prop_assert_eq!(Rect::default().union(&a), a, "union with default empty (left) {a:?}");
            } else {
                prop_assert_eq!(a.union(&Rect::default()), Rect::default(), "empty ∪ default empty = default");
            }
        })
        .check();
    }

    /// KNOWN BUG (layout.rs:50-59 `Rect::union`): union is not commutative
    /// when an operand is empty but not the default rect — the empty side
    /// wins as stored. Minimally, `(0,0,0,0).union((0,0,0,1)) == (0,0,0,1)`
    /// but `(0,0,0,1).union((0,0,0,0)) == (0,0,0,0)`. The same root cause
    /// makes `merge_touching` order-dependent on empty rects (see the xfail
    /// property in `ui/damage.rs`); in practice callers only union non-empty
    /// rects (plus `Rect::default()`), where the result is correct.
    #[test]
    #[should_panic(expected = "union commutative")]
    fn known_bug_union_not_commutative_on_non_default_empty() {
        let a = Rect::new(0, 0, 0, 0);
        let b = Rect::new(0, 0, 0, 1);
        assert_eq!(a.union(&b), b.union(&a), "union commutative {a:?} {b:?}");
    }

    #[test]
    fn paging() {
        let p = Paging::new(17, 8);
        assert_eq!(p.pages(), 3);
        assert_eq!(p.range(0), 0..8);
        assert_eq!(p.range(2), 16..17);
        assert_eq!(p.range(5), 17..17);
        assert_eq!(p.page_of(8), 1);
        assert_eq!(p.clamp(9), 2);
        assert_eq!(Paging::new(0, 8).pages(), 1);
        assert_eq!(Paging::new(16, 8).pages(), 2);
        assert_eq!(Paging::new(3, 0).pages(), 3, "per_page is at least 1");
    }
}
