//! The library object over a real scan. Shared fixtures live here, with the
//! tests of the object's lifecycle and drain.

mod actions;
mod collections;
mod details;
mod home;
mod import;
mod listing;

use std::fs::File;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

use verso_core::store::BookState;

use super::*;
use crate::error::SizeLimit;

pub(crate) struct TestWaker {
    pub(crate) woken: AtomicUsize,
}

impl TestWaker {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self { woken: AtomicUsize::new(0) })
    }
}

impl Waker for TestWaker {
    fn wake(&self) {
        self.woken.fetch_add(1, Ordering::SeqCst);
    }
}

pub(crate) fn wait_event(library: &Library, mut found: impl FnMut(&LibraryEvent) -> bool) -> Vec<LibraryEvent> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut all = Vec::new();
    loop {
        all.extend(library.drain().expect("drain"));
        if all.iter().any(&mut found) {
            return all;
        }
        assert!(Instant::now() < deadline, "timed out waiting for an event; got {all:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(crate) fn test_app(waker: Arc<TestWaker>) -> (tempfile::TempDir, Arc<crate::app::App>) {
    let dir = tempfile::tempdir().unwrap();
    let config = crate::app::AppConfig {
        files_dir: dir.path().join("files").display().to_string(),
        cache_dir: dir.path().join("cache").display().to_string(),
    };
    let app = crate::app::App::new(config, waker).unwrap();
    (dir, app)
}

fn fixture_book() -> File {
    fixture("reader.epub")
}

pub(crate) fn fixture(name: &str) -> File {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures").join(name);
    File::open(path).unwrap()
}

pub(crate) fn import_file(library: &Library, file: File, name: &str, mime: Option<&str>) -> (u64, Vec<LibraryEvent>) {
    use std::os::fd::IntoRawFd;
    let request = library.import(file.into_raw_fd(), name.to_owned(), mime.map(str::to_owned)).unwrap();
    let events = wait_event(library, |event| match event {
        LibraryEvent::Imported { request_id, .. } | LibraryEvent::ImportFailed { request_id, .. } => {
            *request_id == request
        }
        _ => false,
    });
    (request, events)
}

fn import_fixture(library: &Library, fixture_name: &str, name: &str) -> String {
    let (_request, events) = import_file(library, fixture(fixture_name), name, None);
    events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .expect("imported book")
}

fn test_state(position: &str, last_opened: u64, progress: u32) -> BookState {
    BookState { position: verso_core::document::Position(position.into()), last_opened, progress, ..Default::default() }
}

fn latest_home(events: &[LibraryEvent]) -> Option<HomeSnapshot> {
    events.iter().rev().find_map(|event| match event {
        LibraryEvent::Home { home } => Some(home.clone()),
        _ => None,
    })
}

/// Home once it matches, starting from `seen`: an action's own events may
/// already hold it, and earlier, partial Homes can come first.
fn settled_home(
    library: &Library,
    mut seen: Vec<LibraryEvent>,
    matches: impl Fn(&HomeSnapshot) -> bool,
) -> HomeSnapshot {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        seen.extend(library.drain().expect("drain"));
        let home = latest_home(&seen);
        if let Some(home) = home.as_ref().filter(|home| matches(home)) {
            return home.clone();
        }
        assert!(Instant::now() < deadline, "Home didn't settle; last {home:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn other_ids(home: &HomeSnapshot) -> Vec<String> {
    home.others.iter().map(|book| book.book.id.clone()).collect()
}

fn apply_action(
    library: &Library,
    action: BookAction,
    ids: &[String],
) -> (u64, Vec<LibraryEvent>, Option<BookActionError>) {
    let request = library.apply_book_action(action, ids.to_vec()).unwrap();
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::BookAction { request_id, .. } if *request_id == request),
    );
    let error = events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::BookAction { request_id, error, .. } if *request_id == request => Some(error.clone()),
            _ => None,
        })
        .flatten();
    (request, events, error)
}

fn request_details(library: &Library, id: String) -> BookDetails {
    let request = library.request_details(id, DetailsConsumer::Library).unwrap();
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::Details { request_id, .. } if *request_id == request),
    );
    events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::Details { details, .. } => Some(*details),
            _ => None,
        })
        .expect("details reply")
}

