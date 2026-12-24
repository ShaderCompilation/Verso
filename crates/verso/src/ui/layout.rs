//! Layout helpers: cutting rectangles into rows, columns and grids, and the
//! arithmetic for splitting long content into pages (there's no scrolling).

use std::ops::Range;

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
