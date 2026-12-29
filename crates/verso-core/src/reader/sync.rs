//! When the reader talks to progress sync, as every reader decides it.
//! Opening the book and waking the device send a pull with the next page
//! shown, so what goes with it (the battery reading) is fresh; another
//! trigger, such as a reconnect's `Joined`, can wait for a page the same way
//! or go at once as the app's own `Job::Pull`. Close and sleep queue the page
//! when it moved since the open or the last send, or when a newer record
//! refused that send and the reader stayed over its offer (else the app
//! flushes what is pending), and while reading one is sent at most every
//! `send_every` minutes (never at 0); a new interval restarts the timer. Each
//! new page that reaches the screen, moved or not, is handed to the service
//! for *Sync now*.
//! A preview page (shown before the pages are counted) is neither handed
//! over nor sent. `Triggers` holds the state; the app builds the jobs, as
//! only it knows the book, the battery and the open's generation.
//!
//! *Sync now* sends the handed page without the reader queueing it. The app
//! passes on what the service really sent (`Service::take_sent`,
//! [`Triggers::confirmed`]) before each decision here, so that page isn't
//! queued again. It counts for that login only.
use crate::document::Position;
use crate::sync::config::Config;
use crate::sync::service::Trigger;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Triggers {
    /// A pull to send with the next page shown.
    pull_due: Option<Trigger>,
    /// The position queued last, or the one the book opened at: an
    /// unchanged page isn't sent again.
    sent: Option<Position>,
    /// An offer was dealt with since the last send: if a newer record
    /// stopped that one, the page goes again though it hasn't moved.
    dealt: bool,
    /// The page the service sent last, and the login it went to: while set, it
    /// counts instead of `sent`.
    confirmed: Option<(Position, String)>,
    /// The page shown, under its position in each layout since they came to it.
    here: Vec<Position>,
    /// The page last handed to the service for *Sync now*.
    handed: Option<Position>,
    /// When the next push while reading may go.
    next_push: Option<Instant>,
}

/// What a page that reached the screen sends (`Triggers::presented`).
#[derive(Debug, Default, PartialEq)]
pub struct Presented {
    /// Send a pull with this trigger.
    pub pull: Option<Trigger>,
    /// Hand the page to the service (`Service::set_page`).
    pub hand: bool,
    /// Push the page (`Trigger::Reading`); it is already counted as sent.
    pub push: bool,
}

impl Triggers {
    /// The book opened: a pull goes with its first page.
    pub fn opened() -> Self {
        Self { pull_due: Some(Trigger::Open), ..Self::default() }
    }

    /// Sync was turned on over the open book, perhaps after a while Off: as
    /// [`Self::opened`], but what was sent last stays, so a page not sent yet
    /// still goes.
    pub fn turned_on(&mut self) {
        let Self { sent, confirmed, here, .. } = std::mem::take(self);
        *self = Self { sent, confirmed, here, ..Self::opened() };
    }

    /// A pull goes with the next page shown (`Trigger::Wake` after a wake).
    pub fn pull_with_next_page(&mut self, trigger: Trigger) {
        self.pull_due = Some(trigger);
    }

    /// The reading interval changed: it starts again from the next page shown.
    pub fn interval_changed(&mut self) {
        self.next_push = None;
    }

    /// `page` reached the screen at `now`; `preview` when it sits at or
    /// just before the real page while pages are counted; `stopped` as in
    /// [`Self::push`].
    pub fn presented(
        &mut self,
        page: &Position,
        preview: bool,
        config: &Config,
        now: Instant,
        stopped: bool,
    ) -> Presented {
        let mut out = Presented { pull: self.pull_due.take(), ..Presented::default() };
        if preview {
            return out;
        }
        // The page the book opened at isn't sent back.
        self.sent.get_or_insert_with(|| page.clone());
        self.shows(page);
        if self.handed.as_ref() != Some(page) {
            self.handed = Some(page.clone());
            out.hand = true;
        }
        if config.send_every == 0 {
            return out;
        }
        let every = Duration::from_secs(60 * u64::from(config.send_every));
        let next = *self.next_push.get_or_insert(now + every);
        if config.sends_automatically() && now >= next && self.push(page, stopped) {
            self.next_push = Some(now + every);
            out.push = true;
        }
        out
    }

    /// Close, sleep, reading and quit: true when `page` moved since the last
    /// send (or the open) or [`Self::resends`], and is now counted as sent;
    /// the app sends it. Never before the opening page was presented: there
    /// is nothing it could have moved from. `stopped` is `Service::stopped`
    /// for the book.
    pub fn push(&mut self, page: &Position, stopped: bool) -> bool {
        if self.sent.is_none() || self.is_sent(page) && !self.resends(stopped) {
            return false;
        }
        self.on_server(page);
        true
    }

    /// The last send was refused and its offer has been dealt with since: the
    /// page goes again though it hasn't moved.
    pub fn resends(&self, stopped: bool) -> bool {
        self.dealt && stopped
    }

