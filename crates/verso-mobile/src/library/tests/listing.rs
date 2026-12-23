//! Listings, scope books and the next book.

use super::super::listing::build_listing;
use super::*;
use crate::bridge::Lane;
use std::path::Path;
use verso_core::library::groups::ReadingStatus;
use verso_core::library::search::SearchCache;
use verso_core::library::sort::Ranks;
use verso_core::store::BookState;
use verso_core::store::collections::Collection as StoredCollection;

#[test]
fn library_and_home_queries_keep_separate_generations() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let listing = |id| LibraryEvent::Listing {
        request_id: id,
        listing: LibraryListing { books: Vec::new(), groups: Vec::new(), series_order: false, folder: None },
    };
    let home = library.bridge.issue(Lane::HomeQuery);
    let old_library = library.bridge.issue(Lane::LibraryQuery);
    let new_library = library.bridge.issue(Lane::LibraryQuery);
    assert!(!library.bridge.post(Lane::LibraryQuery, old_library, listing(1)));
    assert!(library.bridge.post(Lane::HomeQuery, home, listing(2)), "a Library query doesn't drop Home's");
    assert!(library.bridge.post(Lane::LibraryQuery, new_library, listing(3)));
    let events = library.drain().unwrap();
    assert!(events.contains(&listing(2)), "{events:?}");
    assert!(events.contains(&listing(3)), "{events:?}");
    assert!(!events.contains(&listing(1)), "{events:?}");

    // A real pair of requests from different sources both answer; the older Library
    // request from the same source is superseded.
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
    let query = |browse| LibraryQuery {
        query: String::new(),
        sort: LibrarySort::Title,
        group_sort: LibraryGroupSort::Name,
        browse,
        folder: None,
        group: None,
        series: None,
    };
    let old = library.request_listing(query(LibraryBrowse::AllBooks), LibraryQuerySource::Library).unwrap();
    let new = library.request_listing(query(LibraryBrowse::Authors), LibraryQuerySource::Library).unwrap();
    let home = library.request_listing(query(LibraryBrowse::AllBooks), LibraryQuerySource::Home).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    while seen.len() < 2 {
        for event in library.drain().unwrap() {
            if let LibraryEvent::Listing { request_id, .. } = &event {
                seen.insert(*request_id);
            }
            all.push(event);
        }
        assert!(Instant::now() < deadline, "both unrelated listings answer: {all:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(seen.contains(&new) && seen.contains(&home), "{all:?}");
    assert!(!all.contains(&listing(old)), "the older Library query is dropped: {all:?}");
}

#[test]
fn listing_uses_core_search_sort_and_groups() {
    use verso_core::library::{Metadata, Stamp};
    let make = |id: usize, title: &str, authors: &str, series: &str, index: &str, modified: u64| {
        let mut book = verso_core::library::selection_tests::book(id);
        book.metadata = Metadata {
            title: title.to_owned(),
            authors: authors.to_owned(),
            series: series.to_owned(),
            series_index: index.to_owned(),
            ..Default::default()
        };
        book.stamp = Stamp { modified_secs: modified, ..Default::default() };
        book
    };
    let index = LibraryIndex {
        version: LibraryIndex::VERSION,
        books: vec![
            make(0, "Café", "Le Guin, Ursula K.", "Earthsea", "2", 10),
            make(1, "The Hobbit", "Ursula K. Le Guin", "Earthsea", "1", 20),
            make(2, "Alpha", "", "", "", 30),
        ],
        empty_folders: Vec::new(),
    };
    let roots = [PathBuf::from("/books")];
    let collections = Collections::from_index(&index, &roots, None);
    let groups = Groups::build(&index, &collections);
    let mut search = SearchCache::default();
    search.sync(&index);
    let ranks: Ranks = [("0".to_owned(), 2), ("1".to_owned(), 0), ("2".to_owned(), 1)].into_iter().collect();
    let states = |i: usize| match i {
        0 => (ReadingStatus::Reading, 4200, false, false),
        1 => (ReadingStatus::Finished, 10_000, false, false),
        _ => (ReadingStatus::Unread, 0, false, false),
    };
    let mut listing = |query: &str,
                       sort: LibrarySort,
                       browse: LibraryBrowse,
                       group: Option<&str>,
                       series: Option<&str>,
                       ranks: &Ranks| {
        build_listing(
            &index,
            &collections,
            &groups,
            &[],
            &mut search,
            ranks,
            &states,
            None,
            &LibraryQuery {
                query: query.to_owned(),
                sort,
                group_sort: LibraryGroupSort::Name,
                browse,
                folder: None,
                group: group.map(str::to_owned),
                series: series.map(str::to_owned),
            },
        )
    };
    fn ids(listing: &LibraryListing) -> Vec<&str> {
        listing.books.iter().map(|book| book.id.as_str()).collect()
    }

    let all = listing("", LibrarySort::Title, LibraryBrowse::AllBooks, None, None, &ranks);
    assert_eq!(ids(&all), ["2", "0", "1"]);
    assert_eq!(all.books[1].series_number, "2");
    assert_eq!(all.books[1].status, BookStatus::Reading);
    assert_eq!(all.books[1].progress, 4200);
    assert_eq!(all.books[2].status, BookStatus::Finished);
    assert!(all.groups.is_empty());

    let found = listing("CAFE", LibrarySort::Title, LibraryBrowse::AllBooks, None, None, &ranks);
    assert_eq!(ids(&found), ["0"]);
    let found = listing("ursula", LibrarySort::Title, LibraryBrowse::AllBooks, None, None, &ranks);
    assert_eq!(ids(&found), ["0", "1"]);
    let found = listing("1.epub", LibrarySort::Title, LibraryBrowse::AllBooks, None, None, &ranks);
    assert_eq!(ids(&found), ["1"], "search matches filenames");

    let authors = listing("", LibrarySort::Title, LibraryBrowse::Authors, None, None, &ranks);
    assert_eq!(authors.groups.len(), 2);
    assert_eq!(authors.groups[0].book_count, 2);
    assert_eq!(authors.groups[1].key, "");
    assert_eq!(authors.groups[1].book_count, 1);
    let author_key = &groups.authors[0].key;
    let in_author = listing("", LibrarySort::Series, LibraryBrowse::Authors, Some(author_key), None, &ranks);
    assert_eq!(ids(&in_author), Vec::<&str>::new(), "nested series books aren't loose");
    assert_eq!(in_author.groups.len(), 1, "the shared series is a sub-folder");
    let in_series = listing(
        "",
        LibrarySort::Title,
        LibraryBrowse::Authors,
        Some(author_key),
        Some(&in_author.groups[0].key),
        &ranks,
    );
    assert_eq!(ids(&in_series), ["1", "0"], "books inside a series stay in series order");
    assert!(in_series.series_order);

    let series = listing("", LibrarySort::Title, LibraryBrowse::Series, None, None, &ranks);
    assert_eq!(series.groups.len(), 2);
    assert_eq!(series.groups[0].book_count, 2);
    assert_eq!(series.groups[1].key, "");

    let added = listing("", LibrarySort::RecentlyAdded, LibraryBrowse::AllBooks, None, None, &ranks);
    assert_eq!(ids(&added), ["2", "1", "0"]);
    let recent = listing("", LibrarySort::RecentlyRead, LibraryBrowse::AllBooks, None, None, &ranks);
    assert_eq!(ids(&recent), ["1", "2", "0"]);
}

#[test]
fn listing_covers_status_collections_folders_and_group_sorts() {
    let make = |id: usize, path: &str, title: &str, authors: &str, series: &str, index: &str| {
        let mut book = verso_core::library::selection_tests::book(id);
        book.path = path.into();
        book.cover = verso_core::library::Cover::Ready(format!("cover-{id}"));
        book.metadata = verso_core::library::Metadata {
            title: title.into(),
            authors: authors.into(),
            series: series.into(),
            series_index: index.into(),
            ..Default::default()
        };
        book
    };
    let index = LibraryIndex {
        version: LibraryIndex::VERSION,
        books: vec![
            make(0, "/books/Fiction/a.epub", "A", "Zed", "Saga", "1"),
            make(1, "/books/Fiction/b.epub", "B", "Amy", "Saga", "2"),
            make(2, "/books/Other/c.epub", "C", "Amy", "", ""),
            make(3, "/books/Other/d.epub", "D", "", "", ""),
        ],
        empty_folders: Vec::new(),
    };
    let roots = [PathBuf::from("/books")];
    let collections = Collections::from_index(&index, &roots, None);
    let groups = Groups::build(&index, &collections);
    let users: Vec<StoredCollection> = serde_json::from_value(serde_json::json!([
        {"id": "f", "name": "Fav", "books": ["0", "2"]},
        {"id": "e", "name": "Empty", "books": []}
    ]))
    .unwrap();
    let statuses =
        [ReadingStatus::Reading, ReadingStatus::Unread, ReadingStatus::Finished, ReadingStatus::DidNotFinish];
    let states = |i: usize| (statuses[i], 1000 * (i as u32 + 1), false, false);
    let mut search = SearchCache::default();
    search.sync(&index);
    let ranks = Ranks::new();
    let list = |search: &mut SearchCache,
                browse: LibraryBrowse,
                group_sort: LibraryGroupSort,
                folder: Option<&str>,
                group: Option<&str>| {
        build_listing(
            &index,
            &collections,
            &groups,
            &users,
            search,
            &ranks,
            &states,
            None,
            &LibraryQuery {
                query: String::new(),
                sort: LibrarySort::Title,
                group_sort,
                browse,
                folder: folder.map(str::to_owned),
                group: group.map(str::to_owned),
                series: None,
            },
        )
    };

    let authors = list(&mut search, LibraryBrowse::Authors, LibraryGroupSort::MostBooks, None, None);
    assert_eq!(authors.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Amy", "Zed", ""]);
    assert_eq!(authors.groups.iter().map(|g| g.book_count).collect::<Vec<_>>(), [2, 1, 1]);
    assert_eq!(authors.groups[0].covers.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["B", "C"]);
    assert_eq!(
        authors.groups[0].covers.iter().map(|c| c.cover_key.as_deref()).collect::<Vec<_>>(),
        [Some("cover-1"), Some("cover-2")]
    );

    let status = list(&mut search, LibraryBrowse::Status, LibraryGroupSort::Name, None, None);
    assert_eq!(
        status.groups.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(),
        ["reading", "unread", "finished", "did-not-finish"]
    );
    let reading = list(&mut search, LibraryBrowse::Status, LibraryGroupSort::Name, None, Some("reading"));
    assert_eq!(reading.books.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["0"]);

    let folders = list(&mut search, LibraryBrowse::Folders, LibraryGroupSort::Name, None, None);
    assert_eq!(folders.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Fiction", "Other"]);
    assert!(folders.books.is_empty());
    let fiction = list(&mut search, LibraryBrowse::Folders, LibraryGroupSort::Name, Some("/books/Fiction"), None);
    assert!(fiction.books.iter().all(|b| b.id == "0" || b.id == "1"));

    let collections_list = list(&mut search, LibraryBrowse::Collections, LibraryGroupSort::MostBooks, None, None);
    assert_eq!(collections_list.groups.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(), ["f", "e"]);
    assert_eq!(collections_list.groups.iter().map(|g| g.book_count).collect::<Vec<_>>(), [2, 0]);
    assert_eq!(collections_list.groups[0].covers.len(), 2);
    assert!(collections_list.groups[1].covers.is_empty(), "an empty collection has no sample covers");
    let favorites = list(&mut search, LibraryBrowse::Collections, LibraryGroupSort::MostBooks, None, Some("f"));
    assert_eq!(favorites.books.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["0", "2"]);
}

#[test]
fn next_book_answers_from_a_scanned_library() {
    use verso_core::library::Metadata;
    use verso_core::library::selection_tests;
    use verso_core::library::worker::stamp;

    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let books_dir = dir.path().join("files/books");
    std::fs::create_dir_all(&books_dir).unwrap();
    let fixture_path = |name: &str| Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures").join(name);
    // The cached index is what the first scan keeps, since the files'
    // stamps match: this is the series metadata the library reads.
    let specs = [
        ("reader.epub", "Dune.epub", "Dune", "Frank Herbert", "Dune", "1"),
        ("library2.epub", "Dune Messiah.epub", "Dune Messiah", "Frank Herbert", "Dune", "2"),
        ("library3.epub", "Children of Dune.epub", "Children of Dune", "Frank Herbert", "Dune", "3"),
        ("images.epub", "The White Plague.epub", "The White Plague", "Frank Herbert", "", ""),
    ];
    let mut books = Vec::new();
    for (i, (source, name, title, author, series, number)) in specs.iter().enumerate() {
        let path = books_dir.join(name);
        std::fs::copy(fixture_path(source), &path).unwrap();
        let mut book = selection_tests::book(i);
        book.stamp = stamp(&std::fs::metadata(&path).unwrap()).unwrap();
        book.path = path;
        book.metadata = Metadata {
            title: (*title).into(),
            authors: (*author).into(),
            series: (*series).into(),
            series_index: (*number).into(),
            version: Metadata::VERSION,
            ..Default::default()
        };
        books.push(book);
    }
    app.store.save_library(&LibraryIndex { version: LibraryIndex::VERSION, books, empty_folders: Vec::new() }).unwrap();
    let library = app.library().unwrap();
    wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.len() == 4 && snapshot.books.iter().all(|book| book.available)),
    );
    let index = library.worker().current();
    let id_of = |title: &str| index.books.iter().find(|book| book.title() == title).unwrap().id.clone();
    let (dune, messiah, children, plague) =
        (id_of("Dune"), id_of("Dune Messiah"), id_of("Children of Dune"), id_of("The White Plague"));

    let next_of = |finished: &str| {
        let request = library.request_next_book(finished.to_owned()).unwrap();
        let events = wait_event(
            &library,
            |event| matches!(event, LibraryEvent::NextBook { request_id, .. } if *request_id == request),
        );
        events
            .into_iter()
            .find_map(|event| match event {
                LibraryEvent::NextBook { request_id, next } if request_id == request => Some(next),
                _ => None,
            })
            .expect("a next book answer")
    };

    // The finished book was marked just before asking, and the next
    // book's own state must come from the store too.
    app.store.save_book(&dune, &BookState { finished: true, status_at: 100, ..Default::default() }).unwrap();
    app.store.save_book(&messiah, &test_state("page", 50, 3300)).unwrap();
    let next = next_of(&dune);
    assert_eq!(next.kind, Some(NextBookKind::Series));
    let book = next.book.expect("the next volume");
    assert_eq!(book.id, messiah);
    assert_eq!(book.status, BookStatus::Reading);
    assert_eq!(book.progress, 3300);
    assert_eq!(next.series, "Dune");
    assert!(!next.ended);
    assert_eq!(next.folder, "", "the books folder is the single root");

    app.store.save_book(&messiah, &BookState { finished: true, status_at: 200, ..Default::default() }).unwrap();
    let next = next_of(&messiah);
    assert_eq!(next.book.expect("the next volume").id, children);
    assert_eq!(next.kind, Some(NextBookKind::Series));
    assert!(!next.ended);

    // The last volume of the series: the folder offers the book beside
    // it, and the screen can say the series is done.
    app.store.save_book(&children, &BookState { finished: true, status_at: 300, ..Default::default() }).unwrap();
    let next = next_of(&children);
    assert_eq!(next.book.expect("a folder book").id, plague);
    assert_eq!(next.kind, Some(NextBookKind::Folder));
    assert!(next.ended);
    assert_eq!(next.series, "Dune");
}

#[test]
fn listing_badges_use_saved_reading_state() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let (_, events) = import_file(&library, fixture("reader.epub"), "reader.epub", None);
    let id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .expect("imported book");
    let has_book = |events: &[LibraryEvent]| {
        events.iter().any(|event| {
            matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id))
        })
    };
    if !has_book(&events) {
        wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id)),
        );
    } else {
        let _ = library.drain().unwrap();
    }
    let query = |sort| LibraryQuery {
        query: String::new(),
        sort,
        group_sort: LibraryGroupSort::Name,
        browse: LibraryBrowse::AllBooks,
        folder: None,
        group: None,
        series: None,
    };
    app.store.save_book(&id, &test_state("page", 40, 4200)).unwrap();
    let request = library.request_listing(query(LibrarySort::Title), LibraryQuerySource::Library).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Listing { request_id, .. } if *request_id == request),
    );
    let listing = events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::Listing { listing, .. } => Some(listing),
            _ => None,
        })
        .unwrap();
    let listed = listing.books.iter().find(|book| book.id == id).expect("listed book");
    assert_eq!(listed.status, BookStatus::Reading);
    assert_eq!(listed.progress, 4200);

    app.store.save_book(&id, &BookState { finished: true, ..test_state("page", 40, 4200) }).unwrap();
    let request = library.request_listing(query(LibrarySort::Title), LibraryQuerySource::Library).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Listing { request_id, .. } if *request_id == request),
    );
    let listing = events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::Listing { listing, .. } => Some(listing),
            _ => None,
        })
        .unwrap();
    let listed = listing.books.iter().find(|book| book.id == id).expect("listed book");
    assert_eq!(listed.status, BookStatus::Finished);
    assert_eq!(listed.progress, 4200);
}

