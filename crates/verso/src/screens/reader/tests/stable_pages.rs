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
    // screen pages.
    test_cx(&t, |cx| r.receive(Reply::TextMap { generation: 1, map: map(1_800) }, cx));
    assert_eq!(r.stable_pages(), crate::document::GeneratedPages::Screen);
    assert_eq!(book_page(&r).as_deref(), Some("8 / 20"));
    // A book with no text (length 0) keeps screen pages too.
    test_cx(&t, |cx| r.receive(Reply::TextMap { generation: 1, map: map(0) }, cx));
    assert_eq!(r.stable_pages(), crate::document::GeneratedPages::Screen);
    assert_eq!(book_page(&r).as_deref(), Some("8 / 20"));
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
