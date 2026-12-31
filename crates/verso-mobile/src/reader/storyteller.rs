//! Storyteller v2 reading-position sync for an open `ReaderSession`.
//!
//! Each rendered page carries its own Readium locator so closing never
//! waits for the book thread. Incoming Storyteller offers surface through the same
//! `ReaderEvent::SyncOffer` channel as KOSync/Readest.

use verso_core::document::Position;
use verso_core::document::thread::{Command, Page};
use verso_core::reader::offer::page_by_progress;
use verso_core::stats::tracker::Moment;
use verso_core::storyteller::StorytellerSource;
use verso_core::storyteller::sync::{
    OpenBookSync, ResolvedLocator, StorytellerPosition, SyncEvent as CoreSyncEvent, SyncJob as CoreSyncJob,
};
use verso_core::sync::service::Trigger;

use super::history::Leave;
use super::types::{ReaderSyncOffer, SyncOfferForm};
use super::{Phase, Session};

#[derive(Default)]
pub(super) struct StorytellerState {
    source: Option<StorytellerSource>,
    sign_out_epoch: u64,
    shown: bool,
    read_at_ms: u64,
    moved: bool,
    next_request: u64,
    found: Option<FoundOffer>,
    landing: Option<u64>,
    pull_pending: bool,
    /// The app came back: an offer still shown is decided anew.
    anew: bool,
}

struct FoundOffer {
    position: StorytellerPosition,
    resolving: Option<(u64, u64)>,
    place: Option<(u64, usize, Option<Position>)>,
    offset: Option<u64>,
    form: Option<SyncOfferForm>,
}

impl Session {
    fn settle_storyteller(&mut self, timestamp_ms: u64, taken: bool) {
        self.storyteller.read_at_ms = self.storyteller.read_at_ms.max(timestamp_ms);
        self.storyteller_sync.send(CoreSyncJob::Settled { book_id: self.book.id.clone(), timestamp_ms, taken });
    }

    pub(super) fn start_storyteller(&mut self, last_read: u64) {
        let Some(source) = self.book.storyteller.clone() else { return };
        let epoch = self.storyteller_sync.sign_out_epoch();
        let read_at_ms = self.storyteller_sync.initial_timestamp(&self.book.id, last_read);
        self.storyteller =
            StorytellerState { source: Some(source.clone()), sign_out_epoch: epoch, read_at_ms, ..Default::default() };
        self.storyteller_sync.set_open_reader(Some(OpenBookSync {
            book_id: self.book.id.clone(),
            source: source.clone(),
            generation: self.opened,
            local: None,
        }));
        self.storyteller_sync.send(CoreSyncJob::Pull {
            book_id: self.book.id.clone(),
            source,
            local_timestamp_ms: (read_at_ms > 0).then_some(read_at_ms),
            generation: self.opened,
        });
    }

    fn current_storyteller_position(&self) -> Option<StorytellerPosition> {
        let page = self.shown.as_ref()?;
        let mut locator = page.storyteller_locator.clone()?;
        // While a new layout is under way the Contents may be its already.
        if page.generation == self.cache.generation
            && let Some(title) = verso_core::reader::chapter_title(&self.toc, page.number)
        {
            locator.set_title(&title);
        }
        let timestamp = self.storyteller.read_at_ms;
        Some(StorytellerPosition { locator, timestamp })
    }

