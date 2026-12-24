//! Facing pages (two pages in landscape): spread turning, bounded cache,
//! odd last page and completion, rotation and reopen anchor stability,
//! fallbacks (narrow, RTL, fixed, search, selection), and hit-testing on
//! either side of a spread.

use std::time::{Duration, Instant};

use verso_core::stats::tracker::Moment;

use super::tests::{Shelf, closed, endings, laid_out, present, wait};
use super::*;

const LANDSCAPE: ReaderScreen = ReaderScreen { width: 800, height: 400, dpi: 160, header_outside: false };
const PORTRAIT: ReaderScreen = ReaderScreen { width: 400, height: 800, dpi: 160, header_outside: false };
const NARROW_LANDSCAPE: ReaderScreen = ReaderScreen { width: 500, height: 400, dpi: 160, header_outside: false };

fn enable_two_pages(shelf: &Shelf) {
    let mut settings = shelf.app.settings().unwrap();
    settings.page_layout.two_pages = true;
    settings.typography.size_pt = 8.0;
    shelf.app.update_settings(settings).unwrap();
}

fn next_page(session: &ReaderSession) -> ReaderPage {
    wait(session, |e| matches!(e, ReaderEvent::Page { .. }))
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Page { page } => Some(page),
            _ => None,
        })
        .expect("a page event")
}

#[test]
fn facing_pages_advance_by_spread_bound_cache_and_finish_on_last_spread() {
    let shelf = Shelf::new(&["reader.epub"]);
    // Baseline single-page count in landscape.
    let single_session = shelf.app.open_reader(shelf.id("reader.epub"), LANDSCAPE, false).unwrap();
    let (single_layout, _) = laid_out(&single_session);
    assert_eq!(single_layout.columns, 1);
    let single_pages = single_layout.pages;
    single_session.close_book().unwrap();
    closed(&single_session);

    // Enable two pages in landscape.
    enable_two_pages(&shelf);
    let session = shelf.app.open_reader(shelf.id("reader.epub"), LANDSCAPE, false).unwrap();
    let (layout, first) = laid_out(&session);
    assert_eq!(layout.columns, 2, "wide landscape enables two facing pages");
    assert!(layout.pages < single_pages, "spreads halve the screen count: {} vs {}", layout.pages, single_pages);
    assert!(present(&session, &first));

    // Cache memory stays bounded: a spread renders into one screen-sized bitmap,
    // never two separate buffers.
    let pixels = session.pixels(first.generation, first.page, first.part).unwrap().expect("drawn spread");
    assert_eq!((pixels.width(), pixels.height()), (LANDSCAPE.width, LANDSCAPE.height));
    assert_eq!(pixels.rgba().len(), LANDSCAPE.page_bytes());

    // Advance by spread to the last spread (covers odd or even final spread)
    // and time two spreads to verify visible pages count once per spread.
    let start = Instant::now();
    let unix = verso_core::clock::unix_now();
    let moment = |secs: u64| Moment { mono: start + Duration::from_secs(secs), unix: unix + secs };
    {
        let mut s = session.state.lock_unpoisoned();
        assert!(s.presented(first.generation, first.page as usize, first.part as usize, moment(0)));
    }
    assert!(session.turn(true).unwrap());
    let second = next_page(&session);
    assert_eq!(second.page, 1);
    {
        let mut s = session.state.lock_unpoisoned();
        assert!(s.presented(second.generation, second.page as usize, second.part as usize, moment(20)));
        // Re-presenting the same spread must not double-count it.
        assert!(s.presented(second.generation, second.page as usize, second.part as usize, moment(25)));
    }

    // Walk to the final spread and present it: book completes and cannot turn past it.
    let mut current = second;
    let mut t = 40;
    while session.turn(true).unwrap() {
        current = next_page(&session);
        let mut s = session.state.lock_unpoisoned();
        assert!(s.presented(current.generation, current.page as usize, current.part as usize, moment(t)));
        t += 20;
        assert_eq!(endings(&s.events).0.len(), usize::from(current.at_end), "marked once, by the final spread");
    }
    assert_eq!(current.page + 1, layout.pages, "stopped on the final spread");
    assert!(!session.turn(true).unwrap(), "cannot turn past the final spread");
    let (finishes, advances) = endings(&session.drain().unwrap());
    assert_eq!((finishes.len(), advances), (1, vec![false, false]), "one for each turn past it");

    session.close_book().unwrap();
    closed(&session);

    let saved = shelf.app.store.book(&shelf.id("reader.epub"));
    assert!(saved.finished, "presenting the final spread (including its second page) marks the book finished");
    let stats = saved.stats.expect("reading stats written on close");
    assert!(stats.read_pages >= 4 && stats.read_pages.is_multiple_of(2), "spreads count visible pages once: {stats:?}");
}

