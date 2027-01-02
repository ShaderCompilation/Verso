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
                media: LibraryMediaFilter::All,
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

fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
}

/// The least the check takes for an MP4 with one track of `media`.
fn mp4(media: &[u8; 4]) -> Vec<u8> {
    let handler = atom(b"hdlr", &[&[0; 8][..], media, &[0; 12]].concat());
    [atom(b"ftyp", b"M4A "), atom(b"moov", &atom(b"trak", &atom(b"mdia", &handler)))].concat()
}

/// Providers spell audio types loosely and drop extensions, so the bytes name
/// the file and decide whether it is taken.
#[test]
fn audio_is_named_by_its_bytes_and_refused_by_them() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let mp3 = |tag: u8| [&b"ID3\x04\0\0\0\0\0\0"[..], &[0xff, 0xfb, 0x90, tag], &[0; 413]].concat();
    let ogg = |id: &[u8]| {
        let mut page = b"OggS\0\x02".to_vec();
        page.extend([0; 20]);
        page.extend([1, id.len() as u8]);
        [page, id.to_vec()].concat()
    };
    let drm = {
        let sinf = atom(b"sinf", &[0; 8]);
        let entry = atom(b"enca", &[&[0; 28][..], &sinf].concat());
        let stsd = atom(b"stsd", &[&[0; 4][..], &1u32.to_be_bytes(), &entry].concat());
        let handler = atom(b"hdlr", &[&[0; 8][..], b"soun", &[0; 12]].concat());
        let media = atom(b"mdia", &[handler, atom(b"minf", &atom(b"stbl", &stsd))].concat());
        [atom(b"ftyp", b"M4A "), atom(b"moov", &atom(b"trak", &media))].concat()
    };
    let import = |name: &str, mime: Option<&str>, bytes: &[u8]| {
        let source = dir.path().join("source");
        std::fs::write(&source, bytes).unwrap();
        let (request, events) = import_file(&library, File::open(&source).unwrap(), name, mime);
        events
            .into_iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { request_id, .. } if request_id == request => Some(Ok(())),
                LibraryEvent::ImportFailed { request_id, error } if request_id == request => Some(Err(error)),
                _ => None,
            })
            .unwrap()
    };
    for (name, mime, bytes, file) in [
        ("One", Some("audio/mpeg"), mp3(1), "One.mp3"),
        ("Two", Some("application/octet-stream"), mp3(2), "Two.mp3"),
        ("Three", None, ogg(b"OpusHead"), "Three.opus"),
        ("Four", Some("application/ogg"), ogg(b"\x01vorbis"), "Four.ogg"),
        ("Five", Some("audio/x-flac"), b"fLaC\x80\0\0\x22".iter().copied().chain([0; 34]).collect(), "Five.flac"),
        // The type is wrong, the bytes aren't.
        ("Six", Some("audio/mpeg"), mp4(b"soun"), "Six.m4a"),
        ("Seven", Some("audio/x-m4b"), mp4(b"soun").into_iter().chain(atom(b"free", b"7")).collect(), "Seven.m4b"),
    ] {
        assert_eq!(import(name, mime, &bytes), Ok(()), "{name}");
        assert!(dir.path().join("files/books").join(file).is_file(), "{file}");
    }
    for (name, mime, bytes, refusal) in [
        ("Locked", Some("audio/mp4"), drm, ImportError::Drm),
        ("Film.m4a", None, mp4(b"vide"), ImportError::Video),
        ("Film", Some("video/mp4"), mp4(b"vide"), ImportError::UnsupportedFormat),
        ("Unknown", Some("application/octet-stream"), b"MZ\x90\0".to_vec(), ImportError::UnsupportedFormat),
    ] {
        assert_eq!(import(name, mime, &bytes), Err(refusal), "{name}");
    }
    let lying = import("Text.mp3", Some("audio/mpeg"), b"not audio at all");
    assert!(matches!(lying, Err(ImportError::InvalidBook { .. })), "{lying:?}");
    // A track imported before is known again, whatever it is called now.
    assert!(matches!(import("Again.mp3", None, &mp3(1)), Err(ImportError::Duplicate { .. })));
}

