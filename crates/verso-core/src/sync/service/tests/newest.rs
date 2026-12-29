//! The phone's rules (`service::newest`): which position was read last, what a
//! round of checks finds and what is kept of it.
use super::*;

/// How far the server's clock is ahead of this device's, in the tests.
const AHEAD: u64 = 5000;

struct Phone(Setup);
impl std::ops::Deref for Phone {
    type Target = Setup;
    fn deref(&self) -> &Setup {
        &self.0
    }
}

fn phone(preset: Preset) -> Phone {
    let t = setup_as(Some(Direction::Automatic), Box::new(|_, _, _| Ok(None)), true, |_| ());
    lock(&t.config).preset = preset;
    if preset == Preset::Readest {
        t.use_readest();
    }
    Phone(t)
}

impl Phone {
    /// Sends a position of the book `a`, which also compares the clocks.
    fn sent(&self) {
        *lock(&self.fake.clock) = unix_now() + AHEAD - 1000;
        self.push("/body/p[1]");
        assert!(self.state().pushed.contains_key("a"));
    }
    /// The Kindle left its record `ago` seconds ago, by the server's clock.
    fn kindle(&self, key: &str, ago: u64) {
        self.record_for(key, "OTHER", unix_now() + AHEAD - ago);
    }
    fn queue(&self, ago: u64) {
        let local = Local { position: Position("/body/p[5]".into()), progress: 5000, at: unix_now() - ago };
        self.service.send(Job::Queue { book: self.book.clone(), local });
        self.service.wait_idle();
    }
    fn flush(&self) {
        self.service.send(Job::Flush { trigger: Trigger::Joined, battery: None });
        self.service.wait_idle();
    }
    fn check_books(&self) {
        self.service.send(Job::CheckBooks { trigger: Trigger::Wake, battery: None });
        self.service.wait_idle();
    }
    /// The books of a library that are being read, the first read last.
    fn reading(&self, ids: &[&str]) {
        let books = ids.iter().enumerate().map(|(i, id)| {
            let path = self.file(&format!("{id}.epub"));
            OpenedBook { ..opened(id, path, "/body/p[2]", 1000 - i as u64) }
        });
        *lock(&self.opened) = Some(books.collect());
    }
    /// The offered books, with whether the app may go there by itself.
    fn offers(&self) -> Vec<(String, bool)> {
        let config = lock(&self.config).clone();
        self.service.offers(&config).into_iter().map(|(id, remote)| (id, remote.newest)).collect()
    }
    fn gets(&self) -> usize {
        self.fake.requests().iter().filter(|r| r.starts_with("GET")).count()
    }
}

fn pulled(phone: &Phone, book: &Book) -> Option<bool> {
    phone.service.take_replies();
    let job = Job::Pull { book: book.clone(), generation: 1, trigger: Trigger::Open, battery: None };
    phone.service.send(job);
    phone.service.wait_idle();
    match phone.service.take_replies().pop() {
        Some(Reply::Pulled { remote, .. }) => remote.map(|r| r.newest),
        _ => None,
    }
}

#[test]
fn the_position_read_last_wins_where_the_order_is_known() {
    use Preset::*;
    // The server, whether the book was sent before, when it was read here
    // since (seconds ago), when the Kindle's record came, and what becomes of
    // it: offered (true: the app may go there by itself) or not.
    let cases = [
        // Nothing read here since our last push.
        (BookOrbit, true, None, 0, Some(true)),
        (Koreader, true, None, 0, Some(true)),
        // Read here before the record, after it, and too close to tell.
        (BookOrbit, true, Some(900), 300, Some(true)),
        (BookOrbit, true, Some(300), 900, None),
        (BookOrbit, true, Some(310), 300, Some(false)),
        // Never sent: the clocks were never compared.
        (BookOrbit, false, Some(900), 300, Some(false)),
        // Servers whose times say nothing sure.
        (CrossPoint, true, None, 0, Some(false)),
        (Readest, true, None, 0, Some(false)),
        (Other, true, None, 0, Some(false)),
        (Other, true, Some(300), 900, Some(false)),
    ];
    for (preset, sent, read, record, expected) in cases {
        let case = format!("{preset:?} sent={sent} read={read:?} record={record}");
        let t = phone(preset);
        if sent {
            t.sent();
            // The push was long ago.
            let mut state = t.state();
            state.pushed.insert("a".into(), unix_now() + AHEAD - 5000);
            state.save(&State::path(&t.data)).unwrap();
        }
        let t = restarted(t);
        t.kindle("a.epub", record);
        if let Some(ago) = read {
            t.queue(ago);
        }
        assert_eq!(pulled(&t, &t.book), expected, "{case}");
        assert_eq!(
            t.offers(),
            expected.map(|newest| ("a".to_owned(), newest)).into_iter().collect::<Vec<_>>(),
            "{case}"
        );
        // Only a page read here later goes over the record.
        t.flush();
        let kept = lock(&t.fake.records)["a.epub"].device_id == "OTHER";
        assert_eq!(kept, expected.is_some(), "{case}");
        assert_eq!(t.offers().len(), usize::from(kept), "{case}: still offered after the send it stopped");
    }
}

