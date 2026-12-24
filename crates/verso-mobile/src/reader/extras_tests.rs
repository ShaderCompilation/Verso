//! The reader session's search, links, footnotes, back navigation and image
//! inspection, over the real engine and the EPUB fixtures.

use std::time::Duration;

use verso_core::geom::Rect;

use super::tests::{Shelf, closed, flushed, laid_out, present, wait};
use super::*;

fn current_page(session: &ReaderSession) -> ReaderPage {
    let events = wait(session, |event| matches!(event, ReaderEvent::Page { .. }));
    events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Page { page } => Some(page),
            _ => None,
        })
        .expect("a page event")
}

fn turn_to_page_with_image(session: &ReaderSession) -> (ReaderPage, Rect) {
    let (_, mut page) = laid_out(session);
    assert!(present(session, &page));
    let dpi = session.state.lock_unpoisoned().screen.dpi;
    let min = (dpi as f32 * 8.0 / 25.4).round() as i32;
    loop {
        let rects =
            session.state.lock_unpoisoned().shown.as_ref().map(|page| page.image_rects.clone()).unwrap_or_default();
        if let Some(rect) =
            rects.into_iter().filter(|r| r.w >= min || r.h >= min).max_by_key(|r| i64::from(r.w) * i64::from(r.h))
        {
            return (page, rect);
        }
        assert!(session.turn(true).unwrap(), "no image in the book");
        page = current_page(session);
        assert!(present(session, &page));
    }
}

#[test]
fn search_batches_arrive_and_replace_cancels_stale_results() {
    let shelf = Shelf::new(&["search.epub"]);
    let session = shelf.open("search.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));

    // A new query while the first is running replaces it; batches of the old
    // search or layout never reach the caller as matches.
    assert!(session.search("Ada".into()).unwrap());
    assert!(session.search("Lovelace".into()).unwrap());
    let events = wait(&session, |event| match event {
        ReaderEvent::Search { search } => search.done && !search.searching,
        _ => false,
    });
    let searches: Vec<SearchSnapshot> = events
        .iter()
        .filter_map(|event| match event {
            ReaderEvent::Search { search } => Some(search.clone()),
            _ => None,
        })
        .collect();
    let first_id = searches.first().map(|s| s.id).unwrap_or(0);
    let current = searches.last().expect("a search snapshot");
    assert!(current.id > first_id, "a new search gets a fresh id");
    assert_eq!(current.query, "Lovelace");
    assert!(!current.searching && current.done && !current.limited);
    assert_eq!(current.matches.len(), 1, "{current:?}");
    let hit = &current.matches[0];
    assert!(hit.matched.to_lowercase().contains("lace"), "{hit:?}");
    assert!(hit.start_position != hit.end_position, "the match has a range");
    assert_eq!(hit.chapter, "The harbour");
    for stale in searches.iter().filter(|s| s.id < current.id) {
        assert!(stale.matches.is_empty(), "stale search's batch was dropped: {stale:?}");
    }
    assert!(!session.go_to_search_hit(0, 0).unwrap(), "another search's id is refused");
    assert!(!session.go_to_search_hit(current.id, 99).unwrap());
    assert!(session.go_to_search_hit(current.id, 0).unwrap());
    assert!(session.can_go_back().unwrap());
    let jumped = current_page(&session);
    assert_eq!(jumped.page, hit.page, "the hit opens on its page");
    assert!(session.go_back().unwrap());
    assert!(!session.can_go_back().unwrap());
    let returned = current_page(&session);
    assert_eq!(returned.page, page.page);

    // Clearing stops the search and emits an empty snapshot with a newer id;
    // late worker replies are dropped.
    assert!(session.search("Ada".into()).unwrap());
    assert!(session.clear_search().unwrap());
    let cleared = session
        .drain()
        .unwrap()
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Search { search } => Some(search),
            _ => None,
        })
        .expect("a cleared snapshot");
    assert!(cleared.id > current.id && cleared.query.is_empty() && cleared.matches.is_empty() && cleared.done);
    std::thread::sleep(Duration::from_millis(120));
    for event in session.drain().unwrap() {
        if let ReaderEvent::Search { search } = event {
            assert!(
                search.id == cleared.id && search.matches.is_empty(),
                "a late batch reached the cleared search: {search:?}"
            );
        }
    }
    // A blank query clears too.
    assert!(session.search("Ada".into()).unwrap());
    assert!(!session.search("   ".into()).unwrap());
    assert!(
        session
            .drain()
            .unwrap()
            .iter()
            .any(|event| matches!(event, ReaderEvent::Search { search } if search.query.is_empty()))
    );

    // A full search accumulates every batch into its final snapshot.
    assert!(session.search("Ada".into()).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Search { search } if search.query == "Ada" && search.done && !search.searching),
    );
    let done = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Search { search } if search.query == "Ada" && search.done && !search.searching => Some(search),
            _ => None,
        })
        .expect("the finished search");
    assert!(done.matches.len() >= 100, "every paragraph matched: {}", done.matches.len());
    assert!(done.matches.iter().all(|hit| !hit.chapter.is_empty()), "hits know their chapter");
    assert!(done.matches.iter().any(|hit| hit.chapter == "The return"));
    assert!(done.matches.iter().any(|hit| hit.page > 0));
}

