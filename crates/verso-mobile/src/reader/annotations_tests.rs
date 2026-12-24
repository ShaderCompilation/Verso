//! Reader session annotations: highlights, notes, bookmarks, painting,
//! Markdown export, `Job::Annotated`, flush/close, and Kindle record-bytes
//! compatibility.

use std::time::{Duration, Instant};

use verso_core::annotations::mark::{Color, Style};
use verso_core::annotations::{Annotation, Collection, Kind};
use verso_core::document::{Position, TextRange};
use verso_core::sync::clippings::ClippingsState;

use super::tests::{Shelf, closed, flushed, laid_out, page_shown, present, wait};
use super::*;

pub(super) fn wait_annotations_ready(session: &ReaderSession) -> AnnotationsSnapshot {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let _ = session.drain().unwrap();
        let snap = session.annotations().unwrap();
        if snap.ready && !snap.resolving {
            return snap;
        }
        assert!(Instant::now() < deadline, "timed out waiting for annotations ready; got {snap:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits for the Notes event answering `request` (its Entries, Edited or
/// EditFailed).
fn notes_answer(notes: &crate::notes::Notes, request: u64) -> crate::notes::NotesEvent {
    use crate::notes::NotesEvent;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let found = notes.drain().unwrap().into_iter().find(|event| match event {
            NotesEvent::Entries { request_id, .. }
            | NotesEvent::Edited { request_id, .. }
            | NotesEvent::EditFailed { request_id, .. } => *request_id == request,
            _ => false,
        });
        if let Some(event) = found {
            return event;
        }
        assert!(Instant::now() < deadline, "timed out waiting for Notes");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Uses a temporary page bookmark to obtain a real crengine text range and
/// quotation on `page`, then removes the bookmark so the test starts clean.
fn opening_range(session: &ReaderSession, page: u32) -> (String, String, String) {
    assert_eq!(session.toggle_bookmark(Some(page), false).unwrap(), BookmarkToggle::Requested);
    wait(session, |event| matches!(event, ReaderEvent::AnnotationsSaved));
    let snap = session.annotations().unwrap();
    let bm = snap.items.iter().find(|item| item.kind == AnnotationKind::Bookmark && item.page == Some(page)).unwrap();
    let result = (bm.start_position.clone(), bm.end_position.clone(), bm.quotation.clone());
    assert!(!result.0.is_empty() && !result.1.is_empty() && !result.2.is_empty());
    assert_eq!(session.toggle_bookmark(Some(page), false).unwrap(), BookmarkToggle::Removed);
    wait(session, |event| matches!(event, ReaderEvent::AnnotationsSaved));
    result
}

#[test]
fn annotation_created_time_is_shown_to_the_minute() {
    assert_eq!(super::annotations::created_minute("2026-11-20 08:00:00"), "2026-11-20 08:00");
    assert_eq!(super::annotations::created_minute("2026-11-20"), "2026-11-20");
    assert_eq!(super::annotations::created_minute("not a date UTC"), "not a date UTC");
    assert_eq!(super::annotations::created_minute(""), "");
    // A stored UTC time converts to local wall-clock time without seconds.
    let local = verso_core::annotations::created_local("2026-11-14 23:08:05 UTC");
    assert_eq!(super::annotations::created_minute("2026-11-14 23:08:05 UTC"), local[..16].to_owned());
}

#[test]
fn highlight_survives_reopen_with_exact_kindle_record_bytes_and_paints_page() {
    let shelf = Shelf::new(&["reader.epub"]);
    let book_id = shelf.id("reader.epub");
    let session = shelf.open("reader.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    let before_pixels = session.pixels(page0.generation, page0.page, page0.part).unwrap().unwrap();
    let (start, end, quotation) = opening_range(&session, page0.page);

    let id = session
        .add_highlight(
            start.clone(),
            end.clone(),
            quotation.clone(),
            page0.page,
            HighlightStyle::Highlight,
            HighlightColor::Yellow,
            None,
        )
        .unwrap()
        .expect("highlight created");

    // Wait for durable save AND repainted page with higher revision.
    let mut saved = false;
    let mut repainted: Option<ReaderPage> = None;
    let deadline = Instant::now() + Duration::from_secs(20);
    while !saved || repainted.is_none() {
        for event in session.drain().unwrap() {
            match event {
                ReaderEvent::AnnotationsSaved => saved = true,
                ReaderEvent::Page { page } if page.page == page0.page && page.revision > page0.revision => {
                    repainted = Some(page);
                }
                _ => {}
            }
        }
        assert!(Instant::now() < deadline, "timed out waiting for save/repaint: saved={saved} repainted={repainted:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    let repainted = repainted.unwrap();
    let after_pixels = session.pixels(repainted.generation, repainted.page, repainted.part).unwrap().unwrap();
    assert_ne!(before_pixels.rgba(), after_pixels.rgba(), "highlight should paint on the page");

    // Verify exact Kindle record bytes (defaults `kind`, `style`, `color` left out).
    let record_path = shelf.app.store.annotation_dir().join(format!("{id}.json"));
    let disk_bytes = std::fs::read(&record_path).expect("record file on disk");
    let disk_str = std::str::from_utf8(&disk_bytes).unwrap();
    assert!(!disk_str.contains("\"kind\""), "default kind must be omitted: {disk_str}");
    assert!(!disk_str.contains("\"style\""), "default style must be omitted: {disk_str}");
    assert!(!disk_str.contains("\"color\""), "default color must be omitted: {disk_str}");

    let parsed: Annotation = serde_json::from_slice(&disk_bytes).unwrap();
    let kindle_equivalent = Annotation {
        version: 1,
        kind: Kind::Highlight,
        style: Style::Highlight,
        color: Color::Yellow,
        id: id.clone(),
        book: parsed.book.clone(),
        fingerprint: parsed.fingerprint.clone(),
        range: TextRange { start: Position(start.clone()), end: Position(end.clone()) },
        quotation: quotation.clone(),
        created: parsed.created.clone(),
        chapter: parsed.chapter.clone(),
        note: None,
        provenance: None,
    };
    let kindle_bytes = serde_json::to_vec(&kindle_equivalent).unwrap();
    assert_eq!(disk_bytes, kindle_bytes, "phone record bytes must match Kindle record bytes exactly");

    // Verify Job::Annotated marked the book due in sync-clippings.json.
    let clippings_path = ClippingsState::path(&shelf.app.paths.data);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(state) = ClippingsState::load(&clippings_path)
            && state.due.contains(&book_id)
        {
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for Job::Annotated to mark {book_id} due");
        std::thread::sleep(Duration::from_millis(10));
    }

    // Close and reopen: the highlight must resolve at the same page and text.
    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));

    let reopened = shelf.open("reader.epub");
    let (_layout2, _page2) = laid_out(&reopened);
    let snap = wait_annotations_ready(&reopened);
    assert_eq!(snap.items.len(), 1);
    let item = &snap.items[0];
    assert_eq!(item.id, id);
    assert_eq!(item.kind, AnnotationKind::Highlight);
    assert_eq!(item.style, HighlightStyle::Highlight);
    assert_eq!(item.color, HighlightColor::Yellow);
    assert_eq!(item.quotation, quotation);
    assert_eq!(item.start_position, start);
    assert_eq!(item.end_position, end);
    assert_eq!(item.page, Some(page0.page));

    reopened.close_book().unwrap();
    assert!(closed(&reopened).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn edit_delete_bookmark_and_markdown_export() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    let (start, end, quotation) = opening_range(&session, page0.page);

    // 1. Add highlight with note and non-default style/colour.
    let id = session
        .add_highlight(
            start,
            end,
            quotation.clone(),
            page0.page,
            HighlightStyle::Underline,
            HighlightColor::Blue,
            Some("  Initial note  ".into()),
        )
        .unwrap()
        .expect("highlight created");
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    let snap = wait_annotations_ready(&session);
    assert_eq!(snap.items.len(), 1);
    assert_eq!(snap.items[0].style, HighlightStyle::Underline);
    assert_eq!(snap.items[0].color, HighlightColor::Blue);
    assert_eq!(snap.items[0].note.as_deref(), Some("Initial note"));

    // 2. Edit note -> new record id, list updated immediately without reload.
    let id2 = session.set_annotation_note(id.clone(), Some("Updated note".into())).unwrap().expect("note updated");
    assert_ne!(id2, id, "immutable records get a new id on edit");
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    assert_eq!(session.annotations().unwrap().items[0].note.as_deref(), Some("Updated note"));

    // 3. Edit style/colour -> new record id and repaint.
    let id3 = session
        .set_highlight_style(id2.clone(), HighlightStyle::Strikethrough, HighlightColor::Green)
        .unwrap()
        .expect("style updated");
    assert_ne!(id3, id2);
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    let snap = wait_annotations_ready(&session);
    assert_eq!(snap.items[0].style, HighlightStyle::Strikethrough);
    assert_eq!(snap.items[0].color, HighlightColor::Green);

    // 4. Bookmark toggle on current page, add a note to it, confirm before removing.
    assert_eq!(session.toggle_bookmark(None, false).unwrap(), BookmarkToggle::Requested);
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    let snap = session.annotations().unwrap();
    assert_eq!(snap.bookmarked_pages, vec![page0.page]);
    let bm_id = snap.items.iter().find(|i| i.kind == AnnotationKind::Bookmark).unwrap().id.clone();
    let bm_id2 = session.set_annotation_note(bm_id, Some("Bookmark note".into())).unwrap().expect("bookmark note");
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    assert_eq!(session.toggle_bookmark(None, false).unwrap(), BookmarkToggle::ConfirmNote);

    // 5. Markdown export contains highlight, updated note, and bookmark.
    assert!(session.annotations().unwrap().can_export);
    assert!(session.export_annotations().unwrap());
    let events = wait(&session, |e| matches!(e, ReaderEvent::AnnotationsExported { .. }));
    let export_path = events
        .into_iter()
        .find_map(|e| match e {
            ReaderEvent::AnnotationsExported { path } => Some(path),
            _ => None,
        })
        .unwrap();
    let md = std::fs::read_to_string(&export_path).expect("read exported markdown");
    for line in quotation.trim().lines().filter(|l| !l.trim().is_empty()) {
        assert!(md.contains(&format!("> {}", line.trim_end())), "export should include quotation line {line:?}: {md}");
    }
    assert!(md.contains("**Note:** Updated note"), "export should include highlight note: {md}");
    assert!(md.contains("Strikethrough · Green"), "export should include non-default style/colour: {md}");
    assert!(md.contains("**Bookmark**"), "export should include bookmark: {md}");
    assert!(md.contains("**Note:** Bookmark note"), "export should include bookmark note: {md}");

    // 6. Confirmed bookmark toggle removes the noted bookmark; delete removes the highlight.
    assert_eq!(session.toggle_bookmark(None, true).unwrap(), BookmarkToggle::Removed);
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    assert!(session.annotations().unwrap().bookmarked_pages.is_empty());
    assert!(!session.annotations().unwrap().items.iter().any(|i| i.id == bm_id2));

    assert!(session.delete_annotation(id3).unwrap());
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    assert!(session.annotations().unwrap().items.is_empty());

    // 7. Background flush succeeds cleanly.
    assert!(flushed(&session));

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));

    // Reopen confirms deletions persisted.
    let index = shelf.app.library().unwrap().worker().current_nowait().unwrap();
    let ann_id = index.books.iter().find(|b| b.path.ends_with("reader.epub")).unwrap().annotation_id.clone();
    assert!(Collection::load(&shelf.app.store, &ann_id).unwrap().records.is_empty());
}

#[test]
fn adjusting_a_highlights_range_saves_it_and_cancel_puts_it_back() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    let (start, end, quotation) = opening_range(&session, page0.page);
    let id = session
        .add_highlight(
            start.clone(),
            end.clone(),
            quotation,
            page0.page,
            HighlightStyle::Underline,
            HighlightColor::Blue,
            Some("keep me".into()),
        )
        .unwrap()
        .expect("highlight created");
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));

    // Begin: the event names the highlight, and its saved range seeds a selection.
    assert!(session.begin_highlight_adjust(id.clone()).unwrap());
    let events = wait(&session, |e| matches!(e, ReaderEvent::Selection { selection: Some(_) }));
    assert!(events.contains(&ReaderEvent::HighlightAdjust { id: Some(id.clone()) }));
    let seeded = events
        .iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Selection { selection: Some(selection) } => Some(selection.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(seeded.start_position, start);
    assert_eq!(seeded.end_position, end);

    // Cancel: the record keeps its range and note.
    assert!(session.cancel_highlight_adjust().unwrap());
    wait(&session, |e| matches!(e, ReaderEvent::HighlightAdjust { id: None }));
    let snap = session.annotations().unwrap();
    let item = snap.items.iter().find(|i| i.id == id).expect("still there");
    assert_eq!(item.start_position, start);
    assert_eq!(item.end_position, end);
    assert_eq!(item.note.as_deref(), Some("keep me"));

    // Begin again, extend by a word and save: a new record keeps the note,
    // style and colour.
    assert!(session.begin_highlight_adjust(id.clone()).unwrap());
    wait(&session, |e| matches!(e, ReaderEvent::Selection { selection: Some(_) }));
    assert!(session.begin_handle_drag(SelectionHandle::End).unwrap());
    assert!(!session.save_highlight_adjust().unwrap(), "a range under the finger isn't saved");
    assert!(session.end_handle_drag().unwrap());
    assert!(session.adjust_selection(SelectionAdjust::ExtendWord).unwrap());
    // The reply that moves the end comes with the rectangles, so wait for the
    // changed range itself.
    let events = wait(
        &session,
        |e| matches!(e, ReaderEvent::Selection { selection: Some(selection) } if selection.end_position != end),
    );
    let extended = events
        .iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Selection { selection: Some(selection) } => Some(selection.clone()),
            _ => None,
        })
        .unwrap();
    assert_ne!(extended.end_position, end, "extending moves the range's end");

    assert!(session.save_highlight_adjust().unwrap());
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    let snap = session.annotations().unwrap();
    let item = snap.items.iter().find(|i| i.kind == AnnotationKind::Highlight).expect("saved");
    assert_ne!(item.id, id, "an adjusted range is a new immutable record");
    assert_eq!(item.end_position, extended.end_position);
    assert_eq!(item.style, HighlightStyle::Underline, "style stays");
    assert_eq!(item.color, HighlightColor::Blue, "colour stays");
    assert_eq!(item.note.as_deref(), Some("keep me"), "the note stays");

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn adjusting_from_another_page_goes_to_the_highlight_and_a_turn_ends_it() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);
    let (start, end, quotation) = opening_range(&session, page0.page);
    let (style, color) = (HighlightStyle::Highlight, HighlightColor::Yellow);
    let id =
        session.add_highlight(start.clone(), end, quotation, page0.page, style, color, None).unwrap().expect("created");
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    wait_annotations_ready(&session);
    let go_to = |page: u32| {
        assert!(session.go_to_page(page).unwrap());
        let events = wait(&session, |e| matches!(e, ReaderEvent::Page { page: p } if p.page == page));
        let page = events.into_iter().rev().find_map(|e| match e {
            ReaderEvent::Page { page: p } if p.page == page => Some(p),
            _ => None,
        });
        assert!(present(&session, &page.unwrap()));
    };
    go_to(page0.page + 1);

    // The highlight starts on another page: its range is selected once that page is shown.
    assert!(session.begin_highlight_adjust(id.clone()).unwrap());
    let events = wait(&session, |e| matches!(e, ReaderEvent::Page { page: p } if p.page == page0.page));
    let target = events.into_iter().rev().find_map(|e| match e {
        ReaderEvent::Page { page: p } if p.page == page0.page => Some(p),
        _ => None,
    });
    assert!(present(&session, &target.unwrap()));
    let selected =
        |e: &ReaderEvent| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.start_position == start);
    let events = wait(&session, selected);
    assert!(!events.contains(&ReaderEvent::HighlightAdjust { id: None }), "showing its page keeps the edit");

    // Leaving the page drops the selection, so the edit ends with it and text can be selected again.
    assert!(session.go_to_page(page0.page + 1).unwrap());
    wait(&session, |e| matches!(e, ReaderEvent::HighlightAdjust { id: None }));
    assert!(!session.save_highlight_adjust().unwrap());
    go_to(page0.page);
    assert!(session.start_selection(300, 300).unwrap());

    // Turning back before the highlight's page is shown ends the edit too.
    go_to(page0.page + 1);
    assert!(session.begin_highlight_adjust(id.clone()).unwrap());
    go_to(page0.page + 1);
    wait(&session, |e| matches!(e, ReaderEvent::HighlightAdjust { id: None }));

    // So does removing the highlight.
    go_to(page0.page);
    assert!(session.begin_highlight_adjust(id.clone()).unwrap());
    assert!(session.delete_annotation(id).unwrap());
    wait(&session, |e| matches!(e, ReaderEvent::HighlightAdjust { id: None }));
    assert!(session.start_selection(300, 300).unwrap());
    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn undoing_a_plain_bookmark_removal_puts_the_exact_record_back() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    assert_eq!(session.toggle_bookmark(Some(page0.page), false).unwrap(), BookmarkToggle::Requested);
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    let snap = session.annotations().unwrap();
    let bookmark = snap.items.iter().find(|i| i.kind == AnnotationKind::Bookmark).unwrap().clone();

    assert_eq!(session.toggle_bookmark(Some(page0.page), false).unwrap(), BookmarkToggle::Removed);
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    assert!(session.annotations().unwrap().bookmarked_pages.is_empty());

    assert!(session.restore_removed_bookmark().unwrap());
    wait(&session, |e| matches!(e, ReaderEvent::Annotations { .. }));
    let snap = session.annotations().unwrap();
    assert_eq!(snap.bookmarked_pages, vec![page0.page]);
    let restored = snap.items.iter().find(|i| i.kind == AnnotationKind::Bookmark).expect("back");
    assert_eq!(restored.id, bookmark.id, "the exact record comes back");
    assert_eq!(restored.quotation, bookmark.quotation);
    assert!(!session.restore_removed_bookmark().unwrap(), "nothing left to undo");

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn deleting_a_bookmark_keeps_it_for_undo_like_a_toggle() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    assert_eq!(session.toggle_bookmark(Some(page0.page), false).unwrap(), BookmarkToggle::Requested);
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    let snap = session.annotations().unwrap();
    let bookmark = snap.items.iter().find(|i| i.kind == AnnotationKind::Bookmark).unwrap().clone();

    // Deleting the entry (the path a Notes removal takes while the book is
    // open) leaves the bookmark restorable, like the page's own toggle.
    assert!(session.delete_annotation(bookmark.id.clone()).unwrap());
    wait(&session, |e| matches!(e, ReaderEvent::AnnotationsSaved));
    assert!(session.annotations().unwrap().bookmarked_pages.is_empty());

    assert!(session.restore_removed_bookmark().unwrap());
    wait(&session, |e| matches!(e, ReaderEvent::Annotations { .. }));
    let restored = session.annotations().unwrap();
    let back = restored.items.iter().find(|i| i.kind == AnnotationKind::Bookmark).expect("back");
    assert_eq!(back.id, bookmark.id, "the exact record comes back");

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn a_jump_asked_for_before_the_first_page_opens_at_the_passage() {
    let shelf = Shelf::new(&["reader.epub"]);
    let first = shelf.open("reader.epub");
    let (layout, page0) = laid_out(&first);
    assert!(present(&first, &page0));
    wait_annotations_ready(&first);
    let last = layout.pages - 1;
    first.go_to_page(last).unwrap();
    let target = page_shown(&first, last);
    let (start, ..) = opening_range(&first, target.page);
    first.close_book().unwrap();
    assert!(closed(&first).contains(&ReaderEvent::Closed { saved: true }));

    // A jump asked for before the first page is drawn wins over the saved
    // place: the passage's page is the first one announced.
    let second = shelf.open("reader.epub");
    second.jump_to_position(start, ReaderJump::Passage).unwrap();
    let (_layout, opened) = laid_out(&second);
    assert_eq!(opened.page, target.page, "the passage page, not the saved page, is announced first");
    second.close_book().unwrap();
    assert!(closed(&second).contains(&ReaderEvent::Closed { saved: true }));

    // A passage the book no longer has opens the book where it would have
    // opened, with the failure shown, instead of failing the open.
    let third = shelf.open("reader.epub");
    third.jump_to_position("/body/DocFragment[999]/p[999]/text().0".into(), ReaderJump::Passage).unwrap();
    let events = wait(&third, |e| matches!(e, ReaderEvent::Failed { .. } | ReaderEvent::OpenFailed { .. }));
    assert!(events.iter().any(|e| matches!(e, ReaderEvent::Failed { .. })), "{events:?}");
    let opened = events.iter().find_map(|e| match e {
        ReaderEvent::Page { page } => Some(page.clone()),
        _ => None,
    });
    assert_eq!(opened.map(|p| p.page), Some(0), "the saved place (none was presented, so the start)");
    third.close_book().unwrap();
    assert!(closed(&third).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn highlight_paints_visibly_on_dark_and_black_themes() {
    use crate::settings::Theme;

    let shelf = Shelf::new(&["reader.epub"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.theme = Theme::Black;
    shelf.app.update_settings(settings.clone()).unwrap();

    let session = shelf.open("reader.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    let before = session.pixels(page0.generation, page0.page, page0.part).unwrap().unwrap();
    assert_eq!(&before.rgba()[..4], &[0, 0, 0, 255], "Black theme clears margin to black");

    let (start, end, quotation) = opening_range(&session, page0.page);
    session
        .add_highlight(start, end, quotation, page0.page, HighlightStyle::Highlight, HighlightColor::Yellow, None)
        .unwrap()
        .expect("highlight created");

    let repainted = wait(
        &session,
        |e| matches!(e, ReaderEvent::Page { page } if page.page == page0.page && page.revision > page0.revision),
    )
    .into_iter()
    .rev()
    .find_map(|e| match e {
        ReaderEvent::Page { page } if page.page == page0.page && page.revision > page0.revision => Some(page),
        _ => None,
    })
    .unwrap();
    let black_after = session.pixels(repainted.generation, repainted.page, repainted.part).unwrap().unwrap();
    let yellow_dark = verso_core::gfx::Tint::of(Color::Yellow).dark_shades().0;
    let tinted_black = black_after
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|&&p| p == [yellow_dark.r, yellow_dark.g, yellow_dark.b, 255])
        .count();
    assert!(tinted_black > 50, "yellow highlight must visibly tint Black background; got {tinted_black} pixels");

    // Switch to Theme::Dark and confirm the highlight tints the dark background too.
    settings.theme = Theme::Dark;
    shelf.app.update_settings(settings).unwrap();
    session.settings_changed().unwrap();
    let (_dark_layout, dark_page) = laid_out(&session);
    wait_annotations_ready(&session);
    let dark_pixels = session.pixels(dark_page.generation, dark_page.page, dark_page.part).unwrap().unwrap();
    let bg = [dark_pixels.rgba()[0], dark_pixels.rgba()[1], dark_pixels.rgba()[2]];
    assert!(bg[0] > 0 && bg[0] < 60, "Dark theme has a dark non-black background: {bg:?}");
    let expected = [bg[0].max(yellow_dark.r), bg[1].max(yellow_dark.g), bg[2].max(yellow_dark.b), 255];
    let tinted_dark = dark_pixels.rgba().as_chunks::<4>().0.iter().filter(|&&p| p == expected).count();
    assert!(tinted_dark > 50, "yellow highlight must visibly tint Dark background; got {tinted_dark} pixels");

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn notes_edits_go_through_the_open_reader_and_are_saved_by_notes_once_it_closes() {
    use crate::notes::{NotesEditFailure, NotesEvent, NotesQuery, NotesScope, NotesShow, NotesSort};
    let shelf = Shelf::new(&["reader.epub"]);
    let book_id = shelf.id("reader.epub");
    let session = shelf.open("reader.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);
    let (start, end, quotation) = opening_range(&session, page0.page);
    let style = (HighlightStyle::Highlight, HighlightColor::Yellow);
    let id = session.add_highlight(start, end, quotation, page0.page, style.0, style.1, None).unwrap().unwrap();
    wait(&session, |event| matches!(event, ReaderEvent::AnnotationsSaved));

    let notes = shelf.app.notes().unwrap();
    let scope = NotesScope::LibraryBook { id: book_id.clone() };
    let query =
        NotesQuery { scope, show: NotesShow::All, color: None, text: String::new(), sort: NotesSort::BookOrder };
    let NotesEvent::Entries { entries, .. } = notes_answer(&notes, notes.entries(query, 10).unwrap()) else {
        panic!("no list")
    };
    let book = entries.book.expect("the scoped book");
    assert_eq!((book.book_id.as_deref(), entries.total), (Some(book_id.as_str()), 1));

    // Open: the reader makes the edit and saves it, as its own, a little later.
    let NotesEvent::Edited { replacement: Some(noted), saved: false, .. } =
        notes_answer(&notes, notes.set_note(book.key.clone(), id.clone(), Some("from Notes".into())).unwrap())
    else {
        panic!("not edited")
    };
    let snapshot = session.annotations().unwrap();
    assert_eq!(
        (snapshot.items[0].id.as_str(), snapshot.items[0].note.as_deref()),
        (noted.as_str(), Some("from Notes"))
    );
    // Until that save ends the next edit waits, and then changes only its field.
    let recolour = notes.set_style(book.key.clone(), noted, None, Some(HighlightColor::Blue)).unwrap();
    assert_eq!(notes.drain().unwrap(), []);
    wait(&session, |event| matches!(event, ReaderEvent::AnnotationsSaved));
    let NotesEvent::Edited { replacement: Some(noted), .. } = notes_answer(&notes, recolour) else {
        panic!("not recoloured")
    };
    let item = &session.annotations().unwrap().items[0];
    assert_eq!((item.note.as_deref(), item.style, item.color), (Some("from Notes"), style.0, HighlightColor::Blue));
    wait(&session, |event| matches!(event, ReaderEvent::AnnotationsSaved));
    let NotesEvent::EditFailed { failure, .. } =
        notes_answer(&notes, notes.remove(book.key.clone(), id.clone()).unwrap())
    else {
        panic!("removed a replaced entry")
    };
    assert_eq!(failure, NotesEditFailure::Missing);

    // Closed: Notes saves it, once the reader's last save let go of the book.
    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
    let removed = loop {
        match notes_answer(&notes, notes.remove(book.key.clone(), noted.clone()).unwrap()) {
            NotesEvent::EditFailed { failure: NotesEditFailure::Busy, .. } => {
                std::thread::sleep(Duration::from_millis(10))
            }
            event => break event,
        }
    };
    assert!(matches!(removed, NotesEvent::Edited { replacement: None, .. }), "{removed:?}");
    let saved = Collection::load(&shelf.app.store, &book.key).unwrap();
    assert!(saved.records.is_empty());
    assert_eq!(saved.manifest.book.map(|b| b.title), Some(book.title));
}

#[test]
fn a_notes_style_edit_repaints_the_open_page() {
    use crate::notes::{NotesEvent, NotesQuery, NotesScope, NotesShow, NotesSort};
    use verso_core::annotations::mark::Color as MarkColor;
    use verso_core::gfx::Tint;

    let shelf = Shelf::new(&["reader.epub"]);
    let book_id = shelf.id("reader.epub");
    let session = shelf.open("reader.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    let (start, end, quotation) = opening_range(&session, page0.page);
    let id = session
        .add_highlight(start, end, quotation, page0.page, HighlightStyle::Highlight, HighlightColor::Yellow, None)
        .unwrap()
        .expect("highlight created");
    // The fill is painted before the edit: count its pixels as the baseline.
    let painted = wait(
        &session,
        |e| matches!(e, ReaderEvent::Page { page } if page.page == page0.page && page.revision > page0.revision),
    )
    .into_iter()
    .rev()
    .find_map(|e| match e {
        ReaderEvent::Page { page } if page.page == page0.page && page.revision > page0.revision => Some(page),
        _ => None,
    })
    .unwrap();
    let yellow = Tint::of(MarkColor::Yellow).shades(false).0;
    let before = session.pixels(painted.generation, painted.page, painted.part).unwrap().unwrap();
    let yellow_before =
        before.rgba().as_chunks::<4>().0.iter().filter(|&&p| p == [yellow.r, yellow.g, yellow.b, 255]).count();
    assert!(yellow_before > 50, "the yellow fill is painted first; got {yellow_before} pixels");

    // The same edit through Notes: the open reader makes it, and the page is
    // rendered again in the new style and colour.
    let notes = shelf.app.notes().unwrap();
    let query = NotesQuery {
        scope: NotesScope::LibraryBook { id: book_id.clone() },
        show: NotesShow::All,
        color: None,
        text: String::new(),
        sort: NotesSort::BookOrder,
    };
    let NotesEvent::Entries { entries, .. } = notes_answer(&notes, notes.entries(query, 10).unwrap()) else {
        panic!("no list")
    };
    let book = entries.book.expect("the scoped book");
    let NotesEvent::Edited { replacement: Some(edited), .. } = notes_answer(
        &notes,
        notes
            .set_style(book.key.clone(), id.clone(), Some(HighlightStyle::Strikethrough), Some(HighlightColor::Green))
            .unwrap(),
    ) else {
        panic!("not edited")
    };
    assert_ne!(edited, id, "a restyled record gets a new id");
    let repainted = wait(
        &session,
        |e| matches!(e, ReaderEvent::Page { page } if page.page == page0.page && page.revision > painted.revision),
    )
    .into_iter()
    .rev()
    .find_map(|e| match e {
        ReaderEvent::Page { page } if page.page == page0.page && page.revision > painted.revision => Some(page),
        _ => None,
    })
    .unwrap();
    let after = session.pixels(repainted.generation, repainted.page, repainted.part).unwrap().unwrap();
    let green_line = Tint::of(MarkColor::Green).shades(false).1;
    let pixels = after.rgba().as_chunks::<4>().0;
    let green = pixels.iter().filter(|&&p| p == [green_line.r, green_line.g, green_line.b, 255]).count();
    let yellow_after = pixels.iter().filter(|&&p| p == [yellow.r, yellow.g, yellow.b, 255]).count();
    assert!(green > 0, "the strikethrough line is painted in green; got {green} pixels");
    assert_eq!(yellow_after, 0, "the old yellow fill is gone from the page");

    let snapshot = wait_annotations_ready(&session);
    let item = snapshot.items.iter().find(|i| i.id == edited).expect("the restyled entry");
    assert_eq!((item.style, item.color), (HighlightStyle::Strikethrough, HighlightColor::Green));

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}
