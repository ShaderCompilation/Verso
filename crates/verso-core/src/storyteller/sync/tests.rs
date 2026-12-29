//! Tests for Storyteller v2 bidirectional position sync: Readium ↔ crengine
//! locator conversion, last-update-wins conflict resolution, offline pending
//! queue with backoff and reconnect, and 401 pausing auto-sync.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;
use crate::device::Waker;
use crate::document::{CreEngine, Document, Layout, typography::Typography};
use crate::net::test_server::{Reply, Server};
use crate::network::{Hold, Link, Network};
use crate::page_layout::PageLayout;
use crate::storyteller::Edition;

const UUID: &str = "0b9f2a51-6c1e-4b7e-9d0a-3f1c2e4d5a6b";
const SERVER_ID: &str = "server-7";

fn source() -> StorytellerSource {
    StorytellerSource { server_id: SERVER_ID.into(), book_uuid: UUID.into(), edition: Edition::Readaloud }
}

fn pos(href: &str, id: Option<&str>, total_progression: Option<f64>, timestamp: u64) -> StorytellerPosition {
    StorytellerPosition {
        locator: ReadiumLocator {
            href: href.into(),
            media_type: "application/xhtml+xml".into(),
            title: None,
            locations: Some(ReadiumLocations {
                fragments: id.map(|s| vec![s.into()]),
                css_selector: id.and_then(css_id_selector),
                total_progression,
                progression: None,
                position: None,
            }),
        },
        timestamp,
    }
}

struct ToggleNetwork {
    online: AtomicBool,
}

impl ToggleNetwork {
    fn new(online: bool) -> Arc<Self> {
        Arc::new(Self { online: AtomicBool::new(online) })
    }
    fn set(&self, online: bool) {
        self.online.store(online, Ordering::SeqCst);
    }
}

impl Network for ToggleNetwork {
    fn link(&self) -> anyhow::Result<Link> {
        Ok(if self.online.load(Ordering::SeqCst) { Link::Connected } else { Link::Off })
    }
    fn auto_hold(&self, _: &'static str) -> Option<Hold> {
        None
    }
}