#[test]
fn an_opened_search_hit_marks_its_text_on_the_page() {
    let shelf = Shelf::new(&["search.epub"]);
    let session = shelf.open("search.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));

    assert!(session.search("Lovelace".into()).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Search { search } if search.query == "Lovelace" && search.done && !search.searching),
    );
    let snapshot = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Search { search } if search.query == "Lovelace" && search.done && !search.searching => {
                Some(search)
            }
            _ => None,
        })
        .expect("a finished search");
    let hit = snapshot.matches.first().cloned().expect("a match");

    assert!(session.go_to_search_hit(snapshot.id, 0).unwrap());
    let mut events = wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page == hit.page));
    let shown = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Page { page } if page.page == hit.page => Some(page.clone()),
            _ => None,
        })
        .expect("the hit's page");
    assert!(present(&session, &shown));
    if !events.iter().any(|event| matches!(event, ReaderEvent::SearchHit { .. })) {
        events.extend(wait(&session, |event| matches!(event, ReaderEvent::SearchHit { .. })));
    }
    let mark = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::SearchHit { hit } => Some(hit),
            _ => None,
        })
        .expect("the hit mark");
    assert_eq!((mark.search_id, mark.index), (snapshot.id, 0));
    assert_eq!((mark.generation, mark.page, mark.part), (shown.generation, shown.page, shown.part));
    assert!(!mark.rects.is_empty(), "the match has rectangles on its page");
    assert!(mark.rects.iter().all(|r| r.width > 0 && r.height > 0 && r.x >= 0 && r.y >= 0), "{:?}", mark.rects);
}

#[test]
fn a_search_trip_keeps_one_origin_and_returns_to_it() {
    let shelf = Shelf::new(&["search.epub"]);
    let session = shelf.open("search.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));

    assert!(session.search("Ada".into()).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Search { search } if search.query == "Ada" && search.done && !search.searching),
    );
    let snapshot = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Search { search } if search.query == "Ada" && search.done && !search.searching => Some(search),
            _ => None,
        })
        .expect("a finished search");
    let first = snapshot.matches.first().cloned().expect("a match");
    let later_index = snapshot.matches.iter().position(|hit| hit.page != first.page).expect("a hit on a later page");

    // Opening the first hit remembers the page the search left, once.
    assert!(session.go_to_search_hit(snapshot.id, 0).unwrap());
    let opened = current_page(&session);
    assert_eq!(opened.page, first.page);
    assert!(present(&session, &opened));
    assert_eq!(session.return_history().unwrap().places, 1, "the search left one place");

    // Later hits of the same search add no place.
    assert!(session.go_to_search_hit(snapshot.id, later_index as u32).unwrap());
    let moved = current_page(&session);
    assert_eq!(moved.page, snapshot.matches[later_index].page);
    assert!(present(&session, &moved));
    assert_eq!(session.return_history().unwrap().places, 1, "repeated hits count once");

    // Closing the search ends the trip; Return goes back to where it started.
    assert!(session.clear_search().unwrap());
    assert_eq!(session.return_history().unwrap().places, 1, "the origin stays after the trip");
    assert!(session.go_back().unwrap());
    let returned = current_page(&session);
    assert_eq!(returned.page, page.page, "Return goes back to where the search started");
    assert!(!session.can_go_back().unwrap());
}

