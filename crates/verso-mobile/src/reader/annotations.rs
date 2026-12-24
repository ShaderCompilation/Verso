//! Highlights, notes, bookmarks and Markdown export for the phone reader, over
//! `verso_core::reader::annotations::Annotations` and `verso-annotations`.

use std::collections::HashMap;

use verso_core::annotations::mark::Mark;
use verso_core::annotations::{Kind, created_local};
use verso_core::document::thread::{Command, OpeningRequest, Page, Reply};
use verso_core::document::{Opening, Position, Selection, TextRange};
use verso_core::reader::annotations::{Notice, Toggle};
use verso_core::reader::chapter_title;
use verso_core::sync::service::Job as SyncJob;

use super::types::{AnnotationItem, AnnotationsSnapshot, BookmarkToggle, HighlightColor, HighlightStyle, ReaderEvent};
use super::{Phase, ReaderSession, Session};

/// Local wall-clock time to the minute; the core's Markdown export keeps seconds.
pub(crate) fn created_minute(created: &str) -> String {
    let local = created_local(created);
    let bytes = local.as_bytes();
    let shaped = local.is_ascii()
        && bytes.len() == 19
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b' '
        && bytes[13] == b':'
        && bytes[16] == b':';
    if shaped { local[..16].to_owned() } else { local }
}

fn clean_note(text: Option<&str>) -> Option<String> {
    verso_core::annotations::capped_note(text?)
}

/// A saved highlight whose range is being adjusted: the record's id, the
/// page its rects seed from, and whether the selection was asked for yet.
pub(super) struct Adjusting {
    pub(super) id: String,
    pub(super) page: usize,
    pub(super) seeded: bool,
}

impl ReaderSession {
    /// Applies an edit from Notes when this session has book `key` open:
    /// the reader is then the book's one writer. None when it hasn't, so the
    /// edit can be made elsewhere. Otherwise the replacement id (the old one
    /// when nothing changed, None for a removal) or why it wasn't made. The
    /// edit applies at once; its save is only started.
    pub(crate) fn notes_edit(
        &self,
        key: &str,
        id: &str,
        edit: &verso_core::annotations::notes::Edit,
    ) -> Option<Result<Option<String>, crate::notes::Refused>> {
        use crate::notes::{NotesEditFailure, Refused};
        use verso_core::annotations::notes::Edit;
        self.with("ReaderSession::notes_edit", |s| {
            if s.phase == Phase::Ended || s.book.annotation_id != key {
                return None;
            }
            if s.phase != Phase::Open || !s.annotations.ready {
                return Some(Err(Refused::Failed(NotesEditFailure::Busy)));
            }
            if s.annotations.pending {
                return Some(Err(Refused::Saving));
            }
            let missing = || Refused::Failed(NotesEditFailure::Missing);
            let Some(index) = s.annotations.adjust_index(id) else { return Some(Err(missing())) };
            let saved = match edit {
                Edit::Note(note) => s.set_annotation_note(id, note.clone()).map(Some),
                Edit::Style(style, color) => {
                    let record = &s.annotations.collection.records[index];
                    let (style, color) = (style.unwrap_or(record.style), color.unwrap_or(record.color));
                    s.set_highlight_style(id, style.into(), color.into()).map(Some)
                }
                Edit::Remove => s.delete_annotation(id).then_some(None),
            };
            Some(saved.ok_or_else(missing))
        })
        .ok()
        .flatten()
    }
}