    /// The service sent `page`, handed over or pushed in this open, to `login`
    /// (`Service::take_sent`): the server has it, laid out anew since or not.
    pub fn confirmed(&mut self, page: Position, login: String) {
        let page = match self.here.last() {
            Some(now) if self.here.contains(&page) => now.clone(),
            _ => page,
        };
        self.confirmed = Some((page, login));
        self.dealt = false;
    }

    /// Sync goes to `login` now: what another one was sent doesn't count. True
    /// when that changed what counts as sent.
    pub fn login_is(&mut self, login: &str) -> bool {
        self.confirmed.take_if(|(_, to)| to != login).is_some()
    }

    /// The page shown isn't the one that counts as sent.
    pub fn unsent(&self) -> bool {
        self.here.last().is_some_and(|page| !self.is_sent(page))
    }

    /// `page` is on screen, other than in a new layout.
    pub fn shows(&mut self, page: &Position) {
        if self.here.last() != Some(page) {
            self.here = vec![page.clone()];
        }
    }

    /// The reader dealt with a newer record and didn't take its place.
    pub fn offer_dealt_with(&mut self) {
        self.dealt = true;
    }

    /// The login changed: an answer to the old server's offer says nothing
    /// about what the new one refuses. What was sent last stays, so a page
    /// not sent yet still goes.
    pub fn clear_dealt(&mut self) {
        self.dealt = false;
    }

    /// The server has `page`, or is about to: it isn't sent (back).
    pub fn on_server(&mut self, page: &Position) {
        self.sent = Some(page.clone());
        self.confirmed = None;
        self.dealt = false;
    }

    /// `page` is the one that counts as sent.
    pub fn is_sent(&self, page: &Position) -> bool {
        let sent = self.confirmed.as_ref().map(|(page, _)| page).or(self.sent.as_ref());
        sent == Some(page)
    }

    /// The page shown is `page` now, the same place in another layout: that
    /// is no move, and a refused send still goes again. `moved`: the reader
    /// left the page that counts as sent before, so this one doesn't.
    pub fn laid_out_again(&mut self, page: &Position, moved: bool) {
        if self.here.last() != Some(page) {
            self.here.push(page.clone());
        }
        if moved || self.sent.is_none() {
            return;
        }
        match &mut self.confirmed {
            Some((sent, _)) => *sent = page.clone(),
            None => self.sent = Some(page.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::config::Direction;

    #[test]
    fn pages_are_handed_once_and_sent_when_moved_at_most_every_interval() {
        let config = Config { on: true, send_every: 5, ..Config::default() };
        let page = |p: &str| Position(p.into());
        let t0 = Instant::now();
        let mut triggers = Triggers::opened();
        // A preview hands nothing, but the open's pull goes with it.
        let first = triggers.presented(&page("a"), true, &config, t0, false);
        assert_eq!(first, Presented { pull: Some(Trigger::Open), ..Presented::default() });
        assert!(!triggers.push(&page("a"), false), "nothing is sent before the opening page");
        assert_eq!(
            triggers.presented(&page("a"), false, &config, t0, false),
            Presented { hand: true, ..Presented::default() }
        );
        assert!(!triggers.push(&page("a"), false), "the page the book opened at isn't sent back");
        let minute = Duration::from_secs(60);
        assert!(!triggers.presented(&page("b"), false, &config, t0 + minute, false).push, "not before the interval");
        let due = triggers.presented(&page("c"), false, &config, t0 + 5 * minute, false);
        assert_eq!(due, Presented { pull: None, hand: true, push: true });
        assert!(!triggers.push(&page("c"), false), "already sent");
        assert!(!triggers.presented(&page("c"), false, &config, t0 + 11 * minute, false).hand, "handed once");
        // Any trigger can wait for the next page, a reconnect's too.
        triggers.pull_with_next_page(Trigger::Joined);
        assert_eq!(triggers.presented(&page("d"), true, &config, t0 + 11 * minute, false).pull, Some(Trigger::Joined));
        assert!(triggers.push(&page("d"), false), "close sends a moved page");
        // A refused send goes again only once its offer is dealt with, a new
        // layout in between or not, and once.
        assert!(!triggers.push(&page("d"), true), "the offer is still open");
        triggers.offer_dealt_with();
        assert!(!triggers.push(&page("d"), false), "that send wasn't refused");
        triggers.laid_out_again(&page("d2"), false);
        assert!(triggers.presented(&page("d2"), false, &config, t0 + 20 * minute, true).push);
        assert!(!triggers.push(&page("d2"), true), "sent again once");
        // Another login's answer resends nothing, and a moved page still goes.
        triggers.offer_dealt_with();
        triggers.clear_dealt();
        assert!(!triggers.push(&page("d2"), true));
        assert!(triggers.push(&page("d3"), true));
        // The page gone to instead isn't sent back.
        triggers.offer_dealt_with();
        triggers.on_server(&page("e"));
        assert!(!triggers.push(&page("e"), true));
        // Manual sending and an interval of 0 never push while reading.
        for config in [Config { send_every: 0, ..config.clone() }, Config { send: Direction::Manual, ..config.clone() }]
        {
            let mut triggers = Triggers::opened();
            triggers.presented(&page("a"), false, &config, t0, false);
            assert!(!triggers.presented(&page("b"), false, &config, t0 + 60 * minute, false).push);
        }
    }
}
