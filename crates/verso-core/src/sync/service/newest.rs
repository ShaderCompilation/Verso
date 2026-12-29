//! The position read last wins: `verso-sync`'s rules where the app's host asks
//! for them (`Host::newest_wins`, the phone). Elsewhere only a taken record's
//! `Job::Settled` does anything here: it gives up the page still to send.
//!
//! - A record that is new to the reader (`super::super::fresh`; Readest's copy
//!   of our own position never is, `Worker::pushed`) is weighed
//!   against what was read here ([`Standing`]). An earlier page counts as much
//!   as a later one: only the time matters. One read before what is still to
//!   send here is dropped, and ours goes over it. One left certainly later is
//!   marked `Remote::newest`, so the app may go to it by itself. Any other is
//!   only offered.
//! - Two times are compared only on one clock, and only for a server that
//!   stamps records as they arrive (`Preset::stamps_arrivals`). Our last push
//!   has the server's time, like the record. What was read here since has this
//!   device's, moved to the server's by `State::clock`: the difference the
//!   answer to our last push showed. Without it, or within [`MARGIN`], the
//!   order is unknown. Reading that was never queued (sync was off, another
//!   login was used) is known only from `Book::last_read`: it stops a move and
//!   never wins. A record the server gives no time for (Komga) has only a
//!   number (`Remote::number`), which says nothing here: its order is unknown,
//!   and a push answered without a time compares no clocks.
//! - Every new record, wherever a check found it, is kept in `State::refused`
//!   until the reader answers it (`Job::Settled`), it is read past here, or the
//!   server has another. That list belongs to the login (server, account and
//!   matching) and the book's key, is bounded in books and bytes, and answers
//!   an open without a network. `Service::offers` shows it to the app.
//! - A round (`Job::CheckBooks`, *Sync now*) asks for the records of the books
//!   being read here, the [`MAX_BOOKS`] read last, one request each. It makes
//!   way for other jobs between requests, starts at most every [`EVERY`], and
//!   ends at an error like a flush does: back-off, `Retry-After` and the 401
//!   stop apply. One that a back-off stopped starts again when it ends. *Sync
//!   now* is answered when its round ends.
use super::{Book, Hold, OpenedBook, Reply, Worker, lock, unix_now};
use crate::sync::config::{Config, Login, Preset, syncable};
use crate::sync::{Local, Remote, Seen, SyncError, fresh};
use std::collections::VecDeque;
use std::time::Duration;

/// How many books one round asks about.
pub(super) const MAX_BOOKS: usize = 20;
/// A round starts at most this often by itself: apps come and go to the front
/// many times a minute.
/// In seconds of the wall clock: `Instant` stands still while a phone sleeps.
const EVERY: u64 = 60;
/// Two times closer than this, in seconds, have no known order: it covers a
/// slow answer to the push that compared the clocks, and their drift since.
const MARGIN: i64 = 60;
/// A push answered slower than this says too little about the server's clock.
const MAX_ROUND_TRIP: Duration = Duration::from_secs(10);

/// How another device's position stands against what was read here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    /// Left later than anything read here.
    Newer,
    /// Left before what is still to send here.
    Older,
    /// Their times can't be compared, or are too close.
    Unknown,
}

/// A round under way.
pub(super) struct Round {
    login: Login,
    /// Books not asked about yet, the next first.
    books: VecDeque<OpenedBook>,
    /// The *Sync now* it answers, with its result so far.
    answer: Option<(u64, Result<(), SyncError>)>,
    /// Keeps Wi-Fi on until the round ends.
    _hold: Option<Hold>,
}

/// While a book's progress is reset on BookOrbit, every device is told to go to
/// the start by a record stamped anew at each request: its time says nothing.
/// The web reader's own record at 0% reads the same.
fn is_reset(preset: Preset, remote: &Remote) -> bool {
    preset == Preset::BookOrbit && remote.device_id == "bookorbit-web" && remote.percent == Some(0.0)
}

