//! Progress sync's triggers in the reader. When to pull, push and hand a
//! page over is `verso_core::reader::sync`'s `Triggers`; this builds the
//! jobs. The pull that opening the book and waking the Kindle send goes with
//! the next page shown, so the battery reading in the bars is fresh; the
//! service decides from its settings whether it checks the server, sends what
//! is pending (a wake's) or answers from the record that stopped one of our
//! sends. A handed page (`set_page`) is what *Sync now* from Settings or the
//! Top Drawer sends, in Manual too. Nothing here waits: `verso-sync` does
//! the work, and its pull replies come back through the waker, dropped
//! unless they carry this open's generation and book. A new one goes to the
//! card (`offer`) while the reader is still on the page it opened at;
//! otherwise, and always after a wake, the newest waits in `State::pulled`
//! for the pill (`sync_pill`). An offer dealt with is recorded as
//! `sync_seen` through the position writer, and one taken only once its page
//! is on screen, or the next one if the reader went on before that
//! (`sync_landed`). Given up before, by a failed page, a close or another
//! login, it stays unanswered, and a page waiting to be sent stays too:
//! nothing goes out until then, and later the server's newer record refuses
//! it. The service also knows the open book, so *Sync now* from Settings
//! checks it too. Turning sync on or off in Settings starts or stops it for
//! the open book, and a page not sent yet goes once it is on again; another
//! login drops the old one's offers and replies and checks again
//! (`login_changed`). A saved highlight change
//! is told to the service (`Job::Annotated`), whatever the sync settings.
//!
//! What is sent is the last page that reached the screen in a full layout
//! (`State::presented`), never a Text preview or a page only received. The
//! page an accepted offer leads to is the server's already, and the same
//! place in another layout is no move, nor is a page *Sync now* already sent
//! (`note_sent`): `sync_displayed` notes the first two when
//! the page arrives, and `sync_presented` tells `Triggers` once it is on
//! screen. From accepting an offer until then nothing is sent, as the page
//! still up is older than the one taken.
//!
//! The reader's side: `start_sync`, `sync_config_changed`, `login_changed`,
//! `drop_server_offer`, `note_sent`, `sync_displayed`, `sync_on_target`,
//! `sync_presented`, `sync_landed`, `send_or_flush`, `sync_closed`, `sync_on_wake`,
//! `receive_sync`, `sync_later`, `jump_to_offer`, `record_sync_seen`.
use super::{EventCx, Page, Reader};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use verso_core::document::Position;
use verso_core::reader::offer::Source;
use verso_core::reader::sync::Triggers;
use verso_core::store::BookState;
use verso_core::sync::config::Config;
use verso_core::sync::service::{Book, Job, Reply, Trigger};
use verso_core::sync::{Local, Remote, Seen};

/// What the page displayed last means to sync once it is on screen.
#[derive(Debug, Default)]
enum Transition {
    #[default]
    None,
    /// The same place in another layout.
    Relayout,
    /// The place of this offer of the server's, or one gone on to from it.
    ServerLanding(Taken),
}

/// An offer of the server's the reader took.
#[derive(Debug)]
pub(super) struct Taken {
    remote: Remote,
    /// The reader went on elsewhere before its page was on screen.
    passed: bool,
}

#[derive(Default)]
pub(super) struct State {
    /// The open book, when sync isn't Off and its format syncs.
    book: Option<Book>,
    triggers: Triggers,
    /// The last page on screen that wasn't a preview, with its progress:
    /// what is sent.
    presented: Option<(Position, u32)>,
    /// The reader left the page last sent (or opened at): a new layout then
    /// doesn't make its page count as sent.
    moved: bool,
    /// The reader took this offer of the server's and its page isn't here yet.
    pub landing: Option<Taken>,
    transition: Transition,
    /// The server's newer position from another device, with our last
    /// push's timestamp, waiting for the pill.
    pub pulled: Option<(Remote, u64)>,
    /// The Kindle woke since the open: no more cards, only the pill.
    pub woke: bool,
    /// `pulled` found in a layout, for the pill (`sync_pill`).
    pub pill: Option<super::sync_pill::Pill>,
    /// The book thread is finding this remote's page for the pill.
    pub lookup: Option<(verso_core::document::thread::LocateRequest, Remote)>,
    /// Where the pill was drawn last, and whether the current touch
    /// started on it.
    pub rect: verso_core::geom::Rect,
    pub touch: bool,
}

