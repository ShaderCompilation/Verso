//! Text previews over the real engine: unsaved typography laid out in part,
//! stale replies dropped, and the reader left exactly as it was.

use verso_core::document::thread::Command;

use super::tests::{SCREEN, Shelf, closed, flushed, laid_out, present, wait};
use super::*;
use crate::settings::TypographySettings;

/// The shelf's saved typography with its size moved by `delta`.
fn sized(shelf: &Shelf, delta: f32) -> TypographySettings {
    let mut typography = shelf.app.settings().unwrap().typography;
    typography.size_pt += delta;
    typography
}

#[test]
fn a_preview_draws_unsaved_typography_and_cancelling_leaves_the_reader_alone() {
    let shelf = Shelf::new(&["dictionary-words.epub"]);
    let session = shelf.open("dictionary-words.epub");
    let (layout, first) = laid_out(&session);
    assert!(present(&session, &first));
    assert!(flushed(&session));
    let saved = shelf.saved(&session).expect("the place is on disk");
    let anchor = session.state.lock_unpoisoned().anchor.clone();
    let history = session.return_history().unwrap();
    let pixels = session.pixels(first.generation, first.page, first.part).unwrap().expect("a drawn page");

    let id = session.preview_typography(sized(&shelf, 6.0)).unwrap().expect("the book lays out in part");
    let events = wait(&session, |event| matches!(event, ReaderEvent::Preview { request_id, .. } if *request_id == id));
    let preview = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Preview { request_id, pixels } if *request_id == id => Some(pixels.clone()),
            _ => None,
        })
        .expect("the preview arrives");
    assert_eq!((preview.width, preview.height), (SCREEN.width, SCREEN.height));
    assert_ne!(preview.rgba, pixels.rgba(), "the bigger text draws differently");

    // Nothing of the preview moved the reader, cached its page or touched the
    // way back.
    {
        let state = session.state.lock_unpoisoned();
        assert_eq!(state.cache.generation, layout.generation, "the preview keeps the generation");
        assert_eq!(state.anchor, anchor);
        assert_eq!(state.target, (first.page as usize, first.part as usize));
        assert_eq!(state.announced, Some((first.generation, first.page as usize, first.part as usize)));
        assert!(state.cache.get(first.page as usize, first.part as usize).is_some(), "the real page stays cached");
    }
    assert_eq!(session.return_history().unwrap(), history);

    // Ending it without saving lays the applied settings out again, at the
    // same place and with the same page.
    session.end_preview().unwrap();
    let (back, page) = laid_out(&session);
    assert!(back.generation > layout.generation, "the preview is finished by a real layout");
    assert_eq!((page.page, page.part), (first.page, first.part));
    assert_eq!(session.state.lock_unpoisoned().anchor, anchor);
    assert!(present(&session, &page));
    assert!(flushed(&session));
    let after = shelf.saved(&session).expect("the place is on disk");
    assert_eq!(after.position, saved.position);
    assert_eq!(after.raw_progress(), saved.raw_progress());
    assert_eq!(session.return_history().unwrap(), history);
    let pixels_after = session.pixels(page.generation, page.page, page.part).unwrap().expect("a drawn page");
    assert_eq!(pixels_after.rgba(), pixels.rgba(), "the page is the one it had");
}

#[test]
fn previews_arrive_in_order_and_a_real_layout_drops_them() {
    let shelf = Shelf::new(&["dictionary-words.epub"]);
    let session = shelf.open("dictionary-words.epub");
    let (layout, first) = laid_out(&session);
    assert!(present(&session, &first));

    // A finished preview is shown though a newer request waits, so a steady
    // drag keeps updating; the newest comes last.
    let older = session.preview_typography(sized(&shelf, -3.0)).unwrap().expect("the book lays out in part");
    // A prefetch the first preview overtook runs after it, and must not end it
    // with a full layout.
    session.state.lock_unpoisoned().send(Command::Page {
        generation: layout.generation,
        number: 1,
        part: 0,
        dark: false,
        prefetch: true,
    });
    let newer = session.preview_typography(sized(&shelf, 3.0)).unwrap().expect("a newer request");
    assert!(newer > older);
    let events =
        wait(&session, |event| matches!(event, ReaderEvent::Preview { request_id, .. } if *request_id == newer));
    let shown: Vec<u64> = events
        .iter()
        .filter_map(|event| match event {
            ReaderEvent::Preview { request_id, .. } => Some(*request_id),
            _ => None,
        })
        .collect();
    assert_eq!(shown, [older, newer]);

    // A real layout drops a preview still in flight.
    let stale = session.preview_typography(sized(&shelf, 2.0)).unwrap().expect("a request");
    let mut settings = shelf.app.settings().unwrap();
    settings.typography.size_pt += 2.0;
    shelf.app.update_settings(settings).unwrap();
    assert!(session.settings_changed().unwrap());
    let events =
        wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.generation > layout.generation));
    assert!(
        !events.iter().any(|event| matches!(event, ReaderEvent::Preview { .. })),
        "the layout drops the preview (request {stale})"
    );
}

