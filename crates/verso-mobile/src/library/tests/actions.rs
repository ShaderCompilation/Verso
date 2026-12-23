//! The shared book actions and their Undo.

use super::*;
use verso_core::library::groups::ReadingStatus;

fn undo_action(library: &Library, action_request_id: u64) -> (Vec<LibraryEvent>, Option<BookActionError>) {
    let request = library.undo_book_action(action_request_id).unwrap();
    let events =
        wait_event(library, |event| matches!(event, LibraryEvent::Undo { request_id, .. } if *request_id == request));
    let error = events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::Undo { request_id, error, .. } if *request_id == request => Some(error.clone()),
            _ => None,
        })
        .flatten();
    (events, error)
}

#[test]
fn shared_actions_follow_status_pin_rules_and_undo_keeps_new_positions() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");
    let c = import_fixture(&library, "library3.epub", "c.epub");
    let d = import_fixture(&library, "lookup.epub", "d.epub");
    app.store.save_book(&a, &test_state("a", 10, 100)).unwrap();
    app.store.save_book(&b, &test_state("b", 20, 200)).unwrap();
    app.store.save_book(&c, &test_state("c", 30, 300)).unwrap();
    app.store.save_book(&d, &test_state("d", 40, 400)).unwrap();
    library.worker.refresh_home();
    wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

    apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
    apply_action(&library, BookAction::Pin, std::slice::from_ref(&b));
    let (_, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&c));
    assert_eq!(error, None);
    let before_a = app.store.book(&a);
    assert!(before_a.pinned());
    let (_, events, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&d));
    assert_eq!(error, Some(BookActionError::PinLimit));
    assert!(!app.store.book(&d).pinned());
    settled_home(&library, events, |home| other_ids(home) == [c.clone(), b.clone(), a.clone()]);

    // Hiding clears the pin; Undo restores hidden and the exact pin order.
    let (hide_request, events, _) = apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&a));
    let hidden = app.store.book(&a);
    assert!(hidden.hidden_from_continue && hidden.pinned_at == 0);
    settled_home(&library, events, |home| other_ids(home) == [c.clone(), b.clone()]);
    let (events, error) = undo_action(&library, hide_request);
    assert_eq!(error, None);
    assert!(events.iter().any(|event| matches!(
        event,
        LibraryEvent::Undo { changed, .. } if changed.as_slice() == std::slice::from_ref(&a)
    )));
    let restored = app.store.book(&a);
    assert_eq!(restored.status_fields(), before_a.status_fields());
    settled_home(&library, events, |home| other_ids(home) == [c.clone(), b.clone(), a.clone()]);

    // Finishing keeps a pin; giving up clears it and skips finished books
    // in a batch. Undo restores status and pins without touching a newer place.
    apply_action(&library, BookAction::MarkFinished, std::slice::from_ref(&c));
    let finished = app.store.book(&c);
    assert!(finished.finished && finished.pinned());
    let (dnf_request, events, error) = apply_action(&library, BookAction::MarkDidNotFinish, &[c.clone(), a.clone()]);
    assert_eq!(error, None);
    assert!(events.iter().any(|event| matches!(
        event,
        LibraryEvent::BookAction { changed, .. } if changed.as_slice() == std::slice::from_ref(&a)
    )));
    let given_up = app.store.book(&a);
    assert!(given_up.did_not_finish && given_up.pinned_at == 0);
    assert!(app.store.book(&c).finished && app.store.book(&c).pinned());

    let mut moved = given_up.clone();
    moved.position = verso_core::document::Position("moved on".into());
    moved.page = 9;
    moved.progress = 9999;
    moved.last_opened = 500;
    app.store.save_book(&a, &moved).unwrap();
    let (events, error) = undo_action(&library, dnf_request);
    assert_eq!(error, None);
    let after = app.store.book(&a);
    assert_eq!(after.status_fields(), before_a.status_fields());
    assert_eq!((after.position.0.as_str(), after.page, after.progress, after.last_opened), ("moved on", 9, 9999, 500));
    settled_home(&library, events, |home| {
        home.current.as_ref().is_some_and(|book| book.book.id == a && book.pinned)
            && other_ids(home) == [c.clone(), b.clone(), d.clone()]
    });
}

