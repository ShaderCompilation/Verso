//! Host tests for progress sync's setup and events against a local kosync
//! server. What the checks find and how records compare is tested in the core.

use std::fs::File;
use std::time::{Duration, Instant};

use verso_core::document::Position;
use verso_core::net::test_server::{Reply as Serve, Request as Served, Server};
use verso_core::store::BookState;

use super::*;
use crate::app::{App, NetworkLink};
use crate::credentials::tests::{FakeCipher, next_event};
use crate::library::LibraryEvent;
use crate::library::tests::{TestWaker, fixture, import_file, test_app};

const PASSWORD: &str = "correct horse";

struct Bench {
    server: Server,
    dir: tempfile::TempDir,
    app: Arc<App>,
    cipher: Arc<FakeCipher>,
    sync: Arc<ProgressSync>,
}

/// Another device's record for every book, for the right password.
fn answers(request: &Served) -> Serve {
    if request.header("x-auth-key") != Some(password_key(PASSWORD).as_str()) {
        return Serve::Status(401);
    }
    if request.path.starts_with("/syncs/progress/") {
        let record = r#"{"document": "d", "progress": "/body/p[9]", "percentage": 0.5, "device": "Kindle",
            "device_id": "OTHER", "timestamp": 1700000000}"#;
        return Serve::Ok(record.into());
    }
    Serve::Ok(br#"{"authorized": "OK"}"#.to_vec())
}

fn bench() -> Bench {
    let server = Server::answering(answers);
    let (dir, app) = test_app(TestWaker::new());
    assert_eq!(app.sync().err(), Some(MobileError::NotReady), "no login was read yet");
    let cipher = FakeCipher::new();
    let credentials = app.open_credentials(dir.path().join("no_backup").display().to_string(), cipher.clone()).unwrap();
    next_event(&credentials);
    app.set_network_link(NetworkLink::Connected).unwrap();
    let sync = app.sync().unwrap();
    let bench = Bench { server, dir, app, cipher, sync };
    assert_eq!(bench.changed(bench.sync.set_server(SyncServer::Other)), SyncChange::Saved);
    bench
}

