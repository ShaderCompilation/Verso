//! Generated page numbers: blank while the text map is outstanding, the
//! picture-book and no-text rules, showing during a preview, the redraw
//! when the text map arrives, the reopened page's offset, and relabelling
//! on a characters-per-page change.
use super::*;
use crate::screens::reader::draw::bar_data;

fn book_page(r: &Reader) -> Option<String> {
    let d = bar_data(
        &r.toc,
        &r.metadata,
        &r.page_map,
        r.shown.as_deref(),
        r.target,
        r.pages,
        &r.bars,
        r.stable_pages(),
        crate::i18n::L10n::english(),
    );
    d.text(crate::page_layout::BarItem::BookPage).map(|t| t.tail)
}

fn place_text_page(r: &mut Reader, number: usize, offset: u64) {
    let mut page = (*test_page(1, number)).clone();
    page.offset = Some(offset);
    r.target = number;
    r.shown = Some(Arc::new(page));
}

#[test]
fn generated_pages_follow_the_picture_book_rule_and_show_during_a_preview() {
    let name = "stable-pages-picture";
    remove_store(name);
    let (mut r, _commands) = test_reader(name);
    r.pages = 20;
    let t = Theme::for_dpi(300);
    let map = |length: u64| Arc::new(TextMap { length, ..Default::default() });
    place_text_page(&mut r, 7, 7_200);
    // Before the text map arrives the bar waits blank, not on screen pages.
    assert_eq!(r.stable_pages(), crate::document::GeneratedPages::Waiting);
    assert_eq!(book_page(&r), None, "blank while the text map is outstanding");
    // 20 screen pages of 2 000 characters: generated pages.
    test_cx(&t, |cx| r.receive(Reply::TextMap { generation: 1, map: map(40_000) }, cx));
    assert_eq!(book_page(&r).as_deref(), Some("5 / 23"));
    // A preview in the old layout shows the same layout-independent label.
    r.bars.pages_stale = true;
    assert_eq!(book_page(&r).as_deref(), Some("5 / 23"), "shows during the preview");
    r.bars.pages_stale = false;
    assert_eq!(book_page(&r).as_deref(), Some("5 / 23"));
    // A picture book averaging under 100 characters per screen page keeps
    // screen pages: a fresh reader whose map says so decides Screen.
    let name2 = "stable-pages-picture2";
    remove_store(name2);
    let (mut r2, _c2) = test_reader(name2);
    r2.pages = 20;
    place_text_page(&mut r2, 7, 900);
    test_cx(&t, |cx| r2.receive(Reply::TextMap { generation: 1, map: map(1_800) }, cx));
    assert_eq!(r2.stable_pages(), crate::document::GeneratedPages::Screen);
    assert_eq!(book_page(&r2).as_deref(), Some("8 / 20"));
    // A book with no text (length 0) keeps screen pages too.
    let name3 = "stable-pages-picture3";
    remove_store(name3);
    let (mut r3, _c3) = test_reader(name3);
    r3.pages = 20;
    place_text_page(&mut r3, 7, 0);
    test_cx(&t, |cx| r3.receive(Reply::TextMap { generation: 1, map: map(0) }, cx));
    assert_eq!(r3.stable_pages(), crate::document::GeneratedPages::Screen);
    assert_eq!(book_page(&r3).as_deref(), Some("8 / 20"));
    drop(r2);
    drop(r3);
    remove_store(name2);
    remove_store(name3);
    drop(r);
    remove_store(name);
}

#[test]
fn book_page_bar_redraws_when_the_text_map_arrives() {
    let name = "stable-pages-redraw";
    remove_store(name);
    let mut settings = Settings::default();
    settings.page_layout.bottom =
        crate::page_layout::Bar { on: true, slots: [None, Some(crate::page_layout::BarItem::BookPage), None] };
    settings.page_layout.top.on = false;
    settings.page_layout.progress = crate::page_layout::ProgressLine::Off;
    let (worker, _commands) = Worker::recording_stub();
    let mut r = Reader::new(
        Rect::new(0, 0, 600, 800),
        Rc::new(worker),
        Store::at(std::env::temp_dir().join(format!("verso-{name}-{}", std::process::id()))),
        "book".into(),
        1,
        settings,
        vec![],
        Position::default(),
    );
    r.pages = 20;
    place_text_page(&mut r, 7, 7_200);
    let t = Theme::for_dpi(300);
    let (_, redraw) = refreshes(&t, |cx| {
        r.receive(
            Reply::TextMap { generation: 1, map: Arc::new(TextMap { length: 40_000, ..Default::default() }) },
            cx,
        );
    });
    assert!(redraw, "a Book page bar needs the generated label");
    assert_eq!(book_page(&r).as_deref(), Some("5 / 23"));
    drop(r);
    remove_store(name);
}