impl Worker {
    /// `last_read` is `Book::last_read`, for reading that was never queued.
    fn standing(&self, config: &Config, id: &str, remote: &Remote, last_read: u64) -> Standing {
        if !config.preset.stamps_arrivals() || remote.undated || is_reset(config.preset, remote) {
            return Standing::Unknown;
        }
        let ours = |time: u64| i64::try_from(time).ok();
        let pushed = self.state.pushed.get(id).copied();
        let sent = pushed.is_some();
        let unsent = self.state.pending.get(id).map(|local: &Local| local.at);
        // Not queued, as while sync was off or under another login: only
        // what was read before our last push is known to have been sent.
        let covered = || {
            let (Some(pushed), Some(clock), Some(read)) = (pushed.and_then(ours), self.state.clock, ours(last_read))
            else {
                return false;
            };
            read.saturating_add(clock) <= pushed
        };
        // A new record is later than our last push.
        let unqueued = (last_read > 0 && !covered()).then_some(last_read);
        let Some(read) = unsent.max(unqueued) else {
            return Standing::Newer;
        };
        // How much later than `read` the record came, if that can be told.
        let later = |read: u64| {
            // Read in the future: this device's clock was set since.
            let read = ours(read).filter(|_| read <= unix_now())?;
            Some(ours(remote.timestamp)?.saturating_sub(self.state.clock?).saturating_sub(read))
        };
        // The time of a book not queued may only be when it was looked at, so
        // it can't win.
        if later(read).is_some_and(|by| by > MARGIN) {
            Standing::Newer
        } else if sent && unsent.and_then(later).is_some_and(|by| by < -MARGIN) {
            Standing::Older
        } else {
            Standing::Unknown
        }
    }

    /// Ours goes over `remote`.
    pub(super) fn read_here_later(&self, config: &Config, id: &str, remote: &Remote) -> bool {
        self.hooks.newest && self.standing(config, id, remote, 0) == Standing::Older
    }

    /// What `Remote::newest` says.
    pub(super) fn is_newest(&self, config: &Config, id: &str, remote: &Remote, last_read: u64) -> bool {
        self.hooks.newest && self.standing(config, id, remote, last_read) == Standing::Newer
    }

    /// The server answered a push with `timestamp`, its time now.
    pub(super) fn note_clock(&mut self, config: &Config, timestamp: u64, took: Duration) {
        if !self.hooks.newest || !config.preset.stamps_arrivals() || took > MAX_ROUND_TRIP {
            return;
        }
        if let (Ok(theirs), Ok(ours)) = (i64::try_from(timestamp), i64::try_from(unix_now())) {
            self.state.clock = Some(theirs.saturating_sub(ours));
        }
    }

    /// The reader answered `remote` since the start, saved in
    /// `books/<id>.json` or not yet.
    pub(super) fn settled_here(&self, id: &str, remote: &Remote) -> bool {
        self.hooks.newest
            && !fresh(remote, &self.state.device_id, self.settled.get(id), self.pushed(id, Some(remote), None))
    }

    /// What an undated record or send of book `id` is numbered after
    /// (`Worker::number`): the newest of `seen`, the answer in
    /// `books/<id>.json`, one not saved there yet and the record kept to be
    /// offered. After an older one, the number would be one already answered,
    /// or the answer to the kept record would end a later one too.
    /// Elsewhere it is `seen`. Only the current key and login count.
    pub(super) fn newest_seen(&self, id: &str, seen: Option<&Seen>, covers: impl Fn(&Seen) -> bool) -> Option<Seen> {
        if !self.hooks.newest {
            return seen.filter(|s| covers(s)).cloned();
        }
        let stored = (self.hooks.seen)(id);
        let kept = self.state.refused.get(id).map(Seen::of);
        let known = [seen, stored.as_ref(), self.settled.get(id), kept.as_ref()];
        known.into_iter().flatten().filter(|s| covers(s)).max_by_key(|seen| seen.timestamp).cloned()
    }

    /// Whether the reader hasn't dealt with `remote` yet.
    fn unanswered(&self, id: &str, remote: &Remote, seen: Option<&Seen>) -> bool {
        let pushed = self.pushed(id, Some(remote), None);
        let stored = (self.hooks.seen)(id);
        [seen, stored.as_ref(), self.settled.get(id)]
            .into_iter()
            .all(|seen| fresh(remote, &self.state.device_id, seen, pushed))
    }

    /// Weighs what the server has for a book now, keeps it if it is to be
    /// offered and returns it then. Anything else ends what was kept.
    pub(super) fn weigh(
        &mut self,
        config: &Config,
        id: &str,
        remote: Option<Remote>,
        seen: Option<&Seen>,
        last_read: u64,
    ) -> Option<Remote> {
        let offered = remote.filter(|remote| self.unanswered(id, remote, seen)).and_then(|mut remote| {
            let standing = self.standing(config, id, &remote, last_read);
            remote.newest = standing == Standing::Newer;
            (standing != Standing::Older).then_some(remote)
        });
        let kept = self.state.refused.get(id);
        let Some(mut remote) = offered else {
            if kept.is_some() {
                self.state.refused.remove(id);
                self.save();
            }
            return None;
        };
        if let Some(kept) = kept.filter(|kept| kept.same_record(&remote)) {
            // What made its order unknown may be gone from `pending` by now.
            remote.newest &= kept.newest;
            if kept.newest == remote.newest {
                return Some(remote);
            }
        }
        self.state.refused.remove(id);
        self.state.refuse(id, remote.clone(), &config.login().fingerprint());
        self.save();
        Some(remote)
    }

