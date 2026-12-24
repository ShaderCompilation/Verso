//! The end of the book: going forward from it, reading on into notes left out
//! of progress, and taking a finish back.
//!
//! The rules of what finishes a book are `verso_core::reader::status`'s. Here:
//!
//! - **Marking.** Reading forward onto the last counted page marks the book
//!   once that page is presented; on a fixed page that is its last step, and in
//!   Continuous the end of the last page, not a part of it showing. The move
//!   that brought the page decides (`Session::forward`, `FixedState::advance`),
//!   not its number: jumps, Return and panning never mark, nor do turns in the
//!   pages after the last counted one.
//! - **Advancing.** Going forward from there marks the book if that didn't, and
//!   sends one `EndReached`. An advance before the last page is on the screen
//!   only lets it show. From the book's very last page, past the counted end,
//!   it only opens Finish for a book already finished: reading the notes
//!   doesn't finish it.

use verso_core::document::Position;
use verso_core::store::position::Status;

use super::types::{FinishUndo, ReaderEvent};
use super::{Phase, Session};

impl Session {
    /// Whether `page` is the last counted one or the book's last. The user
    /// guide is never finished, so it has no end.
    pub(super) fn ends_at(&self, page: usize) -> bool {
        !verso_core::guide::is(&self.book.id)
            && (page == self.hidden.last_main_page(self.pages) || page + 1 >= self.pages)
    }

    /// A forward turn from the end. Always false, as no page follows.
    pub(super) fn advance_past_end(&mut self, now: u64) -> bool {
        let shown = self
            .shown
            .as_ref()
            .is_some_and(|page| page.generation == self.cache.generation && (page.number, page.part) == self.target);
        if shown && self.ends_at(self.target.0) && (!self.fixed || self.fixed_end_drawn()) {
            self.reach_end(now);
        }
        false
    }

    /// Marks the book unless it is already, and asks for the finish screen.
    /// Past the last counted page it never marks, so a book that isn't
    /// finished stays where it is.
    pub(super) fn reach_end(&mut self, now: u64) {
        let last = self.hidden.last_main_page(self.pages);
        if self.target.0 > last && (!self.status.finished() || self.status.rereading()) {
            return;
        }
        self.status.end_opened();
        let status = self.status.presented(self.shown.as_deref(), last, &self.book.id, now);
        self.change_status(status);
        let notes_follow = self.target.0 <= last && self.notes_follow();
        self.events.push(ReaderEvent::EndReached { notes_follow });
    }

    /// Hands a status change to the position writer, and tells Kotlin of a finish.
    pub(super) fn change_status(&mut self, status: Option<Status>) {
        let (Some(status), Some(writer)) = (status, &self.writer) else { return };
        writer.status(status);
        if matches!(status, Status::Finished(_))
            && let Some(finish) = self.status.finish()
        {
            let undo = FinishUndo {
                book_id: self.book.id.clone(),
                finished_at: finish.finished_at,
                reread_since: finish.reread_since,
            };
            self.events.push(ReaderEvent::Finished { undo });
        }
    }

    /// Whether pages left out of progress follow the last counted one.
    fn notes_follow(&self) -> bool {
        !self.fixed && self.hidden.last_main_page(self.pages) + 1 < self.pages
    }

    /// Goes to the first page after the counted end. A jump rather than a
    /// turn, so that it can't finish the book again.
    pub(super) fn continue_to_notes(&mut self) -> bool {
        self.reader_moves(false);
        self.laid_out() && self.notes_follow() && self.go_to(self.hidden.last_main_page(self.pages) + 1, 0, false)
    }

    /// Read this finished book again from its beginning: the book opens, or
    /// goes back, to its first page, and the re-read is recorded once that
    /// page reaches the screen. False when the session has ended.
    pub(super) fn start_reread(&mut self) -> bool {
        if self.phase == Phase::Ended {
            return false;
        }
        self.reader_moves(true);
        self.reread_start = true;
        // The saved state isn't read yet: `open` starts the book at its beginning.
        if self.phase == Phase::Loading {
            return true;
        }
        if self.announced.is_none() {
            // Still opening: it opens again at the beginning instead.
            self.anchor = Position::default();
            self.anchor_progress = 0;
            self.pending_jump = None;
            self.relayout();
            return true;
        }
        if !self.laid_out() {
            // The layout under way lands there.
            self.pending_jump = None;
            self.pending_page = Some(0);
            return true;
        }
        // On screen: back to the first page; the re-read follows it.
        self.go_to_progress(0)
    }

    /// Takes back the latest finish alone, in order with the pending saves.
    pub(super) fn undo_finish(&mut self, now: u64) -> bool {
        if self.phase != Phase::Open || self.writer.is_none() {
            return false;
        }
        let status = self.status.take_back(now);
        self.change_status(status);
        status.is_some()
    }
}
