//! Book details and folder routes.

use super::super::details::{MAX_SYNOPSIS_CHARS, details_folder, folder_display_name, plain_synopsis, root_labels};
use super::super::without_bookless_root;
use super::*;
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use verso_core::library::Cover;

fn wait_index_book(library: &Library, id: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let _ = library.drain().unwrap();
        if library.current_index().is_some_and(|index| index.books.iter().any(|book| book.id == id)) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for the library index to include {id}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn details_include_synopsis_metadata_links_and_file_information() {
    use std::io::Read;

    let (dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
    let rich_id = import_fixture(&library, "rich.md", "Field Notes.md");
    let mut bytes = Vec::new();
    fixture("tale.fb2").read_to_end(&mut bytes).unwrap();
    // A second copy differs only by trailing whitespace, so the library
    // keeps both books and their shared Fantasy tag becomes a genre group.
    bytes.push(b'\n');
    let second = dir.path().join("tale-second.fb2");
    std::fs::write(&second, bytes).unwrap();
    let (_request, events) = import_file(&library, File::open(&second).unwrap(), "tale-second.fb2", None);
    let tale_id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .expect("imported second tale");
    let _first_tale = import_fixture(&library, "tale.fb2", "tale-first.fb2");
    wait_index_book(&library, &tale_id);

    let details = request_details(&library, rich_id);
    assert_eq!(
        details.synopsis.as_deref(),
        Some("Practical notes on layouts, tables, code blocks, task lists, and footnotes in Markdown.")
    );
    let authors: Vec<&str> = details.authors.iter().map(|author| author.name.as_str()).collect();
    assert_eq!(authors, ["Ada Lovelace", "Charles Babbage"]);
    assert!(details.authors.iter().all(|author| !author.key.is_empty()));
    assert_eq!(details.series.as_ref().map(|series| series.name.as_str()), Some("Verso Guides"));
    assert!(details.series.as_ref().is_some_and(|series| !series.key.is_empty()));
    assert_eq!(details.file_name, "Field Notes.md");
    assert!(details.file_size > 0);
    assert_eq!(details.language, "en");
    assert!(!details.added_day.is_empty());
    assert!(details.folder.is_some(), "the imported book is in the library folder");

    let tale = request_details(&library, tale_id);
    assert!(tale.genres.iter().any(|genre| genre.name == "Fantasy" && !genre.key.is_empty()));
    assert!(tale.synopsis.is_some(), "FB2 annotation is read as the synopsis");
}

#[test]
fn a_newer_details_request_supersedes_only_its_own_consumers() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
    let id = import_fixture(&library, "tale.fb2", "tale.fb2");
    wait_index_book(&library, &id);

    let ask = |consumer| library.request_details(id.clone(), consumer).unwrap();
    let older = ask(DetailsConsumer::Library);
    let others = [ask(DetailsConsumer::Import), ask(DetailsConsumer::Reader)];
    let newer = ask(DetailsConsumer::Library);
    // The job thread answers in order, so the last reply comes after the others.
    let events =
        wait_event(&library, |event| matches!(event, LibraryEvent::Details { request_id, .. } if *request_id == newer));
    let answered: Vec<u64> = events
        .iter()
        .filter_map(|event| match event {
            LibraryEvent::Details { request_id, .. } => Some(*request_id),
            _ => None,
        })
        .collect();
    assert_eq!(answered, [others[0], others[1], newer], "without {older}");
}

#[test]
fn details_count_the_books_saved_passages() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
    let id = import_fixture(&library, "rich.md", "Field Notes.md");
    wait_index_book(&library, &id);
    assert_eq!(request_details(&library, id.clone()).annotations, 0, "no saved passages yet");

    let key = {
        let index = library.current_index().unwrap();
        let book = index.books.iter().find(|book| book.id == id).unwrap();
        if book.annotation_id.is_empty() { book.id.clone() } else { book.annotation_id.clone() }
    };
    let mut collection = verso_core::annotations::Collection::load(&app.store, &key).unwrap();
    collection.add(verso_core::annotations::Annotation {
        version: 1,
        kind: Default::default(),
        style: Default::default(),
        color: Default::default(),
        id: "mark-1".into(),
        book: key.clone(),
        fingerprint: String::new(),
        range: verso_core::document::TextRange {
            start: verso_core::document::Position("/body[1]/p[1]/text()[1].0".into()),
            end: verso_core::document::Position("/body[1]/p[1]/text()[1].4".into()),
        },
        quotation: "note".into(),
        created: "2026-12-21 10:00:00 UTC".into(),
        chapter: "First".into(),
        note: None,
        provenance: None,
    });
    collection.commit(&app.store, &key).unwrap();

    assert_eq!(request_details(&library, id).annotations, 1);
}

#[test]
fn details_omit_missing_metadata_and_link_the_minimal_file() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
    let minimal_id = import_fixture(&library, "prose.txt", "minimal.txt");
    wait_index_book(&library, &minimal_id);
    let details = request_details(&library, minimal_id);
    assert_eq!(details.synopsis, None);
    assert!(details.authors.is_empty());
    assert_eq!(details.series, None);
    assert!(details.genres.is_empty());
    assert_eq!(details.file_name, "minimal.txt");
    assert!(details.file_size > 0);
    assert!(details.folder.is_some(), "the folder row is still available");
}

