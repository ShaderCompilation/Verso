//! Persisted grants and identity across app and library worker lifetimes.
use super::*;
use crate::library::tests::{TestWaker, test_app, wait_event};
use crate::{
    App, AppConfig, BookAction, BookItem, HomeSnapshot, Library, LibraryBrowse, LibraryEvent, LibraryGroupSort,
    LibraryQuery, LibraryQuerySource, LibrarySort, MobileError, SizeLimit,
};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::os::fd::IntoRawFd;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};
use verso_core::library::{Book, Cover};

#[derive(Default)]
struct Provider {
    revoked: Mutex<HashSet<String>>,
    opens: AtomicUsize,
    replacement: std::sync::atomic::AtomicBool,
    /// Dates that differ from the listed ones.
    touched: Mutex<HashMap<String, Option<u64>>>,
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures").join(name)
}
impl BookSource for Provider {
    fn open_book(&self, tree: String, id: String) -> i32 {
        self.opens.fetch_add(1, Ordering::SeqCst);
        if self.revoked.lock_unpoisoned().contains(&tree) {
            return -libc::EACCES;
        }
        let name = if id == "moved" && self.replacement.load(Ordering::SeqCst) { "images.epub" } else { "reader.epub" };
        File::open(fixture(name)).unwrap().into_raw_fd()
    }
    fn modified_ms(&self, _: String, id: String) -> Option<u64> {
        self.touched.lock_unpoisoned().get(&id).copied().unwrap_or(Some(500))
    }
    fn root_document(&self, _: String) -> ProviderDocumentReply {
        ProviderDocumentReply { document: None, problem: Some(ProviderProblem::Unsupported) }
    }
    fn document_children(&self, _: String, _: String) -> ProviderListing {
        ProviderListing { documents: Vec::new(), problem: Some(ProviderProblem::Unsupported) }
    }
    fn create_folder(&self, _: String, _: String, _: String) -> ProviderMutation {
        ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) }
    }
    fn rename_document(&self, _: String, _: String, _: String) -> ProviderMutation {
        ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) }
    }
    fn delete_original_book(&self, _: String, _: crate::ProviderDocument) -> crate::ProviderMutation {
        unreachable!()
    }
    fn move_document(&self, _: String, _: String, _: String, _: String) -> ProviderMutation {
        ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) }
    }
}

fn doc(id: &str, name: &str) -> LinkedDocument {
    LinkedDocument {
        id: id.into(),
        folders: vec!["現代".into()],
        name: name.into(),
        size: Some(fixture("reader.epub").metadata().unwrap().len()),
        modified_ms: Some(500),
        mime_type: None,
    }
}
fn listing(root: &str, documents: Vec<LinkedDocument>) -> LinkedListing {
    LinkedListing {
        directories: vec![vec![]],
        folder: LinkedFolder {
            uri: format!("content://books/tree/{root}"),
            authority: "books".into(),
            label: root.into(),
        },
        complete: true,
        documents,
    }
}
/// Waits until no linked book is left by name only.
fn read(library: &Library) {
    until("every book read", || !library.worker().current().books.iter().any(|b| b.available && b.metadata_pending));
}
fn until(what: &str, done: impl Fn() -> bool) {
    let asked = Instant::now();
    while !done() {
        assert!(asked.elapsed() < Duration::from_secs(10), "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn linked_book(library: &Library, authority: &str, id: &str) -> Option<BookItem> {
    let request = library.linked_book_for(authority.into(), id.into()).unwrap();
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::LinkedBook { request_id, .. } if *request_id == request),
    );
    events.into_iter().find_map(|event| match event {
        LibraryEvent::LinkedBook { request_id, book } if request_id == request => Some(book).flatten(),
        _ => None,
    })
}

fn check_linked(library: &Library, id: &str) -> crate::library::LinkedBookCheck {
    let request = library.check_linked_book(id.into()).unwrap();
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::LinkedCheck { request_id, .. } if *request_id == request),
    );
    events
        .into_iter()
        .find_map(|event| match event {
            LibraryEvent::LinkedCheck { request_id, check } if request_id == request => Some(check),
            _ => None,
        })
        .unwrap()
}

fn update(library: &Library, listings: Vec<LinkedListing>) -> Vec<Book> {
    let request = library.reconcile_links(listings, false).unwrap();
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::Linked { request_id, .. } | LibraryEvent::ImportFailed { request_id, .. } if *request_id == request),
    );
    read(library);
    let index = library.worker().current();
    events
        .into_iter()
        .find_map(|event| match event {
            LibraryEvent::Linked { request_id, books, .. } if request_id == request => Some(
                books.into_iter().map(|item| index.books.iter().find(|b| b.id == item.id).unwrap().clone()).collect(),
            ),
            LibraryEvent::ImportFailed { error, .. } => panic!("{error}"),
            _ => None,
        })
        .unwrap()
}

#[test]
fn overlapping_grants_reconnect_and_legacy_deletes_leave_managed_and_linked_books_intact() {
    let (dir, app) = test_app(TestWaker::new());
    let managed = dir.path().join("files/books/reader.epub");
    std::fs::copy(fixture("reader.epub"), &managed).unwrap();
    let provider = Arc::new(Provider::default());
    let library = app.library().unwrap();
    wait_event(&library, |e| matches!(e,LibraryEvent::Snapshot{snapshot} if snapshot.books.len()==1));
    let original = library.worker().current().books[0].id.clone();
    app.set_book_source(Some(provider.clone())).unwrap();
    let document = doc("opaque/42", "reader.epub");
    let roots = vec![listing("parent", vec![document.clone()]), listing("child", vec![document.clone()])];
    let added = update(&library, roots.clone());
    assert_eq!(added.len(), 1);
    let linked = &added[0];
    assert_ne!(linked.id, original);
    let items: Vec<BookItem> = library.worker().current().books.iter().map(BookItem::from).collect();
    assert!(!items.iter().find(|b| b.id == original).unwrap().linked);
    assert!(items.iter().find(|b| b.id == linked.id).unwrap().linked);
    let both: Vec<_> = roots.iter().map(|listing| listing.folder.clone()).collect();
    assert_eq!(library.linked_folders_of(linked.id.clone()).unwrap(), both);
    assert!(library.linked_folders_of(original.clone()).unwrap().is_empty());
    assert!(matches!(library.delete(vec![original.clone(), linked.id.clone()]), Err(MobileError::InvalidInput { .. })));
    assert!(matches!(
        library.delete_folder(linked.path.parent().unwrap().display().to_string()),
        Err(MobileError::InvalidInput { .. })
    ));
    assert!(managed.is_file());
    provider.revoked.lock_unpoisoned().insert(roots[0].folder.uri.clone());
    assert!(source::open(&linked.path).is_ok());
    provider.revoked.lock_unpoisoned().insert(roots[1].folder.uri.clone());
    let partial = roots
        .iter()
        .cloned()
        .map(|mut listing| {
            listing.documents.clear();
            listing.complete = false;
            listing
        })
        .collect();
    update(&library, partial);
    assert_eq!(source::open(&linked.path).err().unwrap().kind(), io::ErrorKind::PermissionDenied);
    drop(library);
    drop(app);
    assert!(source::open(&linked.path).is_err());
    let app = App::new(
        AppConfig {
            files_dir: dir.path().join("files").display().to_string(),
            cache_dir: dir.path().join("cache").display().to_string(),
        },
        TestWaker::new(),
    )
    .unwrap();
    provider.revoked.lock_unpoisoned().clear();
    app.set_book_source(Some(provider.clone())).unwrap();
    let library = app.library().unwrap();
    wait_event(
        &library,
        |e| matches!(e, LibraryEvent::Snapshot { snapshot } if !snapshot.partial && snapshot.books.len()==2),
    );
    assert!(source::open(&linked.path).is_ok());
    assert_eq!(library.linked_folders().unwrap().len(), 2);
    let current = library.worker().current();
    for id in [&original, &linked.id] {
        assert!(current.books.iter().any(|b| b.available && &b.id == id));
    }
    let before = provider.opens.load(Ordering::SeqCst);
    assert_eq!(update(&library, roots)[0].id, linked.id);
    assert_eq!(provider.opens.load(Ordering::SeqCst), before);
}