    /// A position read here was queued: the record kept for the book may be
    /// older than it. The caller saves.
    pub(super) fn weigh_again(&mut self, config: &Config, id: &str) {
        if !self.hooks.newest {
            return;
        }
        let Some(kept) = self.state.refused.get(id) else { return };
        match self.standing(config, id, kept, 0) {
            Standing::Newer => {}
            Standing::Older => drop(self.state.refused.remove(id)),
            Standing::Unknown => self.state.refused.get_mut(id).expect("just read").newest = false,
        }
    }

    /// Weighs the kept records against everything waiting to be sent: a page
    /// kept while no login was active was never weighed.
    pub(super) fn weigh_waiting(&mut self, config: &Config) {
        let waiting: Vec<String> =
            self.state.pending.keys().filter(|id| self.state.refused.contains_key(*id)).cloned().collect();
        for id in &waiting {
            self.weigh_again(config, id);
        }
        if !waiting.is_empty() {
            self.save();
        }
    }

    /// A page read here while sync is off or signed out waits for the next
    /// login, where one was used before: *Sync now*'s backfill skips the books
    /// it sent. A first login's backfill takes every book, so nothing is kept
    /// for someone who never syncs. The flush names the book.
    pub(super) fn keep_for_later(&mut self, config: &Config, book: Book, local: Local) {
        if !self.hooks.newest || !self.loaded() || self.state.login.is_empty() || !syncable(&book.path) {
            return;
        }
        let same = config.has_login() && config.login().fingerprint() == self.state.login;
        if same && self.has_page(config, &book, &local) {
            return;
        }
        self.state.pending.insert(book.id.clone(), local);
        self.last_page = Some(book.id.clone());
        self.state.from_backfill.remove(&book.id);
        self.state.stopped.remove(&book.id);
        lock(&self.shared).stopped.remove(&book.id);
        if same {
            self.weigh_again(config, &book.id);
        }
        self.state.details.insert(book.id, book.details);
        self.save();
    }

    /// `Job::Reconnected`. The checks that were due come from the app now.
    pub(super) fn reconnected(&mut self) {
        if self.hooks.newest && self.backoff.network {
            self.backoff.until = None;
            self.backoff.network = false;
            self.check_due = None;
            self.round_due = false;
        }
    }

    /// The reader answered `seen`; `taken` by going there: then a page still
    /// waiting to be sent, from an offline sleep say, is given up on every
    /// host, or the next flush would send it over the record just taken.
    pub(super) fn settle(&mut self, id: String, seen: Seen, taken: bool) {
        if !self.loaded() {
            return;
        }
        if self.hooks.newest {
            self.settled.insert(id.clone(), seen);
        }
        let stopped = taken && self.state.stopped.remove(&id);
        if taken {
            // The page that was refused is given up.
            lock(&self.shared).stopped.remove(&id);
        }
        // Elsewhere `remembered` drops an answered record.
        let answered =
            self.hooks.newest && self.state.refused.get(&id).is_some_and(|kept| !self.unanswered(&id, kept, None));
        if answered {
            self.state.refused.remove(&id);
        }
        let outdated = taken && self.state.drop_pending(&id);
        if answered || outdated || stopped {
            self.save();
        }
    }

    /// At the start: forgets what the reader answered while a write of
    /// `sync-state.json` was lost, and shows the rest.
    pub(super) fn open_offers(&mut self) {
        if !self.hooks.newest {
            return;
        }
        let mut kept = std::mem::take(&mut self.state.refused);
        kept.retain(|id, remote| self.unanswered(id, remote, None));
        self.state.refused = kept;
        self.publish_offers();
    }