#[test]
fn listing_and_details_events_use_the_core_state() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let (_, events) = import_file(&library, fixture("reader.epub"), "reader.epub", None);
    let id = events
        .iter()
        .find_map(|event| match event {
            LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
            _ => None,
        })
        .expect("imported book");
    let has_book = |events: &[LibraryEvent]| {
        events.iter().any(|event| {
            matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id))
        })
    };
    if !has_book(&events) {
        wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id)),
        );
    } else {
        // The snapshot event arrived with the import; drain once more so the state is current.
        let _ = library.drain().unwrap();
    }
    let request = library
        .request_listing(
            LibraryQuery {
                query: "VERSO".into(),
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
    let listing = events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::Listing { listing, .. } => Some(listing),
            _ => None,
        })
        .unwrap();
    assert_eq!(listing.books.iter().map(|book| &book.id).collect::<Vec<_>>(), [&id]);

    let request = library.request_details(id.clone(), DetailsConsumer::Library).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Details { request_id, .. } if *request_id == request),
    );
    let details = events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::Details { details, .. } => Some(details),
            _ => None,
        })
        .unwrap();
    assert_eq!(details.status, BookStatus::Unread);
    assert!(!details.finished);

    apply_action(&library, BookAction::MarkFinished, std::slice::from_ref(&id));
    let request = library.request_details(id, DetailsConsumer::Library).unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Details { request_id, .. } if *request_id == request),
    );
    let details = events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::Details { details, .. } => Some(details),
            _ => None,
        })
        .unwrap();
    assert_eq!(details.status, BookStatus::Finished);
    assert!(details.finished);
}

