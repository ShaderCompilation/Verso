//! User collections.

use super::super::collections::{COLLECTION_COVER_KEYS, available_books, collection_summary};
use super::*;
use verso_core::library::Cover;

fn wait_collection_edits(library: &Library, requests: &[u64]) -> Vec<LibraryEvent> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut all = Vec::new();
    loop {
        all.extend(library.drain().unwrap());
        if requests.iter().all(|request| {
            all.iter().any(
                |event| matches!(event, LibraryEvent::CollectionEdited { request_id, .. } if request_id == request),
            )
        }) {
            return all;
        }
        assert!(Instant::now() < deadline, "timed out waiting for collection edits; got {all:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn collection_edit(library: &Library, request: u64) -> (Option<CollectionChange>, Option<CollectionError>) {
    let events = wait_collection_edits(library, &[request]);
    events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::CollectionEdited { request_id, change, error } if *request_id == request => {
                Some((change.clone(), error.clone()))
            }
            _ => None,
        })
        .unwrap()
}

fn collection_edit_ok(library: &Library, request: u64) -> CollectionChange {
    let (change, error) = collection_edit(library, request);
    assert!(error.is_none(), "unexpected collection error: {error:?}");
    change.expect("collection change")
}

fn collection_undo(library: &Library, request: u64) -> (Option<CollectionChange>, Option<CollectionError>) {
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::CollectionUndo { request_id, .. } if *request_id == request),
    );
    events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::CollectionUndo { request_id, change, error } if *request_id == request => {
                Some((change.clone(), error.clone()))
            }
            _ => None,
        })
        .unwrap()
}

fn listed_collections(library: &Library) -> (Vec<CollectionSummary>, Option<CollectionError>) {
    let request = library.request_collections().unwrap();
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::Collections { request_id, .. } if *request_id == request),
    );
    events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::Collections { request_id, collections, error } if *request_id == request => {
                Some((collections.clone(), error.clone()))
            }
            _ => None,
        })
        .unwrap()
}

fn holding_collections(library: &Library, ids: Vec<String>) -> (Vec<String>, Option<CollectionError>) {
    let request = library.request_collections_holding(ids).unwrap();
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::CollectionsHolding { request_id, .. } if *request_id == request),
    );
    events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::CollectionsHolding { request_id, ids, error } if *request_id == request => {
                Some((ids.clone(), error.clone()))
            }
            _ => None,
        })
        .unwrap()
}

#[test]
fn collection_queries_count_available_books_take_ready_covers_and_hold_sets() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");
    wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Snapshot { snapshot }
                if [&a, &b].iter().all(|id| snapshot.books.iter().any(|book| &book.id == *id))
        )
    });
    let first =
        collection_edit(&library, library.create_collection("Favorites".into(), vec![a.clone(), b.clone()]).unwrap())
            .0
            .unwrap();
    let second =
        collection_edit(&library, library.create_collection("Overlap".into(), vec![b.clone(), b.clone()]).unwrap())
            .0
            .unwrap();
    assert_eq!(second.books, vec![b.clone()], "creating deduplicates books");
    let (listed, error) = listed_collections(&library);
    assert!(error.is_none());
    assert_eq!(listed.len(), 2);
    assert_eq!((listed[0].id.as_str(), listed[0].available_count), (first.id.as_str(), 2));
    assert_eq!((listed[1].id.as_str(), listed[1].available_count), (second.id.as_str(), 1));
    assert!(listed[0].cover_keys.len() <= COLLECTION_COVER_KEYS);

    // Cover keys come from available member books in collection order, up to four.
    let mut index = (*library.worker().current()).clone();
    for book in &mut index.books {
        if book.id == a {
            book.cover = Cover::Ready("cover-a".into());
        } else if book.id == b {
            book.cover = Cover::Ready("cover-b".into());
        }
    }
    let stored = app.store.collections().unwrap();
    let books = available_books(&index);
    let summary = collection_summary(&stored[0], &books);
    assert_eq!(summary.cover_keys, vec!["cover-a", "cover-b"]);
    assert_eq!(collection_summary(&stored[1], &books).cover_keys, vec!["cover-b"]);
    for book in &mut index.books {
        if book.id == a {
            book.available = false;
        }
    }
    let books = available_books(&index);
    let hidden = collection_summary(&stored[0], &books);
    assert_eq!(hidden.available_count, 1);
    assert_eq!(hidden.cover_keys, vec!["cover-b"]);

    let (ids, error) = holding_collections(&library, vec![a.clone(), b.clone()]);
    assert!(error.is_none());
    assert_eq!(ids, vec![first.id.clone()]);
    let (ids, _) = holding_collections(&library, vec![b.clone()]);
    assert_eq!(ids, vec![first.id.clone(), second.id.clone()], "saved order");
    collection_edit(&library, library.add_to_collection(second.id.clone(), vec![a.clone()]).unwrap());
    let (ids, _) = holding_collections(&library, vec![a.clone(), b.clone()]);
    assert_eq!(ids, vec![first.id, second.id]);
}