#[test]
fn same_name_and_content_stay_distinct_while_moves_keep_both_ids_and_replacements_get_new_ones() {
    let (_dir, app) = test_app(TestWaker::new());
    let provider = Arc::new(Provider::default());
    app.set_book_source(Some(provider.clone())).unwrap();
    let library = app.library().unwrap();
    let first = update(&library, vec![listing("a", vec![doc("first", "before.epub")])]).remove(0);
    let moved = update(&library, vec![listing("b", vec![doc("moved", "after.epub")]), listing("a", vec![])]).remove(0);
    assert_eq!((&first.id, &first.annotation_id), (&moved.id, &moved.annotation_id));
    let mut duplicate = listing("b", vec![doc("moved", "after.epub"), doc("second", "after.epub")]);
    let copies = update(&library, vec![duplicate.clone()]);
    assert_eq!(copies[0].path.file_name(), copies[1].path.file_name());
    assert_ne!(copies[0].path, copies[1].path);
    assert_ne!(copies[0].id, copies[1].id);
    assert_ne!(copies[0].annotation_id, copies[1].annotation_id);
    assert_eq!(copies[0].fingerprint, copies[1].fingerprint);
    duplicate.documents[0].name = "renamed.epub".into();
    let renamed = update(&library, vec![duplicate.clone()]);
    assert_eq!(renamed[0].id, first.id);
    provider.replacement.store(true, Ordering::SeqCst);
    duplicate.documents[0].modified_ms = None;
    duplicate.documents[0].size = None;
    let replaced = update(&library, vec![duplicate]);
    assert_ne!(replaced[0].id, first.id);
    assert_ne!(replaced[0].annotation_id, first.annotation_id);
    assert_eq!(replaced[1].id, copies[1].id);
    assert_eq!(replaced[0].stamp.size, fixture("images.epub").metadata().unwrap().len());
    assert!(!library.worker().current().books.iter().find(|b| b.id == first.id).unwrap().available);
}

#[test]
fn an_incoming_document_resolves_to_its_linked_book_by_identity_not_name() {
    let (_dir, app) = test_app(TestWaker::new());
    let provider = Arc::new(Provider::default());
    app.set_book_source(Some(provider)).unwrap();
    let library = app.library().unwrap();
    let books = update(&library, vec![listing("a", vec![doc("first", "same.epub"), doc("second", "same.epub")])]);
    assert_eq!(books.len(), 2);
    assert_eq!(books[0].path.file_name(), books[1].path.file_name());
    let first = linked_book(&library, "books", "first").unwrap();
    let second = linked_book(&library, "books", "second").unwrap();
    assert_ne!(first.id, second.id);
    assert_eq!((&first.id, &second.id), (&books[0].id, &books[1].id));
    assert!(linked_book(&library, "books", "missing").is_none());
}

#[test]
fn checking_a_linked_book_reports_a_lost_folder_or_a_changed_file() {
    let (_dir, app) = test_app(TestWaker::new());
    let provider = Arc::new(Provider::default());
    app.set_book_source(Some(provider.clone())).unwrap();
    let library = app.library().unwrap();
    let root = listing("a", vec![doc("first", "reader.epub")]);
    let book = update(&library, vec![root.clone()]).remove(0);
    assert_eq!(check_linked(&library, &book.id), crate::library::LinkedBookCheck::Open);

    provider.touched.lock_unpoisoned().insert("first".into(), Some(900));
    assert_eq!(
        check_linked(&library, &book.id),
        crate::library::LinkedBookCheck::Changed { folders: vec![root.folder.clone()] }
    );

    provider.touched.lock_unpoisoned().insert("first".into(), Some(500));
    provider.revoked.lock_unpoisoned().insert(root.folder.uri.clone());
    assert_eq!(
        check_linked(&library, &book.id),
        crate::library::LinkedBookCheck::LostAccess { folder: Some(root.folder.clone()) }
    );
}

#[test]
fn an_identical_import_matches_a_linked_book_by_content() {
    let (_dir, app) = test_app(TestWaker::new());
    let provider = Arc::new(Provider::default());
    app.set_book_source(Some(provider.clone())).unwrap();
    let library = app.library().unwrap();
    let root = listing("a", vec![doc("only", "linked.epub")]);
    let linked = update(&library, vec![root.clone()]).remove(0);
    let request =
        library.import(File::open(fixture("reader.epub")).unwrap().into_raw_fd(), "other.epub".into(), None).unwrap();
    let events = wait_event(&library, |event| match event {
        LibraryEvent::Imported { request_id, .. } | LibraryEvent::ImportFailed { request_id, .. } => {
            *request_id == request
        }
        _ => false,
    });
    assert!(
        events.iter().any(|event| matches!(
            event,
            LibraryEvent::ImportFailed { request_id, error: ImportError::Duplicate { book_id } }
                if *request_id == request && *book_id == linked.id
        )),
        "{events:?}"
    );
    provider.revoked.lock_unpoisoned().insert(root.folder.uri.clone());
    assert_eq!(
        check_linked(&library, &linked.id),
        crate::library::LinkedBookCheck::LostAccess { folder: Some(root.folder) }
    );
}

#[test]
fn a_return_to_the_same_place_must_be_unique_in_both_directions() {
    for (before, after) in [(2, 1), (1, 2)] {
        let (_dir, app) = test_app(TestWaker::new());
        app.set_book_source(Some(Arc::new(Provider::default()))).unwrap();
        let library = app.library().unwrap();
        let documents = |prefix: &str, count| (0..count).map(|i| doc(&format!("{prefix}{i}"), "same.epub")).collect();
        let copies = update(&library, vec![listing("a", documents("old", before))]);
        update(&library, vec![listing("a", vec![])]);
        let batch = join(&library, vec![part("a", documents("new", 1))], false);
        assert_eq!(batch.waiting, 1);
        let back = update(&library, vec![listing("a", documents("new", after))]);
        assert_eq!(back.len(), after);
        assert!(
            back.iter().all(|new| copies.iter().all(|old| new.id != old.id && new.annotation_id != old.annotation_id))
        );
    }
}

#[test]
fn interrupted_rename_with_a_duplicate_recovers_from_the_older_library_index() {
    let (dir, app) = test_app(TestWaker::new());
    let provider = Arc::new(Provider::default());
    app.set_book_source(Some(provider.clone())).unwrap();
    let library = app.library().unwrap();
    let mut root = listing("a", vec![doc("1", "one.epub"), doc("2", "two.epub")]);
    let before = update(&library, vec![root.clone()]);
    let data = app.paths.data.clone();
    let old_index = std::fs::read(data.join("library.json")).unwrap();
    root.documents[0].name = "new.epub".into();
    update(&library, vec![root.clone()]);
    drop(library);
    drop(app);

    // Simulate process death immediately after linked.json reached disk.
    verso_core::store::atomic_bytes(&data.join("library.json"), &old_index).unwrap();
    let app = App::new(
        AppConfig {
            files_dir: dir.path().join("files").display().to_string(),
            cache_dir: dir.path().join("cache").display().to_string(),
        },
        TestWaker::new(),
    )
    .unwrap();
    app.set_book_source(Some(provider)).unwrap();
    let library = app.library().unwrap();
    let after = update(&library, vec![root]);
    for (old, new) in before.iter().zip(&after) {
        assert_eq!((&old.id, &old.annotation_id), (&new.id, &new.annotation_id));
    }
    assert_eq!(library.worker().current().books.len(), 2);
}

