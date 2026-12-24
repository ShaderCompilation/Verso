//! Counted progress through the reader bridge: marked-note and manual
//! exclusions, labels and totals, skipping, finishing early and saved anchors.

use std::time::{Duration, Instant};

use verso_core::lock::MutexExt;
use verso_core::store::BookState;

use super::tests::{Shelf, closed, endings, flushed, present, wait};
use super::types::{ExclusionChange, ReaderContents, ReaderEvent, ReaderLayout, ReaderPage};
use super::{Phase, ReaderSession};

struct Settled {
    layout: ReaderLayout,
    contents: ReaderContents,
    page: ReaderPage,
}

/// Waits until the book is laid out and its contents and text offsets
/// arrived, returning the latest layout, contents and page events.
fn settle(session: &ReaderSession) -> Settled {
    let deadline = Instant::now() + Duration::from_secs(20);
    let (mut layout, mut contents, mut page): (Option<ReaderLayout>, Option<ReaderContents>, Option<ReaderPage>) =
        (None, None, None);
    loop {
        for event in session.drain().unwrap() {
            match event {
                ReaderEvent::Layout { layout: l } => layout = Some(l),
                ReaderEvent::Contents { contents: c } => contents = Some(c),
                ReaderEvent::Page { page: p } => page = Some(p),
                _ => {}
            }
        }
        let ready = {
            let s = session.state.lock_unpoisoned();
            s.phase == Phase::Open
                && !s.laying_out
                && s.announced.is_some()
                && (s.fixed || s.text.is_some())
                && !s.contents_pending
        };
        if ready {
            // Take events queued by the reply that made the state ready (a
            // text map arrives between drains and re-announces the contents).
            for event in session.drain().unwrap() {
                match event {
                    ReaderEvent::Layout { layout: l } => layout = Some(l),
                    ReaderEvent::Contents { contents: c } => contents = Some(c),
                    ReaderEvent::Page { page: p } => page = Some(p),
                    _ => {}
                }
            }
            if let (Some(l), Some(c), Some(p)) = (&layout, &contents, &page) {
                return Settled { layout: l.clone(), contents: c.clone(), page: p.clone() };
            }
        }
        assert!(Instant::now() < deadline, "timed out settling the book");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn last_contents(events: &[ReaderEvent]) -> Option<ReaderContents> {
    events.iter().rev().find_map(|event| match event {
        ReaderEvent::Contents { contents } => Some(contents.clone()),
        _ => None,
    })
}

fn last_page(events: &[ReaderEvent]) -> Option<ReaderPage> {
    events.iter().rev().find_map(|event| match event {
        ReaderEvent::Page { page } => Some(page.clone()),
        _ => None,
    })
}

fn last_layout(events: &[ReaderEvent]) -> Option<ReaderLayout> {
    events.iter().rev().find_map(|event| match event {
        ReaderEvent::Layout { layout } => Some(layout.clone()),
        _ => None,
    })
}

/// The page event showing raw page `number`.
fn shown_page(session: &ReaderSession, number: u32) -> ReaderPage {
    let events = wait(session, |event| matches!(event, ReaderEvent::Page { page } if page.page == number));
    events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Page { page } if page.page == number => Some(page),
            _ => None,
        })
        .expect("a page event")
}

fn saved(shelf: &Shelf, session: &ReaderSession) -> BookState {
    shelf.app.store.book_state_to_edit(&session.book_id()).unwrap().unwrap_or_default()
}

/// Turns off a new install's "Leave notes out of progress".
fn count_notes(shelf: &Shelf) {
    let mut settings = shelf.app.settings().unwrap();
    settings.hide_notes = false;
    shelf.app.update_settings(settings).unwrap();
}

fn entry(contents: &ReaderContents, title: &str) -> usize {
    contents.entries.iter().position(|e| e.title == title).unwrap_or_else(|| panic!("no contents entry {title:?}"))
}

