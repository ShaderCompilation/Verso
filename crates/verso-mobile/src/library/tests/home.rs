//! What Home shows.

use super::super::home::{home_book_of, home_book_of_start};
use super::*;
use verso_core::library::Cover;
use verso_core::store::BookState;

fn current_is(home: &HomeSnapshot, id: &str) -> bool {
    home.current.as_ref().is_some_and(|book| book.book.id == id)
}

#[test]
fn continue_reading_follows_the_last_opened_book() {
    use verso_core::document::Position;
    use verso_core::store::BookState;

    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let id_of = |events: &[LibraryEvent]| {
        events
            .iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                _ => None,
            })
            .expect("imported book")
    };
    let (_a, events) = import_file(&library, fixture("reader.epub"), "a.epub", None);
    let id_a = id_of(&events);
    let (_b, events) = import_file(&library, fixture("library2.epub"), "b.epub", None);
    let id_b = id_of(&events);
    wait_event(
        &library,
        |event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id_b)),
    );

    let state = |last_opened, progress| BookState {
        position: Position("page".into()),
        last_opened,
        progress,
        ..Default::default()
    };
    app.store.save_book(&id_a, &state(10, 2500)).unwrap();
    app.store.save_book(&id_b, &state(20, 5000)).unwrap();
    library.worker.refresh_home();
    let home = |events: &[LibraryEvent]| {
        events.iter().rev().find_map(|event| match event {
            LibraryEvent::Home { home } => Some(home.clone()),
            _ => None,
        })
    };
    let events = wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Home { home }
                if home.current.as_ref().is_some_and(|book| book.book.id == id_b && book.progress == 5000)
        )
    });
    assert_eq!(home(&events).unwrap().current.unwrap().progress, 5000);

    app.store.save_book(&id_a, &state(30, 7500)).unwrap();
    library.worker.refresh_home();
    let events = wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Home { home }
                if home.current.as_ref().is_some_and(|book| book.book.id == id_a)
        )
    });
    assert_eq!(home(&events).unwrap().current.unwrap().progress, 7500);
}

#[test]
fn home_orders_current_pins_and_recent_without_repeats() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");
    let c = import_fixture(&library, "library3.epub", "c.epub");
    let d = import_fixture(&library, "lookup.epub", "d.epub");
    let e = import_fixture(&library, "search.epub", "e.epub");

    let mut state_b = test_state("b", 55, 100);
    state_b.pinned_at = 10;
    let mut state_c = test_state("c", 45, 200);
    state_c.pinned_at = 30;
    state_c.finished = true;
    app.store.save_book(&a, &test_state("a", 100, 1234)).unwrap();
    app.store.save_book(&b, &state_b).unwrap();
    app.store.save_book(&c, &state_c).unwrap();
    app.store.save_book(&d, &test_state("d", 65, 300)).unwrap();
    app.store.save_book(&e, &test_state("e", 80, 4321)).unwrap();
    library.worker.refresh_home();
    // Pins lead (newest pin first), then recents; the row stops at three
    // and never repeats the current book.
    let home = settled_home(&library, Vec::new(), |home| {
        current_is(home, &a) && other_ids(home) == [c.clone(), b.clone(), e.clone()]
    });
    assert_eq!(home.current.as_ref().unwrap().progress, 1234);
    assert!(!home.current.as_ref().unwrap().pinned);
    assert!(home.current.as_ref().unwrap().started);
    let c_entry = home.others.iter().find(|book| book.book.id == c).unwrap();
    assert!(c_entry.pinned && c_entry.finished && c_entry.started);
    let b_entry = home.others.iter().find(|book| book.book.id == b).unwrap();
    assert!(b_entry.pinned && !b_entry.finished);
    let e_entry = home.others.iter().find(|book| book.book.id == e).unwrap();
    assert!(!e_entry.pinned && !e_entry.finished && e_entry.progress == 4321);

    // Without the older pin, recents follow by last opened.
    let mut state_b = app.store.book(&b);
    state_b.pinned_at = 0;
    app.store.save_book(&b, &state_b).unwrap();
    library.worker.refresh_home();
    settled_home(&library, Vec::new(), |home| other_ids(home) == [c.clone(), e.clone(), d.clone()]);

    // A pinned current book shows in the hero only, not repeated in others.
    let mut pinned_current = app.store.book(&a);
    pinned_current.pinned_at = 40;
    app.store.save_book(&a, &pinned_current).unwrap();
    library.worker.refresh_home();
    settled_home(&library, Vec::new(), |home| {
        home.current.as_ref().is_some_and(|book| book.book.id == a && book.pinned)
            && other_ids(home) == [c.clone(), e.clone(), d.clone()]
    });
}