#[test]
fn a_document_that_changed_since_its_listing_is_refused_until_it_is_read_again() {
    let (_dir, app) = test_app(TestWaker::new());
    let provider = Arc::new(Provider::default());
    app.set_book_source(Some(provider.clone())).unwrap();
    let library = app.library().unwrap();
    let kind = |book: &Book| source::open(&book.path).err().map(|e| e.kind());
    let changed = Some(io::ErrorKind::StaleNetworkFileHandle);
    let mut root = listing("a", vec![doc("moved", "book.epub")]);
    let first = update(&library, vec![root.clone()]).remove(0);
    assert_eq!(kind(&first), None);

    // A new date alone is enough; a provider that stopped giving one isn't.
    provider.touched.lock_unpoisoned().insert("moved".into(), None);
    assert_eq!(kind(&first), None);
    provider.touched.lock_unpoisoned().insert("moved".into(), Some(900));
    assert_eq!(kind(&first), changed);
    // Losing the date on the next open cannot undo a known mismatch.
    provider.touched.lock_unpoisoned().insert("moved".into(), None);
    assert_eq!(kind(&first), changed);
    provider.touched.lock_unpoisoned().insert("moved".into(), Some(900));
    root.documents[0].modified_ms = Some(900);
    let touched = update(&library, vec![root.clone()]).remove(0);
    assert_eq!(touched.id, first.id, "the same bytes keep their identity");
    assert_eq!(kind(&touched), None);
    // The path the library had before: a newer listing replaced its route.
    assert_eq!(kind(&first), changed);

    // Other bytes under the old date, which the listing can't show.
    provider.replacement.store(true, Ordering::SeqCst);
    assert_eq!(kind(&touched), changed);
    let replaced = update(&library, vec![root]).remove(0);
    assert_ne!(replaced.id, first.id);
    assert_eq!(kind(&replaced), None);
}

/// Files by document ID, with the errors the next opens of each give (0: none).
struct Files {
    dir: tempfile::TempDir,
    errors: Mutex<HashMap<String, VecDeque<i32>>>,
    /// The document whose opens hang.
    hung: Mutex<String>,
    opens: Mutex<Vec<String>>,
    /// What a date query answers, and how many there were.
    date: Mutex<Option<u64>>,
    dates: AtomicUsize,
}

impl BookSource for Files {
    fn open_book(&self, _: String, id: String) -> i32 {
        self.opens.lock_unpoisoned().push(id.clone());
        while *self.hung.lock_unpoisoned() == id {
            std::thread::sleep(Duration::from_millis(5));
        }
        match self.errors.lock_unpoisoned().get_mut(&id).and_then(VecDeque::pop_front) {
            Some(errno) if errno != 0 => -errno,
            _ => File::open(self.dir.path().join(id)).map_or(-libc::ENOENT, IntoRawFd::into_raw_fd),
        }
    }
    fn modified_ms(&self, _: String, _: String) -> Option<u64> {
        self.dates.fetch_add(1, Ordering::SeqCst);
        *self.date.lock_unpoisoned()
    }
    fn root_document(&self, _: String) -> ProviderDocumentReply {
        ProviderDocumentReply { document: None, problem: Some(ProviderProblem::Unsupported) }
    }
    fn document_children(&self, _: String, _: String) -> ProviderListing {
        ProviderListing { documents: Vec::new(), problem: Some(ProviderProblem::Unsupported) }
    }
    fn create_folder(&self, _: String, _: String, _: String) -> ProviderMutation {
        ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) }
    }
    fn rename_document(&self, _: String, _: String, _: String) -> ProviderMutation {
        ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) }
    }
    fn delete_original_book(&self, _: String, _: crate::ProviderDocument) -> crate::ProviderMutation {
        unreachable!()
    }
    fn move_document(&self, _: String, _: String, _: String, _: String) -> ProviderMutation {
        ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) }
    }
}

impl Files {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            dir: tempfile::tempdir().unwrap(),
            errors: Mutex::default(),
            hung: Mutex::default(),
            opens: Mutex::default(),
            date: Mutex::default(),
            dates: AtomicUsize::new(0),
        })
    }
    /// Writes `id` and gives its listed document, called the same.
    fn put(&self, id: &str, bytes: &[u8], modified_ms: u64) -> LinkedDocument {
        std::fs::write(self.dir.path().join(id), bytes).unwrap();
        LinkedDocument { size: Some(bytes.len() as u64), modified_ms: Some(modified_ms), ..doc(id, id) }
    }
    fn book(&self, id: &str, from: &str) -> LinkedDocument {
        self.put(id, &std::fs::read(fixture(from)).unwrap(), 500)
    }
    fn opens(&self, id: &str) -> usize {
        self.opens.lock_unpoisoned().iter().filter(|open| *open == id).count()
    }
}

#[test]
fn a_write_detected_on_relayout_forces_a_read_even_when_the_listing_is_unchanged() {
    let (dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let root = listing("a", vec![files.book("book.epub", "reader.epub")]);
    let first = update(&library, vec![root.clone()]).remove(0);
    let staging = source::Staging { dir: dir.path(), space: app.store.space(), limit: u64::MAX };
    let held = source::hold(&first.path, &staging, &std::sync::atomic::AtomicBool::new(false)).unwrap();
    files.put("book.epub", b"interrupted write", 500);
    assert!(source::is_stale(&source::descriptor(&first.path).unwrap_err().into()));
    drop(held);

    files.book("book.epub", "reader.epub");
    assert!(source::is_stale(&source::open(&first.path).err().unwrap().into()));
    let restored = update(&library, vec![root]).remove(0);
    assert_eq!(restored.id, first.id);
    assert!(source::open(&restored.path).is_ok());
}

/// The only test that presses: the process has one place for a pressed book.
#[test]
fn only_a_book_in_the_phones_own_storage_is_opened_early_and_checked_when_taken() {
    let (dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let from = |authority: &str, id: &str| {
        let name = id.split_once(':').unwrap().1.to_owned();
        let mut listing = listing(id, vec![LinkedDocument { name, ..files.book(id, "reader.epub") }]);
        listing.folder.uri = listing.folder.uri.replacen("books", authority, 1);
        listing.folder.authority = authority.into();
        listing
    };
    let android = "com.android.externalstorage.documents";
    let own = from(android, "primary:own.epub");
    let uri = own.folder.uri.clone();
    let others = [from(android, "1A2B-3C4D:card.epub"), from("cloud", "primary:cloud.epub")];
    let books = update(&library, [vec![own], others.to_vec()].concat());
    assert_eq!(books.len(), 3);
    let staging = source::Staging { dir: dir.path(), space: app.store.space(), limit: u64::MAX };
    let hold = |book: &Book| source::hold(&book.path, &staging, &std::sync::atomic::AtomicBool::new(false));
    let book =
        |id: &str| books.iter().find(|book| id.ends_with(book.path.file_name().unwrap().to_str().unwrap())).unwrap();
    let mut number = 0;
    let mut press = |id: &str| {
        number += 1;
        let before = files.opens(id);
        library.open_early(book(id).id.clone(), number).unwrap();
        before
    };
    let own = "primary:own.epub";
    let pressed = |before: usize| until("the early open", || files.opens(own) == before + 1);

    for id in ["1A2B-3C4D:card.epub", "primary:cloud.epub"] {
        let before = press(id);
        hold(book(id)).unwrap();
        assert_eq!(files.opens(id), before + 1, "{id}: only the reader's own");
    }
    let before = press(own);
    pressed(before);
    hold(book(own)).unwrap();
    assert_eq!(files.opens(own), before + 1);

    // Its folder is unlinked between the press and the tap.
    let before = press(own);
    pressed(before);
    let request = library.unlink_folder(uri).unwrap();
    crate::library::tests::wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Unlinked { request_id, .. } if *request_id == request),
    );
    assert!(hold(book(own)).is_err());
}