#[test]
fn reopened_page_takes_its_offset_from_the_text_map() {
    let name = "stable-pages-reopen";
    remove_store(name);
    let (mut r, _commands) = test_reader(name);
    r.pages = 20;
    // The reopened page, as it comes back from the cache: no offset.
    place_text_page(&mut r, 7, 0);
    if let Some(p) = r.shown.as_mut() {
        Arc::make_mut(p).offset = None;
    }
    assert_eq!(book_page(&r), None, "blank while the text map is outstanding");
    let t = Theme::for_dpi(300);
    let mut opened = std::collections::HashMap::new();
    opened.insert("page-7".to_owned(), 7_200);
    let map = Arc::new(TextMap { length: 40_000, opened, ..Default::default() });
    test_cx(&t, |cx| r.receive(Reply::TextMap { generation: 1, map }, cx));
    assert_eq!(book_page(&r).as_deref(), Some("5 / 23"), "the reopened page shows its number");
    // A new book resets the override with the map: waiting again.
    r.bars.text = None;
    assert_eq!(book_page(&r), None, "blank until the new book's map arrives");
    drop(r);
    remove_store(name);
}

#[test]
fn a_pdf_shows_screen_pages_without_waiting_for_a_text_map() {
    let name = "stable-pages-pdf";
    remove_store(name);
    let (mut r, _commands) = test_reader(name);
    r.pdf = Some(Default::default());
    r.pages = 20;
    place_text_page(&mut r, 7, 7_200);
    assert_eq!(r.stable_pages(), crate::document::GeneratedPages::Screen);
    assert_eq!(book_page(&r).as_deref(), Some("8 / 20"), "screen pages at once, no map to wait for");
    drop(r);
    remove_store(name);
}

#[test]
fn page_chars_change_relabels_without_reopening() {
    let name = "stable-pages-chars";
    remove_store(name);
    let (mut r, _commands) = test_reader(name);
    r.pages = 20;
    place_text_page(&mut r, 7, 7_200);
    let t = Theme::for_dpi(300);
    test_cx(&t, |cx| {
        r.receive(
            Reply::TextMap { generation: 1, map: Arc::new(TextMap { length: 40_000, ..Default::default() }) },
            cx,
        );
    });
    assert_eq!(book_page(&r).as_deref(), Some("5 / 23"));
    // The setting arrives from another screen: the labels follow at once.
    let mut saved = r.settings.clone();
    saved.page_chars = Some(3_600);
    r.sync_settings(&saved);
    assert_eq!(book_page(&r).as_deref(), Some("3 / 12"));
    drop(r);
    remove_store(name);
}

#[test]
fn picture_book_decision_is_latched_when_the_text_map_arrives() {
    let name = "stable-pages-latch";
    remove_store(name);
    let (mut r, _commands) = test_reader(name);
    let t = Theme::for_dpi(300);
    let map = |length: u64| Arc::new(TextMap { length, ..Default::default() });
    // 20 pages of 2 000 chars: generated. A relayout to 500 pages (80/page)
    // must not flip it to screen pages for this open.
    r.pages = 20;
    place_text_page(&mut r, 7, 7_200);
    test_cx(&t, |cx| r.receive(Reply::TextMap { generation: 1, map: map(40_000) }, cx));
    assert!(matches!(r.stable_pages(), crate::document::GeneratedPages::Generated(_)));
    r.pages = 500;
    assert!(matches!(r.stable_pages(), crate::document::GeneratedPages::Generated(_)), "relayout doesn't re-evaluate");
    assert_eq!(book_page(&r).as_deref(), Some("5 / 23"));
    // And the other way: decided picture book at 20 pages (90/page) stays
    // screen pages even if a relayout drops to 2 pages (900/page).
    let name2 = "stable-pages-latch2";
    remove_store(name2);
    let (mut r2, _c2) = test_reader(name2);
    r2.pages = 20;
    place_text_page(&mut r2, 7, 900);
    test_cx(&t, |cx| r2.receive(Reply::TextMap { generation: 1, map: map(1_800) }, cx));
    assert_eq!(r2.stable_pages(), crate::document::GeneratedPages::Screen);
    r2.pages = 2;
    assert_eq!(r2.stable_pages(), crate::document::GeneratedPages::Screen, "still latched");
    drop(r);
    drop(r2);
    remove_store(name);
    remove_store(name2);
}