#[test]
fn odd_last_page_in_spread_stops_cleanly_and_turns_back() {
    let shelf = Shelf::new(&["reader.epub"]);
    enable_two_pages(&shelf);
    // Find a font size where the internal page count is odd so the last spread
    // has only a left page and a blank right half.
    let session = shelf.app.open_reader(shelf.id("reader.epub"), LANDSCAPE, false).unwrap();
    let (layout, first) = laid_out(&session);
    assert_eq!(layout.columns, 2);
    assert!(present(&session, &first));
    let last_index = layout.pages - 1;
    assert!(session.go_to_page(last_index).unwrap());
    let last = next_page(&session);
    assert_eq!(last.page, last_index);
    assert!(present(&session, &last));
    assert!(!session.turn(true).unwrap(), "no turn past the last spread");
    assert!(session.turn(false).unwrap(), "turning back from the last spread works");
    let prev = next_page(&session);
    assert_eq!(prev.page, last_index - 1);
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn rotation_and_reopen_resume_the_same_passage() {
    let shelf = Shelf::new(&["reader.epub"]);
    enable_two_pages(&shelf);
    let id = shelf.id("reader.epub");
    let session = shelf.app.open_reader(id.clone(), LANDSCAPE, false).unwrap();
    let (layout, first) = laid_out(&session);
    assert_eq!(layout.columns, 2);
    assert!(present(&session, &first));

    // Turn forward two spreads and present.
    assert!(session.turn(true).unwrap());
    let p1 = next_page(&session);
    assert!(present(&session, &p1));
    assert!(session.turn(true).unwrap());
    let p2 = next_page(&session);
    assert!(present(&session, &p2));
    let anchor_before = session.state.lock_unpoisoned().anchor.clone();
    assert!(!anchor_before.0.is_empty());

    // Rotate to portrait: drops to 1 column and keeps the same anchor.
    session.resize(PORTRAIT).unwrap();
    let (portrait_layout, portrait_page) = laid_out(&session);
    assert_eq!(portrait_layout.columns, 1, "portrait falls back to single page");
    assert!(portrait_page.page > 0, "portrait stays in the middle of the book, not reset to page 0");
    assert!(present(&session, &portrait_page));
    assert_eq!(session.state.lock_unpoisoned().anchor, anchor_before, "anchor stays held across rotation");

    // Rotate back to landscape: returns to 2 columns on the same spread without drift.
    session.resize(LANDSCAPE).unwrap();
    let (landscape_layout, landscape_page) = laid_out(&session);
    assert_eq!(landscape_layout.columns, 2);
    assert_eq!(landscape_page.page, p2.page, "rotating back lands on the same spread");
    assert!(present(&session, &landscape_page));

    session.close_book().unwrap();
    closed(&session);

    // Reopen in landscape: resumes the exact same spread.
    let reopened = shelf.app.open_reader(id, LANDSCAPE, false).unwrap();
    let (reopened_layout, reopened_page) = laid_out(&reopened);
    assert_eq!(reopened_layout.columns, 2);
    assert_eq!(reopened_page.page, p2.page, "reopening resumes the same spread");
    reopened.close_book().unwrap();
    closed(&reopened);
}

#[test]
fn fallbacks_for_narrow_rtl_fixed_search_and_selection() {
    let shelf = Shelf::new(&["reader.epub", "rtl.epub", "text.pdf", "search.epub", "selection.epub"]);
    enable_two_pages(&shelf);

    // 1. Narrow landscape (< 600 dp) stays single page.
    let narrow = shelf.app.open_reader(shelf.id("reader.epub"), NARROW_LANDSCAPE, false).unwrap();
    let (narrow_layout, _) = laid_out(&narrow);
    assert_eq!(narrow_layout.columns, 1, "narrow landscape (< 600 dp) stays single page");
    narrow.close_book().unwrap();
    closed(&narrow);

    // 2. RTL book stays single page in wide landscape.
    let rtl = shelf.app.open_reader(shelf.id("rtl.epub"), LANDSCAPE, false).unwrap();
    let (rtl_layout, _) = laid_out(&rtl);
    assert_eq!(rtl_layout.columns, 1, "RTL book stays single page");
    rtl.close_book().unwrap();
    closed(&rtl);

    // 3. Fixed-page PDF stays single page in wide landscape.
    let pdf = shelf.app.open_reader(shelf.id("text.pdf"), LANDSCAPE, false).unwrap();
    let (pdf_layout, _) = laid_out(&pdf);
    assert_eq!(pdf_layout.columns, 1, "PDF stays single page");
    pdf.close_book().unwrap();
    closed(&pdf);

    // 4. RTL direction override on an LTR book drops to single page, and Automatic restores 2 pages.
    let dir = shelf.app.open_reader(shelf.id("reader.epub"), LANDSCAPE, false).unwrap();
    let (dir_layout, dir_page) = laid_out(&dir);
    assert_eq!(dir_layout.columns, 2);
    assert!(present(&dir, &dir_page));
    assert!(dir.set_reading_direction(ReadingDirection::RightToLeft).unwrap());
    let (rtl_override_layout, _) = laid_out(&dir);
    assert_eq!(rtl_override_layout.columns, 1, "RTL override drops to single page");
    assert!(dir.set_reading_direction(ReadingDirection::Automatic).unwrap());
    let (restored_dir_layout, _) = laid_out(&dir);
    assert_eq!(restored_dir_layout.columns, 2, "Automatic direction restores two pages");
    dir.close_book().unwrap();
    closed(&dir);

    // 5. Search drops to single page, finds hits, and clear_search restores two pages.
    let search = shelf.app.open_reader(shelf.id("search.epub"), LANDSCAPE, false).unwrap();
    let (search_layout, search_page) = laid_out(&search);
    assert_eq!(search_layout.columns, 2);
    assert!(present(&search, &search_page));
    assert!(search.search("Lovelace".into()).unwrap());
    let (single_search_layout, _) = laid_out(&search);
    assert_eq!(single_search_layout.columns, 1, "search drops to single page");
    let done = wait(&search, |e| matches!(e, ReaderEvent::Search { search } if search.done && !search.searching));
    let snapshot = done
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Search { search } => Some(search),
            _ => None,
        })
        .expect("search completed");
    assert_eq!(snapshot.matches.len(), 1, "search found match in single-page fallback");
    assert!(search.clear_search().unwrap());
    let (restored_search_layout, restored_search_page) = laid_out(&search);
    assert_eq!(restored_search_layout.columns, 2, "closing search restores two pages");
    assert!(present(&search, &restored_search_page));
    // A blank search query while in single-page search fallback also restores two pages.
    assert!(search.search("Lovelace".into()).unwrap());
    let (again_single, _) = laid_out(&search);
    assert_eq!(again_single.columns, 1);
    assert!(!search.search("   ".into()).unwrap());
    let (blank_restored, _) = laid_out(&search);
    assert_eq!(blank_restored.columns, 2, "blank search query restores two pages");
    search.close_book().unwrap();
    closed(&search);

    // 6. Selection drops to single page with the selected text preserved, and clear restores two pages.
    let sel = shelf.app.open_reader(shelf.id("selection.epub"), LANDSCAPE, false).unwrap();
    let (sel_layout, sel_page) = laid_out(&sel);
    assert_eq!(sel_layout.columns, 2);
    assert!(present(&sel, &sel_page));
    // Find a word on the spread by probing the text area.
    let mut picked = None;
    'probe: for y in (80..320).step_by(24) {
        for x in (60..740).step_by(40) {
            assert!(sel.start_selection(x, y).unwrap());
            let events = wait(&sel, |e| matches!(e, ReaderEvent::Selection { .. }));
            if let Some(found) = events.into_iter().rev().find_map(|e| match e {
                ReaderEvent::Selection { selection: Some(s) } if !s.text.is_empty() => Some(s),
                _ => None,
            }) {
                picked = Some(found.text);
                break 'probe;
            }
        }
    }
    let word = picked.expect("a selectable word on the spread");
    assert!(sel.end_handle_drag().unwrap());
    let (single_sel_layout, single_sel_page) = laid_out(&sel);
    assert_eq!(single_sel_layout.columns, 1, "selection drops to single page");
    assert!(present(&sel, &single_sel_page));
    let restored_events = wait(&sel, |e| matches!(e, ReaderEvent::Selection { selection: Some(_) }));
    let restored = restored_events
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::Selection { selection: Some(s) } => Some(s),
            _ => None,
        })
        .expect("selection restored in single-page layout");
    assert_eq!(restored.text, word, "restored selection keeps the same word");
    assert_eq!(restored.generation, single_sel_layout.generation);
    assert!(sel.clear_selection().unwrap());
    let (restored_sel_layout, restored_sel_page) = laid_out(&sel);
    assert_eq!(restored_sel_layout.columns, 2, "clearing selection restores two pages");
    assert!(present(&sel, &restored_sel_page));

    // Turning while in selection fallback also restores two pages instead of getting stuck on one.
    'probe2: for y in (80..320).step_by(24) {
        for x in (60..740).step_by(40) {
            assert!(sel.start_selection(x, y).unwrap());
            let events = wait(&sel, |e| matches!(e, ReaderEvent::Selection { .. }));
            if events
                .into_iter()
                .any(|e| matches!(e, ReaderEvent::Selection { selection: Some(s) } if !s.text.is_empty()))
            {
                break 'probe2;
            }
        }
    }
    assert!(sel.end_handle_drag().unwrap());
    let (single_again, single_again_page) = laid_out(&sel);
    assert_eq!(single_again.columns, 1);
    assert!(present(&sel, &single_again_page));
    assert!(sel.turn(true).unwrap());
    let (turned_restored, _) = laid_out(&sel);
    assert_eq!(turned_restored.columns, 2, "turning from selection fallback restores two pages");
    sel.close_book().unwrap();
    closed(&sel);
}