#[test]
fn only_the_providers_own_file_with_the_listed_date_saves_the_date_query() {
    const LISTED: u64 = 1_700_000_000_123;
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let mut document = files.book("book.epub", "reader.epub");
    document.modified_ms = Some(LISTED);
    let original = files.dir.path().join("book.epub");
    let date = |time: Duration| {
        File::options().write(true).open(&original).unwrap().set_modified(std::time::UNIX_EPOCH + time).unwrap();
    };
    // Finer than the provider lists.
    date(Duration::from_millis(LISTED) + Duration::from_nanos(456_789));
    let book = update(&library, vec![listing("a", vec![document])]).remove(0);
    let asked = || files.dates.swap(0, Ordering::SeqCst);
    asked();

    let mut read = Vec::new();
    source::open(&book.path).unwrap().read_to_end(&mut read).unwrap();
    assert!(read == std::fs::read(&original).unwrap(), "from the start");
    assert_eq!(asked(), 0);
    // A copy of a stream has a date of its own, however it looks.
    let opener = PhoneOpener(Arc::downgrade(&app.links), files.clone());
    opener.check(&book.path, &File::open(&original).unwrap(), read.len() as u64, true).unwrap();
    assert_eq!(asked(), 1);
    // Another date, here in whole seconds: the provider decides.
    date(Duration::from_secs(LISTED / 1000));
    *files.date.lock_unpoisoned() = Some(LISTED);
    source::open(&book.path).unwrap();
    assert_eq!(asked(), 1);
    *files.date.lock_unpoisoned() = Some(LISTED + 1);
    assert!(source::is_stale(&source::open(&book.path).err().unwrap().into()));
}

struct Batch {
    books: Vec<BookItem>,
    failures: Vec<LinkFailure>,
    waiting: u32,
    stopped: bool,
    /// What came with it already about reading its books.
    later: Vec<LibraryEvent>,
}

impl Batch {
    /// The failures until no book is being read any more.
    fn read(self, library: &Library) -> Vec<LinkFailure> {
        let ended = |event: &LibraryEvent| matches!(event, LibraryEvent::LinkedRead { remaining: 0, .. });
        let mut events = self.later;
        if !events.iter().any(ended) {
            events.extend(wait_event(library, ended));
        }
        let failures = events.into_iter().filter_map(|event| match event {
            LibraryEvent::LinkedRead { failures, .. } => Some(failures),
            _ => None,
        });
        self.failures.into_iter().chain(failures.flatten()).collect()
    }
}

#[test]
fn reading_omits_batch_books_until_an_ordinary_drain() {
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
    let request = library.reconcile_links(vec![part("a", vec![files.book("a.epub", "reader.epub")])], false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let events = library.drain_while_reading().unwrap();
        assert!(!events.iter().any(|event| matches!(event, LibraryEvent::Snapshot { .. })), "{events:?}");
        if events.iter().any(|event| {
            matches!(event, LibraryEvent::Linked { request_id, books, .. } if *request_id == request && books.is_empty())
        }) {
            break;
        }
        assert!(Instant::now() < deadline, "the batch joined");
        std::thread::sleep(Duration::from_millis(5));
    }
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { snapshot } if !snapshot.books.is_empty()));
}

/// Sends a batch and waits for it to join, not for its books to be read.
fn join(library: &Library, listings: Vec<LinkedListing>, retry: bool) -> Batch {
    let request = library.reconcile_links(listings, retry).unwrap();
    let events =
        wait_event(library, |event| matches!(event, LibraryEvent::Linked { request_id, .. } if *request_id == request));
    let mut events = events.into_iter();
    let batch = events.find(|event| matches!(event, LibraryEvent::Linked { request_id, .. } if *request_id == request));
    let Some(LibraryEvent::Linked { books, failures, waiting, stopped, .. }) = batch else { unreachable!() };
    Batch { books, failures, waiting, stopped, later: events.collect() }
}

fn part(root: &str, documents: Vec<LinkedDocument>) -> LinkedListing {
    LinkedListing { complete: false, ..listing(root, documents) }
}

fn by_id(library: &Library, id: &str) -> Book {
    library.worker().current().books.iter().find(|b| b.id == id).unwrap().clone()
}