impl Reader {
    /// The book opened with `saved`, or sync was turned on over it: a pull goes
    /// with the next page shown.
    pub(super) fn start_sync(&mut self, path: &std::path::Path, saved: &BookState) {
        let config = &self.settings.progress_sync;
        if !config.on || !verso_core::sync::config::syncable(path) {
            return;
        }
        let book = Book {
            id: self.id.clone(),
            path: path.to_path_buf(),
            seen: saved.sync_seen.clone(),
            last_read: saved.text_at(),
            details: self.sync_details.clone(),
        };
        let sync = self.store.sync();
        sync.set_open(book.clone(), self.bars.opened);
        self.sync.book = Some(book);
        self.sync.woke = false;
        self.sync.triggers.turned_on();
        self.sync.login_is(&self.settings.progress_sync);
        sync.set_waker(self.worker.waker());
    }

    /// Settings saved a new progress sync setup over the open book. Leaving
    /// Off starts sync for it as opening it would; going Off closes it for the
    /// service, so *Sync now* no longer checks it, and drops the server's
    /// offer. A page not sent by then, or read while Off, still goes once sync
    /// is on again. A new reading interval starts again from the next page
    /// shown.
    pub(super) fn sync_config_changed(&mut self, config: &Config) {
        let old = std::mem::replace(&mut self.settings.progress_sync, config.clone());
        if old.send_every != config.send_every {
            self.sync.triggers.interval_changed();
        }
        let was = old.on;
        if !was && config.on {
            // Not open yet: `annotations` starts sync with these settings.
            let Some(path) = self.book_path.clone() else { return };
            let saved = self.store.book(&self.id);
            self.start_sync(&path, &saved);
        } else if was && !config.on {
            if self.sync.book.take().is_some() {
                self.store.sync().closed(self.bars.opened);
            }
            self.login_changed();
        } else if was && old.login() != config.login() {
            self.login_changed();
        }
    }

    /// Another server, account or book naming, or Off: what the old one
    /// offered is dropped unrecorded, also one taken whose page isn't on
    /// screen, and the new one is checked with the next page shown. A page not
    /// sent yet still goes, to the new one.
    fn login_changed(&mut self) {
        let unseen = matches!(self.sync.transition, Transition::ServerLanding(_));
        if self.sync.landing.is_some() || unseen {
            // The page presented is older than the one the reader took: the
            // next frame says where they are. The new server doesn't have
            // the page taken, so it counts as a move. A new layout's page
            // (`Relayout`) stays none.
            self.sync.presented = None;
            self.sync.landing = None;
        }
        if unseen {
            self.sync.transition = Transition::None;
            self.sync.moved = true;
        }
        self.sync.pulled = None;
        self.sync.pill = None;
        self.sync.lookup = None;
        self.sync.rect = Default::default();
        self.sync.touch = false;
        self.sync.triggers.clear_dealt();
        self.sync.login_is(&self.settings.progress_sync);
        self.drop_server_offer();
        if self.settings.progress_sync.has_login() {
            self.sync.triggers.pull_with_next_page(Trigger::Open);
        }
    }

    fn drop_server_offer(&mut self) {
        self.offer.drop_server(|card| matches!(card.source, Source::Server(..)));
    }

    /// The service sent the page it was handed or given since: it isn't sent
    /// again. Asked before anything here depends on what counts as sent.
    fn note_sent(&mut self) {
        if self.sync.book.is_none() {
            return;
        }
        if let Some((page, login)) = self.store.sync().take_sent(self.bars.opened, &self.settings.progress_sync) {
            self.sync.triggers.confirmed(page, login);
            self.sync.moved = self.sync.triggers.unsent();
        }
    }

    /// Another page is about to replace the one shown (`display`).
    pub(super) fn sync_displayed(&mut self, page: &Page, layout_changed: bool) {
        if layout_changed {
            // Only a position outlives the layout; a page number is dropped.
            if self.pending_position.is_none() {
                self.sync.landing = None;
            }
            // A page taken but not on screen yet keeps its meaning.
            if !matches!(self.sync.transition, Transition::ServerLanding(_)) {
                self.sync.transition = Transition::Relayout;
            }
        } else if let Some(taken) = self.offer_landed(page) {
            self.sync.transition = Transition::ServerLanding(taken);
        } else {
            if let Transition::ServerLanding(taken) = &mut self.sync.transition {
                // Turned on before the page taken was on screen: the one
                // presented is still older than it. A repaint is no turn.
                taken.passed |= self.shown.as_ref().is_some_and(|shown| shown.position != page.position);
                self.sync.presented = None;
            } else {
                self.sync.transition = Transition::None;
            }
            // Here too, as a layout may land before this page is on screen.
            self.sync.moved |= self.shown.is_some();
        }
    }