impl Session {
    /// Hides one highlight from painted pages while its range is adjusted,
    /// or clears the hide. Takes a fresh paint revision and evicts the pages
    /// that held a highlight; while a resolution runs its reply renders them
    /// again, so the revision is left alone.
    pub(super) fn hide_annotation(&mut self, id: Option<String>, repaint: bool) {
        if self.annotations.hidden == id {
            return;
        }
        self.annotations.hidden = id.clone();
        if self.annotations.resolving {
            self.send(Command::Hide { id, revision: None });
            return;
        }
        self.annotations.revision += 1;
        let revision = self.annotations.revision;
        self.annotations.painted = revision;
        self.send(Command::Hide { id, revision: Some(revision) });
        let stale = |p: &Page| {
            p.annotation_revision != revision
                && (!p.annotations.is_empty() || !p.painted.is_empty() || self.annotations.highlighted(p.number))
        };
        self.cache.evict(stale);
        if repaint && self.phase == Phase::Open && !self.laying_out && self.pages > 0 {
            if self.cache.get(self.target.0, self.target.1).is_none() {
                self.request_target();
            } else {
                self.prefetch_settled();
            }
        }
    }

    /// Starts adjusting saved highlight `id`: hides its paint, jumps to its
    /// start page when another page is shown, and seeds a selection with its
    /// range (as soon as that page arrives). False when it can't start now.
    pub(super) fn begin_highlight_adjust(&mut self, id: &str) -> bool {
        if self.phase != Phase::Open || self.adjusting.is_some() || self.annotations.checking() || self.laying_out {
            return false;
        }
        let Some(index) = self.annotations.adjust_index(id) else { return false };
        if !self.annotations.can_adjust(index, self.laying_out) {
            return false;
        }
        let Some(page) = self.annotations.pages_of(index) else { return false };
        self.adjusting = Some(Adjusting { id: id.to_owned(), page, seeded: false });
        let shown = self.shown.as_ref().filter(|p| p.generation == self.cache.generation).map(|p| p.number);
        self.hide_annotation(Some(id.to_owned()), shown == Some(page));
        self.clear_selection_state();
        // Before the jump: one that lays the text out again ends the edit.
        self.events.push(ReaderEvent::HighlightAdjust { id: Some(id.to_owned()) });
        if shown == Some(page) {
            self.seed_pending_adjustment();
        } else if !self.go_to(page, 0, false) {
            self.cancel_highlight_adjust();
        }
        self.adjusting.is_some()
    }

    /// Seeds the adjustment waiting for its page (now shown) with the saved
    /// highlight's range and quotation, and asks for its rectangles.
    pub(super) fn seed_pending_adjustment(&mut self) {
        let Some(adjust) = &self.adjusting else { return };
        if adjust.seeded {
            return;
        }
        let Some(index) = self.annotations.adjust_index(&adjust.id) else { return };
        let Some(record) = self.annotations.collection.records.get(index).cloned() else { return };
        let (page, range, text) = (adjust.page, record.range.clone(), record.quotation.clone());
        if self.seed_adjust_selection(range, text, page)
            && let Some(adjust) = &mut self.adjusting
        {
            adjust.seeded = true;
        }
    }

    /// Saves the adjusted range as a new record (note, style, colour,
    /// creation date and provenance stay), or ends the edit when the range
    /// didn't change. False when there is no selection or saving can't start;
    /// the edit stays open so the selection isn't lost.
    pub(super) fn save_highlight_adjust(&mut self) -> bool {
        let Some(adjust) = self.adjusting.as_ref().map(|a| a.id.clone()) else { return false };
        let Some(selection) = self.selection.selected().cloned() else {
            self.cancel_highlight_adjust();
            return false;
        };
        if self.selection.unsettled() {
            // The quotation of a range still changing is the one before it.
            return false;
        }
        let Some(index) = self.annotations.adjust_index(&adjust) else {
            self.cancel_highlight_adjust();
            return false;
        };
        let chapter = chapter_title(&self.toc, selection.start_page).unwrap_or_default().into_owned();
        let generation = self.cache.generation;
        let result = self.thread.with_worker(|worker| {
            self.annotations.set_range(
                index,
                selection.range.clone(),
                selection.text.clone(),
                chapter,
                generation,
                worker,
            )
        });
        match result {
            Ok(_) => {
                self.end_highlight_adjust(true);
                true
            }
            Err(_) => false,
        }
    }

