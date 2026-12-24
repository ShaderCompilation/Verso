//! The Notes object: pages of a list while saves land, stale replies and
//! a deleted book's entries.

use std::time::{Duration, Instant};

use verso_core::annotations::{Annotation, Attribution, Collection, Kind};

use super::*;
use crate::library::LibraryEvent;
use crate::library::tests::{TestWaker, test_app, wait_event};

fn record(id: &str, created: &str) -> Annotation {
    serde_json::from_value(serde_json::json!({
        "version": 1, "id": id, "book": "gone", "fingerprint": "",
        "range": {"start": format!("/body/p[{id}]"), "end": "/body/p[999]"},
        "quotation": format!("quote {id}"), "created": created, "chapter": "", "note": null, "provenance": null
    }))
    .unwrap()
}

fn wait(notes: &Notes, mut found: impl FnMut(&NotesEvent) -> bool) -> Vec<NotesEvent> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut all = Vec::new();
    loop {
        all.extend(notes.drain().unwrap());
        if all.iter().any(&mut found) {
            return all;
        }
        assert!(Instant::now() < deadline, "timed out waiting for a Notes event; got {all:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn entries_of(events: &[NotesEvent], request: u64) -> NotesEntries {
    events
        .iter()
        .find_map(|e| match e {
            NotesEvent::Entries { request_id, entries } if *request_id == request => Some(entries.clone()),
            _ => None,
        })
        .expect("the request's entries")
}

/// An app whose library has loaded (empty), and Notes.
fn notes_app() -> (tempfile::TempDir, Arc<crate::App>, Arc<Notes>) {
    let (dir, app) = test_app(TestWaker::new());
    wait_event(&app.library().unwrap(), |event| matches!(event, LibraryEvent::Snapshot { .. }));
    let notes = app.notes().unwrap();
    (dir, app, notes)
}

/// A deleted book's entries: its manifest kept its name.
fn commit_gone(app: &crate::App, records: impl IntoIterator<Item = Annotation>) {
    let mut c = Collection::load(&app.store, "gone").unwrap();
    for r in records {
        c.add(r);
    }
    c.manifest.book = Some(Attribution { title: "Dune".into(), authors: "Frank Herbert".into() });
    c.commit(&app.store, "gone").unwrap();
}

fn all(sort: NotesSort) -> NotesQuery {
    NotesQuery { scope: NotesScope::All, show: NotesShow::All, color: None, text: String::new(), sort }
}

#[test]
fn a_list_pages_as_it_was_made_while_saves_land_and_keeps_a_deleted_books_name() {
    let (_dir, app, notes) = notes_app();
    commit_gone(
        &app,
        (0..150).map(|i| record(&format!("{i:03}"), &format!("2026-11-01 10:{:02}:{:02}", i / 60, i % 60))),
    );

    let request = notes.entries(all(NotesSort::Oldest), 1000).unwrap();
    let first = entries_of(&wait(&notes, |_| true), request);
    assert_eq!((first.total, first.entries.len(), first.outdated), (150, MAX_PAGE as usize, false));
    let book = &first.entries[0].book;
    assert_eq!((book.title.as_str(), book.book_id.as_deref(), book.key.as_str()), ("Dune", None, "gone"));

    // The reader saves while the list is paged: the next page carries on
    // where the first ended and says the list is outdated.
    commit_gone(&app, [record("new", "2026-11-01 09:00:00")]);
    let request = notes.entries_page(first.list, first.entries.len() as u32, MAX_PAGE).unwrap();
    let rest = entries_of(&wait(&notes, |_| true), request);
    assert_eq!((rest.offset, rest.entries.len(), rest.outdated), (100, 50, true));
    let ids: Vec<_> = first.entries.iter().chain(&rest.entries).map(|e| e.id.clone()).collect();
    assert_eq!(ids, (0..150).map(|i| format!("{i:03}")).collect::<Vec<_>>());

    let request = notes.entries(all(NotesSort::Oldest), 1).unwrap();
    let again = entries_of(&wait(&notes, |_| true), request);
    assert_eq!((again.total, again.entries[0].id.as_str(), again.outdated), (151, "new", false));

    let request = notes.books(String::new(), NotesBookSort::Recent, 10).unwrap();
    let events = wait(&notes, |e| matches!(e, NotesEvent::Books { request_id, .. } if *request_id == request));
    let Some(NotesEvent::Books { books, .. }) = events.last() else { panic!("{events:?}") };
    assert_eq!(books.lines.len(), 1);
    assert_eq!(books.lines[0].counts, NotesCounts { highlights: 151, bookmarks: 0, notes: 0 });
    assert_eq!(books.lines[0].latest, "2026-11-01 10:02");
}

#[test]
fn a_scoped_query_in_book_order_lists_entries_as_the_scoped_view_reads_them() {
    let (_dir, app, notes) = notes_app();
    let at = |id: &str, start: &str, created: &str| {
        let mut r = record(id, created);
        r.range.start.0 = start.to_owned();
        r
    };
    commit_gone(
        &app,
        [
            at("late", "/body/DocFragment[1]/body[1]/p[10]/text()[1].2", "2026-11-01"),
            at("early", "/body/DocFragment[1]/body[1]/p[2]/text()[1]", "2026-11-02"),
            at("middle", "/body/DocFragment[1]/body[1]/p[9]/text()[1].30", "2026-11-03"),
        ],
    );

    // What the scoped Notes view asks for: one book, book order.
    let query = NotesQuery {
        scope: NotesScope::Book { key: "gone".into() },
        show: NotesShow::All,
        color: None,
        text: String::new(),
        sort: NotesSort::BookOrder,
    };
    let request = notes.entries(query, MAX_PAGE).unwrap();
    let entries = entries_of(&wait(&notes, |_| true), request);
    let ids: Vec<&str> = entries.entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["early", "middle", "late"], "positions compare numbers by value");
}

