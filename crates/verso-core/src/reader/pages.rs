//! The pages kept around the one on screen (`PageCache`) and the turns
//! that prefetch reads ahead to (`Turning`). Pages belong to a layout
//! generation: one from another never enters the cache.
use super::hidden::Hidden;
use super::speed::Turn;
use crate::document::thread::{LAST_PART, Page};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Pages kept around the one on screen, keyed by (page, part): a PDF page
/// shows in parts, a book page is its own part 0. A part asked for as
/// `LAST_PART` matches the page's last part.
pub struct PageCache {
    pub generation: u64,
    pages: BTreeMap<(usize, usize), Arc<Page>>,
    requested: HashSet<(usize, usize)>,
    /// Part counts of the pages received in this generation.
    parts: HashMap<usize, usize>,
    /// Maximum pixel bytes kept across cached pages; `current` is always kept.
    max_bytes: usize,
    /// Where the next turn forward and back lands, kept like the neighbours
    /// when a skipping turn lands further away.
    pub ahead: [Option<(usize, usize)>; 2],
}
/// Whether `p` is part `part` of page `number` (`LAST_PART`: its last).
pub fn shows(p: &Page, number: usize, part: usize) -> bool {
    p.number == number && (p.part == part || part == LAST_PART && p.part + 1 == p.parts)
}
/// How a step went from page `from` to page `to`: a turn when they follow
/// each other in one layout, else a jump (a quick run of turns skipped pages).
pub fn step_between(from: &Page, to: &Page) -> Turn {
    let follows = |a: &Page, b: &Page| {
        (b.number, b.part) == (a.number, a.part + 1) || b.number == a.number + 1 && b.part == 0 && a.part + 1 >= a.parts
    };
    if follows(from, to) {
        Turn::Forward
    } else if follows(to, from) {
        Turn::Back
    } else {
        Turn::Jump
    }
}
impl PageCache {
    /// Keeps at most `max_bytes` of page pixels, the device's budget.
    pub fn with_max_bytes(max_bytes: usize) -> Self {
        Self {
            generation: 0,
            pages: BTreeMap::new(),
            requested: HashSet::new(),
            parts: HashMap::new(),
            max_bytes,
            ahead: [None; 2],
        }
    }
    pub fn reset(&mut self, generation: u64) {
        self.generation = generation;
        self.pages.clear();
        self.requested.clear();
        self.parts.clear();
        self.ahead = [None; 2];
    }
    /// Drops the cached pages `stale` picks; their requests can go out again.
    pub fn evict(&mut self, stale: impl Fn(&Page) -> bool) {
        self.pages.retain(|_, p| !stale(p));
    }
    pub fn get(&self, number: usize, part: usize) -> Option<Arc<Page>> {
        let part = self.resolve(number, part);
        self.pages.get(&(number, part)).cloned()
    }
    /// The pages kept, in book order.
    pub fn pages(&self) -> impl Iterator<Item = &Arc<Page>> {
        self.pages.values()
    }
    /// How many parts page `number` has, once one of them arrived.
    pub fn parts(&self, number: usize) -> Option<usize> {
        self.parts.get(&number).copied()
    }
    /// `part` with `LAST_PART` made the page's last part, when known.
    pub fn resolve(&self, number: usize, part: usize) -> usize {
        match self.parts(number) {
            Some(parts) if part >= parts => parts - 1,
            _ => part,
        }
    }
    pub fn insert(&mut self, p: Arc<Page>, current: (usize, usize)) {
        if p.generation != self.generation {
            return;
        }
        // A part past the end (`LAST_PART`) came back as the last one.
        let last = p.part + 1 >= p.parts;
        self.requested.retain(|&(n, part)| n != p.number || part != p.part && !(last && part > p.part));
        self.parts.insert(p.number, p.parts.max(1));
        let key = (p.number, p.part);
        self.pages.insert(key, p);
        self.retain_neighbours(current);
    }
    pub fn request(&mut self, page: usize, part: usize) -> bool {
        self.get(page, part).is_none() && self.requested.insert((page, self.resolve(page, part)))
    }
    /// Releases the request for a part the book thread dropped or failed to
    /// render, leaving the page's other parts and in-flight renders alone.
    pub fn dropped(&mut self, page: usize, part: usize) {
        self.requested.remove(&(page, part));
        let resolved = self.resolve(page, part);
        self.requested.remove(&(page, resolved));
    }
    /// Keeps `current`, the parts one step before and after it, and `ahead`.
    pub fn retain_neighbours(&mut self, current: (usize, usize)) {
        let (page, part) = (current.0, self.resolve(current.0, current.1));
        let ahead: Vec<(usize, usize)> = self.ahead.iter().flatten().map(|&(n, k)| (n, self.resolve(n, k))).collect();
        // Unknown counts count as one part: the page next to it is kept.
        let last_of = |n: usize, parts: &HashMap<usize, usize>| parts.get(&n).map_or(0, |c| c - 1);
        let parts = &self.parts;
        self.pages.retain(|&(n, k), _| {
            ahead.contains(&(n, k))
                || n == page && k.abs_diff(part) <= 1
                || n + 1 == page && part == 0 && k == last_of(n, parts)
                || n == page + 1 && k == 0 && part >= last_of(page, parts)
        });
        while self.bytes() > self.max_bytes && self.pages.len() > 1 {
            // Drop a neighbour before `current`, and before where the next
            // turns land (preferring the part behind over the part ahead when
            // both are one step away).
            let Some(&drop) = self.pages.keys().filter(|&&key| key != (page, part)).max_by_key(|&&(n, k)| {
                (!ahead.contains(&(n, k)), n.abs_diff(page), k.abs_diff(part), usize::from((n, k) < (page, part)))
            }) else {
                break;
            };
            self.pages.remove(&drop);
        }
    }
    /// Where a turn from `target` forward or back lands: the next part of
    /// a PDF page, else the next page (onto its last part going back), as
    /// `turning` turns pages. A page whose parts aren't known yet turns as a
    /// whole.
    pub fn neighbour(&self, target: (usize, usize), forward: bool, turning: &Turning) -> Option<(usize, usize)> {
        let (page, part) = (target.0, self.resolve(target.0, target.1));
        if forward {
            match self.parts(page) {
                Some(parts) if turning.parts && part + 1 < parts => Some((page, part + 1)),
                _ => turning.page(page, true).map(|p| (p, 0)),
            }
        } else if turning.parts && part > 0 && part != LAST_PART {
            Some((page, part - 1))
        } else {
            let last = if turning.parts { LAST_PART } else { 0 };
            turning.page(page, false).map(|p| (p, last))
        }
    }
    /// Keeps what the next turns from `target` land on and returns the pages
    /// and parts to ask the book thread for, forward first: it is the common
    /// direction. Skipping turns land beyond the next page, so what they
    /// render is kept too.
    pub fn prefetch(&mut self, target: (usize, usize), turning: &Turning) -> Vec<(usize, usize)> {
        self.ahead = [self.neighbour(target, true, turning), self.neighbour(target, false, turning)];
        self.retain_neighbours(target);
        let ahead = self.ahead;
        ahead.into_iter().flatten().filter(|&(number, part)| self.request(number, part)).collect()
    }
    fn bytes(&self) -> usize {
        self.pages.values().map(|p| p.pixels.len()).sum()
    }
}
/// How pages turn in the current layout: its page count, its hidden
/// sections and whether turns skip them, and whether turns stop at each of a
/// page's parts (a PDF's on the Kindle).
pub struct Turning<'a> {
    pub hidden: &'a Hidden,
    pub pages: usize,
    pub skip_hidden: bool,
    pub parts: bool,
}
impl Turning<'_> {
    /// The page a turn from `page` lands on, if any.
    pub fn page(&self, page: usize, forward: bool) -> Option<usize> {
        self.hidden.turn(page, forward, self.pages, self.skip_hidden)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Position;
    #[test]
    fn stale_pages_never_enter_cache_and_only_three_are_kept() {
        let mut c = PageCache::with_max_bytes(32 * 1024 * 1024);
        c.reset(2);
        let page = |generation, number, part, parts| {
            Arc::new(Page {
                generation,
                number,
                part,
                parts,
                color: crate::gfx::ColorMode::Gray8,
                pixels: vec![].into(),
                position: Position::default(),
                progress: 0,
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
                annotations: vec![],
                painted: vec![],
                links: vec![],
                image_rects: vec![],
            })
        };
        c.insert(page(1, 10, 0, 1), (10, 0));
        assert!(c.get(10, 0).is_none());
        for n in 0..20 {
            c.insert(page(2, n, 0, 1), (10, 0));
        }
        let keys = |c: &PageCache| c.pages.keys().copied().collect::<Vec<_>>();
        assert_eq!(keys(&c), vec![(9, 0), (10, 0), (11, 0)]);
        assert!(!c.request(11, 0));
        assert!(c.request(12, 0));
        assert!(!c.request(12, 0));
        // PDF parts: the parts next to the current one, the previous page's
        // last part before a first part, and the next page's first after a last.
        c.reset(3);
        for (n, parts) in [(4, 3), (5, 3), (6, 2)] {
            for k in 0..parts {
                c.insert(page(3, n, k, parts), (5, 1));
            }
        }
        assert_eq!(keys(&c), vec![(5, 0), (5, 1), (5, 2)]);
        for (n, parts) in [(4, 3), (6, 2)] {
            for k in 0..parts {
                c.insert(page(3, n, k, parts), (5, 0));
            }
        }
        assert_eq!(keys(&c), vec![(4, 2), (5, 0), (5, 1)]);
        c.retain_neighbours((5, LAST_PART));
        assert_eq!(keys(&c), vec![(5, 1)]);
        // A last part asked for before the page's count is known.
        assert!(c.request(7, LAST_PART) && !c.request(7, LAST_PART));
        c.insert(page(3, 7, 3, 4), (7, LAST_PART));
        assert!(c.get(7, LAST_PART).is_some_and(|p| p.part == 3));
        assert!(!c.request(7, LAST_PART) && c.request(7, 2));
    }
    #[test]
    fn page_cache_byte_budget_keeps_current_and_prefers_next_page() {
        let mut c = PageCache::with_max_bytes(200);
        c.reset(1);
        let sized = |number, len| {
            Arc::new(Page {
                generation: 1,
                number,
                part: 0,
                parts: 1,
                color: crate::gfx::ColorMode::Color32,
                pixels: vec![0; len].into(),
                position: Position::default(),
                progress: 0,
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
                annotations: vec![],
                painted: vec![],
                links: vec![],
                image_rects: vec![],
            })
        };
        c.insert(sized(5, 100), (5, 0));
        c.insert(sized(4, 100), (5, 0));
        assert_eq!(c.pages.keys().map(|k| k.0).collect::<Vec<_>>(), vec![4, 5]);
        // Adding page 6 pushes total to 300 > 200; page 4 (behind) is evicted,
        // keeping current (5) and next (6).
        c.insert(sized(6, 100), (5, 0));
        assert_eq!(c.pages.keys().map(|k| k.0).collect::<Vec<_>>(), vec![5, 6]);
        // Even a single page larger than the budget stays as current.
        c.insert(sized(5, 250), (5, 0));
        assert_eq!(c.pages.keys().map(|k| k.0).collect::<Vec<_>>(), vec![5]);

        // A phone page (1440x3120 RGBA, ~18 MB): the Kindle's 32 MiB budget
        // evicts both neighbours, while a device budget of three pages keeps
        // the current page and both neighbours.
        let page_bytes = 1440 * 3120 * 4;
        let phone = [4, 5, 6].map(|number| sized(number, page_bytes));
        for (budget, kept) in [(32 << 20, vec![5]), (3 * page_bytes, vec![4, 5, 6])] {
            let mut c = PageCache::with_max_bytes(budget);
            c.reset(1);
            for p in &phone {
                c.insert(Arc::clone(p), (5, 0));
            }
            assert_eq!(c.pages.keys().map(|k| k.0).collect::<Vec<_>>(), kept, "budget {budget}");
        }
    }
}