#[test]
fn nested_sections_leave_out_children_and_count_toward_progress() {
    let shelf = Shelf::new(&["tale.fb2"]);
    count_notes(&shelf);
    let session = shelf.open("tale.fb2");
    let s = settle(&session);
    assert_eq!((s.layout.pages, s.layout.main_pages), (81, 81));
    assert!(s.contents.hide_notes_available);
    assert!(!s.contents.hide_notes);

    let parent_i = entry(&s.contents, "Глава вторая");
    let child_i = entry(&s.contents, "Часть первая");
    let sibling_i = entry(&s.contents, "Часть вторая");
    let parent = s.contents.entries[parent_i].clone();
    let child = s.contents.entries[child_i].clone();
    assert_eq!(parent.parent, None);
    assert!(parent.has_children);
    assert_eq!(s.contents.entries[child_i].parent, Some(parent_i as u32));
    assert_eq!(s.contents.entries[sibling_i].parent, Some(parent_i as u32));

    // Leaving out the first part hides its pages and mutes its entry; the
    // parent and sibling stay counted.
    assert_eq!(
        session.set_section_left_out(child.position.clone(), child.level, true).unwrap(),
        ExclusionChange::Changed
    );
    let events =
        wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 62));
    let after_child = last_contents(&events).unwrap();
    assert!(after_child.entries[child_i].left_out && !after_child.entries[child_i].counted);
    assert_eq!(after_child.entries[child_i].label, "[1]");
    assert!(!after_child.entries[parent_i].left_out && after_child.entries[parent_i].counted);
    assert!(after_child.entries[sibling_i].counted);
    assert_eq!(after_child.entries[sibling_i].label, "43");
    assert_eq!(last_layout(&events).unwrap().main_pages, 62);

    // Leaving out the parent covers the remaining child too.
    assert_eq!(
        session.set_section_left_out(parent.position.clone(), parent.level, true).unwrap(),
        ExclusionChange::Changed
    );
    let events =
        wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 43));
    let after_parent = last_contents(&events).unwrap();
    assert!(after_parent.entries[parent_i].left_out);
    assert!(after_parent.entries[parent_i].counted, "the heading's own page still has main text");
    assert!(!after_parent.entries[child_i].counted && after_parent.entries[child_i].left_out);
    assert!(!after_parent.entries[sibling_i].counted && !after_parent.entries[sibling_i].left_out);
    assert_eq!(after_parent.entries[child_i].label, "[1]");
    assert_eq!(after_parent.entries[sibling_i].label, "[20]");
    assert_eq!(last_layout(&events).unwrap().main_pages, 43);
    let page = last_page(&events).unwrap();
    assert_eq!(page.label, "1 / 43");

    // Counting the first part back in leaves it covered by its parent's
    // exclusion, with its own mark gone.
    assert_eq!(
        session.set_section_left_out(child.position.clone(), child.level, false).unwrap(),
        ExclusionChange::Changed
    );
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Contents { contents } if !contents.entries[child_i].left_out),
    );
    let after_count_in = last_contents(&events).unwrap();
    assert_eq!(after_count_in.main_pages, 43);
    assert!(!after_count_in.entries[child_i].counted);

    // Counting the parent in restores every page and page number.
    assert_eq!(session.set_section_left_out(parent.position, parent.level, false).unwrap(), ExclusionChange::Changed);
    let events =
        wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 81));
    let restored = last_contents(&events).unwrap();
    assert!(restored.entries.iter().all(|e| e.counted && !e.left_out));
    assert_eq!(restored.entries[child_i].label, "43");
    assert_eq!(last_layout(&events).unwrap().main_pages, 81);
}

