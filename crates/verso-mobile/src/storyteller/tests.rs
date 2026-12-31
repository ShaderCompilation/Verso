//! Host tests for the Storyteller object against a local server: logins, one
//! answer per request, and a download into the library. What the client and the
//! downloads refuse is tested in the core.

use std::time::{Duration, Instant};

use verso_core::net::test_server::{Reply as Serve, Request as Served, Server};

use super::*;
use crate::app::{App, AppConfig, NetworkLink};
use crate::credentials::tests::{FakeCipher, next_event};
use crate::library::tests::TestWaker;

const UUID: &str = "0b9f2a51-6c1e-4b7e-9d0a-3f1c2e4d5a6b";
const EPUB: &[u8] = include_bytes!("../../../verso/tests/fixtures/reader.epub");
const TOKEN: &str = "st_secret-token";
const PASSWORD: &str = "correct horse";

fn answers(request: &Served) -> Serve {
    if request.path == "/api/v2/token" {
        let right = request.param("password").as_deref() == Some(PASSWORD);
        let token = format!(r#"{{"access_token": "{TOKEN}", "token_type": "bearer"}}"#);
        return if right { Serve::Ok(token.into()) } else { Serve::Status(401) };
    }
    if request.authorization != format!("Bearer {TOKEN}") {
        return Serve::Status(401);
    }
    match request.path.split('?').next().unwrap() {
        "/api/v2/books" => Serve::Ok(
            format!(r#"[{{"uuid": "{UUID}", "title": "Reader", "ebook": {{"filepath": "/r.epub", "fileSize": 5}}}}]"#)
                .into(),
        ),
        "/api/v2/server/public" => Serve::Ok(br#"{"id": "server-7"}"#.to_vec()),
        path if path.ends_with("/files") => Serve::Ok(EPUB.to_vec()),
        path if path.ends_with("/cover") => Serve::Ok(b"\x89PNG\r\n\x1a\n".to_vec()),
        _ => Serve::Status(404),
    }
}

struct Bench {
    server: Server,
    dir: tempfile::TempDir,
    cipher: Arc<FakeCipher>,
    app: Arc<App>,
    storyteller: Arc<Storyteller>,
}

fn open(dir: &tempfile::TempDir, cipher: &Arc<FakeCipher>) -> (Arc<App>, Arc<Storyteller>) {
    open_waking(dir, cipher, TestWaker::new())
}

fn open_waking(
    dir: &tempfile::TempDir,
    cipher: &Arc<FakeCipher>,
    waker: Arc<TestWaker>,
) -> (Arc<App>, Arc<Storyteller>) {
    let folder = |name: &str| dir.path().join(name).display().to_string();
    let app = App::new(
        AppConfig {
            default_crash_reports: false,
            build_id: "test".into(),
            files_dir: folder("files"),
            cache_dir: folder("cache"),
        },
        waker,
    )
    .unwrap();
    assert_eq!(app.storyteller().err(), Some(MobileError::NotReady), "no login was read yet");
    let credentials = app.open_credentials(folder("no_backup"), cipher.clone()).unwrap();
    next_event(&credentials);
    app.set_network_link(NetworkLink::Connected).unwrap();
    let storyteller = app.storyteller().unwrap();
    (app, storyteller)
}

impl Bench {
    fn new() -> Self {
        let (dir, cipher) = (tempfile::tempdir().unwrap(), FakeCipher::new());
        let (app, storyteller) = open(&dir, &cipher);
        Self { server: Server::answering(answers), dir, cipher, app, storyteller }
    }

    /// The first event that `find` takes.
    fn event<T>(&self, mut find: impl FnMut(StorytellerEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(found) = self.storyteller.drain().unwrap().into_iter().find_map(&mut find) {
                return found;
            }
            assert!(Instant::now() < deadline, "timed out waiting for a Storyteller event");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn answered(&self, id: Result<u64, MobileError>) -> Option<StorytellerProblem> {
        let id = id.unwrap();
        self.event(|event| match event {
            StorytellerEvent::Answered { request_id, problem } if request_id == id => Some(problem),
            _ => None,
        })
    }

    fn sign_in(&self, address: &str, password: &str) -> Option<StorytellerProblem> {
        self.answered(self.storyteller.sign_in(address.into(), " alice ".into(), password.into()))
    }

    fn setup(&self) -> (String, bool) {
        let StorytellerSetup { address, signed_in, .. } = self.storyteller.setup().unwrap();
        (address, signed_in)
    }

    fn file(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.dir.path().join(name)).unwrap_or_default()
    }
}

#[test]
fn a_login_is_kept_sealed_for_its_server_and_never_in_the_settings() {
    let mut bench = Bench::new();
    let address = bench.server.base.clone();
    for (typed, problem) in [
        ("", StorytellerProblem::NoAddress),
        ("books.test", StorytellerProblem::AddressScheme),
        ("https://me:pw@books.test", StorytellerProblem::AddressHasLogin),
    ] {
        assert_eq!(bench.sign_in(typed, PASSWORD), Some(problem), "{typed}");
    }
    assert_eq!(bench.sign_in(&address, ""), Some(StorytellerProblem::BadLogin));
    assert_eq!(bench.server.paths(), [""; 0]);
    assert_eq!(bench.sign_in(&address, "wrong"), Some(StorytellerProblem::LoginRejected));
    let test = |bench: &Bench| bench.answered(bench.storyteller.test_connection());
    assert_eq!((test(&bench), bench.setup()), (Some(StorytellerProblem::SignedOut), (String::new(), false)));

    assert_eq!(bench.sign_in(&format!("{address}/"), PASSWORD), None);
    assert_eq!((test(&bench), bench.setup()), (None, (address.clone(), true)));

    // A login that doesn't work leaves the old one.
    let token = bench.storyteller.sign_in_with_token(address.clone(), "st_other".into());
    assert_eq!(bench.answered(token), Some(StorytellerProblem::LoginRejected));
    // One that can't be saved, too.
    bench.cipher.set_down(true);
    let local = address.replace("127.0.0.1", "localhost");
    let token = bench.storyteller.sign_in_with_token(local.clone(), TOKEN.into());
    assert_eq!(bench.answered(token), Some(StorytellerProblem::Storage));
    bench.cipher.set_down(false);
    assert_eq!((test(&bench), bench.setup()), (None, (address.clone(), true)));

    let secrets = bench.file("no_backup/secrets.bin");
    assert!(!secrets.is_empty() && !secrets.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()), "sealed");
    for name in ["files/verso/settings.json", "files/verso/verso.log"] {
        let text = String::from_utf8(bench.file(name)).unwrap();
        for secret in [TOKEN, PASSWORD, "alice", "st_other"] {
            assert!(!text.contains(secret), "{secret} in {name}");
        }
    }
    let settings = String::from_utf8(bench.file("files/verso/settings.json")).unwrap();
    assert!(settings.contains(&format!("\"storyteller_address\":\"{address}\"")), "{settings}");

    // Signed in after a restart, but not to an address that came otherwise.
    (bench.app, bench.storyteller) = open(&bench.dir, &bench.cipher);
    assert_eq!((test(&bench), bench.setup()), (None, (address.clone(), true)));
    bench.storyteller.session.settings.update(|file| file.storyteller_address = local.clone()).unwrap();
    let asked = bench.server.paths().len();
    assert_eq!((test(&bench), bench.setup()), (Some(StorytellerProblem::SignedOut), (local, false)));
    assert_eq!(bench.server.paths().len(), asked);

    bench.storyteller.session.settings.update(|file| file.storyteller_address = address.clone()).unwrap();
    assert_eq!(bench.answered(bench.storyteller.sign_out()), None);
    assert_eq!(bench.setup(), (address, false));
    (bench.app, bench.storyteller) = open(&bench.dir, &bench.cipher);
    assert!(!bench.setup().1, "for good");
}

#[test]
fn a_browser_sign_in_is_saved_once_approved_and_never_after_a_cancel() {
    let mut bench = Bench::new();
    let page = Arc::new(Mutex::new("authorization_pending"));
    let served = page.clone();
    // Cancels while the approved login is being checked, before it is saved.
    let cancel = Arc::new(Mutex::new(None::<Arc<Storyteller>>));
    let cancelling = cancel.clone();
    // The token is given once, like the server does.
    bench.server = Server::answering(move |request| match request.path.as_str() {
        "/api/v2/device/start" => Serve::Ok(br#"{"device_code": "dev-secret", "user_code": "ABCD-2345"}"#.to_vec()),
        "/api/v2/device/token" => {
            let mut page = served.lock_unpoisoned();
            if *page == "approved" {
                *page = "expired_token";
                return Serve::Ok(format!(r#"{{"access_token": "{TOKEN}"}}"#).into());
            }
            Serve::Answer(400, String::new(), format!(r#"{{"error": "{page}"}}"#).into())
        }
        _ => {
            if request.path.starts_with("/api/v2/books")
                && let Some(storyteller) = cancelling.lock_unpoisoned().take()
            {
                storyteller.cancel_browser_sign_in().unwrap();
            }
            answers(request)
        }
    });
    let address = bench.server.base.clone();
    let start = |address: &str| {
        let id = bench.storyteller.start_browser_sign_in(address.into()).unwrap();
        bench.event(|event| match event {
            StorytellerEvent::BrowserSignInStarted { request_id, link, .. } if request_id == id => Some(Ok(link)),
            StorytellerEvent::BrowserSignInFailed { request_id, problem } if request_id == id => Some(Err(problem)),
            _ => None,
        })
    };
    let check = || {
        let id = bench.storyteller.check_browser_sign_in().unwrap();
        bench.event(|event| match event {
            StorytellerEvent::BrowserSignInChecked { request_id, step } if request_id == id => Some(step),
            _ => None,
        })
    };
    let failed = |problem| StorytellerBrowserStep::Failed { problem };
    let set = |state| *page.lock_unpoisoned() = state;

    assert_eq!(start("books.test"), Err(StorytellerProblem::AddressScheme));
    let old = Server::answering(|_| Serve::Status(404));
    assert_eq!(start(&old.base), Err(StorytellerProblem::NoBrowserSignIn));
    assert_eq!(check(), failed(StorytellerProblem::Cancelled), "none was started");

    assert_eq!(start(&address), Ok(format!("{address}/device?user_code=ABCD-2345")));
    assert_eq!(check(), StorytellerBrowserStep::Waiting);
    set("access_denied");
    assert_eq!(check(), failed(StorytellerProblem::SignInDenied));

    start(&address).unwrap();
    set("approved");
    bench.storyteller.cancel_browser_sign_in().unwrap();
    assert_eq!(check(), failed(StorytellerProblem::Cancelled));
    assert!(!bench.setup().1);

    start(&address).unwrap();
    *cancel.lock_unpoisoned() = Some(bench.storyteller.clone());
    assert_eq!(check(), failed(StorytellerProblem::Cancelled));
    assert!(cancel.lock_unpoisoned().is_none(), "cancelled during the check");
    assert!(!bench.setup().1);

    set("approved");
    start(&address).unwrap();
    assert_eq!(check(), StorytellerBrowserStep::SignedIn);
    assert_eq!(bench.setup(), (address, true));
    assert_eq!(bench.answered(bench.storyteller.test_connection()), None);
    let log = String::from_utf8(bench.file("files/verso/verso.log")).unwrap();
    assert!(!log.contains("dev-secret") && !log.contains(TOKEN), "{log}");
}

#[test]
fn every_request_is_answered_and_a_download_reaches_the_library() {
    let bench = Bench::new();
    bench.app.library().unwrap();
    let request = StorytellerRequest {
        book_uuid: UUID.into(),
        edition: StorytellerEdition::Ebook,
        title: "Reader".into(),
        author: "Verso".into(),
        size: Some(EPUB.len() as u64),
    };
    let signed_out = bench.storyteller.download(request.clone());
    assert!(matches!(signed_out, Err(MobileError::InvalidInput { .. })), "{signed_out:?}");

    // Sent at once, each is answered, in order.
    let storyteller = &bench.storyteller;
    let ids = [
        storyteller.fetch_catalog(),
        storyteller.sign_in_with_token(bench.server.base.clone(), format!(" {TOKEN}\n")),
        storyteller.fetch_catalog(),
        storyteller.test_connection(),
    ]
    .map(Result::unwrap);
    let mut answers = Vec::new();
    bench.event(|event| {
        answers.push(match event {
            StorytellerEvent::Answered { request_id, problem } => (request_id, problem, 0),
            StorytellerEvent::Catalog { request_id, books } => (request_id, None, books.len()),
            StorytellerEvent::CatalogFailed { request_id, problem } => (request_id, Some(problem), 0),
            _ => return None,
        });
        (answers.len() == ids.len()).then_some(())
    });
    let expected = [(ids[0], Some(StorytellerProblem::SignedOut), 0), (ids[1], None, 0), (ids[2], None, 1)];
    assert_eq!(answers[..3], expected);
    assert_eq!(answers[3], (ids[3], None, 0));

    let cover = bench.storyteller.fetch_cover(UUID.into(), false, 300).unwrap();
    let image = bench.event(|event| match event {
        StorytellerEvent::Cover { request_id, image } if request_id == cover => Some(image),
        _ => None,
    });
    assert!(image.starts_with(b"\x89PNG"));

    let id = bench.storyteller.download(request).unwrap().unwrap();
    let mut book_id = None;
    let left = bench.event(|event| {
        match event {
            StorytellerEvent::Downloaded { download_id, book_id: added } => {
                assert_eq!(download_id, id);
                book_id = added;
            }
            StorytellerEvent::DownloadFailed { problem, .. } => panic!("{problem:?}"),
            StorytellerEvent::Downloads { downloads } if book_id.is_some() => return Some(downloads),
            _ => {}
        }
        None
    });
    assert_eq!(left, []);
    let worker = bench.app.store.running_library_worker().unwrap();
    let index = worker.current();
    let book = index.books.iter().find(|book| Some(&book.id) == book_id.as_ref()).unwrap();
    assert_eq!(book.storyteller.as_ref().unwrap().server_id, "server-7");
    assert!(book.path.starts_with(bench.app.paths.imports.as_ref().unwrap().join("storyteller")));
}

#[test]
fn covers_waiting_for_a_server_that_is_down_fail_with_the_first() {
    let bench = Bench::new();
    assert_eq!(bench.sign_in(&bench.server.base, PASSWORD), None);
    let session = bench.storyteller.session.clone();
    // Nothing listens there any more.
    let address = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    session.settings.update(|file| file.storyteller_address = address.clone()).unwrap();
    session.secrets.update(|secrets| secrets.storyteller.address = address).unwrap();
    let asked = Arc::new(AtomicU64::new(2));
    let mut covers = Covers { session, asked, client: None, down: (0, StorytellerProblem::Offline) };
    let mut fetch = |request_id| {
        covers.fetch(&CoverJob { request_id, book_uuid: UUID.into(), audiobook: false, size: 0 }).unwrap_err()
    };
    assert_eq!(fetch(1), StorytellerProblem::Unreachable);
    bench.app.set_network_link(NetworkLink::Off).unwrap();
    assert_eq!(fetch(2), StorytellerProblem::Unreachable, "not asked again");
    assert_eq!(fetch(3), StorytellerProblem::Offline, "a later one is");
}

#[derive(Default)]
struct SyncServerState {
    remote: Option<serde_json::Value>,
    posted: Vec<serde_json::Value>,
    get_count: usize,
    refuse: Option<u16>,
    hold_post: Option<std::sync::mpsc::Receiver<()>>,
}

fn sync_server(state: Arc<Mutex<SyncServerState>>, audio_bytes: Option<Vec<u8>>) -> Server {
    Server::answering(move |request: &Served| {
        if request.path == "/api/v2/token" {
            let token = format!(r#"{{"access_token": "{TOKEN}", "token_type": "bearer"}}"#);
            return Serve::Ok(token.into());
        }
        let path = request.path.split('?').next().unwrap();
        if path == "/api/v2/server/public" {
            return Serve::Ok(br#"{"id": "server-7"}"#.to_vec());
        }
        if request.authorization != format!("Bearer {TOKEN}") {
            return Serve::Status(401);
        }
        if path == "/api/v2/books" {
            return Serve::Ok(
                format!(
                    r#"[{{"uuid": "{UUID}", "title": "Reader", "ebook": {{"filepath": "/r.epub", "fileSize": 5}}, "audiobook": {{"filepath": "/a.mp3", "fileSize": 5}}}}]"#
                )
                .into(),
            );
        }
        if path.ends_with("/files") {
            if let Some(audio) = &audio_bytes {
                return Serve::Ok(audio.clone());
            }
            return Serve::Ok(EPUB.to_vec());
        }
        if path == format!("/api/v2/books/{UUID}/positions") {
            let mut guard = state.lock_unpoisoned();
            if let Some(status) = guard.refuse {
                return Serve::Status(status);
            }
            if request.method == "GET" {
                guard.get_count += 1;
                return match &guard.remote {
                    Some(v) => Serve::Ok(serde_json::to_vec(v).unwrap()),
                    None => Serve::Status(404),
                };
            }
            if request.method == "POST" {
                let body: serde_json::Value = serde_json::from_str(&request.body).unwrap();
                let incoming_ts = body["timestamp"].as_u64().unwrap_or(0);
                let existing_ts = guard.remote.as_ref().and_then(|v| v["timestamp"].as_u64()).unwrap_or(0);
                if existing_ts > 0 && incoming_ts <= existing_ts {
                    return Serve::Status(409);
                }
                guard.posted.push(body.clone());
                guard.remote = Some(body);
                if let Some(release) = guard.hold_post.take() {
                    drop(guard);
                    release.recv_timeout(Duration::from_secs(10)).unwrap();
                }
                return Serve::Status(204);
            }
        }
        Serve::Status(404)
    })
}

#[test]
fn reader_storyteller_sync_pulls_offers_accepts_pushes_401_and_sign_out() {
    let _engine = crate::reader::tests::ENGINE.lock_unpoisoned();
    let state = Arc::new(Mutex::new(SyncServerState {
        remote: Some(serde_json::json!({
            "locator": {
                "href": "ch1.xhtml",
                "type": "application/xhtml+xml",
                "locations": { "totalProgression": 0.65 }
            },
            "timestamp": 2_000_000_000_000u64
        })),
        ..Default::default()
    }));
    let server = sync_server(state.clone(), None);
    let (dir, cipher) = (tempfile::tempdir().unwrap(), FakeCipher::new());
    let (app, storyteller) = open(&dir, &cipher);
    // Provide bundled fonts on a book thread, as `reader::tests::Shelf` does.
    let mut paths = verso_core::store::test_paths(dir.path().join("engine"));
    std::fs::create_dir_all(&paths.cache).unwrap();
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    paths.font_dirs = vec![repo.join("assets/fonts"), repo.join("mobile/androidApp/src/main/assets/engine/fonts")];
    paths.font_face.clone_from(&app.paths.font_face);
    paths.fallback_face = app.paths.fallback_face;
    let thread = crate::reader::BookThread::start(
        Arc::new(paths),
        crate::reader::tests::SCREEN,
        verso_core::device::Waker::new(|| {}),
    );
    *app.book_thread.lock_unpoisoned() = Some(Arc::new(thread));
    let library = app.library().unwrap();

    // Sign in and download the Storyteller EPUB.
    let sign_in_id = storyteller.sign_in_with_token(server.base.clone(), TOKEN.into()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if storyteller
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, StorytellerEvent::Answered { request_id, problem: None } if request_id == sign_in_id))
        {
            break;
        }
        assert!(Instant::now() < deadline, "sign in timed out");
        std::thread::sleep(Duration::from_millis(5));
    }

    let setup = storyteller.setup().unwrap();
    assert!(setup.signed_in);
    assert_eq!(setup.server_id.as_deref(), Some("server-7"));

    let dl_id = storyteller
        .download(StorytellerRequest {
            book_uuid: UUID.into(),
            edition: StorytellerEdition::Ebook,
            title: "Reader".into(),
            author: "Verso".into(),
            size: Some(EPUB.len() as u64),
        })
        .unwrap()
        .unwrap();
    let book_id = loop {
        if let Some(id) = storyteller.drain().unwrap().into_iter().find_map(|e| match e {
            StorytellerEvent::Downloaded { download_id, book_id } if download_id == dl_id => book_id,
            _ => None,
        }) {
            break id;
        }
        assert!(Instant::now() < deadline, "download timed out");
        std::thread::sleep(Duration::from_millis(5));
    };

    // Verify Book.storyteller is exposed on BookItem via the library listing.
    let worker = app.store.running_library_worker().unwrap();
    let index = worker.current();
    let book = index.books.iter().find(|b| b.id == book_id).unwrap();
    let item = crate::library::BookItem::from(book);
    assert_eq!(
        item.storyteller,
        Some(crate::library::BookStoryteller {
            server_id: "server-7".into(),
            book_uuid: UUID.into(),
            edition: StorytellerEdition::Ebook,
        })
    );
    drop(library);

    // Open reader -> automatic Pull resolves remote Readium locator and emits SyncOffer.
    let session = app.open_reader(book_id.clone(), crate::reader::tests::SCREEN, false).unwrap();
    let (layout, first_page) = crate::reader::tests::laid_out(&session);
    assert!(crate::reader::tests::present(&session, &first_page));

    // Backgrounding before turning a page must not push page 0 over the remote position.
    let _ = session.background().unwrap();
    let check_id = storyteller.sync_now().unwrap();
    loop {
        if storyteller
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, StorytellerEvent::SyncNowDone { request_id, problem: None } if request_id == check_id))
        {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for initial SyncNowDone");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(state.lock_unpoisoned().posted.is_empty(), "opening without turning must not POST over remote position");
    session.foreground(true).unwrap();

    let offer = loop {
        let events = session.drain().unwrap();
        if let Some(offer) = events.into_iter().find_map(|e| match e {
            crate::reader::ReaderEvent::SyncOffer { offer: Some(offer) } => Some(offer),
            _ => None,
        }) {
            break offer;
        }
        assert!(Instant::now() < deadline, "timed out waiting for Storyteller SyncOffer");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(offer.device, "Storyteller");
    assert_eq!(offer.left_at, 2_000_000_000);
    assert!(offer.progress > 0);

    // Accept offer -> jumps to offered page.
    assert!(session.accept_sync_offer().unwrap());
    let landed = loop {
        let events = session.drain().unwrap();
        if let Some(page) = events.into_iter().find_map(|e| match e {
            crate::reader::ReaderEvent::Page { page } if page.page > 0 => Some(page),
            _ => None,
        }) {
            break page;
        }
        assert!(Instant::now() < deadline, "timed out waiting for jump page");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(crate::reader::tests::present(&session, &landed));

    // Leave immediately after crossing chapters, without draining any more
    // book replies. Each push must describe the page just presented.
    let last = layout.pages - 1;
    let mut timestamp = 2_000_000_000_000;
    for (index, (number, href, title)) in
        [(0, "one.xhtml", "First chapter"), (last, "two.xhtml", "Second chapter"), (0, "one.xhtml", "First chapter")]
            .into_iter()
            .enumerate()
    {
        assert!(session.go_to_page(number).unwrap());
        let page = crate::reader::tests::page_shown(&session, number);
        assert!(crate::reader::tests::present(&session, &page));
        match index {
            0 => {
                session.background().unwrap();
            }
            1 => session.reconnected().unwrap(),
            _ => session.close_book().unwrap(),
        }
        while state.lock_unpoisoned().posted.len() <= index {
            assert!(Instant::now() < deadline, "timed out waiting for Storyteller POST {index}");
            std::thread::sleep(Duration::from_millis(10));
        }
        let posted = state.lock_unpoisoned().posted[index].clone();
        assert_eq!(posted["locator"]["href"], href);
        assert_eq!(posted["locator"]["title"], title);
        let next = posted["timestamp"].as_u64().unwrap();
        assert!(next > timestamp);
        timestamp = next;
        if index == 0 {
            session.foreground(true).unwrap();
        }
    }
    crate::reader::tests::closed(&session);

    // Reopen so manual sync still checks this book and observes the later 401.
    let session = app.open_reader(book_id, crate::reader::tests::SCREEN, false).unwrap();
    let (_, reopened) = crate::reader::tests::laid_out(&session);
    assert!(crate::reader::tests::present(&session, &reopened));
    assert_eq!(reopened.page, 0);

    let sync_id = storyteller.sync_now().unwrap();
    loop {
        if storyteller
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, StorytellerEvent::SyncNowDone { request_id, problem: None } if request_id == sync_id))
        {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for SyncNowDone");
        std::thread::sleep(Duration::from_millis(10));
    }

    // A refused position isn't a refused list of books.
    state.lock_unpoisoned().refuse = Some(403);
    let sync_403 = storyteller.sync_now().unwrap();
    let refused =
        StorytellerEvent::SyncNowDone { request_id: sync_403, problem: Some(StorytellerProblem::SyncNotAllowed) };
    while !storyteller.drain().unwrap().contains(&refused) {
        assert!(Instant::now() < deadline, "timed out waiting for the 403");
        std::thread::sleep(Duration::from_millis(10));
    }

    // 401 pauses automatic sync and emits AuthPaused.
    state.lock_unpoisoned().refuse = Some(401);
    let sync_401 = storyteller.sync_now().unwrap();
    let mut saw_auth_paused = false;
    let mut saw_done_401 = false;
    loop {
        for e in storyteller.drain().unwrap() {
            match e {
                StorytellerEvent::AuthPaused => saw_auth_paused = true,
                StorytellerEvent::SyncNowDone { request_id, problem: Some(StorytellerProblem::LoginRejected) }
                    if request_id == sync_401 =>
                {
                    saw_done_401 = true;
                }
                _ => {}
            }
        }
        if saw_auth_paused && saw_done_401 {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for 401 AuthPaused");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(storyteller.sync_status().unwrap().auth_paused);

    // Sign out clears offers and resets auth_paused.
    let sign_out_id = storyteller.sign_out().unwrap();
    loop {
        if storyteller
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, StorytellerEvent::Answered { request_id, problem: None } if request_id == sign_out_id))
        {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for sign_out");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!storyteller.sync_status().unwrap().auth_paused);
    assert!(storyteller.sync_offers().unwrap().is_empty());
    assert_eq!(storyteller.setup().unwrap().server_id, None);
    session.close_book().unwrap();
    crate::reader::tests::closed(&session);
}

#[test]
fn audio_storyteller_sync_pulls_offers_accepts_pushes_and_sign_out_clears() {
    let audio_bytes = crate::audio::tests::mp3_bytes(&[("TIT2", "Audio"), ("TPE1", "Author")], &[], 400);
    let state = Arc::new(Mutex::new(SyncServerState {
        remote: Some(serde_json::json!({
            "locator": {
                "href": "audio.mp3",
                "type": "audio/mpeg",
                "locations": { "totalProgression": 0.75 }
            },
            "timestamp": 2_000_000_000_000u64
        })),
        ..Default::default()
    }));
    let server = sync_server(state.clone(), Some(audio_bytes.clone()));
    let (dir, cipher) = (tempfile::tempdir().unwrap(), FakeCipher::new());
    let waker = TestWaker::new();
    let (app, storyteller) = open_waking(&dir, &cipher, waker.clone());
    let _library = app.library().unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    let sign_in_id = storyteller.sign_in_with_token(server.base.clone(), TOKEN.into()).unwrap();
    loop {
        if storyteller
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, StorytellerEvent::Answered { request_id, problem: None } if request_id == sign_in_id))
        {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }

    let setup = storyteller.setup().unwrap();
    assert!(setup.signed_in);
    assert_eq!(setup.server_id.as_deref(), Some("server-7"));

    let dl_id = storyteller
        .download(StorytellerRequest {
            book_uuid: UUID.into(),
            edition: StorytellerEdition::Audiobook,
            title: "Audio".into(),
            author: "Author".into(),
            size: Some(audio_bytes.len() as u64),
        })
        .unwrap()
        .unwrap();
    let book_id = loop {
        if let Some(id) = storyteller.drain().unwrap().into_iter().find_map(|e| match e {
            StorytellerEvent::Downloaded { download_id, book_id } if download_id == dl_id => book_id,
            _ => None,
        }) {
            break id;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    };

    // Open AudioSession -> Pull resolves remote totalProgression onto track and emits AudioEvent::SyncOffer.
    let audio = app.open_audio(book_id.clone()).unwrap();
    let mut opened = false;
    let mut offer = None;
    loop {
        for e in audio.drain().unwrap() {
            match e {
                crate::audio::AudioEvent::Opened { .. } => opened = true,
                crate::audio::AudioEvent::SyncOffer { offer: Some(o) } => offer = Some(o),
                _ => {}
            }
        }
        if opened && offer.is_some() {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for AudioEvent::SyncOffer");
        std::thread::sleep(Duration::from_millis(10));
    }
    let offer = offer.unwrap();
    assert_eq!(offer.timestamp_ms, 2_000_000_000_000);
    assert_eq!(offer.progress, 7500);
    assert!(offer.at.position_ms > 0);

    // Accept offer returns AudioPoint and emits SyncOffer(None).
    let target = audio.accept_sync_offer().unwrap().unwrap();
    assert_eq!(target, offer.at);
    assert!(audio.drain().unwrap().contains(&crate::audio::AudioEvent::SyncOffer { offer: None }));

    // Landing guard: seeking to the accepted offer's point and pausing must NOT POST back.
    let _ = audio.seeked(target.track, target.position_ms, 10_000).unwrap();
    let _ = audio.paused(target.track, target.position_ms, 10_000).unwrap();
    let check_id = storyteller.sync_now().unwrap();
    loop {
        if storyteller
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, StorytellerEvent::SyncNowDone { request_id, problem: None } if request_id == check_id))
        {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(state.lock_unpoisoned().posted.is_empty(), "landing seek after accepting offer must not trigger a POST");

    // Reopen before the server answers the first push.
    let (release, hold) = std::sync::mpsc::channel();
    state.lock_unpoisoned().hold_post = Some(hold);
    audio.playing(0, 6_000, 10_000).unwrap();
    let _ = audio.paused(0, 6_500, 10_000).unwrap();
    loop {
        if !state.lock_unpoisoned().posted.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for audio Storyteller POST");
        std::thread::sleep(Duration::from_millis(10));
    }
    let posted = state.lock_unpoisoned().posted.last().unwrap().clone();
    assert!(posted["locator"]["locations"]["totalProgression"].as_f64().is_some());

    assert!(posted["timestamp"].as_u64().unwrap() > offer.timestamp_ms);

    crate::audio::tests::close(&audio);
    let (audio, _) = crate::audio::tests::play(&app, &book_id);
    let before = posted["timestamp"].as_u64().unwrap();
    assert_eq!(storyteller.session.sync.open_book().unwrap().local.unwrap().timestamp, before);
    audio.playing(0, 7_000, 10_000).unwrap();
    audio.paused(0, 7_500, 10_000).unwrap();
    release.send(()).unwrap();
    while state.lock_unpoisoned().posted.len() < 2 {
        assert!(Instant::now() < deadline, "timed out waiting for reopened push");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(state.lock_unpoisoned().posted[1]["timestamp"].as_u64().unwrap() > before);

    // The player stays open while another device saves a place: playing on asks, and
    // nothing goes over that place before the answer.
    let offered = |timestamp_ms| {
        crate::audio::tests::wait(
            &audio,
            |e| matches!(e, crate::audio::AudioEvent::SyncOffer { offer: Some(o) } if o.timestamp_ms == timestamp_ms),
        );
    };
    // Right after the last push, so earlier than what is heard next.
    let elsewhere = || {
        let mut state = state.lock_unpoisoned();
        let timestamp = state.posted.last().unwrap()["timestamp"].as_u64().unwrap() + 1;
        state.remote = Some(serde_json::json!({
            "locator": { "href": "audio.mp3", "type": "audio/mpeg", "locations": { "totalProgression": 0.10 } },
            "timestamp": timestamp
        }));
        timestamp
    };
    let synced = || {
        let id = storyteller.sync_now().unwrap();
        while !storyteller.drain().unwrap().contains(&StorytellerEvent::SyncNowDone { request_id: id, problem: None }) {
            assert!(Instant::now() < deadline, "timed out waiting for SyncNowDone");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    synced();
    let posts = state.lock_unpoisoned().posted.len();
    let theirs = elsewhere();
    crate::audio::tests::resume_later(&audio, 0, 8_000, 10_000);
    offered(theirs);
    audio.playing(0, 8_200, 10_000).unwrap();
    audio.paused(0, 8_500, 10_000).unwrap();
    synced();
    assert_eq!(state.lock_unpoisoned().posted.len(), posts, "an unanswered place must not be overwritten");
    assert!(audio.dismiss_sync_offer().unwrap());
    while state.lock_unpoisoned().posted.len() == posts {
        assert!(Instant::now() < deadline, "timed out waiting for the push that waited");
        std::thread::sleep(Duration::from_millis(5));
    }
    synced();

    // The same from a jump while paused: its time must not hide the other place.
    let theirs = elsewhere();
    crate::audio::tests::seek_later(&audio, 0, 9_000, 10_000);
    offered(theirs);
    assert!(audio.dismiss_sync_offer().unwrap());

    // Push a newer remote offer via sync_now, then sign_out clears it on AudioSession.
    state.lock_unpoisoned().remote = Some(serde_json::json!({
        "locator": {
            "href": "audio.mp3",
            "type": "audio/mpeg",
            "locations": { "totalProgression": 0.10 }
        },
        "timestamp": 2_100_000_000_000u64
    }));
    waker.take();
    let _ = storyteller.sync_now().unwrap();
    waker.wait_for(dirty::STORYTELLER_SYNC);
    loop {
        if audio
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, crate::audio::AudioEvent::SyncOffer { offer: Some(_) }))
        {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for second audio offer");
        std::thread::sleep(Duration::from_millis(10));
    }
    waker.take();
    let sign_out_id = storyteller.sign_out().unwrap();
    waker.wait_for(dirty::STORYTELLER_SYNC);
    loop {
        if storyteller
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, StorytellerEvent::Answered { request_id, problem: None } if request_id == sign_out_id))
        {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(audio.drain().unwrap().contains(&crate::audio::AudioEvent::SyncOffer { offer: None }));

    audio.close_book().unwrap();
}

fn readaloud_epub_bytes() -> Vec<u8> {
    use std::io::{Read, Write};
    let mut from = zip::ZipArchive::new(std::io::Cursor::new(EPUB)).unwrap();
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut to = zip::ZipWriter::new(&mut buf);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for i in 0..from.len() {
        let mut entry = from.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        if name == "book.opf" {
            let opf = String::from_utf8(bytes).unwrap();
            bytes = opf
                .replace(
                    "</manifest>",
                    r#"<item id="smil" href="one.smil" media-type="application/smil+xml"/></manifest>"#,
                )
                .replace(r#"<item id="one""#, r#"<item id="one" media-overlay="smil""#)
                .into_bytes();
        }
        to.start_file(name, stored).unwrap();
        to.write_all(&bytes).unwrap();
    }
    to.start_file("one.smil", stored).unwrap();
    to.write_all(
        br#"<smil><body>
            <par><text src="one.xhtml#p0"/><audio src="one.mp3" clipBegin="0s" clipEnd="30s"/></par>
            <par><text src="one.xhtml#p1"/><audio src="one.mp3" clipBegin="30s" clipEnd="60s"/></par>
        </body></smil>"#,
    )
    .unwrap();
    to.start_file("one.mp3", stored).unwrap();
    to.write_all(&crate::audio::tests::mp3_bytes(&[], &[], 400)).unwrap();
    to.finish().unwrap();
    buf.into_inner()
}

#[test]
fn readaloud_listen_only_smil_round_trip_href_time_and_single_sync_owner() {
    let _engine = crate::reader::tests::ENGINE.lock_unpoisoned();
    let epub_bytes = readaloud_epub_bytes();
    let state = Arc::new(Mutex::new(SyncServerState {
        // Incoming XHTML locator pointing at #p1 (30_000 ms in SMIL).
        remote: Some(serde_json::json!({
            "locator": {
                "href": "one.xhtml",
                "type": "application/xhtml+xml",
                "locations": { "cssSelector": "#p1", "totalProgression": 0.5 }
            },
            "timestamp": 1_700_000_000_000u64
        })),
        ..Default::default()
    }));
    let server = sync_server(state.clone(), Some(epub_bytes.clone()));
    let (dir, cipher) = (tempfile::tempdir().unwrap(), FakeCipher::new());
    let (app, storyteller) = open(&dir, &cipher);
    let mut paths = verso_core::store::test_paths(dir.path().join("engine"));
    std::fs::create_dir_all(&paths.cache).unwrap();
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    paths.font_dirs = vec![repo.join("assets/fonts"), repo.join("mobile/androidApp/src/main/assets/engine/fonts")];
    paths.font_face.clone_from(&app.paths.font_face);
    paths.fallback_face = app.paths.fallback_face;
    let thread = crate::reader::BookThread::start(
        Arc::new(paths),
        crate::reader::tests::SCREEN,
        verso_core::device::Waker::new(|| {}),
    );
    *app.book_thread.lock_unpoisoned() = Some(Arc::new(thread));
    let _library = app.library().unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    let sign_in_id = storyteller.sign_in_with_token(server.base.clone(), TOKEN.into()).unwrap();
    loop {
        if storyteller
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, StorytellerEvent::Answered { request_id, problem: None } if request_id == sign_in_id))
        {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }

    let dl_id = storyteller
        .download(StorytellerRequest {
            book_uuid: UUID.into(),
            edition: StorytellerEdition::Readaloud,
            title: "Aloud".into(),
            author: "Verso".into(),
            size: Some(epub_bytes.len() as u64),
        })
        .unwrap()
        .unwrap();
    let book_id = loop {
        if let Some(id) = storyteller.drain().unwrap().into_iter().find_map(|e| match e {
            StorytellerEvent::Downloaded { download_id, book_id } if download_id == dl_id => book_id,
            _ => None,
        }) {
            break id;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    };

    // 1. Listen-Only Readaloud: incoming XHTML (#p1) resolves via SMIL to exact cue begin_ms (30_000 ms).
    let audio = app.open_audio(book_id.clone()).unwrap();
    let offer = loop {
        if let Some(o) = audio.drain().unwrap().into_iter().find_map(|e| match e {
            crate::audio::AudioEvent::SyncOffer { offer: Some(o) } => Some(o),
            _ => None,
        }) {
            break o;
        }
        assert!(Instant::now() < deadline, "timed out waiting for Readaloud SMIL offer");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(offer.at, crate::audio::AudioPoint { track: 0, position_ms: 30_000 });
    assert!(audio.accept_sync_offer().unwrap().is_some());

    // 2. Listen-Only Readaloud: playing inside #p1 (35_000 ms) and pausing POSTs an XHTML locator for one.xhtml#p1.
    audio.playing(0, 35_000, 60_000).unwrap();
    let _ = audio.paused(0, 35_000, 60_000).unwrap();
    loop {
        if !state.lock_unpoisoned().posted.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for Readaloud SMIL POST");
        std::thread::sleep(Duration::from_millis(10));
    }
    let posted = state.lock_unpoisoned().posted.last().unwrap().clone();
    assert_eq!(posted["locator"]["href"], "one.xhtml");
    assert_eq!(posted["locator"]["type"], "application/xhtml+xml");
    assert_eq!(posted["locator"]["locations"]["cssSelector"], "#p1");

    // 3. Incoming track href + #t=12.5 resolves to 12_500 ms.
    state.lock_unpoisoned().remote = Some(serde_json::json!({
        "locator": {
            "href": "one.mp3#t=12.5",
            "type": "audio/mpeg",
            "locations": { "totalProgression": 0.99 }
        },
        "timestamp": 2_200_000_000_000u64
    }));
    let _ = storyteller.sync_now().unwrap();
    let time_offer = loop {
        if let Some(o) = audio.drain().unwrap().into_iter().find_map(|e| match e {
            crate::audio::AudioEvent::SyncOffer { offer: Some(o) } => Some(o),
            _ => None,
        }) {
            break o;
        }
        assert!(Instant::now() < deadline, "timed out waiting for href #t= offer");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(time_offer.at, crate::audio::AudioPoint { track: 0, position_ms: 12_500 });

    // 4. Single sync owner: opening ReaderSession for the same Readaloud clears AudioSession's offer
    //    and suppresses AudioSession pushes while ReaderSession owns sync.
    let reader = app.open_reader(book_id, crate::reader::tests::SCREEN, false).unwrap();
    let (_layout, page) = crate::reader::tests::laid_out(&reader);
    assert!(crate::reader::tests::present(&reader, &page));
    assert!(audio.drain().unwrap().contains(&crate::audio::AudioEvent::SyncOffer { offer: None }));

    let posts_before = state.lock_unpoisoned().posted.len();
    audio.playing(0, 40_000, 60_000).unwrap();
    let _ = audio.paused(0, 40_000, 60_000).unwrap();
    let sync_id = storyteller.sync_now().unwrap();
    loop {
        if storyteller
            .drain()
            .unwrap()
            .into_iter()
            .any(|e| matches!(e, StorytellerEvent::SyncNowDone { request_id, problem: None } if request_id == sync_id))
        {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        state.lock_unpoisoned().posted.len(),
        posts_before,
        "AudioSession must not POST while ReaderSession owns the same Readaloud"
    );

    reader.close_book().unwrap();
    crate::reader::tests::closed(&reader);
    audio.close_book().unwrap();
}