#[test]
fn collection_edits_are_single_changes_undo_latest_and_survive_restart_without_moving_files() {
    let waker = TestWaker::new();
    let dir = tempfile::tempdir().unwrap();
    let config = crate::app::AppConfig {
        files_dir: dir.path().join("files").display().to_string(),
        cache_dir: dir.path().join("cache").display().to_string(),
    };
    let (a, b, first_id, second_id, third_id) = {
        let app = crate::app::App::new(config.clone(), waker.clone()).unwrap();
        let library = app.library().unwrap();
        wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Snapshot { snapshot }
                    if [&a, &b].iter().all(|id| snapshot.books.iter().any(|book| &book.id == *id))
            )
        });

        // Two quick edits back to back both land.
        let r1 = library.create_collection("One".into(), vec![a.clone()]).unwrap();
        let r2 = library.create_collection("Two".into(), vec![b.clone()]).unwrap();
        let events = wait_collection_edits(&library, &[r1, r2]);
        let change_of = |request: u64| {
            events
                .iter()
                .find_map(|event| match event {
                    LibraryEvent::CollectionEdited { request_id, change, error } if *request_id == request => {
                        assert!(error.is_none());
                        change.clone()
                    }
                    _ => None,
                })
                .unwrap()
        };
        let first = change_of(r1);
        let second = change_of(r2);
        assert_eq!((first.action, first.name.as_deref()), (CollectionAction::Create, Some("One")));
        assert_eq!(first.books, vec![a.clone()]);
        assert_eq!(first.collections.len(), 1);
        assert_eq!(first.collections[0].available_count, 1);
        assert_eq!((second.action, second.name.as_deref()), (CollectionAction::Create, Some("Two")));
        assert_eq!(second.books, vec![b.clone()]);
        let one = first.id.clone();
        let two = second.id.clone();

        // Adding a member twice changes nothing and has nothing to undo.
        let duplicate = collection_edit_ok(&library, library.add_to_collection(one.clone(), vec![a.clone()]).unwrap());
        assert_eq!(duplicate.action, CollectionAction::AddBooks);
        assert!(duplicate.books.is_empty() && duplicate.collections.is_empty());
        let duplicate_request = library.add_to_collection(one.clone(), vec![a.clone()]).unwrap();
        collection_edit_ok(&library, duplicate_request);
        let undo_duplicate = library.undo_collection_action(duplicate_request).unwrap();
        let (change, error) = collection_undo(&library, undo_duplicate);
        assert!(change.is_none() && error.is_none());

        // An older Undo notice cannot undo a newer edit; the latest Undo does.
        let rename_request = library.rename_collection(one.clone(), "First".into()).unwrap();
        let renamed = collection_edit_ok(&library, rename_request);
        assert_eq!((renamed.action, renamed.name.as_deref()), (CollectionAction::Rename, Some("First")));
        let add_b = library.add_to_collection(one.clone(), vec![b.clone()]).unwrap();
        let added = collection_edit_ok(&library, add_b);
        assert_eq!(added.books, vec![b.clone()]);
        assert_eq!(added.collections[0].available_count, 2);
        let old_undo = library.undo_collection_action(rename_request).unwrap();
        let (old_change, old_error) = collection_undo(&library, old_undo);
        assert!(old_change.is_none() && old_error.is_none(), "an older notice does nothing");
        assert_eq!(listed_collections(&library).0[0].name, "First");
        assert_eq!(listed_collections(&library).0[0].available_count, 2);
        let undo_add = library.undo_collection_action(add_b).unwrap();
        let (undone, error) = collection_undo(&library, undo_add);
        assert!(error.is_none());
        let undone = undone.unwrap();
        assert_eq!(undone.action, CollectionAction::Undo);
        assert_eq!(undone.books, vec![b.clone()]);
        assert_eq!(undone.collections[0].name, "First");
        assert_eq!(undone.collections[0].available_count, 1);
        assert_eq!(app.store.collections().unwrap()[0].books, vec![a.clone()]);

        // Move a from One to Three, then undo it.
        let r3 = library.create_collection("Three".into(), vec![]).unwrap();
        let third = collection_edit_ok(&library, r3);
        let three = third.id.clone();
        let r_move = library.move_to_collection(one.clone(), three.clone(), vec![a.clone()]).unwrap();
        let moved = collection_edit_ok(&library, r_move);
        assert_eq!(
            (moved.action, moved.id.as_str(), moved.other_id.as_deref()),
            (CollectionAction::MoveBooks, one.as_str(), Some(three.as_str()))
        );
        assert_eq!(moved.books, vec![a.clone()]);
        let counts: Vec<_> = moved.collections.iter().map(|c| (c.id.clone(), c.available_count)).collect();
        assert_eq!(counts, vec![(one.clone(), 0), (three.clone(), 1)]);
        let undo_move = library.undo_collection_action(r_move).unwrap();
        let (undone_move, error) = collection_undo(&library, undo_move);
        assert!(error.is_none());
        let undone_move = undone_move.unwrap();
        assert_eq!(undone_move.books, vec![a.clone()]);
        assert_eq!(app.store.collections().unwrap()[0].books, vec![a.clone()]);
        assert!(app.store.collections().unwrap()[2].books.is_empty());

        // Delete Three and undo it; it returns in saved order.
        let delete_request = library.delete_collection(three.clone()).unwrap();
        let deleted = collection_edit_ok(&library, delete_request);
        assert_eq!((deleted.action, deleted.name.as_deref()), (CollectionAction::Delete, Some("Three")));
        assert!(listed_collections(&library).0.iter().all(|c| c.id != three));
        let undo_delete = library.undo_collection_action(delete_request).unwrap();
        let (undone_delete, error) = collection_undo(&library, undo_delete);
        assert!(error.is_none());
        let undone_delete = undone_delete.unwrap();
        assert_eq!(undone_delete.collections.len(), 1);
        assert_eq!(undone_delete.collections[0].id, three);
        assert_eq!(undone_delete.collections[0].name, "Three");
        assert_eq!(
            listed_collections(&library).0.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["First", "Two", "Three"]
        );
        (a, b, one, two, three)
    };
    let app = crate::app::App::new(config, waker).unwrap();
    let library = app.library().unwrap();
    let (listed, error) = listed_collections(&library);
    assert!(error.is_none());
    assert_eq!(listed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["First", "Two", "Three"]);
    let stored = app.store.collections().unwrap();
    assert_eq!((stored[0].id.as_str(), stored[0].books.clone()), (first_id.as_str(), vec![a.clone()]));
    assert_eq!((stored[1].id.as_str(), stored[1].books.clone()), (second_id.as_str(), vec![b.clone()]));
    assert_eq!((stored[2].id.as_str(), stored[2].books.len()), (third_id.as_str(), 0));
    let text = std::fs::read_to_string(app.paths.data.join("collections.json")).unwrap();
    assert!(!text.contains(".epub") && !text.contains("books/"), "only ids, no paths: {text}");
    assert!(std::fs::read_dir(&app.paths.library_folders[0]).unwrap().count() >= 2);
}