#[test]
fn css_selector_and_locator_helpers() {
    assert_eq!(extract_css_id("#s1").as_deref(), Some("s1"));
    assert_eq!(extract_css_id("p#s1").as_deref(), Some("s1"));
    assert_eq!(extract_css_id("body > section#ch1 > p#para-42.active").as_deref(), Some("para-42"));
    assert_eq!(extract_css_id(r##"p#para1 > a[href="#note"]"##).as_deref(), Some("para1"));
    assert_eq!(extract_css_id(r"#sec\.1").as_deref(), Some("sec.1"));
    assert_eq!(extract_css_id(r"p#p\:2.lead").as_deref(), Some("p:2"));
    assert_eq!(extract_css_id(r"#\31 23").as_deref(), Some("123"));
    assert_eq!(extract_css_id("a[href='#top']"), None);
    assert_eq!(extract_css_id("body > p:nth-child(2)"), None);
    assert_eq!(extract_css_id("#"), None);

    // Outgoing CSS.escape() ID selector formatting and round-trip with extract_css_id.
    assert_eq!(css_id_selector(""), None);
    for (id, expected) in [
        ("s1", "#s1"),
        ("para-42", "#para-42"),
        ("_priv", "#_priv"),
        ("--custom", "#--custom"),
        ("0", r"#\30 "),
        ("123", r"#\31 23"),
        ("1a", r"#\31 a"),
        ("-0", r"#-\30 "),
        ("-123", r"#-\31 23"),
        ("-", r"#\-"),
        ("-a", "#-a"),
        ("-.", r"#-\."),
        ("ch1.p2", r"#ch1\.p2"),
        ("p:1", r"#p\:1"),
        ("a b", r"#a\ b"),
        ("1 a", r"#\31 \ a"),
        ("a#b", r"#a\#b"),
        (r"a\b", r"#a\\b"),
        (r#"a/b[0]"c'd"#, r##"#a\/b\[0\]\"c\'d"##),
        ("a\x010", r"#a\1 0"),
        ("a\tb\nc\rd\x1fe\x7ff", r"#a\9 b\a c\d d\1f e\7f f"),
        ("café1", "#café1"),
        ("第1章", "#第1章"),
    ] {
        let sel = css_id_selector(id).unwrap();
        assert_eq!(sel, expected, "css_id_selector({id:?})");
        assert_eq!(extract_css_id(&sel).as_deref(), Some(id), "round-trip({id:?}) via {sel}");
        let loc = ReadiumLocator {
            href: "ch1.xhtml".into(),
            media_type: "application/xhtml+xml".into(),
            title: None,
            locations: Some(ReadiumLocations { css_selector: Some(sel), ..Default::default() }),
        };
        assert_eq!(loc.element_id().as_deref(), Some(id), "locator.element_id({id:?})");
    }
    // CSSOM replaces NUL with U+FFFD.
    assert_eq!(css_id_selector("a\0b").as_deref(), Some("#a\u{FFFD}b"));
    assert_eq!(extract_css_id("#a\u{FFFD}b").as_deref(), Some("a\u{FFFD}b"));

    // Media fragments (t=..., char=...) are not element IDs.
    let audio = ReadiumLocator {
        href: "audio/track1.mp3".into(),
        media_type: "audio/mpeg".into(),
        title: None,
        locations: Some(ReadiumLocations {
            fragments: Some(vec!["t=12.5".into()]),
            total_progression: Some(0.25),
            ..Default::default()
        }),
    };
    assert_eq!(audio.element_id(), None);
    assert_eq!(audio.total_progression(), Some(0.25));

    // SpineMap matches exact, leading slash, percent-encoded, and OPF-relative suffix.
    let spine = SpineMap::new(vec!["OEBPS/Text/ch1.xhtml".into(), "OEBPS/Text/ch%202.xhtml".into()]);
    assert_eq!(spine.spine_for_href("OEBPS/Text/ch1.xhtml"), Some(0));
    assert_eq!(spine.spine_for_href("/OEBPS/Text/ch1.xhtml#s1"), Some(0));
    assert_eq!(spine.spine_for_href("Text/ch1.xhtml"), Some(0));
    assert_eq!(spine.spine_for_href("ch1.xhtml"), Some(0));
    assert_eq!(spine.spine_for_href("OEBPS/Text/ch%202.xhtml"), Some(1));
    assert_eq!(spine.spine_for_href("OEBPS/Text/ch 2.xhtml"), Some(1));
    assert_eq!(spine.spine_for_href("missing.xhtml"), None);

    // Untrusted payload bounds and NaN sanitization.
    let mut bad = ReadiumLocator {
        href: "a".repeat(MAX_HREF_BYTES + 1),
        media_type: "application/xhtml+xml".into(),
        ..Default::default()
    };
    assert!(!bad.sanitize());
    let prefix = "a".repeat(MAX_TITLE_BYTES - 1);
    let mut locator = ReadiumLocator::default();
    locator.set_title(&format!("{prefix}é"));
    assert_eq!(locator.title.as_deref(), Some(prefix.as_str()));
    locator.set_title("");
    assert!(locator.title.is_none());
    let mut nan = ReadiumLocator {
        href: "ch1.xhtml".into(),
        media_type: "application/xhtml+xml".into(),
        locations: Some(ReadiumLocations { total_progression: Some(f64::NAN), ..Default::default() }),
        ..Default::default()
    };
    assert!(nan.sanitize());
    assert_eq!(nan.total_progression(), None);
}

/// Called from `document::tests::opens_draws_and_relays_out_a_book` so only one
/// `CreEngine` instance runs in the test binary.
pub(crate) fn crengine_locator_round_trips(engine: &CreEngine, layout: &Layout) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("spoken.epub");
    let _timeline = crate::audio::smil::tests::fixture(&path);
    let spine = SpineMap::from_epub(&path).unwrap();
    assert!(spine.href_for_spine(0).is_some());
    assert!(spine.href_for_spine(1).is_some());

    let pages = PageLayout::default();
    let mut doc = engine.open(&path, layout, Some((&Typography::default(), &pages))).unwrap();

    // 1. Round-trip by href + element ID (cssSelector + fragments).
    let target = doc.resolve_id(1, "s1").unwrap();
    let locator = to_readium_locator(&mut doc, &spine, &target.range.start, 0.55, Some("Chapter 2".into()));
    assert_eq!(locator.href, spine.href_for_spine(1).unwrap());
    assert_eq!(locator.element_id().as_deref(), Some("s1"));
    assert_eq!(locator.locations.as_ref().and_then(|l| l.css_selector.as_deref()), Some("#s1"));
    assert_eq!(locator.total_progression(), Some(0.55));

    let resolved = resolve_readium_locator(&mut doc, &spine, &locator).unwrap();
    assert_eq!(resolved, ResolvedLocator::Element { position: target.range.start, page: target.first_page });

    // 2. Fallback to totalProgression when element ID is missing from DOM.
    let missing_id = pos(spine.href_for_spine(1).unwrap(), Some("does-not-exist"), Some(0.75), 1000);
    let fallback = resolve_readium_locator(&mut doc, &spine, &missing_id.locator).unwrap();
    let (expected_page, expected_progress) = page_by_progress(0.75, doc.page_count());
    assert_eq!(fallback, ResolvedLocator::TotalProgression { page: expected_page, progress: expected_progress });

    // 3. Fallback to totalProgression when href is unknown.
    let unknown_href = pos("unknown/chapter.xhtml", Some("s1"), Some(0.5), 1000);
    let fallback2 = resolve_readium_locator(&mut doc, &spine, &unknown_href.locator).unwrap();
    let (expected_page, expected_progress) = page_by_progress(0.5, doc.page_count());
    assert_eq!(fallback2, ResolvedLocator::TotalProgression { page: expected_page, progress: expected_progress });

    // 4. Href-only fallback (no element ID, no totalProgression) resolves to start of spine item.
    let href_only = ReadiumLocator {
        href: spine.href_for_spine(1).unwrap().into(),
        media_type: "application/xhtml+xml".into(),
        title: None,
        locations: None,
    };
    let chapter_start = doc.resolve_id(1, "").unwrap();
    assert_eq!(
        resolve_readium_locator(&mut doc, &spine, &href_only),
        Some(ResolvedLocator::Element { position: chapter_start.range.start, page: chapter_start.first_page })
    );
}

#[test]
fn last_update_wins_conflict_resolution_and_http_protocol() {
    assert_eq!(resolve_conflict(2000, 1000), Resolution::PushLocal);
    assert_eq!(resolve_conflict(1000, 2000), Resolution::TakeRemote);
    assert_eq!(resolve_conflict(1500, 1500), Resolution::Equal);

    // Mock server holding a single position with Storyteller v2 semantics:
    // GET -> 404 when empty, 200 JSON when present;
    // POST -> 204 when saved (newer or empty), 409 when server's timestamp is later or equal-differing.
    let stored: Arc<Mutex<Option<StorytellerPosition>>> = Arc::new(Mutex::new(None));
    let stored_srv = stored.clone();
    let server = Server::answering(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("GET", p) if p == format!("/api/v2/books/{UUID}/positions") => match stored_srv.lock_unpoisoned().as_ref() {
            Some(pos) => Reply::Ok(serde_json::to_vec(pos).unwrap()),
            None => Reply::Status(404),
        },
        ("POST", p) if p == format!("/api/v2/books/{UUID}/positions") => {
            let incoming: StorytellerPosition = serde_json::from_str(&r.body).unwrap();
            let mut slot = stored_srv.lock_unpoisoned();
            if let Some(existing) = slot.as_ref()
                && (existing.timestamp > incoming.timestamp
                    || (existing.timestamp == incoming.timestamp && existing.locator != incoming.locator))
            {
                return Reply::Status(409);
            }
            *slot = Some(incoming);
            Reply::Status(204)
        }
        _ => Reply::Status(404),
    });

    let login = Login { address: server.base.clone(), token: "tok".into() };
    let client = Client::new(&login);
    // 404 -> None
    assert_eq!(client.get_position(UUID), Ok(None));

    // POST -> 204 Saved
    let p1 = pos("ch1.xhtml", Some("s1"), Some(0.1), 1000);
    assert_eq!(client.post_position(UUID, &p1), Ok(PushOutcome::Saved));
    assert_eq!(client.get_position(UUID), Ok(Some(p1.clone())));

    // Older POST -> 409 Conflict
    let older = pos("ch1.xhtml", Some("s0"), Some(0.05), 900);
    assert_eq!(client.post_position(UUID, &older), Ok(PushOutcome::Conflict));

    // End-to-end worker test: server has newer position (3000), worker pushes older (2000) -> GET -> Offer!
    *stored.lock_unpoisoned() = Some(pos("ch2.xhtml", Some("s9"), Some(0.6), 3000));
    let dir = tempfile::tempdir().unwrap();
    let net = ToggleNetwork::new(true);
    let creds = SyncCredentials { login, server_id: SERVER_ID.into(), enabled: true };
    let service = SyncService::with_hooks(
        SyncState::path(dir.path()),
        net,
        Waker::new(|| {}),
        Box::new(move || Some(creds.clone())),
        Box::new(Instant::now),
        Box::new(|| Duration::ZERO),
        vec![Duration::from_secs(60)],
    );

    // Push older -> worker finds 3000 and emits Offer.
    service.send(SyncJob::Push {
        book_id: "book-1".into(),
        source: source(),
        position: pos("ch1.xhtml", Some("s2"), Some(0.2), 2000),
    });
    service.drain();
    let events = service.take_events();
    assert_eq!(
        events,
        vec![SyncEvent::Offer {
            book_id: "book-1".into(),
            book_uuid: UUID.into(),
            generation: None,
            position: Box::new(pos("ch2.xhtml", Some("s9"), Some(0.6), 3000)),
        }]
    );
    assert_eq!(service.status().pending_count, 0);

    // Equal timestamp pull -> no offer, for a book with none waiting.
    service.send(SyncJob::Pull {
        book_id: "book-2".into(),
        source: source(),
        local_timestamp_ms: Some(3000),
        generation: 1,
    });
    service.drain();
    assert!(service.take_events().is_empty());

    // Local newer pull -> no offer.
    service.send(SyncJob::Pull {
        book_id: "book-3".into(),
        source: source(),
        local_timestamp_ms: Some(4000),
        generation: 2,
    });
    service.drain();
    assert!(service.take_events().is_empty());

    service.quit();
}

#[test]
fn moves_before_the_first_snapshot_and_during_a_stalled_push_advance_the_saved_clock() {
    let dir = tempfile::tempdir().unwrap();
    let path = SyncState::path(dir.path());
    let mut saved = SyncState::default();
    saved.record_seen("book".into(), 4000);
    saved.save(&path, false);
    // Hold the receiver until after the bridge has opened, moved, and closed.
    let (tx, rx) = mpsc::channel();
    let service = SyncService { tx: Mutex::new(Some(tx)), handle: Mutex::default(), shared: Arc::default() };
    let reopen = || service.high_water("book");
    let push = |timestamp| {
        assert!(service.send(SyncJob::Push {
            book_id: "book".into(),
            source: source(),
            position: pos("ch.xhtml", None, None, timestamp),
        }))
    };
    let first = service.moved_at("book", reopen(), 1);
    push(first);
    let hooks = Hooks {
        credentials: Box::new(|| None),
        network: ToggleNetwork::new(false),
        is_frozen: Box::new(|| true),
        clock: Box::new(Instant::now),
        asleep: Box::new(|| Duration::ZERO),
        backoff: DEFAULT_BACKOFF.to_vec(),
        waker: Waker::new(|| {}),
    };
    let mut worker = Worker::new(path, hooks, service.shared.clone(), rx);
    let Message::Job(job) = worker.rx.recv().unwrap() else { panic!() };
    let SyncJob::Push { book_id, source, position } = *job else { panic!() };
    worker.queue_push(book_id, source, position);
    assert_eq!(worker.state.pending["book"].position.timestamp, 4001);
    // Delay publication as an in-flight POST would, then close and reopen again.
    let second = service.moved_at("book", reopen(), 1);
    assert_eq!(second, 4002);
    push(second);
    assert_eq!(reopen(), 4002);
    worker.publish();
    assert_eq!(reopen(), 4002);
    service.send(SyncJob::Settled { book_id: "book".into(), timestamp_ms: 5000, taken: false });
    assert_eq!(reopen(), 5000);
    assert_eq!(service.moved_at("book", second, 1), 5001);
}

#[test]
fn offline_pending_queue_persists_backs_off_and_flushes_on_reconnect() {
    let posts = Arc::new(AtomicUsize::new(0));
    let last_body: Arc<Mutex<Option<StorytellerPosition>>> = Arc::new(Mutex::new(None));
    let posts_srv = posts.clone();
    let last_srv = last_body.clone();
    let server = Server::answering(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", p) if p == format!("/api/v2/books/{UUID}/positions") => {
            posts_srv.fetch_add(1, Ordering::SeqCst);
            *last_srv.lock_unpoisoned() = Some(serde_json::from_str(&r.body).unwrap());
            Reply::Status(204)
        }
        _ => Reply::Status(404),
    });

    let dir = tempfile::tempdir().unwrap();
    let state_path = SyncState::path(dir.path());
    let net = ToggleNetwork::new(false);
    let login = Login { address: server.base.clone(), token: "tok".into() };
    let creds = SyncCredentials { login: login.clone(), server_id: SERVER_ID.into(), enabled: true };
    let creds_for_first = creds.clone();
    let wakes = Arc::new(AtomicUsize::new(0));
    let wakes_first = wakes.clone();
    let service = SyncService::with_hooks(
        state_path.clone(),
        net.clone(),
        Waker::new(move || {
            wakes_first.fetch_add(1, Ordering::SeqCst);
        }),
        Box::new(move || Some(creds_for_first.clone())),
        Box::new(Instant::now),
        Box::new(|| Duration::ZERO),
        vec![Duration::from_secs(60)],
    );

    // Two pushes while offline: coalesced to the newer timestamp, persisted, and wakes UI.
    service.send(SyncJob::Push {
        book_id: "book-1".into(),
        source: source(),
        position: pos("ch1.xhtml", Some("s1"), Some(0.1), 1000),
    });
    service.send(SyncJob::Push {
        book_id: "book-1".into(),
        source: source(),
        position: pos("ch1.xhtml", Some("s4"), Some(0.4), 2000),
    });
    service.drain();
    assert_eq!(posts.load(Ordering::SeqCst), 0);
    assert_eq!(service.status().pending_count, 1);
    assert!(matches!(service.status().last_error, Some(PositionSyncError::Network(_))));
    assert!(wakes.load(Ordering::SeqCst) > 0, "status change must wake bridge");
    service.quit();

    // Restart worker from disk: pending queue survives restart, then flushes on Reconnected.
    net.set(true);
    let wakes2 = Arc::new(AtomicUsize::new(0));
    let wakes_second = wakes2.clone();
    let service2 = SyncService::with_hooks(
        state_path,
        net,
        Waker::new(move || {
            wakes_second.fetch_add(1, Ordering::SeqCst);
        }),
        Box::new(move || Some(creds.clone())),
        Box::new(Instant::now),
        Box::new(|| Duration::ZERO),
        vec![Duration::from_secs(60)],
    );
    service2.drain();
    assert_eq!(service2.high_water("book-1"), 2000);
    let before_reconnect = wakes2.load(Ordering::SeqCst);
    assert_eq!(service2.status().pending_count, 1);
    service2.send(SyncJob::Reconnected);
    service2.drain();
    assert_eq!(posts.load(Ordering::SeqCst), 1);
    assert_eq!(service2.status().pending_count, 0);
    assert_eq!(last_body.lock_unpoisoned().as_ref().map(|p| p.timestamp), Some(2000));
    assert!(wakes2.load(Ordering::SeqCst) > before_reconnect, "flush status clear must wake bridge");
    service2.send(SyncJob::Settled { book_id: "book-1".into(), timestamp_ms: 3000, taken: false });
    service2.drain();
    assert_eq!(service2.high_water("book-1"), 3000);
    let before_push = wakes2.load(Ordering::SeqCst);
    service2.send(SyncJob::Push {
        book_id: "book-1".into(),
        source: source(),
        position: pos("ch2.xhtml", None, Some(0.6), 4000),
    });
    service2.drain();
    assert_eq!(service2.high_water("book-1"), 4000);
    assert_eq!(wakes2.load(Ordering::SeqCst), before_push);
    service2.quit();
}