#[test]
fn a_batch_joins_by_name_and_is_usable_while_the_rest_is_read() {
    let (dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let documents = vec![
        files.book("a.epub", "reader.epub"),
        files.book("b.epub", "library2.epub"),
        files.book("c.txt", "russian.txt"),
    ];
    *files.hung.lock_unpoisoned() = "b.epub".into();
    let batch = join(&library, vec![part("a", documents.clone())], false);
    assert_eq!(batch.books.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
    assert!(batch.failures.is_empty() && batch.waiting == 0 && !batch.stopped);
    // The first is read and saved, and any opens, while the second hangs.
    until("the first read", || by_id(&library, &batch.books[0].id).title() == "Verso reader test");
    assert!(source::open(&by_id(&library, &batch.books[2].id).path).is_ok());
    files.hung.lock_unpoisoned().clear();
    let books = batch.books.clone();
    assert!(batch.read(&library).is_empty());
    until("its cover", || matches!(by_id(&library, &books[1].id).cover, Cover::Ready(_)));

    // All books and the groups have them without a folder of ours.
    library.drain().unwrap();
    let listed = |browse| {
        let query = LibraryQuery {
            query: String::new(),
            sort: LibrarySort::Title,
            group_sort: LibraryGroupSort::Name,
            browse,
            folder: None,
            group: None,
            series: None,
        };
        let request = library.request_listing(query, LibraryQuerySource::Library).unwrap();
        let events =
            wait_event(&library, |e| matches!(e, LibraryEvent::Listing { request_id, .. } if *request_id == request));
        let listing = events.into_iter().find_map(|event| match event {
            LibraryEvent::Listing { listing, .. } => Some(listing),
            _ => None,
        });
        listing.unwrap()
    };
    assert_eq!(listed(LibraryBrowse::AllBooks).books.len(), 3);
    assert_eq!(listed(LibraryBrowse::Series).groups.iter().map(|g| g.book_count).sum::<u32>(), 3);

    // Listed again, whole: nothing is read and nobody changes.
    let opens = files.opens.lock_unpoisoned().len();
    let again = join(&library, vec![listing("a", documents)], false);
    assert_eq!(again.books.iter().map(|b| &b.id).collect::<Vec<_>>(), books.iter().map(|b| &b.id).collect::<Vec<_>>());
    assert_eq!(files.opens.lock_unpoisoned().len(), opens);
    assert!(std::fs::read_dir(dir.path().join("files/books")).unwrap().next().is_none(), "nothing copied");
}

#[test]
fn documents_fail_by_themselves_and_known_books_stay() {
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let mut known = files.book("known.epub", "reader.epub");
    let before = update(&library, vec![part("a", vec![known.clone()])]).remove(0);

    let huge = File::create(files.dir.path().join("unknown-length.md")).unwrap();
    huge.set_len(17 << 20).unwrap();
    known = files.put("known.epub", b"not a zip any more", 900);
    let named = |name: &str, mime: Option<&str>| LinkedDocument {
        name: name.into(),
        mime_type: mime.map(Into::into),
        ..files.put(&format!("id of {}", name.replace('/', "-")), b"some text", 500)
    };
    let mut denied = files.book("denied.epub", "library2.epub");
    denied.size = None;
    files.errors.lock_unpoisoned().insert("denied.epub".into(), [libc::EACCES].into());
    let broken = files.put("broken.epub", b"PK\x03\x04 and nothing else", 500);
    let documents = vec![
        known.clone(),
        denied.clone(),
        broken.clone(),
        LinkedDocument { size: None, ..doc("unknown-length.md", "unknown-length.md") },
        LinkedDocument { size: Some(17 << 20), ..named("listed-length.md", None) },
        named("README.txt", None),
        named("LICENSE", Some("text/plain")),
        named("server.log", Some("text/plain")),
        named("photo.jpg", Some("image/jpeg")),
        named(".hidden.txt", None),
        named("up/down.txt", None),
        named("two\nlines.txt", None),
        LinkedDocument { folders: vec!["..".into()], ..named("outside.txt", None) },
        // Books, however they are written.
        named("Война и мир: 1.txt", None),
        named("Notes 1.5", Some("text/plain")),
    ];
    let batch = join(&library, vec![part("a", documents.clone())], false);
    let mut failed: HashMap<String, ImportError> =
        batch.read(&library).into_iter().map(|f| (f.name, f.error)).collect();
    assert!(matches!(failed.remove("known.epub"), Some(ImportError::InvalidBook { .. })));
    assert!(matches!(failed.remove("broken.epub"), Some(ImportError::InvalidBook { .. })));
    assert!(matches!(failed.remove("denied.epub"), Some(ImportError::Io { .. })));
    for name in ["unknown-length.md", "listed-length.md"] {
        assert_eq!(failed.remove(name), Some(ImportError::TooLarge { limit: SizeLimit::Markdown }), "{name}");
    }
    for name in ["README.txt", "LICENSE"] {
        assert_eq!(failed.remove(name), Some(ImportError::HiddenText), "{name}");
    }
    for name in ["server.log", "photo.jpg"] {
        assert_eq!(failed.remove(name), Some(ImportError::UnsupportedFormat), "{name}");
    }
    for name in [".hidden.txt", "up/down.txt", "two\nlines.txt", "outside.txt"] {
        assert_eq!(failed.remove(name), Some(ImportError::InvalidName), "{name}");
    }
    assert!(failed.is_empty(), "{failed:?}");
    let titles = || {
        let index = library.worker().current();
        let mut titles: Vec<_> = index.books.iter().filter(|b| b.available).map(Book::title).collect();
        titles.sort();
        titles
    };
    assert_eq!(titles(), ["Notes 1.5", "Verso reader test", "Война и мир: 1"]);
    assert_eq!(library.worker().current().books.len(), 3, "a refused document leaves no entry");

    // The whole listing keeps the known book too. What the provider failed at
    // is read again, what was no book only when asked.
    let opens = files.opens("broken.epub");
    let whole = vec![listing("a", documents)];
    let batch = join(&library, whole.clone(), false);
    assert!(
        batch.failures.iter().any(|f| f.name == "broken.epub")
            && !batch.failures.iter().any(|f| f.name == "denied.epub")
    );
    assert_eq!(files.opens("broken.epub"), opens);
    assert!(by_id(&library, &before.id).available);
    assert_eq!(titles().len(), 4);
    join(&library, whole, true).read(&library);
    assert!(files.opens("broken.epub") > opens);
    // Its content is back: the same book.
    known = files.put("known.epub", &std::fs::read(fixture("reader.epub")).unwrap(), 950);
    assert_eq!(update(&library, vec![part("a", vec![known])])[0].id, before.id);
}

#[test]
fn a_moved_book_waits_for_the_whole_listing_and_overlapping_folders_show_it_in_one_place() {
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let old = files.book("old.epub", "reader.epub");
    let first = update(&library, vec![listing("a", vec![old])]).remove(0);
    let moved = files.book("moved.epub", "reader.epub");
    // Seen before the folder it left: a copy or a move, nobody knows yet.
    let batch = join(&library, vec![part("a", vec![moved.clone()])], false);
    assert!(batch.waiting == 1 && batch.books.is_empty());
    // Nor does a listing that ended early say that the old one is gone.
    join(&library, vec![part("a", vec![])], false);
    assert!(by_id(&library, &first.id).available);
    let after = update(&library, vec![listing("a", vec![moved.clone()])]).remove(0);
    assert_eq!((&after.id, &after.annotation_id), (&first.id, &first.annotation_id));
    assert!(after.path.ends_with("現代/moved.epub"));

    // The folder it is in, chosen as well: the first one goes on showing it.
    let opens = files.opens("moved.epub");
    let inner = LinkedDocument { folders: vec![], ..moved.clone() };
    for listings in [
        vec![part("inner", vec![inner.clone()])],
        vec![listing("inner", vec![inner.clone()]), listing("a", vec![moved])],
    ] {
        assert_eq!(update(&library, listings)[0].path, after.path);
    }
    assert_eq!(files.opens("moved.epub"), opens);
    // Until it is only in the other.
    let shown = update(&library, vec![listing("a", vec![]), listing("inner", vec![inner])]).remove(0);
    assert_eq!(shown.id, first.id);
    let (root, folder) = source::folder(&shown.path).unwrap();
    assert!(root == folder && root != source::folder(&after.path).unwrap().0);
}

#[test]
fn a_failed_background_save_reaches_the_scanner() {
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    *files.hung.lock_unpoisoned() = "a.epub".into();
    let document = files.book("a.epub", "reader.epub");
    join(&library, vec![part("a", vec![document])], false);
    until("the background read", || files.opens("a.epub") > 0);
    let index = app.paths.data.join("library.json");
    std::fs::rename(&index, index.with_extension("bak")).unwrap();
    std::fs::create_dir(&index).unwrap();
    files.hung.lock_unpoisoned().clear();
    let events = wait_event(&library, |event| matches!(event, LibraryEvent::LinkedRead { remaining: 0, .. }));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, LibraryEvent::LinkedRead { error: Some(ImportError::Io { .. }), .. }))
    );
}

