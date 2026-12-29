//! Progress sync's triggers: pulls carry the open's generation, close and
//! sleep never wait on the network, and turning sync on or off in Settings
//! reaches the open book.
use super::*;
use verso_core::sync::config::{Config, Direction};
use verso_core::sync::service::tests::{Setup, setup_with};
use verso_core::sync::service::{Offline, Reach, Trigger};

/// A reader for the setup's book, opened with `generation`, with the
/// service's progress sync settings, On.
fn sync_reader(t: &Setup, generation: u64) -> Reader {
    let (worker, _commands) = Worker::recording_stub();
    let store = Store::at(t.data.clone()).with_sync(t.service.clone());
    let mut settings = with_bars(false, false);
    settings.progress_sync = Config { on: true, ..t.config.lock().unwrap().clone() };
    let id = t.book.id.clone();
    let mut reader = Reader::new(
        Rect::new(0, 0, 600, 800),
        150,
        Rc::new(worker),
        store,
        id,
        generation,
        settings,
        vec![],
        Position::default(),
    );
    reader.start_sync(&t.book.path, &BookState::default());
    reader
}

/// Shows page `number` and lets the frame reach the screen.
fn present(reader: &mut Reader, number: usize) {
    reader.shown = Some(test_page(reader.bars.opened, number));
    reader.after_present();
}

#[test]
fn a_stale_reply_after_closing_is_dropped() {
    let t = setup_with(Some(Direction::Automatic), Box::new(|_, _, _| Ok(None)));
    t.record("PHONE", 500);
    let mut first = sync_reader(&t, 1);
    present(&mut first, 0);
    t.service.wait_idle();
    first.close().unwrap();
    // The book opens again before the first open took its reply.
    let mut again = sync_reader(&t, 2);
    test_cx(&Theme::for_dpi(150), |cx| again.receive_sync(cx));
    assert!(again.sync.pulled.is_none(), "the first open's reply is dropped");
    present(&mut again, 0);
    t.service.wait_idle();
    test_cx(&Theme::for_dpi(150), |cx| again.receive_sync(cx));
    let waiting = match again.offer.waiting() {
        Some(super::offer::Source::Server(remote, _)) => Some(remote.device_id.as_str()),
        _ => None,
    };
    assert_eq!(waiting, Some("PHONE"), "offered on the page it opened at");
}

#[test]
fn turning_sync_on_or_off_in_settings_reaches_the_open_book() {
    let t = setup_with(Some(Direction::Manual), Box::new(|_, _, _| Ok(None)));
    let mut reader = sync_reader(&t, 4);
    reader.book_path = Some(t.book.path.clone());
    let mut saved = reader.settings.clone();
    saved.progress_sync.on = false;
    reader.sync_settings(&saved);
    assert_eq!(t.service.open(), None, "Sync now no longer checks it");
    saved.progress_sync.on = true;
    reader.sync_settings(&saved);
    assert_eq!(t.service.open().map(|(book, generation)| (book.id, generation)), Some((t.book.id.clone(), 4)));
}

/// *Sync now* from over the reader sends the page on screen, in Manual too,
/// even the one the book opened at; a phone that read further and that we
/// haven't seen still stops the send, and its position is offered instead.
#[test]
fn sync_now_sends_the_page_on_screen_unless_another_device_read_further() {
    let t = setup_with(Some(Direction::Manual), Box::new(|_, _, _| Ok(None)));
    t.record("PHONE", 500);
    let mut reader = sync_reader(&t, 1);
    let sync_now = |expected: Result<(), verso_core::sync::SyncError>| {
        let id = t.service.ask(verso_core::sync::service::Asker::Drawer, verso_core::sync::service::Ask::SyncNow);
        t.service.wait_idle();
        assert_eq!(t.service.answer(id), Some(expected.clone()));
        assert_eq!(t.service.status().last.unwrap().1, expected);
    };
    present(&mut reader, 0);
    let newer = verso_core::sync::Newer { book: "a".into(), device: "Phone".into(), percent: Some(90) };
    sync_now(Err(verso_core::sync::SyncError::Conflict(newer)));
    assert_eq!(t.fake.requests(), ["GET a.epub", "GET a.epub"], "refused: read, not overwritten");
    test_cx(&Theme::for_dpi(150), |cx| reader.receive_sync(cx));
    let Some(super::offer::Source::Server(remote, _)) = reader.offer.waiting() else {
        panic!("the refused position should still be offered");
    };
    assert_eq!(remote.device_id, "PHONE");
    // Stay here, then the phone re-sends the same position at a later time.
    reader.record_sync_seen(&remote.clone(), false);
    t.record("PHONE", 600);
    sync_now(Ok(()));
    present(&mut reader, 1);
    sync_now(Ok(()));
    let sent: Vec<_> = t.fake.requests().into_iter().filter(|r| r.starts_with("PUT")).collect();
    assert_eq!(sent, ["PUT a.epub page-0", "PUT a.epub page-1"], "the unmoved page too");
}

/// With checking Manual and sending Automatic, the wake sends what a
/// sleep with Wi-Fi off left waiting.
#[test]
fn sending_alone_sends_on_wake() {
    let reach: Box<Reach> = Box::new(|trigger, _, _| if trigger == Trigger::Sleep { Err(Offline) } else { Ok(None) });
    let t = setup_with(Some(Direction::Automatic), reach);
    t.config.lock().unwrap().check = Direction::Manual;
    let mut reader = sync_reader(&t, 1);
    present(&mut reader, 0);
    present(&mut reader, 1);
    reader.on_sleep();
    t.service.wait_idle();
    assert!(t.fake.requests().is_empty(), "nothing sent at sleep");
    reader.sync_on_wake();
    present(&mut reader, 1);
    t.service.wait_idle();
    assert_eq!(t.fake.requests(), ["GET a.epub", "PUT a.epub page-1", "GET a.epub"]);
}

/// With checking Manual, the record that stopped a send at close shows on
/// the card at the next open, and one that stopped it at sleep in the pill
/// after the wake: the reader asks and the service answers from memory.
#[test]
fn a_refusal_shows_at_the_next_open_or_wake_without_checking() {
    let server = |reader: &Reader| match reader.offer.waiting() {
        Some(super::offer::Source::Server(remote, _)) => Some(remote.device_id.clone()),
        _ => reader.sync.pulled.as_ref().map(|(remote, _)| remote.device_id.clone()),
    };
    for at_sleep in [false, true] {
        let t = setup_with(Some(Direction::Automatic), Box::new(|_, _, _| Ok(None)));
        t.config.lock().unwrap().check = Direction::Manual;
        t.record("PHONE", 500);
        let mut reader = sync_reader(&t, 1);
        present(&mut reader, 0);
        present(&mut reader, 1);
        if at_sleep {
            reader.on_sleep();
        } else {
            reader.close().unwrap();
            reader = sync_reader(&t, 2);
        }
        t.service.wait_idle();
        assert_eq!(t.fake.requests(), ["GET a.epub"], "refused, at_sleep {at_sleep}");
        test_cx(&Theme::for_dpi(150), |cx| reader.receive_sync(cx));
        assert_eq!(server(&reader), None, "nothing offered before the next moment, at_sleep {at_sleep}");
        if at_sleep {
            reader.sync_on_wake();
        }
        present(&mut reader, 1);
        t.service.wait_idle();
        test_cx(&Theme::for_dpi(150), |cx| reader.receive_sync(cx));
        assert_eq!(t.fake.requests(), ["GET a.epub"], "answered from memory, at_sleep {at_sleep}");
        assert_eq!(server(&reader).as_deref(), Some("PHONE"), "at_sleep {at_sleep}");
        assert_eq!(reader.offer.waiting().is_some(), !at_sleep, "the card at an open, the pill after a wake");
    }
}

