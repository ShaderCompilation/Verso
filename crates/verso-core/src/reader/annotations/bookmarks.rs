//! The page bookmarks: which a page has, and toggling them.

use super::*;

impl Annotations {
    /// The saved indices of the page bookmarks on `page` in the current
    /// layout. Empty while a resolution runs: pages are known only after it.
    pub fn bookmarks_on(&self, page: usize) -> Vec<usize> {
        self.bookmark_indices(page).collect()
    }
    fn bookmark_indices(&self, page: usize) -> impl Iterator<Item = usize> + '_ {
        let known = !self.resolving && self.resolved.len() == self.collection.records.len();
        self.resolved
            .iter()
            .filter(move |e| known && e.page == Some(page))
            .map(|e| e.index)
            .filter(|&i| self.collection.records.get(i).is_some_and(|a| a.kind == Kind::Bookmark))
    }
    /// Whether `page` shows the bookmark mark.
    pub fn bookmarked(&self, page: usize) -> bool {
        self.bookmark_indices(page).next().is_some()
    }
    /// True when a page's bookmark can be toggled now: the saved entries are
    /// loaded and resolved for this layout, and nothing is being saved.
    pub fn can_toggle(&self) -> bool {
        self.can_save() && !self.resolving && self.bookmark_request.is_none()
    }
    /// Toggles the bookmark on `page`. A page with bookmarks loses all of
    /// them, so one toggle clears what the page shows; when any has a note,
    /// that waits for `confirmed`. A page without one asks for its opening
    /// words. Toggling never re-renders a page: the mark is drawn over it.
    pub fn toggle_bookmark(
        &mut self,
        generation: u64,
        page: usize,
        confirmed: bool,
        worker: &Worker,
    ) -> Result<Toggle, EditError> {
        self.toggle_with(generation, page, confirmed, &mut |c| worker.send(c))
    }
    pub(super) fn toggle_with(
        &mut self,
        generation: u64,
        page: usize,
        confirmed: bool,
        send: &mut dyn FnMut(Command),
    ) -> Result<Toggle, EditError> {
        if !self.can_toggle() {
            return Err(EditError::NotReady);
        }
        let marks = self.bookmarks_on(page);
        if marks.is_empty() {
            self.bookmark_id += 1;
            let request = OpeningRequest { generation, page, id: self.bookmark_id };
            self.bookmark_request = Some((request, self.revision));
            send(Command::Opening(request));
            return Ok(Toggle::Requested);
        }
        if !confirmed && marks.iter().any(|&i| self.collection.records[i].note.is_some()) {
            return Ok(Toggle::Confirm);
        }
        self.capture_removal(generation, &marks);
        self.remove_resolved(&marks);
        self.save();
        self.quiet = true;
        Ok(Toggle::Removed)
    }
    /// Remembers the entries `indices` name, as they stand, for Undo.
    pub(super) fn capture_removal(&mut self, generation: u64, indices: &[usize]) {
        let entries: Vec<_> = indices
            .iter()
            .filter_map(|&index| {
                let record = self.collection.records.get(index)?.clone();
                let at = self.resolved.iter().position(|e| e.index == index)?;
                Some((index, record, at, self.resolved[at].clone()))
            })
            .collect();
        if !entries.is_empty() {
            self.removal = Some((generation, entries));
        }
    }
    /// Puts back the bookmarks the last removal took, at their saved places,
    /// and saves; false when there is nothing to restore. The resolution is
    /// kept when it still belongs to this layout and no check is running;
    /// otherwise a fresh one places the entries. A bookmark added since the
    /// removal keeps its own place.
    pub fn restore_removed(&mut self, generation: u64, worker: &Worker) -> bool {
        self.restore_removed_with(generation, &mut |c| worker.send(c))
    }
    pub(super) fn restore_removed_with(&mut self, generation: u64, send: &mut dyn FnMut(Command)) -> bool {
        let Some((removed_generation, entries)) = self.removal.take() else {
            return false;
        };
        let splice =
            removed_generation == generation && !self.resolving && self.resolved.len() == self.collection.records.len();
        let mut records: Vec<_> = entries.iter().map(|(index, record, ..)| (*index, record.clone())).collect();
        records.sort_unstable_by_key(|(index, _)| *index);
        for (index, record) in records {
            self.collection.restore(index, record);
            if splice {
                for e in &mut self.resolved {
                    if e.index >= index {
                        e.index += 1;
                    }
                }
            }
        }
        if splice {
            let mut placed: Vec<_> = entries.into_iter().map(|(_, _, at, resolved)| (at, resolved)).collect();
            placed.sort_unstable_by_key(|(at, _)| *at);
            let mut next = 0;
            for (at, resolved) in placed {
                // Entries added or removed since moved the place it had: it
                // still belongs among its own page's, in reading order.
                let first = self.resolved.iter().filter(|e| e.page.is_some_and(|p| Some(p) < resolved.page)).count();
                let here = self.resolved.iter().filter(|e| e.page == resolved.page).count();
                let at = at.clamp(first, first + here).max(next);
                next = at + 1;
                self.resolved.insert(at, resolved);
            }
        } else {
            self.resolve_with(generation, send);
        }
        self.save();
        true
    }
    /// Removes saved entries without a new resolution, keeping the resolved
    /// table in step: later indices shift down. Only for entries that are
    /// never painted (page bookmarks), so cached pages stay valid.
    pub(super) fn remove_resolved(&mut self, indices: &[usize]) {
        let mut indices = indices.to_vec();
        indices.sort_unstable_by(|a, b| b.cmp(a));
        indices.dedup();
        for i in indices {
            let id = self.collection.records[i].id.clone();
            self.collection.remove(&id);
            self.resolved.retain(|e| e.index != i);
            for e in &mut self.resolved {
                if e.index > i {
                    e.index -= 1;
                }
            }
        }
    }
    /// Adds the bookmark a toggle asked for, once its page's opening words
    /// arrive. Replies for another request, an older layout or an older
    /// resolution are dropped, and so is a page that gained a bookmark
    /// meanwhile. Returns what to tell the reader.
    pub fn receive_opening(
        &mut self,
        request: OpeningRequest,
        result: Result<Opening, String>,
        generation: u64,
        chapter: String,
    ) -> Option<Notice> {
        let (pending, revision) = self.bookmark_request?;
        if pending != request {
            return None;
        }
        self.bookmark_request = None;
        if request.generation != generation || revision != self.revision || self.resolving {
            return None;
        }
        let opening = match result {
            Ok(o) => o,
            Err(e) => return Some(Notice::BookmarkFailed(e)),
        };
        if !self.bookmarks_on(request.page).is_empty() {
            return None;
        }
        let none = Mark { style: Style::default(), color: Color::default() };
        let bookmark = self.record(Kind::Bookmark, none, opening.range, opening.text, chapter, "bookmark:");
        if let Err(e) = self.add(bookmark) {
            return Some(Notice::Edit(e));
        }
        self.quiet = true;
        // In reading order: the page start comes before anything starting on
        // the page, and unresolved entries stay last.
        let index = self.collection.records.len() - 1;
        let at =
            self.resolved.iter().position(|e| e.page.is_none_or(|p| p >= request.page)).unwrap_or(self.resolved.len());
        self.resolved
            .insert(at, Resolved { index, page: Some(request.page), last: request.page, offset: opening.offset });
        None
    }
}