#[test]
fn reading_is_tried_again_after_timeouts_and_goes_on_after_a_stop_or_a_restart() {
    let (dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    // Times out once for its content, then for its cover (content reads metadata in one open).
    let late = files.book("late.epub", "library3.epub");
    files.errors.lock_unpoisoned().insert("late.epub".into(), [libc::ETIMEDOUT, 0, libc::ETIMEDOUT].into());
    let book = update(&library, vec![part("a", vec![late])]).remove(0);
    until("a cover at the second try", || matches!(by_id(&library, &book.id).cover, Cover::Ready(_)));
    assert_eq!(files.opens("late.epub"), 4);

    // One that never answers is left after a few tries, by name.
    let dead = files.book("dead.epub", "library2.epub");
    files.errors.lock_unpoisoned().insert("dead.epub".into(), [libc::ETIMEDOUT; 4].into());
    library.drain().unwrap();
    let batch = join(&library, vec![part("a", vec![dead.clone()])], false);
    let id = batch.books[0].id.clone();
    let failures = batch.read(&library);
    assert!(failures.len() == 1 && matches!(failures[0].error, ImportError::Io { .. }), "{failures:?}");
    assert_eq!(files.opens("dead.epub"), 3);
    assert!(by_id(&library, &id).metadata_pending);
    files.errors.lock_unpoisoned().clear();

    // Stopped while the first of two is read: the batch itself has joined.
    *files.hung.lock_unpoisoned() = "dead.epub".into();
    let next = files.book("next.txt", "russian.txt");
    let batch = join(&library, vec![part("a", vec![dead, next])], false);
    until("the first asked for", || files.opens("dead.epub") == 4);
    library.stop_linking().unwrap();
    files.hung.lock_unpoisoned().clear();
    let next = batch.books[1].id.clone();
    batch.read(&library);
    assert_eq!(files.opens("next.txt"), 0);
    assert!(by_id(&library, &next).metadata_pending);
    drop(library);
    drop(app);

    // The next start reads on without a listing.
    let config = AppConfig {
        files_dir: dir.path().join("files").display().to_string(),
        cache_dir: dir.path().join("cache").display().to_string(),
    };
    let app = App::new(config, TestWaker::new()).unwrap();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    read(&library);
    for id in [&id, &next] {
        assert!(!by_id(&library, id).fingerprint.is_empty());
    }
}

#[test]
fn only_a_complete_walk_replaces_empty_leaves_of_that_tree() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    let mut a = listing("a", vec![]);
    let b = listing("b", vec![]);
    a.directories.extend([
        vec!["A".into()],
        vec!["A".into(), "B".into()],
        vec![".hidden".into()],
        vec!["book.SDR".into()],
        vec!["../outside".into()],
    ]);
    let markers = || {
        library.worker().current().empty_folders.iter().filter(|p| source::is_linked(p)).cloned().collect::<Vec<_>>()
    };
    update(&library, vec![a.clone(), b]);
    let before = markers();
    assert_eq!(before.len(), 2);
    let leaf = before.iter().find(|p| p.ends_with("A/B")).unwrap();
    let other = before.iter().find(|p| *p != leaf).unwrap();
    update(&library, vec![part("a", vec![])]);
    assert_eq!(markers(), before);
    update(&library, vec![listing("a", vec![])]);
    let root = leaf.parent().unwrap().parent().unwrap();
    assert!(markers().contains(&root.to_owned()));
    assert!(!markers().contains(leaf));
    let request = library.unlink_folder(a.folder.uri).unwrap();
    wait_event(&library, |e| matches!(e, LibraryEvent::Unlinked {request_id, error:None} if *request_id == request));
    assert_eq!(markers(), std::slice::from_ref(other));
}

#[test]
fn unlinking_a_folder_keeps_its_files_state_and_restores_the_same_books_when_linked_again() {
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let root = listing("a", vec![files.book("book.epub", "reader.epub")]);
    let book = update(&library, vec![root.clone()]).remove(0);
    let state_file = app.paths.data.join("books").join(format!("{}.json", book.id));
    let state = br#"{"position":"anchor","progress":4200}"#;
    std::fs::create_dir_all(state_file.parent().unwrap()).unwrap();
    std::fs::write(&state_file, state).unwrap();
    let bytes = std::fs::read(files.dir.path().join("book.epub")).unwrap();

    let request = library.unlink_folder(root.folder.uri.clone()).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Unlinked { request_id, .. } if *request_id == request),
    );
    assert!(events.iter().any(|event| matches!(
        event,
        LibraryEvent::Unlinked { request_id, error: None } if *request_id == request
    )));
    assert_eq!(std::fs::read(files.dir.path().join("book.epub")).unwrap(), bytes);
    assert_eq!(std::fs::read(&state_file).unwrap(), state);
    assert!(library.linked_folders().unwrap().is_empty());
    let index = library.worker().current();
    let tomb = index.books.iter().find(|b| b.id == book.id).expect("its state stays");
    assert!(!tomb.available);

    let back = update(&library, vec![root]).remove(0);
    assert_eq!(back.id, book.id);
    assert_eq!(back.annotation_id, book.annotation_id);
    assert!(source::open(&back.path).is_ok());
    assert_eq!(std::fs::read(&state_file).unwrap(), state);
}

#[test]
fn an_unlinked_pinned_book_leaves_home_but_returns_with_its_status_and_pin() {
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let root = listing("a", vec![files.book("book.epub", "reader.epub")]);
    let book = update(&library, vec![root.clone()]).remove(0);
    let wait_action = |action: BookAction| {
        let request = library.apply_book_action(action, vec![book.id.clone()]).unwrap();
        wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::BookAction { request_id, changed, error: None, .. }
                    if *request_id == request && changed.contains(&book.id)
            )
        });
    };
    wait_action(BookAction::Pin);
    wait_action(BookAction::MarkFinished);
    library.worker().refresh_home();
    wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Home { home }
                if home.others.iter().any(|entry| entry.book.id == book.id && entry.pinned && entry.finished)
        )
    });

    let request = library.unlink_folder(root.folder.uri.clone()).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Unlinked { request_id, error: None } if *request_id == request),
    );
    let home_of = |events: &[LibraryEvent]| {
        events.iter().rev().find_map(|event| match event {
            LibraryEvent::Home { home } => Some(home.clone()),
            _ => None,
        })
    };
    let empty_home = |home: &HomeSnapshot| home.current.is_none() && home.others.is_empty();
    if !home_of(&events).is_some_and(|home| empty_home(&home)) {
        wait_event(&library, |event| matches!(event, LibraryEvent::Home { home } if empty_home(home)));
    }
    let state = app.store.book(&book.id);
    assert!(state.finished && state.pinned(), "unlinking keeps status and pin for its return");

    let back = update(&library, vec![root]).remove(0);
    assert_eq!(back.id, book.id);
    library.worker().refresh_home();
    let events = wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Home { home } if home.others.iter().any(|entry| entry.book.id == book.id)
        )
    });
    let home = home_of(&events).expect("home after relinking");
    assert!(!home.current.as_ref().is_some_and(|entry| entry.book.id == book.id));
    assert!(home.others.iter().any(|entry| entry.book.id == book.id));
    let pinned = home.others.iter().find(|entry| entry.book.id == book.id).expect("pinned again");
    assert!(pinned.pinned && pinned.finished);
}