#[test]
fn folder_routes_keep_root_rules_for_single_and_multiple_roots() {
    let book = |path: &str| Book {
        path: PathBuf::from(path),
        id: path.to_owned(),
        annotation_id: String::new(),
        legacy_id: String::new(),
        fingerprint: String::new(),
        fingerprint_attempted: false,
        stamp: Default::default(),
        metadata: Default::default(),
        error: None,
        cover: Cover::Pending,
        available: true,
        metadata_pending: false,
        drm_protected: false,
    };
    let index = LibraryIndex {
        version: LibraryIndex::VERSION,
        books: vec![book("/books/Fiction/Science fiction/dune.epub"), book("/books/top.epub")],
        empty_folders: Vec::new(),
    };
    let collections = Collections::from_index(&index, &[PathBuf::from("/books")], None);
    let empty = HashMap::new();
    let nested = details_folder(&collections, Path::new("/books/Fiction/Science fiction/dune.epub"), &empty).unwrap();
    assert_eq!(nested.name, "Fiction › Science fiction");
    assert_eq!(
        nested.segments,
        vec![
            BookLink { key: "/books/Fiction".into(), name: "Fiction".into() },
            BookLink { key: "/books/Fiction/Science fiction".into(), name: "Science fiction".into() },
        ]
    );
    let top = details_folder(&collections, Path::new("/books/top.epub"), &empty).unwrap();
    assert!(top.name.is_empty());
    assert!(top.segments.is_empty());
}

#[test]
fn a_copies_root_with_only_empty_folders_is_not_shown() {
    let books = PathBuf::from("/books");
    let index = LibraryIndex { empty_folders: vec!["/books/Old/Older".into()], ..Default::default() };
    let collections = Arc::new(Collections::from_index(&index, std::slice::from_ref(&books), None));
    assert!(collections.roots.contains(&books), "the leftovers make the root without the rule");
    let shown = without_bookless_root(collections, &books);
    assert!(shown.roots.is_empty());
    assert!(shown.folders.is_empty());

    let dir = tempfile::tempdir().unwrap();
    let labels = root_labels(&Links::load(dir.path()), &books, "en");
    assert_eq!(labels[&books], "Copies in Verso");
}

#[test]
fn details_folder_maps_linked_and_managed_root_labels_when_multiple_roots_exist() {
    let make_book = |id: &str, path: &str| Book {
        path: PathBuf::from(path),
        id: id.into(),
        annotation_id: String::new(),
        legacy_id: String::new(),
        fingerprint: String::new(),
        fingerprint_attempted: false,
        stamp: Default::default(),
        metadata: Default::default(),
        error: None,
        cover: Cover::Pending,
        available: true,
        metadata_pending: false,
        drm_protected: false,
    };
    let managed = make_book("m1", "/books/SciFi/local.epub");
    let linked = make_book("l1", "/verso-linked/store/1-deadbeef/Classics/odyssey.epub");
    let managed_top = make_book("m2", "/books/top.epub");
    let linked_top = make_book("l2", "/verso-linked/store/1-deadbeef/top.epub");

    let index = LibraryIndex {
        books: vec![managed.clone(), linked.clone(), managed_top.clone(), linked_top.clone()],
        ..Default::default()
    };
    let collections = Collections::from_index(&index, &[PathBuf::from("/books")], None);
    let labels = HashMap::from([
        (PathBuf::from("/books"), "Verso".to_owned()),
        (PathBuf::from("/verso-linked/store/deadbeef"), "Downloads".to_owned()),
    ]);

    let linked_folder = details_folder(&collections, &linked.path, &labels).unwrap();
    assert_eq!(linked_folder.name, "Downloads › Classics");
    assert_eq!(
        linked_folder.segments,
        vec![
            BookLink { key: "/verso-linked/store/deadbeef".into(), name: "Downloads".into() },
            BookLink { key: "/verso-linked/store/deadbeef/Classics".into(), name: "Classics".into() },
        ]
    );

    let managed_folder = details_folder(&collections, &managed.path, &labels).unwrap();
    assert_eq!(managed_folder.name, "Verso › SciFi");
    assert_eq!(
        managed_folder.segments,
        vec![
            BookLink { key: "/books".into(), name: "Verso".into() },
            BookLink { key: "/books/SciFi".into(), name: "SciFi".into() },
        ]
    );

    // The finish screen's folder line: the last name below a root, a
    // root's label at the top level of several roots, and empty for a
    // book directly in the single root (the UI words it as the library).
    assert_eq!(folder_display_name(&linked, &collections, &labels), "Classics");
    assert_eq!(folder_display_name(&managed, &collections, &labels), "SciFi");
    assert_eq!(folder_display_name(&linked_top, &collections, &labels), "Downloads");
    assert_eq!(folder_display_name(&managed_top, &collections, &labels), "Verso");
    let single = Collections::from_index(
        &LibraryIndex { books: vec![managed_top.clone()], ..Default::default() },
        &[PathBuf::from("/books")],
        None,
    );
    assert_eq!(folder_display_name(&managed_top, &single, &labels), "");
}

#[test]
fn plain_synopsis_strips_html_decodes_entities_and_drops_empty_markup() {
    let html = "<p>First <i>italic</i> &amp; bold.</p><p>Second<br/>line &mdash; end.</p>";
    let plain = plain_synopsis(html).expect("plain synopsis");
    assert!(!plain.contains('<') && !plain.contains('>'), "got: {plain}");
    assert!(plain.contains("First italic & bold."), "got: {plain}");
    assert!(plain.contains("Second") && plain.contains("line \u{2014} end."), "got: {plain}");

    assert_eq!(plain_synopsis("<p>   </p><br/>"), None);
    assert_eq!(plain_synopsis("   \n\t  "), None);

    let plain_multi = plain_synopsis("Paragraph one.\n\nParagraph two.").unwrap();
    assert_eq!(plain_multi, "Paragraph one.\n\nParagraph two.");

    let huge = "a".repeat(MAX_SYNOPSIS_CHARS + 500);
    assert_eq!(plain_synopsis(&huge).unwrap().chars().count(), MAX_SYNOPSIS_CHARS);
}