#[test]
fn a_relayout_drops_the_search_and_its_open_hit_mark() {
    let shelf = Shelf::new(&["search.epub"]);
    let session = shelf.open("search.epub");
    let (layout, page) = laid_out(&session);
    assert!(present(&session, &page));

    assert!(session.search("Ada".into()).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Search { search } if search.query == "Ada" && search.done && !search.searching),
    );
    let snapshot = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Search { search } if search.query == "Ada" && search.done && !search.searching => Some(search),
            _ => None,
        })
        .expect("a finished search");
    // A hit away from the page the search started on, so its place stays
    // through the relayout.
    let later_index = snapshot.matches.iter().position(|hit| hit.page != page.page).expect("a hit on a later page");
    let hit = snapshot.matches[later_index].clone();

    // The hit is open and marked on its page.
    assert!(session.go_to_search_hit(snapshot.id, later_index as u32).unwrap());
    let mut events = wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page == hit.page));
    let opened = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Page { page } if page.page == hit.page => Some(page.clone()),
            _ => None,
        })
        .expect("the hit's page");
    assert!(present(&session, &opened));
    if !events.iter().any(|event| matches!(event, ReaderEvent::SearchHit { .. })) {
        events.extend(wait(&session, |event| matches!(event, ReaderEvent::SearchHit { .. })));
    }
    assert!(
        events.iter().any(
            |event| matches!(event, ReaderEvent::SearchHit { hit } if hit.search_id == snapshot.id && hit.index as usize == later_index)
        ),
        "the opened hit is marked: {events:?}"
    );
    assert_eq!(session.return_history().unwrap().places, 1);

    // The relayout ends the search with a cleared snapshot and drops the mark.
    session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
    let cleared_events = session.drain().unwrap();
    let cleared = cleared_events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Search { search } => Some(search.clone()),
            _ => None,
        })
        .expect("a cleared snapshot");
    assert!(cleared.query.is_empty() && cleared.matches.is_empty() && cleared.done);
    assert!(cleared.id > snapshot.id, "clearing advances the search id");
    let (wide, first) = laid_out(&session);
    assert!(wide.generation > layout.generation);
    let after = session.drain().unwrap();
    assert!(
        !cleared_events.iter().chain(after.iter()).any(|event| matches!(event, ReaderEvent::SearchHit { .. })),
        "no mark survives the relayout"
    );
    assert_eq!(session.return_history().unwrap().places, 1, "the origin survives the relayout");
    assert!(present(&session, &first));
    assert!(session.go_back().unwrap());
    let returned = current_page(&session);
    assert_eq!(returned.page, page.page, "Return goes back to where the search started");
    assert!(!session.can_go_back().unwrap());
}