#[test]
fn a_book_that_cant_lay_out_in_part_is_not_previewed() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (layout, first) = laid_out(&session);
    assert!(present(&session, &first));
    let anchor = session.state.lock_unpoisoned().anchor.clone();

    let id = session.preview_typography(sized(&shelf, 6.0)).unwrap().expect("the request is made");
    // The fallback full layout is swallowed and the applied one laid out
    // again: no preview reaches Kotlin and the reader stays put. The open's
    // text map can announce the old layout's page again before that.
    let events =
        wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.generation > layout.generation));
    assert!(
        !events.iter().any(|event| matches!(event, ReaderEvent::Preview { request_id, .. } if *request_id == id)),
        "no preview for a book that can't lay out in part"
    );
    let back = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Layout { layout } => Some(layout.clone()),
            _ => None,
        })
        .expect("the restore layout");
    let page = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Page { page } => Some(page.clone()),
            _ => None,
        })
        .expect("its page");
    assert!(back.generation > layout.generation);
    assert_eq!((page.page, page.part), (first.page, first.part));
    assert_eq!(session.state.lock_unpoisoned().anchor, anchor);

    // After that, a request is refused outright.
    assert_eq!(session.preview_typography(sized(&shelf, 2.0)).unwrap(), None);
}

#[test]
fn the_layout_says_whether_the_book_has_its_own_fonts() {
    let shelf = Shelf::new(&["styled.epub", "reader.epub"]);
    let session = shelf.open("styled.epub");
    let (layout, first) = laid_out(&session);
    assert!(layout.publisher_fonts, "the styled fixture embeds a font");
    assert!(session.pixels(first.generation, first.page, first.part).unwrap().is_some(), "the book draws");
    session.close_book().unwrap();
    closed(&session);
    drop(session);

    // A saved publisher font stays saved on a book without its own fonts,
    // which lays out with the engine's fallback face all the same.
    let mut settings = shelf.app.settings().unwrap();
    settings.typography.font = verso_core::document::typography::PUBLISHER_FONT.to_owned();
    shelf.app.update_settings(settings).unwrap();
    let session = shelf.open("reader.epub");
    let (layout, first) = laid_out(&session);
    assert!(!layout.publisher_fonts, "the reader fixture has none");
    assert_eq!(shelf.app.settings().unwrap().typography.font, "Publisher font");
    assert!(session.pixels(first.generation, first.page, first.part).unwrap().is_some(), "the book draws");
}

#[test]
fn a_fixed_book_has_no_text_preview() {
    let shelf = Shelf::new(&["comic.cbz"]);
    let session = shelf.open("comic.cbz");
    let (layout, page) = laid_out(&session);
    assert!(layout.fixed, "a comic is a fixed layout");
    assert!(present(&session, &page));
    assert_eq!(session.preview_typography(sized(&shelf, 6.0)).unwrap(), None, "no text settings on fixed pages");
    session.end_preview().unwrap();
    assert!(session.pixels(page.generation, page.page, page.part).unwrap().is_some(), "the page is untouched");
}

/// Saving after a preview lands on the page holding the passage, as a jump to
/// it would, whether or not the preview was ended first.
#[test]
fn saving_after_a_preview_keeps_the_passage_on_the_page() {
    let shelf = Shelf::new(&["dictionary-words.epub"]);
    let session = shelf.open("dictionary-words.epub");
    laid_out(&session);
    for (step, spacing) in [165, 120, 150, 100].into_iter().enumerate() {
        assert!(session.turn(true).unwrap());
        wait(&session, |event| matches!(event, ReaderEvent::Page { .. }));
        let anchor = session.state.lock_unpoisoned().anchor.clone();

        let mut settings = shelf.app.settings().unwrap();
        settings.typography.line_spacing = spacing;
        let id = session.preview_typography(settings.typography.clone()).unwrap().expect("the book lays out in part");
        wait(&session, |event| matches!(event, ReaderEvent::Preview { request_id, .. } if *request_id == id));
        if step % 2 == 0 {
            session.end_preview().unwrap();
        }
        shelf.app.update_settings(settings).unwrap();
        assert!(session.settings_changed().unwrap());
        let generation = session.state.lock_unpoisoned().cache.generation;
        wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.generation == generation));
        let landed = session.state.lock_unpoisoned().target;

        session.go_to_position(anchor.0.clone()).unwrap();
        wait(&session, |event| matches!(event, ReaderEvent::Page { .. }));
        assert_eq!(landed, session.state.lock_unpoisoned().target, "at {spacing}%");
    }
}

/// Crossing between one and two pages needs a full layout for every step.
#[test]
fn settings_that_change_the_page_count_are_not_previewed() {
    let shelf = Shelf::new(&["dictionary-words.epub"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.page_layout.two_pages = true;
    settings.typography.size_pt = 6.0;
    shelf.app.update_settings(settings).unwrap();
    let landscape = ReaderScreen { width: SCREEN.height, height: SCREEN.width, ..SCREEN };
    let session = shelf.app.open_reader(shelf.id("dictionary-words.epub"), landscape, false).unwrap();
    let (layout, first) = laid_out(&session);
    assert_eq!(layout.columns, 2);
    assert!(present(&session, &first));
    assert_eq!(session.preview_typography(sized(&shelf, 24.0)).unwrap(), None, "one page at that size");
    assert!(session.preview_typography(sized(&shelf, 1.0)).unwrap().is_some());
}