    /// Ends the adjustment without saving, clearing the hide.
    pub(super) fn cancel_highlight_adjust(&mut self) -> bool {
        self.end_highlight_adjust(true)
    }

    /// Ends the adjustment (after a save too): drops the selection, shows the
    /// highlight's paint again and restores facing pages. A relayout ending it
    /// passes `repaint` false, since it draws every page anyway.
    pub(super) fn end_highlight_adjust(&mut self, repaint: bool) -> bool {
        if !self.stop_adjusting(repaint) {
            return false;
        }
        self.clear_selection_state();
        if repaint && self.phase == Phase::Open && self.two_pages() != self.layout_two_pages {
            self.relayout();
        }
        true
    }

    /// Forgets the adjustment and unhides its highlight, leaving the selection.
    pub(super) fn stop_adjusting(&mut self, repaint: bool) -> bool {
        if self.adjusting.take().is_none() {
            return false;
        }
        self.hide_annotation(None, repaint);
        self.events.push(ReaderEvent::HighlightAdjust { id: None });
        true
    }

    /// Ends the adjustment of record `id`, which was just removed or replaced.
    fn end_adjustment_of(&mut self, id: &str) {
        if self.adjusting.as_ref().is_some_and(|adjust| adjust.id == id) {
            self.end_highlight_adjust(true);
        }
    }

    /// Another page than the one the adjustment waits for was shown: the
    /// reader went elsewhere, so there is nothing left to adjust.
    pub(super) fn drop_missed_adjustment(&mut self, shown: usize) {
        if self.adjusting.as_ref().is_some_and(|adjust| !adjust.seeded && adjust.page != shown) {
            self.end_highlight_adjust(true);
        }
    }

    /// Puts back the bookmarks the last plain removal took, at their saved
    /// places. A bookmark added since stays where it is. The save goes to the
    /// annotations worker as its own; a list read right after (Notes' Undo)
    /// waits for that save's committed count before reading again.
    pub(super) fn restore_removed_bookmark(&mut self) -> bool {
        if self.phase != Phase::Open {
            return false;
        }
        let generation = self.cache.generation;
        let restored = self.thread.with_worker(|worker| self.annotations.restore_removed(generation, worker));
        if restored {
            self.emit_annotations();
        }
        restored
    }
}

impl Session {
    /// The footer's label for a saved passage starting at `position`, when the
    /// open book's numbering can name its page (screen pages, publisher pages
    /// or generated book pages). None for an entry that isn't here or hasn't
    /// resolved in this layout yet.
    pub(super) fn passage_label(&self, position: &str) -> Option<String> {
        let index = self.annotations.collection.records.iter().position(|a| a.range.start.0 == position)?;
        self.annotation_label(index)
    }

    /// The footer's label for saved entry `index`'s start page.
    fn annotation_label(&self, index: usize) -> Option<String> {
        let page = self.annotations.pages_of(index)?;
        self.page_numbering().point_label(page, self.annotations.offset_of(index))
    }

