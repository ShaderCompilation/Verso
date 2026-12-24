//! Reader session selection with handles: word select, dragging handles,
//! highlight creation and hit-testing, selective lifecycle clearing, and fixed
//! layouts.

use std::time::{Duration, Instant};

use super::selection::several_words;
use super::tests::{Shelf, closed, laid_out, present, wait};
use super::*;
use crate::dictionary::DictionaryEvent;
use crate::settings::Theme;

fn wait_annotations_ready(session: &ReaderSession) -> AnnotationsSnapshot {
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

/// Starts a word selection at `(x, y)`, lifts the finger, and waits for
/// the engine reply.
fn try_word(session: &ReaderSession, x: i32, y: i32) -> Option<ReaderSelection> {
    if !session.start_selection(x, y).unwrap() {
        return None;
    }
    assert!(session.end_handle_drag().unwrap(), "the long-press touch ends");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        for event in session.drain().unwrap() {
            if let ReaderEvent::Selection { selection: Some(selection) } = event {
                return Some(selection);
            }
        }
        if !session.state.lock_unpoisoned().selection.busy() {
            return session.selection().unwrap();
        }
        assert!(Instant::now() < deadline, "selection at ({x}, {y}) timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Finds a word on the displayed page by probing the rendered text.
fn find_word(session: &ReaderSession) -> (i32, i32, ReaderSelection) {
    for y in (50..200).step_by(12) {
        for x in (50..340).step_by(16) {
            if let Some(selection) = try_word(session, x, y)
                && !selection.text.is_empty()
            {
                return (x, y, selection);
            }
        }
    }
    panic!("no word found on the displayed page");
}

#[test]
fn word_selection_drag_highlight_paints_hits_and_reopens() {
    let shelf = Shelf::new(&["selection.epub"]);
    let session = shelf.open("selection.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);
    assert_eq!(session.selection().unwrap(), None);

    let (_x, _y, first) = find_word(&session);
    assert_eq!(first.generation, page0.generation);
    assert_eq!(first.page, page0.page);
    assert!(!first.text.is_empty());
    assert!(!first.rects.is_empty());
    assert!(first.can_save);
    assert_eq!(session.selection().unwrap(), Some(first.clone()));

    // Handle geometry follows the first/last rectangles and their RTL flags.
    let start = first.rects.first().unwrap();
    let end = first.rects.last().unwrap();
    let start_edge = if first.start_rtl { start.x + start.width } else { start.x };
    let start_anchor = if first.start_rtl { start_edge - 1 } else { start_edge + 1 };
    assert_eq!((first.start_handle.edge_x, first.start_handle.anchor_x), (start_edge, start_anchor));
    assert_eq!(first.start_handle.visible, first.start_visible);
    assert!(first.start_handle.above);
    let end_edge = if first.end_rtl { end.x } else { end.x + end.width };
    let end_anchor = if first.end_rtl { end_edge + 1 } else { end_edge - 1 };
    assert_eq!((first.end_handle.edge_x, first.end_handle.anchor_x), (end_edge, end_anchor));
    assert_eq!(first.end_handle.visible, first.end_visible);
    assert!(!first.end_handle.above);

    // Dragging the end handle extends the selection; repeated moves while a
    // request is in flight coalesce to the last point.
    assert!(session.begin_handle_drag(SelectionHandle::End).unwrap());
    for x in (200..=350).step_by(10) {
        assert!(session.drag_selection(x, 250).unwrap());
    }
    assert!(session.end_handle_drag().unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Selection { selection: Some(s) } if s.text.len() > first.text.len()),
    );
    let extended = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Selection { selection: Some(s) } if s.text.len() > first.text.len() => Some(s),
            _ => None,
        })
        .expect("extended selection event");
    assert!(extended.text.len() > first.text.len(), "drag extends the passage");
    assert_ne!(extended.end_position, first.end_position);
    assert!(!extended.rects.is_empty());

    // Saving the selection creates the highlight, clears the selection, paints
    // the page and bumps its revision.
    let before_pixels = session.pixels(page0.generation, page0.page, page0.part).unwrap().unwrap();
    let id = session
        .highlight_selection(HighlightStyle::Underline, HighlightColor::Blue, Some("  phone note  ".into()))
        .unwrap()
        .expect("highlight created from the selection");
    assert_eq!(session.selection().unwrap(), None, "successful highlight clears the selection");
    let mut cleared = false;
    let mut saved = false;
    let mut repainted: Option<ReaderPage> = None;
    let deadline = Instant::now() + Duration::from_secs(20);
    while !cleared || !saved || repainted.is_none() {
        for event in session.drain().unwrap() {
            match event {
                ReaderEvent::Selection { selection: None } => cleared = true,
                ReaderEvent::AnnotationsSaved => saved = true,
                ReaderEvent::Page { page } if page.page == page0.page && page.revision > page0.revision => {
                    repainted = Some(page);
                }
                _ => {}
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for clear/save/repaint: cleared={cleared} saved={saved} repainted={repainted:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let repainted = repainted.unwrap();
    assert!(present(&session, &repainted));
    let after_pixels = session.pixels(repainted.generation, repainted.page, repainted.part).unwrap().unwrap();
    assert_ne!(before_pixels.rgba(), after_pixels.rgba(), "the highlight paints on the page");

    let hit = extended.rects.first().unwrap();
    let (hx, hy) = (hit.x + hit.width / 2, hit.y + hit.height / 2);
    assert_eq!(session.annotation_at(hx, hy).unwrap(), Some(id.clone()));
    assert_eq!(session.tap(hx, hy).unwrap(), ReaderTap::Highlight { id: id.clone() });
    assert_eq!(session.annotation_at(1, 1).unwrap(), None);
    assert_eq!(session.tap(1, 1).unwrap(), ReaderTap::None);

    // Reopening keeps the highlight at the same text and range.
    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
    let reopened = shelf.open("selection.epub");
    let (_layout2, _page2) = laid_out(&reopened);
    let snap = wait_annotations_ready(&reopened);
    assert_eq!(snap.items.len(), 1);
    let item = &snap.items[0];
    assert_eq!(item.id, id);
    assert_eq!(item.kind, AnnotationKind::Highlight);
    assert_eq!(item.style, HighlightStyle::Underline);
    assert_eq!(item.color, HighlightColor::Blue);
    assert_eq!(item.quotation, extended.text);
    assert_eq!(item.start_position, extended.start_position);
    assert_eq!(item.end_position, extended.end_position);
    assert_eq!(item.note, Some("phone note".into()));
    assert_eq!(item.page, Some(page0.page));
    assert_eq!(reopened.selection().unwrap(), None);
    reopened.close_book().unwrap();
    assert!(closed(&reopened).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn a_held_word_is_looked_up_with_the_phrase_around_it() {
    let shelf = Shelf::new(&["selection.epub"]);
    let session = shelf.open("selection.epub");
    let (_layout, page) = laid_out(&session);
    assert!(present(&session, &page));
    // A word with another after it in its paragraph.
    let (held, context) = (50..400)
        .step_by(24)
        .find_map(|y| {
            let held = try_word(&session, 60, y)?;
            let context = session.lookup_context().unwrap()?;
            (context.anchor + 1 < context.units.len()).then_some((held, context))
        })
        .expect("a held word has its neighbours");
    let units: Vec<_> = context.units.iter().map(|unit| &context.text[unit.clone()]).collect();
    assert_eq!(units[context.anchor], held.text);
    let phrase = units[context.anchor..=context.anchor + 1].join(" ");
    crate::dictionary::tests::write_stardict(
        &shelf.dir.path().join("files/verso/dictionaries/phrases.ifo"),
        "Phrases",
        &[(&phrase, "two words")],
    );
    let dictionary = shelf.app.dictionary().unwrap();
    let found = |request: u64| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            for event in dictionary.drain().unwrap() {
                if let DictionaryEvent::Lookup { result } = event
                    && result.request_id == request
                    && result.complete
                {
                    return result.matches.first().map(|matched| matched.query.clone());
                }
            }
            assert!(Instant::now() < deadline, "timed out waiting for the lookup");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let selected = dictionary.lookup_selection(held.text.clone(), session.clone()).unwrap();
    assert_eq!(found(selected), Some(phrase));
    let typed = dictionary.lookup(held.text, None).unwrap();
    assert_eq!(found(typed), None, "a typed word has no neighbours");
}

#[test]
fn turning_relayout_resize_and_close_clear_the_selection() {
    let shelf = Shelf::new(&["selection.epub"]);
    let session = shelf.open("selection.epub");
    let (layout, page0) = laid_out(&session);
    assert!(layout.pages > 1);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    let (x, y, _) = find_word(&session);
    assert!(session.selection().unwrap().is_some());
    assert!(session.turn(true).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page == page0.page + 1));
    assert!(
        events.iter().any(|e| matches!(e, ReaderEvent::Selection { selection: None })),
        "turning clears the selection and emits None: {events:?}"
    );
    let next = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Page { page } if page.page == page0.page + 1 => Some(page),
            _ => None,
        })
        .expect("the next page is drawn");
    assert!(present(&session, &next));
    assert!(session.start_selection(x, y).unwrap());
    assert!(session.clear_selection().unwrap());
    let _ = session.drain().unwrap();
    std::thread::sleep(Duration::from_millis(30));
    let late = session.drain().unwrap();
    assert!(!late.iter().any(|e| matches!(e, ReaderEvent::Selection { selection: Some(_) })));
    assert_eq!(session.selection().unwrap(), None);

    // Relayout (theme change) clears an active selection.
    let (_x, _y, _) = find_word(&session);
    assert!(session.selection().unwrap().is_some());
    let mut settings = shelf.app.settings().unwrap();
    settings.theme = Theme::Sepia;
    shelf.app.update_settings(settings).unwrap();
    assert!(session.settings_changed().unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::Selection { selection: None }));
    assert!(events.iter().any(|e| matches!(e, ReaderEvent::Selection { selection: None })));
    assert_eq!(session.selection().unwrap(), None);
    let (_sepia, first) = laid_out(&session);
    assert!(present(&session, &first));

    // Resize clears an active selection too.
    let (_x, _y, _) = find_word(&session);
    assert!(session.selection().unwrap().is_some());
    session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
    let events = wait(&session, |event| matches!(event, ReaderEvent::Selection { selection: None }));
    assert!(events.iter().any(|e| matches!(e, ReaderEvent::Selection { selection: None })));
    assert_eq!(session.selection().unwrap(), None);
    let (_landscape, first) = laid_out(&session);
    assert!(present(&session, &first));

    // Closing clears an active selection before Closed.
    let (_x, _y, _) = find_word(&session);
    assert!(session.selection().unwrap().is_some());
    session.close_book().unwrap();
    let events = closed(&session);
    assert!(events.iter().any(|e| matches!(e, ReaderEvent::Selection { selection: None })));
}

#[test]
fn touch_holds_the_selection_and_release_is_consumed_once() {
    let shelf = Shelf::new(&["selection.epub"]);
    let session = shelf.open("selection.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    let (x, y, _first) = find_word(&session);
    // A long press selects its word while the finger still holds it: the
    // snapshot cannot be saved and saving is refused.
    assert!(session.start_selection(x, y).unwrap());
    let deadline = Instant::now() + Duration::from_secs(5);
    let held = loop {
        let events = session.drain().unwrap();
        let event = events.into_iter().find_map(|event| match event {
            ReaderEvent::Selection { selection: Some(selection) } if !selection.text.is_empty() => Some(selection),
            _ => None,
        });
        if event.is_some() {
            break event;
        }
        let snapshot = session.selection().unwrap();
        if snapshot.as_ref().is_some_and(|s| !s.text.is_empty()) {
            break snapshot;
        }
        assert!(Instant::now() < deadline, "timed out waiting for the long-press word");
        std::thread::sleep(Duration::from_millis(2));
    }
    .expect("long-press selection");
    assert!(!held.can_save, "touch holds the selection");
    assert_eq!(
        session.highlight_selection(HighlightStyle::Highlight, HighlightColor::Yellow, None).unwrap(),
        None,
        "no highlight while the touch holds the selection"
    );
    assert!(session.drag_selection(x + 30, y).unwrap(), "moving while pressed extends the word");
    let end_events = {
        assert!(session.end_handle_drag().unwrap());
        assert!(!session.end_handle_drag().unwrap(), "one touch has one release");
        wait(&session, |event| matches!(event, ReaderEvent::Selection { selection: Some(s) } if s.can_save))
    };
    let released = end_events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Selection { selection: Some(s) } if s.can_save => Some(s),
            _ => None,
        })
        .expect("released selection");
    assert!(!released.text.is_empty());
    assert!(
        session.state.lock_unpoisoned().take_released_for_test().is_none(),
        "the phone's touch handling consumed the release once"
    );
    assert!(
        session.highlight_selection(HighlightStyle::Highlight, HighlightColor::Yellow, None).unwrap().is_some(),
        "a released selection saves"
    );
    assert_eq!(session.selection().unwrap(), None);
    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn fixed_layout_books_refuse_selection_gracefully() {
    let shelf = Shelf::new(&["comic.cbz"]);
    let session = shelf.open("comic.cbz");
    let (layout, page0) = laid_out(&session);
    assert!(layout.fixed);
    assert!(present(&session, &page0));
    assert_eq!(session.selection().unwrap(), None);
    assert!(!session.start_selection(120, 120).unwrap());
    assert_eq!(session.selection().unwrap(), None);
    assert!(!session.begin_handle_drag(SelectionHandle::Start).unwrap());
    assert!(!session.begin_handle_drag(SelectionHandle::End).unwrap());
    assert!(!session.drag_selection(120, 120).unwrap());
    assert!(!session.end_handle_drag().unwrap());
    assert!(!session.clear_selection().unwrap());
    assert_eq!(session.highlight_selection(HighlightStyle::Highlight, HighlightColor::Yellow, None).unwrap(), None);
    assert_eq!(session.annotation_at(120, 120).unwrap(), None);
    let events = session.drain().unwrap();
    assert!(
        !events.iter().any(|event| matches!(event, ReaderEvent::Selection { .. })),
        "no selection events on a fixed layout: {events:?}"
    );
    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn adjust_extend_shorten_sentence_and_select_page_word() {
    let shelf = Shelf::new(&["selection.epub"]);
    let session = shelf.open("selection.epub");
    let (_layout, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    // Real page words come from the engine and map 1-to-1 to select_page_word indices.
    assert!(session.request_page_words().unwrap());
    let events = wait(&session, |e| matches!(e, ReaderEvent::PageWordsReady { .. }));
    let words = events
        .into_iter()
        .find_map(|e| match e {
            ReaderEvent::PageWordsReady { words } => Some(words),
            _ => None,
        })
        .expect("page words ready");
    assert_eq!(words.generation, page0.generation);
    assert_eq!(words.page, page0.page);
    assert!(words.words.len() >= 2, "expected multiple words on page 0: {:?}", words.words);

    assert!(session.select_page_word(0).unwrap());
    let events = wait(&session, |e| matches!(e, ReaderEvent::Selection { selection: Some(_) }));
    let single = events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Selection { selection: Some(s) } => Some(s),
            _ => None,
        })
        .expect("first word selected");
    assert_eq!(single.text, words.words[0]);
    assert!(single.can_save);
    assert!(!single.can_shorten);
    assert_eq!(single.start_page, single.end_page);

    // Extend one word forward.
    assert!(session.adjust_selection(SelectionAdjust::ExtendWord).unwrap());
    let events = wait(
        &session,
        |e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.text.len() > single.text.len()),
    );
    let extended = events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Selection { selection: Some(s) } => Some(s),
            _ => None,
        })
        .expect("extended selection");
    assert!(extended.can_shorten);
    assert!(extended.text.contains(&words.words[0]));
    assert!(extended.text.contains(&words.words[1]));

    // Shorten one word back to the single word.
    assert!(session.adjust_selection(SelectionAdjust::ShortenWord).unwrap());
    let events =
        wait(&session, |e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.text == single.text));
    let shortened = events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Selection { selection: Some(s) } => Some(s),
            _ => None,
        })
        .expect("shortened selection");
    assert_eq!(shortened.text, single.text);
    assert!(!shortened.can_shorten);

    // Two taps before the first reply extend by two words, and only the last
    // answer can be saved.
    assert!(session.adjust_selection(SelectionAdjust::ExtendWord).unwrap());
    assert!(session.adjust_selection(SelectionAdjust::ExtendWord).unwrap());
    let events = wait(&session, |e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.can_save));
    let twice = events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Selection { selection: Some(s) } => Some(s),
            _ => None,
        })
        .expect("twice extended selection");
    assert_eq!(twice.text.split_whitespace().count(), 3, "{}", twice.text);
    assert!(session.adjust_selection(SelectionAdjust::ShortenWord).unwrap());
    assert!(session.adjust_selection(SelectionAdjust::ShortenWord).unwrap());
    wait(
        &session,
        |e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.can_save && s.text == single.text),
    );

    // Select sentence expands outward to include surrounding sentence text.
    assert!(session.adjust_selection(SelectionAdjust::SelectSentence).unwrap());
    let events = wait(
        &session,
        |e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.text.len() >= single.text.len() && s.text != single.text),
    );
    let sentence = events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Selection { selection: Some(s) } => Some(s),
            _ => None,
        })
        .expect("sentence selection");
    assert!(sentence.text.contains(&single.text));
    assert!(sentence.can_save);

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn multipage_edge_continuation_show_start_end_and_cancel_restore() {
    let shelf = Shelf::new(&["selection.epub"]);
    let session = shelf.open("selection.epub");
    let (layout, page0) = laid_out(&session);
    assert!(layout.pages > 1);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);

    let (x, y, first) = find_word(&session);
    assert_eq!(first.start_page, page0.page);

    // Continue on next page turns to page 1 while keeping the anchor and extending across pages.
    assert!(session.continue_selection_page(true).unwrap());
    let page_events = wait(&session, |e| matches!(e, ReaderEvent::Page { page } if page.page == page0.page + 1));
    let page1 = page_events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Page { page } if page.page == page0.page + 1 => Some(page),
            _ => None,
        })
        .expect("page 1 arrived");
    assert!(present(&session, &page1));
    let sel_events = wait(
        &session,
        |e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.end_page >= page1.page && s.can_save),
    );
    let multi = sel_events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Selection { selection: Some(s) } if s.end_page >= page1.page && s.can_save => Some(s),
            _ => None,
        })
        .expect("multi-page selection");
    assert_eq!(multi.start_page, page0.page);
    assert!(multi.end_page >= page1.page);
    assert!(multi.text.len() > first.text.len(), "expected multi-page text to extend beyond first word");
    assert!(multi.end_visible);
    assert!(!multi.start_visible);

    // Show start jumps back to page 0 while keeping the multi-page selection active.
    assert!(session.adjust_selection(SelectionAdjust::ShowStart).unwrap());
    let back_events = wait(&session, |e| matches!(e, ReaderEvent::Page { page } if page.page == page0.page));
    let shown0 = back_events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Page { page } if page.page == page0.page => Some(page),
            _ => None,
        })
        .expect("back on page 0");
    assert!(present(&session, &shown0));
    let start_sel = wait(
        &session,
        |e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.page == page0.page && s.start_visible),
    )
    .into_iter()
    .rev()
    .find_map(|e| match e {
        ReaderEvent::Selection { selection: Some(s) } if s.page == page0.page && s.start_visible => Some(s),
        _ => None,
    })
    .expect("start visible on page 0");
    assert!(start_sel.start_visible);
    assert!(!start_sel.end_visible);
    assert!(start_sel.end_page >= page1.page);

    // Show end jumps back to end_page while keeping selection active.
    let target_end = start_sel.end_page;
    assert!(session.adjust_selection(SelectionAdjust::ShowEnd).unwrap());
    let end_page_events = wait(&session, |e| matches!(e, ReaderEvent::Page { page } if page.page == target_end));
    let shown_end = end_page_events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Page { page } if page.page == target_end => Some(page),
            _ => None,
        })
        .expect("back on end page");
    assert!(present(&session, &shown_end));
    let end_sel = wait(
        &session,
        |e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.page == target_end && s.end_visible),
    )
    .into_iter()
    .rev()
    .find_map(|e| match e {
        ReaderEvent::Selection { selection: Some(s) } if s.page == target_end && s.end_visible => Some(s),
        _ => None,
    })
    .expect("end visible on end page");
    assert!(end_sel.end_visible);

    // Cancelling a handle drag restores the pre-drag selection cleanly.
    assert!(session.begin_handle_drag(SelectionHandle::End).unwrap());
    assert!(session.drag_selection(50, 50).unwrap());
    assert!(session.cancel_selection_drag().unwrap());
    let restored = wait(
        &session,
        |e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if s.text == end_sel.text && s.can_save),
    );
    assert!(restored.iter().any(|e| matches!(e, ReaderEvent::Selection { selection: Some(_) })));

    // Clear, then start a new long-press drag and cancel it: selection drops cleanly.
    assert!(session.clear_selection().unwrap());
    let _ = session.drain().unwrap();
    assert!(session.start_selection(x, y).unwrap());
    assert!(session.cancel_selection_drag().unwrap());
    let cleared = wait(&session, |e| matches!(e, ReaderEvent::Selection { selection: None }));
    assert!(cleared.iter().any(|e| matches!(e, ReaderEvent::Selection { selection: None })));
    assert_eq!(session.selection().unwrap(), None);

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