    pub(super) fn storyteller_presented(&mut self, new: bool, relaid: bool, at: Moment) {
        if self.storyteller.source.is_none() {
            return;
        }
        self.check_storyteller_sign_out();
        let Some(page) = self.shown.clone() else { return };
        let landed = self.jump == 0 && self.target == (page.number, page.part);
        let relaid = relaid || self.anchor_held == Some((page.generation, page.number, page.part));

        if !self.storyteller.shown {
            self.storyteller.shown = true;
        } else if new
            && landed
            && let Some(timestamp_ms) = self.storyteller.landing.take()
        {
            self.storyteller.moved = false;
            self.settle_storyteller(timestamp_ms, true);
        } else if new && !relaid && self.storyteller.landing.is_none() {
            self.storyteller.moved = true;
            if !self.selection.active()
                && let Some(found) = self.storyteller.found.take()
            {
                if found.form.is_some() {
                    self.settle_storyteller(found.position.timestamp, false);
                    self.tell_offer();
                } else {
                    self.storyteller.found = Some(found);
                }
            }
            self.storyteller.read_at_ms =
                self.storyteller_sync.moved_at(&self.book.id, self.storyteller.read_at_ms, at.unix);
        }

        if self.storyteller.landing.is_none() {
            if new
                && self.storyteller.read_at_ms > 0
                && let Some(position) = self.current_storyteller_position()
            {
                self.storyteller_sync.update_reader_position(&self.book.id, position);
            }
            if std::mem::take(&mut self.storyteller.pull_pending)
                && let Some(source) = self.storyteller.source.clone()
            {
                self.storyteller_sync.send(CoreSyncJob::Pull {
                    book_id: self.book.id.clone(),
                    source,
                    local_timestamp_ms: (self.storyteller.read_at_ms > 0).then_some(self.storyteller.read_at_ms),
                    generation: self.opened,
                });
            }
        }
        self.resolve_storyteller_offer();
    }

    pub(super) fn storyteller_leaves(&mut self, trigger: Trigger) {
        let Some(source) = self.storyteller.source.clone() else { return };
        if self.storyteller.landing.is_none() {
            if self.storyteller.moved
                && let Some(position) = self.current_storyteller_position()
            {
                self.storyteller.moved = false;
                self.storyteller_sync.send(CoreSyncJob::Push { book_id: self.book.id.clone(), source, position });
            } else {
                self.storyteller_sync.send(CoreSyncJob::Flush);
            }
        }
        if trigger == Trigger::Close {
            self.storyteller_sync.set_open_reader(None);
            self.storyteller = StorytellerState::default();
        }
    }

    pub(super) fn storyteller_returned(&mut self) {
        let Some(source) = self.storyteller.source.clone() else { return };
        self.check_storyteller_sign_out();
        self.storyteller.anew = true;
        // Progress sync resets this only once it has started, which it may never here.
        self.sync.touched = false;
        if self.storyteller.landing.is_some() {
            self.storyteller.pull_pending = true;
            return;
        }
        self.storyteller_sync.send(CoreSyncJob::Pull {
            book_id: self.book.id.clone(),
            source,
            local_timestamp_ms: (self.storyteller.read_at_ms > 0).then_some(self.storyteller.read_at_ms),
            generation: self.opened,
        });
    }

    pub(super) fn storyteller_reconnected(&mut self) {
        if self.phase != Phase::Open {
            return;
        }
        let Some(source) = self.storyteller.source.clone() else { return };
        self.check_storyteller_sign_out();
        if self.storyteller.landing.is_some() {
            if !self.sync.away {
                self.storyteller.pull_pending = true;
            }
            return;
        }
        if self.storyteller.moved
            && let Some(position) = self.current_storyteller_position()
        {
            self.storyteller.moved = false;
            self.storyteller_sync.send(CoreSyncJob::Push {
                book_id: self.book.id.clone(),
                source: source.clone(),
                position,
            });
        }
        if !self.sync.away {
            self.storyteller_sync.send(CoreSyncJob::Pull {
                book_id: self.book.id.clone(),
                source,
                local_timestamp_ms: (self.storyteller.read_at_ms > 0).then_some(self.storyteller.read_at_ms),
                generation: self.opened,
            });
        }
    }

    fn check_storyteller_sign_out(&mut self) {
        let epoch = self.storyteller_sync.sign_out_epoch();
        if epoch != self.storyteller.sign_out_epoch {
            self.storyteller.sign_out_epoch = epoch;
            self.storyteller.landing = None;
            self.storyteller.pull_pending = false;
            if self.storyteller.found.take().is_some() {
                self.tell_offer();
            }
        }
    }

    pub(super) fn receive_storyteller(&mut self) {
        if self.storyteller.source.is_none() {
            return;
        }
        self.check_storyteller_sign_out();
        for event in self.storyteller_sync.take_reader_offers() {
            let CoreSyncEvent::Offer { book_id, generation, position, .. } = event else { continue };
            if book_id != self.book.id
                || generation.is_some_and(|g| g != self.opened)
                || self.sync.away
                || self.storyteller.landing.is_some()
            {
                continue;
            }
            self.storyteller_offered(*position);
        }
        self.resolve_storyteller_offer();
    }