#[test]
fn a_footnote_link_returns_its_text() {
    let shelf = Shelf::new(&["footnotes.epub"]);
    let session = shelf.open("footnotes.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    let links = session.state.lock_unpoisoned().shown.as_ref().unwrap().links.clone();
    assert!(!links.is_empty());
    // The first marker (the bracket "1" to notes.xhtml) follows the contents link.
    let footnote_rect = links.iter().filter(|l| l.id == 1).map(|l| l.rect).next().unwrap_or(links[1].rect);
    assert!(session.tap_link(footnote_rect.center().x, footnote_rect.center().y).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::Footnote { .. }));
    let footnote = events
        .into_iter()
        .find_map(|event| match event {
            ReaderEvent::Footnote { footnote } => Some(footnote),
            _ => None,
        })
        .expect("the footnote event");
    assert_eq!(footnote.label, "1");
    let text = footnote.paragraphs.join(" ");
    assert!(text.contains("First note"), "{footnote:?}");
    assert!(!footnote.target_position.is_empty());
    assert!(!session.can_go_back().unwrap(), "a footnote popup adds no place to return to");
    // "Open in book" jumps to the note, and the way back leads to the passage it left.
    session.jump_to_position(footnote.target_position, ReaderJump::Reference).unwrap();
    let arrived = current_page(&session);
    assert!(present(&session, &arrived));
    assert!(session.can_go_back().unwrap(), "opening the note keeps the way back");
    assert!(session.go_back().unwrap());
    let returned = current_page(&session);
    assert!(present(&session, &returned));
    assert_eq!(returned.page, page.page, "Return goes back to the passage the note was opened from");
    assert!(!session.can_go_back().unwrap(), "returning took the only place");
    // Tapping away from any link is not a link tap.
    assert!(!session.tap_link(1, 1).unwrap());
}

#[test]
fn a_link_jump_and_back_return_to_the_page_it_left() {
    let shelf = Shelf::new(&["footnotes.epub"]);
    let session = shelf.open("footnotes.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    assert!(!session.can_go_back().unwrap());
    assert!(!session.go_back().unwrap(), "nothing to go back to");
    let links = session.state.lock_unpoisoned().shown.as_ref().unwrap().links.clone();
    // The first link is "Chapter Two", a cross-reference to the chapter heading.
    let target = links.iter().min_by_key(|l| l.id).map(|l| l.rect).expect("a link");
    assert!(session.tap_link(target.center().x, target.center().y).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::LinkJump { .. }));
    assert!(events.iter().any(|event| matches!(event, ReaderEvent::LinkJump { .. })), "{events:?}");
    assert!(session.can_go_back().unwrap());
    let arrived = current_page(&session);
    assert_ne!(arrived.page, page.page, "the link jumped to another page");
    assert!(session.go_back().unwrap());
    assert!(!session.can_go_back().unwrap());
    let returned = current_page(&session);
    assert_eq!(returned.page, page.page, "Back returns to the page it left");
}

#[test]
fn return_history_survives_recreation_and_relayout_and_ends_with_the_book() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (layout, mut page) = laid_out(&session);
    assert!(present(&session, &page));
    for _ in 0..3 {
        assert!(session.turn(true).unwrap());
        page = current_page(&session);
        assert!(present(&session, &page));
    }
    let left = session.state.lock_unpoisoned().shown.as_ref().map(|p| (p.position.clone(), p.offset)).unwrap();
    assert!(session.go_to_progress(8_000).unwrap());
    let far = current_page(&session);
    assert!(present(&session, &far));
    assert_eq!(
        session.return_history().unwrap(),
        ReturnHistory { places: 1, page: Some(page.page), label: Some((page.page + 1).to_string()), turns: 0 }
    );

    // The activity is recreated: the live session keeps its history.
    assert!(flushed(&session));
    session.foreground(false).unwrap();
    assert!(session.can_go_back().unwrap());

    // A relayout renumbers the pages; the place is a text position.
    session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
    let (wide, first) = laid_out(&session);
    assert!(wide.generation > layout.generation);
    assert!(present(&session, &first));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let found = loop {
        let history = session.return_history().unwrap();
        if history.page.is_some() {
            break history;
        }
        assert!(std::time::Instant::now() < deadline, "the place's page was never found: {history:?}");
        session.drain().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert!(session.go_back().unwrap());
    let back = current_page(&session);
    let label = Some((back.page + 1).to_string());
    assert_eq!(found, ReturnHistory { places: 1, page: Some(back.page), label, turns: 0 }, "named in the new layout");
    assert!(present(&session, &back));
    assert!(!session.can_go_back().unwrap(), "returning took the only place");
    // The page the old anchor lands on in this layout; a jump to the page
    // already shown leaves no place either.
    session.go_to_position(left.0.0.clone()).unwrap();
    assert_eq!(current_page(&session).page, back.page);
    assert!(!session.can_go_back().unwrap());

    // Leaving the book ends the history: the reopened book has none.
    assert!(session.go_to_page(0).unwrap());
    assert!(session.can_go_back().unwrap());
    session.close_book().unwrap();
    closed(&session);
    let again = shelf.open("reader.epub");
    let (_, opened) = laid_out(&again);
    assert!(present(&again, &opened));
    assert!(!again.can_go_back().unwrap());
}