#[test]
fn unavailable_pins_do_not_count_toward_the_limit_and_returning_pins_stay_within_three() {
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let gone = listing("gone", vec![files.book("a.epub", "reader.epub")]);
    let keep = listing(
        "keep",
        vec![
            files.book("b1.epub", "library2.epub"),
            files.book("b2.epub", "library3.epub"),
            files.book("b3.epub", "lookup.epub"),
            files.book("b4.epub", "search.epub"),
        ],
    );
    let books = update(&library, vec![gone.clone(), keep.clone()]);
    let hidden = books
        .iter()
        .find(|book| library.linked_folders_of(book.id.clone()).unwrap().contains(&gone.folder))
        .expect("book in the folder to unlink")
        .id
        .clone();
    let available: Vec<String> = books.iter().filter(|book| book.id != hidden).map(|book| book.id.clone()).collect();
    assert_eq!(available.len(), 4);

    let pin = |ids: Vec<String>| {
        let request = library.apply_book_action(BookAction::Pin, ids.clone()).unwrap();
        let events = wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::BookAction { request_id, changed, .. }
                    if *request_id == request && ids.iter().all(|id| changed.contains(id))
            )
        });
        events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::BookAction { request_id, error, .. } if *request_id == request => Some(error.clone()),
                _ => None,
            })
            .flatten()
    };
    assert_eq!(pin(vec![hidden.clone()]), None);
    assert!(app.store.book(&hidden).pinned());

    let request = library.unlink_folder(gone.folder.uri.clone()).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Unlinked { request_id, error: None } if *request_id == request),
    );
    let home_of = |events: &[LibraryEvent]| {
        events.iter().rev().find_map(|event| match event {
            LibraryEvent::Home { home } => Some(home.clone()),
            _ => None,
        })
    };
    let hides_unavailable = |home: &HomeSnapshot| {
        home.current.as_ref().is_none_or(|book| book.book.id != hidden)
            && home.others.iter().all(|book| book.book.id != hidden)
    };
    if !home_of(&events).is_some_and(|home| hides_unavailable(&home)) {
        wait_event(&library, |event| matches!(event, LibraryEvent::Home { home } if hides_unavailable(home)));
    }

    // The pinned unavailable book doesn't count: three available pins fit.
    assert_eq!(pin(available[..3].to_vec()), None);
    assert!(available[..3].iter().all(|id| app.store.book(id).pinned()));
    library.worker().refresh_home();
    let pins_shown = |home: &HomeSnapshot| {
        home.others.iter().filter(|book| book.pinned).count()
            + usize::from(home.current.as_ref().is_some_and(|book| book.pinned))
    };
    let events = wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Home { home }
                if home.others.len() <= 3
                    && home.others.iter().all(|book| book.pinned)
                    && pins_shown(home) == 3
        )
    });
    let home = home_of(&events).expect("home before return");
    assert!(home.others.iter().all(|book| book.pinned));
    assert_eq!(pins_shown(&home), 3);
    assert_eq!(
        home.others.iter().map(|book| book.book.id.clone()).collect::<std::collections::HashSet<_>>().len(),
        home.others.len(),
        "the current book is never repeated under it"
    );

    // The unavailable book returns pinned; the row still stays at three.
    let linked = update(&library, vec![gone, keep]);
    assert!(linked.iter().any(|book| book.id == hidden));
    assert!(app.store.book(&hidden).pinned());
    library.worker().refresh_home();
    let events = wait_event(&library, |event| matches!(event, LibraryEvent::Home { home } if home.others.len() == 3));
    let home = home_of(&events).expect("home after return");
    assert_eq!(home.others.len(), 3);
    assert!(home.others.iter().all(|book| book.pinned));
    assert_eq!(home.others.iter().map(|book| book.book.id.clone()).collect::<std::collections::HashSet<_>>().len(), 3);
}

#[test]
fn unlinking_one_of_two_overlapping_folders_keeps_the_book_in_the_other() {
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let document = files.book("book.epub", "reader.epub");
    let parent = listing("parent", vec![document.clone()]);
    let child = listing("child", vec![document]);
    let book = update(&library, vec![parent.clone(), child.clone()]).remove(0);

    let request = library.unlink_folder(parent.folder.uri.clone()).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Unlinked { request_id, .. } if *request_id == request),
    );
    assert!(matches!(
        events
            .iter()
            .find(|event| matches!(event, LibraryEvent::Unlinked { request_id, .. } if *request_id == request)),
        Some(LibraryEvent::Unlinked { error: None, .. })
    ));
    assert_eq!(library.linked_folders().unwrap(), vec![child.folder.clone()]);
    assert!(by_id(&library, &book.id).available);
    assert!(source::open(&book.path).is_ok());
    assert_eq!(library.linked_folders_of(book.id.clone()).unwrap(), vec![child.folder.clone()]);

    let request = library.unlink_folder(child.folder.uri.clone()).unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Unlinked { request_id, .. } if *request_id == request));
    assert!(!by_id(&library, &book.id).available);
    let back = update(&library, vec![parent]).remove(0);
    assert_eq!(back.id, book.id);
    assert_eq!(back.annotation_id, book.annotation_id);
}

#[test]
fn unlink_keeps_an_open_book_working_and_retires_it_after_it_closes() {
    let (dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let root = listing("a", vec![files.book("book.epub", "reader.epub")]);
    let book = update(&library, vec![root.clone()]).remove(0);
    let staging = source::Staging { dir: dir.path(), space: app.store.space(), limit: u64::MAX };
    let held = source::hold(&book.path, &staging, &std::sync::atomic::AtomicBool::new(false)).unwrap();

    let request = library.unlink_folder(root.folder.uri.clone()).unwrap();
    wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Unlinked { request_id, error: None } if *request_id == request),
    );
    assert!(!by_id(&library, &book.id).available);
    assert!(source::open(&book.path).is_ok(), "the held descriptor keeps the open book working");
    drop(held);
    assert!(source::open(&book.path).is_err());
}

#[test]
fn an_unlink_cut_short_between_linked_json_and_library_json_retires_the_book_on_restart() {
    let (dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let mut root = listing("a", vec![files.book("book.epub", "reader.epub")]);
    root.directories.push(vec!["Empty".into()]);
    let book = update(&library, vec![root.clone()]).remove(0);
    let data = app.paths.data.clone();
    let old_index = std::fs::read(data.join("library.json")).unwrap();
    let request = library.unlink_folder(root.folder.uri.clone()).unwrap();
    wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Unlinked { request_id, error: None } if *request_id == request),
    );
    // Process death after linked.json was saved, before library.json was.
    verso_core::store::atomic_bytes(&data.join("library.json"), &old_index).unwrap();
    drop(library);
    drop(app);

    let app = App::new(
        AppConfig {
            files_dir: dir.path().join("files").display().to_string(),
            cache_dir: dir.path().join("cache").display().to_string(),
        },
        TestWaker::new(),
    )
    .unwrap();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    until("the unrouted linked book retired", || {
        library.worker().current().books.iter().find(|b| b.id == book.id).is_some_and(|b| !b.available)
    });
    assert!(library.linked_folders().unwrap().is_empty());
    assert!(!library.worker().current().empty_folders.iter().any(|p| p.ends_with("Empty")));
    let back = update(&library, vec![root]).remove(0);
    assert_eq!(back.id, book.id);
    assert_eq!(back.annotation_id, book.annotation_id);
}

#[test]
fn a_chosen_folder_is_saved_before_its_first_batch_and_its_permission_is_kept() {
    let (dir, app) = test_app(TestWaker::new());
    let folder = listing("picked", vec![]).folder;
    let library = app.library().unwrap();
    let request = library.add_linked_folder(folder.clone()).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::LinkedFolderSaved { request_id, .. } if *request_id == request),
    );
    assert!(events.iter().any(|event| matches!(
        event,
        LibraryEvent::LinkedFolderSaved { request_id, error: None } if *request_id == request
    )));
    assert_eq!(library.linked_folders().unwrap(), vec![folder.clone()]);
    drop(library);
    drop(app);

    let app = App::new(
        AppConfig {
            files_dir: dir.path().join("files").display().to_string(),
            cache_dir: dir.path().join("cache").display().to_string(),
        },
        TestWaker::new(),
    )
    .unwrap();
    let library = app.library().unwrap();
    until("the picked folder is restored", || {
        library.linked_folders().is_ok_and(|folders| folders == vec![folder.clone()])
    });
}