    /// The server's offer the reader took, once `page` is where it leads, or
    /// where the reader went instead.
    fn offer_landed(&mut self, page: &Page) -> Option<Taken> {
        let here = self.jump == 0 && self.pending_position.is_none() && self.is_target(page);
        self.sync.landing.take_if(|_| here)
    }

    /// The target is the page shown already, so no page will be displayed
    /// for it: an offer that led there has landed.
    pub(super) fn sync_on_target(&mut self) {
        let Some(page) = self.shown.clone() else { return };
        let Some(taken) = self.offer_landed(&page) else { return };
        if self.sync.presented.as_ref().is_some_and(|(position, _)| *position == page.position) {
            // On screen: perhaps no frame follows to present it again.
            self.sync_landed(&taken, &page.position);
        } else {
            self.sync.transition = Transition::ServerLanding(taken);
        }
    }

    /// The page `position` of the offer taken is on screen: only now is the
    /// offer dealt with, and the server has the page. So is an offer the
    /// reader went on from, but its page is a move to send, unless they are
    /// back on the page last sent: that is staying.
    fn sync_landed(&mut self, taken: &Taken, position: &Position) {
        self.note_sent();
        if taken.passed {
            let back = self.sync.triggers.is_sent(position);
            self.record_sync_seen(&taken.remote, !back);
            self.sync.moved = !back;
        } else {
            self.record_sync_seen(&taken.remote, true);
            self.sync.on_server(position);
        }
    }

    /// The place an offer or the pill leads to, with the way back: its page
    /// when known, and its position unless it was found by its percentage.
    /// `server`: the server's record it comes from, which is recorded once its
    /// page is on screen and isn't sent back.
    pub(super) fn jump_to_offer(
        &mut self,
        page: Option<usize>,
        position: Option<Position>,
        server: Option<Remote>,
        cx: &mut EventCx,
    ) {
        let landing = server.filter(|_| self.sync.book.is_some());
        if let Some(remote) = &landing {
            // Not offered again on the way there.
            self.sync.pulled.take_if(|(r, _)| r.timestamp <= remote.timestamp);
            self.sync.pill.take_if(|pill| pill.remote.timestamp <= remote.timestamp);
        }
        let origin = self.back.take().or_else(|| self.here());
        match (position, page) {
            (Some(position), _) => {
                self.jump_to(page, position, landing, cx);
            }
            (None, Some(page)) => self.go_to_part(page, 0, false, landing, cx),
            (None, None) => {}
        }
        self.back = origin;
    }

    /// A frame reached the screen: the due pull, and a push while reading.
    /// While Off only the page is noted, for when sync is on again.
    pub(super) fn sync_presented(&mut self, now: Instant) {
        let Some(page) = self.shown.clone() else { return };
        self.note_sent();
        // A preview sits at or just before the real page: nothing of it is
        // handed over or sent, as `lifecycle::save` saves nothing of it.
        let preview = self.bars.pages_stale;
        // A new layout was asked for since the page taken was displayed:
        // `save` leaves its place to that layout, so the offer waits for it
        // too. Recorded now, a close before then would lose both.
        let unsaved =
            matches!(self.sync.transition, Transition::ServerLanding(_)) && page.generation != self.cache.generation;
        if !preview && !unsaved {
            match std::mem::take(&mut self.sync.transition) {
                Transition::ServerLanding(taken) => self.sync_landed(&taken, &page.position),
                Transition::Relayout => self.sync.triggers.laid_out_again(&page.position, self.sync.moved),
                Transition::None => {
                    self.sync.triggers.shows(&page.position);
                    self.sync.moved |= self.sync.presented.as_ref().is_some_and(|(p, _)| *p != page.position);
                    // Back on the page last sent: nothing is left to send.
                    self.sync.moved &= !self.sync.triggers.is_sent(&page.position);
                }
            }
            self.sync.presented = Some((page.position.clone(), page.progress));
        }
        if self.sync.book.is_none() {
            return;
        }
        // Nor is a page left for the server's, still on its way.
        let held = preview || self.sync.taken().is_some();
        let stopped = self.send_stopped();
        let mut due = self.sync.triggers.presented(&page.position, held, &self.settings.progress_sync, now, stopped);
        let battery = self.bars.battery;
        if let Some(trigger) = due.pull.take_if(|_| self.sync.taken().is_some()) {
            // It may send what is waiting too (a wake's): after the landing.
            self.sync.triggers.pull_with_next_page(trigger);
        }
        let Some(book) = &self.sync.book else { return };
        if let Some(trigger) = due.pull {
            let job = Job::Pull { book: book.clone(), generation: self.bars.opened, trigger, battery };
            self.store.sync().send(job);
        }
        if due.hand {
            self.store.sync().set_page(self.bars.opened, local(&page.position, page.progress));
        }
        if due.push {
            self.send_push(Trigger::Reading);
        }
    }