    /// Shows the app what is kept, waking it when that changed.
    pub(super) fn publish_offers(&self) {
        if !self.hooks.newest {
            return;
        }
        let waker = {
            let mut shared = lock(&self.shared);
            let same = shared.offers.len() == self.state.refused.len()
                && shared.offers.iter().zip(&self.state.refused).all(|((a, x), (b, y))| a == b && x == y);
            if same {
                return;
            }
            shared.offers = self.state.refused.iter().map(|(id, remote)| (id.clone(), remote.clone())).collect();
            shared.waker.clone()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Starts asking about the books being read here. `answer`: for *Sync now*,
    /// which doesn't wait for [`EVERY`] and always asks the server something.
    /// Returns false if the immediate connection check failed.
    pub(super) fn start_round(
        &mut self,
        config: &Config,
        answer: Option<(u64, Result<(), SyncError>)>,
        hold: Option<Hold>,
    ) -> bool {
        let login = config.login();
        let recent = |(at, last): &(u64, Login)| *last == login && unix_now().abs_diff(*at) < EVERY;
        let running = self.round.as_ref().is_some_and(|round| round.login == login);
        if answer.is_none() && (running || self.last_round.as_ref().is_some_and(recent)) {
            return true;
        }
        if let Some(old) = self.round.take() {
            self.end_round(old, Ok(()));
        }
        let mut books = (self.hooks.opened_books)().unwrap_or_default();
        books.retain(|book| book.reading && self.takes_book(config, &book.id, &book.path));
        books.sort_by(|a, b| b.local.at.cmp(&a.local.at).then_with(|| a.id.cmp(&b.id)));
        books.truncate(MAX_BOOKS);
        self.last_round = Some((unix_now(), login.clone()));
        let round = Round { login, books: books.into(), answer, _hold: hold };
        // Nothing to send or ask about would call a wrong login a success.
        if round.answer.is_some() && round.books.is_empty() && !self.answered {
            let result = self.server(config).check();
            self.outcome(config, result.clone());
            let reached = result.is_ok();
            self.end_round(round, result);
            return reached;
        }
        self.round = Some(round);
        true
    }

    /// Asks about the next book, or ends the round.
    pub(super) fn resume_round(&mut self) {
        let Some(mut round) = self.round.take() else { return };
        let config = (self.hooks.config)();
        let goes_on = config.on && config.login() == round.login && !lock(&self.shared).quitting;
        // A job in between may have been told to wait.
        let blocked = round.answer.is_none() && self.blocked();
        if goes_on && blocked && !round.books.is_empty() {
            self.round_due = true;
            self.last_round = None;
        }
        let wanted = round.answer.is_some() || (self.checks(&config) && !blocked);
        let Some(book) = round.books.pop_front().filter(|_| goes_on && wanted) else {
            return self.end_round(round, Ok(()));
        };
        // The open book has its own check, which knows what its reader saw.
        let open = lock(&self.shared).open.as_ref().is_some_and(|(open, _)| open.id == book.id);
        match if open { Ok(()) } else { self.check_book(&config, &book) } {
            // One book's record says nothing about the others, nor does a
            // 409 (two copies of it on Komga).
            Ok(()) | Err(SyncError::Unreadable | SyncError::Status(409)) => self.round = Some(round),
            Err(e) => {
                // The next reconnect or return needn't wait.
                self.last_round = None;
                self.outcome(&config, Err(e.clone()));
                self.round_due |= round.answer.is_none() && self.backoff.until.is_some();
                self.end_round(round, Err(e));
            }
        }
    }

    fn check_book(&mut self, config: &Config, book: &OpenedBook) -> Result<(), SyncError> {
        let Some((key, changed)) = self.ensure_key(config, &book.id, &book.path) else { return Ok(()) };
        if changed {
            self.save();
        }
        let remote = self.server(config).pull(&key)?;
        self.answered = true;
        if let Some(rest) = self.rest.as_mut().filter(|rest| rest.allowed(config)) {
            rest.answered = true;
        }
        self.outcome(config, Ok(()));
        // Where the book is here already: nothing to go to.
        let remote = remote
            .filter(|remote| remote.position.as_ref() != Some(&book.local.position))
            .map(|remote| remote.read_under(config.matching, &key, &config.login().fingerprint()));
        let pushed = self.pushed(&book.id, remote.as_ref(), None);
        let remote = remote.map(|remote| self.number(&book.id, remote, None, pushed));
        self.weigh(config, &book.id, remote, None, book.local.at);
        Ok(())
    }

    /// Answers the *Sync now* waiting for `round`, if any: with `result` when
    /// that failed, else with what its own part gave.
    fn end_round(&mut self, round: Round, result: Result<(), SyncError>) {
        let Some((id, before)) = round.answer else { return };
        let result = result.and(before);
        log::info!("sync: checked the books being read: {}", super::result_label(&result));
        self.reply(Reply::Answered { id, result });
    }
}
