//! The open book's part of progress sync, over the real engine and service and
//! a local kosync server. Which record is new or the latest is tested in the
//! core.

use std::time::{Duration, Instant};

use verso_core::document::Position;
use verso_core::net::test_server::{Gate, Reply as Serve, Request, Server};

use verso_core::sync::service::{Book, Job as SyncJob};
use verso_core::sync::{Details, Local};

use super::sync::SyncState;
use super::tests::*;
use super::types::{ReaderSyncOffer, SyncOfferForm};
use super::*;
use crate::app::NetworkLink;
use crate::credentials::tests::{FakeCipher, next_event};
use crate::sync::{ProgressSync, SyncChange, SyncEvent, SyncServer};

const BOOK: &str = "reader.epub";
const PDF: &str = "text.pdf";

struct World {
    /// Before the shelf: the service's thread may wait for the gate.
    server: Server,
    /// What the server has for the book.
    record: Arc<Mutex<Option<String>>>,
    /// Requests wait here while it is set.
    gate: Arc<Mutex<Option<Arc<Gate>>>>,
    sync: Arc<ProgressSync>,
    shelf: Shelf,
}

fn percent(percent: f64) -> Option<String> {
    let at = verso_core::clock::unix_now();
    Some(format!(r#"{{"percentage": {percent}, "device": "Kindle", "device_id": "OTHER", "timestamp": {at}}}"#))
}

fn world(server: SyncServer, auto: bool) -> World {
    let record = Arc::new(Mutex::new(percent(0.5)));
    let gate = Arc::new(Mutex::new(None::<Arc<Gate>>));
    let (kept, held) = (record.clone(), gate.clone());
    let served = Server::answering(move |request: &Request| {
        let gate = held.lock_unpoisoned().clone();
        if let Some(gate) = gate {
            gate.wait();
        }
        if request.method == "PUT" {
            let at = verso_core::clock::unix_now();
            let record = request.body.trim_end().strip_suffix('}').expect("a JSON object");
            *kept.lock_unpoisoned() = Some(format!(r#"{record}, "timestamp": {at}}}"#));
            return Serve::Ok(format!(r#"{{"document": "d", "timestamp": {at}}}"#).into());
        }
        Serve::Ok(kept.lock_unpoisoned().clone().unwrap_or_else(|| "{}".into()).into())
    });
    let shelf = Shelf::new(&[BOOK, PDF]);
    let mut settings = shelf.app.settings().unwrap();
    settings.sync_auto = auto;
    shelf.app.update_settings(settings).unwrap();
    let secrets = shelf.dir.path().join("no_backup").display().to_string();
    next_event(&shelf.app.open_credentials(secrets, FakeCipher::new()).unwrap());
    shelf.app.set_network_link(NetworkLink::Connected).unwrap();
    let sync = shelf.app.sync().unwrap();
    let world = World { record, gate, sync, shelf, server: served };
    world.changed(world.sync.set_server(server));
    world.changed(world.sync.save_login(world.server.base.clone(), "alice".into(), "secret".into()));
    world.changed(world.sync.set_on(true));
    world.idle();
    world
}

impl World {
    fn changed(&self, id: Result<u64, MobileError>) {
        let id = id.unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let saved = SyncEvent::Changed { request_id: id, result: SyncChange::Saved };
        while !self.sync.drain().unwrap().contains(&saved) {
            assert!(Instant::now() < deadline, "timed out changing the setup");
            std::thread::sleep(Duration::from_millis(5));
        }
        self.sync.drain().unwrap();
    }
    fn idle(&self) {
        self.shelf.app.store.sync().wait_idle();
    }
    /// The book open on its first page, with the server's answer held back.
    fn opened(&self) -> (Arc<ReaderSession>, ReaderPage, Arc<Gate>) {
        let gate = Gate::new();
        *self.gate.lock_unpoisoned() = Some(gate.clone());
        let session = self.shelf.open(BOOK);
        let (_, page) = laid_out(&session);
        assert!(present(&session, &page));
        (session, page, gate)
    }
    fn answers(&self, gate: &Gate) {
        *self.gate.lock_unpoisoned() = None;
        gate.open();
        self.idle();
    }
    /// The requests since the last call.
    fn asked(&self) -> Vec<String> {
        self.idle();
        self.server.requests.lock().unwrap().drain(..).map(|request| request.method).collect()
    }
    fn seen(&self, session: &ReaderSession) -> bool {
        assert!(flushed(session));
        self.shelf.saved(session).is_some_and(|saved| saved.sync_seen.is_some())
    }
}

/// The offer the session tells next.
fn told(session: &ReaderSession) -> Option<ReaderSyncOffer> {
    let events = wait(session, |event| matches!(event, ReaderEvent::SyncOffer { .. }));
    last_told(&events).unwrap()
}

fn last_told(events: &[ReaderEvent]) -> Option<Option<ReaderSyncOffer>> {
    events.iter().rev().find_map(|event| match event {
        ReaderEvent::SyncOffer { offer } => Some(offer.clone()),
        _ => None,
    })
}

/// Everything the session has to say once nothing is under way.
fn settled(session: &ReaderSession) -> Vec<ReaderEvent> {
    let mut events = Vec::new();
    for _ in 0..20 {
        events.extend(session.drain().unwrap());
        std::thread::sleep(Duration::from_millis(5));
    }
    events
}

fn sync<T>(session: &ReaderSession, f: impl FnOnce(&mut SyncState) -> T) -> T {
    f(&mut session.state.lock_unpoisoned().sync)
}

/// Turns forward and shows the page.
fn turned(session: &ReaderSession, from: u32) -> ReaderPage {
    assert!(session.turn(true).unwrap());
    let page = page_shown(session, from + 1);
    assert!(present(session, &page));
    page
}

#[test]
fn a_newer_position_moves_asks_or_only_shows_by_when_it_arrives() {
    use SyncOfferForm::*;
    type Meanwhile = fn(&ReaderSession, u32);
    let nothing: Meanwhile = |_, _| ();
    let touched: Meanwhile = |session, _| session.touched().unwrap();
    let late: Meanwhile = |session, _| sync(session, |s| s.since = Instant::now().checked_sub(Duration::from_secs(6)));
    let covered: Meanwhile = |session, _| session.set_covered(true).unwrap();
    // A passage chosen, then the app left and opened again.
    let passage: Meanwhile = |session, page| {
        let next = turned(session, page);
        let at = session.state.lock_unpoisoned().shown.as_ref().unwrap().position.0.clone();
        assert!(session.turn(false).unwrap());
        present(session, &page_shown(session, page));
        session.jump_to_position(at, ReaderJump::Passage).unwrap();
        assert!(present(session, &page_shown(session, next.page)));
        session.background().unwrap();
        session.foreground(true).unwrap();
    };
    let returned: Meanwhile = |session, _| {
        session.touched().unwrap();
        session.background().unwrap();
        session.foreground(true).unwrap();
    };
    let cases = [
        ("asks", SyncServer::BookOrbit, false, nothing, Card),
        ("asks late", SyncServer::BookOrbit, false, late, Card),
        ("asks, touched", SyncServer::BookOrbit, false, touched, Pill),
        ("auto", SyncServer::BookOrbit, true, nothing, Moved),
        ("auto, back again", SyncServer::BookOrbit, true, returned, Moved),
        ("auto, no sure times", SyncServer::Other, true, nothing, Card),
        ("auto, touched", SyncServer::BookOrbit, true, touched, Pill),
        ("auto, late", SyncServer::BookOrbit, true, late, Pill),
        ("auto, covered", SyncServer::BookOrbit, true, covered, Pill),
        ("auto, a passage", SyncServer::BookOrbit, true, passage, Pill),
    ];
    for (case, server, auto, meanwhile, form) in cases {
        let world = world(server, auto);
        let (session, page, gate) = world.opened();
        meanwhile(&session, page.page);
        world.answers(&gate);
        let offer = told(&session).expect(case);
        assert_eq!((offer.form, offer.device.as_str()), (form, "Kindle"), "{case}");
        assert!((4_000..=6_000).contains(&offer.progress), "{case}: {offer:?}");
        assert!(offer.from_label.is_some(), "{case}");
    }
}

#[test]
fn a_position_without_a_time_asks_and_shows_none() {
    let world = world(SyncServer::BookOrbit, true);
    let undated = r#"{"percentage": 0.5, "device": "Kindle", "device_id": "OTHER"}"#;
    *world.record.lock_unpoisoned() = Some(undated.into());
    let (session, _, gate) = world.opened();
    world.answers(&gate);
    let offer = told(&session).unwrap();
    assert_eq!((offer.form, offer.left_at), (SyncOfferForm::Card, 0));
}

#[test]
fn an_automatic_move_keeps_the_way_back_and_never_finishes_or_sends() {
    let world = world(SyncServer::BookOrbit, true);
    *world.record.lock_unpoisoned() = percent(1.0);
    let (session, first, gate) = world.opened();
    world.answers(&gate);
    let last = session.state.lock_unpoisoned().pages as u32 - 1;
    let mut events = wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page == last));
    let offer = last_told(&events).unwrap().unwrap();
    assert_eq!((offer.form, offer.from_label.as_deref()), (SyncOfferForm::Moved, Some("1")));
    let page = events.iter().rev().find_map(|event| match event {
        ReaderEvent::Page { page } if page.page == last => Some(page.clone()),
        _ => None,
    });
    assert!(!world.seen(&session), "not answered before its page is shown");
    session.foreground(false).unwrap();
    assert!(present(&session, &page.unwrap()));
    events = settled(&session);
    assert_eq!(endings(&events).0, [], "finished by a move");
    assert!(world.seen(&session));
    let saved = world.shelf.saved(&session).unwrap();
    assert!(!saved.finished && !saved.rereading);
    assert!(!world.asked().contains(&"PUT".to_owned()), "the server has this place");

    // Back where it was: read here now, so it goes to the server.
    session.foreground(false).unwrap();
    assert!(session.go_back().unwrap());
    let back = page_shown(&session, first.page);
    assert!(present(&session, &back));
    assert_eq!(told(&session), None, "the notice ends");
    session.close_book().unwrap();
    closed(&session);
    assert!(world.asked().contains(&"PUT".to_owned()));
}

#[test]
fn an_offer_goes_once_answered_and_comes_back_when_only_left() {
    type Answer = fn(&ReaderSession, u32);
    let accept: Answer = |session, _| {
        assert!(session.accept_sync_offer().unwrap());
        let events = wait(session, |event| matches!(event, ReaderEvent::Page { page } if page.page > 1));
        let page = events.into_iter().find_map(|event| match event {
            ReaderEvent::Page { page } if page.page > 1 => Some(page),
            _ => None,
        });
        assert!(present(session, &page.unwrap()));
        assert!(session.can_go_back().unwrap());
    };
    let stay: Answer = |session, _| assert!(session.dismiss_sync_offer().unwrap());
    let turn: Answer = |session, page| drop(turned(session, page));
    let leave: Answer = |_, _| ();
    // `sent`: a page read here before still goes. Not over the place gone to.
    for (case, answer, answered, sent) in [
        ("go there", accept, true, false),
        ("stay", stay, true, true),
        ("turn", turn, true, true),
        ("leave", leave, false, false),
    ] {
        let world = world(SyncServer::BookOrbit, false);
        let (session, page, gate) = world.opened();
        world.answers(&gate);
        assert_eq!(told(&session).map(|offer| offer.form), Some(SyncOfferForm::Card));
        let id = session.book_id();
        let path = world.shelf.dir.path().join("files/books").join(BOOK);
        let book = Book { id, path, seen: None, last_read: 0, details: Details::default() };
        let at = verso_core::clock::unix_now();
        let local = Local { position: Position("/body/earlier".into()), progress: 100, at };
        world.shelf.app.store.sync().send(SyncJob::Queue { book, local });
        answer(&session, page.page);
        if answered {
            settled(&session);
            assert_eq!(sync(&session, |s| s.told.clone()), None, "{case}");
        }
        session.close_book().unwrap();
        closed(&session);
        assert_eq!(world.shelf.saved(&session).is_some_and(|saved| saved.sync_seen.is_some()), answered, "{case}");
        assert_eq!(world.asked().contains(&"PUT".to_owned()), sent, "{case}");
    }
}

/// A page whose send a newer record refused goes out when the reader leaves
/// after staying on it over the offer, laid out anew in between or not. After
/// going to the record nothing does.
#[test]
fn staying_over_the_offer_sends_the_refused_page() {
    for (case, relaid, stays) in
        [("stay", false, true), ("stay, laid out anew", true, true), ("go there", false, false)]
    {
        let world = world(SyncServer::BookOrbit, false);
        *world.record.lock_unpoisoned() = None;
        let session = world.shelf.open(BOOK);
        let (_, page) = laid_out(&session);
        assert!(present(&session, &page));
        world.idle();
        turned(&session, page.page);
        *world.record.lock_unpoisoned() = percent(0.9);
        world.asked();
        session.background().unwrap();
        assert!(!world.asked().contains(&"PUT".to_owned()), "{case}: refused");
        session.foreground(true).unwrap();
        world.idle();
        assert!(told(&session).is_some(), "{case}");
        if relaid {
            session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
            let (_, page) = laid_out(&session);
            assert!(present(&session, &page));
            settled(&session);
        }
        if stays {
            assert!(session.dismiss_sync_offer().unwrap(), "{case}");
        } else {
            assert!(session.accept_sync_offer().unwrap());
            let events = wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page > 2));
            let there = events.into_iter().find_map(|event| match event {
                ReaderEvent::Page { page } if page.page > 2 => Some(page),
                _ => None,
            });
            assert!(present(&session, &there.unwrap()));
        }
        world.asked();
        session.background().unwrap();
        assert_eq!(world.asked().contains(&"PUT".to_owned()), stays, "{case}");
        session.foreground(true).unwrap();
        session.close_book().unwrap();
        closed(&session);
        assert!(!world.asked().contains(&"PUT".to_owned()), "{case}: once");
    }
}

#[test]
fn a_reply_does_nothing_once_its_login_is_gone() {
    type Change = fn(&World);
    let changes: [(&str, Change); 3] = [
        ("off", |world| world.changed(world.sync.set_on(false))),
        ("signed out", |world| world.changed(world.sync.sign_out())),
        ("another account", |world| {
            *world.record.lock_unpoisoned() = None;
            world.changed(world.sync.save_login(world.server.base.clone(), "bob".into(), "secret".into()));
        }),
    ];
    for (what, change) in changes {
        // While the server is asked, and with the offer shown.
        for shown in [false, true] {
            let world = world(SyncServer::BookOrbit, true);
            let (session, _, gate) = world.opened();
            if shown {
                session.touched().unwrap();
                world.answers(&gate);
                assert!(told(&session).is_some());
                change(&world);
                assert_eq!(told(&session), None, "{what}");
            } else {
                // The request under way still gets the old account's record.
                std::thread::sleep(Duration::from_millis(50));
                change(&world);
                world.answers(&gate);
            }
            let events = settled(&session);
            assert!(!events.iter().any(|e| matches!(e, ReaderEvent::SyncOffer { .. })), "{what} shown={shown}");
            assert!(!world.seen(&session), "{what} shown={shown}");
        }
    }
}

#[test]
fn a_reconnect_checks_the_open_book_before_it_sends() {
    let world = world(SyncServer::BookOrbit, true);
    world.shelf.app.set_network_link(NetworkLink::Off).unwrap();
    let session = world.shelf.open(BOOK);
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    let page = turned(&session, page.page);
    world.asked();
    // The Kindle left its place after this page was read here.
    sync(&session, SyncState::read_an_hour_ago);
    world.shelf.app.set_network_link(NetworkLink::Connected).unwrap();
    assert_eq!(told(&session).map(|offer| offer.form), Some(SyncOfferForm::Pill), "arrived while reading");
    assert!(!world.asked().contains(&"PUT".to_owned()), "ours went over the newer one");
    // Told twice, nothing more is asked.
    world.shelf.app.set_network_link(NetworkLink::Connected).unwrap();
    assert_eq!(world.asked(), [""; 0]);

    // Read on: answered, and the next reconnect sends it.
    turned(&session, page.page);
    world.shelf.app.set_network_link(NetworkLink::Off).unwrap();
    world.shelf.app.set_network_link(NetworkLink::Connected).unwrap();
    assert_eq!(world.asked().last().map(String::as_str), Some("PUT"));

    // The finish page saves as the app's leaving does, then closes over the
    // same page.
    settled(&session);
    assert!(flushed(&session));
    session.foreground(false).unwrap();
    *world.record.lock_unpoisoned() = record(0.8, verso_core::clock::unix_now() + 2);
    world.shelf.app.set_network_link(NetworkLink::Off).unwrap();
    world.shelf.app.set_network_link(NetworkLink::Connected).unwrap();
    assert!(told(&session).is_some());
}

#[test]
fn only_pages_read_here_are_sent_with_sync_off_too() {
    let world = world(SyncServer::BookOrbit, false);
    *world.record.lock_unpoisoned() = None;
    let open = || {
        let session = world.shelf.open(BOOK);
        let (_, page) = laid_out(&session);
        assert!(present(&session, &page));
        (session, page)
    };
    let puts = || world.asked().iter().filter(|method| *method == "PUT").count();
    // Looked at, and laid out anew.
    let (session, _) = open();
    session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    assert!(flushed(&session));
    assert_eq!(puts(), 0);
    // Read: sent when the app leaves, once.
    session.foreground(true).unwrap();
    let page = turned(&session, page.page);
    assert!(flushed(&session));
    assert_eq!(puts(), 1);
    // The next page looked at, then back on the one sent, in a new layout too.
    session.foreground(true).unwrap();
    turned(&session, page.page);
    assert!(session.turn(false).unwrap());
    assert!(present(&session, &page_shown(&session, page.page)));
    session.resize(ReaderScreen { width: 600, height: 500, dpi: 160, header_outside: false }).unwrap();
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    assert!(flushed(&session));
    assert_eq!(puts(), 0, "turned back to");
    // Read with sync off: sent when it is on again.
    session.foreground(true).unwrap();
    world.changed(world.sync.set_on(false));
    turned(&session, page.page);
    session.close_book().unwrap();
    closed(&session);
    assert_eq!(puts(), 0);
    world.changed(world.sync.set_on(true));
    assert_eq!(puts(), 1);
}

fn record(percentage: f64, at: u64) -> Option<String> {
    Some(format!(r#"{{"percentage": {percentage}, "device": "Kindle", "device_id": "OTHER", "timestamp": {at}}}"#))
}

#[test]
fn an_earlier_but_newer_position_is_offered_and_its_move_has_a_way_back() {
    let world = world(SyncServer::BookOrbit, false);
    let session = world.shelf.open(BOOK);
    let (_layout, first) = laid_out(&session);
    assert!(present(&session, &first));
    let mut page = first;
    for _ in 0..5 {
        page = turned(&session, page.page);
    }
    session.close_book().unwrap();
    closed(&session);
    world.idle();
    world.asked();

    // The Kindle left an earlier page, but later on the server's clock.
    let at = verso_core::clock::unix_now() + 2;
    *world.record.lock_unpoisoned() = record(0.02, at);
    let reopened = world.shelf.open(BOOK);
    let (_, opened) = laid_out(&reopened);
    assert!(present(&reopened, &opened));
    let offer = told(&reopened).expect("the earlier position is offered");
    assert_eq!(offer.form, SyncOfferForm::Card);
    assert_eq!(offer.device, "Kindle");
    assert!(offer.progress < opened.progress, "{offer:?} should be earlier than {opened:?}");
    assert!(offer.from_label.is_some());

    assert!(reopened.accept_sync_offer().unwrap());
    let events =
        wait(&reopened, |event| matches!(event, ReaderEvent::Page { page } if page.progress < opened.progress));
    let landed = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Page { page } if page.progress < opened.progress => Some(page),
            _ => None,
        })
        .expect("the offered page");
    assert!(present(&reopened, &landed));
    let history = reopened.return_history().unwrap();
    assert_eq!((history.places, history.label.as_deref()), (1, offer.from_label.as_deref()));
    assert!(reopened.go_back().unwrap());
    let back = page_shown(&reopened, opened.page);
    assert!(present(&reopened, &back));
    assert_eq!(back.progress, opened.progress, "Return goes back to the page it left");
}

#[test]
fn a_turn_while_the_answer_is_on_its_way_is_a_pill_and_never_moves() {
    // The answer comes after the turned page is shown, or while it slides in;
    // then the page is shown, or the turn is taken back.
    for (sliding, back) in [(false, false), (true, false), (true, true)] {
        let case = format!("sliding: {sliding}, taken back: {back}");
        let world = world(SyncServer::BookOrbit, true);
        let (session, first, gate) = world.opened();
        assert!(session.turn(true).unwrap());
        let second = page_shown(&session, first.page + 1);
        if !sliding {
            assert!(present(&session, &second));
        }
        world.answers(&gate);
        if sliding {
            assert_eq!(last_told(&settled(&session)), None, "{case}: nobody would see it");
        }
        if back {
            assert!(session.turn(false).unwrap());
        } else if sliding {
            assert!(present(&session, &second));
        }
        let offer = told(&session).expect("a late pill");
        assert_eq!(offer.form, SyncOfferForm::Pill, "{case}");
        let shown = session.state.lock_unpoisoned().shown.as_ref().map(|page| page.number as u32);
        assert_eq!(shown, Some(if back { first.page } else { second.page }), "{case}: moved");
        assert!(!world.seen(&session), "{case}");
    }
}

#[test]
fn a_new_layout_answers_nothing_and_is_no_reading() {
    for name in [BOOK, PDF] {
        let world = world(SyncServer::BookOrbit, false);
        let session = world.shelf.open(name);
        let (_, page) = laid_out(&session);
        assert!(present(&session, &page));
        assert_eq!(told(&session).map(|offer| offer.form), Some(SyncOfferForm::Card), "{name}");
        sync(&session, SyncState::read_an_hour_ago);
        let read_at = sync(&session, |s| s.read_at);
        session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
        let (_, page) = laid_out(&session);
        assert!(present(&session, &page));
        settled(&session);
        assert!(sync(&session, |s| s.told.is_some()), "{name}: the offer went");
        assert_eq!(sync(&session, |s| s.read_at), read_at, "{name}");
        assert!(!world.seen(&session), "{name}");
    }
}

#[test]
fn a_login_that_appears_checks_the_open_book_at_once() {
    let world = world(SyncServer::BookOrbit, false);
    world.changed(world.sync.set_on(false));
    let session = world.shelf.open(BOOK);
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    world.changed(world.sync.set_on(true));
    assert!(told(&session).is_some());
}

#[test]
fn sync_now_includes_the_page_presented_while_signed_out() {
    let world = world(SyncServer::BookOrbit, false);
    world.changed(world.sync.set_on(false));
    *world.record.lock_unpoisoned() = None;
    let session = world.shelf.open(BOOK);
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    world.changed(world.sync.set_on(true));
    session.drain().unwrap();
    world.idle();
    world.asked();
    world.sync.sync_now().unwrap();
    assert!(world.asked().iter().any(|m| m == "PUT"));
    let record = world.record.lock_unpoisoned();
    let kept: serde_json::Value = serde_json::from_str(record.as_deref().unwrap()).unwrap();
    assert_eq!(kept["progress"], session.state.lock_unpoisoned().shown.as_ref().unwrap().position.0);
}

#[test]
fn an_offer_found_again_stays_ready_and_a_return_decides_it_anew() {
    let world = world(SyncServer::BookOrbit, false);
    let at = verso_core::clock::unix_now();
    // With a position, whose page only the book thread knows.
    *world.record.lock_unpoisoned() = Some(format!(
        r#"{{"progress": "/body/DocFragment[9]/body/p[1]", "percentage": 0.5, "device": "Kindle", "device_id": "OTHER", "timestamp": {at}}}"#
    ));
    let (session, _, gate) = world.opened();
    session.touched().unwrap();
    world.answers(&gate);
    assert_eq!(told(&session).map(|offer| offer.form), Some(SyncOfferForm::Pill));
    assert!(flushed(&session));
    session.foreground(true).unwrap();
    world.idle();
    assert_eq!(told(&session).map(|offer| offer.form), Some(SyncOfferForm::Card));
    world.shelf.app.set_network_link(NetworkLink::Off).unwrap();
    world.shelf.app.set_network_link(NetworkLink::Connected).unwrap();
    world.idle();
    session.drain().unwrap();
    assert!(session.accept_sync_offer().unwrap());
}

#[test]
fn a_turn_answers_a_late_pill_too() {
    let world = world(SyncServer::BookOrbit, false);
    let (session, first, gate) = world.opened();
    session.touched().unwrap();
    world.answers(&gate);
    assert_eq!(told(&session).map(|offer| offer.form), Some(SyncOfferForm::Pill));
    turned(&session, first.page);
    let events = settled(&session);
    assert_eq!(last_told(&events), Some(None), "the turn cleared the pill");
    assert!(world.seen(&session));
}

#[test]
fn leaving_unanswered_keeps_the_offer_for_an_offline_reopen() {
    let world = world(SyncServer::BookOrbit, false);
    let (session, first, gate) = world.opened();
    world.answers(&gate);
    let offer = told(&session).expect("a card");
    assert_eq!(offer.form, SyncOfferForm::Card);
    session.close_book().unwrap();
    closed(&session);
    world.idle();
    assert!(!world.shelf.saved(&session).is_some_and(|saved| saved.sync_seen.is_some()));

    world.shelf.app.set_network_link(NetworkLink::Off).unwrap();
    let reopened = world.shelf.open(BOOK);
    let (_, opened) = laid_out(&reopened);
    assert!(present(&reopened, &opened));
    let again = told(&reopened).expect("offered from the kept record while offline");
    assert_eq!(
        (again.form, again.device.as_str(), again.label.as_deref(), again.from_label.as_deref()),
        (offer.form, offer.device.as_str(), offer.label.as_deref(), offer.from_label.as_deref())
    );
    assert_eq!(opened.page, first.page, "still opens where this phone left it");
}

#[test]
fn an_offer_overlays_the_page_without_changing_its_layout() {
    for (touched, form) in [(false, SyncOfferForm::Card), (true, SyncOfferForm::Pill)] {
        let world = world(SyncServer::BookOrbit, false);
        let (session, _first, gate) = world.opened();
        if touched {
            session.touched().unwrap();
        }
        let state = |session: &ReaderSession| {
            let s = session.state.lock_unpoisoned();
            (s.cache.generation, s.pages, s.shown.as_ref().map(|page| page.number))
        };
        let before = state(&session);
        world.answers(&gate);
        assert_eq!(told(&session).map(|offer| offer.form), Some(form));
        assert_eq!(state(&session), before, "{form:?} moved the layout or page");
        let events = settled(&session);
        assert!(
            !events.iter().any(|event| matches!(event, ReaderEvent::Layout { .. } | ReaderEvent::Page { .. })),
            "{form:?} asked for a layout or page"
        );
        session.close_book().unwrap();
        world.idle();
    }
}

/// The page *Sync now* sent doesn't go again when the app leaves, in a new
/// layout or kept over a newer record either.
#[test]
fn a_page_sync_now_sent_does_not_go_again() {
    for (case, relaid, stays) in [("left", false, false), ("laid out anew", true, false), ("stay", false, true)] {
        let world = world(SyncServer::BookOrbit, false);
        *world.record.lock_unpoisoned() = None;
        let session = world.shelf.open(BOOK);
        let (_, page) = laid_out(&session);
        assert!(present(&session, &page));
        turned(&session, page.page);
        world.asked();
        world.sync.sync_now().unwrap();
        assert!(world.asked().contains(&"PUT".to_owned()), "{case}");
        if relaid {
            session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
            let (_, page) = laid_out(&session);
            assert!(present(&session, &page));
        }
        if stays {
            session.background().unwrap();
            assert!(!world.asked().contains(&"PUT".to_owned()), "{case}: already sent");
            *world.record.lock_unpoisoned() = record(0.9, verso_core::clock::unix_now() + 2);
            session.foreground(true).unwrap();
            world.idle();
            assert!(told(&session).is_some(), "{case}");
            assert!(session.dismiss_sync_offer().unwrap(), "{case}");
        }
        session.close_book().unwrap();
        closed(&session);
        assert!(!world.asked().contains(&"PUT".to_owned()), "{case}");
    }
}

#[test]
fn a_percentage_fallback_offer_lands_without_failing() {
    for (case, auto, expected_form) in [("card", false, SyncOfferForm::Card), ("auto", true, SyncOfferForm::Moved)] {
        let world = world(SyncServer::BookOrbit, auto);
        let at = verso_core::clock::unix_now();
        *world.record.lock_unpoisoned() = Some(format!(
            r#"{{"progress": "/body/DocFragment[999]/body/p[999]", "percentage": 0.5, "device": "Kindle", "device_id": "OTHER", "timestamp": {at}}}"#
        ));
        let (session, first, gate) = world.opened();
        world.answers(&gate);
        let events = if auto {
            wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page > first.page))
        } else {
            assert_eq!(told(&session).map(|offer| offer.form), Some(expected_form), "{case}");
            assert!(session.accept_sync_offer().unwrap(), "{case}");
            wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page > first.page))
        };
        if auto {
            assert_eq!(last_told(&events).flatten().map(|offer| offer.form), Some(expected_form), "{case}");
        }
        assert!(
            !events.iter().any(|event| matches!(event, ReaderEvent::Failed { .. })),
            "{case}: fallback offer failed: {events:?}"
        );
        let target = events
            .iter()
            .rev()
            .find_map(|event| match event {
                ReaderEvent::Page { page } if page.page > first.page => Some(page.clone()),
                _ => None,
            })
            .expect("fallback target page");
        assert!(present(&session, &target), "{case}");
        let tail = settled(&session);
        assert!(
            !tail.iter().any(|event| matches!(event, ReaderEvent::Failed { .. })),
            "{case}: unexpected failure after present: {tail:?}"
        );
        assert!(world.seen(&session), "{case}: sync_seen should be saved");
        session.close_book().unwrap();
        closed(&session);

        // Reopening must not offer the settled fallback record again.
        let reopened = world.shelf.open(BOOK);
        let (_, opened) = laid_out(&reopened);
        assert!(present(&reopened, &opened), "{case}");
        world.idle();
        assert_eq!(last_told(&settled(&reopened)), None, "{case}: offer repeated after landing");
        reopened.close_book().unwrap();
        closed(&reopened);
    }
}

