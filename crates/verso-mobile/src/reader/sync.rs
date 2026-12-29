//! The open book's part of progress sync: its checks and sends, and what is
//! done with a newer position from another device. When to pull and push is
//! `verso_core::reader::sync`'s `Triggers`, and which record is new or
//! certainly the latest is the service's to say; this builds the jobs and
//! decides between a card, a pill and an automatic move. `ProgressSync` sets
//! the service's one waker, which wakes the reader too (`bridge::dirty::SYNC`).
//!
//! - **Sends.** Opening, returning and reconnecting check. Leaving the app,
//!   closing and every few minutes of reading send the page once the reader
//!   moved. A page only looked at, turned back to after its send, or moved by
//!   a new layout, isn't sent, nor is one *Sync now* already sent. One whose
//!   send a newer record refused goes again once the reader stayed over that
//!   offer. The jobs go out with sync
//!   off too: the service keeps what it can send later.
//! - **Forms.** A record found while nothing was touched since the book opened
//!   or the app came back is a card, later a pill. With automatic moves on,
//!   the reader goes there by itself within [`IN_TIME`] if the service calls
//!   the record the newest and nobody touched, covered or chose the page.
//!   Later it is a pill too.
//! - **Answers.** Going there, staying, or reading on from the page answers a
//!   record: `sync_seen` is saved and it isn't offered again. Leaving the book
//!   or laying it out again doesn't. A move is answered once its page was
//!   presented. It is a jump, so it never finishes the book or starts a
//!   re-read, and it isn't sent back.
//! - **Another login.** Turning sync off, signing out or changing the server
//!   drops the offer, and a reply for the old login does nothing.

use std::time::{Duration, Instant};

use verso_core::document::Position;
use verso_core::document::thread::{Command, LocateRequest, Page};
use verso_core::reader::offer::page_by_progress;
use verso_core::reader::sync::Triggers;
use verso_core::stats::tracker::Moment;
use verso_core::sync::config::{Config, Login, syncable};
use verso_core::sync::service::{Book, Job, Reply, Trigger};
use verso_core::sync::{Details, Local, Remote, Seen, elsewhere, fresh};

use super::history::Leave;
use super::types::{ReaderEvent, ReaderSyncOffer, SyncOfferForm};
use super::{Phase, Session};

/// An automatic move belongs to opening the book or coming back to it: after
/// this the reader has started on the page.
const IN_TIME: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct SyncState {
    /// The login sync runs under; None while it is off or signed out.
    login: Option<Login>,
    /// The open book, if its format syncs.
    book: Option<Book>,
    triggers: Triggers,
    /// When the first page was shown, or the app came back.
    pub(super) since: Option<Instant>,
    /// Something was touched since then.
    pub(super) touched: bool,
    /// The page is a passage the reader chose to open, until a turn from it.
    pub(super) chosen: bool,
    /// The reader left the page last sent (or opened at): a new layout then
    /// doesn't make its page count as sent.
    moved: bool,
    /// When the reader came to the page shown (Unix seconds).
    pub(super) read_at: u64,
    found: Option<Found>,
    /// Going to this record's page, which isn't on screen yet.
    landing: Option<Remote>,
    /// The app is out of sight.
    pub(super) away: bool,
    /// The app came back: an offer still shown is decided anew.
    anew: bool,
    /// What the UI was told last.
    pub(super) told: Option<ReaderSyncOffer>,
}

/// A record to offer.
struct Found {
    remote: Remote,
    locating: Option<LocateRequest>,
    /// Its page in that layout, and its position when located directly rather
    /// than by percentage.
    place: Option<(u64, usize, Option<Position>)>,
    /// The text before that page, once it was drawn: book pages are named by it.
    offset: Option<u64>,
    /// Decided once its page is known.
    form: Option<SyncOfferForm>,
    /// The page a move left.
    left: Option<String>,
}

/// The login sync runs under now, if any.
pub(crate) fn active_login(config: &Config) -> Option<Login> {
    (config.on && config.has_login()).then(|| config.login())
}

#[cfg(test)]
impl SyncState {
    /// As if the page shown was turned to an hour ago.
    pub(super) fn read_an_hour_ago(&mut self) {
        self.read_at -= 3600;
        self.book.as_mut().unwrap().last_read = self.read_at;
    }
}

impl Session {
    /// The book opened with `BookState::sync_seen` and `last_opened`; a pull
    /// goes with its first page.
    pub(super) fn start_sync(&mut self, seen: Option<Seen>, last_read: u64) {
        self.start_storyteller(last_read);
        if !syncable(&self.book.path) {
            return;
        }
        self.sync.book = Some(Book {
            id: self.book.id.clone(),
            path: self.book.path.clone(),
            seen,
            last_read,
            details: Details::of(&self.book.path, &self.book.metadata),
        });
        self.sync.triggers = Triggers::opened();
        self.sync_login_changed();
    }