/// The phone app started again over the same data.
fn restarted(phone: Phone) -> Phone {
    let mut t = phone.0;
    t.restart(true);
    Phone(t)
}

#[test]
fn a_book_never_read_here_goes_to_the_record_and_a_reset_only_asks() {
    let t = phone(Preset::BookOrbit);
    t.kindle("a.epub", 0);
    assert_eq!(pulled(&t, &t.book), Some(true));
    // Read here before sync was on, at a time nothing compares.
    let t = phone(Preset::BookOrbit);
    t.kindle("a.epub", 0);
    assert_eq!(pulled(&t, &Book { last_read: 50, ..t.book.clone() }), Some(false));
    // BookOrbit stamps a reset anew at every request.
    let t = phone(Preset::BookOrbit);
    t.sent();
    t.record("bookorbit-web", unix_now() + AHEAD + 100);
    lock(&t.fake.records).get_mut("a.epub").unwrap().percent = Some(0.0);
    assert_eq!(pulled(&t, &t.book), Some(false));
}

#[test]
fn what_was_read_here_and_never_queued_stops_a_move() {
    // Sync was off, or another login was used, after our last push: nothing
    // waits, and only `last_opened` tells.
    // Or an older page still waits, and the reading since wasn't queued.
    for waiting in [None, Some(900)] {
        let t = phone(Preset::BookOrbit);
        t.sent();
        let mut state = t.state();
        state.pushed.insert("a".into(), unix_now() + AHEAD - 5000);
        state.save(&State::path(&t.data)).unwrap();
        let t = restarted(t);
        t.kindle("a.epub", 300);
        if let Some(ago) = waiting {
            t.queue(ago);
        }
        let read = |ago: u64| Book { last_read: unix_now() - ago, ..t.book.clone() };
        assert_eq!(pulled(&t, &read(6000)), Some(true), "{waiting:?}: read before our last push");
        assert_eq!(pulled(&t, &read(900)), Some(true), "{waiting:?}: read before the record");
        // Offline too, where the kept record answers.
        *lock(&t.fake.error) = Some(SyncError::Network("off".into()));
        assert_eq!(pulled(&t, &read(100)), Some(false), "{waiting:?}: read after the record, offline");
        *lock(&t.fake.error) = None;
        t.service.end_backoff();
        assert_eq!(pulled(&t, &read(100)), Some(false), "{waiting:?}: read after the record");
    }
}

#[test]
fn an_answered_record_stops_no_send_unless_the_reader_went_there() {
    for (taken, device) in [(false, "KINDLE"), (true, "OTHER")] {
        let t = phone(Preset::BookOrbit);
        t.kindle("a.epub", 0);
        t.queue(0);
        assert_eq!(pulled(&t, &t.book), Some(false));
        let config = lock(&t.config).clone();
        let seen = Seen::of(&t.service.offers(&config)[0].1);
        t.service.send(Job::Settled { book: "a".into(), seen, taken });
        // The book is closed, and `books/a.json` doesn't have the answer yet.
        t.flush();
        assert_eq!(lock(&t.fake.records)["a.epub"].device_id, device, "taken: {taken}");
        assert!(t.state().pending.is_empty() && t.state().details.is_empty(), "taken: {taken}");
    }
}

