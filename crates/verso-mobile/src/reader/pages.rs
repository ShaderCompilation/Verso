//! The pages kept around the one on screen (`Pages`): the core's `PageCache`,
//! with the pictures apart from the pages.
//!
//! Kotlin keeps its own bitmap of a page it has copied, so Rust needn't keep the
//! same 10 MB. A page enters the cache without its pixels; they wait here until
//! `take` hands them over, once. Whatever makes the cache forget a page frees its
//! pixels in the same call: `PageCache` can only be read through `Deref`, and
//! changes go through the methods here. A page whose pixels were taken is still
//! cached, so a turn to it draws nothing. Asked for again, it is drawn again
//! (`Session::pixels`).

use std::collections::BTreeMap;
use std::ops::Deref;
use std::sync::Arc;

use verso_core::document::thread::{Page, PixelBuf};
use verso_core::reader::{PageCache, Turning};

pub(super) struct Pages {
    cache: PageCache,
    /// Pixels nobody took yet, by page and part; only of pages in `cache`.
    pixels: BTreeMap<(usize, usize), PixelBuf>,
    /// The most `pixels` may take; the target's are always kept. The cache's
    /// own limit can't see them.
    max_bytes: usize,
}

impl Deref for Pages {
    type Target = PageCache;
    fn deref(&self) -> &PageCache {
        &self.cache
    }
}

impl Pages {
    pub(super) fn with_max_bytes(max_bytes: usize) -> Self {
        Self { cache: PageCache::with_max_bytes(max_bytes), pixels: BTreeMap::new(), max_bytes }
    }

    pub(super) fn reset(&mut self, generation: u64) {
        self.cache.reset(generation);
        self.pixels.clear();
    }

    pub(super) fn evict(&mut self, stale: impl Fn(&Page) -> bool) {
        self.cache.evict(stale);
        self.free_forgotten();
    }

    /// Keeps `page`, and returns it as it is kept: without its pixels. Were it
    /// still held elsewhere, that holder keeps the buffer and this is a copy.
    pub(super) fn insert(&mut self, page: Arc<Page>, target: (usize, usize)) -> Arc<Page> {
        let mut page = Arc::unwrap_or_clone(page);
        let pixels = std::mem::replace(&mut page.pixels, Vec::new().into());
        let page = Arc::new(page);
        if page.generation == self.cache.generation {
            self.pixels.insert((page.number, page.part), pixels);
            self.cache.insert(page.clone(), target);
            self.free_forgotten();
            self.fit(target);
        }
        page
    }

    pub(super) fn request(&mut self, number: usize, part: usize) -> bool {
        self.cache.request(number, part)
    }

    pub(super) fn dropped(&mut self, number: usize, part: usize) {
        self.cache.dropped(number, part);
    }

    /// `PageCache::prefetch`, which also forgets the pages too far from `target`.
    pub(super) fn prefetch(&mut self, target: (usize, usize), turning: &Turning) -> Vec<(usize, usize)> {
        let ask = self.cache.prefetch(target, turning);
        self.free_forgotten();
        self.fit(target);
        ask
    }

    /// Hands over a page's pixels, without its highlights; None once they were.
    pub(super) fn take(&mut self, number: usize, part: usize) -> Option<PixelBuf> {
        self.pixels.remove(&(number, self.cache.resolve(number, part)))
    }

    fn free_forgotten(&mut self) {
        let cache = &self.cache;
        self.pixels.retain(|&(number, part), _| cache.get(number, part).is_some());
    }

    /// Forgets pages until the pixels fit, those no turn lands on first and then
    /// the farthest, as the core's cache does with pages that hold theirs.
    fn fit(&mut self, target: (usize, usize)) {
        let target = (target.0, self.cache.resolve(target.0, target.1));
        while self.bytes() > self.max_bytes {
            let ahead = self.cache.ahead.map(|at| at.map(|(n, part)| (n, self.cache.resolve(n, part))));
            let farthest = self.pixels.keys().copied().filter(|&at| at != target).max_by_key(|&at| {
                (!ahead.contains(&Some(at)), at.0.abs_diff(target.0), at.1.abs_diff(target.1), at < target)
            });
            let Some(farthest) = farthest else { break };
            self.pixels.remove(&farthest);
            self.cache.evict(|page| (page.number, page.part) == farthest);
        }
    }

    fn bytes(&self) -> usize {
        self.pixels.values().map(|pixels| pixels.len()).sum()
    }

    /// The pixels nobody took yet of a page.
    #[cfg(test)]
    pub(super) fn kept(&self, number: usize, part: usize) -> Option<&[u8]> {
        self.pixels.get(&(number, part)).map(|pixels| &pixels[..])
    }

    /// How many pages' pixels are kept, after checking that nothing keeps more.
    #[cfg(test)]
    pub(super) fn checked(&self) -> usize {
        assert!(self.cache.pages().all(|page| page.pixels.is_empty()), "a cached page holds pixels");
        assert!(self.pixels.keys().all(|&(n, part)| self.cache.get(n, part).is_some()), "pixels of a forgotten page");
        assert!(self.bytes() <= self.max_bytes, "{} of {} bytes", self.bytes(), self.max_bytes);
        self.pixels.len()
    }
}

#[cfg(test)]
mod tests {
    use verso_core::reader::hidden::Hidden;

    use super::*;

    const BYTES: usize = 100;

    fn page(generation: u64, number: usize) -> Arc<Page> {
        Arc::new(Page {
            generation,
            number,
            part: 0,
            parts: 1,
            color: verso_core::gfx::ColorMode::Color32,
            pixels: vec![number as u8; BYTES].into(),
            position: Default::default(),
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
    }

    fn kept(pages: &Pages) -> Vec<usize> {
        pages.checked();
        pages.pixels.keys().map(|at| at.0).collect()
    }

    #[test]
    fn pixels_go_with_their_page_and_are_taken_once() {
        let mut pages = Pages::with_max_bytes(3 * BYTES);
        pages.reset(1);
        for number in [4, 5, 6, 9] {
            pages.insert(page(1, number), (5, 0));
        }
        assert_eq!(kept(&pages), [4, 5, 6], "a page too far from the target");
        pages.insert(page(0, 5), (5, 0));
        assert_eq!(pages.take(5, 0).map(|p| p.to_vec()), Some(vec![5; BYTES]), "not an old layout's");
        assert!(pages.take(5, 0).is_none());
        assert!(pages.get(5, 0).is_some() && !pages.request(5, 0), "still cached");
        pages.evict(|page| page.number == 6);
        assert_eq!(kept(&pages), [4]);

        // Held elsewhere too: both have the picture, the cache still has none.
        let shared = page(1, 6);
        let cached = pages.insert(shared.clone(), (5, 0));
        assert!(cached.pixels.is_empty());
        assert_eq!((shared.pixels.len(), kept(&pages)), (BYTES, vec![4, 6]));

        // Moving on forgets pages without anything being drawn.
        let hidden = Hidden::default();
        let turning = Turning { hidden: &hidden, pages: 20, skip_hidden: false, parts: false };
        pages.prefetch((7, 0), &turning);
        assert_eq!(kept(&pages), [6]);

        // Turns that skip land beyond the pages beside the target, which go first.
        pages.cache.ahead = [Some((10, 0)), Some((3, 0))];
        for number in [3, 6, 7, 8, 10] {
            pages.insert(page(1, number), (7, 0));
        }
        assert_eq!(kept(&pages), [3, 7, 10]);
        assert!(pages.get(8, 0).is_none(), "asked for again if it is wanted");

        pages.reset(2);
        assert!(kept(&pages).is_empty());
    }
}