    /// Follows the setup: a book stays open while its login changes.
    fn sync_login_changed(&mut self) {
        let Some(book) = &self.sync.book else { return };
        let config = self.settings.config().get();
        let login = active_login(&config.progress_sync);
        if login == self.sync.login {
            return;
        }
        let service = self.store.sync();
        let on = login.is_some();
        if on {
            service.set_open(book.clone(), self.opened);
            if self.sync.since.is_some()
                && let Some(local) = self.sync_local()
            {
                service.set_page(self.opened, local);
            }
        } else {
            service.closed(self.opened);
        }
        if let Some(login) = &login
            && self.sync.triggers.login_is(&login.fingerprint())
        {
            self.sync.moved = self.sync.triggers.unsent();
        }
        self.sync.login = login;
        self.sync.landing = None;
        self.drop_offer();
        if on && self.sync.since.is_some() && !self.sync.away {
            self.sync_pull(Trigger::Open);
        } else if on {
            self.sync.triggers.pull_with_next_page(Trigger::Open);
        }
    }

    /// The service sent the page it was handed or given since: it isn't sent
    /// again. Asked before anything here depends on what counts as sent.
    fn note_sent(&mut self) {
        if self.sync.book.is_none() {
            return;
        }
        let config = self.settings.config().get();
        if let Some((page, login)) = self.store.sync().take_sent(self.opened, &config.progress_sync) {
            self.sync.triggers.confirmed(page, login);
            self.sync.moved = self.sync.triggers.unsent();
        }
    }

    /// A page reached the screen: `new` when another one was shown before it,
    /// `turned` when a turn led there, `relaid` when it is a fixed book's same
    /// page in another layout.
    pub(super) fn sync_presented(&mut self, new: bool, turned: bool, relaid: bool, at: Moment) {
        self.storyteller_presented(new, relaid, at);
        self.note_sent();
        self.sync_login_changed();
        // A flush asked for in the app isn't followed by a return.
        self.sync.away = false;
        let Some(page) = self.shown.clone() else { return };
        let landed = self.jump == 0 && self.target == (page.number, page.part);
        let relaid = relaid || self.anchor_held == Some((page.generation, page.number, page.part));
        let Some(book) = &mut self.sync.book else { return };
        if self.sync.since.is_none() {
            self.sync.since = Some(at.mono);
            self.sync.read_at = if book.last_read > 0 { book.last_read } else { at.unix };
        } else if new && landed && self.sync.landing.is_some() {
            // The server has this place: it isn't sent back.
            self.sync.triggers.on_server(&page.position);
            self.sync.moved = false;
            self.sync.read_at = at.unix;
            let remote = self.sync.landing.take().expect("just checked");
            self.answer_sync(&remote, true);
        } else if new && relaid {
            // The same place in another layout.
            self.sync.triggers.laid_out_again(&page.position, self.sync.moved);
        } else if new && self.sync.landing.is_none() {
            // Back on the page last sent: nothing is left to send.
            self.sync.moved = !self.sync.triggers.is_sent(&page.position);
            self.sync.read_at = at.unix;
            book.last_read = at.unix;
            self.sync.touched = true;
            self.sync.chosen &= !turned;
            // Reading on answers it. Selecting across pages doesn't.
            if !self.selection.active()
                && let Some(found) = self.sync.found.take()
            {
                if found.form.is_some() {
                    if found.form != Some(SyncOfferForm::Moved) {
                        self.answer_sync(&found.remote, false);
                    }
                    self.tell_offer();
                } else {
                    self.sync.found = Some(found);
                }
            }
        }
        // A page left for the server's, still on its way, is neither handed
        // over nor sent.
        let held = self.sync.landing.is_some();
        let config = self.settings.config().get();
        let stopped = self.send_stopped();
        let mut due = self.sync.triggers.presented(&page.position, held, &config.progress_sync, at.mono, stopped);
        if let Some(trigger) = due.pull.take_if(|_| held) {
            // It may send what is waiting too (a wake's): after the landing.
            self.sync.triggers.pull_with_next_page(trigger);
        }
        if let Some(trigger) = due.pull {
            self.sync_pull(trigger);
        }
        if due.hand
            && self.sync.login.is_some()
            && let Some(local) = self.sync_local()
        {
            self.store.sync().set_page(self.opened, local);
        }
        if due.push {
            self.push_page(Trigger::Reading);
        }
        self.locate_offer();
    }