#[test]
fn contents_labels_use_chapter_starts_and_menu_slider_interpolates() {
    use crate::document::{GeneratedPages, StablePages, TocEntry};
    use crate::page_layout::PageNumbers;
    use crate::reader::TextMap;
    use crate::screens::reader_menu::{MenuBook, slider_offset};
    use std::collections::HashMap;
    let name = "stable-pages-contents";
    remove_store(name);
    let (mut r, _commands) = test_reader(name);
    r.settings.page_numbers = Some(crate::page_layout::PageNumbers::Book);
    let t = Theme::for_dpi(300);
    r.pages = 20;
    r.toc = vec![
        TocEntry { title: "Ch1".into(), level: 1, page: 0, position: Position("c1".into()), y: None },
        TocEntry { title: "Ch2".into(), level: 1, page: 10, position: Position("c2".into()), y: None },
    ];
    place_text_page(&mut r, 7, 7_200);
    let mut starts = HashMap::new();
    starts.insert("c1".to_owned(), 0);
    starts.insert("c2".to_owned(), 18_000);
    let map = Arc::new(TextMap { length: 40_000, starts, ..Default::default() });
    test_cx(&t, |cx| r.receive(Reply::TextMap { generation: 1, map }, cx));
    // Contents header and entries use generated pages.
    r.open_contents(&t);
    let Overlay::Contents(contents) = &r.overlay else { panic!("contents") };
    assert_eq!(contents.row_values(), vec![Some("1"), Some("11")], "chapter starts at 0 and 18 000");
    assert_eq!(contents.position(), "p. 5 / 23");
    // Slider estimate: exact on shown page, interpolated between
    // (0,0) -> (7,7200) -> (10,18000) -> (19,40000).
    let text = r.bars.text.as_deref();
    assert_eq!(slider_offset(&r.toc, text, Some(7), Some(7_200), 7, 20), Some(7_200), "exact on shown");
    assert_eq!(slider_offset(&r.toc, text, Some(7), Some(7_200), 10, 20), Some(18_000), "exact on chapter");
    assert_eq!(slider_offset(&r.toc, text, Some(7), Some(7_200), 5, 20), Some(5_142), "interpolated before shown");
    assert_eq!(slider_offset(&r.toc, text, Some(7), Some(7_200), 19, 20), Some(40_000), "last page is the length");
    assert_eq!(slider_offset(&r.toc, text, Some(7), Some(7_200), 0, 20), Some(0));
    // Menu label at the shown page is exact; dragged elsewhere estimates.
    let empty = crate::document::PageMap::default();
    let numbering = crate::document::PageNumbering {
        map: &empty,
        mode: PageNumbers::Book,
        hidden: crate::reader::hidden::Hidden::none(),
        stable: GeneratedPages::Generated(StablePages { length: 40_000, chars: 1_800 }),
    };
    let _menu = MenuBook {
        chapter: "x",
        page: 7,
        pages: 20,
        percent: None,
        pages_ready: true,
        pages_stale: false,
        numbering,
        offset: Some(7_200),
    };
    drop(r);
    remove_store(name);
}

#[test]
fn page_chars_defaults_and_clamps() {
    let mut s = Settings::default();
    assert_eq!(s.page_chars(), 1_800, "missing reads as the default");
    s.page_chars = Some(1);
    assert_eq!(s.page_chars(), 500);
    s.normalize();
    assert_eq!(s.page_chars, Some(500), "folded into range on read");
    s.page_chars = Some(999_999);
    assert_eq!(s.page_chars(), 5_000);
    s.page_chars = Some(2_500);
    assert_eq!(s.page_chars(), 2_500);
}