#[test]
fn a_push_waits_until_a_record_from_another_device_is_answered() {
    // Like Storyteller's: a later timestamp wins, whatever it goes over.
    #[derive(Default)]
    struct Remote {
        stored: Option<StorytellerPosition>,
        asked: usize,
        lose_answer: bool,
    }
    let remote: Arc<Mutex<Remote>> = Arc::default();
    let served = remote.clone();
    let server = Server::answering(move |r| {
        let mut remote = served.lock_unpoisoned();
        if r.method == "GET" {
            remote.asked += 1;
            return remote.stored.as_ref().map_or(Reply::Status(404), |p| Reply::Ok(serde_json::to_vec(p).unwrap()));
        }
        let incoming: StorytellerPosition = serde_json::from_str(&r.body).unwrap();
        if remote.stored.as_ref().is_some_and(|p| p.timestamp >= incoming.timestamp) {
            return Reply::Status(409);
        }
        remote.stored = Some(incoming);
        if std::mem::take(&mut remote.lose_answer) { Reply::Cut(b"  ".into(), 1) } else { Reply::Status(204) }
    });
    let dir = tempfile::tempdir().unwrap();
    let net = ToggleNetwork::new(true);
    let creds = SyncCredentials {
        login: Login { address: server.base.clone(), token: "tok".into() },
        server_id: SERVER_ID.into(),
        enabled: true,
    };
    let service = SyncService::with_hooks(
        SyncState::path(dir.path()),
        net.clone(),
        Waker::new(|| {}),
        Box::new(move || Some(creds.clone())),
        Box::new(Instant::now),
        Box::new(|| Duration::ZERO),
        vec![Duration::from_secs(60)],
    );
    let send = |job| {
        service.send(job);
        service.drain();
        let offered = |e| match e {
            SyncEvent::Offer { position, .. } => Some(position.timestamp),
            _ => None,
        };
        service.take_events().into_iter().filter_map(offered).collect::<Vec<_>>()
    };
    let here = |timestamp| SyncJob::Push {
        book_id: "book".into(),
        source: source(),
        position: pos("ch1.xhtml", None, Some(0.1), timestamp),
    };
    let elsewhere = |timestamp| {
        remote.lock_unpoisoned().stored = Some(pos("ch2.xhtml", None, Some(0.6), timestamp));
    };
    let settled = |timestamp_ms, taken| SyncJob::Settled { book_id: "book".into(), timestamp_ms, taken };
    let pull = |local| SyncJob::Pull {
        book_id: "book".into(),
        source: source(),
        local_timestamp_ms: Some(local),
        generation: 1,
    };
    let stored = || remote.lock_unpoisoned().stored.as_ref().unwrap().timestamp;

    // Read on without a network while another device saved an earlier moment.
    assert!(send(here(1000)).is_empty());
    assert_eq!(stored(), 1000);
    net.set(false);
    assert!(send(here(3000)).is_empty());
    elsewhere(2000);
    net.set(true);
    assert_eq!(send(SyncJob::Reconnected), [2000]);
    assert_eq!((stored(), service.status().pending_count), (2000, 1), "asked, and kept here");

    // No answer yet: later pushes wait without asking the server, a reopened book asks again.
    let asked = remote.lock_unpoisoned().asked;
    assert!(send(here(3500)).is_empty());
    assert_eq!((stored(), remote.lock_unpoisoned().asked), (2000, asked));
    assert_eq!(send(pull(3500)), [2000]);
    assert_eq!(send(SyncJob::SyncNow { request_id: 1, open: None }), [2000]);

    // Declined: the kept place goes out, and the record isn't asked about again.
    assert!(send(settled(2000, false)).is_empty());
    assert_eq!((stored(), service.status().pending_count), (3500, 0));
    assert!(send(pull(3500)).is_empty());

    // Taken: the kept place must not follow.
    elsewhere(4000);
    assert_eq!(send(here(5000)), [4000]);
    assert!(send(settled(4000, true)).is_empty());
    assert!(send(SyncJob::Flush).is_empty());
    assert_eq!((stored(), service.status().pending_count), (4000, 0));

    // Its own push isn't another device's when only the answer was lost.
    remote.lock_unpoisoned().lose_answer = true;
    assert!(send(here(6000)).is_empty());
    assert_eq!((stored(), service.status().pending_count), (6000, 1));
    assert!(send(here(7000)).is_empty());
    assert!(send(SyncJob::Reconnected).is_empty());
    assert_eq!((stored(), service.status().pending_count), (7000, 0));

    // Opening the book again isn't an answer, though it counts as read later.
    elsewhere(7200);
    assert_eq!(send(pull(7100)), [7200]);
    assert_eq!(send(pull(7300)), [7200]);
    assert!(send(here(7400)).is_empty());
    assert_eq!(stored(), 7200);
    assert!(send(settled(7200, false)).is_empty());
    assert_eq!(stored(), 7400);

    // An older record is known once the open book was compared with it.
    elsewhere(7500);
    assert!(send(pull(8000)).is_empty());
    assert!(send(here(9000)).is_empty());
    assert_eq!(stored(), 9000);
    service.quit();
}