    /// The page shown, as read when the reader came to it: standing on it
    /// later is no reading.
    fn sync_local(&self) -> Option<Local> {
        let page = self.shown.as_ref()?;
        Some(Local { position: page.position.clone(), progress: page.progress, at: self.sync.read_at })
    }

    fn sync_pull(&self, trigger: Trigger) {
        let Some(book) = self.sync.book.clone().filter(|_| self.sync.login.is_some()) else { return };
        let service = self.store.sync();
        service.set_open(book.clone(), self.opened);
        service.send(Job::Pull { book, generation: self.opened, trigger, battery: None });
    }

    /// Sends the page shown, which `Triggers` already counts as sent. With
    /// sync off the service keeps it for the next login.
    fn push_page(&mut self, trigger: Trigger) {
        let (Some(book), Some(local)) = (self.sync.book.clone(), self.sync_local()) else { return };
        self.sync.moved = false;
        self.store.sync().send(Job::Push { book, local, trigger, battery: None });
    }

    /// The page to send now, when the reader moved to it or stayed on it over
    /// the record that refused it. False while an offer's page is still
    /// landing: the page shown is older than it.
    fn page_due(&mut self) -> bool {
        if self.sync.landing.is_some() {
            return false;
        }
        let Some(page) = self.shown.clone() else { return false };
        self.note_sent();
        let stopped = self.send_stopped();
        (self.sync.moved || self.sync.triggers.resends(stopped)) && self.sync.triggers.push(&page.position, stopped)
    }

    /// A newer record stopped the open book's last send.
    fn send_stopped(&self) -> bool {
        self.sync.book.as_ref().is_some_and(|book| self.store.sync().stopped(&book.id))
    }

    /// The app leaves the screen, or the book closes: the page goes if the
    /// reader moved, else what still waits. Neither while an offer's page is
    /// still landing: what waits is older, and a forward-only server would
    /// take one further on.
    pub(super) fn sync_leaves(&mut self, trigger: Trigger) {
        self.storyteller_leaves(trigger);
        if self.sync.book.is_none() {
            return;
        }
        self.sync.away = true;
        if self.page_due() {
            self.push_page(trigger);
        } else if self.sync.landing.is_none() {
            self.store.sync().send(Job::Flush { trigger, battery: None });
        }
        if trigger == Trigger::Close {
            self.store.sync().closed(self.opened);
            self.sync = SyncState::default();
        }
    }

    /// The app is back in front.
    pub(super) fn sync_returned(&mut self, at: Moment) {
        self.storyteller_returned();
        self.sync_login_changed();
        // Before the first page, its own pull still goes.
        if self.sync.since.is_none() {
            return;
        }
        self.sync.since = Some(at.mono);
        self.sync.touched = false;
        self.sync.anew = true;
        if self.sync.landing.is_some() {
            self.sync.triggers.pull_with_next_page(Trigger::Wake);
        } else {
            self.sync_pull(Trigger::Wake);
        }
    }

    /// The network is back. The page read here waits in the service before the
    /// pull weighs the server's record against it, and the app's flush comes
    /// after both.
    pub(super) fn sync_reconnected(&mut self) {
        self.storyteller_reconnected();
        if self.phase != Phase::Open || self.sync.book.is_none() {
            return;
        }
        self.sync_login_changed();
        if self.page_due()
            && let (Some(book), Some(local)) = (self.sync.book.clone(), self.sync_local())
        {
            self.sync.moved = false;
            self.store.sync().send(Job::Queue { book, local });
        }
        // Coming back checks by itself.
        if self.sync.since.is_some() && !self.sync.away {
            if self.sync.landing.is_some() {
                self.sync.triggers.pull_with_next_page(Trigger::Joined);
            } else {
                self.sync_pull(Trigger::Joined);
            }
        }
    }

    /// The service's answers for this open.
    pub(super) fn receive_sync(&mut self) {
        self.sync_login_changed();
        for reply in self.store.sync().take_pulls() {
            let Reply::Pulled { generation, id, remote, pushed, ours } = reply else { continue };
            let (Some(book), Some(login)) = (&self.sync.book, &self.sync.login) else { continue };
            // In the background nobody sees it: coming back asks again.
            if generation != self.opened || id != book.id || self.sync.away || self.sync.landing.is_some() {
                continue;
            }
            let Some(remote) = remote else {
                self.drop_offer();
                continue;
            };
            if remote.login.as_ref() != Some(&login.fingerprint()) || !fresh(&remote, &ours, book.seen.as_ref(), pushed)
            {
                continue;
            }
            let anew = std::mem::take(&mut self.sync.anew);
            if let Some(found) = self.sync.found.as_mut().filter(|found| found.remote.same_record(&remote)) {
                found.remote = remote;
                if anew {
                    found.form = None;
                }
                continue;
            }
            log::info!("sync: the server has a newer position from another device");
            self.sync.found = Some(Found { remote, locating: None, place: None, offset: None, form: None, left: None });
        }
        self.locate_offer();
    }