#[test]
fn a_jump_that_fails_leaves_no_way_back() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    session.jump_to_position("/no-such-element[999]".into(), ReaderJump::Reference).unwrap();
    wait(&session, |event| matches!(event, ReaderEvent::Failed { .. }));
    assert!(!session.can_go_back().unwrap());
}

#[test]
fn clearing_return_history_and_closing_search_settles_origin() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    assert!(session.go_to_page(3).unwrap());
    let far = current_page(&session);
    assert!(present(&session, &far));
    assert_eq!(session.return_history().unwrap().places, 1);

    assert!(session.clear_return_history().unwrap());
    assert_eq!(session.return_history().unwrap().places, 0);
    assert!(!session.can_go_back().unwrap());
    assert!(!session.clear_return_history().unwrap(), "nothing left to clear");

    // A search trip keeps its origin even when a hit sits on it; closing settles it.
    assert!(session.go_to_page(0).unwrap());
    let origin = current_page(&session);
    assert!(present(&session, &origin));
    assert!(session.clear_return_history().unwrap());
    let search_id = {
        let mut s = session.state.lock_unpoisoned();
        assert!(s.search("chapter".into()));
        s.remember(super::history::Leave::Search(1));
        1
    };
    let _ = search_id;
    session.clear_search().unwrap();
    assert!(!session.can_go_back().unwrap(), "closing search on the origin page drops its place");
}

#[test]
fn quick_turns_that_skip_a_page_still_count_as_turns() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    assert!(session.go_to_page(2).unwrap());
    let sought = current_page(&session);
    assert!(present(&session, &sought));
    // Two turns, and only the second page reaches the screen.
    assert!(session.turn(true).unwrap());
    current_page(&session);
    assert!(session.turn(true).unwrap());
    let skipped = current_page(&session);
    assert!(present(&session, &skipped));
    assert_eq!(session.return_history().unwrap().turns, 1);
    assert!(session.go_to_page(0).unwrap());
    assert_eq!(session.return_history().unwrap().places, 2, "the turn ended the seek group");
}

#[test]
fn inspecting_a_page_image_returns_valid_rgba_pixels() {
    let shelf = Shelf::new(&["images.epub"]);
    let session = shelf.open("images.epub");
    let (_page, rect) = turn_to_page_with_image(&session);
    assert!(session.inspect_image_at(rect.center().x, rect.center().y).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::Image { .. } | ReaderEvent::ImageFailed { .. }));
    let image = events
        .into_iter()
        .find_map(|event| match event {
            ReaderEvent::Image { image } => Some(image),
            ReaderEvent::ImageFailed { detail } => panic!("image failed: {detail}"),
            _ => None,
        })
        .expect("an image event");
    assert!(image.width > 0 && image.height > 0);
    assert_eq!(image.rgba.len(), (image.width * image.height * 4) as usize);
    assert!(image.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255), "opaque RGBA");
    assert!(!session.can_go_back().unwrap(), "opening a picture adds no place to return to");
    assert!(!session.inspect_image_at(1, 1).unwrap(), "no image at the page corner");
}

