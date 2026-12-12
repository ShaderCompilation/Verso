//! Resolving the saved entries for the current layout, and what that
//! says about a page.

use super::*;

impl State {
    pub fn resolve(&mut self, generation: u64, worker: &Worker) {
        self.resolve_with(generation, &mut |c| worker.send(c));
    }
    pub(super) fn resolve_with(&mut self, generation: u64, send: &mut dyn FnMut(Command)) {
        if !self.ready {
            return;
        }
        let msg = self.l10n.t("notes-import-highlights-changed");
        self.invalidate_import(&msg);
        // The book thread drops a request from an older layout unanswered,
        // and a reply under an older resolution would be dropped here anyway.
        self.bookmark_request = None;
        self.resolving = true;
        self.revision += 1;
        self.resolved.clear();
        send(Command::Resolve {
            generation,
            revision: self.revision,
            records: self.collection.records.clone(),
            fingerprint: self.fingerprint(),
            preview: false,
        });
    }
    /// The open book's content fingerprint, once loaded.
    pub(super) fn fingerprint(&self) -> String {
        self.service.as_ref().map(|w| w.book.fingerprint.clone()).unwrap_or_default()
    }
    /// The saved index of highlight `number`, counting highlights only in
    /// saved order (what `Page::annotations` holds).
    pub fn highlight(&self, number: usize) -> Option<usize> {
        self.collection
            .records
            .iter()
            .enumerate()
            .filter(|(_, a)| a.kind == Kind::Highlight)
            .nth(number)
            .map(|(i, _)| i)
    }
    /// Whether a page rendered under `revision` paints the current records'
    /// highlights. Never while a resolution runs: their numbers may change.
    pub fn paints_current(&self, revision: u64) -> bool {
        !self.resolving && revision == self.painted
    }
    /// Whether a resolved highlight covers `page` in the current layout.
    pub fn highlighted(&self, page: usize) -> bool {
        self.resolved.iter().any(|e| {
            e.page.is_some_and(|first| (first..=e.last).contains(&page))
                && self.collection.records.get(e.index).is_some_and(|a| a.kind == Kind::Highlight)
        })
    }
    /// The saved entries are still loading or being checked for this layout
    /// (the bookmark button is dimmed meanwhile).
    pub fn checking(&self) -> bool {
        !self.ready || self.resolving
    }
    /// Entry `index`'s start text offset for generated page labels: its
    /// resolution's own when it has one, else the text map's batch by its
    /// start position.
    pub fn offset_of(&self, index: usize) -> Option<u64> {
        self.resolved
            .iter()
            .find(|e| e.index == index)
            .and_then(|e| e.offset)
            .or_else(|| self.collection.records.get(index).and_then(|a| self.offsets.get(&a.range.start.0).copied()))
    }
    /// The page of each saved entry in the current layout, by saved index;
    /// None while locating and for unresolved entries.
    pub fn pages(&self) -> Vec<Option<usize>> {
        let mut pages = vec![None; self.collection.records.len()];
        if !self.resolving {
            for e in &self.resolved {
                if let Some(p) = pages.get_mut(e.index) {
                    *p = e.page;
                }
            }
        }
        pages
    }
    /// The page of the entry `index` for `can_jump`'s question: its resolved
    /// page in this layout, when one is known.
    pub(in crate::screens::reader) fn pages_of(&self, index: usize) -> Option<usize> {
        self.resolved.iter().find(|e| e.index == index).and_then(|e| e.page)
    }
    /// When the saved highlight `index` can be adjusted in the reader: it
    /// resolved to a page in this layout, no layout is under way or due, and
    /// no check is running (taking a revision for the hide would make its
    /// reply look stale). `layout_busy` is the reader's live state.
    pub fn can_adjust(&self, index: usize, layout_busy: bool) -> bool {
        !layout_busy
            && !self.checking()
            && self.collection.records.get(index).is_some_and(|a| a.kind == Kind::Highlight)
            && self.pages_of(index).is_some()
    }
    /// The saved index of the record `id`, when it is still here.
    pub(in crate::screens::reader) fn adjust_index(&self, id: &str) -> Option<usize> {
        self.collection.records.iter().position(|a| a.id == id)
    }
    /// Entry indices in reading order; unresolved entries (and all entries,
    /// until a resolution completes) follow in saved order.
    pub fn ordered(&self) -> Vec<usize> {
        if self.resolved.len() == self.collection.records.len() {
            self.resolved.iter().map(|e| e.index).collect()
        } else {
            (0..self.collection.records.len()).collect()
        }
    }
}