#[test]
fn a_cancelled_cover_posts_no_reply() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    // Cancelled before its job runs: the steps of `request_cover`, in a fixed order.
    library.covers.lock_unpoisoned().insert(1000);
    library.cancel_cover(1000).unwrap();
    library.jobs.send(LibraryJob::Cover { request_id: 1000, key: "gone".into(), small: false }).unwrap();
    let wanted = library.request_cover("wanted".into(), false).unwrap();
    let events =
        wait_event(&library, |event| matches!(event, LibraryEvent::Cover { request_id, .. } if *request_id == wanted));
    assert!(!events.iter().any(|event| matches!(event, LibraryEvent::Cover { request_id: 1000, .. })));
    assert!(library.covers.lock_unpoisoned().is_empty());
}

#[test]
fn stale_replies_never_reach_drain() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let lane = bridge::Lane::Snapshot;
    let cover =
        |id: u64, key: &str| LibraryEvent::Cover { request_id: id, key: key.to_owned(), png: None, small: false };
    let first = library.bridge.issue(lane);
    let second = library.bridge.issue(lane);
    assert!(!library.bridge.post(lane, first, cover(1, "old")));
    assert!(library.bridge.post(lane, second, cover(2, "new")));
    let events = library.drain().unwrap();
    assert!(events.contains(&cover(2, "new")), "{events:?}");
    assert!(!events.contains(&cover(1, "old")), "{events:?}");

    // A queued reply is dropped when a newer request takes the lane.
    let second = library.bridge.issue(lane);
    assert!(library.bridge.post(lane, second, cover(3, "stale")));
    assert!(!library.bridge.is_empty());
    let third = library.bridge.issue(lane);
    assert!(library.bridge.is_empty());
    assert!(!library.bridge.post(lane, second, cover(4, "older")));
    assert!(library.bridge.post(lane, third, cover(5, "latest")));
    let events = library.drain().unwrap();
    assert!(events.contains(&cover(5, "latest")), "{events:?}");
    assert!(
        !events.iter().any(|event| matches!(event, LibraryEvent::Cover { request_id, .. } if *request_id != 5)),
        "{events:?}"
    );
}

#[test]
fn reading_defers_library_snapshots_until_an_ordinary_drain() {
    use std::os::fd::IntoRawFd;

    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));

    let request = library.import(fixture_book().into_raw_fd(), "reading.epub".into(), None).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let imported = loop {
        let events = library.drain_while_reading().unwrap();
        assert!(!events.iter().any(|event| matches!(event, LibraryEvent::Snapshot { .. })), "{events:?}");
        if let Some(book) = events.into_iter().find_map(|event| match event {
            LibraryEvent::Imported { request_id, book } if request_id == request => Some(book),
            LibraryEvent::ImportFailed { error, .. } => panic!("{error}"),
            _ => None,
        }) {
            break book;
        }
        assert!(Instant::now() < deadline, "the import finished");
        std::thread::sleep(Duration::from_millis(5));
    };
    let events = library.drain().unwrap();
    assert!(
        events.iter().any(|event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == imported.id))),
        "ordinary drain catches up: {events:?}"
    );

    // Asking for the snapshot directly also catches up, and the event still follows.
    let _ = library.import(fixture("library2.epub").into_raw_fd(), "reading2.epub".into(), None).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let second = loop {
        let events = library.drain_while_reading().unwrap();
        assert!(!events.iter().any(|event| matches!(event, LibraryEvent::Snapshot { .. })), "{events:?}");
        if let Some(id) = events.into_iter().find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id),
            _ => None,
        }) {
            break id;
        }
        assert!(Instant::now() < deadline, "the second import finished");
        std::thread::sleep(Duration::from_millis(5));
    };
    let snapshot = library.snapshot().unwrap().unwrap();
    assert!(snapshot.books.iter().any(|book| book.id == second));
    let events = library.drain().unwrap();
    assert!(
        events.iter().any(|event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == second))),
        "{events:?}"
    );
}

#[test]
fn panic_inside_a_call_becomes_an_error_and_closes_the_object() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let error = app.panic_for_test().unwrap_err();
    assert!(matches!(error, MobileError::Panicked { .. }), "{error:?}");
    assert_eq!(app.settings().unwrap_err(), MobileError::Closed);
    let direct = bridge::call::<()>("test", || panic!("boom")).unwrap_err();
    assert!(matches!(&direct, MobileError::Panicked { message } if message == "boom"), "{direct:?}");
}