#[test]
fn home_offers_an_unopened_book_to_start_when_nothing_is_in_progress() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    library.worker.refresh_home();
    let events = wait_event(&library, |event| matches!(event, LibraryEvent::Home { home } if home.current.is_some()));
    let home = latest_home(&events).expect("home update");
    let current = home.current.expect("start reading book");
    assert_eq!(current.book.id, a);
    assert!(!current.started);
    assert_eq!((current.progress, current.last_opened), (0, 0));
    assert!(!current.pinned && !current.finished);
    assert!(home.others.is_empty());
}

#[test]
fn finishing_several_books_refills_the_home_row() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let library = app.library().unwrap();
    let fixtures = [
        ("reader.epub", "one.epub"),
        ("library2.epub", "two.epub"),
        ("library3.epub", "three.epub"),
        ("lookup.epub", "four.epub"),
        ("search.epub", "five.epub"),
        ("footnotes.epub", "six.epub"),
        ("page-list.epub", "seven.epub"),
        ("selection.epub", "eight.epub"),
    ];
    let mut ids = Vec::new();
    for (fixture_name, name) in fixtures {
        ids.push(import_fixture(&library, fixture_name, name));
    }
    for (i, id) in ids.iter().enumerate() {
        app.store.save_book(id, &test_state(&format!("p{i}"), (i as u64 + 1) * 10, 100 * (i as u32 + 1))).unwrap();
    }
    library.worker.refresh_home();
    settled_home(&library, Vec::new(), |home| {
        current_is(home, &ids[7]) && other_ids(home) == [ids[6].clone(), ids[5].clone(), ids[4].clone()]
    });

    // Finishing the resume book and the next two leaves a row that must be
    // refilled from older books outside the bounded quick summary.
    let mut seen = Vec::new();
    for id in [&ids[7], &ids[6], &ids[5]] {
        seen.extend(apply_action(&library, BookAction::MarkFinished, std::slice::from_ref(id)).1);
    }
    settled_home(&library, seen, |home| {
        current_is(home, &ids[4]) && other_ids(home) == [ids[3].clone(), ids[2].clone(), ids[1].clone()]
    });
}

#[test]
fn hiding_the_offered_book_offers_the_next_unopened_book() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");
    wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Snapshot { snapshot }
                if snapshot.books.iter().any(|book| book.id == a)
                    && snapshot.books.iter().any(|book| book.id == b)
        )
    });
    library.worker.refresh_home();
    let events = wait_event(&library, |event| matches!(event, LibraryEvent::Home { home } if home.current.is_some()));
    let offered = latest_home(&events).unwrap().current.unwrap().book.id;
    let other = if offered == a { b.clone() } else { a.clone() };
    let (_, seen, _) = apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&offered));
    settled_home(&library, seen, |home| current_is(home, &other));
    let (_, seen, _) = apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&other));
    settled_home(&library, seen, |home| home.current.is_none());
}

#[test]
fn a_finished_pinned_book_does_not_remove_the_start_offer() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    let b = import_fixture(&library, "library2.epub", "b.epub");
    wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Snapshot { snapshot }
                if snapshot.books.iter().any(|book| book.id == a)
                    && snapshot.books.iter().any(|book| book.id == b)
        )
    });
    apply_action(&library, BookAction::Pin, std::slice::from_ref(&b));
    apply_action(&library, BookAction::MarkFinished, std::slice::from_ref(&b));
    let finished = app.store.book(&b);
    assert!(finished.finished && finished.pinned());
    library.worker.refresh_home();
    settled_home(&library, Vec::new(), |home| {
        home.current.as_ref().is_some_and(|book| book.book.id == a && !book.started)
            && matches!(home.others.as_slice(), [entry] if entry.book.id == b && entry.pinned && entry.finished)
    });
}