    /// Current highlights and bookmarks in reading order (unresolved last).
    pub(super) fn annotations_snapshot(&self) -> AnnotationsSnapshot {
        let numbering = self.page_numbering();
        let mut resolved_pages: HashMap<usize, (Option<u32>, Option<u32>)> = HashMap::new();
        let mut bookmarked_pages = Vec::new();
        let resolving = self.annotations.resolving || self.laying_out;
        if !resolving {
            for entry in &self.annotations.resolved {
                let page = entry.page.map(|p| p as u32);
                let last = entry.page.map(|_| entry.last as u32);
                resolved_pages.insert(entry.index, (page, last));
                if let Some(p) = page
                    && self.annotations.collection.records.get(entry.index).is_some_and(|a| a.kind == Kind::Bookmark)
                {
                    bookmarked_pages.push(p);
                }
            }
        }
        bookmarked_pages.sort_unstable();
        bookmarked_pages.dedup();

        let items = self
            .annotations
            .ordered()
            .into_iter()
            .filter_map(|i| {
                let a = self.annotations.collection.records.get(i)?;
                let (page, last_page) = resolved_pages.get(&i).copied().unwrap_or((None, None));
                // The footer's numbering names the entry's pages: its start's
                // text offset labels a generated book page; a publisher map
                // or screen pages need no offset.
                let page_label = page.and_then(|p| numbering.point_label(p as usize, self.annotations.offset_of(i)));
                let last_page_label = last_page
                    .filter(|last| Some(*last) != page)
                    .and_then(|last| numbering.point_label(last as usize, None));
                Some(AnnotationItem {
                    id: a.id.clone(),
                    kind: a.kind.into(),
                    style: a.style.into(),
                    color: a.color.into(),
                    quotation: a.quotation.clone(),
                    note: a.note.clone(),
                    chapter: a.chapter.clone(),
                    created: created_minute(&a.created),
                    page,
                    last_page,
                    page_label,
                    last_page_label,
                    start_position: a.range.start.0.clone(),
                    end_position: a.range.end.0.clone(),
                })
            })
            .collect();

        AnnotationsSnapshot {
            generation: self.cache.generation,
            ready: self.annotations.ready,
            resolving,
            items,
            bookmarked_pages,
            can_export: self.annotations.can_export(),
        }
    }

    pub(super) fn emit_annotations(&mut self) {
        let annotations = self.annotations_snapshot();
        self.events.push(ReaderEvent::Annotations { annotations });
    }

    pub(super) fn resolve_annotations(&mut self) {
        let generation = self.cache.generation;
        self.thread.with_worker(|worker| self.annotations.resolve(generation, worker));
    }

    /// Drains replies from `verso-annotations`, notifies sync after durable
    /// saves (`Job::Annotated`), and emits events for load/save/export.
    pub(super) fn receive_annotations(&mut self) {
        let was_ready = self.annotations.ready;
        let before_selection = self.selection_snapshot();
        let generation = self.cache.generation;
        let Some(notices) = self.thread.with_worker(|worker| self.annotations.drain(generation, worker)) else {
            return;
        };
        if std::mem::take(&mut self.annotations.saved) {
            self.store.sync().send(SyncJob::Annotated { book: self.book.id.clone() });
            self.events.push(ReaderEvent::AnnotationsSaved);
        }
        for notice in notices {
            match notice {
                Notice::LoadFailed(detail) => self.events.push(ReaderEvent::AnnotationsLoadFailed { detail }),
                Notice::SaveFailed(detail) => self.events.push(ReaderEvent::AnnotationsSaveFailed { detail }),
                Notice::BookmarkFailed(detail) => self.events.push(ReaderEvent::BookmarkFailed { detail }),
                Notice::Saved | Notice::SavedAfterRetry | Notice::Edit(_) => {}
            }
        }
        if let Some(result) = self.annotations.export_result.take() {
            match result {
                Ok(path) => {
                    self.events.push(ReaderEvent::AnnotationsExported { path: path.display().to_string() });
                }
                Err(detail) => self.events.push(ReaderEvent::AnnotationsExportFailed { detail }),
            }
        }
        if !was_ready && self.annotations.ready {
            self.emit_annotations();
        }
        if self.selection_snapshot() != before_selection {
            self.emit_selection();
        }
    }

    /// Applies `Reply::Resolved` from the book thread: evicts cached pages
    /// whose highlight paint changed and requests the target / neighbours again.
    pub(super) fn receive_resolved(&mut self, reply: Reply) {
        let Reply::Resolved { generation, preview, revision, .. } = &reply else { return };
        if *generation != self.cache.generation || *preview || *revision != self.annotations.revision {
            return;
        }
        if !self.annotations.receive(reply) {
            return;
        }
        let _ = std::mem::take(&mut self.annotations.removed);
        let annotations = &self.annotations;
        let stale = |p: &Page| {
            p.annotation_revision != annotations.painted
                && (!p.annotations.is_empty() || !p.painted.is_empty() || annotations.highlighted(p.number))
        };
        self.cache.evict(stale);
        if !self.laying_out && self.pages > 0 {
            if self.cache.get(self.target.0, self.target.1).is_none() {
                self.request_target();
            } else {
                self.prefetch_settled();
            }
        }
        self.emit_annotations();
    }