    /// The book closes: sends the page if it moved, else flushes anything
    /// still waiting from an offline reading or sleep send, and tells the
    /// service *Sync now* no longer checks it.
    pub(super) fn sync_closed(&mut self) {
        self.send_or_flush(Trigger::Close);
        if self.sync.book.is_some() {
            self.store.sync().closed(self.bars.opened);
        }
    }

    /// Quitting: queues the page presented last when it moved, without
    /// sending it (exit doesn't wait for the network). The next launch's
    /// first send takes it; the book reopens on it as already sent.
    pub(super) fn sync_quit(&mut self) {
        if let Some((book, local)) = self.sync_due() {
            self.store.sync().send(Job::Queue { book, local });
        }
    }

    /// Tells sync once highlights are saved, whatever the sync settings
    /// (`sync.book` is `None` while Off).
    pub(super) fn sync_annotated(&mut self) {
        if std::mem::take(&mut self.annotations.saved) {
            self.store.sync().send(Job::Annotated { book: self.id.clone() });
        }
    }

    /// Sleep: sends the page if it moved, else what is still waiting
    /// (positions and highlights).
    pub(super) fn sync_sleep(&mut self) {
        self.send_or_flush(Trigger::Sleep);
    }

    /// Close and sleep: sends the page presented last when it moved, else
    /// what is still waiting. Neither on the way to an offer's page: what
    /// waits is older, and a server that only moves forward would take one
    /// further on.
    fn send_or_flush(&mut self, trigger: Trigger) {
        let battery = self.bars.battery;
        if let Some((book, local)) = self.sync_due() {
            self.store.sync().send(Job::Push { book, local, trigger, battery });
        } else if self.sync.book.is_some() && self.sync.taken().is_none() {
            self.store.sync().send(Job::Flush { trigger, battery });
        }
    }

    /// The page presented last, when it is due at close, sleep or quit; it
    /// counts as sent from now on. None while an accepted offer's page isn't
    /// on screen: the one that is would go over it.
    fn sync_due(&mut self) -> Option<(Book, Local)> {
        if self.sync.taken().is_some() {
            return None;
        }
        self.note_sent();
        let stopped = self.send_stopped();
        let State { book: Some(book), presented: Some((position, progress)), triggers, moved, .. } = &mut self.sync
        else {
            return None;
        };
        if !triggers.push(position, stopped) {
            return None;
        }
        *moved = false;
        Some((book.clone(), local(position, *progress)))
    }

    /// Sends the page just presented, which `Triggers` already counts as sent.
    fn send_push(&mut self, trigger: Trigger) {
        let (Some(book), Some((position, progress))) = (&self.sync.book, &self.sync.presented) else { return };
        let local = local(position, *progress);
        self.store.sync().send(Job::Push { book: book.clone(), local, trigger, battery: self.bars.battery });
        self.sync.moved = false;
    }

    /// A newer record stopped the open book's last send.
    fn send_stopped(&self) -> bool {
        self.sync.book.as_ref().is_some_and(|book| self.store.sync().stopped(&book.id))
    }

    /// The Kindle woke: a pull goes with the next page shown.
    pub(super) fn sync_on_wake(&mut self) {
        self.sync.woke = true;
        if self.sync.book.is_some() {
            self.sync.triggers.pull_with_next_page(Trigger::Wake);
        }
    }

    #[cfg(test)]
    pub(crate) fn woke_for_sync(&self) -> bool {
        self.sync.woke
    }