#[test]
fn listing_details_and_scope_books_carry_pin_and_hidden_state() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");

    let (_, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
    assert!(error.is_none());
    let (_, _, error) = apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&b));
    assert!(error.is_none());

    let req = library
        .request_scope_books(LibraryQuery {
            query: String::new(),
            sort: LibrarySort::Title,
            group_sort: LibraryGroupSort::Name,
            browse: LibraryBrowse::AllBooks,
            folder: None,
            group: None,
            series: None,
        })
        .unwrap();
    let events = wait_event(
        &library,
        |event| matches!(event, LibraryEvent::ScopeBooks { request_id, .. } if *request_id == req),
    );
    let books = events
        .into_iter()
        .find_map(|event| match event {
            LibraryEvent::ScopeBooks { request_id, books } if request_id == req => Some(books),
            _ => None,
        })
        .expect("scope books");
    let book_a = books.iter().find(|book| book.id == a).expect("book a");
    let book_b = books.iter().find(|book| book.id == b).expect("book b");
    assert!(book_a.pinned && !book_a.hidden);
    assert!(!book_b.pinned && book_b.hidden);

    let details_a = request_details(&library, a);
    assert!(details_a.pinned && !details_a.hidden);
    assert!(details_a.book.pinned && !details_a.book.hidden);
    let details_b = request_details(&library, b);
    assert!(!details_b.pinned && details_b.hidden);
    assert!(!details_b.book.pinned && details_b.book.hidden);
}