#[test]
fn an_unlink_whose_index_save_fails_is_done_once_linked_json_is_saved() {
    let (dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let mut root = listing("a", vec![files.book("book.epub", "reader.epub")]);
    root.directories.push(vec!["Empty".into()]);
    let book = update(&library, vec![root.clone()]).remove(0);
    let data = app.paths.data.clone();
    let old_index = std::fs::read(data.join("library.json")).unwrap();
    let index = data.join("library.json");
    std::fs::rename(&index, index.with_extension("bak")).unwrap();
    std::fs::create_dir(&index).unwrap();

    let request = library.unlink_folder(root.folder.uri.clone()).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Unlinked { request_id, .. } if *request_id == request),
    );
    assert!(events.iter().any(|event| matches!(
        event,
        LibraryEvent::Unlinked { request_id, error: None } if *request_id == request
    )));
    assert!(library.linked_folders().unwrap().is_empty());
    std::fs::remove_dir(&index).unwrap();
    std::fs::write(&index, &old_index).unwrap();
    drop(library);
    drop(app);

    let app = App::new(
        AppConfig {
            files_dir: dir.path().join("files").display().to_string(),
            cache_dir: dir.path().join("cache").display().to_string(),
        },
        TestWaker::new(),
    )
    .unwrap();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    until("the unrouted linked book retired on restart", || {
        library.worker().current().books.iter().find(|b| b.id == book.id).is_some_and(|b| !b.available)
    });
}

#[test]
fn collections_follow_a_linked_books_id_through_a_move_and_unlink_reconnect() {
    let (_dir, app) = test_app(TestWaker::new());
    let files = Files::new();
    app.set_book_source(Some(files.clone())).unwrap();
    let library = app.library().unwrap();
    let root_a = listing("a", vec![files.book("book.epub", "reader.epub")]);
    let book = update(&library, vec![root_a]).remove(0);
    let request = library.create_collection("Linked".into(), vec![book.id.clone()]).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::CollectionEdited { request_id, .. } if *request_id == request),
    );
    let collection_id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::CollectionEdited { request_id, change: Some(change), error: None }
                if *request_id == request =>
            {
                Some(change.id.clone())
            }
            _ => None,
        })
        .expect("collection created");
    let summaries = |library: &Library| {
        let request = library.request_collections().unwrap();
        let events = wait_event(
            library,
            |event| matches!(event, LibraryEvent::Collections { request_id, .. } if *request_id == request),
        );
        events
            .into_iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Collections { request_id, collections, error }
                    if request_id == request && error.is_none() =>
                {
                    Some(collections)
                }
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(summaries(&library)[0].available_count, 1);

    // Moving the linked document keeps its id, so its collection membership follows.
    let moved_doc = LinkedDocument {
        name: "renamed.epub".into(),
        ..files.put("moved", &std::fs::read(fixture("reader.epub")).unwrap(), 500)
    };
    let root_b = listing("b", vec![moved_doc]);
    let moved = update(&library, vec![root_b.clone(), listing("a", vec![])]).remove(0);
    assert_eq!(moved.id, book.id);
    assert_eq!(summaries(&library)[0].available_count, 1);
    assert_eq!(app.store.collections().unwrap()[0].books, vec![book.id.clone()]);

    // Unlink keeps the membership but doesn't count the unavailable book.
    let request = library.unlink_folder(root_b.folder.uri.clone()).unwrap();
    wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Unlinked { request_id, error: None } if *request_id == request),
    );
    assert!(library.worker().current().books.iter().find(|b| b.id == book.id).is_some_and(|b| !b.available));
    assert_eq!(summaries(&library)[0].id, collection_id);
    assert_eq!(summaries(&library)[0].available_count, 0);
    assert_eq!(app.store.collections().unwrap()[0].books, vec![book.id.clone()]);

    // Reconnecting brings the same id back into the collection.
    let back = update(&library, vec![root_b]).remove(0);
    assert_eq!(back.id, book.id);
    assert_eq!(summaries(&library)[0].id, collection_id);
    assert_eq!(summaries(&library)[0].available_count, 1);
    assert_eq!(app.store.collections().unwrap()[0].books, vec![book.id]);
}

#[test]
fn a_newly_listed_book_opens_once_without_a_date_query_and_checks_size() {
    struct CountingProvider {
        reader_bytes: Vec<u8>,
        other_bytes: Vec<u8>,
        opens: AtomicUsize,
        checks: AtomicUsize,
        swap_stale: std::sync::atomic::AtomicBool,
    }
    impl BookSource for CountingProvider {
        fn open_book(&self, _: String, id: String) -> i32 {
            self.opens.fetch_add(1, Ordering::SeqCst);
            let mut tmp = tempfile::tempfile().unwrap();
            let bytes = if id == "stale" && self.swap_stale.load(Ordering::SeqCst) {
                &self.other_bytes
            } else {
                &self.reader_bytes
            };
            std::io::Write::write_all(&mut tmp, bytes).unwrap();
            std::io::Seek::seek(&mut tmp, std::io::SeekFrom::Start(0)).unwrap();
            tmp.into_raw_fd()
        }
        fn modified_ms(&self, _: String, _: String) -> Option<u64> {
            self.checks.fetch_add(1, Ordering::SeqCst);
            Some(500)
        }
        fn root_document(&self, _: String) -> ProviderDocumentReply {
            ProviderDocumentReply { document: None, problem: Some(ProviderProblem::Unsupported) }
        }
        fn document_children(&self, _: String, _: String) -> ProviderListing {
            ProviderListing { documents: Vec::new(), problem: Some(ProviderProblem::Unsupported) }
        }
        fn create_folder(&self, _: String, _: String, _: String) -> ProviderMutation {
            ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) }
        }
        fn rename_document(&self, _: String, _: String, _: String) -> ProviderMutation {
            ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) }
        }
        fn delete_original_book(&self, _: String, _: crate::ProviderDocument) -> crate::ProviderMutation {
            unreachable!()
        }
        fn move_document(&self, _: String, _: String, _: String, _: String) -> ProviderMutation {
            ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) }
        }
    }

    let reader_bytes = std::fs::read(fixture("reader.epub")).unwrap();
    let other_bytes = std::fs::read(fixture("images.epub")).unwrap();
    assert_ne!(reader_bytes.len(), other_bytes.len());
    let provider = Arc::new(CountingProvider {
        reader_bytes: reader_bytes.clone(),
        other_bytes,
        opens: AtomicUsize::new(0),
        checks: AtomicUsize::new(0),
        swap_stale: std::sync::atomic::AtomicBool::new(false),
    });
    let (_, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    wait_event(&library, |e| matches!(e, LibraryEvent::Snapshot { .. }));
    app.set_book_source(Some(provider.clone())).unwrap();

    // Fresh dated EPUB: read_next opens it once, reuses the descriptor for metadata,
    // and skips the redundant modified_ms IPC query.
    let fresh = update(&library, vec![listing("a", vec![doc("fresh", "fresh.epub")])]).remove(0);
    let fresh = by_id(&library, &fresh.id);
    assert!(!fresh.metadata_pending);
    assert_eq!(provider.opens.load(Ordering::SeqCst), 1);
    assert_eq!(provider.checks.load(Ordering::SeqCst), 0);

    // If the file's size changes before background reading, fstat catches it without
    // modified_ms IPC: the entry stays pending and is marked changed for the next open.
    provider.swap_stale.store(true, Ordering::SeqCst);
    let mut stale_doc = doc("stale", "stale.epub");
    stale_doc.size = Some(provider.other_bytes.len() as u64 + 1);
    let batch = join(&library, vec![listing("b", vec![stale_doc])], false);
    let stale_id = batch.books[0].id.clone();
    until("stale book marked changed", || {
        matches!(check_linked(&library, &stale_id), crate::library::LinkedBookCheck::Changed { .. })
    });
    assert!(by_id(&library, &stale_id).metadata_pending);
    assert_eq!(provider.checks.load(Ordering::SeqCst), 0);
}