/// A page whose send was refused goes out at close once the reader stayed on
/// it over the offer. One that was sent doesn't go again over a phone that
/// read on since.
#[test]
fn staying_sends_the_refused_page_at_close() {
    for refused in [true, false] {
        let t = setup_with(Some(Direction::Automatic), Box::new(|_, _, _| Ok(None)));
        let mut reader = sync_reader(&t, 1);
        present(&mut reader, 0);
        t.service.wait_idle();
        present(&mut reader, 1);
        if refused {
            t.record("PHONE", 5000);
        }
        reader.on_sleep();
        t.service.wait_idle();
        if !refused {
            t.record("PHONE", 5000);
        }
        reader.sync_on_wake();
        present(&mut reader, 1);
        t.service.wait_idle();
        test_cx(&Theme::for_dpi(150), |cx| reader.receive_sync(cx));
        let (remote, _) = reader.sync.pulled.clone().expect("waits for the pill");
        reader.record_sync_seen(&remote, false);
        let before = t.fake.requests().len();
        reader.close().unwrap();
        t.service.wait_idle();
        let sent = t.fake.requests()[before..].iter().any(|r| r == "PUT a.epub page-1");
        assert_eq!(sent, refused, "refused {refused}");
    }
}

/// While reading, a page goes out once `send_every` minutes have passed
/// (never at 0), and a new interval restarts the timer.
#[test]
fn reading_sends_every_send_every_minutes() {
    fn show(reader: &mut Reader, number: usize, at: Instant) {
        reader.shown = Some(test_page(1, number));
        reader.sync_presented(at);
    }
    let puts = |t: &Setup| {
        t.service.wait_idle();
        t.fake.requests().iter().filter(|r| r.starts_with("PUT")).count()
    };
    let (start, minute, second) = (Instant::now(), Duration::from_secs(60), Duration::from_secs(1));
    let reader_every = |minutes| {
        let t = setup_with(Some(Direction::Automatic), Box::new(|_, _, _| Ok(None)));
        t.config.lock().unwrap().send_every = minutes;
        let mut reader = sync_reader(&t, 1);
        show(&mut reader, 0, start);
        (t, reader)
    };
    let (t, mut reader) = reader_every(0);
    show(&mut reader, 1, start + 60 * minute);
    assert_eq!(puts(&t), 0, "never at 0");

    let (t, mut reader) = reader_every(1);
    show(&mut reader, 1, start + minute - second);
    assert_eq!(puts(&t), 0, "not before a minute");
    show(&mut reader, 2, start + minute);
    assert_eq!(puts(&t), 1, "the first page after a minute");
    // Five minutes from the next page shown after the change.
    let mut saved = reader.settings.clone();
    saved.progress_sync.send_every = 5;
    reader.sync_settings(&saved);
    let changed = start + 90 * second;
    show(&mut reader, 3, changed);
    show(&mut reader, 4, changed + 5 * minute - second);
    assert_eq!(puts(&t), 1, "restarted at the change");
    show(&mut reader, 5, changed + 5 * minute);
    assert_eq!(puts(&t), 2);
}

#[test]
fn sleep_and_close_return_without_waiting_on_the_network() {
    // Wi-Fi never comes: each request waits until the test lets it go.
    let (release, gate) = std::sync::mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let reach: Box<Reach> = Box::new(move |_, _, _| {
        let _ = gate.lock().unwrap().recv_timeout(Duration::from_secs(10));
        Err(Offline)
    });
    let t = setup_with(Some(Direction::Automatic), reach);
    let mut reader = sync_reader(&t, 1);
    present(&mut reader, 0);
    let started = Instant::now();
    present(&mut reader, 1);
    reader.on_sleep();
    present(&mut reader, 2);
    reader.close().unwrap();
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    for _ in 0..3 {
        release.send(()).unwrap();
    }
    t.service.wait_idle();
    assert!(t.fake.requests().is_empty());
    let pending = t.state().pending;
    assert_eq!(pending.get("a").map(|l| l.position.0.as_str()), Some("page-2"), "both queued; the newest kept");
}

/// Quitting queues the moved page without reaching for the network, and
/// it is saved for the next launch to send.
#[test]
fn quitting_queues_the_page_for_the_next_launch() {
    let reach: Box<Reach> = Box::new(|_, _, _| panic!("quitting reached for the network"));
    let t = setup_with(Some(Direction::Automatic), reach);
    // No check at the open: only quitting could reach.
    t.config.lock().unwrap().check = Direction::Manual;
    let mut reader = sync_reader(&t, 1);
    present(&mut reader, 0);
    present(&mut reader, 1);
    reader.on_quit().unwrap();
    assert!(t.service.wait_idle_for(Duration::from_secs(5)));
    let pending = t.state().pending;
    assert_eq!(pending.get("a").map(|l| l.position.0.as_str()), Some("page-1"));
}

/// Closing on the same page after an offline reading push still flushes what
/// is pending and holds Wi-Fi under the Wi-Fi rule.
#[test]
fn close_on_same_page_flushes_after_an_offline_reading_push() {
    use crate::platform::wifi::tests::FakeRadio;
    let (radio, keeper) = FakeRadio::auto_keeper();
    let wifi = keeper.clone();
    let reach: Box<Reach> = Box::new(move |trigger, battery, rule| {
        verso_core::sync::service::reach(&*wifi, Duration::from_secs(5), trigger, battery, rule)
    });
    let t = setup_with(Some(Direction::Automatic), reach);
    {
        let mut cfg = t.config.lock().unwrap();
        cfg.check = Direction::Manual;
        cfg.send_every = 1;
    }
    let mut reader = sync_reader(&t, 1);
    let start = Instant::now();
    reader.shown = Some(test_page(1, 0));
    reader.sync_presented(start);
    // Reading push after 1 min: Wi-Fi is off and Reading never holds Wi-Fi.
    reader.shown = Some(test_page(1, 1));
    reader.sync_presented(start + Duration::from_secs(60));
    t.service.wait_idle();
    assert!(radio.calls().is_empty() && t.fake.requests().is_empty(), "reading push stayed offline");
    assert!(t.state().pending.contains_key("a"), "queued in pending");
    // Close without turning another page: must flush pending and hold Wi-Fi.
    reader.close().unwrap();
    t.service.wait_idle();
    assert_eq!(radio.calls(), ["wifi true"], "close holds Wi-Fi to flush");
    assert_eq!(t.fake.requests(), ["GET a.epub", "PUT a.epub page-1", "GET a.epub"]);
    assert!(t.state().pending.is_empty());
}