#[test]
fn replaced_queries_never_arrive_and_pages_of_replaced_lists_say_so() {
    let (_dir, app, notes) = notes_app();
    commit_gone(&app, (0..3).map(|i| record(&i.to_string(), "2026-11-01")));
    let older = notes.entries(all(NotesSort::Newest), 1).unwrap();
    let newer = notes.entries(all(NotesSort::Oldest), 1).unwrap();
    let events = wait(&notes, |e| matches!(e, NotesEvent::Entries { request_id, .. } if *request_id == newer));
    let made = entries_of(&events, newer);
    assert!(!events.iter().any(|e| matches!(e, NotesEvent::Entries { request_id, .. } if *request_id == older)));

    let request = notes.entries(all(NotesSort::Newest), 1).unwrap();
    let events = wait(&notes, |e| matches!(e, NotesEvent::Entries { request_id, .. } if *request_id == request));
    let current = entries_of(&events, request);
    let stale = notes.entries_page(made.list, 1, 1).unwrap();
    let fresh = notes.entries_page(current.list, 1, 1).unwrap();
    let events = wait(&notes, |e| matches!(e, NotesEvent::Entries { request_id, .. } if *request_id == fresh));
    assert!(events.contains(&NotesEvent::ListGone { request_id: stale }));

    // One book's query leaves the answer and the list of every book in place.
    let every = notes.entries(all(NotesSort::Newest), 1).unwrap();
    let scope = NotesScope::Book { key: "gone".into() };
    let request = notes.entries(NotesQuery { scope, ..all(NotesSort::BookOrder) }, 1).unwrap();
    let events = wait(&notes, |e| matches!(e, NotesEvent::Entries { request_id, .. } if *request_id == request));
    let (current, scoped) = (entries_of(&events, every), entries_of(&events, request));
    for list in [current.list, scoped.list] {
        let request = notes.entries_page(list, 1, 1).unwrap();
        assert_eq!(entries_of(&wait(&notes, |_| true), request).list, list);
    }

    // A dead thread closes the object; the app opens another, which has none
    // of its lists.
    notes.kill_for_test();
    wait(&notes, |e| *e == NotesEvent::WorkerGone);
    assert!(matches!(notes.entries(all(NotesSort::Newest), 1), Err(MobileError::Closed)));
    let reopened = app.notes().unwrap();
    assert!(!Arc::ptr_eq(&reopened, &notes));
    let request = reopened.entries_page(current.list, 1, 1).unwrap();
    assert_eq!(wait(&reopened, |_| true), [NotesEvent::ListGone { request_id: request }]);
}

fn export_of(events: &[NotesEvent], request: u64) -> NotesExport {
    events
        .iter()
        .find_map(|e| match e {
            NotesEvent::Exported { request_id, export, .. } if *request_id == request => Some(export.clone()),
            _ => None,
        })
        .expect("the request's export")
}

#[test]
fn an_export_walks_the_query_bounded_and_replaced_exports_never_arrive() {
    let (_dir, app, notes) = notes_app();
    let mut quote = record("q1", "2026-11-01 10:00:00");
    quote.quotation = "Первая строка".into();
    quote.chapter = "Глава 1".into();
    let mut mark = record("b1", "2026-11-02 10:00:00");
    mark.kind = Kind::Bookmark;
    mark.quotation = "page words".into();
    mark.chapter = "Глава 1".into();
    commit_gone(&app, [quote, mark]);

    // The scoped export: only this book, chapters together, the file named
    // after it, in the format asked for.
    let scoped = NotesQuery {
        scope: NotesScope::Book { key: "gone".into() },
        show: NotesShow::All,
        color: None,
        text: String::new(),
        sort: NotesSort::Newest,
    };
    let request = notes.export(scoped.clone(), NotesExportFormat::Markdown).unwrap();
    let events = wait(&notes, |e| matches!(e, NotesEvent::Exported { request_id, .. } if *request_id == request));
    let export = export_of(&events, request);
    assert_eq!(export.file_name, "Dune.md");
    assert_eq!((export.total, export.included, export.truncated), (2, 2, false));
    assert!(export.text.starts_with("# Dune\n\n"), "{}", export.text);
    assert!(export.text.contains("## Глава 1\n"), "{}", export.text);
    assert!(export.text.contains("**Bookmark** — \"page words…\""), "{}", export.text);

    // A filtered export, and the plain text format, change what it holds.
    let only_marks = NotesQuery { show: NotesShow::Bookmarks, ..scoped.clone() };
    let request = notes.export(only_marks, NotesExportFormat::Text).unwrap();
    let export = export_of(
        &wait(&notes, |e| matches!(e, NotesEvent::Exported { request_id, .. } if *request_id == request)),
        request,
    );
    assert_eq!(export.file_name, "Dune.txt");
    assert_eq!((export.total, export.included), (1, 1));
    assert_eq!(export.text, "Dune · Глава 1\nBookmark — \"page words\"");

    // A newer export replaces the older one and its reply.
    let first = notes.export(scoped.clone(), NotesExportFormat::Markdown).unwrap();
    let second = notes.export(scoped, NotesExportFormat::Text).unwrap();
    let events = wait(&notes, |e| matches!(e, NotesEvent::Exported { request_id, .. } if *request_id == second));
    assert!(events.iter().any(|e| matches!(e, NotesEvent::Exported { request_id, .. } if *request_id == second)));
    assert!(!events.iter().any(|e| matches!(e, NotesEvent::Exported { request_id, .. } if *request_id == first)));
}