    /// Finds the offered record's page in this layout, once there is one.
    fn locate_offer(&mut self) {
        let generation = self.cache.generation;
        if !self.laid_out() || self.shown.as_ref().is_none_or(|page| page.generation != generation) {
            return;
        }
        let Some(found) = &mut self.sync.found else { return };
        if found.place.as_ref().is_some_and(|(of, _, _)| *of == generation) {
            return self.decide_offer();
        }
        if found.locating.is_some_and(|request| request.generation == generation) {
            return;
        }
        match found.remote.position.clone() {
            Some(position) => {
                self.links.next_id += 1;
                let request = LocateRequest { generation, id: self.links.next_id };
                found.locating = Some(request);
                self.send(Command::Locate { request, position: Some(position), percent: None });
            }
            None => self.offer_located(None),
        }
    }

    /// The book thread's answer to `locate_offer`; false when it is another's.
    pub(super) fn receive_offer_located(&mut self, request: LocateRequest, page: Option<usize>) -> bool {
        let Some(found) = &mut self.sync.found else { return false };
        if found.locating.take_if(|asked| *asked == request).is_none() {
            return false;
        }
        if request.generation == self.cache.generation {
            self.offer_located(page);
        }
        true
    }

    fn offer_located(&mut self, page: Option<usize>) {
        let Some(found) = &mut self.sync.found else { return };
        let jump = page.is_some().then(|| found.remote.position.clone()).flatten();
        let page = page.or_else(|| found.remote.percent.map(|percent| page_by_progress(percent, self.pages).0));
        let Some(page) = page else {
            // Nowhere in this book: not asked about again.
            let remote = found.remote.clone();
            self.answer_sync(&remote, false);
            return self.drop_offer();
        };
        let page = page.min(self.pages.saturating_sub(1));
        found.place = Some((self.cache.generation, page, jump));
        found.offset = None;
        // Drawn ahead for its label, and for going there.
        if !self.fixed {
            self.ask(page, 0, true);
        }
        self.decide_offer();
    }

    /// The offered page was drawn.
    pub(super) fn offer_drawn(&mut self, page: &Page) {
        self.storyteller_offer_drawn(page);
        if let Some(found) = &mut self.sync.found
            && found.place.as_ref().is_some_and(|(g, num, _)| (*g, *num) == (page.generation, page.number))
            && page.part == 0
            && found.offset != page.offset
        {
            found.offset = page.offset;
            self.tell_offer();
        }
    }

    /// What becomes of the record found, now that its page is known.
    fn decide_offer(&mut self) {
        let generation = self.cache.generation;
        let Some(here) = self.shown.as_ref().filter(|page| page.generation == generation).map(|page| page.number)
        else {
            return;
        };
        let Some(found) = &self.sync.found else { return };
        let Some((_, page, jump)) = found.place.as_ref().filter(|(of, _, _)| *of == generation).cloned() else {
            return;
        };
        if found.form.is_some() {
            return self.tell_offer();
        }
        // A turn or jump is under way: its page would answer an offer nobody
        // saw. Decided once that is shown, or at the drain after it failed.
        if self.jump != 0 || self.shown.as_ref().is_some_and(|page| self.target != (page.number, page.part)) {
            return;
        }
        let remote = found.remote.clone();
        if !elsewhere(Some(&remote), page, here) {
            self.answer_sync(&remote, false);
            return self.drop_offer();
        }
        let bare = !self.covered && !self.selection.active() && !self.search.active() && self.adjusting.is_none();
        let fresh = bare && !self.sync.touched && !self.sync.chosen;
        let in_time = self.sync.since.is_some_and(|since| since.elapsed() <= IN_TIME);
        let auto = self.settings.get().sync_auto;
        let form = match (fresh, auto) {
            // `newest` is true only for a server that stamps arrivals.
            (true, true) if in_time && remote.newest => SyncOfferForm::Moved,
            (true, true) if !in_time => SyncOfferForm::Pill,
            (true, _) => SyncOfferForm::Card,
            (false, _) => SyncOfferForm::Pill,
        };
        let left = (form == SyncOfferForm::Moved).then(|| self.label_here()).flatten();
        if let Some(found) = &mut self.sync.found {
            (found.form, found.left) = (Some(form), left);
        }
        if form == SyncOfferForm::Moved {
            self.go_to_record(remote, page, jump);
        }
        self.tell_offer();
    }