#[test]
fn search_clear_search_in_same_generation_drops_stale_batches() {
    let shelf = Shelf::new(&["search.epub"]);
    let session = shelf.open("search.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));

    // Start a search with many hits, clear it immediately, then start a
    // different search in the same generation. Core `Search::next_id` must
    // keep advancing across `clear_search` so late batches from "Ada" never
    // collide with "Lovelace".
    assert!(session.search("Ada".into()).unwrap());
    assert!(session.clear_search().unwrap());
    assert!(session.search("Lovelace".into()).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Search { search } if search.query == "Lovelace" && search.done && !search.searching),
    );
    let final_snap = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Search { search } if search.query == "Lovelace" && search.done && !search.searching => {
                Some(search)
            }
            _ => None,
        })
        .expect("finished Lovelace search");
    assert_eq!(final_snap.matches.len(), 1, "no stale Ada hits leaked into Lovelace: {final_snap:?}");
    assert!(final_snap.matches[0].matched.to_lowercase().contains("lace"));
}

#[test]
fn a_tap_decides_a_link_or_the_page_without_waiting_for_the_thread() {
    let shelf = Shelf::new(&["footnotes.epub"]);
    let session = shelf.open("footnotes.epub");
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    let links = session.state.lock_unpoisoned().shown.as_ref().unwrap().links.clone();
    let footnote_rect = links.iter().filter(|l| l.id == 1).map(|l| l.rect).next().unwrap_or(links[1].rect);
    assert_eq!(session.tap(footnote_rect.center().x, footnote_rect.center().y).unwrap(), ReaderTap::Link);
    assert_eq!(session.tap(1, 1).unwrap(), ReaderTap::None);
}

#[test]
fn only_web_and_mail_links_can_leave_the_book() {
    use super::links::openable_url;
    assert_eq!(openable_url("https://example.com/a?b=c"), Some("https://example.com/a?b=c"));
    assert_eq!(openable_url("  HTTP://example.com  "), Some("HTTP://example.com"));
    assert_eq!(openable_url("mailto:reader@example.com"), Some("mailto:reader@example.com"));
    for refused in [
        "",
        "tel:+15551234",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "content://books/1",
        "httpx://example.com",
        "http:example.com",
        "https://",
        "mailto:",
        "mailto:a b@example.com",
        "https://example.com/a b",
        "https://example.com/\nnext",
        "https://example.com/\u{202E}gpj.exe",
        "https://example.com/\u{2066}x\u{2069}",
        "https://exa\u{200B}mple.com",
        "https://example.com/\u{FEFF}",
    ] {
        assert_eq!(openable_url(refused), None, "{refused:?} must not leave the book");
    }
    let long = format!("https://example.com/{}", "a".repeat(2048 - "https://example.com/".len()));
    assert_eq!(openable_url(&long), Some(long.as_str()), "2048 bytes is the longest allowed");
    assert_eq!(openable_url(&format!("{long}a")), None, "one byte over is refused");
}

#[test]
fn tapping_an_external_link_emits_external_link_event() {
    let shelf = Shelf::new(&["footnotes.epub"]);
    let session = shelf.open("footnotes.epub");
    let (_, mut page) = laid_out(&session);
    assert!(present(&session, &page));

    let ext_rect = loop {
        let links = session.state.lock_unpoisoned().shown.as_ref().unwrap().links.clone();
        if let Some(link) = links.into_iter().find(|l| l.external) {
            break link.rect;
        }
        assert!(session.turn(true).unwrap(), "footnotes.epub has an external link");
        page = current_page(&session);
        assert!(present(&session, &page));
    };
    assert!(session.tap_link(ext_rect.center().x, ext_rect.center().y).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::ExternalLink { .. }));
    let url = events
        .into_iter()
        .find_map(|event| match event {
            ReaderEvent::ExternalLink { url } => Some(url),
            _ => None,
        })
        .expect("an ExternalLink event");
    assert_eq!(url, "http://example.com/");
}