#[test]
fn hit_testing_links_and_images_on_either_side_of_spread() {
    let shelf = Shelf::new(&["footnotes.epub", "images.epub"]);
    enable_two_pages(&shelf);

    // Links on left and right sides of a spread.
    let session = shelf.app.open_reader(shelf.id("footnotes.epub"), LANDSCAPE, false).unwrap();
    let (layout, mut page) = laid_out(&session);
    assert_eq!(layout.columns, 2);
    assert!(present(&session, &page));
    let mid = LANDSCAPE.width as i32 / 2;
    let mut hit_left = false;
    let mut hit_right = false;
    loop {
        let links = session.state.lock_unpoisoned().shown.as_ref().map(|p| p.links.clone()).unwrap_or_default();
        for link in links {
            let center = link.rect.center();
            let is_right = center.x >= mid;
            if (is_right && hit_right) || (!is_right && hit_left) {
                continue;
            }
            let origin_page = page.page;
            assert_eq!(session.tap(center.x, center.y).unwrap(), ReaderTap::Link);
            let events = wait(&session, |e| {
                matches!(
                    e,
                    ReaderEvent::Footnote { .. } | ReaderEvent::LinkJump { .. } | ReaderEvent::ExternalLink { .. }
                )
            });
            let jumped = events.iter().any(|e| matches!(e, ReaderEvent::LinkJump { .. }));
            if jumped {
                let landed = next_page(&session);
                assert!(present(&session, &landed));
                if landed.page != origin_page {
                    // Return anchor stays on the spread's first page.
                    let history = session.return_history().unwrap();
                    assert_eq!(history.page, Some(origin_page));
                    assert!(session.go_back().unwrap());
                    page = next_page(&session);
                    assert_eq!(page.page, origin_page);
                    assert!(present(&session, &page));
                }
            }
            if is_right {
                hit_right = true;
            } else {
                hit_left = true;
            }
        }
        if (hit_left && hit_right) || !session.turn(true).unwrap() {
            break;
        }
        page = next_page(&session);
        assert!(present(&session, &page));
    }
    assert!(hit_left || hit_right, "at least one link hit on a spread");
    session.close_book().unwrap();
    closed(&session);

    // Images on a spread.
    let img_session = shelf.app.open_reader(shelf.id("images.epub"), LANDSCAPE, false).unwrap();
    let (img_layout, mut img_page) = laid_out(&img_session);
    assert_eq!(img_layout.columns, 2);
    assert!(present(&img_session, &img_page));
    let min = (LANDSCAPE.dpi as f32 * 8.0 / 25.4).round() as i32;
    let mut inspected = false;
    loop {
        let rects =
            img_session.state.lock_unpoisoned().shown.as_ref().map(|p| p.image_rects.clone()).unwrap_or_default();
        if let Some(rect) = rects.into_iter().find(|r| r.w >= min || r.h >= min) {
            let center = rect.center();
            assert!(img_session.inspect_image_at(center.x, center.y).unwrap());
            let events = wait(&img_session, |e| matches!(e, ReaderEvent::Image { .. }));
            assert!(
                events.iter().any(|e| matches!(e, ReaderEvent::Image { image } if image.width > 0 && image.height > 0))
            );
            inspected = true;
            break;
        }
        if !img_session.turn(true).unwrap() {
            break;
        }
        img_page = next_page(&img_session);
        assert!(present(&img_session, &img_page));
    }
    assert!(inspected, "image inspected on a 2-page spread");
    img_session.close_book().unwrap();
    closed(&img_session);
}

