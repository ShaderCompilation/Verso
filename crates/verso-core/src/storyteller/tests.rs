//! Storyteller against a local server, and downloads into a real library.

use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::client::*;
use super::downloads::*;
use super::{Edition, StorytellerSource, is_uuid};
use crate::device::Waker;
use crate::library::format::AudioBooks;
use crate::library::intake::FREE_SPACE_RESERVE;
use crate::library::worker::Worker;
use crate::library::{Book, LibraryIndex};
use crate::lock::MutexExt;
use crate::net::test_server::{Gate, Reply, Server};
use crate::network::{Hold, Link, Network};
use crate::opds::client::ClientError;
use crate::store::Store;

const UUID: &str = "0b9f2a51-6c1e-4b7e-9d0a-3f1c2e4d5a6b";
const EPUB: &[u8] = include_bytes!("../../../verso/tests/fixtures/library2.epub");
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n picture";

fn login(server: &Server) -> Login {
    Login { address: server.base.clone(), token: "st_secret".into() }
}

fn json(body: serde_json::Value) -> Reply {
    Reply::Ok(body.to_string().into_bytes())
}

#[test]
fn typed_addresses_and_tokens_are_checked() {
    let cases = [
        (" HTTPS://books.test/ ", Ok("https://books.test")),
        ("http://10.0.0.2:8001/api/v2/", Ok("http://10.0.0.2:8001")),
        ("https://home.test/storyteller", Ok("https://home.test/storyteller")),
        ("", Err(AddressError::Empty)),
        ("books.test", Err(AddressError::Scheme)),
        ("https://", Err(AddressError::Scheme)),
        ("https://books test", Err(AddressError::Spaces)),
        ("https://me:pw@books.test", Err(AddressError::Login)),
        ("https:///", Err(AddressError::Invalid)),
        ("https://books.test?a=1", Err(AddressError::Invalid)),
        ("https://books.test\\x", Err(AddressError::Invalid)),
    ];
    for (typed, expected) in cases {
        assert_eq!(parse_address(typed), expected.map(str::to_owned), "{typed}");
    }
    assert_eq!(parse_token(" st_abc\n").as_deref(), Some("st_abc"));
    for bad in ["", "a b", "a\r\nX-Evil: 1", "naïve"] {
        assert_eq!(parse_token(bad), None, "{bad:?}");
    }
    assert!(is_uuid(UUID));
    for bad in ["", "../../../../etc/passwd", &UUID.replace('-', "/"), &format!("{UUID}/x")] {
        assert!(!is_uuid(bad), "{bad}");
    }
}

#[test]
fn a_password_buys_a_token_and_any_token_is_checked_by_listing() {
    let server = Server::answering(|r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/api/v2/token") if r.param("password").as_deref() == Some("p&w=1") => {
            json(serde_json::json!({"access_token": "session", "token_type": "bearer", "expires_in": null}))
        }
        ("POST", _) => Reply::Status(401),
        (_, "/api/v2/server/public") => json(serde_json::json!({"id": "server-7", "publicUrl": null})),
        (_, "/api/v2/books?limit=1") => match r.authorization.as_str() {
            // The book without a title is no reason to refuse a login.
            "Bearer session" | "Bearer st_full" => json(serde_json::json!([{"uuid": UUID, "title": ""}])),
            // Made on the server's page for reading only.
            "Bearer st_reading" => Reply::Status(403),
            _ => Reply::Status(401),
        },
        _ => Reply::Status(404),
    });
    let signed_in = sign_in(&server.base, "alice", "p&w=1").ok().unwrap();
    assert_eq!(signed_in.token, "session");
    let sent = server.request(0);
    assert_eq!((sent.param("usernameOrEmail").as_deref(), sent.path.as_str()), (Some("alice"), "/api/v2/token"));
    assert_eq!(Client::new(&signed_in).check(), Ok("server-7".into()));

    let refused = |e| Err::<(), _>(Error::Request(e));
    assert_eq!(sign_in(&server.base, "alice", "wrong").map(|_| ()), refused(ClientError::Login));
    let check =
        |token: &str| Client::new(&Login { address: server.base.clone(), token: token.into() }).check().map(|_| ());
    assert_eq!(check("st_full"), Ok(()));
    assert_eq!(check("st_reading"), refused(ClientError::Forbidden));
    assert_eq!(check("st_revoked"), refused(ClientError::Login));

    let old = Server::start(vec![("/api/v2/books?limit=1", Reply::Ok(b"[]".to_vec()))]);
    assert_eq!(Client::new(&login(&old)).check(), Ok(old.base.clone()), "an old server is known by its origin");
    let failing = Server::start(vec![
        ("/api/v2/books?limit=1", Reply::Ok(b"[]".to_vec())),
        ("/api/v2/server/public", Reply::Status(502)),
    ]);
    let failed = Client::new(&login(&failing)).check();
    assert_eq!(failed, refused(ClientError::Status(502)).map(|()| String::new()), "it may have an id");
}

