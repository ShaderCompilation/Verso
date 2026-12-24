//! Counted progress: the book's leave-notes-out switch and Contents
//! exclusions, the counted-page view they change, and saving both per book.
//! Fixed pages (PDFs and comics) have no exclusions.

use std::collections::HashSet;

use verso_core::reader::contents;
use verso_core::reader::hidden::PageNumber;
use verso_core::reader::hidden::{Laid, hides_all, left_out};
use verso_core::store::HiddenSection;

use super::types::{ContentsEntry, ExclusionChange, ReaderContents, ReaderEvent};
use super::{Phase, Session};

impl Session {
    pub(super) fn laid(&self) -> Laid<'_> {
        Laid {
            toc: &self.toc,
            text: self.text.as_deref(),
            flows: &self.flows,
            starts: &self.starts,
            pages: self.pages,
            columns: self.columns as usize,
            fixed: self.fixed,
        }
    }

    /// Whether this book has marked non-linear notes to leave out.
    pub(super) fn hide_notes_available(&self) -> bool {
        !self.fixed && self.text.as_ref().is_some_and(|t| t.has_non_linear_flows)
    }

    /// Whether marked notes are left out now: the book's own choice, else the
    /// phone's default. Fixed pages never leave anything out.
    pub(super) fn effective_hide_notes(&self) -> bool {
        !self.fixed && self.hide_notes.unwrap_or(self.hide_notes_default)
    }

    /// Works out again what progress leaves out; true when it changed. Entries
    /// that no longer resolve are dropped and saved with the next position.
    pub(super) fn rebuild_hidden(&mut self) -> bool {
        let laid = self.laid();
        let (hidden, pruned) = left_out(self.effective_hide_notes(), &self.hidden_sections, &laid);
        if let Some(kept) = pruned {
            self.hidden_sections = kept;
            self.sections_pruned = true;
        }
        let changed = self.hidden != hidden;
        self.hidden = hidden;
        changed
    }

    /// Tells Kotlin the table of contents as counted progress now sees it.
    pub(super) fn announce_contents(&mut self) {
        let (parent, has_children, _) = contents::tree(&self.toc);
        let listed: HashSet<(&str, usize)> =
            self.hidden_sections.iter().map(|s| (s.position.as_str(), s.level)).collect();
        let entries = {
            let numbering = self.page_numbering();
            let text = self.text.as_deref();
            self.toc
                .iter()
                .enumerate()
                .map(|(i, entry)| ContentsEntry {
                    title: entry.title.clone(),
                    level: entry.level as u32,
                    page: entry.page as u32,
                    position: entry.position.0.clone(),
                    parent: parent[i].map(|p| p as u32),
                    has_children: has_children[i],
                    label: numbering
                        .point_label(entry.page, text.and_then(|t| t.starts.get(&entry.position.0).copied()))
                        .unwrap_or_default(),
                    left_out: !self.fixed && listed.contains(&(entry.position.0.as_str(), entry.level)),
                    counted: !matches!(self.hidden.page_number(entry.page), PageNumber::Hidden { .. }),
                })
                .collect()
        };
        let contents = ReaderContents {
            generation: self.cache.generation,
            pending: self.contents_pending,
            entries,
            main_pages: self.hidden.main_total(self.pages) as u32,
            hide_notes: self.effective_hide_notes(),
            hide_notes_available: self.hide_notes_available(),
        };
        self.events.push(ReaderEvent::Contents { contents });
    }

    /// The contents or text offsets arrived: with something left out, main
    /// progress changes for the page already shown, so its save is owed again.
    pub(super) fn recount(&mut self) {
        let available_before = self.hide_notes_available();
        self.recount_from(available_before);
    }

    /// `recount` for a reply that changed the hidden model's inputs before
    /// calling in (the text map, which can make marked notes available).
    pub(super) fn recount_from(&mut self, available_before: bool) {
        let sections_before = self.hidden_sections.clone();
        let main_before = self.hidden.main_total(self.pages);
        let hide_before = self.effective_hide_notes();
        let changed = self.rebuild_hidden();
        let sections_changed = sections_before != self.hidden_sections;
        if changed || self.sections_pruned {
            self.save_pending |= self.shown.is_some();
        }
        if self.laying_out {
            return;
        }
        let main_changed = main_before != self.hidden.main_total(self.pages);
        if main_changed {
            self.announce_layout();
        }
        if changed
            || sections_changed
            || main_changed
            || available_before != self.hide_notes_available()
            || hide_before != self.effective_hide_notes()
        {
            self.announce_contents();
        }
        if changed {
            if let Some(page) = self.cache.get(self.target.0, self.target.1) {
                let described = self.describe(&page);
                self.events.push(ReaderEvent::Page { page: described });
                self.emit_chrome_for(&page);
            }
            self.prefetch_settled();
        } else if main_changed {
            self.emit_chrome();
        }
    }

    /// Sets this book's leave-notes-out switch and saves it with the book.
    /// Refused when turning it on would leave no page counting toward progress.
    pub(super) fn set_hide_notes(&mut self, on: bool) -> ExclusionChange {
        if self.phase != Phase::Open || !self.hide_notes_available() {
            return ExclusionChange::Unavailable;
        }
        if self.effective_hide_notes() == on {
            return ExclusionChange::Unchanged;
        }
        if on && hides_all(true, &self.hidden_sections, &self.laid()) {
            return ExclusionChange::RefusedLast;
        }
        self.hide_notes = Some(on);
        if let Some(writer) = &self.writer {
            writer.save_hide_notes(on);
        }
        let main_before = self.hidden.main_total(self.pages);
        let changed = self.rebuild_hidden();
        self.exclusion_changed(changed, main_before);
        ExclusionChange::Changed
    }

    /// Leaves a Contents entry out of progress (`left_out`) or counts it in
    /// again, saving the book's list. Refused when leaving it out would leave
    /// no page counting toward progress.
    pub(super) fn set_section_left_out(&mut self, position: String, level: u32, left_out: bool) -> ExclusionChange {
        if self.phase != Phase::Open || self.fixed {
            return ExclusionChange::Unavailable;
        }
        let section = HiddenSection { position, level: level as usize };
        if self.hidden_sections.contains(&section) == left_out {
            return ExclusionChange::Unchanged;
        }
        if left_out {
            let resolves = !section.position.is_empty()
                && self.toc.iter().any(|e| e.position.0 == section.position && e.level == section.level)
                && self.text.as_ref().is_none_or(|t| t.length == 0 || t.starts.contains_key(&section.position));
            if !resolves {
                return ExclusionChange::Unavailable;
            }
            let mut candidate = self.hidden_sections.clone();
            candidate.push(section.clone());
            if hides_all(self.effective_hide_notes(), &candidate, &self.laid()) {
                return ExclusionChange::RefusedLast;
            }
        }
        if left_out {
            self.hidden_sections.push(section);
        } else {
            self.hidden_sections.retain(|s| s != &section);
        }
        if let Some(writer) = &self.writer {
            writer.save_hidden_sections(self.hidden_sections.clone());
        }
        self.sections_pruned = false;
        let main_before = self.hidden.main_total(self.pages);
        let changed = self.rebuild_hidden();
        self.exclusion_changed(changed, main_before);
        ExclusionChange::Changed
    }

    pub(super) fn exclusion_changed(&mut self, hidden_changed: bool, main_before: usize) {
        if hidden_changed || self.sections_pruned {
            self.save_pending |= self.shown.is_some();
        }
        if self.laying_out {
            return;
        }
        if main_before != self.hidden.main_total(self.pages) {
            self.announce_layout();
        }
        self.announce_contents();
        if hidden_changed {
            if let Some(page) = self.cache.get(self.target.0, self.target.1) {
                let described = self.describe(&page);
                self.events.push(ReaderEvent::Page { page: described });
                self.emit_chrome_for(&page);
            }
            self.prefetch_settled();
        } else if main_before != self.hidden.main_total(self.pages) {
            self.emit_chrome();
        }
    }
}
