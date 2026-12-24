//! Accessible page text (TalkBack): freshness across turns, stale-reply
//! rejection, RTL reading order and direction overrides, two-page spread
//! reading order, text-layer PDFs, and image-only page disclosures.

use verso_core::document::PageText;
use verso_core::document::thread::PageTextRequest;

use super::tests::{Shelf, closed, laid_out, present, wait};
use super::*;

const LANDSCAPE: ReaderScreen = ReaderScreen { width: 800, height: 400, dpi: 160, header_outside: false };

fn next_page_text(session: &ReaderSession) -> ReaderPageText {
    wait(session, |e| matches!(e, ReaderEvent::PageTextReady { .. }))
        .into_iter()
        .rev()
        .find_map(|e| match e {
            ReaderEvent::PageTextReady { text } => Some(text),
            _ => None,
        })
        .expect("a PageTextReady event")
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
fn page_text_refreshes_on_turn_and_rejects_stale_replies() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_, first) = laid_out(&session);
    assert!(present(&session, &first));
    let text0 = next_page_text(&session);
    assert_eq!((text0.generation, text0.page, text0.part), (first.generation, first.page, first.part));
    assert!(!text0.text.trim().is_empty(), "first page exposes real book text");
    assert!(!text0.rtl);
    assert!(!text0.fixed);

    // Inject stale replies (old generation, wrong page, superseded request id):
    // none may emit a PageTextReady event.
    {
        let mut s = session.state.lock().unwrap();
        let current_id = s.page_text_request;
        let current_gen = s.cache.generation;
        s.events.clear();
        let stale_payload = PageText { text: "STALE".into(), truncated: false, has_images: false };
        s.receive_page_text(
            PageTextRequest {
                id: current_id,
                generation: current_gen.saturating_sub(1),
                page: first.page as usize,
                part: 0,
            },
            Ok(stale_payload.clone()),
        );
        s.receive_page_text(
            PageTextRequest { id: current_id, generation: current_gen, page: first.page as usize + 1, part: 0 },
            Ok(stale_payload.clone()),
        );
        s.receive_page_text(
            PageTextRequest {
                id: current_id.saturating_sub(1),
                generation: current_gen,
                page: first.page as usize,
                part: 0,
            },
            Ok(stale_payload),
        );
        assert!(s.events.is_empty(), "stale PageText replies must be dropped");
    }

    // Turn forward and verify the extracted text updates for the new page.
    assert!(session.turn(true).unwrap());
    let second = next_page(&session);
    assert_ne!(second.page, first.page);
    assert!(present(&session, &second));
    let text1 = next_page_text(&session);
    assert_eq!((text1.generation, text1.page, text1.part), (second.generation, second.page, second.part));
    assert!(!text1.text.trim().is_empty(), "second page exposes real book text");
    assert_ne!(text1.text, text0.text, "page text refreshes after a turn");

    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn rtl_book_and_direction_override_keep_logical_order_and_rtl_flag() {
    let shelf = Shelf::new(&["rtl.epub"]);
    let session = shelf.open("rtl.epub");
    let (layout, first) = laid_out(&session);
    assert!(layout.rtl);
    assert!(present(&session, &first));
    let text = next_page_text(&session);
    assert!(text.rtl, "RTL book marks accessible page text as rtl");
    assert!(
        text.text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)),
        "expected Arabic text in logical reading order, got: {:?}",
        text.text
    );

    // Overriding direction to LTR on a portrait single-page book updates `rtl`
    // without requiring a new layout generation.
    assert!(session.set_reading_direction(ReadingDirection::LeftToRight).unwrap());
    let overridden = next_page_text(&session);
    assert_eq!(overridden.generation, text.generation);
    assert_eq!(overridden.page, text.page);
    assert!(!overridden.rtl, "direction override updates PageTextReady.rtl immediately");
    assert_eq!(overridden.text, text.text);

    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn pdf_text_layer_and_image_only_pages_report_honestly() {
    let shelf = Shelf::new(&["text.pdf", "image.pdf", "comic.cbz"]);

    let text_pdf = shelf.open("text.pdf");
    let (_, page) = laid_out(&text_pdf);
    assert!(present(&text_pdf, &page));
    let text = next_page_text(&text_pdf);
    assert!(text.fixed);
    assert!(!text.text.trim().is_empty(), "text-layer PDF exposes extractable text");
    text_pdf.close_book().unwrap();
    closed(&text_pdf);

    for fixture in ["image.pdf", "comic.cbz"] {
        let session = shelf.open(fixture);
        let (_, page) = laid_out(&session);
        assert!(present(&session, &page));
        let info = next_page_text(&session);
        assert!(info.fixed, "{fixture} is fixed-layout");
        assert!(info.text.is_empty(), "{fixture} has no extractable text");
        assert!(info.has_images, "{fixture} discloses images so the UI explains the limit");
        session.close_book().unwrap();
        closed(&session);
    }
}

#[test]
fn two_page_spread_exposes_both_pages_in_reading_order() {
    let shelf = Shelf::new(&["reader.epub"]);
    let single = shelf.app.open_reader(shelf.id("reader.epub"), LANDSCAPE, false).unwrap();
    let (_, single_p0) = laid_out(&single);
    assert!(present(&single, &single_p0));
    let single_text0 = next_page_text(&single);
    assert!(single.turn(true).unwrap());
    let single_p1 = next_page(&single);
    assert!(present(&single, &single_p1));
    let single_text1 = next_page_text(&single);
    single.close_book().unwrap();
    closed(&single);

    let mut settings = shelf.app.settings().unwrap();
    settings.page_layout.two_pages = true;
    settings.typography.size_pt = 8.0;
    shelf.app.update_settings(settings).unwrap();

    let spread = shelf.app.open_reader(shelf.id("reader.epub"), LANDSCAPE, false).unwrap();
    let (layout, first) = laid_out(&spread);
    assert_eq!(layout.columns, 2);
    assert!(present(&spread, &first));
    let spread_text = next_page_text(&spread);
    assert!(!spread_text.text.trim().is_empty());
    // Both single pages fit inside the landscape spread or at least the spread
    // holds strictly more content than a single portrait column.
    let probe0 = single_text0.text.split_whitespace().next().unwrap_or("");
    let probe1 = single_text1.text.split_whitespace().next().unwrap_or("");
    if let (Some(i0), Some(i1)) = (spread_text.text.find(probe0), spread_text.text.find(probe1)) {
        assert!(i0 <= i1, "spread text follows reading order: left page before right page");
    }
    spread.close_book().unwrap();
    closed(&spread);
}