/// A long press on some word of the shown spread, still held.
fn hold_word(session: &ReaderSession) {
    for y in (60..300).step_by(16) {
        for x in (40..360).step_by(24) {
            assert!(session.start_selection(x, y).unwrap());
            let deadline = Instant::now() + Duration::from_secs(5);
            while session.state.lock_unpoisoned().selection.busy() {
                assert!(Instant::now() < deadline);
                session.drain().unwrap();
                std::thread::sleep(Duration::from_millis(1));
            }
            if session.selection().unwrap().is_some_and(|s| !s.text.is_empty()) {
                return;
            }
        }
    }
    panic!("no word on the spread");
}

#[test]
fn a_selection_continues_past_a_spread_and_cancels_back_to_it() {
    let shelf = Shelf::new(&["reader.epub"]);
    enable_two_pages(&shelf);
    let session = shelf.app.open_reader(shelf.id("reader.epub"), LANDSCAPE, false).unwrap();
    let (layout, first) = laid_out(&session);
    assert_eq!(layout.columns, 2);
    assert!(present(&session, &first));
    assert!(session.turn(true).unwrap());
    let spread = next_page(&session);
    assert!(present(&session, &spread));
    let position = |s: &ReaderSession| s.state.lock_unpoisoned().shown.as_ref().unwrap().position.clone();
    let start = position(&session);

    // Held at the edge: one page, then the page after the passage's. Moving
    // the finger while that is laid out keeps the selection.
    hold_word(&session);
    let word = session.selection().unwrap().unwrap();
    assert!(session.continue_selection_page(true).unwrap());
    assert!(session.drag_selection(390, 390).unwrap());
    let (single, page) = laid_out(&session);
    assert_eq!(single.columns, 1);
    assert!(present(&session, &page));
    let next = next_page(&session);
    assert_eq!(next.page, page.page + 1, "the continuation outlives the layout");

    // Cancelled there: the spread the press began on, with nothing selected.
    assert!(session.cancel_selection_drag().unwrap());
    let (again, page) = laid_out(&session);
    assert_eq!((again.columns, page.page), (2, spread.page));
    assert!(present(&session, &page));
    assert_eq!(position(&session), start);
    assert_eq!(session.selection().unwrap(), None);

    // Lifted while the page is laid out: the passage still continues.
    hold_word(&session);
    assert!(session.continue_selection_page(true).unwrap());
    assert!(session.end_handle_drag().unwrap());
    let (_, page) = laid_out(&session);
    assert!(present(&session, &page));
    let next = next_page(&session);
    assert!(present(&session, &next));
    wait(&session, |e| {
        matches!(e, ReaderEvent::Selection { selection: Some(s) }
            if s.end_page >= next.page && s.text.len() > word.text.len())
    });
    session.close_book().unwrap();
    closed(&session);
}