#[test]
fn the_last_counted_section_cannot_be_left_out() {
    let shelf = Shelf::new(&["rich.md"]);
    let session = shelf.open("rich.md");
    let s = settle(&session);
    assert_eq!(s.contents.main_pages, 4);
    let root = s.contents.entries.iter().find(|e| e.parent.is_none()).unwrap().clone();
    assert!(root.has_children);

    assert_eq!(
        session.set_section_left_out(root.position.clone(), root.level, true).unwrap(),
        ExclusionChange::RefusedLast
    );
    assert_eq!(session.set_section_left_out("missing".into(), 1, true).unwrap(), ExclusionChange::Unavailable);
    assert_eq!(
        session.set_section_left_out(root.position.clone(), root.level, false).unwrap(),
        ExclusionChange::Unchanged
    );
    {
        let state = session.state.lock_unpoisoned();
        assert!(state.hidden_sections.is_empty());
        assert_eq!(state.hidden.main_total(4), 4);
    }
    // A child can be left out without emptying progress.
    let child = s.contents.entries.iter().find(|e| e.parent.is_some()).unwrap().clone();
    assert_eq!(
        session.set_section_left_out(child.position.clone(), child.level, true).unwrap(),
        ExclusionChange::Changed
    );
    wait(
        &session,
        |event| matches!(event, ReaderEvent::Contents { contents } if contents.entries.iter().any(|e| e.left_out)),
    );
    assert_eq!(session.set_section_left_out(child.position, child.level, false).unwrap(), ExclusionChange::Changed);
}

#[test]
fn direct_visit_to_excluded_section_is_allowed_shown_excluded_and_not_counted() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let s = settle(&session);
    assert_eq!((s.layout.pages, s.layout.main_pages), (88, 88));
    let second = s.contents.entries[entry(&s.contents, "Second chapter")].clone();
    assert_eq!((second.level, second.page), (1, 44));

    assert_eq!(
        session.set_section_left_out(second.position.clone(), second.level, true).unwrap(),
        ExclusionChange::Changed
    );
    let events =
        wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 44));
    let contents = last_contents(&events).unwrap();
    let now = contents.entries[entry(&contents, "Second chapter")].clone();
    assert!(now.left_out && !now.counted);
    assert_eq!(now.label, "[1]");
    assert_eq!(contents.main_pages, 44);
    assert_eq!(last_layout(&events).unwrap().main_pages, 44);

    // Jumping to the excluded chapter is allowed: it lands on a hidden page.
    session.go_to_position(second.position.clone()).unwrap();
    let chapter = shown_page(&session, second.page);
    assert!(chapter.excluded);
    assert_eq!(chapter.label, "[1 / 44]");
    assert_eq!(chapter.percent, 100);

    // Direct page entry still addresses raw pages, so page 50 shows its place
    // in the hidden run and is not counted.
    assert!(session.go_to_page(50).unwrap());
    let hidden = shown_page(&session, 50);
    assert!(hidden.excluded);
    assert_eq!(hidden.label, "[7 / 44]");
    assert_eq!(hidden.percent, 100);
    assert_eq!(session.state.lock_unpoisoned().hidden.main_total(88), 44);

    assert!(present(&session, &hidden));
    assert!(flushed(&session));
    let state = saved(&shelf, &session);
    assert_eq!(state.progress, 10_000, "the excluded page adds no main progress");
    assert!(state.raw_progress.is_some(), "its raw progress is kept for reopen");
    assert!(!state.finished, "a jump doesn't finish the book");
}