#[test]
fn ten_changed_books_are_found_in_one_round_and_kept_for_offline() {
    let t = phone(Preset::BookOrbit);
    let ids = ["b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9"];
    t.reading(&ids);
    {
        let mut books = lock(&t.opened);
        let books = books.as_mut().unwrap();
        for (id, path) in [("done", "done.epub"), ("same", "same.epub")] {
            books.push(opened(id, t.file(path), "/body/p[9]", 2000));
        }
        books[10].reading = false;
    }
    for id in ids.iter().chain(&["done", "same"]) {
        t.kindle(&format!("{id}.epub"), 0);
    }
    // One that can't be read, or that the server holds twice, says nothing
    // about the others.
    lock(&t.fake.pull_errors).insert("b4.epub".into(), SyncError::Unreadable);
    lock(&t.fake.pull_errors).insert("b5.epub".into(), SyncError::Status(409));
    t.check_books();
    assert_eq!(t.gets(), 11, "the finished book isn't asked about");
    let found: Vec<String> = t.offers().into_iter().map(|(id, _)| id).collect();
    assert_eq!(found, ["b0", "b1", "b2", "b3", "b6", "b7", "b8", "b9"], "nor is one already there offered");
    assert!(t.service.take_replies().is_empty(), "nothing asks until a book opens");
    t.check_books();
    assert_eq!(t.gets(), 11, "not again right away");

    // Offline after a restart, the kept record answers the open. Once
    // answered it is gone, also when the server sends it again.
    let t = restarted(t);
    *lock(&t.fake.error) = Some(SyncError::Network("off".into()));
    let b0 = Book { id: "b0".into(), path: t.file("b0.epub"), ..t.book.clone() };
    assert_eq!(pulled(&t, &b0), Some(false));
    let config = lock(&t.config).clone();
    let seen = Seen::of(&t.service.offers(&config)[0].1);
    t.service.send(Job::Settled { book: "b0".into(), seen, taken: false });
    t.service.wait_idle();
    *lock(&t.fake.error) = None;
    t.service.end_backoff();
    t.check_books();
    assert_eq!(t.gets(), 11 + 1 + 11);
    assert!(!t.offers().iter().any(|(id, _)| id == "b0"));
    assert_eq!(pulled(&t, &b0), None, "the same record again");
}

/// Komga gives no times. Each move of the other device is offered until it is
/// answered, wherever the answer is, and again for another account.
#[test]
fn a_round_finds_every_move_on_a_server_without_times() {
    for saved in [true, false] {
        let t = phone(Preset::Other);
        *lock(&t.fake.undated) = true;
        // *Sync now* starts a round each time. The first queues every book.
        *lock(&t.opened) = Some(Vec::new());
        assert_eq!(t.sync_now(), Ok(()));
        t.reading(&["b"]);
        let offered = || {
            let _ = t.sync_now();
            let config = lock(&t.config).clone();
            t.service.offers(&config).pop().map(|(_, remote)| remote)
        };

        for place in ["/body/p[8]", "/body/p[9]", "/body/p[8]"] {
            t.kindle("b.epub", 0);
            lock(&t.fake.records).get_mut("b.epub").unwrap().position = Some(Position(place.into()));
            let found = offered().unwrap_or_else(|| panic!("saved={saved}: moved to {place}"));
            assert_eq!(found.position, Some(Position(place.into())));
            assert_eq!((found.newest, found.time()), (false, None));
            assert_eq!(offered().as_ref(), Some(&found), "saved={saved}: kept until it is answered");

            let seen = Seen::of(&found);
            if saved {
                *lock(&t.stored) = Some(seen);
            } else {
                t.service.send(Job::Settled { book: "b".into(), seen, taken: false });
            }
            assert_eq!(offered(), None, "saved={saved}: answered at {place}");
        }
        lock(&t.config).username = "someone".into();
        assert!(offered().is_some_and(|found| found.timestamp == 1), "saved={saved}: another account's record");
    }
}

/// An undated record's number is no time, even where the server stamps what
/// arrives: it teaches no clock, wins no order and loses none.
#[test]
fn a_number_is_never_compared_as_a_time() {
    let t = phone(Preset::Koreader);
    *lock(&t.fake.undated) = true;
    t.push("/body/p[1]");
    assert_eq!((t.state().pushed.contains_key("a"), t.state().clock), (true, None));
    t.kindle("a.epub", 0);
    assert_eq!(pulled(&t, &t.book), Some(false), "nothing was read here since, and still no move");

    // The clocks were compared before: a page read here doesn't go over it.
    let t = phone(Preset::Koreader);
    t.sent();
    assert!(t.state().clock.is_some());
    *lock(&t.fake.undated) = true;
    let kept = || lock(&t.fake.records)["a.epub"].device_id == "OTHER";
    t.kindle("a.epub", 0);
    t.queue(0);
    t.flush();
    assert!(kept());
    // Nor over the next one, though the answer to this one isn't saved yet.
    let config = lock(&t.config).clone();
    let seen = Seen::of(&t.service.offers(&config)[0].1);
    t.service.send(Job::Settled { book: "a".into(), seen, taken: false });
    lock(&t.fake.records).get_mut("a.epub").unwrap().position = Some(Position("/body/p[8]".into()));
    t.queue(0);
    t.flush();
    assert!(kept() && t.offers() == [("a".to_owned(), false)]);
}