    /// Applies `Reply::Opening` from the book thread for a pending bookmark toggle.
    pub(super) fn receive_opening(&mut self, request: OpeningRequest, result: Result<Opening, String>) {
        let before = self.annotations.collection.records.len();
        let chapter = chapter_title(&self.toc, request.page).unwrap_or_default().into_owned();
        if let Some(Notice::BookmarkFailed(detail)) =
            self.annotations.receive_opening(request, result, self.cache.generation, chapter)
        {
            self.events.push(ReaderEvent::BookmarkFailed { detail });
        }
        if self.annotations.collection.records.len() != before {
            self.emit_annotations();
        }
    }

    /// Creates and saves a highlight from a resolved `Selection` (used directly
    /// by selection-with-handles and by `add_highlight`). Returns the new
    /// record's id, or `None` when annotations aren't ready to save.
    pub(super) fn create_highlight_from_selection(
        &mut self,
        selection: &Selection,
        style: HighlightStyle,
        color: HighlightColor,
        note: Option<String>,
    ) -> Option<String> {
        if self.phase != Phase::Open || !self.annotations.can_save() {
            return None;
        }
        let chapter = chapter_title(&self.toc, selection.start_page).unwrap_or_default().into_owned();
        let mark = Mark { style: style.into(), color: color.into() };
        let mut annotation = self.annotations.draft(selection, mark, chapter)?;
        annotation.note = clean_note(note.as_deref());
        let id = annotation.id.clone();
        let start = annotation.range.start.0.clone();
        self.annotations.add(annotation).ok()?;
        if let Some(offset) = selection.offset {
            self.annotations.offsets.insert(start, offset);
        }
        self.resolve_annotations();
        self.emit_annotations();
        Some(id)
    }