    /// Jumps to a record's page, keeping the way back.
    fn go_to_record(&mut self, remote: Remote, page: usize, jump: Option<Position>) {
        self.remember(Leave::Jump);
        match jump {
            Some(position) => self.jump_to(position),
            None => drop(self.go_to(page, 0, false)),
        }
        self.sync.landing = Some(remote);
    }

    /// Go there. False when nothing is offered any more.
    pub(super) fn accept_sync_offer(&mut self) -> bool {
        if self.accept_storyteller_offer() {
            return true;
        }
        let generation = self.cache.generation;
        if !self.laid_out() || self.sync.landing.is_some() {
            return false;
        }
        let asks = |found: &mut Found| {
            matches!(found.form, Some(SyncOfferForm::Card | SyncOfferForm::Pill))
                && found.place.as_ref().is_some_and(|(of, _, _)| *of == generation)
        };
        let Some(Found { remote, place: Some((_, page, jump)), .. }) = self.sync.found.take_if(asks) else {
            return false;
        };
        self.sync.touched = true;
        self.sync.chosen = false;
        if self.shown.as_ref().is_some_and(|shown| (shown.generation, shown.number) == (generation, page)) {
            self.answer_sync(&remote, true);
        } else {
            self.go_to_record(remote, page, jump);
        }
        self.tell_offer();
        true
    }

    /// Stay here, or a move's notice was read. False when nothing is shown.
    pub(super) fn dismiss_sync_offer(&mut self) -> bool {
        if self.dismiss_storyteller_offer() {
            return true;
        }
        let Some(found) = self.sync.found.take_if(|found| found.form.is_some()) else { return false };
        self.sync.touched = true;
        if found.form != Some(SyncOfferForm::Moved) {
            self.answer_sync(&found.remote, false);
        }
        self.tell_offer();
        true
    }

    /// The reader touched the page or something over it.
    pub(super) fn sync_touched(&mut self) {
        self.sync.touched = true;
    }

    /// The reader goes somewhere: a move under way gives way to it, and its
    /// record stays unanswered. `passage`: one they chose to open.
    pub(super) fn reader_moves(&mut self, passage: bool) {
        self.reread_start = false;
        self.narration.awaiting_heard = false;
        self.sync.touched = true;
        self.sync.chosen |= passage;
        self.sync_landing_lost();
    }

    /// The page of a move won't come.
    pub(super) fn sync_landing_lost(&mut self) {
        self.storyteller_landing_lost();
        if self.sync.landing.take().is_some() {
            self.drop_offer();
        }
    }

    /// The reader dealt with `remote`: later checks and the next open know.
    /// `taken`: they went to it.
    fn answer_sync(&mut self, remote: &Remote, taken: bool) {
        let seen = Seen::of(remote);
        let Some(book) = &mut self.sync.book else { return };
        book.seen = Some(seen.clone());
        if !taken {
            self.sync.triggers.offer_dealt_with();
        }
        let service = self.store.sync();
        if self.sync.login.is_some() {
            service.set_open(book.clone(), self.opened);
        }
        service.send(Job::Settled { book: book.id.clone(), seen: seen.clone(), taken });
        if let Some(writer) = &self.writer {
            writer.save_sync_seen(seen);
        }
    }

    fn drop_offer(&mut self) {
        self.sync.found = None;
        self.tell_offer();
    }

    pub(super) fn label_here(&self) -> Option<String> {
        let page = self.shown.as_ref()?;
        self.page_numbering().point_label(page.number, self.page_offset(page))
    }

    /// Tells the UI what is offered, when that changed.
    pub(super) fn tell_offer(&mut self) {
        let offer = self.storyteller_offer_snapshot().or_else(|| {
            self.sync.found.as_ref().and_then(|found| {
                let (form, (_, page, _)) = (found.form?, found.place.as_ref()?);
                let from_label = if form == SyncOfferForm::Moved { found.left.clone() } else { self.label_here() };
                Some(ReaderSyncOffer {
                    form,
                    device: found.remote.device.clone(),
                    left_at: found.remote.time().unwrap_or(0),
                    progress: self.share_of_page(*page),
                    label: self.page_numbering().point_label(*page, found.offset),
                    from_label,
                })
            })
        });
        if offer != self.sync.told {
            self.sync.told.clone_from(&offer);
            self.events.push(ReaderEvent::SyncOffer { offer });
        }
    }
}