#[test]
fn ending_the_story_early_finishes_at_the_last_counted_page() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let s = settle(&session);
    let second = s.contents.entries[entry(&s.contents, "Second chapter")].clone();
    assert_eq!(session.set_section_left_out(second.position, second.level, true).unwrap(), ExclusionChange::Changed);
    wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 44));

    // A jump onto the new last page reads 100% but does not finish the book.
    assert!(session.go_to_page(43).unwrap());
    let last = shown_page(&session, 43);
    assert!(!last.excluded);
    assert_eq!((last.label.as_str(), last.percent), ("44 / 44", 100));
    assert!(present(&session, &last));
    assert!(flushed(&session));
    assert!(!saved(&shelf, &session).finished);

    // Nor does reading on in the part left out, reached by a link or Contents.
    session.foreground(false).unwrap();
    assert!(session.go_to_page(50).unwrap());
    assert!(present(&session, &shown_page(&session, 50)));
    assert!(session.turn(true).unwrap());
    assert!(present(&session, &shown_page(&session, 51)));
    assert!(flushed(&session));
    assert!(!saved(&shelf, &session).finished, "a turn in the notes doesn't finish the book");
    session.foreground(false).unwrap();
    // Nor does going on from the book's very last page, and Finish stays shut.
    assert!(session.go_to_page(87).unwrap());
    assert!(present(&session, &shown_page(&session, 87)));
    session.drain().unwrap();
    assert!(!session.turn(true).unwrap());
    assert_eq!(endings(&session.drain().unwrap()), (vec![], vec![]));
    assert!(flushed(&session));
    assert!(!saved(&shelf, &session).finished, "reading the notes to their end doesn't either");
    session.foreground(false).unwrap();

    // A forward turn onto it does.
    assert!(session.go_to_page(42).unwrap());
    let before = shown_page(&session, 42);
    assert!(present(&session, &before));
    assert!(session.turn(true).unwrap());
    let end = shown_page(&session, 43);
    assert_eq!((end.label.as_str(), end.percent), ("44 / 44", 100));
    assert!(present(&session, &end));
    assert!(flushed(&session));
    let state = saved(&shelf, &session);
    assert!(state.finished && state.status_at > 0);
    session.foreground(false).unwrap();

    // Going on opens Finish, and only the finish screen leads into the rest,
    // where turns neither finish the book again nor open Finish.
    session.drain().unwrap();
    assert!(end.at_end);
    assert_eq!(session.neighbour(true).unwrap(), None);
    assert!(!session.turn(true).unwrap());
    assert_eq!(endings(&session.drain().unwrap()), (vec![], vec![true]));
    assert!(session.continue_to_notes().unwrap());
    let notes = shown_page(&session, 44);
    assert!(notes.excluded && !notes.at_end);
    assert!(present(&session, &notes));
    assert!(session.turn(true).unwrap());
    assert!(present(&session, &shown_page(&session, 45)));
    assert_eq!(endings(&session.drain().unwrap()), (vec![], vec![]));
    assert!(flushed(&session));
    let read_on = saved(&shelf, &session);
    assert_eq!((read_on.finished, read_on.status_at, read_on.page), (true, state.status_at, 45));
    // Once finished, the end of the notes opens Finish.
    session.foreground(false).unwrap();
    assert!(session.go_to_page(87).unwrap());
    assert!(present(&session, &shown_page(&session, 87)));
    session.drain().unwrap();
    assert!(!session.turn(true).unwrap());
    assert_eq!(endings(&session.drain().unwrap()), (vec![], vec![false]));
}

#[test]
fn saved_anchors_are_unaffected_by_exclusion_changes() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let s = settle(&session);
    assert!(present(&session, &s.page));
    assert!(session.go_to_page(20).unwrap());
    let anchored = shown_page(&session, 20);
    assert!(present(&session, &anchored));
    assert!(flushed(&session));
    let before = saved(&shelf, &session);
    let anchor = before.position.0.clone();
    assert!(!anchor.is_empty());
    let raw_progress = before.progress;

    let second = s.contents.entries[entry(&s.contents, "Second chapter")].clone();
    assert_eq!(
        session.set_section_left_out(second.position.clone(), second.level, true).unwrap(),
        ExclusionChange::Changed
    );
    let events =
        wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 44));
    let described = last_page(&events).unwrap();
    assert_eq!(described.label, "21 / 44");
    assert!(flushed(&session));
    let after = saved(&shelf, &session);
    assert_eq!(after.position.0, anchor, "the saved anchor stays");
    assert_eq!((after.page, after.progress), (20, described.progress));
    assert_ne!(after.progress, raw_progress, "main progress is recounted");
    assert!(after.raw_progress.is_some());

    session.close_book().unwrap();
    closed(&session);
    drop(session);
    let session = shelf.open("reader.epub");
    let reopened = settle(&session);
    assert_eq!(reopened.page.page, 20, "it reopens at the same passage");
    assert_eq!(reopened.page.label, "21 / 44");
    assert_eq!(reopened.layout.main_pages, 44);
    assert!(reopened.contents.entries[entry(&reopened.contents, "Second chapter")].left_out);
    assert!(present(&session, &reopened.page));
    assert!(flushed(&session));

    assert_eq!(session.set_section_left_out(second.position, second.level, false).unwrap(), ExclusionChange::Changed);
    wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 88));
    assert!(flushed(&session));
    let restored = saved(&shelf, &session);
    assert_eq!(restored.position.0, anchor);
    assert_eq!(restored.progress, raw_progress, "the original progress returns");
    assert_eq!(restored.raw_progress, None);
}

