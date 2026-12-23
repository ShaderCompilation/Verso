//! Importing books.

use super::*;
use crate::import;
use std::fs::File;

#[test]
fn a_blocked_import_does_not_stall_listings() {
    use std::os::fd::IntoRawFd;

    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));

    let (reader, writer) = std::os::unix::net::UnixStream::pair().unwrap();
    let stream = File::from(std::os::fd::OwnedFd::from(reader));
    let import = library.import(stream.into_raw_fd(), "blocked.epub".into(), None).unwrap();
    // Let the import thread block reading the open pipe before listing.
    std::thread::sleep(Duration::from_millis(50));
    let request = library
        .request_listing(
            LibraryQuery {
                query: String::new(),
                sort: LibrarySort::Title,
                group_sort: LibraryGroupSort::Name,
                browse: LibraryBrowse::AllBooks,
                folder: None,
                group: None,
                series: None,
            },
            LibraryQuerySource::Library,
        )
        .unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Listing { request_id, .. } if *request_id == request),
    );
    assert!(
        events.iter().any(|event| matches!(event, LibraryEvent::Listing { request_id, .. } if *request_id == request))
    );

    drop(writer);
    wait_event(&library, |event| match event {
        LibraryEvent::Imported { request_id, .. } | LibraryEvent::ImportFailed { request_id, .. } => {
            *request_id == import
        }
        _ => false,
    });
}

#[test]
fn import_lands_in_the_books_folder_with_a_sanitized_name() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let (request, events) = import_file(&library, fixture_book(), "Dune: Messiah?.epub", None);
    assert!(
        events.iter().any(|event| matches!(
            event,
            LibraryEvent::Imported { request_id, book } if *request_id == request && book.title == "Verso reader test"
        )),
        "{events:?}"
    );
    let books = dir.path().join("files/books");
    let names: Vec<_> = std::fs::read_dir(&books)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.contains(&"Dune_ Messiah_.epub".to_owned()), "{names:?}");
    assert!(!names.iter().any(|name| name.ends_with(".part")), "{names:?}");
}

#[test]
fn import_without_extension_takes_the_mime_types() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let (request, events) = import_file(&library, fixture_book(), "Dune", Some("application/epub+zip"));
    assert!(
        events.iter().any(|event| matches!(event, LibraryEvent::Imported { request_id, .. } if *request_id == request)),
        "{events:?}"
    );
    assert!(dir.path().join("files/books/Dune.epub").is_file());
    assert_eq!(import::resolved_name("Vol. 2", Some("application/epub+zip")).unwrap(), "Vol. 2.epub");
}

#[test]
fn an_identical_file_is_refused() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let (_first, events) = import_file(&library, fixture_book(), "one.epub", None);
    let existing_id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .expect("imported book");
    let (second, events) = import_file(&library, fixture_book(), "two.epub", None);
    assert!(
        events.iter().any(|event| matches!(
            event,
            LibraryEvent::ImportFailed { request_id, error: ImportError::Duplicate { book_id } }
                if *request_id == second && *book_id == existing_id
        )),
        "{events:?}"
    );
}

#[test]
fn an_extensionless_duplicate_is_refused_using_the_mime_types_extension() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let (_first, events) = import_file(&library, fixture_book(), "one.epub", None);
    let existing_id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .expect("imported book");
    let (second, events) = import_file(&library, fixture_book(), "Copy", Some("application/epub+zip"));
    assert!(
        events.iter().any(|event| matches!(
            event,
            LibraryEvent::ImportFailed { request_id, error: ImportError::Duplicate { book_id } }
                if *request_id == second && *book_id == existing_id
        )),
        "{events:?}"
    );
}

#[test]
fn same_name_different_content_imports_a_second_copy() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let (_first, events) = import_file(&library, fixture("reader.epub"), "same.epub", None);
    let first_id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .expect("first imported book");
    let (_second, events) = import_file(&library, fixture("library2.epub"), "same.epub", None);
    let second_id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .expect("second imported book");
    assert_ne!(first_id, second_id);
    let books = dir.path().join("files/books");
    assert!(books.join("same.epub").is_file());
    assert!(books.join("same (2).epub").is_file());
}

#[test]
fn over_the_cap_is_refused() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let path = dir.path().join("huge.md");
    let file = File::options().create_new(true).write(true).read(true).open(&path).unwrap();
    file.set_len(verso_core::markdown::MAX_BYTES as u64 + 1).unwrap();
    let file = File::open(&path).unwrap();
    let (request, events) = import_file(&library, file, "huge.md", None);
    assert!(
        events.iter().any(|event| matches!(
            event,
            LibraryEvent::ImportFailed { request_id, error: ImportError::TooLarge { limit: SizeLimit::Markdown } }
                if *request_id == request
        )),
        "{events:?}"
    );
}

#[test]
fn over_the_book_cap_is_refused_for_any_format() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let path = dir.path().join("huge.epub");
    let file = File::options().create_new(true).write(true).read(true).open(&path).unwrap();
    file.set_len(verso_core::library::intake::MAX_BOOK_BYTES + 1).unwrap();
    let file = File::open(&path).unwrap();
    let (request, events) = import_file(&library, file, "huge.epub", None);
    assert!(
        events.iter().any(|event| matches!(
            event,
            LibraryEvent::ImportFailed { request_id, error: ImportError::TooLarge { limit: SizeLimit::Book } }
                if *request_id == request
        )),
        "{events:?}"
    );
}

#[test]
fn an_unknown_length_stream_reserves_free_space_as_it_grows() {
    use std::io::Write;
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    app.store.with_space_free(Arc::new(|_| Ok(verso_core::library::intake::FREE_SPACE_RESERVE + 1)));
    let (reader, mut writer) = std::os::unix::net::UnixStream::pair().unwrap();
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures/reader.epub").to_owned();
    let bytes = std::fs::read(fixture).unwrap();
    writer.write_all(&bytes).unwrap();
    drop(writer);
    let stream = File::from(std::os::fd::OwnedFd::from(reader));
    let library = app.library().unwrap();
    let (request, events) = import_file(&library, stream, "pipe.epub", None);
    assert!(
        events.iter().any(|event| matches!(
            event,
            LibraryEvent::ImportFailed { request_id, error: ImportError::NoSpace } if *request_id == request
        )),
        "{events:?}"
    );
}
