//! Phone page layout and reading furniture over the real engine: fresh
//! numbering across footer, Contents and Go-to, time fallback and a stable
//! passage across an intentional relayout.

use std::time::{Duration, Instant};

use verso_core::document::StablePages;
use verso_core::lock::MutexExt;
use verso_core::page_layout::PageNumbers;

use super::annotations_tests::wait_annotations_ready;
use super::tests::{SCREEN, Shelf, closed, laid_out, page_shown, present, wait};
use super::{AnnotationKind, BookmarkToggle, Phase, ReaderScreen, ReaderSession};
use crate::reader::types::{ReaderChrome, ReaderContents, ReaderEvent, ReaderLayout, ReaderPage};
use crate::settings::PageNumberSource;

struct Settled {
    layout: ReaderLayout,
    contents: ReaderContents,
    chrome: ReaderChrome,
}

fn settle(session: &ReaderSession) -> Settled {
    let deadline = Instant::now() + Duration::from_secs(20);
    let (mut layout, mut contents, mut page, mut chrome): (
        Option<ReaderLayout>,
        Option<ReaderContents>,
        Option<ReaderPage>,
        Option<ReaderChrome>,
    ) = (None, None, None, None);
    loop {
        for event in session.drain().unwrap() {
            match event {
                ReaderEvent::Layout { layout: l } => layout = Some(l),
                ReaderEvent::Contents { contents: c } => contents = Some(c),
                ReaderEvent::Page { page: p } => page = Some(p),
                ReaderEvent::Chrome { chrome: c } => chrome = Some(c),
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
        if ready && layout.is_some() && contents.is_some() && chrome.is_some() {
            // Drain anything queued by the same reply that made the state ready.
            for event in session.drain().unwrap() {
                match event {
                    ReaderEvent::Layout { layout: l } => layout = Some(l),
                    ReaderEvent::Contents { contents: c } => contents = Some(c),
                    ReaderEvent::Page { page: p } => page = Some(p),
                    ReaderEvent::Chrome { chrome: c } => chrome = Some(c),
                    _ => {}
                }
            }
            let _ = page;
            return Settled { layout: layout.unwrap(), contents: contents.unwrap(), chrome: chrome.unwrap() };
        }
        assert!(Instant::now() < deadline, "timed out settling furniture");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn last_chrome(events: &[ReaderEvent]) -> Option<ReaderChrome> {
    events.iter().rev().find_map(|event| match event {
        ReaderEvent::Chrome { chrome } => Some(chrome.clone()),
        _ => None,
    })
}

fn last_layout(events: &[ReaderEvent]) -> Option<ReaderLayout> {
    events.iter().rev().find_map(|event| match event {
        ReaderEvent::Layout { layout } => Some(layout.clone()),
        _ => None,
    })
}

fn last_contents(events: &[ReaderEvent]) -> Option<ReaderContents> {
    events.iter().rev().find_map(|event| match event {
        ReaderEvent::Contents { contents } => Some(contents.clone()),
        _ => None,
    })
}

#[test]
fn publisher_pages_agree_across_footer_contents_and_go_to() {
    let shelf = Shelf::new(&["page-list.epub"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.page_numbers = PageNumberSource::Book;
    shelf.app.update_settings(settings).unwrap();
    let session = shelf.open("page-list.epub");
    let s = settle(&session);
    assert_eq!(s.layout.numbered_pages, 12, "publisher map total");
    let map = session.state.lock_unpoisoned().page_map.clone();
    assert!(!map.is_empty());
    for entry in &s.contents.entries {
        let expected = map.point_label(PageNumbers::Book, entry.page as usize).unwrap_or_default();
        assert_eq!(entry.label, expected, "\"{}\" uses the active publisher numbering", entry.title);
    }
    assert_eq!(s.chrome.page_label, map.point_label(PageNumbers::Book, s.chrome.page as usize).unwrap_or_default());

    // Pick a contents entry with a plain numeric publisher page, then Go to
    // that same book page and check the bar, page and Contents agree.
    let entry = s
        .contents
        .entries
        .iter()
        .find(|e| e.label.parse::<u32>().is_ok_and(|n| (1..=12).contains(&n)))
        .expect("a numbered contents entry");
    let number: u32 = entry.label.parse().unwrap();
    let expected_page = map.screen_page_for_number(number).unwrap();
    assert!(session.go_to_numbered_page(number).unwrap());
    let events = wait(&session, |event| match event {
        ReaderEvent::Chrome { chrome } => chrome.page as usize == expected_page,
        _ => false,
    });
    let chrome = last_chrome(&events).unwrap();
    assert_eq!(chrome.page_label, number.to_string());
    assert_eq!(chrome.page_total_label, format!("{number} / 12"));
    let page = events.iter().rev().find_map(|event| match event {
        ReaderEvent::Page { page } if page.page as usize == expected_page => Some(page.clone()),
        _ => None,
    });
    assert_eq!(page.unwrap().label, chrome.page_total_label);

    // Switching back to screen pages changes labels, Contents, layout total
    // and Go-to without a relayout.
    let generation = s.layout.generation;
    let mut settings = shelf.app.settings().unwrap();
    settings.page_numbers = PageNumberSource::Screen;
    shelf.app.update_settings(settings).unwrap();
    assert!(!session.settings_changed().unwrap(), "numbering relabels without a relayout");
    let events = wait(&session, |event| match event {
        ReaderEvent::Layout { layout } => layout.generation == generation && layout.numbered_pages != 12,
        _ => false,
    });
    assert_eq!(last_layout(&events).unwrap().generation, generation, "numbering does not relayout");
    let layout = last_layout(&events).unwrap();
    let main = layout.main_pages;
    assert_eq!(layout.numbered_pages, main);
    let contents = last_contents(&events).unwrap();
    let expecting = |screen: usize| {
        let s = session.state.lock_unpoisoned();
        s.hidden.point_label(screen)
    };
    for entry in &contents.entries {
        assert_eq!(entry.label, expecting(entry.page as usize));
    }
    let chrome_after = last_chrome(&events).unwrap();
    assert_eq!(chrome_after.generation, generation);
    let expected_screen = {
        let state = session.state.lock_unpoisoned();
        state.hidden.main_page(2, state.pages)
    };
    assert!(session.go_to_numbered_page(3).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Chrome { chrome } if chrome.page as usize == expected_screen),
    );
    let chrome = last_chrome(&events).unwrap();
    assert_eq!(chrome.page_label, "3");
    assert!(chrome.page_total_label.starts_with("3 / "), "screen bar label: {}", chrome.page_total_label);
    assert!(chrome.page_total_label.ends_with(&format!(" / {main}")));
}

#[test]
fn generated_pages_agree_and_keep_the_passage_across_relayout() {
    let shelf = Shelf::new(&["reader.epub"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.page_numbers = PageNumberSource::Book;
    shelf.app.update_settings(settings).unwrap();
    let session = shelf.open("reader.epub");
    let s = settle(&session);
    let total = s.layout.numbered_pages;
    assert!(total > 2, "generated total {total}");
    let stable = {
        let state = session.state.lock_unpoisoned();
        let text = state.text.as_ref().unwrap();
        StablePages { length: text.length, chars: state.applied.page_chars }
    };
    assert_eq!(u64::from(total), stable.total());
    assert!(s.chrome.page_total_label.ends_with(&format!(" / {total}")), "{}", s.chrome.page_total_label);
    // Time fallback without measured speed: ceil(pages left * 1.5).
    assert_eq!(s.chrome.chapter_minutes, (s.chrome.pages_left_chapter * 3).div_ceil(2));
    assert_eq!(s.chrome.book_minutes, (s.chrome.pages_left_book * 3).div_ceil(2));
    // Contents labels come from each entry's text offset in the same numbering.
    {
        let state = session.state.lock_unpoisoned();
        let text = state.text.as_ref().unwrap();
        for entry in &s.contents.entries {
            let offset = text.starts.get(&entry.position).copied().unwrap_or(0);
            assert_eq!(entry.label, stable.point_label(offset), "\"{}\" generated label", entry.title);
        }
    }
    // The last numbered page lands on the last screen page and reads the total.
    assert!(session.go_to_numbered_page(total).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::Chrome { .. }));
    let last = last_chrome(&events).unwrap();
    assert_eq!(last.page_label, total.to_string());
    assert_eq!(last.page_total_label, format!("{total} / {total}"));
    let page = events.iter().rev().find_map(|event| match event {
        ReaderEvent::Page { page } => Some(page.clone()),
        _ => None,
    });
    if let Some(page) = page {
        assert_eq!(page.label, format!("{total} / {total}"));
    }

    assert!(session.go_to_numbered_page(1).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::Chrome { .. }));
    let first = last_chrome(&events).unwrap();
    assert_eq!(first.page_label, "1");
    assert!(first.page_total_label.starts_with("1 / "));

    // Move to a middle generated page and change margins: the passage stays
    // put and its generated page label is layout-independent.
    let target = (total / 2).max(2);
    assert!(session.go_to_numbered_page(target).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::Chrome { .. }));
    let before = last_chrome(&events).unwrap();
    assert_eq!(before.page_label, target.to_string(), "Go to lands on that book page");
    let anchor_before = session.state.lock_unpoisoned().anchor.0.clone();
    assert!(!anchor_before.is_empty());
    let mut settings = shelf.app.settings().unwrap();
    settings.page_layout.margins_sides = 10;
    settings.page_layout.margins_top = 10;
    settings.page_layout.margins_bottom = 10;
    shelf.app.update_settings(settings).unwrap();
    assert!(session.settings_changed().unwrap(), "margins relayout the text");
    let events = wait(&session, |event| match event {
        ReaderEvent::Chrome { chrome } => chrome.generation > before.generation,
        _ => false,
    });
    let after = last_chrome(&events).unwrap();
    assert_eq!(after.generation, s.layout.generation + 1);
    assert!(after.page_total_label.ends_with(&format!(" / {total}")));
    assert_eq!(after.chapter, before.chapter, "the passage stays in its chapter");
    assert!(
        after
            .page_label
            .parse::<u32>()
            .ok()
            .zip(before.page_label.parse::<u32>().ok())
            .is_some_and(|(a, b)| a.abs_diff(b) <= 1),
        "generated page near the same passage: before={} after={}",
        before.page_label,
        after.page_label
    );
    // The anchor saved before the relayout still lands inside the page now shown.
    session.go_to_position(anchor_before).unwrap();
    let landed = wait(&session, |event| matches!(event, ReaderEvent::Chrome { .. }));
    let landed_chrome = last_chrome(&landed).unwrap();
    assert_eq!(landed_chrome.generation, after.generation);
    assert_eq!(landed_chrome.page, after.page, "the anchored passage stayed on this page");
}

/// Settings tried back and forth, and a rotation there and back, return to
/// the page they started from: a layout's own page never becomes the place.
#[test]
fn trying_layouts_does_not_drift_from_the_passage() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    settle(&session);
    assert!(session.go_to_page(37).unwrap());
    let start = last_chrome(&wait(&session, |event| matches!(event, ReaderEvent::Chrome { .. }))).unwrap();
    let anchor = session.state.lock_unpoisoned().anchor.clone();
    for size in [16.0, 9.0, 13.0, 21.0, 10.0] {
        let mut settings = shelf.app.settings().unwrap();
        let original = settings.typography.size_pt;
        settings.typography.size_pt = size;
        shelf.app.update_settings(settings).unwrap();
        assert!(session.settings_changed().unwrap() || size == original);
        settle(&session);
        assert_eq!(session.state.lock_unpoisoned().anchor, anchor, "at {size} pt");
    }
    let end = session.state.lock_unpoisoned().target;
    assert_eq!(end.0 as u32, start.page, "back at the first size, on the first page");
    // A turn takes the new page as the place again.
    assert!(session.turn(true).unwrap());
    wait(&session, |event| matches!(event, ReaderEvent::Page { .. }));
    assert_ne!(session.state.lock_unpoisoned().anchor, anchor);
}

/// Generated numbers count left-out text, so Go to must as well.
#[test]
fn go_to_a_generated_page_agrees_with_the_footer_when_sections_are_left_out() {
    let shelf = Shelf::new(&["reader.epub"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.page_numbers = PageNumberSource::Book;
    shelf.app.update_settings(settings).unwrap();
    let session = shelf.open("reader.epub");
    let s = settle(&session);
    let second = s.contents.entries.iter().find(|e| e.title == "Second chapter").unwrap().clone();
    session.set_section_left_out(second.position, second.level, true).unwrap();
    wait(&session, |event| matches!(event, ReaderEvent::Contents { contents } if contents.main_pages < s.layout.pages));
    let target = s.layout.numbered_pages / 3;
    assert!(session.go_to_numbered_page(target).unwrap());
    let chrome = last_chrome(&wait(&session, |event| matches!(event, ReaderEvent::Chrome { .. }))).unwrap();
    let label: u32 = chrome.page_label.parse().unwrap();
    assert_eq!(label, target, "asked for {target}, landed on {label}");
}

/// Minimal stored-entry ZIP writer for an EPUB fixture in tests.
fn write_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let mut crc = flate2::Crc::new();
        crc.update(data);
        let sum = crc.sum();
        let len = data.len() as u32;
        let offset = out.len() as u32;
        let name_len = name.len() as u16;
        out.extend_from_slice(&0x04034b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&sum.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);

        central.extend_from_slice(&0x02014b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&sum.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn go_to_a_generated_page_is_exact_even_when_pictures_push_text_down() {
    let mut body = String::from("<h1>One</h1>");
    // Eight page-breaking plates at the front push all text toward the end,
    // so spreading text evenly across screen pages would land on the plates.
    for i in 0..8 {
        body.push_str(&format!(
            "<div style='page-break-before:always;page-break-after:always'><svg xmlns='http://www.w3.org/2000/svg' width='360' height='540'><rect width='360' height='540' fill='#ccc'/><text x='10' y='40'>P{i}</text></svg></div>"
        ));
    }
    for i in 0..80 {
        body.push_str(&format!(
            "<p>Paragraph {i}: coastal lighthouses guide ferries across the evening tide between Old Pier and North Light with a steady bell ringing across the harbor water.</p>"
        ));
    }
    let xhtml = format!(
        "<?xml version='1.0' encoding='utf-8'?><html xmlns='http://www.w3.org/1999/xhtml'><head><title>Illustrated</title></head><body>{body}</body></html>"
    );
    let container = b"<?xml version='1.0'?><container version='1.0' xmlns='urn:oasis:names:tc:opendocument:xmlns:container'><rootfiles><rootfile full-path='content.opf' media-type='application/oebps-package+xml'/></rootfiles></container>";
    let opf = b"<?xml version='1.0' encoding='utf-8'?><package xmlns='http://www.idpf.org/2007/opf' version='2.0' unique-identifier='id'><metadata xmlns:dc='http://purl.org/dc/elements/1.1/'><dc:title>Illustrated</dc:title><dc:language>en</dc:language><dc:identifier id='id'>ill-1</dc:identifier></metadata><manifest><item id='c1' href='c1.xhtml' media-type='application/xhtml+xml'/></manifest><spine><itemref idref='c1'/></spine></package>";
    let bytes = write_stored_zip(&[
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", container),
        ("content.opf", opf),
        ("c1.xhtml", xhtml.as_bytes()),
    ]);
    let shelf = Shelf::with_books(1, |books| {
        std::fs::write(books.join("illustrated.epub"), &bytes).unwrap();
    });
    let mut settings = shelf.app.settings().unwrap();
    settings.page_numbers = PageNumberSource::Book;
    shelf.app.update_settings(settings).unwrap();
    let session = shelf.open("illustrated.epub");
    let s = settle(&session);
    let total = s.layout.numbered_pages;
    assert!(total >= 3, "expected multiple generated pages, got {total}");
    let target = 2;
    assert!(session.go_to_numbered_page(target).unwrap());
    let chrome = last_chrome(&wait(&session, |event| matches!(event, ReaderEvent::Chrome { .. }))).unwrap();
    assert_eq!(
        chrome.page_label,
        target.to_string(),
        "asked for {target}, got {} on screen page {}",
        chrome.page_label,
        chrome.page
    );
    // Verify the linear spread across screen pages would have missed (landed before page 2).
    let linear_raw = ((u64::from(target - 1) * 1800) * u64::from(s.layout.pages))
        .div_ceil(session.state.lock_unpoisoned().text.as_ref().unwrap().length) as u32;
    assert!(
        chrome.page > linear_raw,
        "plates shifted page {target} past the linear guess {linear_raw} to {}",
        chrome.page
    );
}

#[test]
fn saved_passages_are_labelled_as_the_footer_labels_their_page() {
    let shelf = Shelf::new(&["page-list.epub"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.page_numbers = PageNumberSource::Book;
    shelf.app.update_settings(settings.clone()).unwrap();
    let session = shelf.open("page-list.epub");
    let _ = settle(&session);
    // A page with a publisher label: the opening page can sit before the map's
    // first marker, where the footer shows no label at all.
    assert!(session.go_to_numbered_page(5).unwrap());
    let chrome = last_chrome(&wait(&session, |event| matches!(event, ReaderEvent::Chrome { .. }))).unwrap();
    assert!(!chrome.page_label.is_empty(), "the chosen page has a publisher label");
    assert!(session.presented(chrome.generation, chrome.page, 0).unwrap());
    wait_annotations_ready(&session);

    assert_eq!(session.toggle_bookmark(Some(chrome.page), false).unwrap(), BookmarkToggle::Requested);
    wait(&session, |event| matches!(event, ReaderEvent::AnnotationsSaved));
    let snapshot = wait_annotations_ready(&session);
    let bookmark = snapshot.items.iter().find(|i| i.kind == AnnotationKind::Bookmark).unwrap();
    assert_eq!(
        bookmark.page_label.as_deref(),
        Some(chrome.page_label.as_str()),
        "a publisher-page bookmark reads as the footer does"
    );
    assert_eq!(
        session.page_labels(vec![bookmark.start_position.clone()]).unwrap(),
        vec![Some(chrome.page_label.clone())],
        "Notes asks for the same label"
    );
    assert_eq!(session.page_labels(vec!["/no-such-position".into()]).unwrap(), vec![None]);

    // Screen pages: the same passage's label follows the numbering choice.
    settings.page_numbers = PageNumberSource::Screen;
    shelf.app.update_settings(settings).unwrap();
    session.settings_changed().unwrap();
    let _ = settle(&session);
    let snapshot = wait_annotations_ready(&session);
    let bookmark = snapshot.items.iter().find(|i| i.kind == AnnotationKind::Bookmark).unwrap();
    let page = bookmark.page.expect("resolved");
    assert_eq!(bookmark.page_label.as_deref(), Some((page + 1).to_string().as_str()));
    assert_eq!(session.page_labels(vec![bookmark.start_position.clone()]).unwrap(), vec![bookmark.page_label.clone()]);

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn generated_page_labels_name_a_saved_passage() {
    let shelf = Shelf::new(&["reader.epub"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.page_numbers = PageNumberSource::Book;
    shelf.app.update_settings(settings).unwrap();
    let session = shelf.open("reader.epub");
    let s = settle(&session);
    assert!(session.presented(s.chrome.generation, s.chrome.page, 0).unwrap());
    wait_annotations_ready(&session);

    assert_eq!(session.toggle_bookmark(Some(s.chrome.page), false).unwrap(), BookmarkToggle::Requested);
    wait(&session, |event| matches!(event, ReaderEvent::AnnotationsSaved));
    let snapshot = wait_annotations_ready(&session);
    let bookmark = snapshot.items.iter().find(|i| i.kind == AnnotationKind::Bookmark).unwrap();
    let label = bookmark.page_label.clone().expect("a generated page label");
    assert!(label.parse::<u32>().is_ok_and(|n| n >= 1), "generated label is a page number: {label}");
    assert_eq!(session.page_labels(vec![bookmark.start_position.clone()]).unwrap(), vec![Some(label.clone())]);
    assert_eq!(label, s.chrome.page_label, "the passage on the shown page reads as the footer does");

    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: true }));
}

#[test]
fn a_header_beside_the_camera_lays_out_as_if_it_were_off() {
    const BESIDE: ReaderScreen = ReaderScreen { header_outside: true, ..SCREEN };
    let shelf = Shelf::new(&["reader.epub", "text.pdf"]);
    let header = |on: bool| {
        let mut settings = shelf.app.settings().unwrap();
        settings.page_layout.top.on = on;
        shelf.app.update_settings(settings).unwrap();
    };
    let open = |fixture: &str, screen| shelf.app.open_reader(shelf.id(fixture), screen, false).unwrap();
    let session = open("reader.epub", SCREEN);
    let (off, first) = laid_out(&session);
    let drawn = |page: &ReaderPage, session: &ReaderSession| {
        session.pixels(page.generation, page.page, page.part).unwrap().unwrap().rgba().to_vec()
    };
    let without = drawn(&first, &session);
    session.close_book().unwrap();
    closed(&session);

    header(true);
    let session = open("reader.epub", BESIDE);
    let (beside, first) = laid_out(&session);
    assert_eq!(beside.pages, off.pages);
    assert!(drawn(&first, &session) == without, "the same page as without a header");
    assert!(present(&session, &{
        session.go_to_page(off.pages / 2).unwrap();
        page_shown(&session, off.pages / 2)
    }));
    let place = session.state.lock_unpoisoned().anchor.clone();
    // Turning such a header off and on moves no text.
    header(false);
    assert!(!session.settings_changed().unwrap());
    header(true);
    assert!(!session.settings_changed().unwrap());
    // It moves into the page of the same size, with one layout, and the place stays.
    session.resize(SCREEN).unwrap();
    let (inside, page) = laid_out(&session);
    assert_eq!(inside.generation, beside.generation + 1);
    assert!(page.page > 0);
    assert_eq!(session.state.lock_unpoisoned().anchor, place);
    // Bars and late insets that change nothing lay nothing out.
    session.resize(SCREEN).unwrap();
    assert_eq!(session.state.lock_unpoisoned().cache.generation, inside.generation);
    session.go_to_page(0).unwrap();
    assert!(drawn(&page_shown(&session, 0), &session) != without, "the header takes room in the page");
    session.close_book().unwrap();
    closed(&session);

    // A PDF gets the header's row too.
    let session = open("text.pdf", BESIDE);
    laid_out(&session);
    assert!(!session.state.lock_unpoisoned().effective_page_layout().top.on);
    assert!(shelf.app.settings().unwrap().page_layout.top.on, "the setting stays");
    session.close_book().unwrap();
    closed(&session);
}