#[test]
fn marked_notes_follow_the_book_choice_else_the_phone_default() {
    let shelf = Shelf::new(&["tale.fb2"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.hide_notes = true;
    shelf.app.update_settings(settings.clone()).unwrap();
    let session = shelf.open("tale.fb2");
    let s = settle(&session);
    assert!(s.contents.hide_notes_available);
    assert!(s.contents.hide_notes, "the phone default leaves marked notes out");
    assert_eq!((s.layout.pages, s.layout.main_pages), (81, 80));
    let notes_i = entry(&s.contents, "Примечания");
    assert!(!s.contents.entries[notes_i].counted && !s.contents.entries[notes_i].left_out);
    assert_eq!(s.contents.entries[notes_i].label, "[1]");
    assert!(present(&session, &s.page));
    assert!(flushed(&session));
    assert_eq!(saved(&shelf, &session).hide_notes, None, "following the default writes no book choice");

    // Changing the default recounts the open book at once.
    settings.hide_notes = false;
    shelf.app.update_settings(settings.clone()).unwrap();
    assert!(!session.settings_changed().unwrap());
    let events =
        wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 81));
    let contents = last_contents(&events).unwrap();
    assert!(!contents.hide_notes && contents.entries[notes_i].counted);
    assert_eq!(contents.entries[notes_i].label, "81");
    assert_eq!(last_layout(&events).unwrap().main_pages, 81);
    assert_eq!(last_page(&events).unwrap().label, "1 / 81");

    // The book's own switch wins over the default and travels in books/<id>.json.
    assert_eq!(session.set_hide_notes(true).unwrap(), ExclusionChange::Changed);
    wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 80));
    assert!(flushed(&session));
    assert_eq!(saved(&shelf, &session).hide_notes, Some(true));
    settings.hide_notes = true;
    shelf.app.update_settings(settings).unwrap();
    assert!(!session.settings_changed().unwrap());
    assert_eq!(session.state.lock_unpoisoned().hidden.main_total(81), 80);

    assert_eq!(session.set_hide_notes(false).unwrap(), ExclusionChange::Changed);
    wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 81));
    assert_eq!(session.set_hide_notes(false).unwrap(), ExclusionChange::Unchanged);
    assert!(flushed(&session));
    assert_eq!(saved(&shelf, &session).hide_notes, Some(false));
    assert_eq!(session.state.lock_unpoisoned().hidden.main_total(81), 81);
}

#[test]
fn skipping_turns_jumps_left_out_runs_and_prefetches_the_landing_page() {
    let shelf = Shelf::new(&["tale.fb2"]);
    count_notes(&shelf);
    let session = shelf.open("tale.fb2");
    let s = settle(&session);
    let parent = s.contents.entries[entry(&s.contents, "Глава вторая")].clone();
    assert_eq!(session.set_section_left_out(parent.position, parent.level, true).unwrap(), ExclusionChange::Changed);
    wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages == 43));

    assert!(session.go_to_page(41).unwrap());
    let at_end = shown_page(&session, 41);
    assert_eq!(at_end.label, "42 / 43");
    assert!(present(&session, &at_end));
    // Off by default: a turn walks into the left-out run.
    wait(&session, |event| matches!(event, ReaderEvent::NeighbourReady { page } if page.page == 42));
    let next = session.neighbour(true).unwrap().expect("a next page");
    assert_eq!((next.page, next.excluded), (42, true));
    assert_eq!(next.label, "[1 / 38]");
    assert!(session.turn(true).unwrap());
    assert_eq!(shown_page(&session, 42).label, "[1 / 38]");
    assert!(session.turn(false).unwrap());
    shown_page(&session, 41);

    // With the phone setting on, the landing page beyond the run is prefetched
    // and turns jump it.
    let mut settings = shelf.app.settings().unwrap();
    settings.skip_hidden = true;
    shelf.app.update_settings(settings).unwrap();
    assert!(!session.settings_changed().unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::NeighbourReady { page } if page.page == 80));
    let landing = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::NeighbourReady { page } if page.page == 80 => Some(page.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!((landing.label.as_str(), landing.percent), ("43 / 43", 100));
    assert!(session.turn(true).unwrap());
    assert_eq!(shown_page(&session, 80).label, "43 / 43");
    assert!(session.turn(false).unwrap());
    shown_page(&session, 41);
    // Nothing lies beyond the last main page with skipping on.
    assert!(session.go_to_page(80).unwrap());
    shown_page(&session, 80);
    assert!(!session.turn(true).unwrap());
}