    fn storyteller_offered(&mut self, position: StorytellerPosition) {
        let anew = std::mem::take(&mut self.storyteller.anew);
        if let Some(found) =
            self.storyteller.found.as_mut().filter(|found| found.position.timestamp == position.timestamp)
        {
            if anew {
                found.form = None;
            }
            return;
        }
        self.storyteller.found = Some(FoundOffer { position, resolving: None, place: None, offset: None, form: None });
    }

    fn resolve_storyteller_offer(&mut self) {
        let generation = self.cache.generation;
        if !self.laid_out() || self.shown.as_ref().is_none_or(|page| page.generation != generation) {
            return;
        }
        let Some(found) = &mut self.storyteller.found else { return };
        if found.place.as_ref().is_some_and(|(of, _, _)| *of == generation) {
            return self.decide_storyteller_offer();
        }
        if found.resolving.is_some_and(|(of, _)| of == generation) {
            return;
        }
        if self.fixed {
            let resolved = found.position.locator.total_progression().map(|p| {
                let (page, progress) = page_by_progress(p, self.pages);
                ResolvedLocator::TotalProgression { page, progress }
            });
            self.apply_storyteller_resolved(generation, resolved);
            return;
        }
        self.storyteller.next_request += 1;
        let request_id = self.storyteller.next_request;
        let locator = found.position.locator.clone();
        found.resolving = Some((generation, request_id));
        self.send(Command::ResolveStorytellerLocator { generation, request_id, locator });
    }

    pub(super) fn receive_storyteller_resolved(
        &mut self,
        generation: u64,
        request_id: u64,
        resolved: Option<ResolvedLocator>,
    ) {
        let Some(found) = &mut self.storyteller.found else { return };
        if found.resolving != Some((generation, request_id)) {
            return;
        }
        found.resolving = None;
        if generation == self.cache.generation {
            self.apply_storyteller_resolved(generation, resolved);
        }
    }

    fn apply_storyteller_resolved(&mut self, generation: u64, resolved: Option<ResolvedLocator>) {
        let Some(found) = &mut self.storyteller.found else { return };
        let (page, position) = match resolved {
            Some(ResolvedLocator::Element { position, page }) => (page, Some(position)),
            Some(ResolvedLocator::TotalProgression { page, .. }) => (page, None),
            None => match found.position.locator.total_progression() {
                Some(p) => (page_by_progress(p, self.pages).0, None),
                None => {
                    let timestamp_ms = found.position.timestamp;
                    self.storyteller.found = None;
                    self.settle_storyteller(timestamp_ms, false);
                    self.tell_offer();
                    return;
                }
            },
        };
        let page = page.min(self.pages.saturating_sub(1));
        found.place = Some((generation, page, position));
        found.offset = None;
        if !self.fixed {
            self.ask(page, 0, true);
        }
        self.decide_storyteller_offer();
    }

    pub(super) fn storyteller_offer_drawn(&mut self, page: &Page) {
        if let Some(found) = &mut self.storyteller.found
            && found.place.as_ref().is_some_and(|(g, num, _)| (*g, *num) == (page.generation, page.number))
            && page.part == 0
            && found.offset != page.offset
        {
            found.offset = page.offset;
            self.tell_offer();
        }
    }

    fn decide_storyteller_offer(&mut self) {
        let generation = self.cache.generation;
        let Some(here) = self.shown.as_ref().filter(|page| page.generation == generation).map(|page| page.number)
        else {
            return;
        };
        let Some(found) = &self.storyteller.found else { return };
        let Some((_, page, _)) = found.place.as_ref().filter(|(of, _, _)| *of == generation) else { return };
        let page = *page;
        if found.form.is_some() {
            return self.tell_offer();
        }
        if self.jump != 0 || self.shown.as_ref().is_some_and(|p| self.target != (p.number, p.part)) {
            return;
        }
        if page == here {
            let timestamp_ms = found.position.timestamp;
            self.storyteller.found = None;
            self.settle_storyteller(timestamp_ms, false);
            return self.tell_offer();
        }
        let bare = !self.covered && !self.selection.active() && !self.search.active() && self.adjusting.is_none();
        let fresh = bare && !self.sync.touched && !self.sync.chosen;
        let form = if fresh { SyncOfferForm::Card } else { SyncOfferForm::Pill };
        if let Some(found) = &mut self.storyteller.found {
            found.form = Some(form);
        }
        self.tell_offer();
    }

