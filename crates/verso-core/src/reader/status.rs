//! The book's reading status as the reader changes it. A forward turn onto
//! the last main page (or past it, to a hidden page) finishes the book, as
//! does the end-of-book sheet; the session's first forward turn elsewhere
//! starts a re-read of a finished book or resumes a did-not-finish one,
//! unless the book was finished this session; *Undo* on the sheet unfinishes
//! it. Jumps never change it, nor do turns inside the hidden pages after the
//! last main one (the callers leave those out), and the user guide is never
//! finished (`crate::guide`).
//!
//! A change waits for its page or sheet to reach the screen, like the
//! page's position: a sleep or close before then must not save "finished"
//! over a place the reader never saw. The reader notes it (`turned`,
//! `end_opened`) and takes it once presented (`presented`); each change
//! goes to the position writer.
use crate::document::thread::Page;
use crate::guide;
use crate::store::position::Status;
use crate::store::{BookState, FinishUndo};

/// A status change waiting for the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Waiting {
    /// The page being shown came by a forward turn.
    TurnedForward,
    /// The end sheet opened.
    End,
    /// The app asked to read this book again: the page shown starts the re-read.
    Reread,
}

#[derive(Default)]
pub struct ReadStatus {
    finished: bool,
    rereading: bool,
    did_not_finish: bool,
    /// When the status last changed: for a re-read, when the book was finished.
    since: u64,
    /// This session's latest finish, for `take_back`.
    finish: Option<FinishUndo>,
    /// A forward turn was shown this session, or the book was finished in it.
    turned_forward: bool,
    waiting: Option<Waiting>,
}
impl ReadStatus {
    /// The status this open loaded.
    pub fn opened(saved: &BookState) -> Self {
        Self {
            finished: saved.finished,
            rereading: saved.finished && saved.rereading,
            did_not_finish: saved.did_not_finish && !saved.finished,
            since: saved.status_at,
            ..Self::default()
        }
    }
    pub fn finished(&self) -> bool {
        self.finished
    }
    pub fn rereading(&self) -> bool {
        self.rereading
    }
    /// A page is being shown, by a forward turn or not; it replaces a change
    /// still waiting.
    pub fn turned(&mut self, forward: bool) {
        self.waiting = forward.then_some(Waiting::TurnedForward);
    }
    /// The end sheet is opening.
    pub fn end_opened(&mut self) {
        self.waiting = Some(Waiting::End);
    }
    /// The app asked to read this finished book again: the first page shown
    /// afterwards starts the re-read, as this session's first forward turn
    /// would. A page at the book's end is no re-read and starts none.
    pub fn reread(&mut self) {
        self.waiting = Some(Waiting::Reread);
    }
    /// The change for what reached the screen: `shown` the page on it,
    /// `last_main` the last main page, `id` the book's, `now` Unix seconds.
    pub fn presented(&mut self, shown: Option<&Page>, last_main: usize, id: &str, now: u64) -> Option<Status> {
        match self.waiting.take()? {
            Waiting::TurnedForward => {
                let page = shown?;
                self.turned_forward_onto(page.number, page.part + 1 >= page.parts, last_main, id, now)
            }
            Waiting::End => self.mark_finished(id, now),
            Waiting::Reread => {
                let page = shown?;
                // Whatever turns came before, this page counts as the first
                // one, so a page before the end starts the re-read.
                self.turned_forward = false;
                self.turned_forward_onto(page.number, page.part + 1 >= page.parts, last_main, id, now)
            }
        }
    }
    /// A forward turn showed `page` (`last_part`: its last part). Onto the
    /// last part of the last main page, or a hidden page after it, it
    /// finishes the book; the session's first one elsewhere in a finished
    /// book starts a re-read, and in a did-not-finish book resumes it.
    pub fn turned_forward_onto(
        &mut self,
        page: usize,
        last_part: bool,
        last_main: usize,
        id: &str,
        now: u64,
    ) -> Option<Status> {
        let first = !std::mem::replace(&mut self.turned_forward, true);
        if page > last_main || page == last_main && last_part {
            self.mark_finished(id, now)
        } else if first && self.finished && !self.rereading {
            self.rereading = true;
            Some(Status::Rereading)
        } else if first && self.did_not_finish {
            self.did_not_finish = false;
            Some(Status::Resumed(now))
        } else {
            None
        }
    }
    /// Finishes the book, unless it already is (and isn't being re-read)
    /// or is the user guide.
    fn mark_finished(&mut self, id: &str, now: u64) -> Option<Status> {
        if self.finished && !self.rereading || guide::is(id) {
            return None;
        }
        self.finish = Some(FinishUndo { finished_at: now, reread_since: self.rereading.then_some(self.since) });
        self.since = now;
        self.finished = true;
        self.rereading = false;
        self.did_not_finish = false;
        // Paging back and on again after a jump to the end isn't a re-read.
        self.turned_forward = true;
        Some(Status::Finished(now))
    }
    /// *Undo* on the end sheet: the book is unfinished.
    pub fn undo(&mut self, now: u64) -> Status {
        *self = Self { turned_forward: self.turned_forward, ..Self::default() };
        Status::Unfinished(now)
    }
    /// This session's latest finish, until it is taken back.
    pub fn finish(&self) -> Option<FinishUndo> {
        self.finish
    }
    /// Takes back the latest finish alone (the phone's *Mark unfinished*): a
    /// re-read this session finished goes on as one, unlike after `undo`. A
    /// finish from an earlier session is simply undone. None when the book
    /// isn't finished.
    pub fn take_back(&mut self, now: u64) -> Option<Status> {
        if !self.finished || self.rereading {
            return None;
        }
        let Some(finish) = self.finish.take() else { return Some(self.undo(now)) };
        self.finished = finish.reread_since.is_some();
        self.rereading = self.finished;
        self.since = finish.reread_since.unwrap_or(now);
        Some(Status::Undone(finish, now))
    }
    /// Sleep drops the end sheet, so its change goes too; a forward turn's
    /// stays and is sent when its page shows after wake.
    pub fn sleep(&mut self) {
        self.waiting.take_if(|w| *w == Waiting::End);
    }
    /// Close: nothing was presented, so nothing is sent; a reopen derives it
    /// again.
    pub fn close(&mut self) {
        self.waiting = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pdf_is_finished_only_by_turning_onto_the_last_part_of_the_last_page() {
        let mut status = ReadStatus::default();
        assert_eq!(status.turned_forward_onto(4, false, 4, "book", 7), None);
        assert!(!status.finished());
        assert_eq!(status.turned_forward_onto(4, true, 4, "book", 7), Some(Status::Finished(7)));
        assert!(status.finished());
    }

    #[test]
    fn turning_back_and_on_after_finishing_from_a_jump_starts_no_reread() {
        let mut status = ReadStatus::default();
        status.end_opened();
        assert_eq!(status.presented(None, 4, "book", 7), Some(Status::Finished(7)));
        assert_eq!(status.turned_forward_onto(3, true, 4, "book", 8), None);
        assert!(!status.rereading());
    }

    #[test]
    fn taking_back_a_finish_leaves_an_earlier_one_and_its_reread() {
        let saved = BookState { finished: true, status_at: 100, ..Default::default() };
        let mut status = ReadStatus::opened(&saved);
        assert_eq!(status.turned_forward_onto(3, true, 4, "book", 200), Some(Status::Rereading));
        assert_eq!(status.take_back(250), None, "a re-read isn't finished yet");
        assert_eq!(status.turned_forward_onto(4, true, 4, "book", 300), Some(Status::Finished(300)));
        let finish = FinishUndo { finished_at: 300, reread_since: Some(100) };
        assert_eq!(status.take_back(400), Some(Status::Undone(finish, 400)));
        assert!(status.finished() && status.rereading());
        // Finished again, it can be taken back again, to the same re-read.
        assert_eq!(status.turned_forward_onto(4, true, 4, "book", 500), Some(Status::Finished(500)));
        assert_eq!(status.finish(), Some(FinishUndo { finished_at: 500, reread_since: Some(100) }));
        // One finished before this session has nothing to go back to.
        let mut earlier = ReadStatus::opened(&saved);
        assert_eq!(earlier.take_back(400), Some(Status::Unfinished(400)));
        assert!(!earlier.finished());
    }

    #[test]
    fn opening_or_cancelled_pages_keep_given_up_until_a_forward_page_is_presented() {
        let saved = BookState { did_not_finish: true, ..Default::default() };
        let mut status = ReadStatus::opened(&saved);
        status.turned(false);
        assert_eq!(status.presented(None, 5, "book", 10), None);
        status.turned(true);
        status.turned(false);
        assert_eq!(status.presented(None, 5, "book", 10), None);

        let page = Page {
            generation: 1,
            number: 0,
            part: 0,
            parts: 1,
            color: crate::gfx::ColorMode::Gray8,
            pixels: vec![0; 1].into(),
            position: crate::document::Position::default(),
            progress: 0,
            offset: None,
            images: false,
            panels: false,
            grid: false,
            part_at: None,
            annotation_revision: 0,
            contrast: 0,
            hinting: Default::default(),
            dark: false,
            annotations: Vec::new(),
            painted: Vec::new(),
            links: Vec::new(),
            image_rects: Vec::new(),
        };
        status.turned(true);
        assert_eq!(status.presented(Some(&page), 5, "book", 20), Some(Status::Resumed(20)));
        assert_eq!(status.presented(Some(&page), 5, "book", 21), None);
    }

    #[test]
    fn read_again_starts_the_reread_on_the_next_page_shown() {
        let saved = BookState { finished: true, status_at: 100, ..Default::default() };
        // A turn before Read again doesn't stop the page shown from being the first.
        let mut status = ReadStatus::opened(&saved);
        status.turned(true);
        assert_eq!(status.presented(Some(&page(4)), 4, "book", 150), None, "already finished");
        status.reread();
        assert_eq!(status.presented(Some(&page(0)), 4, "book", 200), Some(Status::Rereading));
        assert!(status.rereading());
        // The end of the book is no re-read.
        let mut at_end = ReadStatus::opened(&saved);
        at_end.reread();
        assert_eq!(at_end.presented(Some(&page(4)), 4, "book", 200), None);
        assert!(!at_end.rereading());
        // No page shown: nothing changes, and the request is spent.
        let mut none = ReadStatus::opened(&saved);
        none.reread();
        assert_eq!(none.presented(None, 4, "book", 200), None);
        assert!(!none.rereading());
        assert_eq!(none.presented(Some(&page(1)), 4, "book", 210), None);
    }

    /// A page with the given number, one part.
    fn page(number: usize) -> Page {
        Page {
            generation: 1,
            number,
            part: 0,
            parts: 1,
            color: crate::gfx::ColorMode::Gray8,
            pixels: vec![0; 1].into(),
            position: crate::document::Position::default(),
            progress: 0,
            offset: None,
            images: false,
            panels: false,
            grid: false,
            part_at: None,
            annotation_revision: 0,
            contrast: 0,
            hinting: Default::default(),
            dark: false,
            annotations: Vec::new(),
            painted: Vec::new(),
            links: Vec::new(),
            image_rects: Vec::new(),
        }
    }
}