#[test]
fn unauthorized_401_pauses_auto_sync_until_credentials_change() {
    let requests = Arc::new(AtomicUsize::new(0));
    let req_srv = requests.clone();
    let server = Server::answering(move |r| {
        req_srv.fetch_add(1, Ordering::SeqCst);
        if r.authorization == "Bearer fresh-token" {
            match r.method.as_str() {
                "POST" => Reply::Status(204),
                "GET" => Reply::Status(404),
                _ => Reply::Status(404),
            }
        } else {
            Reply::Status(401)
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let net = ToggleNetwork::new(true);
    let creds = Arc::new(Mutex::new(Some(SyncCredentials {
        login: Login { address: server.base.clone(), token: "expired-token".into() },
        server_id: SERVER_ID.into(),
        enabled: true,
    })));
    let creds_hook = creds.clone();
    let service = SyncService::with_hooks(
        SyncState::path(dir.path()),
        net,
        Waker::new(|| {}),
        Box::new(move || creds_hook.lock_unpoisoned().clone()),
        Box::new(Instant::now),
        Box::new(|| Duration::ZERO),
        vec![Duration::from_secs(60)],
    );

    // First push hits 401 -> pauses auto-sync, keeps pending queued, emits AuthPaused.
    service.send(SyncJob::Push {
        book_id: "book-1".into(),
        source: source(),
        position: pos("ch1.xhtml", Some("s1"), Some(0.2), 1000),
    });
    service.drain();
    assert_eq!(requests.load(Ordering::SeqCst), 1);
    assert!(service.status().auth_paused);
    assert_eq!(service.status().pending_count, 1);
    assert_eq!(service.take_events(), vec![SyncEvent::AuthPaused]);

    // Subsequent automatic triggers make ZERO HTTP requests while still coalescing local pushes.
    service.send(SyncJob::Push {
        book_id: "book-1".into(),
        source: source(),
        position: pos("ch1.xhtml", Some("s2"), Some(0.3), 2000),
    });
    service.send(SyncJob::Pull {
        book_id: "book-1".into(),
        source: source(),
        local_timestamp_ms: Some(2000),
        generation: 1,
    });
    service.send(SyncJob::Flush);
    service.send(SyncJob::Reconnected);
    service.drain();
    assert_eq!(requests.load(Ordering::SeqCst), 1, "401 must pause all automatic sync traffic");
    assert_eq!(service.status().pending_count, 1);

    // Changing token + CredentialsChanged lifts the pause and flushes the queued push.
    creds.lock_unpoisoned().as_mut().unwrap().login.token = "fresh-token".into();
    service.send(SyncJob::CredentialsChanged);
    service.drain();
    assert_eq!(requests.load(Ordering::SeqCst), 3, "one GET before the POST");
    assert!(!service.status().auth_paused);
    assert_eq!(service.status().pending_count, 0);

    service.quit();
}

#[test]
fn rejected_books_drop_and_unreadable_books_stay_queued_without_blocking_later_books() {
    let server = Server::answering(move |r| {
        let id = r.path.split('/').nth(4).unwrap();
        match (&id[..1], r.method.as_str()) {
            ("1", _) => Reply::Status(422),
            ("2", _) => Reply::Status(413),
            ("3" | "4", "POST") => Reply::Status(409),
            ("3", "GET") => Reply::Ok(b"invalid".to_vec()),
            ("4", "GET") | ("5", "POST") => Reply::Ok(vec![b' '; MAX_POSITION_BYTES as usize + 1]),
            ("6", "POST") => Reply::Status(204),
            ("5" | "6", "GET") => Reply::Status(404),
            _ => Reply::Status(500),
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let net = ToggleNetwork::new(false);
    let login = Login { address: server.base.clone(), token: "tok".into() };
    let creds = SyncCredentials { login, server_id: SERVER_ID.into(), enabled: true };
    let service = SyncService::with_hooks(
        SyncState::path(dir.path()),
        net.clone(),
        Waker::new(|| {}),
        Box::new(move || Some(creds.clone())),
        Box::new(Instant::now),
        Box::new(|| Duration::ZERO),
        vec![Duration::from_secs(60)],
    );

    for id in 1..=6 {
        service.send(SyncJob::Push {
            book_id: id.to_string(),
            source: StorytellerSource { book_uuid: format!("{id}1111111-1111-1111-1111-111111111111"), ..source() },
            position: pos("ch1.xhtml", None, Some(0.1), 1000),
        });
    }
    service.drain();
    assert_eq!(service.status().pending_count, 6);

    net.set(true);
    service.send(SyncJob::SyncNow { request_id: 1, open: None });
    service.drain();
    let state = SyncState::load(&SyncState::path(dir.path()));
    assert_eq!(state.pending.keys().map(String::as_str).collect::<Vec<_>>(), ["3", "4", "5"]);
    assert_eq!(state.pushed["6"], 1000);
    assert_eq!(service.take_events(), [SyncEvent::SyncNowDone { request_id: 1, result: Ok(()) }]);

    // Only unreadable books remain. Report the last error without scheduling a retry.
    service.send(SyncJob::SyncNow { request_id: 2, open: None });
    service.drain();
    assert_eq!(
        service.take_events(),
        [SyncEvent::SyncNowDone { request_id: 2, result: Err(PositionSyncError::TooLarge) }]
    );
    service.send(SyncJob::Push {
        book_id: "6".into(),
        source: StorytellerSource { book_uuid: "61111111-1111-1111-1111-111111111111".into(), ..source() },
        position: pos("ch2.xhtml", None, Some(0.2), 2000),
    });
    service.drain();
    assert_eq!(SyncState::load(&SyncState::path(dir.path())).pushed["6"], 2000);
    service.quit();
}

#[test]
fn get_position_rejects_cross_origin_redirect_oversized_body_and_future_timestamp() {
    let server = Server::answering(move |r| match r.path.as_str() {
        p if p == format!("/api/v2/books/{UUID}/positions") && r.authorization == "Bearer redirect" => {
            Reply::Redirect("https://evil.example/positions".into())
        }
        p if p == format!("/api/v2/books/{UUID}/positions") && r.authorization == "Bearer huge" => {
            Reply::Ok(vec![b' '; (MAX_POSITION_BYTES as usize) + 128])
        }
        p if p == format!("/api/v2/books/{UUID}/positions") && r.authorization == "Bearer future" => {
            let bad = pos("ch1.xhtml", Some("s1"), Some(0.5), MAX_TIMESTAMP_MS + 1);
            Reply::Ok(serde_json::to_vec(&bad).unwrap())
        }
        _ => Reply::Status(404),
    });

    let redirect_client = Client::new(&Login { address: server.base.clone(), token: "redirect".into() });
    assert_eq!(redirect_client.get_position(UUID), Err(PositionSyncError::Elsewhere));

    let huge_client = Client::new(&Login { address: server.base.clone(), token: "huge".into() });
    assert_eq!(huge_client.get_position(UUID), Err(PositionSyncError::TooLarge));

    let future_client = Client::new(&Login { address: server.base.clone(), token: "future".into() });
    assert_eq!(future_client.get_position(UUID), Err(PositionSyncError::Malformed));
}

#[test]
fn sync_now_skips_double_get_on_a_conflict_and_persists_settled_and_sign_out() {
    let gets = Arc::new(AtomicUsize::new(0));
    let gets_srv = gets.clone();
    let remote = pos("ch2.xhtml", Some("s9"), Some(0.6), 5_000);
    let remote_srv = remote.clone();
    let server = Server::answering(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", p) if p == format!("/api/v2/books/{UUID}/positions") => Reply::Status(409),
        ("GET", p) if p == format!("/api/v2/books/{UUID}/positions") => {
            gets_srv.fetch_add(1, Ordering::SeqCst);
            Reply::Ok(serde_json::to_vec(&remote_srv).unwrap())
        }
        _ => Reply::Status(404),
    });

    let dir = tempfile::tempdir().unwrap();
    let state_path = SyncState::path(dir.path());
    let net = ToggleNetwork::new(true);
    let login = Login { address: server.base.clone(), token: "tok".into() };
    let creds = SyncCredentials { login, server_id: SERVER_ID.into(), enabled: true };
    let creds_first = creds.clone();
    let service = SyncService::with_hooks(
        state_path.clone(),
        net.clone(),
        Waker::new(|| {}),
        Box::new(move || Some(creds_first.clone())),
        Box::new(Instant::now),
        Box::new(|| Duration::ZERO),
        vec![Duration::from_secs(60)],
    );

    // SyncNow with an open book whose push finds a newer record must GET only once (not twice).
    service.send(SyncJob::SyncNow {
        request_id: 7,
        open: Some(OpenBookSync {
            book_id: "book-1".into(),
            source: source(),
            generation: 42,
            local: Some(pos("ch1.xhtml", Some("s1"), Some(0.1), 1_000)),
        }),
    });
    service.drain();
    assert_eq!(gets.load(Ordering::SeqCst), 1, "a push held back must not trigger a second GET in SyncNow");
    let events = service.take_events();
    assert!(events.contains(&SyncEvent::Offer {
        book_id: "book-1".into(),
        book_uuid: UUID.into(),
        generation: Some(42),
        position: Box::new(remote.clone()),
    }));
    assert!(events.contains(&SyncEvent::SyncNowDone { request_id: 7, result: Ok(()) }));

    service.send(SyncJob::Settled { book_id: "book-1".into(), timestamp_ms: 4_000, taken: true });
    service.drain();
    assert_eq!(service.offers()[0].position, remote);

    // Settling the offer persists `seen` across restart so pulling the same remote doesn't re-offer it.
    service.send(SyncJob::Settled { book_id: "book-1".into(), timestamp_ms: 5_000, taken: false });
    service.drain();
    service.quit();

    let creds_second = creds.clone();
    let service2 = SyncService::with_hooks(
        state_path.clone(),
        net.clone(),
        Waker::new(|| {}),
        Box::new(move || Some(creds_second.clone())),
        Box::new(Instant::now),
        Box::new(|| Duration::ZERO),
        vec![Duration::from_secs(60)],
    );
    service2.send(SyncJob::Pull {
        book_id: "book-1".into(),
        source: source(),
        local_timestamp_ms: Some(1_000),
        generation: 43,
    });
    service2.drain();
    assert!(service2.take_events().is_empty(), "settled timestamp must survive restart");

    // SignOut clears persisted state across restart.
    service2.send(SyncJob::SignOut);
    service2.drain();
    assert_eq!(service2.high_water("book-1"), 0);
    service2.quit();

    let reloaded = SyncState::load(&state_path);
    assert!(reloaded.seen.is_empty());
    assert!(reloaded.offers.is_empty());
    assert!(reloaded.pending.is_empty());
    assert!(reloaded.server_key.is_empty());
}

#[test]
fn reconnect_preserves_server_backoff_and_retry_after_respects_the_current_step() {
    use PositionSyncError::*;
    let dir = tempfile::tempdir().unwrap();
    let now = Instant::now();
    let hooks = Hooks {
        credentials: Box::new(|| None),
        network: ToggleNetwork::new(false),
        is_frozen: Box::new(|| true),
        clock: Box::new(move || now),
        asleep: Box::new(|| Duration::ZERO),
        backoff: DEFAULT_BACKOFF.to_vec(),
        waker: Waker::new(|| {}),
    };
    let mut worker = Worker::new(SyncState::path(dir.path()), hooks, Arc::default(), mpsc::channel().1);
    worker.queue_push("book".into(), source(), pos("ch.xhtml", None, None, 1000));
    for (error, delay) in [
        (TooManyRequests { retry_after: Some(0) }, DEFAULT_BACKOFF[0]),
        (TooManyRequests { retry_after: Some(0) }, DEFAULT_BACKOFF[1]),
        (TooManyRequests { retry_after: None }, DEFAULT_BACKOFF[2]),
        (TooManyRequests { retry_after: Some(u64::MAX) }, MAX_RETRY_AFTER),
        (Status(503), DEFAULT_BACKOFF[2]),
        (Forbidden, DEFAULT_BACKOFF[2]),
        (NotSecure, DEFAULT_BACKOFF[2]),
        (Elsewhere, DEFAULT_BACKOFF[2]),
        (Status(405), DEFAULT_BACKOFF[2]),
    ] {
        worker.record_error(&error, false);
        worker.handle(SyncJob::Reconnected);
        assert_eq!(worker.wait_duration(), Some(delay), "{error:?}");
    }
    worker.record_error(&Network("offline".into()), false);
    worker.handle(SyncJob::Reconnected);
    assert_eq!(worker.wait_duration(), None);
}

#[test]
fn sleep_aware_backoff_and_sync_now_panic_recovery() {
    let posts = Arc::new(AtomicUsize::new(0));
    let posts_srv = posts.clone();
    let server = Server::answering(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", p) if p == format!("/api/v2/books/{UUID}/positions") => {
            if posts_srv.fetch_add(1, Ordering::SeqCst) == 0 { Reply::Status(503) } else { Reply::Status(204) }
        }
        _ => Reply::Status(404),
    });

    let dir = tempfile::tempdir().unwrap();
    let net = ToggleNetwork::new(true);
    let now = Instant::now();
    let asleep = Arc::new(Mutex::new(Duration::ZERO));
    let asleep_hook = asleep.clone();
    let creds = SyncCredentials {
        login: Login { address: server.base.clone(), token: "tok".into() },
        server_id: SERVER_ID.into(),
        enabled: true,
    };
    let service = SyncService::with_hooks(
        SyncState::path(dir.path()),
        net.clone(),
        Waker::new(|| {}),
        Box::new(move || Some(creds.clone())),
        Box::new(move || now),
        Box::new(move || *asleep_hook.lock_unpoisoned()),
        vec![Duration::from_secs(60)],
    );

    // First push hits 503 -> enters 60s backoff.
    service.send(SyncJob::Push {
        book_id: "book-1".into(),
        source: source(),
        position: pos("ch1.xhtml", Some("s1"), Some(0.2), 1_000),
    });
    service.drain();
    assert_eq!(posts.load(Ordering::SeqCst), 1);

    // Flush while still in backoff does nothing.
    service.send(SyncJob::Flush);
    service.drain();
    assert_eq!(posts.load(Ordering::SeqCst), 1);

    // Device sleeps 65s (monotonic clock frozen) -> backoff expires and Flush succeeds.
    *asleep.lock_unpoisoned() = Duration::from_secs(65);
    service.send(SyncJob::Flush);
    service.drain();
    assert_eq!(posts.load(Ordering::SeqCst), 2, "time asleep must advance backoff deadline");
    assert_eq!(service.status().pending_count, 0);
    service.quit();

    // A panic inside the worker settles a waiting SyncNow with WorkerGone, and wakes
    // the bridge also when nobody waited.
    let gone = SyncEvent::SyncNowDone { request_id: 99, result: Err(PositionSyncError::WorkerGone) };
    for (job, events) in [(SyncJob::SyncNow { request_id: 99, open: None }, vec![gone]), (SyncJob::Flush, vec![])] {
        let (woken, wakes) = std::sync::mpsc::channel();
        let panicking = SyncService::with_hooks(
            SyncState::path(dir.path()),
            net.clone(),
            Waker::new(move || {
                let _ = woken.send(());
            }),
            Box::new(|| panic!("boom")),
            Box::new(Instant::now),
            Box::new(|| Duration::ZERO),
            vec![Duration::from_secs(60)],
        );
        assert!(panicking.send(job));
        wakes.recv_timeout(Duration::from_secs(5)).expect("a wake once the worker is gone");
        assert_eq!(panicking.take_events(), events);
        assert!(!panicking.send(SyncJob::Flush), "dead worker must reject subsequent sends");
    }
}

#[test]
fn sync_state_load_rejects_oversized_file_and_bounds_maps() {
    let dir = tempfile::tempdir().unwrap();
    let path = SyncState::path(dir.path());
    std::fs::write(&path, vec![b' '; (MAX_STATE_BYTES as usize) + 64]).unwrap();
    let loaded = SyncState::load(&path);
    assert_eq!(loaded, SyncState::default());

    let mut state = SyncState::default();
    for i in 0..(MAX_PENDING + 5) {
        state.record_pending(
            format!("b{i}"),
            PendingPush {
                book_id: format!("b{i}"),
                book_uuid: UUID.into(),
                server_id: SERVER_ID.into(),
                position: pos("ch1.xhtml", None, Some(0.1), i as u64 + 1),
            },
        );
    }
    assert_eq!(state.pending.len(), MAX_PENDING);
    assert!(!state.pending.contains_key("b0"), "oldest pending push evicted");
}

#[test]
fn sync_now_without_pending_or_open_book_checks_network_and_auth() {
    let check_hits = Arc::new(AtomicUsize::new(0));
    let next_check_reply: Arc<Mutex<Reply>> = Arc::new(Mutex::new(Reply::Status(401)));
    let check_hits_srv = check_hits.clone();
    let reply_srv = next_check_reply.clone();
    let server = Server::answering(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/api/v2/books?limit=1") => {
            check_hits_srv.fetch_add(1, Ordering::SeqCst);
            reply_srv.lock_unpoisoned().clone()
        }
        ("GET", p) if p == format!("/api/v2/books/{UUID}/positions") => Reply::Status(404),
        _ => Reply::Status(404),
    });

    let dir = tempfile::tempdir().unwrap();
    let net = ToggleNetwork::new(false);
    let creds = SyncCredentials {
        login: Login { address: server.base.clone(), token: "tok".into() },
        server_id: SERVER_ID.into(),
        enabled: true,
    };
    let service = SyncService::with_hooks(
        SyncState::path(dir.path()),
        net.clone(),
        Waker::new(|| {}),
        Box::new(move || Some(creds.clone())),
        Box::new(Instant::now),
        Box::new(|| Duration::ZERO),
        vec![Duration::from_secs(60)],
    );

    // 1. Offline with nothing pending and no open book must report a network error, not Ok.
    service.send(SyncJob::SyncNow { request_id: 1, open: None });
    service.drain();
    let events = service.take_events();
    assert!(
        matches!(
            events.as_slice(),
            [SyncEvent::SyncNowDone { request_id: 1, result: Err(PositionSyncError::Network(_)) }]
        ),
        "expected network error offline, got {events:?}"
    );
    assert_eq!(check_hits.load(Ordering::SeqCst), 0);

    // 2. Online with 401 pauses auto-sync and reports Unauthorized.
    net.set(true);
    service.send(SyncJob::SyncNow { request_id: 2, open: None });
    service.drain();
    assert_eq!(check_hits.load(Ordering::SeqCst), 1);
    assert!(service.status().auth_paused);
    assert_eq!(
        service.take_events(),
        vec![
            SyncEvent::AuthPaused,
            SyncEvent::SyncNowDone { request_id: 2, result: Err(PositionSyncError::Unauthorized) },
        ]
    );

    // 3. Repeating SyncNow while auth_paused still checks the server (and does not re-emit AuthPaused).
    service.send(SyncJob::SyncNow { request_id: 3, open: None });
    service.drain();
    assert_eq!(check_hits.load(Ordering::SeqCst), 2);
    assert!(service.status().auth_paused);
    assert_eq!(
        service.take_events(),
        vec![SyncEvent::SyncNowDone { request_id: 3, result: Err(PositionSyncError::Unauthorized) }]
    );

    // 4. Once the server accepts the token again, SyncNow clears auth_paused and last_error.
    *next_check_reply.lock_unpoisoned() = Reply::Ok(b"[]".to_vec());
    service.send(SyncJob::SyncNow { request_id: 4, open: None });
    service.drain();
    assert_eq!(check_hits.load(Ordering::SeqCst), 3);
    assert!(!service.status().auth_paused);
    assert_eq!(service.status().last_error, None);
    assert_eq!(service.take_events(), vec![SyncEvent::SyncNowDone { request_id: 4, result: Ok(()) }]);

    // 5. Non-JSON 200 (e.g. captive portal) fails as Malformed.
    *next_check_reply.lock_unpoisoned() = Reply::Ok(b"<html>login</html>".to_vec());
    service.send(SyncJob::SyncNow { request_id: 5, open: None });
    service.drain();
    assert_eq!(check_hits.load(Ordering::SeqCst), 4);
    assert_eq!(
        service.take_events(),
        vec![SyncEvent::SyncNowDone { request_id: 5, result: Err(PositionSyncError::Malformed) }]
    );

    // 6. When an open Storyteller book is pulled, no extra /books?limit=1 check is made.
    service.send(SyncJob::SyncNow {
        request_id: 6,
        open: Some(OpenBookSync { book_id: "book-1".into(), source: source(), generation: 1, local: None }),
    });
    service.drain();
    assert_eq!(check_hits.load(Ordering::SeqCst), 4);
    assert_eq!(service.take_events(), vec![SyncEvent::SyncNowDone { request_id: 6, result: Ok(()) }]);

    service.quit();
}