#[test]
fn undo_restores_every_book_of_a_batch_and_their_pin_order() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");
    let c = import_fixture(&library, "library3.epub", "c.epub");
    app.store.save_book(&a, &test_state("a", 30, 100)).unwrap();
    app.store.save_book(&b, &test_state("b", 20, 200)).unwrap();
    app.store.save_book(&c, &test_state("c", 10, 300)).unwrap();
    library.worker.refresh_home();
    wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

    apply_action(&library, BookAction::Pin, std::slice::from_ref(&b));
    apply_action(&library, BookAction::Pin, std::slice::from_ref(&c));
    let before_b = app.store.book(&b).status_fields();
    let before_c = app.store.book(&c).status_fields();
    let (unpin_request, events, error) = apply_action(&library, BookAction::Unpin, &[b.clone(), c.clone()]);
    assert_eq!(error, None);
    let changed: Vec<String> = events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::BookAction { changed, .. } => Some(changed.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(changed, [b.clone(), c.clone()]);
    assert!(!app.store.book(&b).pinned());
    assert!(!app.store.book(&c).pinned());
    settled_home(&library, events, |home| {
        other_ids(home) == [b.clone(), c.clone()] && home.others.iter().all(|book| !book.pinned)
    });

    let (events, error) = undo_action(&library, unpin_request);
    assert_eq!(error, None);
    assert_eq!(app.store.book(&b).status_fields(), before_b);
    assert_eq!(app.store.book(&c).status_fields(), before_c);
    let changed: Vec<String> = events
        .iter()
        .rev()
        .find_map(|event| match event {
            LibraryEvent::Undo { changed, .. } => Some(changed.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(changed, [b.clone(), c.clone()]);
    settled_home(&library, events, |home| {
        other_ids(home) == [c.clone(), b.clone()] && home.others.iter().all(|book| book.pinned)
    });
}

#[test]
fn a_batch_that_stops_partway_reports_and_undoes_only_what_it_saved() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");
    app.store.save_book(&a, &test_state("a", 20, 100)).unwrap();
    let before = app.store.book(&a).status_fields();
    // A record that can't be read stops the batch.
    std::fs::create_dir(app.paths.data.join("books").join(format!("{b}.json"))).unwrap();

    let (request, events, error) = apply_action(&library, BookAction::MarkFinished, &[a.clone(), b.clone()]);
    assert!(matches!(error, Some(BookActionError::Failed { .. })), "{error:?}");
    assert!(
        events.iter().any(|event| matches!(event, LibraryEvent::BookAction { changed, .. } if *changed == [a.clone()]))
    );
    assert_ne!(app.store.book(&a).status_fields(), before);

    let (events, error) = undo_action(&library, request);
    assert_eq!(error, None);
    assert!(events.iter().any(|event| matches!(event, LibraryEvent::Undo { changed, .. } if *changed == [a.clone()])));
    assert_eq!(app.store.book(&a).status_fields(), before);
}

#[test]
fn undo_for_an_older_action_does_nothing() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");
    app.store.save_book(&a, &test_state("a", 20, 100)).unwrap();
    app.store.save_book(&b, &test_state("b", 10, 200)).unwrap();
    library.worker.refresh_home();
    wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

    let (pin_a, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
    assert_eq!(error, None);
    let (pin_b, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&b));
    assert_eq!(error, None);

    // A toast for the older pin cannot undo the newer one, and leaves the
    // newer toast's Undo usable.
    let (events, error) = undo_action(&library, pin_a);
    assert_eq!(error, None);
    let changed = events.iter().rev().find_map(|event| match event {
        LibraryEvent::Undo { changed, .. } => Some(changed.clone()),
        _ => None,
    });
    assert_eq!(changed, Some(Vec::new()));
    assert!(app.store.book(&a).pinned() && app.store.book(&b).pinned());

    let (events, error) = undo_action(&library, pin_b);
    assert_eq!(error, None);
    assert_eq!(app.store.book(&b).pinned_at, 0);
    assert!(app.store.book(&a).pinned());
    let changed = events.iter().rev().find_map(|event| match event {
        LibraryEvent::Undo { changed, .. } => Some(changed.clone()),
        _ => None,
    });
    assert_eq!(changed, Some(vec![b]));
}

#[test]
fn undo_keeps_a_newer_finish_after_pinning() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    app.store.save_book(&a, &test_state("a", 10, 100)).unwrap();
    library.worker.refresh_home();
    wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

    let (pin_request, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
    assert_eq!(error, None);
    let pinned = app.store.book(&a);
    assert!(pinned.pinned());
    // The reader finishes the book outside the menu action.
    let mut finished = pinned.clone();
    finished.finished = true;
    finished.status_at = 1234;
    finished.last_opened = 99;
    finished.progress = 10_000;
    app.store.save_book(&a, &finished).unwrap();
    let (_, error) = undo_action(&library, pin_request);
    assert_eq!(error, None);
    let after = app.store.book(&a);
    assert_eq!(after.pinned_at, 0, "the pin is undone");
    assert_eq!((after.finished, after.status_at), (true, 1234), "the newer finish and date stay");
    assert_eq!((after.last_opened, after.progress), (99, 10_000));

    // Finished, its date, re-reading and did-not-finish are one group:
    // a newer status change in the group is never partially undone.
    let (unfinish_request, _, error) = apply_action(&library, BookAction::MarkUnfinished, std::slice::from_ref(&a));
    assert_eq!(error, None);
    let mut rereading = app.store.book(&a);
    rereading.finished = true;
    rereading.rereading = true;
    rereading.status_at = 5555;
    app.store.save_book(&a, &rereading).unwrap();
    let (_, error) = undo_action(&library, unfinish_request);
    assert_eq!(error, None);
    let after = app.store.book(&a);
    assert_eq!((after.finished, after.rereading, after.status_at), (true, true, 5555));
}

#[test]
fn batch_status_undo_restores_prior_individual_statuses_and_pins() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let reading = import_fixture(&library, "reader.epub", "reading.epub");
    let unread = import_fixture(&library, "library2.epub", "unread.epub");
    let dnf = import_fixture(&library, "library3.epub", "dnf.epub");
    let finished = import_fixture(&library, "lookup.epub", "finished.epub");

    let mut reading_state = test_state("r", 100, 4200);
    reading_state.pinned_at = 50;
    app.store.save_book(&reading, &reading_state).unwrap();
    let mut dnf_state = test_state("d", 80, 1500);
    dnf_state.did_not_finish = true;
    app.store.save_book(&dnf, &dnf_state).unwrap();
    let mut finished_state = test_state("f", 90, 10_000);
    finished_state.finished = true;
    app.store.save_book(&finished, &finished_state).unwrap();

    let batch = [reading.clone(), unread.clone(), dnf.clone(), finished.clone()];
    let (finish_req, _, error) = apply_action(&library, BookAction::MarkFinished, &batch);
    assert!(error.is_none());
    for id in &batch {
        assert_eq!(ReadingStatus::of(&app.store.book(id)), ReadingStatus::Finished);
    }
    assert!(app.store.book(&reading).pinned(), "finishing keeps a pin");

    let (_, undo_error) = undo_action(&library, finish_req);
    assert!(undo_error.is_none());
    assert_eq!(ReadingStatus::of(&app.store.book(&reading)), ReadingStatus::Reading);
    assert!(app.store.book(&reading).pinned());
    assert_eq!(ReadingStatus::of(&app.store.book(&unread)), ReadingStatus::Unread);
    assert_eq!(ReadingStatus::of(&app.store.book(&dnf)), ReadingStatus::DidNotFinish);
    assert_eq!(ReadingStatus::of(&app.store.book(&finished)), ReadingStatus::Finished);

    // Batch DidNotFinish skips already-finished books and clears pins on the rest; Undo restores pins too.
    let (dnf_req, _, error) = apply_action(&library, BookAction::MarkDidNotFinish, &batch);
    assert!(error.is_none());
    assert_eq!(ReadingStatus::of(&app.store.book(&reading)), ReadingStatus::DidNotFinish);
    assert!(!app.store.book(&reading).pinned());
    assert_eq!(ReadingStatus::of(&app.store.book(&unread)), ReadingStatus::DidNotFinish);
    assert_eq!(ReadingStatus::of(&app.store.book(&finished)), ReadingStatus::Finished);

    let (_, undo_error) = undo_action(&library, dnf_req);
    assert!(undo_error.is_none());
    assert_eq!(ReadingStatus::of(&app.store.book(&reading)), ReadingStatus::Reading);
    assert!(app.store.book(&reading).pinned());
    assert_eq!(ReadingStatus::of(&app.store.book(&unread)), ReadingStatus::Unread);
    assert_eq!(ReadingStatus::of(&app.store.book(&finished)), ReadingStatus::Finished);
}