#[test]
fn a_browser_sign_in_waits_for_the_page_and_its_answer() {
    let start = |code: &str| {
        let page = "https://evil.test/device";
        json(serde_json::json!({
            "device_code": "dev-secret", "user_code": code, "interval": 7, "expires_in": 900,
            "verification_uri": page, "verification_uri_complete": page,
        }))
    };
    let next = Arc::new(Mutex::new(start("ABCD-2345")));
    let served = next.clone();
    let server = Server::answering(move |_| served.lock_unpoisoned().clone());
    let sign_in = BrowserSignIn::start(&server.base).ok().unwrap();
    assert_eq!(sign_in.link(), server.url("/device?user_code=ABCD-2345"), "on the typed server");
    assert_eq!(sign_in.interval, Duration::from_secs(7));

    let check = |status, body: &str| {
        *next.lock_unpoisoned() = Reply::Answer(status, String::new(), body.as_bytes().to_vec());
        match sign_in.check() {
            Ok(BrowserAnswer::Waiting) => "waiting".to_owned(),
            Ok(BrowserAnswer::Approved(login)) => format!("{} at {}", login.token, login.address),
            Ok(BrowserAnswer::Denied) => "denied".to_owned(),
            Ok(BrowserAnswer::Expired) => "expired".to_owned(),
            Err(e) => e.kind(),
        }
    };
    assert_eq!(check(400, r#"{"error": "authorization_pending"}"#), "waiting");
    assert_eq!(check(400, r#"{"error": "slow_down"}"#), "waiting");
    assert_eq!(check(400, r#"{"error": "access_denied"}"#), "denied");
    assert_eq!(check(400, r#"{"error": "expired_token"}"#), "expired");
    assert_eq!(check(400, "proxy"), Error::Request(ClientError::Status(400)).kind());
    assert_eq!(check(200, "{}"), Error::Malformed.kind());
    assert_eq!(check(200, r#"{"access_token": "session"}"#), format!("session at {}", server.base));
    assert_eq!(server.paths()[..2], ["/api/v2/device/start", "/api/v2/device/token"]);

    for (reply, expected) in [
        (Reply::Status(404), Error::Request(ClientError::NotFound)),
        (Reply::Redirect("https://evil.test/".into()), Error::Elsewhere),
        (start("A&next=https://evil.test"), Error::Malformed),
        (start(""), Error::Malformed),
    ] {
        *next.lock_unpoisoned() = reply;
        assert_eq!(BrowserSignIn::start(&server.base).err(), Some(expected));
    }
}

#[test]
fn nothing_secret_follows_a_redirect_elsewhere() {
    let other = Server::answering(|_| Reply::Ok(PNG.to_vec()));
    let elsewhere = other.url("/x");
    let server = Server::answering(move |r| match r.path.as_str() {
        path if path.ends_with("/cover?w=300&h=300") => {
            Reply::Answer(307, "Location: /api/v2/images/abc?s=300\r\n".into(), Vec::new())
        }
        "/api/v2/images/abc?s=300" => Reply::Ok(PNG.to_vec()),
        "/api/v2/token" => Reply::Answer(307, format!("Location: {elsewhere}\r\n"), Vec::new()),
        _ => Reply::Redirect(elsewhere.clone()),
    });
    let client = Client::new(&login(&server));
    assert_eq!(client.cover(UUID, false, 300).as_deref(), Ok(PNG));
    assert_eq!(server.request(1).authorization, "Bearer st_secret", "sent again within the server");

    assert_eq!(client.cover(UUID, true, 300), Err(Error::Elsewhere));
    assert_eq!(client.books(), Err(Error::Elsewhere));
    assert_eq!(sign_in(&server.base, "alice", "pw").map(|_| ()), Err(Error::Elsewhere));
    let file = tempfile::NamedTempFile::new().unwrap();
    let saved = client.save(UUID, Edition::Ebook, file.path(), 1000, &mut |_, _| true, &mut |_| true).map(|a| a.status);
    assert_eq!(saved, Err(Error::Elsewhere));
    assert_eq!(other.paths(), [""; 0], "the other host is never asked");
}

#[test]
fn a_catalogue_is_bounded_and_read_leniently() {
    let catalog = Arc::new(Mutex::new(Reply::Status(500)));
    let served = catalog.clone();
    let server = Server::answering(move |_| served.lock_unpoisoned().clone());
    let client = Client::new(&login(&server));
    let books = |reply| {
        *catalog.lock_unpoisoned() = reply;
        client.books()
    };

    let cover = "ab".repeat(32);
    let read = books(json(serde_json::json!([
        {
            "uuid": UUID, "title": " Dune ", "subtitle": null, "language": "en",
            "authors": [{"name": "Frank Herbert"}, {"name": 7}], "narrators": "nobody",
            "series": [{"name": "Dune", "position": 1.5}],
            "ebook": {"filepath": "/b/d.epub", "missing": 0, "fileSize": 1000, "cover": {"sha256": cover}},
            "audiobook": {"filepath": "/b/d", "missing": true},
            "readaloud": {"filepath": null, "missing": false, "status": "QUEUED"},
            "from_the_future": {}
        },
        {"uuid": "../../evil", "title": "Evil"},
        {"uuid": UUID},
        7
    ])))
    .unwrap();
    let ebook = CatalogEdition { size: Some(1000), duration_ms: None, cover: Some(cover) };
    let expected = CatalogBook {
        uuid: UUID.into(),
        title: "Dune".into(),
        subtitle: None,
        description: None,
        language: Some("en".into()),
        authors: vec!["Frank Herbert".into()],
        narrators: vec![],
        series: vec![CatalogSeries { name: "Dune".into(), position: Some(1.5) }],
        ebook: Some(ebook),
        audiobook: None,
        readaloud: None,
    };
    assert_eq!(read, [expected]);
    assert_eq!(books(Reply::Ok(b"[]".to_vec())), Ok(vec![]));

    for malformed in ["<html>Sign in</html>", "{\"message\": \"hi\"}", "[{}]", "[", "[] []"] {
        assert_eq!(books(Reply::Ok(malformed.into())), Err(Error::Malformed), "{malformed}");
    }
    let spaces = vec![b' '; MAX_CATALOG_BYTES as usize + 1];
    let too_large = |limit| Error::from(crate::net::FetchError::TooLarge(limit));
    assert_eq!(books(Reply::Gzip(spaces)), Err(too_large(MAX_CATALOG_BYTES)), "counted unpacked");

    let cover = |reply| {
        *catalog.lock_unpoisoned() = reply;
        client.cover(UUID, false, 0).map(|_| ())
    };
    let large = [PNG, &vec![0; MAX_COVER_BYTES as usize]].concat();
    assert_eq!(cover(Reply::Chunked(large)), Err(too_large(MAX_COVER_BYTES)));
    assert_eq!(cover(Reply::Ok(b"<html>".to_vec())), Err(Error::Malformed));
    let asked = server.paths().len();
    assert_eq!(client.cover("../../v2/token", false, 0), Err(Error::Malformed));
    assert_eq!(server.paths().len(), asked);
}

struct Online(Arc<Mutex<Link>>);

impl Network for Online {
    fn link(&self) -> anyhow::Result<Link> {
        Ok(*self.0.lock_unpoisoned())
    }
    fn auto_hold(&self, _: &'static str) -> Option<Hold> {
        None
    }
}

/// A library that downloads from a server whose files a test sets, by edition.
struct Bench {
    dir: tempfile::TempDir,
    books: PathBuf,
    store: Store,
    worker: Worker,
    server: Server,
    files: Arc<Mutex<HashMap<&'static str, Reply>>>,
    /// What an answer waits for before its first byte.
    held: Arc<Mutex<Option<Arc<Gate>>>>,
    free: Arc<AtomicU64>,
    link: Arc<Mutex<Link>>,
    downloads: Arc<Downloads>,
    _audio: AudioBooks,
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let books = crate::disk::real(dir.path()).unwrap().join("books");
        std::fs::create_dir_all(&books).unwrap();
        let store = Store::at(dir.path().join("data"));
        store.edit_config(|c| c.library_folders = vec![books.clone()]);
        let free = Arc::new(AtomicU64::new(1 << 40));
        let space = free.clone();
        store.with_space_free(Arc::new(move |_| Ok(space.load(Ordering::Relaxed))));
        let audio = AudioBooks::register();
        let worker = store.library_worker_with(Waker::new(|| {}), || None);
        settle(&worker);
        let files: Arc<Mutex<HashMap<&str, Reply>>> = Arc::default();
        let held: Arc<Mutex<Option<Arc<Gate>>>> = Arc::default();
        let (served, hold) = (files.clone(), held.clone());
        let server = Server::answering(move |r| {
            let edition = r.param("format").unwrap_or_default();
            assert_eq!(
                (r.path.as_str(), r.authorization.as_str()),
                (format!("/api/v2/books/{UUID}/files?format={edition}").as_str(), "Bearer st_secret")
            );
            let gate = hold.lock_unpoisoned().clone();
            if let Some(gate) = gate {
                gate.wait();
            }
            served.lock_unpoisoned().get(edition.as_str()).cloned().unwrap_or(Reply::Status(404))
        });
        let link = Arc::new(Mutex::new(Link::Connected));
        let downloads = Downloads::new(&store, Arc::new(Online(link.clone())), Waker::new(|| {}));
        Self { dir, books, store, worker, server, files, held, free, link, downloads, _audio: audio }
    }

    fn serve(&self, edition: &'static str, reply: Reply) {
        self.files.lock_unpoisoned().insert(edition, reply);
    }

    fn start(&self, edition: Edition, title: &str) -> u64 {
        self.start_sized(edition, title, None)
    }

    fn start_sized(&self, edition: Edition, title: &str, size: Option<u64>) -> u64 {
        let source = StorytellerSource { server_id: "server-7".into(), book_uuid: UUID.into(), edition };
        let download = Download { source, title: title.into(), author: "Ann Author".into(), size };
        self.downloads.download(download, login(&self.server)).unwrap()
    }

    /// Waits until `what` is so.
    fn until(&self, what: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !what(self) {
            assert!(Instant::now() < deadline, "{:?} {:?}", self.downloads.running(), self.on_storage());
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn wait(&self, id: u64) -> Result<Option<String>, DownloadError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let done = self.downloads.take_done();
            if let [done] = &done[..] {
                assert_eq!(done.id, id);
                return done.result.clone();
            }
            assert!(done.is_empty() && Instant::now() < deadline, "{done:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn download(&self, edition: Edition, title: &str) -> Result<Option<String>, DownloadError> {
        self.wait(self.start(edition, title))
    }

    /// Everything in the books folder, hidden files too, and its library books.
    fn on_storage(&self) -> Vec<String> {
        let mut found = Vec::new();
        let mut folders = vec![self.books.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    found.push(path.strip_prefix(&self.books).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        found.sort();
        found
    }

    fn book(&self, id: &str) -> Book {
        self.worker.current().books.iter().find(|b| b.id == id).unwrap().clone()
    }

    fn rescan(&self) -> Arc<LibraryIndex> {
        let pass = self.worker.rescan();
        // An earlier pass may still tell its end.
        self.until(|bench| bench.worker.take_status().is_some_and(|status| !status.working && status.rescan >= pass));
        self.worker.current()
    }
}

fn settle(worker: &Worker) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while worker.take_status().is_none_or(|status| status.working) {
        assert!(Instant::now() < deadline, "the scan didn't end");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// An untagged MP3 of about 6 s. `salt` makes its bytes its own.
fn mp3(salt: u8) -> Vec<u8> {
    let frame = [&[0xff, 0xfb, 0x90, 0][..], &[0; 412], &[salt]].concat();
    frame.repeat(230)
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in entries {
        zip.start_file(*name, stored).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn a_downloaded_book_is_marked_with_its_source_and_kept_once() {
    let bench = Bench::new();
    let evil = "Content-Disposition: attachment; filename=\"../../evil.epub\"\r\n";
    bench.serve("ebook", Reply::Answer(200, evil.into(), EPUB.to_vec()));
    let id = bench.download(Edition::Ebook, "../../Quiet: a/book").unwrap().unwrap();
    let book = bench.book(&id);
    let source = StorytellerSource { server_id: "server-7".into(), book_uuid: UUID.into(), edition: Edition::Ebook };
    assert_eq!(book.storyteller, Some(source.clone()));
    assert_eq!(book.metadata.title, "Quiet & Calm");
    assert_eq!(bench.on_storage(), ["storyteller/Quiet_ a book - Ann Author.epub"], "named here, inside the folder");

    // The bytes are the library's own already: no second file.
    let again = bench.download(Edition::Ebook, "Another name").unwrap().unwrap();
    assert_eq!((again.as_str(), bench.on_storage().len()), (id.as_str(), 1));

    // Its source stays through a rename outside the app, on its identity.
    std::fs::rename(&book.path, bench.books.join("Moved.epub")).unwrap();
    let index = bench.rescan();
    let moved = index.books.iter().find(|b| b.available).unwrap();
    assert_eq!((&moved.id, &moved.storyteller), (&id, &Some(source)));
    assert_eq!(moved.path, bench.books.join("Moved.epub"));

    // Also when saving stopped meanwhile, and it can't be marked again.
    let gate = Gate::new();
    bench.serve("ebook", Reply::Gated(EPUB.to_vec(), 1000, gate.clone()));
    let last = bench.start(Edition::Ebook, "Late");
    bench.until(|bench| matches!(bench.downloads.running()[0].step, Step::Downloading { .. }));
    bench.store.freeze();
    gate.open();
    assert_eq!((bench.wait(last), bench.on_storage()), (Ok(Some(id)), vec!["Moved.epub".to_owned()]));
}

#[test]
fn an_audiobook_of_several_files_is_one_book_of_the_scan_too() {
    let bench = Bench::new();
    let (one, two) = (mp3(1), mp3(2));
    let tracks = zip(&[
        ("Disc 1/01.mp3", &one),
        ("Disc 2/01.MP3", &two),
        ("Disc 1/._01.mp3", b"mac"),
        ("notes.txt", b"hi"),
        ("Cover.jpg", b"jpg"),
    ]);
    bench.serve("audiobook", Reply::Ok(tracks));
    let id = bench.download(Edition::Audiobook, "Dune").unwrap().unwrap();
    let folder = "storyteller/Dune - Ann Author";
    let files = ["Disc 1 - 01.mp3", "Disc 2 - 01.mp3", "cover.jpg"].map(|name| format!("{folder}/{name}"));
    assert_eq!(bench.on_storage(), files, "and neither the ZIP nor the hidden folder");
    let book = bench.book(&id);
    assert_eq!((&book.path, book.metadata.title.as_str()), (&bench.books.join(folder), "Dune - Ann Author"));
    assert_eq!(book.audio.as_ref().unwrap().tracks.len(), 2);

    let index = bench.rescan();
    let shown: Vec<_> = index.books.iter().filter(|b| b.available).collect();
    assert_eq!(shown.len(), 1);
    assert_eq!((&shown[0].id, &shown[0].storyteller), (&id, &book.storyteller));
    assert_eq!(shown[0].fingerprint, book.fingerprint);

    // One file comes as it is. Beside another it would make one book with it.
    bench.serve("audiobook", Reply::Answer(200, "Content-Type: audio/mpeg\r\n".into(), mp3(3)));
    let single = bench.download(Edition::Audiobook, "Emma").unwrap().unwrap();
    let path = bench.books.join("storyteller/Emma - Ann Author/Emma - Ann Author.mp3");
    assert_eq!(bench.book(&single).path, path);
}

#[test]
fn every_track_of_an_archive_is_kept_under_a_name_the_scan_takes_or_none_is() {
    let bench = Bench::new();
    let (one, two) = (mp3(1), mp3(2));
    let long = "Глава с очень длинным названием ".repeat(4);
    let (first, second) = (format!("{long}/{long}1.mp3"), format!("{long}/{long}2.mp3"));
    for (title, names, expected) in [
        // Cut, both would be one name, without the number that orders them.
        ("Long", [first.as_str(), second.as_str()], ["0001 - ", "0002 - "]),
        ("Same", ["a/01.mp3", "a - 01.mp3"], ["0001 - 01.mp3", "0002 - a - 01.mp3"]),
        // MP4 by what the server takes for audio; the content isn't looked at here.
        ("Kinds", ["1.OGA", "2.mp4"], ["1.ogg", "2.m4a"]),
    ] {
        bench.serve("audiobook", Reply::Ok(zip(&[(names[0], &one), (names[1], &two)])));
        let id = bench.download(Edition::Audiobook, title).unwrap().unwrap();
        let book = bench.book(&id);
        let tracks: Vec<_> = book.audio.as_ref().unwrap().tracks.iter().map(|t| t.file.name.as_str()).collect();
        assert!(tracks.len() == 2 && tracks.iter().zip(expected).all(|(t, e)| t.starts_with(e)), "{tracks:?}");
        std::fs::remove_dir_all(&book.path).unwrap();
        bench.rescan();
    }

    for body in [zip(&[("01.mp3", &one), ("02.mp3", &two), ("03.wav", b"RIFF")]), b"RIFF....WAVEfmt ....".to_vec()] {
        let named = "Content-Disposition: attachment; filename=\"Dune.wav\"\r\n";
        bench.serve("audiobook", Reply::Answer(200, named.into(), body));
        let result = bench.download(Edition::Audiobook, "Dune");
        assert!(matches!(result, Err(DownloadError::Unsupported(_))), "{result:?}");
    }
    assert_eq!(bench.on_storage(), [""; 0]);
}

#[test]
fn a_bad_archive_or_answer_leaves_nothing_behind() {
    let bench = Bench::new();
    let (one, two) = (mp3(1), mp3(2));
    let zips = [
        zip(&[("01.mp3", &one), ("../../02.mp3", &two)]),
        zip(&[("01.mp3", &one), ("/tmp/02.mp3", &two)]),
        zip(&[("01.mp3", &one), ("a\\..\\02.mp3", &two)]),
        zip(&[("notes.txt", b"hi")]),
        zip(&[("01.mp3", &one), ("02.mp3", &two)])[..5000].to_vec(),
        b"<html>Sign in</html>".to_vec(),
    ];
    for (i, body) in zips.into_iter().enumerate() {
        bench.serve("audiobook", Reply::Ok(body));
        let result = bench.download(Edition::Audiobook, "Dune");
        assert!(matches!(result, Err(DownloadError::Invalid(_))), "{i}: {result:?}");
    }
    bench.serve("readaloud", Reply::Ok(b"<html>Sign in</html>".to_vec()));
    let result = bench.download(Edition::Readaloud, "Dune");
    assert!(matches!(result, Err(DownloadError::Invalid(_))), "{result:?}");
    bench.serve("ebook", Reply::Status(401));
    let refused = Err(DownloadError::Server(Error::Request(ClientError::Login)));
    assert_eq!(bench.download(Edition::Ebook, "Dune"), refused);
    assert_eq!(bench.on_storage(), [""; 0]);
    assert!(!bench.dir.path().join("02.mp3").exists());

    let source = |uuid: &str| StorytellerSource {
        server_id: "server-7".into(),
        book_uuid: uuid.into(),
        edition: Edition::Ebook,
    };
    let asked = bench.server.paths().len();
    let bad = Download { source: source("../../evil"), title: "x".into(), author: String::new(), size: None };
    assert_eq!(bench.downloads.download(bad, login(&bench.server)), Err(Refused::BadBook));
    assert_eq!(bench.server.paths().len(), asked);
}

#[test]
fn a_book_in_one_file_may_be_as_large_as_one_of_many() {
    let bench = Bench::new();
    bench.serve("readaloud", Reply::Ok(EPUB.to_vec()));
    let largest = crate::library::intake::MAX_EPUB_BYTES;
    let over = bench.start_sized(Edition::Readaloud, "Dune", Some(largest + 1));
    assert_eq!(bench.wait(over), Err(DownloadError::TooLarge));
    let id = bench.start_sized(Edition::Readaloud, "Dune", Some(largest));
    assert!(matches!(bench.wait(id), Ok(Some(_))));
}

#[test]
fn each_download_ends_once_also_when_cancelled_or_out_of_room() {
    let bench = Bench::new();
    let gate = Gate::new();
    bench.serve("ebook", Reply::Gated(EPUB.to_vec(), 1000, gate.clone()));
    let running = bench.start(Edition::Ebook, "One");
    let waiting = bench.start(Edition::Readaloud, "Two");
    let ebook = bench.downloads.running()[0].source.clone();
    let twice = Download { source: ebook, title: "One".into(), author: String::new(), size: None };
    assert_eq!(bench.downloads.download(twice, login(&bench.server)), Err(Refused::AlreadyQueued));
    let step = Step::Downloading { done: 1000, total: None };
    bench.until(|bench| bench.downloads.running()[0].step == step);
    bench.downloads.cancel(waiting);
    assert_eq!(bench.wait(waiting), Err(DownloadError::Cancelled), "without waiting its turn");
    // Nor for the server, whose next byte may take minutes; the queue goes on.
    let next = bench.start(Edition::Audiobook, "Three");
    *bench.held.lock_unpoisoned() = Some(gate.clone());
    bench.downloads.cancel(running);
    assert_eq!(bench.wait(running), Err(DownloadError::Cancelled));
    bench.until(|bench| bench.server.paths().iter().any(|path| path.ends_with("audiobook")));
    bench.downloads.cancel_all();
    assert_eq!(bench.wait(next), Err(DownloadError::Cancelled));
    assert_eq!(bench.downloads.running(), []);
    gate.open();
    *bench.held.lock_unpoisoned() = None;
    bench.until(|bench| bench.on_storage().is_empty());
    assert_eq!(bench.downloads.take_done(), [], "the threads left behind tell nothing more");

    bench.serve("ebook", Reply::Ok(EPUB.to_vec()));
    bench.free.store(FREE_SPACE_RESERVE + EPUB.len() as u64 - 1, Ordering::Relaxed);
    assert_eq!(bench.download(Edition::Ebook, "One"), Err(DownloadError::SpaceFull));
    // A ZIP needs its size twice, which shows at its first bytes.
    let (tracks, gate) = (zip(&[("1.mp3", &mp3(1)), ("2.mp3", &mp3(2))]), Gate::new());
    let size = tracks.len() as u64;
    bench.free.store(FREE_SPACE_RESERVE + size * 3 / 2, Ordering::Relaxed);
    bench.serve("audiobook", Reply::Gated(tracks, 1000, gate));
    let large = bench.start_sized(Edition::Audiobook, "Large", Some(size));
    assert_eq!(bench.wait(large), Err(DownloadError::SpaceFull));
    *bench.link.lock_unpoisoned() = Link::Off;
    bench.free.store(1 << 40, Ordering::Relaxed);
    let offline = Err(DownloadError::Unreached(crate::network::Unreached::Off));
    assert_eq!(bench.download(Edition::Ebook, "One"), offline);
    *bench.link.lock_unpoisoned() = Link::Connected;
    let asked = bench.server.paths().len();
    bench.store.freeze();
    assert_eq!(bench.download(Edition::Ebook, "One"), Err(DownloadError::Frozen));
    assert_eq!((bench.server.paths().len(), bench.on_storage()), (asked, vec![]));
}

#[test]
fn no_error_or_log_text_has_an_address_or_token() {
    let secret = "https://books.test/st_secret";
    for error in [
        crate::net::FetchError::Insecure(secret.into()),
        crate::net::FetchError::Other(secret.into()),
        crate::net::FetchError::Unreachable(secret.into()),
        crate::net::FetchError::Tls(secret.into()),
    ] {
        let error = Error::from(error);
        let download = DownloadError::from(error.clone());
        for text in [format!("{error:?}"), error.kind(), format!("{download:?}"), download.kind()] {
            assert!(!text.contains("books.test") && !text.contains("st_secret"), "{text}");
        }
    }
}