/// The other device moves on while its last place is still offered here:
/// answering that one leaves the new one, though neither has a time.
#[test]
fn an_answer_ends_only_the_undated_record_it_was_for() {
    let mut t = phone(Preset::Other);
    *lock(&t.fake.undated) = true;
    let kept = |t: &Phone| t.service.offers(&lock(&t.config).clone()).pop().expect("an offer").1;
    t.kindle("a.epub", 0);
    assert_eq!(pulled(&t, &t.book), Some(false));
    let seen = Seen::of(&kept(&t));
    lock(&t.fake.records).get_mut("a.epub").unwrap().position = Some(Position("/body/p[8]".into()));
    assert_eq!(pulled(&t, &t.book), Some(false));
    let moved = kept(&t);
    t.service.send(Job::Settled { book: "a".into(), seen: seen.clone(), taken: false });
    t.service.wait_idle();
    assert_eq!(kept(&t), moved);
    // It answers an open without a network too.
    t.0.book.seen = Some(seen);
    *lock(&t.fake.error) = Some(SyncError::Network("off".into()));
    assert_eq!(pulled(&t, &t.book), Some(false));
}

/// A book the server can't answer for stays queued: *Sync now* reports it and
/// still asks about the others.
#[test]
fn sync_now_checks_the_other_books_past_one_it_cant_send() {
    for error in [SyncError::Unreadable, SyncError::Status(409), SyncError::Status(413)] {
        let t = phone(Preset::BookOrbit);
        // The first *Sync now* queues every book.
        *lock(&t.opened) = Some(Vec::new());
        assert_eq!(t.sync_now(), Ok(()));
        t.reading(&["b"]);
        t.kindle("b.epub", 0);
        t.queue(0);
        lock(&t.fake.pull_errors).insert("a.epub".into(), error.clone());
        assert_eq!(t.sync_now(), Err(error.clone()));
        assert_eq!(t.offers().len(), 1, "{error:?}");
        assert!(t.state().pending.contains_key("a"), "{error:?}");
    }
}