/// A reader for the setup's book with its annotations service running, sync
/// Off: edits save to the setup's folder through the real worker.
fn annotated_reader(t: &Setup) -> Reader {
    let (worker, _commands) = Worker::recording_stub();
    let store = Store::at(t.data.clone()).with_sync(t.service.clone());
    let mut settings = with_bars(false, false);
    settings.progress_sync = t.config.lock().unwrap().clone();
    let mut reader = Reader::new(
        Rect::new(0, 0, 600, 800),
        300,
        Rc::new(worker),
        store,
        "a".into(),
        1,
        settings,
        vec![],
        Position::default(),
    );
    let mut book = verso_core::library::selection_tests::book(1);
    book.id = "a".into();
    book.annotation_id = "ann-a".into();
    book.path = t.book.path.clone();
    reader.annotations(book, &BookState::default());
    let deadline = Instant::now() + Duration::from_secs(5);
    while !reader.annotations.ready {
        assert!(Instant::now() < deadline, "the annotations didn't load");
        test_cx(&Theme::for_dpi(150), |cx| reader.on_background(cx));
        std::thread::sleep(Duration::from_millis(2));
    }
    reader
}

fn a_highlight() -> verso_core::annotations::Annotation {
    verso_core::annotations::Annotation {
        version: 1,
        kind: verso_core::annotations::Kind::Highlight,
        style: verso_core::annotations::mark::Style::Highlight,
        color: verso_core::annotations::mark::Color::Yellow,
        id: "h1".into(),
        book: "ann-a".into(),
        fingerprint: String::new(),
        range: verso_core::document::TextRange {
            start: Position("/body/DocFragment[1]/p[1]/text().0".into()),
            end: Position("/body/DocFragment[1]/p[1]/text().5".into()),
        },
        quotation: "A quote".into(),
        created: "2026-11-15 03:08:00 UTC".into(),
        chapter: "Chapter".into(),
        note: None,
        provenance: None,
        audio_ms: None,
        audio_track: None,
        audio_file: None,
    }
}

fn due_books(t: &Setup) -> Vec<String> {
    verso_core::sync::clippings::ClippingsState::load(&verso_core::sync::clippings::ClippingsState::path(&t.data))
        .unwrap()
        .due
        .into_iter()
        .collect()
}