    /// Takes the pull replies: a new position for this open is offered,
    /// the rest (an earlier open's, another login's, one already dealt with)
    /// dropped.
    pub(super) fn receive_sync(&mut self, cx: &mut EventCx) {
        if self.sync.book.is_none() {
            return;
        }
        let config = &self.settings.progress_sync;
        let login = config.has_login().then(|| config.login().fingerprint());
        for reply in self.store.sync().take_pulls() {
            let Some(book) = &self.sync.book else { return };
            let Reply::Pulled { generation, id, remote, pushed, ours } = reply else { continue };
            if generation != self.bars.opened || id != book.id {
                log::debug!("sync: dropping a reply for an earlier open");
                continue;
            }
            if login.is_none() || remote.as_ref().is_some_and(|remote| remote.login != login) {
                log::debug!("sync: dropping a reply for another login");
                continue;
            }
            // The offer the reader is on the way to counts as seen here.
            let taken = self.sync.taken().map(Seen::of);
            let new = |remote: &Remote| {
                [book.seen.as_ref(), taken.as_ref()]
                    .into_iter()
                    .all(|seen| verso_core::sync::fresh(remote, &ours, seen, pushed))
            };
            match remote {
                Some(remote) if new(&remote) => {
                    log::info!("sync: the server has a newer position from another device");
                    self.offer_server(remote, pushed, cx);
                }
                _ => {}
            }
        }
    }

    /// A new position the card can't offer waits for the pill, unless a
    /// newer one already does. Undated records can share a number.
    pub(super) fn sync_later(&mut self, remote: Remote, pushed: u64) {
        if self
            .sync
            .pulled
            .as_ref()
            .is_none_or(|(r, _)| r.timestamp < remote.timestamp || r.timestamp == remote.timestamp && *r != remote)
        {
            self.sync.pulled = Some((remote, pushed));
        }
    }

    /// The server's position was offered and dealt with: later pulls and
    /// pushes for this open see it, and the next open reads it from
    /// `books/<id>.json`. `taken`: the reader went there, so a page still to
    /// send is given up; otherwise one that was refused may go again.
    pub(super) fn record_sync_seen(&mut self, remote: &Remote, taken: bool) {
        // One dismissed on the way to `remote` may be newer: it stays seen.
        let newer = self.sync.book.as_ref().and_then(|book| book.seen.clone());
        let newer = newer.filter(|seen| seen.covers(remote) && seen.timestamp > remote.timestamp);
        let seen = newer.unwrap_or_else(|| Seen::of(remote));
        if !taken {
            self.sync.triggers.offer_dealt_with();
        }
        if let Some(book) = &mut self.sync.book {
            if taken {
                self.store.sync().send(Job::Settled { book: book.id.clone(), seen: seen.clone(), taken });
            }
            book.seen = Some(seen.clone());
            self.store.sync().set_open(book.clone(), self.bars.opened);
        }
        self.sync.pulled.take_if(|(r, _)| r.timestamp <= seen.timestamp);
        self.persistence.save_sync_seen(seen);
    }
}

impl State {
    /// The server's offer the reader took, until its page is on screen.
    fn taken(&self) -> Option<&Remote> {
        let taken = self.landing.as_ref().or(match &self.transition {
            Transition::ServerLanding(taken) => Some(taken),
            _ => None,
        });
        taken.map(|taken| &taken.remote)
    }

    /// The reader goes somewhere: to `offer`'s page, or on from one taken
    /// before, which the next page on screen then answers.
    pub fn go(&mut self, offer: Option<Remote>) {
        match offer {
            Some(remote) => self.landing = Some(Taken { remote, passed: false }),
            None => {
                if let Some(taken) = &mut self.landing {
                    taken.passed = true;
                }
            }
        }
    }

    /// The login the open book syncs with: a page another one was sent isn't
    /// on this server.
    fn login_is(&mut self, config: &Config) {
        if config.has_login() && self.triggers.login_is(&config.login().fingerprint()) {
            self.moved = self.triggers.unsent();
        }
    }

    /// `page` is on screen and the server has it.
    fn on_server(&mut self, page: &Position) {
        self.triggers.on_server(page);
        self.moved = false;
    }
}

/// A page as a position to send, read now.
fn local(position: &Position, progress: u32) -> Local {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Local { position: position.clone(), progress, at }
}