#[test]
fn a_pinned_unopened_start_book_shows_only_as_current() {
    let (_dir, app) = test_app(TestWaker::new());
    let library = app.library().unwrap();
    let a = import_fixture(&library, "reader.epub", "a.epub");
    library.worker.refresh_home();
    wait_event(&library, |event| {
        matches!(
            event,
            LibraryEvent::Home { home }
                if home.current.as_ref().is_some_and(|book| book.book.id == a)
        )
    });
    let (_, seen, _) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
    settled_home(&library, seen, |home| {
        home.current.as_ref().is_some_and(|book| book.book.id == a && book.pinned) && home.others.is_empty()
    });
}

#[test]
fn home_and_action_state_survive_restart() {
    let waker = TestWaker::new();
    let dir = tempfile::tempdir().unwrap();
    let config = crate::app::AppConfig {
        files_dir: dir.path().join("files").display().to_string(),
        cache_dir: dir.path().join("cache").display().to_string(),
    };
    let (a, b, c, d) = {
        let app = crate::app::App::new(config.clone(), waker.clone()).unwrap();
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        let c = import_fixture(&library, "library3.epub", "c.epub");
        let d = import_fixture(&library, "lookup.epub", "d.epub");
        app.store.save_book(&a, &test_state("a", 40, 1000)).unwrap();
        app.store.save_book(&b, &test_state("b", 30, 2000)).unwrap();
        app.store.save_book(&c, &test_state("c", 20, 3000)).unwrap();
        app.store.save_book(&d, &test_state("d", 10, 4000)).unwrap();
        library.worker.refresh_home();
        wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

        apply_action(&library, BookAction::Pin, std::slice::from_ref(&c));
        apply_action(&library, BookAction::Pin, std::slice::from_ref(&d));
        apply_action(&library, BookAction::MarkFinished, std::slice::from_ref(&d));
        apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&c));
        apply_action(&library, BookAction::MarkDidNotFinish, std::slice::from_ref(&a));
        (a, b, c, d)
    };

    let app = crate::app::App::new(config, waker).unwrap();
    let library = app.library().unwrap();
    let events = wait_event(&library, |event| matches!(event, LibraryEvent::Home { home } if home.current.is_some()));
    let home = latest_home(&events).expect("home after restart");
    let ids = |books: &[HomeBook]| books.iter().map(|book| book.book.id.clone()).collect::<Vec<_>>();
    assert_eq!(home.current.as_ref().map(|book| book.book.id.as_str()), Some(b.as_str()));
    assert_eq!(home.current.as_ref().unwrap().progress, 2000);
    assert_eq!(ids(&home.others), vec![d.clone()]);
    assert!(home.others[0].pinned && home.others[0].finished && home.others[0].started);
    assert!(app.store.book(&a).did_not_finish);
    assert!(app.store.book(&c).hidden_from_continue);
    assert!(!app.store.book(&c).pinned());
    assert!(app.store.book(&d).finished && app.store.book(&d).pinned());
}

#[test]
fn home_book_populates_status_progress_pinned_and_hidden_on_book_item() {
    let book = Book {
        path: PathBuf::from("/books/b1.epub"),
        id: "b1".into(),
        annotation_id: String::new(),
        legacy_id: String::new(),
        fingerprint: String::new(),
        fingerprint_attempted: false,
        stamp: Default::default(),
        metadata: verso_core::library::Metadata { title: "Dune".into(), ..Default::default() },
        error: None,
        cover: Cover::Pending,
        available: true,
        metadata_pending: false,
        drm_protected: false,
    };

    let state = BookState {
        progress: 4_200,
        last_opened: 100,
        pinned_at: 50,
        hidden_from_continue: false,
        ..Default::default()
    };
    let entry = verso_core::library::home::Entry::new(&book, &state);
    let from_entry = home_book_of(&entry);
    assert_eq!(from_entry.book.status, BookStatus::Reading);
    assert_eq!(from_entry.book.progress, 4_200);
    assert!(from_entry.book.pinned);
    assert!(!from_entry.book.hidden);

    let hidden_state = BookState {
        progress: 10_000,
        last_opened: 200,
        finished: true,
        hidden_from_continue: true,
        ..Default::default()
    };
    let from_start = home_book_of_start(&book, &hidden_state);
    assert_eq!(from_start.book.status, BookStatus::Finished);
    assert_eq!(from_start.book.progress, 10_000);
    assert!(!from_start.book.pinned);
    assert!(from_start.book.hidden);
}