#[test]
fn fixed_and_unmarked_books_have_no_exclusions() {
    let shelf = Shelf::new(&["reader.epub", "text.pdf"]);
    let session = shelf.open("reader.epub");
    let s = settle(&session);
    assert!(!s.contents.hide_notes_available);
    assert_eq!(session.set_hide_notes(true).unwrap(), ExclusionChange::Unavailable);
    assert_eq!(session.state.lock_unpoisoned().hide_notes, None);
    session.close_book().unwrap();
    closed(&session);
    drop(session);

    let session = shelf.open("text.pdf");
    let s = settle(&session);
    assert!(s.layout.fixed);
    assert_eq!(s.layout.main_pages, s.layout.pages);
    assert!(!s.contents.hide_notes_available && !s.contents.hide_notes);
    assert_eq!(s.contents.main_pages, s.layout.pages);
    assert!(s.contents.entries.iter().all(|e| e.counted && !e.left_out));
    assert!(s.contents.entries.iter().all(|e| e.label == (e.page + 1).to_string()));
    assert_eq!(session.set_hide_notes(true).unwrap(), ExclusionChange::Unavailable);
    let first = s.contents.entries.first().expect("the PDF's outline").clone();
    assert_eq!(session.set_section_left_out(first.position, first.level, true).unwrap(), ExclusionChange::Unavailable);
    let mut settings = shelf.app.settings().unwrap();
    settings.skip_hidden = true;
    shelf.app.update_settings(settings).unwrap();
    assert!(!session.settings_changed().unwrap());
}

#[test]
fn search_results_mark_excluded_pages() {
    let shelf = Shelf::new(&["search.epub"]);
    let session = shelf.open("search.epub");
    let s = settle(&session);
    let second = s.contents.entries[entry(&s.contents, "The return")].clone();
    assert_eq!(session.set_section_left_out(second.position, second.level, true).unwrap(), ExclusionChange::Changed);
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Contents { contents } if contents.entries.iter().any(|e| e.left_out)),
    );
    let contents = last_contents(&events).unwrap();
    let excluded_entry = contents.entries.iter().find(|e| e.left_out).unwrap();
    assert!(!excluded_entry.counted && excluded_entry.label.starts_with('['));

    assert!(session.search("Paragraph 150".into()).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Search { search } if search.done && !search.matches.is_empty()),
    );
    let snapshot = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Search { search } if search.done && !search.matches.is_empty() => Some(search.clone()),
            _ => None,
        })
        .unwrap();
    assert!(snapshot.matches.iter().all(|m| m.excluded && m.label.starts_with('[') && m.label.ends_with(']')));

    assert!(session.search("Lovelace".into()).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Search { search } if search.done && search.query == "Lovelace" && !search.matches.is_empty()),
    );
    let snapshot = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Search { search }
                if search.done && search.query == "Lovelace" && !search.matches.is_empty() =>
            {
                Some(search.clone())
            }
            _ => None,
        })
        .unwrap();
    assert!(
        snapshot.matches.iter().all(|m| !m.excluded && !m.label.contains('[')),
        "hits in the counted chapter keep plain numbers: {:?}",
        snapshot.matches
    );
}