    pub(super) fn storyteller_offer_snapshot(&self) -> Option<ReaderSyncOffer> {
        let found = self.storyteller.found.as_ref()?;
        let form = found.form?;
        let (_, page, _) = found.place.as_ref()?;
        Some(ReaderSyncOffer {
            form,
            device: "Storyteller".to_owned(),
            left_at: found.position.timestamp / 1000,
            progress: self.share_of_page(*page),
            label: self.page_numbering().point_label(*page, found.offset),
            from_label: self.label_here(),
        })
    }

    pub(super) fn accept_storyteller_offer(&mut self) -> bool {
        let generation = self.cache.generation;
        if !self.laid_out() || self.storyteller.landing.is_some() {
            return false;
        }
        let asks = |found: &mut FoundOffer| {
            matches!(found.form, Some(SyncOfferForm::Card | SyncOfferForm::Pill))
                && found.place.as_ref().is_some_and(|(of, _, _)| *of == generation)
        };
        let Some(FoundOffer { position, place: Some((_, page, cre_pos)), .. }) = self.storyteller.found.take_if(asks)
        else {
            return false;
        };
        self.sync.touched = true;
        self.sync.chosen = false;
        if self.shown.as_ref().is_some_and(|shown| (shown.generation, shown.number) == (generation, page)) {
            self.settle_storyteller(position.timestamp, true);
        } else {
            self.remember(Leave::Jump);
            match cre_pos {
                Some(pos) => self.jump_to(pos),
                None => drop(self.go_to(page, 0, false)),
            }
            self.storyteller.landing = Some(position.timestamp);
        }
        self.tell_offer();
        true
    }

    pub(super) fn dismiss_storyteller_offer(&mut self) -> bool {
        let Some(found) = self.storyteller.found.take_if(|found| found.form.is_some()) else { return false };
        self.sync.touched = true;
        self.settle_storyteller(found.position.timestamp, false);
        self.tell_offer();
        true
    }

    pub(super) fn storyteller_landing_lost(&mut self) {
        if self.storyteller.landing.take().is_some() {
            self.storyteller.found = None;
            self.tell_offer();
        }
    }
}

#[cfg(test)]
#[test]
fn a_return_decides_a_pill_found_again_anew() {
    use super::tests::{Shelf, laid_out, present};
    use verso_core::lock::MutexExt;
    use verso_core::storyteller::Edition;
    use verso_core::storyteller::sync::ReadiumLocator;

    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    let mut reader = session.state.lock_unpoisoned();
    reader.storyteller.source =
        Some(StorytellerSource { server_id: "server".into(), book_uuid: "test".into(), edition: Edition::Readaloud });
    let elsewhere = reader.shown.as_ref().unwrap().number + 1;
    let position = StorytellerPosition { timestamp: 1, locator: ReadiumLocator::default() };
    reader.storyteller.found = Some(FoundOffer {
        position: position.clone(),
        resolving: None,
        place: Some((reader.cache.generation, elsewhere, None)),
        offset: None,
        form: Some(SyncOfferForm::Pill),
    });
    reader.sync.touched = true;
    reader.storyteller_returned();
    reader.storyteller_offered(position);
    reader.resolve_storyteller_offer();
    assert_eq!(reader.storyteller.found.as_ref().and_then(|found| found.form), Some(SyncOfferForm::Card));
}