#[test]
fn a_round_asks_about_the_books_read_last_only() {
    let t = phone(Preset::BookOrbit);
    let ids: Vec<String> = (0..40).map(|i| format!("b{i:02}")).collect();
    t.reading(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    t.check_books();
    let asked = t.fake.requests();
    assert_eq!(asked.len(), 20);
    assert_eq!((asked[0].as_str(), asked[19].as_str()), ("GET b00.epub", "GET b19.epub"));
}

#[test]
fn offers_belong_to_the_server_account_book_and_matching() {
    type Change = (&'static str, fn(&mut Config));
    let changes: [Change; 4] = [
        ("server", |c| c.address = "https://other.example".into()),
        ("account", |c| c.username = "someone".into()),
        ("matching", |c| c.matching = Matching::Filename),
        ("off", |c| c.on = false),
    ];
    for (what, change) in changes {
        let t = phone(Preset::BookOrbit);
        t.reading(&["b"]);
        t.kindle("b.epub", 0);
        t.check_books();
        assert_eq!(t.offers().len(), 1);
        let before = lock(&t.config).clone();
        change(&mut lock(&t.config));
        assert!(t.offers().is_empty(), "{what}: hidden at once");
        lock(&t.fake.records).clear();
        t.check_books();
        *lock(&t.config) = before;
        assert_eq!(t.offers().len(), usize::from(what == "off"), "{what}");
    }
    // Another file under the same id is another book to the server.
    let t = phone(Preset::BookOrbit);
    t.reading(&["b"]);
    t.kindle("b.epub", 0);
    t.check_books();
    std::fs::rename(t.data.join("b.epub"), t.data.join("c.epub")).unwrap();
    std::fs::write(t.data.join("c.epub"), b"another edition").unwrap();
    let c = Book { id: "b".into(), path: t.data.join("c.epub"), ..t.book.clone() };
    assert_eq!(pulled(&t, &c), None);
    assert!(t.offers().is_empty());
}

#[test]
fn a_changed_login_is_checked_though_the_old_ones_round_still_runs() {
    let t = phone(Preset::BookOrbit);
    t.reading(&["b", "c"]);
    let check = || t.service.send(Job::CheckBooks { trigger: Trigger::Wake, battery: None });
    // Holds the round in its first request.
    let records = lock(&t.fake.records);
    check();
    while t.gets() == 0 {
        std::thread::yield_now();
    }
    lock(&t.config).matching = Matching::Filename;
    check();
    drop(records);
    t.service.wait_idle();
    assert_eq!(t.fake.requests(), ["GET b.epub", "GET name:b.epub", "GET name:c.epub"]);
}

#[test]
fn a_round_ends_at_an_error_and_sync_now_answers_with_it() {
    let t = phone(Preset::BookOrbit);
    t.reading(&["b", "c"]);
    let busy = SyncError::TooManyRequests { retry_after: Some(600) };
    *lock(&t.fake.error) = Some(busy.clone());
    t.check_books();
    assert_eq!(t.gets(), 1);
    *lock(&t.fake.error) = None;
    t.check_books();
    assert_eq!(t.gets(), 1, "the server asked to wait");

    // Nor does a round go on when a job in between was told to wait.
    let between = phone(Preset::BookOrbit);
    between.reading(&["b", "c"]);
    *lock(&between.fake.error) = Some(busy.clone());
    between.service.send(Job::CheckBooks { trigger: Trigger::Wake, battery: None });
    between.push("/body/p[1]");
    assert_eq!(between.gets(), 1);

    // *Sync now* tries regardless, and is answered once the books are checked.
    lock(&t.fake.records).clear();
    *lock(&t.opened) = Some(Vec::new());
    *lock(&t.fake.error) = Some(SyncError::Unauthorized);
    assert_eq!(t.sync_now(), Err(SyncError::Unauthorized), "with no book to ask about, the login is checked");
    *lock(&t.fake.error) = None;
    t.reading(&["b", "c"]);
    t.check_books();
    assert_eq!(t.gets(), 1, "a rejected login stops the rounds");
    t.kindle("c.epub", 0);
    assert_eq!(t.sync_now(), Ok(()));
    assert_eq!(t.offers().len(), 1);
}

#[test]
fn a_round_that_fails_runs_again_when_the_wait_ends() {
    let t = phone(Preset::BookOrbit);
    t.reading(&["b", "c"]);
    t.kindle("c.epub", 0);
    let offline = SyncError::Network("no route".into());
    *lock(&t.fake.error) = Some(offline.clone());
    t.check_books();
    // Resumed again meanwhile: still one round due.
    t.check_books();
    assert_eq!(t.gets(), 1);
    *lock(&t.fake.error) = None;
    t.service.end_backoff();
    t.service.wait_idle();
    t.service.wait_idle();
    assert_eq!((t.gets(), t.offers().len()), (3, 1));
    t.service.end_backoff();
    t.service.wait_idle();
    assert_eq!(t.gets(), 3, "none is due any more");
}

#[test]
fn a_wait_counts_the_time_asleep_and_a_new_network_ends_only_the_networks_own() {
    let reconnect = |t: &Phone| {
        t.service.send(Job::Reconnected);
        t.check_books();
    };
    // What the first check met, how long the phone slept, whether another
    // network came, and whether the next check goes out.
    let offline = SyncError::Network("no route".into());
    let busy = SyncError::TooManyRequests { retry_after: Some(600) };
    let cases = [
        (&offline, 0, false, false),
        (&offline, 50, false, false),
        (&offline, 61, false, true),
        (&offline, 0, true, true),
        (&busy, 590, false, false),
        (&busy, 590, true, false),
        (&busy, 601, false, true),
        (&SyncError::Status(503), 0, true, false),
    ];
    for (error, slept, joined, goes) in cases {
        let t = phone(Preset::BookOrbit);
        t.reading(&["b"]);
        *lock(&t.fake.error) = Some(error.clone());
        t.check_books();
        *lock(&t.fake.error) = None;
        *lock(&t.asleep) = Duration::from_secs(slept);
        if joined {
            reconnect(&t)
        } else {
            t.check_books()
        }
        assert_eq!(t.gets() > 1, goes, "{error:?} slept={slept} joined={joined}");
    }
}

#[test]
fn pages_read_while_sync_is_off_go_once_it_is_on() {
    type Change = fn(&mut Config);
    let changes: [(&str, Change); 2] = [("off", |c| c.on = false), ("signed out", |c| c.key.clear())];
    for (what, change) in changes {
        let t = phone(Preset::BookOrbit);
        let before = lock(&t.config).clone();
        change(&mut lock(&t.config));
        t.queue(0);
        assert!(t.state().pending.is_empty(), "{what}: a first login's backfill takes every book");
        *lock(&t.config) = before.clone();
        t.sent();

        change(&mut lock(&t.config));
        let sent = t.fake.requests().len();
        t.queue(0);
        t.flush();
        assert_eq!(t.fake.requests().len(), sent, "{what}");
        *lock(&t.config) = before;
        t.flush();
        assert!(t.fake.requests()[sent..].contains(&"PUT a.epub /body/p[5]".to_owned()), "{what}");
    }
}

/// *Sync now* still sent this page when sync went off and the app was left.
#[test]
fn a_page_the_server_has_does_not_wait_while_sync_is_off() {
    let t = phone(Preset::BookOrbit);
    t.sent();
    lock(&t.config).on = false;
    t.push("/body/p[1]");
    assert!(t.state().pending.is_empty());
    t.push("/body/p[2]");
    assert!(t.state().pending.contains_key("a"));
}

#[test]
fn a_connection_is_tested_before_sync_is_switched_on() {
    let t = phone(Preset::BookOrbit);
    lock(&t.config).on = false;
    for expected in [Err(SyncError::Unauthorized), Ok(())] {
        *lock(&t.fake.error) = expected.clone().err();
        let id = t.service.ask(Asker::Settings, Ask::Check);
        t.service.wait_idle();
        assert_eq!(t.service.answer(id), Some(expected));
    }
    assert_eq!(t.sync_now(), Err(SyncError::Off));
}

/// What a check keeps to offer stopped no send: *Sync now* reports nothing,
/// after a restart either. A send that was refused stays `stopped` across a
/// restart until the reader takes the offer, queues a new page, or switches
/// logins.
#[test]
fn an_offer_kept_over_a_restart_is_no_failure() {
    let t = phone(Preset::BookOrbit);
    // The first *Sync now* queues every book.
    *lock(&t.opened) = Some(Vec::new());
    assert_eq!(t.sync_now(), Ok(()));
    t.reading(&["b"]);
    t.kindle("b.epub", 0);
    assert_eq!(t.sync_now(), Ok(()));
    let t = restarted(t);
    assert_eq!(t.offers().len(), 1);
    assert_eq!((t.sync_now(), t.service.stopped("b")), (Ok(()), false));

    // A refused push on `a` is persisted in `stopped` and restored on restart,
    // unlike `b`'s check-only offer.
    t.kindle("a.epub", 0);
    t.queue(0);
    t.flush();
    assert!(t.service.stopped("a") && t.state().stopped.contains("a"));
    let t = restarted(t);
    assert!(t.service.stopped("a"), "restored after restart");
    assert!(!t.service.stopped("b"), "check-only offer stays unstopped");

    // Choosing "Stay here" (`taken: false`) keeps `stopped` even across another
    // restart so the reader re-sends on close; "Go there" (`taken: true`) clears it.
    let seen = Seen::of(&t.state().refused["a"]);
    t.service.send(Job::Settled { book: "a".into(), seen: seen.clone(), taken: false });
    t.service.wait_idle();
    let t = restarted(t);
    assert!(t.service.stopped("a"), "stay here keeps stopped across restart");
    t.service.send(Job::Settled { book: "a".into(), seen, taken: true });
    t.service.wait_idle();
    assert!(!t.service.stopped("a") && !t.state().stopped.contains("a"));
    let t = restarted(t);
    assert!(!t.service.stopped("a"), "taken clears stopped persistently");

    // Switching logins clears `Shared::stopped` as well as persisted `stopped`.
    t.kindle("a.epub", 0);
    t.queue(0);
    t.flush();
    assert!(t.service.stopped("a"));
    lock(&t.config).username = "other".into();
    t.flush();
    assert!(!t.service.stopped("a") && t.state().stopped.is_empty());
}