fn shown_page(session: &ReaderSession, number: u32) -> ReaderPage {
    let found = |e: &ReaderEvent| match e {
        ReaderEvent::Page { page } if page.page == number => Some(page.clone()),
        _ => None,
    };
    wait(session, |e| found(e).is_some()).iter().rev().find_map(found).unwrap()
}

fn selected(session: &ReaderSession, what: impl Fn(&ReaderSelection) -> bool) -> ReaderSelection {
    let found = |e: &ReaderEvent| match e {
        ReaderEvent::Selection { selection: Some(s) } if what(s) => Some(s.clone()),
        _ => None,
    };
    wait(session, |e| found(e).is_some()).iter().rev().find_map(found).unwrap()
}

#[test]
fn a_page_turn_under_way_survives_lifting_and_goes_back_on_cancel() {
    let shelf = Shelf::new(&["selection.epub"]);
    let session = shelf.open("selection.epub");
    let (_, page0) = laid_out(&session);
    assert!(present(&session, &page0));
    wait_annotations_ready(&session);
    let (_, _, first) = find_word(&session);

    // Cancelled before the next page shows: the same page and passage.
    assert!(session.begin_handle_drag(SelectionHandle::End).unwrap());
    assert!(session.continue_selection_page(true).unwrap());
    assert!(session.cancel_selection_drag().unwrap());
    let back = selected(&session, |s| s.can_save);
    assert_eq!((back.page, &back.text), (page0.page, &first.text));
    assert_eq!(session.state.lock_unpoisoned().target.0, page0.page as usize);

    // Already where Show start or Show end leads: the selection is sent
    // again, which brings its menu back.
    for action in [SelectionAdjust::ShowStart, SelectionAdjust::ShowEnd] {
        assert!(session.adjust_selection(action).unwrap());
        assert_eq!(selected(&session, |_| true).text, first.text);
    }

    // Lifted before the next page shows: the passage goes on there.
    assert!(session.begin_handle_drag(SelectionHandle::End).unwrap());
    assert!(session.continue_selection_page(true).unwrap());
    assert!(session.end_handle_drag().unwrap());
    let page1 = shown_page(&session, page0.page + 1);
    assert!(present(&session, &page1));
    let passage = selected(&session, |s| s.end_page >= page1.page && s.can_save && s.text.len() > first.text.len());
    assert_eq!(passage.start_position, first.start_position);
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn several_words_counts_characters_where_scripts_have_no_spaces() {
    for (text, several) in [
        ("word", false),
        ("don't", false),
        ("two words", true),
        ("漢", false),
        ("漢。", false),
        ("漢字", true),
        ("かな", true),
        ("ไทย", true),
        ("한국어", false),
    ] {
        assert_eq!(several_words(text), several, "{text}");
    }
}