#[cfg(test)]
#[test]
fn settling_without_a_jump_sets_the_floor_for_the_next_turn() {
    use super::tests::{Shelf, laid_out, present};
    use verso_core::lock::MutexExt;
    use verso_core::storyteller::Edition;
    use verso_core::storyteller::sync::ReadiumLocator;

    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    let mut reader = session.state.lock_unpoisoned();
    reader.storyteller.source =
        Some(StorytellerSource { server_id: "server".into(), book_uuid: "test".into(), edition: Edition::Readaloud });
    reader.storyteller.shown = true;
    let generation = reader.cache.generation;
    let here = reader.shown.as_ref().unwrap().number;
    let offer = |timestamp| FoundOffer {
        position: StorytellerPosition { timestamp, locator: ReadiumLocator::default() },
        resolving: None,
        place: Some((generation, here, None)),
        offset: None,
        form: Some(SyncOfferForm::Pill),
    };
    let now = Moment::now();
    let base = now.unix * 1000;
    reader.storyteller.found = Some(offer(base));
    assert!(reader.dismiss_storyteller_offer());
    assert_eq!(reader.storyteller.read_at_ms, base);
    reader.storyteller.found = Some(offer(base + 1));
    assert!(reader.accept_storyteller_offer());
    assert_eq!(reader.storyteller.read_at_ms, base + 1);
    reader.storyteller.found = Some(FoundOffer { form: None, ..offer(base + 2) });
    reader.decide_storyteller_offer();
    assert_eq!(reader.storyteller.read_at_ms, base + 2);
    reader.storyteller.found = Some(offer(base + 3));
    reader.apply_storyteller_resolved(generation, None);
    assert_eq!(reader.storyteller.read_at_ms, base + 3);
    reader.storyteller.found = Some(offer(base + 4));
    reader.storyteller_presented(true, false, now);
    assert_eq!(reader.storyteller.read_at_ms, base + 5, "reading past the offer settles it before the turn");
    reader.storyteller_presented(true, false, now);
    assert_eq!(reader.storyteller.read_at_ms, base + 6);
}

/// Closing between a new layout's Contents and its first page: the page still
/// up has the old layout's number, which names another chapter by then.
#[cfg(test)]
#[test]
fn a_page_of_the_old_layout_takes_no_title_from_the_new_contents() {
    use super::tests::{Shelf, laid_out, present};
    use verso_core::lock::MutexExt;

    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    let mut reader = session.state.lock_unpoisoned();
    let mut shown = (**reader.shown.as_ref().unwrap()).clone();
    shown.storyteller_locator = Some(Default::default());
    reader.shown = Some(std::sync::Arc::new(shown));
    let title = |reader: &Session| reader.current_storyteller_position().unwrap().locator.title;
    assert!(title(&reader).is_some());
    let next = reader.cache.generation + 1;
    reader.cache.reset(next);
    assert_eq!(title(&reader), None);
}