#[test]
fn deleting_a_book_removes_it_from_collections_but_a_missing_file_keeps_membership() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");
    wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Snapshot { snapshot }
                if [&a, &b].iter().all(|id| snapshot.books.iter().any(|book| &book.id == *id))
        )
    });
    let collection =
        collection_edit_ok(&library, library.create_collection("Keep".into(), vec![a.clone(), b.clone()]).unwrap());
    let path_of = |id: &str| library.worker().current().books.iter().find(|book| book.id == id).unwrap().path.clone();
    let path = path_of(&a);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let _ = library.rescan();
    wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Snapshot { snapshot }
                if snapshot.books.iter().any(|book| book.id == a && !book.available)
        )
    });
    let stored = app.store.collections().unwrap();
    assert_eq!(stored[0].books, vec![a.clone(), b.clone()], "a missing file keeps membership");
    assert_eq!(listed_collections(&library).0[0].available_count, 1);
    std::fs::write(&path, bytes).unwrap();
    let _ = library.rescan();
    wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Snapshot { snapshot }
                if snapshot.books.iter().any(|book| book.id == a && book.available)
        )
    });
    assert_eq!(listed_collections(&library).0[0].available_count, 2);

    let request = library.delete(vec![a.clone()]).unwrap();
    wait_event(&library, |event| matches!(event, LibraryEvent::Deleted { request_id, .. } if *request_id == request));
    let stored = app.store.collections().unwrap();
    assert_eq!(stored[0].id, collection.id);
    assert_eq!(stored[0].books, vec![b.clone()]);
    let (listed, _) = listed_collections(&library);
    assert_eq!(listed[0].available_count, 1);
    let (holding, _) = holding_collections(&library, vec![a]);
    assert!(holding.is_empty());
}
