//! Adding, changing and removing entries.

use super::*;

impl Annotations {
    /// True when a new highlight or note can be saved now.
    pub fn can_save(&self) -> bool {
        self.ready && !self.pending
    }
    /// Adds a highlight (with any note) and starts saving it; the caller
    /// starts a fresh resolution. Nothing changes when saving can't start.
    pub fn add(&mut self, annotation: Annotation) -> Result<(), EditError> {
        if !self.can_save() {
            return Err(EditError::NotReady);
        }
        self.collection.add(annotation);
        self.save();
        Ok(())
    }
    /// Gives entry `index` a new note (`None` deletes it, keeping the
    /// highlight) and starts saving. The edit is a new record in the same
    /// place, so the current resolution stays valid. Ok(false): unchanged.
    pub fn set_note(&mut self, index: usize, note: Option<String>) -> Result<bool, EditError> {
        if !self.can_save() {
            return Err(EditError::NotReady);
        }
        let Some(old) = self.collection.records.get(index) else {
            return Err(EditError::Missing);
        };
        if old.note == note {
            return Ok(false);
        }
        let (id, new) = (old.id.clone(), old.with_note(note));
        self.collection.replace(&id, new);
        self.save();
        Ok(true)
    }
    /// Gives highlight `index` a new style and colour and starts saving. The
    /// edit is a new record in the same place (like `set_note`), but it
    /// changes what pages paint, so a fresh resolution starts and the book
    /// thread renders the highlight's pages again. Ok(false): unchanged.
    pub fn set_style(
        &mut self,
        index: usize,
        style: Style,
        color: Color,
        generation: u64,
        worker: &Worker,
    ) -> Result<bool, EditError> {
        self.set_style_with(index, style, color, generation, &mut |c| worker.send(c))
    }
    pub(super) fn set_style_with(
        &mut self,
        index: usize,
        style: Style,
        color: Color,
        generation: u64,
        send: &mut dyn FnMut(Command),
    ) -> Result<bool, EditError> {
        if !self.can_save() {
            return Err(EditError::NotReady);
        }
        let Some(old) = self.collection.records.get(index).filter(|a| a.kind == Kind::Highlight) else {
            return Err(EditError::Missing);
        };
        if (old.style, old.color) == (style, color) {
            return Ok(false);
        }
        let (id, new) = (old.id.clone(), old.with_style(style, color));
        self.collection.replace(&id, new);
        self.save();
        // The picked button is the confirmation; failures still show.
        self.quiet = true;
        self.resolve_with(generation, send);
        Ok(true)
    }
    /// Gives highlight `index` a new range, quotation and chapter, stamped with
    /// the open book's fingerprint, and starts saving and resolving. The edit
    /// is a new record in the same place, keeping note, style, colour,
    /// creation date and provenance. Ok(false): unchanged range.
    pub fn set_range(
        &mut self,
        index: usize,
        range: crate::document::TextRange,
        quotation: String,
        chapter: String,
        generation: u64,
        worker: &Worker,
    ) -> Result<bool, EditError> {
        self.set_range_with(index, range, quotation, chapter, generation, &mut |c| worker.send(c))
    }
    pub(super) fn set_range_with(
        &mut self,
        index: usize,
        range: crate::document::TextRange,
        quotation: String,
        chapter: String,
        generation: u64,
        send: &mut dyn FnMut(Command),
    ) -> Result<bool, EditError> {
        let highlight = |a: &&Annotation| a.kind == Kind::Highlight;
        // An unchanged Save ends quietly, even while a save is in flight.
        if self.collection.records.get(index).filter(highlight).is_some_and(|a| a.range == range) {
            return Ok(false);
        }
        if !self.can_save() {
            return Err(EditError::NotReady);
        }
        let Some(old) = self.collection.records.get(index).filter(highlight) else {
            return Err(EditError::Missing);
        };
        let fingerprint = self.fingerprint();
        let (id, new) = (old.id.clone(), old.with_range(range, quotation, chapter, &fingerprint));
        self.collection.replace(&id, new);
        self.save();
        self.resolve_with(generation, send);
        Ok(true)
    }
    /// Removes saved entry `index` and starts saving. A page bookmark leaves
    /// the resolution as it is (nothing painted changes, so no page is
    /// rendered again); a highlight, or any entry while a resolution runs,
    /// starts a fresh one.
    pub fn remove(&mut self, index: usize, generation: u64, worker: &Worker) -> bool {
        self.remove_with(index, generation, &mut |c| worker.send(c))
    }
    pub(super) fn remove_with(&mut self, index: usize, generation: u64, send: &mut dyn FnMut(Command)) -> bool {
        let Some(a) = self.collection.records.get(index) else { return false };
        if a.kind == Kind::Bookmark && !self.resolving && self.resolved.len() == self.collection.records.len() {
            // A page bookmark removal is undoable wherever it was asked for
            // (the page's toggle or Notes), so it is captured here too.
            self.capture_removal(generation, &[index]);
            self.remove_resolved(&[index]);
            self.save();
        } else {
            let id = a.id.clone();
            self.collection.remove(&id);
            self.save();
            self.resolve_with(generation, send);
        }
        true
    }
}