#[cfg(test)]
#[test]
fn leaving_reconnecting_or_presenting_while_landing_never_pushes_the_old_page() {
    use super::tests::{Shelf, laid_out, present};
    use crate::app::NetworkLink;
    use crate::credentials::tests::{FakeCipher, next_event};
    use crate::storyteller::StorytellerEvent;
    use std::time::{Duration, Instant};
    use verso_core::lock::MutexExt;
    use verso_core::net::test_server::{Reply as Serve, Request, Server};
    use verso_core::storyteller::Edition;
    use verso_core::storyteller::sync::{ReadiumLocations, ReadiumLocator};

    const UUID: &str = "11111111-1111-4111-8111-111111111111";
    const TOKEN: &str = "tok-storyteller-landing";

    let server = Server::answering(|request: &Request| {
        let path = request.path.split('?').next().unwrap();
        if path == "/api/v2/server/public" {
            return Serve::Ok(br#"{"id": "server-7"}"#.to_vec());
        }
        if path == "/api/v2/books" {
            return Serve::Ok(b"[]".to_vec());
        }
        if path == format!("/api/v2/books/{UUID}/positions") {
            if request.method == "POST" {
                return Serve::Status(204);
            }
            return Serve::Status(404);
        }
        Serve::Status(404)
    });

    let shelf = Shelf::new(&["reader.epub"]);
    let secrets = shelf.dir.path().join("no_backup").display().to_string();
    next_event(&shelf.app.open_credentials(secrets, FakeCipher::new()).unwrap());
    shelf.app.set_network_link(NetworkLink::Connected).unwrap();
    let storyteller = shelf.app.storyteller().unwrap();
    let sign_in_id = storyteller.sign_in_with_token(server.base.clone(), TOKEN.into()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !storyteller
        .drain()
        .unwrap()
        .into_iter()
        .any(|e| matches!(e, StorytellerEvent::Answered { request_id, problem: None } if request_id == sign_in_id))
    {
        assert!(Instant::now() < deadline, "sign in timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut settings = shelf.app.settings().unwrap();
    settings.storyteller_sync = true;
    shelf.app.update_settings(settings).unwrap();

    let session = shelf.open("reader.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    let source =
        StorytellerSource { server_id: "server-7".into(), book_uuid: UUID.into(), edition: Edition::Readaloud };
    let now = Moment::now();
    let old_ts = now.unix * 1000;
    let offer_ts = old_ts + 5_000;

    let methods = || {
        // Wait briefly for the Storyteller worker thread to process queued jobs.
        std::thread::sleep(Duration::from_millis(50));
        server
            .requests
            .lock()
            .unwrap()
            .drain(..)
            .filter(|r| r.path.ends_with("/positions"))
            .map(|r| r.method)
            .collect::<Vec<_>>()
    };

    let mut reader = session.state.lock_unpoisoned();
    let mut shown = (**reader.shown.as_ref().unwrap()).clone();
    shown.storyteller_locator = Some(ReadiumLocator {
        href: "old.xhtml".into(),
        media_type: "application/xhtml+xml".into(),
        title: None,
        locations: Some(ReadiumLocations { total_progression: Some(0.1), ..Default::default() }),
    });
    reader.shown = Some(std::sync::Arc::new(shown));
    reader.storyteller.source = Some(source.clone());
    reader.storyteller.shown = true;
    reader.storyteller.moved = true;
    reader.storyteller.read_at_ms = old_ts;
    reader.storyteller_sync.set_open_reader(Some(OpenBookSync {
        book_id: reader.book.id.clone(),
        source: source.clone(),
        generation: reader.opened,
        local: None,
    }));
    // Offer accepted and still landing on a different page.
    reader.storyteller.landing = Some(offer_ts);
    reader.target = (reader.shown.as_ref().unwrap().number + 5, 0);
    methods();

    // Non-landing present must not bump read_at_ms or update open_reader.local.
    reader.storyteller_presented(true, false, now);
    assert_eq!(reader.storyteller.read_at_ms, old_ts);
    assert_eq!(reader.storyteller_sync.open_book().and_then(|o| o.local), None);

    // Backgrounding, reconnecting, and returning while landing must neither push nor pull.
    reader.storyteller_leaves(Trigger::Sleep);
    reader.storyteller_reconnected();
    reader.storyteller_returned();
    assert!(reader.storyteller.moved);
    assert!(reader.storyteller.pull_pending);
    assert_eq!(methods(), Vec::<String>::new());

    // Once the target page lands, it settles, updates open_reader.local, and runs the deferred pull.
    let landed_page = reader.target;
    let mut landed = (**reader.shown.as_ref().unwrap()).clone();
    landed.number = landed_page.0;
    landed.part = landed_page.1;
    landed.storyteller_locator = Some(ReadiumLocator {
        href: "landed.xhtml".into(),
        media_type: "application/xhtml+xml".into(),
        title: None,
        locations: Some(ReadiumLocations { total_progression: Some(0.8), ..Default::default() }),
    });
    reader.shown = Some(std::sync::Arc::new(landed));
    reader.storyteller_presented(true, false, now);
    assert_eq!(reader.storyteller.landing, None);
    assert!(!reader.storyteller.moved);
    assert_eq!(reader.storyteller.read_at_ms, offer_ts);
    assert!(!reader.storyteller.pull_pending);
    assert_eq!(
        reader.storyteller_sync.open_book().and_then(|o| o.local).map(|p| p.locator.href),
        Some("landed.xhtml".into())
    );
    let pull_deadline = Instant::now() + Duration::from_secs(5);
    let mut after_land = Vec::new();
    while !after_land.contains(&"GET".to_owned()) {
        assert!(Instant::now() < pull_deadline, "deferred pull never ran: {after_land:?}");
        after_land.extend(methods());
    }
    assert!(!after_land.contains(&"POST".to_owned()), "landing never pushed: {after_land:?}");

    // Closing while landing also skips pushing and clears open_reader.
    reader.storyteller.moved = true;
    reader.storyteller.landing = Some(offer_ts + 1_000);
    reader.storyteller_leaves(Trigger::Close);
    assert_eq!(methods(), Vec::<String>::new());
    assert_eq!(reader.storyteller_sync.open_book(), None);
}