#[test]
fn leaving_reconnecting_or_presenting_while_landing_never_sends_the_old_page() {
    for case in ["background", "reconnect", "close"] {
        // Plain KOSync does not refuse pushes by server clock, so any push or
        // flush sent while landing would immediately PUT over the accepted offer.
        let world = world(SyncServer::Other, false);
        *world.record.lock_unpoisoned() = record(0.8, verso_core::clock::unix_now());
        let (session, first, gate) = world.opened();
        // Move locally so `sync.moved` is true when the offer arrives as a pill.
        let moved_page = turned(&session, first.page);
        if case != "reconnect" {
            // Also queue an older pending push so `sync_leaves` sending `Flush`
            // while landing would overwrite the server.
            let id = session.book_id();
            let path = world.shelf.dir.path().join("files/books").join(BOOK);
            let book = Book { id, path, seen: None, last_read: 0, details: Details::default() };
            let earlier = Local { position: Position("/body/earlier".into()), progress: 9_000, at: 1 };
            world.shelf.app.store.sync().send(SyncJob::Queue { book, local: earlier });
        }
        world.answers(&gate);
        assert_eq!(told(&session).map(|offer| offer.form), Some(SyncOfferForm::Pill), "{case}");

        // Accept the offer, but do NOT present the landing page yet.
        assert!(session.accept_sync_offer().unwrap(), "{case}");
        let events = wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page > moved_page.page));
        let target = events
            .into_iter()
            .rev()
            .find_map(|event| match event {
                ReaderEvent::Page { page } if page.page > moved_page.page => Some(page),
                _ => None,
            })
            .expect("accepted target page");
        world.asked();

        // Re-presenting the old page after the reading interval must not push it.
        {
            let mut s = session.state.lock_unpoisoned();
            let future = verso_core::stats::tracker::Moment {
                mono: Instant::now() + Duration::from_secs(60 * 60),
                unix: verso_core::clock::unix_now() + 3600,
            };
            s.sync_presented(false, false, false, future);
        }
        assert!(!world.asked().contains(&"PUT".to_owned()), "{case}: reading timer pushed old page while landing");

        match case {
            "background" => {
                session.background().unwrap();
                assert!(!world.asked().contains(&"PUT".to_owned()), "background pushed/flushed while landing");
                session.foreground(true).unwrap();
                assert!(world.asked().is_empty(), "return pulled/flushed before landing");
                assert!(present(&session, &target));
                assert!(world.asked().contains(&"GET".to_owned()), "deferred wake pull runs after landing");
                assert!(!world.asked().contains(&"PUT".to_owned()));
                assert!(world.seen(&session));
                session.close_book().unwrap();
                closed(&session);
            }
            "reconnect" => {
                world.shelf.app.set_network_link(NetworkLink::Off).unwrap();
                world.shelf.app.set_network_link(NetworkLink::Connected).unwrap();
                assert!(!world.asked().contains(&"PUT".to_owned()), "reconnect pushed old page while landing");
                assert!(present(&session, &target));
                assert!(world.asked().contains(&"GET".to_owned()), "deferred joined pull runs after landing");
                assert!(!world.asked().contains(&"PUT".to_owned()));
                assert!(world.seen(&session));
                session.close_book().unwrap();
                closed(&session);
            }
            "close" => {
                session.close_book().unwrap();
                closed(&session);
                assert!(!world.asked().contains(&"PUT".to_owned()), "close pushed/flushed while landing");
                assert!(!world.shelf.saved(&session).is_some_and(|saved| saved.sync_seen.is_some()));
            }
            _ => unreachable!(),
        }
    }
}