/// A saved highlight edit marks its book due with sync Off and no network.
#[test]
fn a_saved_edit_marks_its_book_due_with_sync_off() {
    let t = setup_with(None, Box::new(|_, _, _| Ok(None)));
    let mut reader = annotated_reader(&t);
    reader.annotations.add(a_highlight()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while reader.annotations.pending {
        assert!(Instant::now() < deadline, "the save didn't finish");
        test_cx(&Theme::for_dpi(150), |cx| reader.on_background(cx));
        std::thread::sleep(Duration::from_millis(2));
    }
    t.service.wait_idle();
    assert_eq!(due_books(&t), ["a"]);
    assert!(t.fake.requests().is_empty(), "marking due needs no network");
}

/// Stopping before a save's reply is read still marks the book due, after the
/// flush in save_all saved it.
#[test]
fn close_sleep_and_quit_mark_a_book_whose_save_was_never_read() {
    type Stop = fn(&mut Reader);
    let stops: [(&str, Stop); 3] =
        [("close", |r| r.close().unwrap()), ("sleep", |r| r.on_sleep()), ("quit", |r| r.on_quit().unwrap())];
    for (name, stop) in stops {
        let t = setup_with(None, Box::new(|_, _, _| Ok(None)));
        let mut reader = annotated_reader(&t);
        reader.annotations.add(a_highlight()).unwrap();
        stop(&mut reader);
        t.service.wait_idle();
        assert_eq!(due_books(&t), ["a"], "{name}");
    }
}

/// Sleep on the page last sent flushes what a reading push left pending
/// instead of pushing the page again.
#[test]
fn sleep_on_an_unmoved_page_flushes() {
    let reach: Box<Reach> = Box::new(|trigger, _, _| if trigger == Trigger::Reading { Err(Offline) } else { Ok(None) });
    let t = setup_with(Some(Direction::Automatic), reach);
    {
        let mut cfg = t.config.lock().unwrap();
        cfg.check = Direction::Manual;
        cfg.send_every = 1;
    }
    let mut reader = sync_reader(&t, 1);
    let start = Instant::now();
    reader.shown = Some(test_page(1, 0));
    reader.sync_presented(start);
    reader.shown = Some(test_page(1, 1));
    reader.sync_presented(start + Duration::from_secs(60));
    t.service.wait_idle();
    assert!(t.state().pending.contains_key("a"), "the reading push stayed offline");
    reader.on_sleep();
    t.service.wait_idle();
    assert_eq!(t.fake.requests(), ["GET a.epub", "PUT a.epub page-1", "GET a.epub"]);
    assert!(t.state().pending.is_empty(), "sleep's flush sent it");
}

/// The open's first page or a turn arriving through `display`, on screen
/// only once `after_present` runs.
fn display(reader: &mut Reader, page: Arc<Page>) {
    reader.target = page.number;
    test_cx(&Theme::for_dpi(150), |cx| reader.display(page, cx));
}

/// Page `number` displayed and on screen.
fn show(reader: &mut Reader, number: usize) {
    display(reader, test_page(reader.cache.generation, number));
    reader.after_present();
}

/// A new layout asked for, as a font size step does.
fn relayout(reader: &mut Reader) {
    reader.relayout();
    reader.layout = LayoutState::Running { trying: false, notice: Notice::Hidden };
}

/// The new layout's page: `number`, starting at `position`.
fn relaid(reader: &Reader, number: usize, position: &str) -> Arc<Page> {
    let page = (*test_page(reader.cache.generation, number)).clone();
    Arc::new(Page { position: Position(position.into()), ..page })
}

/// An open book of 20 pages with page 0 on screen, checking Manual, so that
/// only sends reach the server.
fn opened_at_0(t: &Setup) -> Reader {
    t.config.lock().unwrap().check = Direction::Manual;
    let mut reader = sync_reader(t, 1);
    reader.pages = 20;
    show(&mut reader, 0);
    reader
}

fn always() -> Box<Reach> {
    Box::new(|_, _, _| Ok(None))
}

/// The pages sent, in order.
fn sent(t: &Setup) -> Vec<String> {
    t.service.wait_idle();
    t.fake.requests().iter().filter_map(|r| r.strip_prefix("PUT a.epub ")).map(str::to_owned).collect()
}

fn phone(position: Option<&str>) -> verso_core::sync::Remote {
    verso_core::sync::Remote {
        position: position.map(|p| Position(p.into())),
        percent: Some(0.45),
        device: "Phone".into(),
        device_id: "PHONE".into(),
        timestamp: 5000,
        ..Default::default()
    }
}

fn on_page_9(by_progress: bool) -> verso_core::document::thread::LocatedPage {
    verso_core::document::thread::LocatedPage { page: 9, progress: 4500, offset: None, by_progress }
}

/// Offers `source` on page 9 with the card and takes it.
fn take_card(reader: &mut Reader, source: super::offer::Source, position: Option<&str>) {
    let theme = Theme::for_dpi(150);
    let here = reader.shown.as_ref().map(|p| (p.generation, p.number)).unwrap();
    let l10n = L10n::default();
    let screen = reader.screen;
    let card = super::offer::Card::new(source, on_page_9(position.is_none()), here, None, &theme, screen, l10n);
    reader.offer.show(card);
    test_cx(&theme, |cx| reader.offer_answer(super::offer::Answer::Go, Some(cx)));
}

/// Takes the phone's position on page 9 from the pill or the card.
fn take_offer(reader: &mut Reader, pill: bool, position: Option<&str>) {
    let theme = Theme::for_dpi(150);
    if !pill {
        return take_card(reader, super::offer::Source::Server(phone(position), 0), position);
    }
    reader.sync.pill = Some(super::sync_pill::Pill {
        remote: phone(position),
        found: on_page_9(position.is_none()),
        generation: reader.cache.generation,
        jump: position.map(|p| Position(p.into())),
        over: None,
    });
    draw_reader(reader, &theme);
    let at = reader.sync.rect.center();
    tap_at(reader, &theme, at);
    assert!(reader.sync.pill.is_none(), "taken");
}

/// What `books/a.json` says was dealt with.
fn seen(reader: &Reader) -> Option<verso_core::sync::Seen> {
    reader.persistence.flush().unwrap();
    reader.store.book("a").sync_seen
}

/// The book thread's answer to the jump under way.
fn jumped(reader: &mut Reader, page: Arc<Page>) {
    assert_ne!(reader.jump, 0, "a jump is under way");
    let reply = Reply::Jumped { jump: reader.jump, page };
    test_cx(&Theme::for_dpi(150), |cx| reader.receive(reply, cx));
}

/// The page an accepted offer leads to isn't sent back at close, sleep, quit
/// or the interval, however it arrives; the page left for it, still unsent,
/// isn't sent over it either. The next turn is. The offer is recorded once its
/// page is on screen.
#[test]
fn an_accepted_offers_page_is_not_sent_back() {
    type Arrive = fn(&mut Reader);
    let ways: [(&str, Option<&str>, bool, Arrive); 5] = [
        ("jump", Some("/s"), false, |r| jumped(r, test_page(1, 9))),
        ("cached", Some("/s"), true, |_| ()),
        ("percentage", None, false, |r| {
            test_cx(&Theme::for_dpi(150), |cx| r.receive(Reply::Page(test_page(1, 9)), cx));
        }),
        ("cached percentage", None, true, |_| ()),
        ("after a relayout", Some("/s"), false, |r| {
            relayout(r);
            let page = relaid(r, 1, "page-1b");
            display(r, page);
            r.after_present();
            jumped(r, relaid(r, 9, "page-9b"));
        }),
    ];
    for (name, position, cached, arrive) in ways {
        for pill in [false, true] {
            let t = setup_with(Some(Direction::Automatic), always());
            t.config.lock().unwrap().send_every = 1;
            let mut reader = opened_at_0(&t);
            show(&mut reader, 1);
            if cached {
                reader.cache.insert(test_page(1, 9), (9, 0));
            }
            take_offer(&mut reader, pill, position);
            arrive(&mut reader);
            assert_eq!(reader.shown.as_ref().unwrap().number, 9, "{name}");
            // Not on screen yet: the page left isn't sent.
            reader.on_sleep();
            assert!(sent(&t).is_empty(), "{name}, pill {pill}: before it is on screen");
            assert_eq!(seen(&reader), None, "{name}, pill {pill}: before it is on screen");
            reader.after_present();
            let taken = verso_core::sync::Seen::of(&phone(position));
            assert_eq!(seen(&reader), Some(taken), "{name}, pill {pill}");
            reader.sync_presented(Instant::now() + Duration::from_secs(120));
            reader.on_sleep();
            reader.on_quit().unwrap();
            assert!(sent(&t).is_empty() && t.state().pending.is_empty(), "{name}, pill {pill}: sent back");
            // A new layout of the page taken is no move either.
            relayout(&mut reader);
            let page = relaid(&reader, 8, "page-9c");
            display(&mut reader, page);
            reader.after_present();
            reader.on_sleep();
            assert!(sent(&t).is_empty(), "{name}, pill {pill}: laid out again");
            // Nor after a look at the next page and back.
            show(&mut reader, 10);
            let page = relaid(&reader, 8, "page-9c");
            display(&mut reader, page);
            reader.after_present();
            relayout(&mut reader);
            let page = relaid(&reader, 7, "page-9d");
            display(&mut reader, page);
            reader.after_present();
            reader.on_sleep();
            assert!(sent(&t).is_empty(), "{name}, pill {pill}: turned and back");
            show(&mut reader, 10);
            reader.close().unwrap();
            assert_eq!(sent(&t), ["page-10"], "{name}, pill {pill}: the next turn");
        }
    }
}

/// Taking an offer for the page already up lands at once.
#[test]
fn an_offer_for_the_page_on_screen_lands_without_a_new_page() {
    for (on_screen, position) in [(true, None), (false, None), (true, Some("/s")), (false, Some("/s"))] {
        let t = setup_with(Some(Direction::Automatic), always());
        let mut reader = opened_at_0(&t);
        if on_screen {
            show(&mut reader, 9);
        } else {
            show(&mut reader, 1);
            display(&mut reader, test_page(1, 9));
        }
        let (to, remote) = (position.map(|p: &str| Position(p.into())), phone(position));
        test_cx(&Theme::for_dpi(150), |cx| reader.jump_to_offer(Some(9), to, Some(remote.clone()), cx));
        if position.is_some() {
            jumped(&mut reader, test_page(1, 9));
        }
        assert!(reader.sync.landing.is_none());
        reader.on_sleep();
        reader.after_present();
        assert_eq!(seen(&reader), Some(verso_core::sync::Seen::of(&remote)), "on screen {on_screen}, {position:?}");
        reader.close().unwrap();
        assert!(sent(&t).is_empty(), "on screen {on_screen}, {position:?}");
    }
}

/// Turning on from an accepted offer's page before it is on screen: until the
/// next one is, there is nothing newer than the offer to send.
#[test]
fn turning_on_from_an_unseen_landing_sends_only_the_next_page() {
    for on_screen in [false, true] {
        let t = setup_with(Some(Direction::Automatic), always());
        let mut reader = opened_at_0(&t);
        show(&mut reader, 1);
        take_offer(&mut reader, true, Some("/s"));
        jumped(&mut reader, test_page(1, 9));
        display(&mut reader, test_page(1, 10));
        if on_screen {
            reader.after_present();
        }
        reader.close().unwrap();
        let expected: &[&str] = if on_screen { &["page-10"] } else { &[] };
        assert_eq!(sent(&t), expected, "on screen {on_screen}");
    }
}

/// Going on before an accepted offer's page is on screen answers the offer once
/// the next page is: that one is sent, not refused for the offer. Back on the
/// page last sent, the reader stayed: a page left waiting still goes.
#[test]
fn going_on_before_an_offer_lands_answers_it() {
    let theme = Theme::for_dpi(150);
    for (displayed, to, expected) in [(false, 10, "page-10"), (true, 10, "page-10"), (false, 1, "page-1")] {
        let case = format!("displayed {displayed}, to {to}");
        let reach: Box<Reach> =
            Box::new(|trigger, _, _| if trigger == Trigger::Sleep { Err(Offline) } else { Ok(None) });
        let t = setup_with(Some(Direction::Automatic), reach);
        let mut reader = opened_at_0(&t);
        show(&mut reader, 1);
        reader.on_sleep();
        take_offer(&mut reader, true, Some("/s"));
        if displayed {
            jumped(&mut reader, test_page(1, 9));
        }
        test_cx(&theme, |cx| {
            reader.go(to, cx);
            reader.receive(Reply::Page(test_page(1, to)), cx);
        });
        // A page still on screen needs no new frame.
        assert_eq!(seen(&reader).is_some(), to == 1, "{case}");
        reader.after_present();
        assert!(seen(&reader).is_some(), "{case}");
        t.service.wait_idle();
        assert_eq!(t.state().pending.contains_key("a"), to == 1, "{case}");
        reader.close().unwrap();
        assert_eq!(sent(&t), [expected], "{case}");
    }
}

/// KOReader's position is news to the server: its page is sent.
#[test]
fn an_accepted_koreader_offer_is_sent() {
    let t = setup_with(Some(Direction::Automatic), always());
    let mut reader = opened_at_0(&t);
    let source = super::offer::Source::Koreader(verso_core::koreader::Progress {
        position: Position("/k".into()),
        percent: 0.45,
        status: verso_core::koreader::Status::Reading,
        modified: 100,
        status_day: None,
    });
    take_card(&mut reader, source, Some("/k"));
    jumped(&mut reader, test_page(1, 9));
    reader.after_present();
    reader.close().unwrap();
    assert_eq!(sent(&t), ["page-9"]);
}

/// Closing, or sleeping and waking, right after taking an offer sends no older
/// page over it: one moved to, one whose send was refused, or one an offline
/// sleep left waiting. When that goes out later, the server's record, not dealt
/// with yet, refuses it and is kept to offer.
#[test]
fn closing_before_an_accepted_offer_lands_sends_nothing() {
    type Stop = fn(&mut Reader);
    let stops: [(&str, Stop); 2] = [
        ("close", |r| r.close().unwrap()),
        ("sleep", |r| {
            r.on_sleep();
            r.sync_on_wake();
            r.after_present();
        }),
    ];
    for case in ["moved", "refused", "offline"] {
        for (stopped, stop) in stops {
            let case_name = format!("{case}, {stopped}");
            let reach: Box<Reach> =
                Box::new(
                    move |trigger, _, _| {
                        if trigger == Trigger::Sleep && case == "offline" { Err(Offline) } else { Ok(None) }
                    },
                );
            let t = setup_with(Some(Direction::Automatic), reach);
            let mut reader = opened_at_0(&t);
            show(&mut reader, 1);
            t.record("PHONE", 5000);
            if case != "moved" {
                reader.on_sleep();
                t.service.wait_idle();
                assert_eq!(t.service.stopped("a"), case == "refused");
                assert_eq!(t.state().pending.contains_key("a"), case == "offline");
            }
            let before = t.fake.requests();
            take_offer(&mut reader, true, Some("/s"));
            stop(&mut reader);
            t.service.wait_idle();
            assert_eq!(t.fake.requests(), before, "{case_name}");
            assert_eq!(seen(&reader), None, "{case_name}");
            t.service.send(verso_core::sync::service::Job::Flush { trigger: Trigger::Close, battery: None });
            assert!(sent(&t).is_empty() && t.state().pending.is_empty(), "{case_name}: refused");
            assert_eq!(t.state().refused.contains_key("a"), case != "moved", "{case_name}: kept to offer");
        }
    }
}

/// A check answered on the way to an offer's page doesn't offer the same record
/// again; a newer one it does, and once that is dismissed, landing on the older
/// one doesn't bring it back.
#[test]
fn a_check_on_the_way_to_an_offer_brings_only_a_newer_record() {
    let theme = Theme::for_dpi(150);
    for (later, offered) in [(500, None), (700, Some(700))] {
        let t = setup_with(Some(Direction::Automatic), always());
        let mut reader = sync_reader(&t, 1);
        reader.pages = 20;
        show(&mut reader, 0);
        let check = |reader: &mut Reader, at| {
            t.service.wait_idle();
            t.record("PHONE", at);
            let position = Position(format!("/body/p[{at}]"));
            t.fake.records.lock().unwrap().get_mut("a.epub").unwrap().position = Some(position);
            reader.sync_on_wake();
            reader.after_present();
            t.service.wait_idle();
        };
        check(&mut reader, 500);
        test_cx(&theme, |cx| reader.receive_sync(cx));
        let (request, _) = reader.sync.lookup.clone().unwrap();
        test_cx(&theme, |cx| reader.receive(Reply::Located { request, found: Some(on_page_9(false)) }, cx));
        draw_reader(&mut reader, &theme);
        check(&mut reader, later);
        let at = reader.sync.rect.center();
        tap_at(&mut reader, &theme, at);
        assert!(reader.sync.landing.is_some());
        test_cx(&theme, |cx| reader.receive_sync(cx));
        let pulled = reader.sync.pulled.clone().map(|(remote, _)| remote);
        assert_eq!(pulled.as_ref().map(|remote| remote.timestamp), offered);
        assert!(reader.sync.pill.is_none() && reader.offer.waiting().is_none());
        if let Some(newer) = &pulled {
            reader.record_sync_seen(newer, false);
        }
        jumped(&mut reader, test_page(1, 9));
        reader.after_present();
        assert_eq!(seen(&reader).map(|seen| seen.timestamp), Some(later));
    }
}

/// With a new layout asked for before the page taken is on screen, its place
/// isn't saved until that layout shows: neither is the offer.
#[test]
fn an_offer_is_recorded_no_sooner_than_its_place() {
    for laid_out in [false, true] {
        let t = setup_with(Some(Direction::Automatic), always());
        let mut reader = opened_at_0(&t);
        take_offer(&mut reader, true, Some("/s"));
        jumped(&mut reader, test_page(1, 9));
        relayout(&mut reader);
        reader.after_present();
        if laid_out {
            let page = relaid(&reader, 8, "page-9b");
            display(&mut reader, page);
            reader.after_present();
        }
        reader.close().unwrap();
        assert_eq!(seen(&reader).is_some(), laid_out);
        assert_eq!(reader.store.book("a").position.0, if laid_out { "page-9b" } else { "page-0" });
        assert!(sent(&t).is_empty(), "laid out {laid_out}");
    }
}

/// An offer whose page never comes stops holding sends back. It isn't recorded, and a page an offline sleep
/// left waiting still waits.
#[test]
fn an_offer_given_up_lets_pages_go_again() {
    type GiveUp = fn(&mut Reader, &mut EventCx);
    // The page sent at close: one not queued before, and one that waited.
    let ways: [(&str, Option<&str>, GiveUp, [&str; 2]); 3] = [
        (
            "error",
            Some("/s"),
            |r, cx| r.receive(Reply::Error { generation: 1, message: "lost".into(), refused: None, jump: Some(1) }, cx),
            ["page-1", "page-1"],
        ),
        (
            "failed page",
            Some("/s"),
            |r, cx| {
                let part = r.target_part;
                r.jump = 0;
                r.receive(Reply::PageFailed { generation: 1, number: 9, part, message: "lost".into() }, cx);
            },
            ["page-1", "page-1"],
        ),
        (
            "percentage, new layout",
            None,
            |r, _| {
                relayout(r);
                let page = relaid(r, 2, "page-1b");
                display(r, page);
            },
            ["page-1b", "page-1"],
        ),
    ];
    for (name, position, give_up, expected) in ways {
        for waiting in [false, true] {
            let reach: Box<Reach> =
                Box::new(|trigger, _, _| if trigger == Trigger::Sleep { Err(Offline) } else { Ok(None) });
            let t = setup_with(Some(Direction::Automatic), reach);
            let mut reader = opened_at_0(&t);
            show(&mut reader, 1);
            if waiting {
                reader.on_sleep();
            }
            take_offer(&mut reader, true, position);
            assert!(reader.sync.landing.is_some(), "{name}");
            test_cx(&Theme::for_dpi(150), |cx| give_up(&mut reader, cx));
            reader.after_present();
            t.service.wait_idle();
            assert_eq!(t.state().pending.contains_key("a"), waiting, "{name}");
            reader.close().unwrap();
            assert_eq!(sent(&t), [expected[usize::from(waiting)]], "{name}, waiting {waiting}");
            assert_eq!(seen(&reader), None, "{name}, waiting {waiting}");
        }
    }
}

/// The same place starting elsewhere in a new layout isn't sent, also after a
/// send and before it is on screen; a page turned to before it is.
#[test]
fn a_new_layout_is_no_move() {
    for (turned, sent_before, on_screen) in
        [(false, false, true), (false, false, false), (true, true, true), (true, true, false), (true, false, true)]
    {
        let case = format!("turned {turned}, sent before {sent_before}, on screen {on_screen}");
        let t = setup_with(Some(Direction::Automatic), always());
        let mut reader = opened_at_0(&t);
        if turned {
            show(&mut reader, 1);
        }
        if sent_before {
            reader.on_sleep();
            assert_eq!(sent(&t), ["page-1"], "{case}");
        }
        relayout(&mut reader);
        let page = relaid(&reader, 2, "page-1b");
        display(&mut reader, page);
        if on_screen {
            reader.after_present();
        }
        reader.close().unwrap();
        let expected: &[&str] = match (turned, sent_before) {
            (true, true) => &["page-1"],
            (true, false) => &["page-1b"],
            _ => &[],
        };
        assert_eq!(sent(&t), expected, "{case}");
    }
}

/// Over a Text preview, close, sleep and quit send the page read to before
/// it, never the preview's; without one there is nothing to send.
#[test]
fn a_preview_is_never_sent_and_hides_no_progress() {
    type Stop = fn(&mut Reader);
    let stops: [(&str, Stop); 3] =
        [("close", |r| r.close().unwrap()), ("sleep", |r| r.on_sleep()), ("quit", |r| r.on_quit().unwrap())];
    for (name, stop) in stops {
        for turned in [true, false] {
            let t = setup_with(Some(Direction::Automatic), always());
            let mut reader = opened_at_0(&t);
            if turned {
                show(&mut reader, 1);
            }
            relayout(&mut reader);
            reader.layout = LayoutState::Running { trying: true, notice: Notice::Hidden };
            let page = relaid(&reader, 3, "preview");
            test_cx(&Theme::for_dpi(150), |cx| reader.receive(Reply::Preview(page), cx));
            assert!(reader.bars.pages_stale);
            reader.after_present();
            stop(&mut reader);
            let mut out = sent(&t);
            out.extend(t.state().pending.get("a").map(|l| l.position.0.clone()));
            assert_eq!(out, if turned { vec!["page-1"] } else { vec![] }, "{name}, turned {turned}");
        }
    }
}

/// Closing before the opening page is on screen has nothing to send.
#[test]
fn closing_before_the_opening_page_shows_sends_nothing() {
    let t = setup_with(Some(Direction::Automatic), always());
    let mut reader = sync_reader(&t, 1);
    display(&mut reader, test_page(1, 5));
    reader.close().unwrap();
    assert!(sent(&t).is_empty() && t.state().pending.is_empty());
}

/// Saves `change` to the sync settings over the open book, as Settings does.
fn change_sync(t: &Setup, reader: &mut Reader, change: impl Fn(&mut Config)) {
    change(&mut t.config.lock().unwrap());
    let mut saved = reader.settings.clone();
    change(&mut saved.progress_sync);
    reader.sync_settings(&saved);
}

/// Another server, account or naming over the open book: the old one's offers
/// go, wherever they wait, as does its reply still on the way, and the new
/// one is checked, whose older record is offered.
#[test]
fn another_login_drops_the_old_offers_and_checks_again() {
    use super::offer::Source;
    type Change = fn(&mut Config);
    let theme = Theme::for_dpi(150);
    let changes: [(&str, Change); 4] = [
        ("server", |c| c.address = "https://other.example".into()),
        ("account", |c| c.username = "other".into()),
        ("naming", |c| c.matching = verso_core::sync::config::Matching::Filename),
        ("signed out", |c| c.key.clear()),
    ];
    for (name, change) in changes {
        for place in ["found", "card", "pill"] {
            let case = format!("{name}, {place}");
            let t = setup_with(Some(Direction::Automatic), always());
            t.record("PHONE", 500);
            let mut reader = sync_reader(&t, 1);
            present(&mut reader, 0);
            t.service.wait_idle();
            test_cx(&theme, |cx| reader.receive_sync(cx));
            let Some(Source::Server(remote, pushed)) = reader.offer.waiting().cloned() else {
                panic!("{case}: not offered");
            };
            match place {
                "card" => {
                    let source = Source::Server(remote, pushed);
                    let l10n = L10n::default();
                    let screen = reader.screen;
                    let card = super::offer::Card::new(source, on_page_9(false), (1, 0), None, &theme, screen, l10n);
                    reader.offer.show(card);
                }
                "pill" => {
                    reader.offer.abandon();
                    let request = reader.offer.request(1);
                    reader.sync.lookup = Some((request, remote.clone()));
                    reader.sync.pulled = Some((remote.clone(), pushed));
                    reader.sync.pill = Some(super::sync_pill::Pill {
                        remote,
                        found: on_page_9(true),
                        generation: 1,
                        jump: None,
                        over: None,
                    });
                }
                _ => {}
            }
            // The old login's next reply comes after the change.
            t.record("PHONE", 700);
            reader.sync_on_wake();
            reader.sync.woke = false;
            present(&mut reader, 0);
            t.service.wait_idle();
            change_sync(&t, &mut reader, change);
            test_cx(&theme, |cx| reader.receive_sync(cx));
            assert!(reader.offer.waiting().is_none() && reader.offer.card().is_none(), "{case}");
            assert!(reader.sync.pulled.is_none() && reader.sync.pill.is_none(), "{case}");
            assert!(reader.sync.lookup.is_none(), "{case}");
            t.record("PHONE", 100);
            t.record_for("name:a.epub", "PHONE", 100);
            present(&mut reader, 0);
            t.service.wait_idle();
            test_cx(&theme, |cx| reader.receive_sync(cx));
            let offered = match reader.offer.waiting() {
                Some(Source::Server(remote, _)) => Some(remote.timestamp),
                _ => None,
            };
            assert_eq!(offered, (name != "signed out").then_some(100), "{case}");
        }
    }
}

/// Turning sync off drops the server's offer, also one taken whose page isn't
/// here yet, unrecorded; KOReader's stays. So does another login.
#[test]
fn sync_off_drops_only_the_servers_offer() {
    use super::offer::Source;
    let koreader = Source::Koreader(verso_core::koreader::Progress {
        position: Position("/k".into()),
        percent: 0.45,
        status: verso_core::koreader::Status::Reading,
        modified: 100,
        status_day: None,
    });
    let changes: [fn(&mut Config); 2] = [|c| c.on = false, |c| c.username = "other".into()];
    for change in changes {
        for (source, kept) in [(Source::Server(phone(Some("/s")), 0), false), (koreader.clone(), true)] {
            let t = setup_with(Some(Direction::Automatic), always());
            let mut reader = opened_at_0(&t);
            assert!(reader.offer.offer(source));
            change_sync(&t, &mut reader, change);
            assert_eq!(reader.offer.waiting().is_some(), kept);
        }
        let t = setup_with(Some(Direction::Automatic), always());
        let mut reader = opened_at_0(&t);
        take_offer(&mut reader, true, Some("/s"));
        change_sync(&t, &mut reader, change);
        jumped(&mut reader, test_page(1, 9));
        reader.after_present();
        assert_eq!(seen(&reader), None);
    }
}

/// Off and on again loses no page still to send, nor one read meanwhile; a page
/// already sent, or only laid out again meanwhile, still isn't sent. Sync first
/// turned on over the open book starts from the page shown then.
#[test]
fn turning_sync_off_and_on_keeps_what_is_still_to_send() {
    type Step = fn(&mut Reader);
    fn nothing(_: &mut Reader) {}
    fn turn(r: &mut Reader) {
        show(r, 1);
    }
    fn sleep(r: &mut Reader) {
        turn(r);
        r.on_sleep();
    }
    fn lay_out(r: &mut Reader) {
        relayout(r);
        let page = relaid(r, 2, "page-1b");
        display(r, page);
        r.after_present();
    }
    let cases: [(&str, bool, Step, Step, &[&str]); 7] = [
        ("unsent", true, turn, nothing, &["page-1"]),
        ("read while off", true, nothing, turn, &["page-1"]),
        ("unsent, laid out while off", true, turn, lay_out, &["page-1b"]),
        ("not moved", true, nothing, nothing, &[]),
        ("only laid out while off", true, nothing, lay_out, &[]),
        ("sent before", true, sleep, nothing, &["page-1"]),
        ("off at the open", false, lay_out, turn, &[]),
    ];
    for (name, on_at_open, before, while_off, expected) in cases {
        for frame in [true, false] {
            let t = setup_with(Some(Direction::Automatic), always());
            let mut reader = opened_at_0(&t);
            reader.book_path = Some(t.book.path.clone());
            if !on_at_open {
                change_sync(&t, &mut reader, |c| c.on = false);
                reader.sync = Default::default();
            }
            before(&mut reader);
            t.service.wait_idle();
            if on_at_open {
                change_sync(&t, &mut reader, |c| c.on = false);
            }
            while_off(&mut reader);
            change_sync(&t, &mut reader, |c| c.on = true);
            if frame {
                reader.after_present();
            }
            reader.close().unwrap();
            assert_eq!(sent(&t), expected, "{name}, frame {frame}");
        }
    }
}

/// Another login loses no page still to send, also through a new layout, and
/// a new layout alone is still no move. After taking the old server's offer,
/// the page left for it isn't sent, and the page taken is news to the new one.
#[test]
fn another_login_keeps_what_is_still_to_send() {
    type Step = fn(&mut Reader);
    fn taken(r: &mut Reader) {
        take_offer(r, true, Some("/s"));
    }
    fn landed(r: &mut Reader) {
        taken(r);
        jumped(r, test_page(1, 9));
    }
    fn laid_out(r: &mut Reader) {
        relayout(r);
        let page = relaid(r, 2, "again");
        display(r, page);
    }
    let none: Step = |_| ();
    let cases: [(&str, Step, Step, &[&str]); 9] = [
        ("turned", |r| show(r, 1), none, &["page-1"]),
        (
            "turned, new layout",
            |r| show(r, 1),
            |r| {
                laid_out(r);
                r.after_present();
            },
            &["again"],
        ),
        ("not turned", none, |r| r.after_present(), &[]),
        ("new layout before", laid_out, |r| r.after_present(), &[]),
        (
            "taken",
            |r| {
                show(r, 1);
                taken(r);
            },
            none,
            &[],
        ),
        (
            "taken, lands after",
            taken,
            |r| {
                jumped(r, test_page(1, 9));
                r.after_present();
            },
            &["page-9"],
        ),
        (
            "landed, not on screen",
            |r| {
                show(r, 1);
                landed(r);
            },
            none,
            &[],
        ),
        ("landed, on screen after", landed, |r| r.after_present(), &["page-9"]),
        (
            "landed, new layout after",
            landed,
            |r| {
                r.after_present();
                laid_out(r);
                r.after_present();
            },
            &["again"],
        ),
    ];
    for (name, before, after, expected) in cases {
        let t = setup_with(Some(Direction::Automatic), always());
        let mut reader = opened_at_0(&t);
        before(&mut reader);
        change_sync(&t, &mut reader, |c| c.username = "other".into());
        after(&mut reader);
        reader.close().unwrap();
        assert_eq!(sent(&t), expected, "{name}");
    }
}

/// The page *Sync now* sent counts as sent: closing, sleeping or quitting
/// doesn't send or queue it again, in a new layout or over a phone that read on
/// since either. One it couldn't send, one turned to since and one another
/// login hasn't got still go.
#[test]
fn a_page_sync_now_sent_goes_again_only_when_the_server_needs_it() {
    type Step = fn(&Setup, &mut Reader);
    fn sync_now(t: &Setup) {
        t.service.ask(verso_core::sync::service::Asker::Drawer, verso_core::sync::service::Ask::SyncNow);
        t.service.wait_idle();
    }
    fn stayed(t: &Setup, r: &mut Reader) {
        t.record("PHONE", 5000);
        r.record_sync_seen(&phone(Some("/s")), false);
    }
    fn there_and_back(t: &Setup, r: &mut Reader) {
        for name in ["other", "reader"] {
            change_sync(t, r, |c| c.username = name.into());
            r.after_present();
        }
    }
    let none: Step = |_, _| ();
    let quit: Step = |_, r| r.on_quit().unwrap();
    let close: Step = |_, r| r.close().unwrap();
    let sleep: Step = |_, r| r.on_sleep();
    fn laid_out(_: &Setup, r: &mut Reader) {
        relayout(r);
        let page = relaid(r, 2, "page-1b");
        display(r, page);
        r.after_present();
    }
    // Whether *Sync now* gets through, what happens then, how the session
    // ends, and what is sent or queued after *Sync now*.
    let cases: [(&str, bool, Step, Step, &[&str]); 17] = [
        ("quit", true, none, quit, &[]),
        ("close", true, none, close, &[]),
        ("sleep", true, none, sleep, &[]),
        ("new layout", true, laid_out, quit, &[]),
        (
            "off and on",
            true,
            |t, r| [false, true].map(|on| change_sync(t, r, |c| c.on = on)).into_iter().collect(),
            quit,
            &[],
        ),
        ("offline", false, none, quit, &["page-1"]),
        ("turned", true, |_, r| show(r, 2), quit, &["page-2"]),
        ("turned back", true, |_, r| show(r, 0), quit, &["page-0"]),
        ("stayed, close", true, stayed, close, &[]),
        ("stayed, quit", true, stayed, quit, &[]),
        (
            "refused since, stayed",
            true,
            |t, r| {
                t.record("PHONE", 5000);
                sync_now(t);
                stayed(t, r);
            },
            quit,
            &["page-1"],
        ),
        (
            "went to the phone's place, turned back",
            true,
            |t, r| {
                t.record("PHONE", 5000);
                take_offer(r, true, Some("/s"));
                jumped(r, test_page(1, 9));
                r.after_present();
                show(r, 1);
            },
            quit,
            &["page-1"],
        ),
        (
            "turned while off, new layout",
            true,
            |t, r| {
                change_sync(t, r, |c| c.on = false);
                show(r, 2);
                laid_out(t, r);
                change_sync(t, r, |c| c.on = true);
            },
            quit,
            &["page-1b"],
        ),
        ("another login", true, |t, r| change_sync(t, r, |c| c.username = "other".into()), quit, &["page-1"]),
        ("another login and back, close", true, there_and_back, close, &[]),
        ("another login and back, sleep", true, there_and_back, sleep, &[]),
        (
            "another login, new layout",
            true,
            |t, r| {
                r.after_present();
                change_sync(t, r, |c| c.username = "other".into());
                laid_out(t, r);
            },
            quit,
            &["page-1b"],
        ),
    ];
    for (name, online, then, end, expected) in cases {
        let reach: Box<Reach> =
            Box::new(move |trigger, _, _| if trigger == Trigger::SyncNow && !online { Err(Offline) } else { Ok(None) });
        let t = setup_with(Some(Direction::Automatic), reach);
        let mut reader = opened_at_0(&t);
        reader.book_path = Some(t.book.path.clone());
        show(&mut reader, 1);
        sync_now(&t);
        let before = sent(&t).len();
        assert_eq!(before, usize::from(online), "{name}");
        then(&t, &mut reader);
        end(&t, &mut reader);
        let mut out = sent(&t).split_off(before);
        out.extend(t.state().pending.get("a").map(|l| l.position.0.clone()));
        assert_eq!(out, expected, "{name}");
    }
}

/// A session that ends while *Sync now* is still sending its page leaves
/// nothing behind: neither a second send nor a page that waits.
#[test]
fn ending_while_sync_now_sends_the_page_sends_it_once() {
    type End = fn(&mut Reader);
    let ends: [(&str, End); 3] =
        [("close", |r| r.close().unwrap()), ("sleep", |r| r.on_sleep()), ("quit", |r| r.on_quit().unwrap())];
    for (name, end) in ends {
        for direction in [Direction::Automatic, Direction::Manual] {
            for offline in [false, true] {
                // Wi-Fi is gone for the end's own send.
                let reach: Box<Reach> =
                    Box::new(
                        move |trigger, _, _| {
                            if offline && trigger != Trigger::SyncNow { Err(Offline) } else { Ok(None) }
                        },
                    );
                let t = setup_with(Some(direction), reach);
                let mut reader = opened_at_0(&t);
                show(&mut reader, 1);
                // Holds the request.
                let records = t.fake.records.lock().unwrap();
                t.service.ask(verso_core::sync::service::Asker::Drawer, verso_core::sync::service::Ask::SyncNow);
                end(&mut reader);
                drop(records);
                let case = format!("{name}, {direction:?}, offline {offline}");
                assert_eq!(sent(&t), ["page-1"], "{case}");
                assert!(t.state().pending.is_empty(), "{case}");
                if name == "sleep" {
                    // The phone reads on, and they keep this page.
                    t.record("PHONE", 5000);
                    reader.sync_on_wake();
                    present(&mut reader, 1);
                    reader.record_sync_seen(&phone(Some("/s")), false);
                    reader.close().unwrap();
                    assert_eq!(sent(&t), ["page-1"], "{case}, stayed");
                    assert!(t.state().pending.is_empty(), "{case}, stayed");
                }
            }
        }
    }
}

/// Laid out anew while *Sync now* is still sending it, the page counts as
/// sent once it went.
#[test]
fn a_page_laid_out_anew_while_sync_now_sends_it_is_not_sent_again() {
    let t = setup_with(Some(Direction::Automatic), always());
    let mut reader = opened_at_0(&t);
    show(&mut reader, 1);
    // Holds the request.
    let records = t.fake.records.lock().unwrap();
    t.service.ask(verso_core::sync::service::Asker::Drawer, verso_core::sync::service::Ask::SyncNow);
    relayout(&mut reader);
    let page = relaid(&reader, 2, "page-1b");
    display(&mut reader, page);
    reader.after_present();
    drop(records);
    assert_eq!(sent(&t), ["page-1"]);
    reader.on_quit().unwrap();
    assert_eq!(sent(&t), ["page-1"]);
    assert!(t.state().pending.is_empty());
}