/// The phone plays audio (`allow_audio`), so an audiobook imports like any
/// book.
#[test]
fn an_audiobook_is_imported() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let source = dir.path().join("source");
    std::fs::write(&source, mp4(b"soun")).unwrap();
    let (request, events) = import_file(&library, File::open(&source).unwrap(), "Dune.m4b", None);
    assert!(
        events.iter().any(|event| matches!(
            event,
            LibraryEvent::Imported { request_id, book } if *request_id == request && book.title == "Dune"
        )),
        "{events:?}"
    );

    // Its record says what it is, and the filter and player cover know it.
    let (_, _) = import_file(&library, fixture("library2.epub"), "quiet.epub", None);
    let listed = |media| {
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
                    media,
                },
                LibraryQuerySource::Library,
            )
            .unwrap();
        wait_event(&library, |e| matches!(e, LibraryEvent::Listing { request_id, .. } if *request_id == request))
            .into_iter()
            .find_map(|e| match e {
                LibraryEvent::Listing { request_id, listing } if request_id == request => Some(listing.books),
                _ => None,
            })
            .unwrap()
    };
    let audiobooks = listed(LibraryMediaFilter::Audiobooks);
    let [audiobook] = &audiobooks[..] else { panic!("{audiobooks:?}") };
    let audio = audiobook.audio.as_ref().expect("audio metadata");
    assert_eq!((audio.kind, audio.square_cover, audio.time_left_ms), (AudioKind::Audiobook, true, None));
    let books = listed(LibraryMediaFilter::Books);
    let [book] = &books[..] else { panic!("{books:?}") };
    assert_eq!((book.title.as_str(), &book.audio), ("Quiet & Calm", &None));

    let cover = |id: &str| {
        let request = library.request_player_cover(id.to_owned()).unwrap();
        wait_event(&library, |e| matches!(e, LibraryEvent::Cover { request_id, .. } if *request_id == request))
            .into_iter()
            .find_map(|e| match e {
                LibraryEvent::Cover { request_id, png, .. } if request_id == request => Some(png),
                _ => None,
            })
            .unwrap()
    };
    // A PNG's header holds its width and height.
    let size = |png: Vec<u8>| [16, 20].map(|at| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()));
    assert_eq!(cover(&book.id).map(size), Some([576, 864]));
    assert_eq!(cover(&audiobook.id), None, "no art");
    assert!(library.request_player_cover("missing".into()).is_err());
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
    assert_eq!(import::resolved_name("Vol. 2", Some("application/epub+zip"), b"").unwrap(), "Vol. 2.epub");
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
    use verso_core::library::{audiobook, intake};
    let (book, long) = (intake::MAX_BOOK_BYTES, audiobook::MAX_BYTES);
    // A 32-bit build's engine can't read a larger one.
    let epub = if cfg!(target_pointer_width = "32") { (book, SizeLimit::Book) } else { (long, SizeLimit::EpubOrAudio) };
    for (name, most, expected) in [
        ("huge.pdf", book, SizeLimit::Book),
        ("huge.epub", epub.0, epub.1),
        ("huge.m4b", long, SizeLimit::EpubOrAudio),
        ("huge.cbz", long, SizeLimit::Comic),
        ("huge.cbt", long, SizeLimit::Comic),
    ] {
        let path = dir.path().join(name);
        File::create(&path).unwrap().set_len(most + 1).unwrap();
        let (request, events) = import_file(&library, File::open(&path).unwrap(), name, None);
        assert!(
            events.iter().any(|event| matches!(
                event,
                LibraryEvent::ImportFailed { request_id, error: ImportError::TooLarge { limit } }
                    if *request_id == request && *limit == expected
            )),
            "{name}: {events:?}"
        );
    }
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