impl Bench {
    /// The first event that `find` takes.
    fn event<T>(&self, mut find: impl FnMut(SyncEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(found) = self.sync.drain().unwrap().into_iter().find_map(&mut find) {
                return found;
            }
            assert!(Instant::now() < deadline, "timed out waiting for a sync event");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn changed(&self, id: Result<u64, MobileError>) -> SyncChange {
        let id = id.unwrap();
        self.event(|event| match event {
            SyncEvent::Changed { request_id, result } if request_id == id => Some(result),
            _ => None,
        })
    }
    fn answered(&self, id: Result<u64, MobileError>) -> Option<SyncProblem> {
        let id = id.unwrap();
        self.event(|event| match event {
            SyncEvent::Answered { request_id, problem } if request_id == id => Some(problem),
            _ => None,
        })
    }
    fn login(&self, address: &str, username: &str, password: &str) -> SyncChange {
        self.changed(self.sync.save_login(address.into(), username.into(), password.into()))
    }
    fn username(&self) -> Option<String> {
        self.sync.setup().unwrap().username
    }
}

#[test]
fn a_login_is_checked_and_stays_with_its_server() {
    let bench = bench();
    let base = bench.server.base.clone();
    let refused = [
        ("", "alice", PASSWORD, SyncChange::NoAddress),
        ("https://a b", "alice", PASSWORD, SyncChange::AddressSpaces),
        ("sync.example", "alice", PASSWORD, SyncChange::AddressScheme),
        ("https://alice:secret@sync.example/x", "alice", PASSWORD, SyncChange::AddressHasLogin),
        (&base, " ", PASSWORD, SyncChange::NoLogin),
        (&base, "alice", "", SyncChange::NoLogin),
        (&base, "ali\nce", PASSWORD, SyncChange::BadLogin),
        (&base, "alice", &"x".repeat(3000), SyncChange::BadLogin),
    ];
    for (address, username, password, expected) in refused {
        assert_eq!(bench.login(address, username, password), expected, "{address} {username:?}");
    }
    assert_eq!(bench.username(), None);
    assert_eq!(bench.sync.setup().unwrap().address.as_deref(), Some(""), "a refused address isn't kept");

    assert_eq!(bench.login(&base, " alice ", PASSWORD), SyncChange::Saved);
    assert_eq!(bench.username().as_deref(), Some("alice"));
    let settings = std::fs::read_to_string(bench.dir.path().join("files/verso/settings.json")).unwrap();
    assert!(!settings.contains("alice") && !settings.contains(&password_key(PASSWORD)), "{settings}");

    // Never sent to another server, and found again on the way back.
    bench.changed(bench.sync.set_server(SyncServer::KoReader));
    assert_eq!((bench.username(), bench.sync.setup().unwrap().address), (None, None));
    assert_eq!(bench.answered(bench.sync.test_connection()), Some(SyncProblem::NoLogin));
    bench.changed(bench.sync.set_server(SyncServer::Other));
    assert_eq!(bench.username().as_deref(), Some("alice"));

    // Typed for the server before a change that is still being made: its key
    // mustn't go to the address saved for the new one.
    bench.changed(bench.sync.set_server(SyncServer::KoReader));
    bench.sync.set_server(SyncServer::Other).unwrap();
    bench.login("https://other.example", "bob", "x");
    let setup = bench.sync.setup().unwrap();
    assert!(
        setup.username.as_deref() == Some("alice") || setup.address.as_deref() == Some("https://other.example"),
        "{setup:?}"
    );
    assert_eq!(bench.login(&base, "alice", PASSWORD), SyncChange::Saved);

    // A login that can't be saved leaves the old one with its address.
    bench.cipher.set_down(true);
    assert_eq!(bench.login("https://other.example", "bob", "x"), SyncChange::NotSaved);
    let setup = bench.sync.setup().unwrap();
    assert_eq!((setup.username.as_deref(), setup.address.as_deref()), (Some("alice"), Some(base.as_str())));
    bench.cipher.set_down(false);
    assert_eq!(bench.changed(bench.sync.sign_out()), SyncChange::Saved);
    assert_eq!(bench.username(), None);
}

#[test]
fn a_rejected_login_is_told_from_a_phone_without_a_network() {
    let bench = bench();
    let base = bench.server.base.clone();
    // The test comes before the switch.
    bench.login(&base, "alice", PASSWORD);
    assert_eq!(bench.answered(bench.sync.test_connection()), None);
    // Off from the start isn't turned off by hand, which a test must respect.
    let setup = || bench.sync.setup().map(|setup| (setup.on, setup.turned_off)).unwrap();
    assert_eq!(setup(), (false, false));
    bench.changed(bench.sync.set_on(false));
    assert_eq!(setup(), (false, true));
    assert_eq!(bench.changed(bench.sync.set_on(true)), SyncChange::Saved);
    assert_eq!(setup(), (true, false));

    bench.app.set_network_link(NetworkLink::Off).unwrap();
    assert_eq!(bench.answered(bench.sync.sync_now()), Some(SyncProblem::Offline));
    // The network being back doesn't turn that into a server that is down.
    bench.app.set_network_link(NetworkLink::Connected).unwrap();
    let status = bench.sync.status().unwrap();
    assert!(!matches!(status.last, Some(SyncResult { problem: Some(SyncProblem::Unreachable), .. })), "{status:?}");
    assert!(!status.login_rejected);

    bench.login(&base, "alice", "wrong");
    assert_eq!(bench.answered(bench.sync.sync_now()), Some(SyncProblem::LoginRejected));
    assert!(bench.sync.status().unwrap().login_rejected);
    bench.login(&base, "alice", PASSWORD);
    assert!(!bench.sync.status().unwrap().login_rejected, "a new login hasn't been refused");
    assert_eq!(bench.answered(bench.sync.sync_now()), None);
}

#[test]
fn a_check_of_the_books_being_read_offers_what_it_finds() {
    let bench = bench();
    let library = bench.app.library().unwrap();
    let book: File = fixture("reader.epub");
    let (_, events) = import_file(&library, book, "reader.epub", None);
    let id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .unwrap();
    let state = BookState { position: Position("/body/p[1]".into()), last_opened: 5, ..BookState::default() };
    bench.app.store.save_book(&id, &state).unwrap();
    bench.login(&bench.server.base, "alice", PASSWORD);
    bench.changed(bench.sync.set_on(true));

    bench.sync.returned().unwrap();
    let offers = bench.event(|event| match event {
        SyncEvent::Updated { offers, .. } if !offers.is_empty() => Some(offers),
        _ => None,
    });
    let offer = SyncOffer {
        book_id: id,
        progress: Some(0.5),
        device: "Kindle".into(),
        left_at: 1_700_000_000,
        // This server's times prove nothing.
        newest: false,
    };
    assert_eq!(offers, [offer]);
    let undated = verso_core::sync::Remote { timestamp: 3, undated: true, ..Default::default() };
    assert_eq!(SyncOffer::of("a".into(), &undated).left_at, 0, "its number is no time");
    bench.changed(bench.sync.set_on(false));
    assert_eq!(bench.sync.offers().unwrap(), []);
}

#[test]
fn an_offer_for_a_book_the_library_lost_is_not_shown() {
    let bench = bench();
    let library = bench.app.library().unwrap();
    let book: File = fixture("reader.epub");
    let (_, events) = import_file(&library, book, "reader.epub", None);
    let id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .unwrap();
    let state = BookState { position: Position("/body/p[1]".into()), last_opened: 5, ..BookState::default() };
    bench.app.store.save_book(&id, &state).unwrap();
    bench.login(&bench.server.base, "alice", PASSWORD);
    bench.changed(bench.sync.set_on(true));
    bench.sync.returned().unwrap();
    let offers = bench.event(|event| match event {
        SyncEvent::Updated { offers, .. } if !offers.is_empty() => Some(offers),
        _ => None,
    });
    assert_eq!(offers.len(), 1, "the record was offered while the book was here");

    // Deleted: its reading state goes, and the kept record is neither shown
    // nor counted, however long the server keeps it.
    bench.app.store.remove_book(&id).unwrap();
    assert_eq!(bench.sync.offers().unwrap(), []);
    let offers = bench.event(|event| match event {
        SyncEvent::Updated { offers, .. } => Some(offers),
        _ => None,
    });
    assert_eq!(offers, []);
}