#[test]
fn a_panic_fails_only_its_call_and_the_app_keeps_its_one_library() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    let panicked = library.guarded::<()>("test", || panic!("a call died"));
    assert!(matches!(panicked, Err(MobileError::Panicked { .. })));
    // Another one would open beside its threads.
    assert!(Arc::ptr_eq(&library, &app.library().unwrap()));
    import_file(&library, fixture_book(), "Reader.epub", None);
}

fn gone(worker: LibraryWorker) -> impl Fn(&LibraryEvent) -> bool {
    move |event| *event == LibraryEvent::WorkerGone { worker }
}

/// Calls `request` until the dead thread refuses it.
fn wait_refused(mut request: impl FnMut() -> Result<u64, MobileError>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match request() {
            Ok(_) => assert!(Instant::now() < deadline, "a dead thread went on taking requests"),
            Err(error) => {
                assert!(matches!(error, MobileError::WorkerGone), "{error:?}");
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_dead_job_or_import_thread_is_started_again_once_its_death_was_drained() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    library.jobs.send(jobs::LibraryJob::Die).unwrap();
    wait_refused(|| library.request_collections());
    // The import thread lives on, and only the job thread is named.
    let (_, events) = import_file(&library, fixture_book(), "Reader.epub", None);
    assert!(events.iter().any(gone(LibraryWorker::Job)));
    assert!(!events.iter().any(gone(LibraryWorker::Import)));

    let answered = |request| move |event: &LibraryEvent| matches!(event, LibraryEvent::Collections { request_id, .. } if *request_id == request);
    let request = library.request_collections().unwrap();
    wait_event(&library, answered(request));

    // It dies again at once: no third thread until a rest.
    library.jobs.send(jobs::LibraryJob::Die).unwrap();
    wait_event(&library, gone(LibraryWorker::Job));
    assert!(matches!(library.request_collections(), Err(MobileError::WorkerGone)));

    library.import_jobs.send(jobs::ImportJob::Die).unwrap();
    wait_event(&library, gone(LibraryWorker::Import));
    // Answered by the new thread, which knows the book.
    let (_, events) = import_file(&library, fixture_book(), "Again.epub", None);
    let known =
        |event: &LibraryEvent| matches!(event, LibraryEvent::ImportFailed { error: ImportError::Duplicate { .. }, .. });
    assert!(events.iter().any(known), "{events:?}");
}

#[test]
fn a_cover_request_that_starts_the_job_thread_again_is_answered() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    library.jobs.send(jobs::LibraryJob::Die).unwrap();
    wait_event(&library, gone(LibraryWorker::Job));
    let cover = library.request_cover("none".into(), true).unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Cover { request_id, .. } if *request_id == cover));
}

#[test]
fn a_dead_core_worker_is_reported_once_and_started_again_by_the_next_request() {
    struct PanickingWork;
    impl verso_core::library::app_work::AppWork for PanickingWork {
        fn job(&self, _book: &verso_core::library::Book) {
            panic!("core worker died");
        }
        fn pass(
            &mut self,
            _interrupted: &dyn Fn() -> bool,
            _publish: &mut dyn FnMut(verso_core::library::app_work::Pictures),
        ) -> verso_core::library::app_work::Outcome {
            panic!("core worker died");
        }
        fn prepared(&self) -> usize {
            0
        }
    }
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker.clone());
    let worker = Worker::with_app(
        app.store.worker_clone(),
        app.paths.library_folders.clone(),
        Some(Box::new(PanickingWork)),
        bridge::core_waker(waker),
    );
    app.store.install_library_worker(&worker);
    let library = app.library().unwrap();
    wait_refused(|| library.rescan().map(|()| 0));
    // The other threads go on.
    let request = library.request_collections().unwrap();
    let mut events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Collections { request_id, .. } if *request_id == request),
    );
    events.extend(library.drain().unwrap());
    assert_eq!(events.iter().filter(|event| gone(LibraryWorker::Core)(event)).count(), 1);

    let (_, events) = import_file(&library, fixture_book(), "Reader.epub", None);
    let id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .expect("the core worker runs again");
    // The book is known once its snapshot was drained.
    let deadline = Instant::now() + Duration::from_secs(10);
    let request = loop {
        match library.delete(vec![id.clone()]) {
            Ok(request) => break request,
            Err(error) => assert!(Instant::now() < deadline, "{error:?}"),
        }
        std::thread::sleep(Duration::from_millis(5));
        library.drain().unwrap();
    };
    wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Deleted { request_id, deleted: 1, .. } if *request_id == request),
    );
}