    /// Creates a highlight from explicit start/end positions and quotation.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_highlight(
        &mut self,
        start_position: String,
        end_position: String,
        quotation: String,
        start_page: u32,
        style: HighlightStyle,
        color: HighlightColor,
        note: Option<String>,
    ) -> Option<String> {
        if start_position.is_empty() || end_position.is_empty() {
            return None;
        }
        let selection = Selection {
            range: TextRange { start: Position(start_position), end: Position(end_position) },
            text: quotation,
            rects: Vec::new(),
            start_page: start_page as usize,
            end_page: start_page as usize,
            start_visible: true,
            end_visible: true,
            start_rtl: false,
            end_rtl: false,
            context: None,
            offset: None,
        };
        self.create_highlight_from_selection(&selection, style, color, note)
    }

    /// Replaces the note on annotation `id` (`None` or blank removes the note).
    /// Returns the replacement record's id (or `id` if unchanged), or `None`
    /// when not ready or `id` is missing.
    pub(super) fn set_annotation_note(&mut self, id: &str, note: Option<String>) -> Option<String> {
        if self.phase != Phase::Open {
            return None;
        }
        let index = self.annotations.adjust_index(id)?;
        let note = clean_note(note.as_deref());
        match self.annotations.set_note(index, note) {
            Ok(true) => {
                let new_id = self.annotations.collection.records.get(index)?.id.clone();
                self.end_adjustment_of(id);
                self.emit_annotations();
                Some(new_id)
            }
            Ok(false) => Some(id.to_owned()),
            Err(_) => None,
        }
    }

    /// Replaces the style and colour on highlight `id`, repainting its pages.
    /// Returns the replacement record's id (or `id` if unchanged), or `None`
    /// when not ready or `id` is missing / not a highlight.
    pub(super) fn set_highlight_style(
        &mut self,
        id: &str,
        style: HighlightStyle,
        color: HighlightColor,
    ) -> Option<String> {
        if self.phase != Phase::Open {
            return None;
        }
        let index = self.annotations.adjust_index(id)?;
        let generation = self.cache.generation;
        let result = self
            .thread
            .with_worker(|worker| self.annotations.set_style(index, style.into(), color.into(), generation, worker));
        match result {
            Ok(true) => {
                let new_id = self.annotations.collection.records.get(index)?.id.clone();
                self.end_adjustment_of(id);
                self.emit_annotations();
                Some(new_id)
            }
            Ok(false) => Some(id.to_owned()),
            Err(_) => None,
        }
    }

    /// Removes annotation `id` (highlight or bookmark) and saves.
    pub(super) fn delete_annotation(&mut self, id: &str) -> bool {
        if self.phase != Phase::Open || !self.annotations.can_save() {
            return false;
        }
        let Some(index) = self.annotations.adjust_index(id) else {
            return false;
        };
        let generation = self.cache.generation;
        let removed = self.thread.with_worker(|worker| self.annotations.remove(index, generation, worker));
        if removed {
            self.end_adjustment_of(id);
            self.emit_annotations();
        }
        removed
    }

    /// Toggles the page bookmark on `page` (or the current page when `None`).
    pub(super) fn toggle_bookmark(&mut self, page: Option<u32>, confirmed: bool) -> BookmarkToggle {
        if self.phase != Phase::Open || self.laying_out || self.pages == 0 {
            return BookmarkToggle::NotReady;
        }
        let current = self.cache.generation;
        let page = match page {
            Some(p) if (p as usize) < self.pages => p as usize,
            Some(_) => return BookmarkToggle::NotReady,
            None => {
                if let Some(shown) = self.shown.as_ref().filter(|p| p.generation == current) {
                    shown.number
                } else if let Some((_, p, _)) = self.announced.filter(|(g, ..)| *g == current) {
                    p
                } else {
                    return BookmarkToggle::NotReady;
                }
            }
        };
        let result =
            self.thread.with_worker(|worker| self.annotations.toggle_bookmark(current, page, confirmed, worker));
        match result {
            Ok(Toggle::Requested) => BookmarkToggle::Requested,
            Ok(Toggle::Removed) => {
                self.emit_annotations();
                BookmarkToggle::Removed
            }
            Ok(Toggle::Confirm) => BookmarkToggle::ConfirmNote,
            Err(_) => BookmarkToggle::NotReady,
        }
    }

    /// Book title and author for Markdown export: library metadata, then the
    /// opened document's, then the file name.
    fn export_names(&self) -> (String, String) {
        let book = self.annotations.service.as_ref().map(|w| &w.book);
        let pick = |a: Option<&String>, b: &String| a.filter(|s| !s.trim().is_empty()).unwrap_or(b).clone();
        let mut title = pick(book.map(|b| &b.metadata.title), &self.metadata.title);
        if title.trim().is_empty() {
            title = book.and_then(|b| b.path.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        }
        (title, pick(book.map(|b| &b.metadata.authors), &self.metadata.authors))
    }

    /// Writes the book's annotations as Markdown on the annotations I/O thread.
    pub(super) fn export_annotations(&mut self) -> bool {
        if self.phase != Phase::Open {
            return false;
        }
        let (title, author) = self.export_names();
        self.annotations.export(title, author, self.pages, &self.page_map)
    }

    /// Retries a failed annotation save.
    pub(super) fn retry_annotation_save(&mut self) -> bool {
        if self.phase != Phase::Open
            || !self.annotations.ready
            || self.annotations.save_error.is_none()
            || self.annotations.pending
        {
            return false;
        }
        self.annotations.save();
        true
    }
}
