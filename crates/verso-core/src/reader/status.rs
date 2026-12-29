//! The book's reading status as the reader changes it. A forward turn onto
//! the last main page (or past it, to a hidden page) finishes the book, as
//! does the end-of-book sheet; the session's first forward turn elsewhere
//! starts a re-read of a finished book or resumes a did-not-finish one,
//! unless the book was finished this session; *Undo* on the sheet unfinishes
//! it. Jumps never change it, nor do turns inside the hidden pages after the
//! last main one (the callers leave those out), and the user guide is never
//! finished (`crate::guide`).
//!
//! Audio (`played`) follows the same rules, with playing on by itself as the
//! forward turn, except that a book finished this session is re-read once it
//! plays on near its beginning: the player stays open after the end, so that
//! is no paging back. A status changed elsewhere meanwhile holds while the
//! audio plays on; the next start (`audio_started`) counts as a new session's.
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

/// How audio played on, for [`ReadStatus::played`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Played {
    On,
    /// On, near the book's beginning (`store::audio::near_start`).
    NearStart,
    /// To the book's end.
    Out,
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
    /// The status was taken from the record since the audio last started.
    taken_over: bool,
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
    /// Takes the record's status when it was changed elsewhere, as the phone's
    /// library can while a book plays: `saved` is the record once this
    /// session's own changes are in it.
    pub fn changed_elsewhere(&mut self, saved: &BookState) {
        let now = Self::opened(saved);
        let parts = |s: &Self| (s.finished, s.rereading, s.did_not_finish);
        if parts(&now) != parts(self) {
            *self = Self { turned_forward: self.turned_forward, taken_over: true, ..now };
        }
    }
    /// Takes a change the book's other open session made and saves (on the
    /// phone a readaloud can be read and listened to at once), as if made here.
    pub fn follow(&mut self, change: Status) {
        match change {
            Status::Finished(at) => self.finish_at(at),
            Status::Unfinished(at) => {
                self.undo(at);
            }
            Status::Undone(finish, at) => self.go_back(finish, at),
            Status::Rereading => self.rereading = true,
            Status::Resumed(_) => self.did_not_finish = false,
        }
    }
    /// The audio starts after a stop. When the status was changed elsewhere
    /// since the last start, playing on may change it again.
    pub fn audio_started(&mut self) {
        if std::mem::take(&mut self.taken_over) {
            self.turned_forward = false;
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
    /// The audio played on by itself, as a forward turn does for pages: the
    /// session's first time starts a re-read or resumes a did-not-finish book,
    /// as does playing near the start of one finished this session, and
    /// playing to the book's end finishes it. Seeks, and checkpoints near the
    /// end, are not this.
    pub fn played(&mut self, how: Played, id: &str, now: u64) -> Option<Status> {
        if how == Played::NearStart && self.finish.is_some() {
            self.turned_forward = false;
        }
        self.turned_forward_onto(usize::from(how == Played::Out), true, 1, id, now)
    }
    /// Finishes the book, unless it already is (and isn't being re-read)
    /// or is the user guide.
    fn mark_finished(&mut self, id: &str, now: u64) -> Option<Status> {
        if self.finished && !self.rereading || guide::is(id) {
            return None;
        }
        self.finish_at(now);
        Some(Status::Finished(now))
    }
    fn finish_at(&mut self, now: u64) {
        self.finish = Some(FinishUndo { finished_at: now, reread_since: self.rereading.then_some(self.since) });
        self.since = now;
        self.finished = true;
        self.rereading = false;
        self.did_not_finish = false;
        // Paging back and on again after a jump to the end isn't a re-read.
        self.turned_forward = true;
    }
    /// To before `finish`.
    fn go_back(&mut self, finish: FinishUndo, now: u64) {
        self.finish = None;
        self.finished = finish.reread_since.is_some();
        self.rereading = self.finished;
        self.since = finish.reread_since.unwrap_or(now);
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
        let Some(finish) = self.finish else { return Some(self.undo(now)) };
        self.go_back(finish, now);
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
    fn playing_on_rereads_or_resumes_and_only_the_end_finishes() {
        let mut status = ReadStatus::opened(&BookState { did_not_finish: true, ..Default::default() });
        assert_eq!(status.played(Played::On, "book", 5), Some(Status::Resumed(5)));
        assert_eq!(status.played(Played::On, "book", 6), None);
        assert_eq!(status.played(Played::Out, "book", 7), Some(Status::Finished(7)));
        // Marked unfinished in the library meanwhile: the end counts again.
        let mut same = BookState { finished: true, status_at: 7, ..Default::default() };
        status.changed_elsewhere(&same);
        assert!(status.finish().is_some(), "nothing changed");
        same.finished = false;
        status.changed_elsewhere(&same);
        assert_eq!(status.played(Played::On, "book", 8), None);
        assert_eq!(status.played(Played::Out, "book", 9), Some(Status::Finished(9)));
        // Finished in this session, only its beginning starts it again, once.
        assert_eq!(status.played(Played::On, "book", 10), None);
        assert_eq!(status.played(Played::NearStart, "book", 11), Some(Status::Rereading));
        assert_eq!(status.played(Played::NearStart, "book", 12), None);
        let mut status = ReadStatus::opened(&BookState { finished: true, ..Default::default() });
        assert_eq!(status.played(Played::On, "book", 8), Some(Status::Rereading));
        // A mark made meanwhile holds until the audio starts again.
        for (saved, expected) in [
            (BookState { did_not_finish: true, ..Default::default() }, Status::Resumed(10)),
            (BookState { finished: true, ..Default::default() }, Status::Rereading),
        ] {
            status.changed_elsewhere(&saved);
            assert_eq!(status.played(Played::On, "book", 9), None);
            status.audio_started();
            assert_eq!(status.played(Played::On, "book", 10), Some(expected));
            status.audio_started();
            assert_eq!(status.played(Played::On, "book", 11), None);
        }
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
    fn a_change_by_the_books_other_session_counts_as_made_here() {
        let saved = BookState { finished: true, status_at: 100, ..Default::default() };
        let (mut reader, mut player) = (ReadStatus::opened(&saved), ReadStatus::opened(&saved));
        player.follow(reader.turned_forward_onto(1, true, 4, "book", 200).unwrap());
        assert_eq!(player.played(Played::On, "book", 201), None, "already a re-read");
        reader.follow(player.played(Played::Out, "book", 300).unwrap());
        assert_eq!(reader.turned_forward_onto(4, true, 4, "book", 301), None, "already finished");
        assert_eq!(reader.finish(), player.finish());
        // Either can take it back, to the same re-read.
        player.follow(reader.take_back(400).unwrap());
        assert!(player.finished() && player.rereading() && player.finish().is_none());
        assert!(matches!(player.played(Played::Out, "book", 500), Some(Status::Finished(500))));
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
            fixed_frame: None,
            annotation_revision: 0,
            cue_rects: Default::default(),
            storyteller_locator: Default::default(),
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
            fixed_frame: None,
            annotation_revision: 0,
            cue_rects: Default::default(),
            storyteller_locator: Default::default(),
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
