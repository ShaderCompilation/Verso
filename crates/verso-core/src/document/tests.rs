//! Engine tests: page maps, font packs and one end-to-end book test that runs
//! the `*_checks` in `tests/` on a single crengine instance.

use super::*;
use crate::document::typography::{Alignment, FontHinting, Paragraphs, effective_shaping};

mod bookmark_checks;
mod draw_checks;
mod format_checks;
mod hidden_checks;
mod huge_baseline;
mod layout_checks;
mod rtl_checks;
mod search_checks;

use bookmark_checks::{bookmark_checks, textless_bookmark_checks};
use draw_checks::{
    book_margin_checks, book_style_checks, color_draw_checks, image_scaling_checks, missing_glyph_checks,
    small_caps_and_blend_checks, theme_color_checks, viewer_image_checks,
};
use format_checks::{fb2_txt_checks, markdown_checks, missing_mimetype_checks, toc_checks};
use hidden_checks::hidden_ranges_checks;
use layout_checks::{
    alignment_checks, hyphenation_override_checks, page_map_checks, partial_layout_checks, position_checks,
    preview_protocol_checks, two_page_gutter_checks,
};
use rtl_checks::rtl_checks;
use search_checks::{footnote_checks, lookup_context_checks, search_checks, selection_checks};

#[test]
fn effective_shaping_promotes_only_scripts_that_need_contextual_shaping() {
    let promote = [
        ("ar", ""),
        ("ar-EG", ""),
        ("ara", ""),
        ("fa", ""),
        ("ur", ""),
        ("he", ""),
        ("iw", ""),
        ("heb", ""),
        ("yi", ""),
        ("ps", ""),
        ("pus", ""),
        ("ckb", ""),
        ("ku-Arab", ""),
        ("sd", ""),
        ("snd", ""),
        ("syr", ""),
        ("dv", ""),
        ("div", ""),
        ("hi", ""),
        ("bn", ""),
        ("th", ""),
        ("ta", ""),
        ("km", ""),
        ("lo", ""),
        ("lao", ""),
        ("my", ""),
        ("bo", ""),
        ("bod", ""),
        ("tib", ""),
        ("sa", ""),
        ("san", ""),
        ("si", ""),
        ("ml", ""),
        ("mn-Mong", ""),
        ("", "رحلة ابن بطوطة"),
        ("und", "שלום עולם"),
        ("", "नमस्ते"),
        ("", "ภาษาไทย"),
    ];
    for (lang, title) in promote {
        assert_eq!(effective_shaping(TextShaping::Light, lang, title), TextShaping::Full, "{lang:?} {title:?}");
        assert_eq!(effective_shaping(TextShaping::Full, lang, title), TextShaping::Full);
        assert_eq!(effective_shaping(TextShaping::FreeType, lang, title), TextShaping::FreeType);
    }
    let keep_light = [
        ("en", ""),
        ("fr-CA", ""),
        ("ru", ""),
        ("el", ""),
        ("ku", ""),
        ("sr-Latn", ""),
        ("zh-Hant", ""),
        ("ja", ""),
        ("ko", ""),
        ("hy", ""),
        ("ka", ""),
        ("am", ""),
        ("mn", ""),
        ("", "Plain ASCII Title"),
        ("und", "Ελληνικά"),
        ("", "東京物語"),
        ("", "Հայերեն"),
    ];
    for (lang, title) in keep_light {
        assert_eq!(effective_shaping(TextShaping::Light, lang, title), TextShaping::Light, "{lang:?} {title:?}");
        assert_eq!(effective_shaping(TextShaping::Full, lang, title), TextShaping::Full);
        assert_eq!(effective_shaping(TextShaping::FreeType, lang, title), TextShaping::FreeType);
    }
}

#[test]
fn page_map_formats_single_spanning_continuing_roman_and_missing_labels() {
    let map = PageMap {
        entries: vec![
            PageMapEntry { label: "iv".into(), page: 2 },
            PageMapEntry { label: "1".into(), page: 4 },
            PageMapEntry { label: "12".into(), page: 7 },
            PageMapEntry { label: "13".into(), page: 7 },
            PageMapEntry { label: "340".into(), page: 20 },
        ],
    };
    assert!(!map.is_empty());
    assert_eq!(map.total_label(), Some("340"));
    // Before first marker.
    assert_eq!(map.labels_on(0), None);
    assert_eq!(map.format_page(1), None);
    assert_eq!(map.format_bar(1), None);
    // Non-numeric / Roman numeral: no "/ total".
    assert_eq!(map.format_page(2).as_deref(), Some("iv"));
    assert_eq!(map.format_bar(2).as_deref(), Some("iv"));
    // Continuing across screen pages without a new marker.
    assert_eq!(map.format_page(3).as_deref(), Some("iv"));
    assert_eq!(map.format_page(5).as_deref(), Some("1"));
    assert_eq!(map.format_bar(5).as_deref(), Some("1 / 340"));
    // Single numeric marker on a screen page.
    assert_eq!(map.format_page(4).as_deref(), Some("1"));
    assert_eq!(map.format_bar(4).as_deref(), Some("1 / 340"));
    // Spanning multiple markers on one screen page (en-dash).
    assert_eq!(map.format_page(7).as_deref(), Some("12–13"));
    assert_eq!(map.format_bar(7).as_deref(), Some("12–13 / 340"));
    // Continuing after a spanning screen page uses the last marker on that page.
    assert_eq!(map.format_page(8).as_deref(), Some("13"));
    assert_eq!(map.format_bar(8).as_deref(), Some("13 / 340"));
    // Non-numeric final label omits "/ total".
    let alpha_end = PageMap {
        entries: vec![PageMapEntry { label: "1".into(), page: 0 }, PageMapEntry { label: "Index".into(), page: 5 }],
    };
    assert_eq!(alpha_end.total_label(), None);
    assert_eq!(alpha_end.format_bar(0).as_deref(), Some("1"));
    assert!(PageMap::default().is_empty());

    // Unified label helpers: Screen mode, empty-map fallback, Book point/position forms.
    assert_eq!(map.screen_page_for_number(0), None);
    assert_eq!(map.screen_page_for_number(1), Some(4));
    assert_eq!(map.screen_page_for_number(13), Some(7));
    assert_eq!(map.screen_page_for_number(340), Some(20));
    assert_eq!(map.screen_page_for_number(341), Some(20), "past the last marker stays at its page");
    assert_eq!(alpha_end.screen_page_for_number(1), Some(0));
    assert_eq!(alpha_end.screen_page_for_number(9), Some(5));
    assert_eq!(PageMap::default().screen_page_for_number(1), None);
    assert_eq!(map.point_label(PageNumbers::Screen, 0).as_deref(), Some("1"));
    assert_eq!(map.position_label(PageNumbers::Screen, 7, 25).as_deref(), Some("8 / 25"));
    assert_eq!(map.position_label(PageNumbers::Screen, 0, 0), None);
    // No publisher map means screen pages, in Book mode too.
    let empty = PageMap::default();
    assert_eq!(empty.point_label(PageNumbers::Book, 7).as_deref(), Some("8"));
    assert_eq!(empty.position_label(PageNumbers::Book, 7, 25).as_deref(), Some("8 / 25"));
    // Book mode: point_label uses the first label on the screen page, None before first marker.
    assert_eq!(map.point_label(PageNumbers::Book, 0), None);
    assert_eq!(map.point_label(PageNumbers::Book, 2).as_deref(), Some("iv"));
    assert_eq!(map.point_label(PageNumbers::Book, 7).as_deref(), Some("12"));
    // Book mode: position_label uses range + total, or omits non-numeric total.
    assert_eq!(map.position_label(PageNumbers::Book, 0, 25), None);
    assert_eq!(map.position_label(PageNumbers::Book, 2, 25).as_deref(), Some("iv"));
    assert_eq!(map.position_label(PageNumbers::Book, 7, 25).as_deref(), Some("12–13 / 340"));
    assert_eq!(alpha_end.position_label(PageNumbers::Book, 0, 10).as_deref(), Some("1"));
    // With notes left out, screen pages count main pages, and a hidden page
    // shows its place in its run; publisher labels stay the book's.
    let hidden = Hidden::default().with_pages(25, std::iter::once(3..6));
    let screen =
        PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: &hidden, stable: GeneratedPages::Screen };
    assert_eq!(
        (screen.point_label(7, None).as_deref(), screen.position_label(7, None, 25).as_deref()),
        (Some("5"), Some("5 / 22"))
    );
    assert_eq!(
        (screen.point_label(4, None).as_deref(), screen.position_label(4, None, 25).as_deref()),
        (Some("[2]"), Some("[2 / 3]"))
    );
    let book = PageNumbering { mode: PageNumbers::Book, ..screen };
    assert_eq!(book.point_label(7, None).as_deref(), Some("12"));
    // No publisher map and no generated pages (a PDF, a picture book, a book
    // with no text): screen pages, with or without an offset.
    assert_eq!(PageNumbering { map: &empty, ..book }.point_label(4, None).as_deref(), Some("[2]"));
    assert_eq!(PageNumbering { map: &empty, ..book }.position_label(7, None, 25).as_deref(), Some("5 / 22"));
    // While the text map is outstanding the labels wait blank.
    let waiting = PageNumbering { stable: GeneratedPages::Waiting, ..book };
    assert_eq!(PageNumbering { map: &empty, ..waiting }.point_label(4, Some(0)), None);
    assert_eq!(PageNumbering { map: &empty, ..waiting }.position_label(7, Some(0), 25), None);
    // Generated pages (no publisher list): the total rounds up, a point's
    // page clamps to it, and only the book's last screen page is forced to
    // the total — a page before the notes isn't, even at the same offset.
    let stable = StablePages { length: 10_001, chars: 1_800 };
    assert_eq!(stable.total(), 6, "ceil(10_001 / 1_800)");
    assert_eq!((stable.page_at(0), stable.page_at(1_799), stable.page_at(1_800)), (1, 1, 2));
    assert_eq!(stable.page_at(10_001), 6, "clamped to the total");
    assert_eq!(stable.page_at(u64::MAX), 6);
    assert_eq!(StablePages { length: 3_600, chars: 1_800 }.total(), 2, "exact multiple");
    assert_eq!(StablePages { length: 1, chars: 1_800 }.total(), 1);
    let generated = PageNumbering {
        map: &empty,
        mode: PageNumbers::Book,
        hidden: Hidden::none(),
        stable: GeneratedPages::Generated(stable),
    };
    assert_eq!(generated.point_label(0, Some(0)).as_deref(), Some("1"));
    assert_eq!(generated.position_label(0, Some(0), 8).as_deref(), Some("1 / 6"));
    assert_eq!(
        generated.position_label(6, Some(9_000), 8).as_deref(),
        Some("6 / 6"),
        "page 6 of 8 at offset 9 000 reads 6"
    );
    assert_eq!(
        generated.position_label(7, Some(9_000), 8).as_deref(),
        Some("6 / 6"),
        "the book's last screen page (notes after the last main page) reads the total"
    );
    assert_eq!(generated.position_label(7, Some(0), 8).as_deref(), Some("6 / 6"), "forced even at offset 0");
    // An unknown offset shows no label; screen mode and the publisher map
    // ignore generated pages.
    assert_eq!(generated.point_label(0, None), None);
    assert_eq!(generated.position_label(0, None, 8), None);
    let generated_screen = PageNumbering { mode: PageNumbers::Screen, ..generated };
    assert_eq!(generated_screen.point_label(0, Some(0)).as_deref(), Some("1"));
    assert_eq!(generated_screen.position_label(7, Some(9_000), 8).as_deref(), Some("8 / 8"));
    assert_eq!(PageNumbering { map: &map, ..generated }.position_label(7, Some(0), 25).as_deref(), Some("12–13 / 340"));
    // Label cleaning: trims "Page " / "p. " prefixes (including newlines/tabs),
    // collapses whitespace, drops control chars, cuts labels over 12 chars with
    // "…", and ignores overly long numeric totals.
    let messy = PageMap {
        entries: vec![
            PageMapEntry { label: "Page\n  12".into(), page: 0 },
            PageMapEntry { label: "p.\t13".into(), page: 0 },
            PageMapEntry { label: "Introduction to Part One".into(), page: 2 },
            PageMapEntry { label: "14\x00\n\t15".into(), page: 3 },
            PageMapEntry { label: "\x01 \n".into(), page: 4 },
            PageMapEntry { label: "Page\n340".into(), page: 5 },
        ],
    };
    assert_eq!(messy.point_label(PageNumbers::Book, 0).as_deref(), Some("12"));
    assert_eq!(messy.position_label(PageNumbers::Book, 0, 10).as_deref(), Some("12–13 / 340"));
    assert_eq!(messy.point_label(PageNumbers::Book, 2).as_deref(), Some("Introductio…"));
    assert_eq!(messy.position_label(PageNumbers::Book, 2, 10).as_deref(), Some("Introductio…"));
    assert_eq!(messy.point_label(PageNumbers::Book, 3).as_deref(), Some("14 15"));
    assert_eq!(messy.point_label(PageNumbers::Book, 4), None);
    let huge_total = PageMap {
        entries: vec![
            PageMapEntry { label: "1".into(), page: 0 },
            PageMapEntry { label: "9999999999999".into(), page: 1 },
        ],
    };
    assert_eq!(huge_total.total_label(), None);
    assert_eq!(huge_total.position_label(PageNumbers::Book, 0, 5).as_deref(), Some("1"));
    // Huge whitespace/control-char labels are bounded to the first 256 bytes
    // (at a UTF-8 char boundary), and cleaning is idempotent.
    let huge_ws = format!("{}42", " \t\x01\n".repeat(100_000));
    let non_ascii_boundary = format!("a{}", "é".repeat(200));
    let bounded = PageMap {
        entries: vec![
            PageMapEntry { label: huge_ws.clone(), page: 0 },
            PageMapEntry { label: non_ascii_boundary.clone(), page: 1 },
        ],
    };
    assert_eq!(bounded.point_label(PageNumbers::Book, 0), None);
    assert_eq!(bounded.total_label(), None);
    assert_eq!(bounded.point_label(PageNumbers::Book, 1).as_deref(), Some("aéééééééééé…"));
    for sample in ["Page 12", "Page Page 12", "\x00Page 12", "Introduction to Part One", &huge_ws, &non_ascii_boundary]
    {
        let once = clean_label(sample);
        assert_eq!(clean_label(&once), once, "clean_label must be idempotent for {sample:?}");
    }
}

/// `clean_label` runs at build and again at display, so it must be
/// idempotent. The token pool is weighted toward prefix fragments and control
/// chars, and `runs` raised, because a dropped control char that joins a
/// "Page "/"p. " prefix is a narrow shape ("Pa\x00ge 12").
#[tear_pbt::test(runs = 500)]
fn clean_label_is_idempotent_and_well_formed() {
    use tear_pbt::prelude::*;

    // Tokens chosen so prefix words, separators and control chars abut:
    // prefix stripping, whitespace collapsing and truncation all interact.
    // The pool is weighted toward the bug's ingredients — prefix fragments
    // ("Pa", "ge", "P", "AGE", "p") and control chars — because a control
    // char dropped after prefix stripping can reassemble a strippable prefix.
    let token = r#gen::frequency([
        (3, r#gen::constant_from(["Pa", "ge", "P", "AGE", "page", "Page"])),
        (3, r#gen::constant_from(["\x00", "\x01"])),
        (2, r#gen::constant_from([" ", "\t", "\n"])),
        (2, r#gen::constant_from(["p.", "p. ", "Page ", "12", "340", "iv"])),
        (1, r#gen::constant_from(["é", "🙂", "Introduction", "", "…", "a", ".", "aa"])),
    ]);
    let joined = r#gen::vec(token, 0..=6).map(|parts| parts.concat());
    // Occasionally a label longer than the 256-byte inspection bound.
    let huge =
        r#gen::vec(r#gen::constant_from(["é", "🙂", "Page ", "12", "\x00", " "]), 0..=160).map(|parts| parts.concat());
    let labels = r#gen::frequency([(9, joined), (1, huge)]);

    tear_pbt::property(labels, |cx, raw| {
        let _ = cx;
        let once = clean_label(&raw);
        // The documented contract.
        prop_assert_eq!(clean_label(&once), once, "clean_label not idempotent for {raw:?}");
        prop_assert!(once.chars().count() <= MAX_PAGE_LABEL_CHARS, "too long: {once:?} from {raw:?}");
        prop_assert!(!once.chars().any(char::is_control), "control char in {once:?} from {raw:?}");
        let trimmed = once.trim();
        prop_assert_eq!(trimmed, once.as_str(), "edge whitespace in {once:?} from {raw:?}");
        prop_assert!(!once.contains("  "), "multi-space run in {once:?} from {raw:?}");
    })
    // The minimal case the property found, checked on every run.
    .example("page\0 Pa".to_string())
    .check();
}

#[test]
fn font_packs_are_scanned_only_in_their_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let (verso, user) = (tmp.path().join("verso/fonts"), tmp.path().join("fonts"));
    for dir in [verso.join("serif"), verso.join("sans"), user.join("mine")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(verso.join("Literata-Regular.ttf"), b"").unwrap();
    let dirs = with_font_packs(&[verso.clone(), user.clone()], Some(&verso));
    assert_eq!(dirs, [verso.clone(), verso.join("sans"), verso.join("serif"), user.clone()]);
    assert_eq!(with_font_packs(&[verso.clone(), user.clone()], None), [verso, user]);
}

/// Uses the redistributable fixture; private books are exercised on device.
#[test]
fn opens_draws_and_relays_out_a_book() {
    let cache = std::env::temp_dir().join(format!("verso-engine-test-{}", std::process::id()));
    let paths = Paths { cache: Some(cache.clone()), ..Paths::for_device(&crate::store::test_paths(cache)) };
    let cache_dir = paths.cache.clone().unwrap();
    let worker_paths = paths.clone();
    let book = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures/reader.epub");
    let engine = CreEngine::new(paths, 300).expect("engine starts");
    let layout = Layout {
        width: 600,
        height: 800,
        margins: [40; 4],
        font_size: 30,
        shaping: TextShaping::Full,
        rtl: false,
        hanging_punctuation: true,
    };
    #[cfg(feature = "audio")]
    {
        // Text to crengine, which opens anything it doesn't know as text.
        let _audio = crate::library::format::AudioBooks::register();
        super::readaloud::checks(&engine, &layout);
        crate::storyteller::sync::tests::crengine_locator_round_trips(&engine, &layout);
        let audio = cache_dir.join("a.mp3");
        std::fs::create_dir_all(&cache_dir).unwrap();
        std::fs::write(&audio, "not a page").unwrap();
        assert!(engine.open(&audio, &layout, None).is_err());
    }
    let mut doc = engine.open(&book, &layout, None).expect("book opens");
    let pages = doc.page_count();
    assert!(pages > 10, "{pages} pages");

    doc.go_to_page(5);
    assert_eq!(doc.current_page(), 5);
    let mut buf = vec![255u8; 600 * 800];
    doc.draw(&mut buf, 600, false).unwrap();
    assert!(buf.iter().filter(|&&v| v < 128).count() > 1000, "page has no text");

    let position = doc.position().unwrap();
    let progress = doc.progress();
    assert!(!position.0.is_empty());
    let info = doc.page_info().unwrap();
    assert_eq!(info.page, 5);
    assert_eq!(info.position, position);
    assert_eq!(info.progress, progress);
    assert_eq!(info.offset, doc.text_offset());
    assert_eq!(info.has_images, doc.has_images());
    assert_eq!(info.links, doc.page_links(5));
    let toc = doc.toc().unwrap();
    assert!(!toc.is_empty());
    assert!(toc.windows(2).all(|w| w[0].page <= w[1].page));
    for entry in toc.iter().take(3) {
        doc.go_to_position(&entry.position).unwrap();
    }
    doc.go_to_position(&position).unwrap();
    assert_eq!(doc.current_page(), 5);
    let metadata = doc.metadata();
    assert!(!metadata.title.is_empty());
    assert!(!engine.fonts().is_empty());
    assert!(doc.go_to_position(&Position("/no-such-element[999]".into())).is_err());
    doc.set_typography(&Typography { size_pt: 19.2, ..Typography::default() }, 150, &PageLayout::default(), None)
        .unwrap();
    assert!(doc.page_count() > pages, "a bigger font should need more pages");
    doc.go_to_position(&position).unwrap();
    let typography = Typography { size_pt: 12.0, alignment: Alignment::Left, ..Typography::default() };
    doc.set_typography(&typography, 150, &PageLayout::default(), None).unwrap();
    doc.go_to_position(&position).unwrap();
    assert!(doc.progress().abs_diff(progress) < 100, "position should preserve text progress");
    doc.draw(&mut buf, 600, false).unwrap();
    let left = buf.clone();
    let base = Typography { alignment: Alignment::Book, ..typography };
    doc.set_typography(&base, 150, &PageLayout::default(), None).unwrap();
    doc.draw(&mut buf, 600, false).unwrap();
    assert_ne!(left, buf, "alignment changes rendering");
    // Every other text setting reaches the engine; contrast only redraws,
    // set on its own.
    let justified = buf.clone();
    let page_count = doc.page_count();
    for changed in [
        Typography { weight: 550, ..base.clone() },
        Typography { contrast: 8, ..base.clone() },
        Typography { line_spacing: 150, ..base.clone() },
        Typography { word_spacing: 150, ..base.clone() },
        Typography { paragraphs: Paragraphs::Spaced, ..base.clone() },
        Typography { paragraphs: Paragraphs::Spaced, spaced_indent: true, ..base.clone() },
        Typography { hyphenate: false, ..base.clone() },
    ] {
        if changed.contrast != 0 {
            doc.set_contrast(changed.contrast);
        } else {
            doc.set_typography(&changed, 150, &PageLayout::default(), None).unwrap();
        }
        doc.go_to_position(&position).unwrap();
        doc.draw(&mut buf, 600, false).unwrap();
        assert_ne!(justified, buf, "{changed:?} changes the page");
        if changed.contrast != 0 {
            assert_eq!(doc.page_count(), page_count, "contrast keeps the layout");
            let ink = |b: &[u8]| b.iter().map(|&g| 255 - g as u64).sum::<u64>();
            assert!(ink(&buf) > ink(&justified), "more contrast is darker");
        }
        doc.set_typography(&base, 150, &PageLayout::default(), None).unwrap();
    }
    doc.go_to_position(&position).unwrap();
    doc.draw(&mut buf, 600, false).unwrap();
    assert_eq!(justified, buf, "settings back as they were draw the same page");
    drop(doc);
    // Hanging punctuation is set when a book opens.
    let mut hanging = engine
        .open(&book, &Layout { hanging_punctuation: false, ..layout.clone() }, Some((&base, &PageLayout::default())))
        .unwrap();
    let mut hung = engine.open(&book, &layout, Some((&base, &PageLayout::default()))).unwrap();
    let (mut a, mut b) = (vec![255u8; 600 * 800], vec![255u8; 600 * 800]);
    hanging.go_to_page(5);
    hung.go_to_page(5);
    hanging.draw(&mut a, 600, false).unwrap();
    hung.draw(&mut b, 600, false).unwrap();
    assert_ne!(a, b, "punctuation hangs into the margin");
    drop((hanging, hung));
    // This book has no CSS of its own; the dictionary fixture's sets margins and line height.
    let styled = book.with_file_name("dictionary-words.epub");
    let mut other = engine.open(&styled, &layout, Some((&base, &PageLayout::default()))).unwrap();
    other.draw(&mut buf, 600, false).unwrap();
    let with_styles = buf.clone();
    for changed in
        [Typography { book_styles: false, ..base.clone() }, Typography { book_line_spacing: false, ..base.clone() }]
    {
        other.set_typography(&changed, 150, &PageLayout::default(), None).unwrap();
        other.draw(&mut buf, 600, false).unwrap();
        assert_ne!(with_styles, buf, "{changed:?} changes the page");
    }
    drop(other);
    let mut reopened = engine.open(&book, &layout, None).unwrap();
    // A saved position keeps its saved progress; other pages are counted.
    reopened.remember_progress(position.clone(), 4321);
    reopened.go_to_position(&position).unwrap();
    let saved_info = reopened.page_info().unwrap();
    assert_eq!(saved_info.page, 5);
    assert_eq!(saved_info.position, position);
    assert_eq!(saved_info.progress, 4321);
    assert_eq!(saved_info.offset, None, "page_info doesn't count text on saved page");
    assert_eq!(reopened.current_page(), 5);
    assert_eq!(reopened.progress(), 4321);
    assert_eq!(reopened.text_offset(), None, "the saved page isn't counted on open");
    reopened.go_to_page(6);
    let next_info = reopened.page_info().unwrap();
    assert!(next_info.progress.abs_diff(progress) < 1000, "other pages are counted");
    let six = next_info.offset.expect("counted pages have an offset");
    assert_eq!(reopened.progress(), next_info.progress);
    assert_eq!(reopened.text_offset(), Some(six));
    reopened.go_to_page(7);
    assert!(reopened.text_offset().unwrap() > six, "offsets grow page by page");
    // Chapter starts: in order, within the book, independent of layout.
    let toc = reopened.toc().unwrap();
    let positions: Vec<_> = toc.iter().map(|e| e.position.clone()).collect();
    let (starts, length) = reopened.text_offsets(&positions).unwrap();
    let starts: Vec<u64> = starts.into_iter().map(|s| s.expect("TOC entries are in the text")).collect();
    assert!(starts.windows(2).all(|w| w[0] <= w[1]), "{starts:?}");
    assert!(starts.iter().all(|&s| s <= length));
    reopened
        .set_typography(&Typography { size_pt: 19.2, ..Typography::default() }, 150, &PageLayout::default(), None)
        .unwrap();
    assert_eq!(reopened.text_offsets(&positions).unwrap(), (starts.into_iter().map(Some).collect(), length));
    reopened.go_to_page(0);
    assert_eq!(reopened.progress(), 0, "the first page is the start");
    assert_eq!(reopened.text_offset(), Some(0));
    drop(reopened);
    selection_checks(&engine, &layout);
    lookup_context_checks(&engine, &layout);
    search_checks(&engine, &layout);
    footnote_checks(&engine, &layout);
    hidden_ranges_checks(&engine, &layout);
    missing_mimetype_checks(&engine, &layout, &book, pages);
    color_draw_checks(&engine, &layout);
    theme_color_checks(&engine, &layout);
    book_style_checks(&engine, &layout);
    book_margin_checks(&engine, &layout);
    small_caps_and_blend_checks(&engine, &layout);
    missing_glyph_checks(&engine, &layout);
    image_scaling_checks(&engine, &layout);
    viewer_image_checks(&engine, &layout);
    bookmark_checks(&engine, &layout, &book);
    textless_bookmark_checks(&engine, &layout);
    alignment_checks(&engine, &layout);
    hyphenation_override_checks(&engine, &layout);
    two_page_gutter_checks(&engine, &layout);
    rtl_checks(&engine, &layout, &cache_dir);
    position_checks(&engine, &layout, &book);
    page_map_checks(&engine, &layout, &book);
    markdown_checks(&engine, &layout, &cache_dir).unwrap();
    fb2_txt_checks(&engine, &layout, &cache_dir).unwrap();
    toc_checks(&engine, &layout).unwrap();
    partial_layout_checks(&engine, &layout);
    cache_eviction_checks(&engine, &cache_dir, &layout);
    cache_overflow_checks(&engine, &cache_dir, &layout);
    huge_epub_checks(&engine, &cache_dir, &layout);
    font_list_checks();
    // crengine is one per process: the book thread takes this one.
    preview_protocol_checks(engine, worker_paths, &layout);
}

/// A font that failed to register is left out of the font list, so the next
/// start opens it again; an entry without faces, from an older list, too.
fn font_list_checks() {
    use crengine::{FONT_LIST_VERSION, FontFile, FontList, register_fonts};
    let dir = tempfile::tempdir().unwrap();
    let font = dir.path().join("ipa.ttf");
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/NotoSans-IPA.ttf");
    std::fs::copy(fixture, &font).unwrap();
    std::fs::write(dir.path().join("broken.ttf"), b"not a font").unwrap();
    let meta = std::fs::metadata(&font).unwrap();
    let modified_ns = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
    let list = dir.path().join("fonts.list");
    let failed = FontFile { path: font.clone(), len: meta.len(), modified_ns, faces: String::new() };
    let old = FontList { version: FONT_LIST_VERSION, files: vec![failed] };
    std::fs::write(&list, serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(
        register_fonts(&[dir.path().to_owned()], &[], Some(&list)).unwrap(),
        (1, 0),
        "opened, not from the list"
    );
    let new: FontList = serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
    let listed: Vec<_> = new.files.iter().map(|f| (f.path.as_path(), f.faces.is_empty())).collect();
    assert_eq!(listed, [(font.as_path(), false)], "the broken file isn't listed");

    // Explicit files register by exact path even outside the scanned folders,
    // including a file the folder scan would skip by its extension.
    let outside = tempfile::tempdir().unwrap();
    let explicit = outside.path().join("collection.ttc");
    let serif =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/font-packs/serif/Charis-Regular.ttf");
    std::fs::copy(serif, &explicit).unwrap();
    let explicit_list = outside.path().join("fonts.list");
    assert_eq!(register_fonts(&[], std::slice::from_ref(&explicit), Some(&explicit_list)).unwrap(), (1, 0));
    let saved: FontList = serde_json::from_slice(&std::fs::read(&explicit_list).unwrap()).unwrap();
    let paths: Vec<_> = saved.files.iter().map(|f| f.path.as_path()).collect();
    assert_eq!(paths, [explicit.as_path()]);
}

/// With a tiny cache limit, background prelayout (`keep_cache_top`) leaves the
/// reader's MRU index 0 `.cr3` intact across other books and `reload_cache()`'s
/// `reserve(0)`, whereas a normal open displaces and evicts it.
fn cache_eviction_checks(engine: &CreEngine, original_cache: &std::path::Path, layout: &Layout) {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let cr3_names = |dir: &std::path::Path| -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension().and_then(|s| s.to_str()) == Some("cr3"))
                    .then(|| p.file_name().unwrap().to_string_lossy().into_owned())
            })
            .collect();
        names.sort();
        names
    };
    let book_a = dir.path().join("reader_book.epub");
    let book_b = dir.path().join("other_one.epub");
    let book_c = dir.path().join("other_two.epub");
    for (p, seed) in [(&book_a, 1usize), (&book_b, 2), (&book_c, 3)] {
        let sections: Vec<String> = (0..8).map(|i| chapter(seed * 10 + i, 20)).collect();
        write_sections_epub(p, &sections);
    }

    engine.set_cache_for_test(&cache, 1024).unwrap();
    let mut doc = engine.open(&book_a, layout, None).unwrap();
    doc.save_cache().unwrap();
    drop(doc);
    let after_a = cr3_names(&cache);
    assert_eq!(after_a.len(), 1, "book_a should be cached: {after_a:?}");
    let a_cr3 = after_a[0].clone();

    // Prelayout saves other books with MRU index 0 pinned.
    engine.keep_cache_top(true);
    for p in [&book_b, &book_c] {
        let mut doc = engine.open(p, layout, None).unwrap();
        doc.save_cache().unwrap();
    }
    assert!(cr3_names(&cache).contains(&a_cr3), "prelayout must keep MRU index 0");

    // Reader's before_open reloads the cache index (reserve(0)): index 0 survives.
    engine.keep_cache_top(false);
    engine.reload_cache().unwrap();
    assert_eq!(cr3_names(&cache), vec![a_cr3.clone()], "reload_cache reserve(0) keeps MRU index 0 and evicts others");

    // Without keep_cache_top, opening another book displaces index 0 and evicts book_a.
    let mut doc = engine.open(&book_b, layout, None).unwrap();
    doc.save_cache().unwrap();
    drop(doc);
    engine.reload_cache().unwrap();
    let final_cr3 = cr3_names(&cache);
    assert_eq!(final_cr3.len(), 1);
    assert_ne!(final_cr3[0], a_cr3, "tiny cache limit should evict displaced book_a");

    // Restore the test suite's cache before preview_protocol_checks.
    engine.set_cache_for_test(original_cache, 64 << 20).unwrap();
}

/// A book past crengine's in-memory storage limits (a huge FB2, GitHub #40;
/// here the limits are scaled down) reopens with its cached layout.
fn cache_overflow_checks(engine: &CreEngine, original_cache: &std::path::Path, layout: &Layout) {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("overflowing.epub");
    let sections: Vec<String> = (0..8).map(|i| chapter(i, 40)).collect();
    write_sections_epub(&book, &sections);
    engine.set_cache_for_test(&dir.path().join("cache"), 64 << 20).unwrap();
    engine.set_storage_factor_for_test(0.01);
    let mut first = engine.open(&book, layout, None).unwrap();
    first.save_cache().unwrap();
    let (first_cached, pages) = (first.stats.layout_cached, first.page_count());
    drop(first);
    let mut again = engine.open(&book, layout, None).unwrap();
    let (cached, again_pages) = (again.stats.layout_cached, again.page_count());
    drop(again);
    engine.set_storage_factor_for_test(1.0);
    engine.set_cache_for_test(original_cache, 64 << 20).unwrap();
    assert!(!first_cached, "the first open lays the book out");
    assert!(cached, "the reopen lays the book out again");
    assert_eq!(again_pages, pages);
}

/// Writes an EPUB to `to` with the files of the one at `from` and, after the
/// first, `audio` bytes of stored audio, which take no space on the disk. The
/// audio's checksum is `crc`, whatever its bytes.
fn write_huge_epub(from: &std::path::Path, to: &std::path::Path, audio: u64, crc: u32) {
    use std::io::{Read, Seek, SeekFrom, Write};
    const MAX: u64 = u32::MAX as u64;
    let short = |n: u64| (n.min(MAX) as u32).to_le_bytes();
    // The sizes and offsets a 32-bit field can't hold, in ZIP64's order.
    let long = |fields: &[u64]| {
        let data: Vec<u8> = fields.iter().filter(|&&n| n >= MAX).flat_map(|n| n.to_le_bytes()).collect();
        if data.is_empty() { data } else { [&[1, 0, data.len() as u8, 0][..], &data].concat() }
    };
    let mut zip = zip::ZipArchive::new(std::fs::File::open(from).unwrap()).unwrap();
    let mut files: Vec<(String, u32, u64, Vec<u8>)> = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        files.push((file.name().unwrap().into_owned(), file.crc32(), file.size(), bytes));
    }
    files.insert(1, ("OEBPS/audio.mp3".into(), crc, audio, Vec::new()));

    let mut out = crate::disk::testing::sparse_file(to);
    let mut directory = Vec::new();
    for (name, crc, size, bytes) in &files {
        let at = out.stream_position().unwrap();
        // Version, flags, method (stored), time and date.
        let common = [&[45, 0, 0, 0, 0, 0, 0, 0, 33, 0][..], &crc.to_le_bytes(), &short(*size), &short(*size)].concat();
        let (name_len, extra) = ((name.len() as u16).to_le_bytes(), long(&[*size, *size]));
        let head = [b"PK\x03\x04", &common[..], &name_len, &(extra.len() as u16).to_le_bytes()].concat();
        out.write_all(&[&head, name.as_bytes(), &extra, bytes].concat()).unwrap();
        out.seek(SeekFrom::Current((size - bytes.len() as u64) as i64)).unwrap();
        let extra = long(&[*size, *size, at]);
        directory.extend([b"PK\x01\x02\x2d\0", &common[..], &name_len, &(extra.len() as u16).to_le_bytes()].concat());
        // No comment, disk or attributes.
        directory.extend([&[0; 10][..], &short(at), name.as_bytes(), &extra].concat());
    }
    let (at, count) = (out.stream_position().unwrap(), files.len() as u64);
    let size = directory.len() as u64;
    out.write_all(&directory).unwrap();
    if at >= MAX {
        let fields = [count, count, size, at].map(u64::to_le_bytes).concat();
        let record = [b"PK\x06\x06", &44u64.to_le_bytes()[..], &[45, 0, 45, 0], &[0; 8], &fields].concat();
        let locator = [b"PK\x06\x07", &[0; 4][..], &(at + size).to_le_bytes(), &[1, 0, 0, 0]].concat();
        out.write_all(&[record, locator].concat()).unwrap();
    }
    let count = (count as u16).to_le_bytes();
    out.write_all(&[b"PK\x05\x06", &[0; 4][..], &count, &count, &short(size), &short(at), &[0; 2]].concat()).unwrap();
}

/// A readaloud over 2 GB, and one over 4 GB with ZIP64 records, opens like any
/// book, by path or linked: again with its cached layout, without one once it
/// changed, and without pushing other books out of the cache. A 32-bit build
/// refuses both.
fn huge_epub_checks(engine: &CreEngine, original_cache: &std::path::Path, layout: &Layout) {
    use crate::library::source;
    let dir = tempfile::tempdir().unwrap();
    let (small, huge) = (dir.path().join("small.epub"), dir.path().join("huge.epub"));
    let sections: Vec<String> = (0..8).map(|i| chapter(i, 20)).collect();
    write_sections_epub(&small, &sections);
    engine.set_cache_for_test(&dir.path().join("cache"), 64 << 20).unwrap();
    let open = |path: &std::path::Path| {
        let mut doc = engine.open(path, layout, None).unwrap();
        doc.save_cache().unwrap();
        (doc.page_count(), doc.stats.layout_cached)
    };
    let (pages, _) = open(&small);
    struct Linked(std::path::PathBuf);
    impl source::Opener for Linked {
        fn open(&self, _: &std::path::Path) -> std::io::Result<std::fs::File> {
            std::fs::File::open(&self.0)
        }
        fn check(&self, _: &std::path::Path, _: &std::fs::File, _: u64, _: bool) -> std::io::Result<()> {
            Ok(())
        }
        fn stamp(&self, _: &std::path::Path) -> std::io::Result<crate::library::Stamp> {
            Ok(Default::default())
        }
    }
    let shelf = std::path::Path::new(source::ROOT).join("huge-epub-checks");
    let _registered = source::register(shelf.clone(), std::sync::Arc::new(Linked(huge.clone()))).unwrap();
    let linked = shelf.join("0/linked.epub");
    // Windows' engines take no descriptors, so no linked books.
    for path in if cfg!(windows) { vec![&huge] } else { vec![&huge, &linked] } {
        for audio in [3 << 30, 5 << 30] {
            let what = format!("{audio} bytes at {}", path.display());
            write_huge_epub(&small, &huge, audio, 1);
            if cfg!(target_pointer_width = "32") {
                assert!(engine.open(path, layout, None).is_err(), "{what}");
                continue;
            }
            assert_eq!(open(path), (pages, false), "{what}");
            assert_eq!(open(path), (pages, true), "{what}, again");
            write_huge_epub(&small, &huge, audio, 2);
            assert_eq!(open(path), (pages, false), "{what}, changed");
            assert_eq!(open(&small), (pages, true), "the other book after {what}");
        }
    }
    engine.set_cache_for_test(original_cache, 64 << 20).unwrap();
}

#[test]
fn cache_limit_caps_at_256_mib_and_quarter_of_free_space() {
    use super::crengine::cache_limit_for;
    assert_eq!(cache_limit_for(Some(4 << 30)), 256 << 20);
    assert_eq!(cache_limit_for(Some(1 << 30)), 256 << 20);
    assert_eq!(cache_limit_for(Some(512 << 20)), 128 << 20);
    assert_eq!(cache_limit_for(Some(100 << 20)), 25 << 20);
    assert_eq!(cache_limit_for(Some(0)), 0);
    assert_eq!(cache_limit_for(None), 64 << 20);
}

/// A generated EPUB with one spine section per entry of `sections`.
fn write_sections_epub(path: &std::path::Path, sections: &[String]) {
    use std::io::Write;
    let mut out = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    // Stored: crengine caches only files of 30 KB or more.
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    out.start_file("mimetype", opts).unwrap();
    out.write_all(b"application/epub+zip").unwrap();
    out.start_file("META-INF/container.xml", opts).unwrap();
    out.write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
    let items: String = (0..sections.len())
        .map(|i| format!(r#"<item id="s{i}" href="s{i}.xhtml" media-type="application/xhtml+xml"/>"#))
        .collect();
    let spine: String = (0..sections.len()).map(|i| format!(r#"<itemref idref="s{i}"/>"#)).collect();
    out.start_file("content.opf", opts).unwrap();
    write!(out, r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Sections</dc:title></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#).unwrap();
    for (i, body) in sections.iter().enumerate() {
        out.start_file(format!("s{i}.xhtml"), opts).unwrap();
        write!(out, r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>S{i}</title></head><body>{body}</body></html>"#).unwrap();
    }
    out.finish().unwrap();
}

/// A chapter of `paragraphs` varied paragraphs.
fn chapter(n: usize, paragraphs: usize) -> String {
    let words = ["river", "lantern", "harbour", "quietly", "morning", "stone", "letter", "window", "silver", "orchard"];
    let mut html = format!("<h1>Chapter {n}</h1>");
    for p in 0..paragraphs {
        html.push_str("<p>");
        for w in 0..30 + (p * 17 + n * 5) % 60 {
            html.push_str(words[(w * 7 + p + n) % words.len()]);
            html.push(' ');
        }
        html.push_str("</p>");
    }
    html
}

/// The ids of the annotations painted on `page`.
fn marked(doc: &mut CreDocument, page: usize) -> Vec<usize> {
    doc.annotation_page(page).into_iter().map(|(id, _)| id).collect()
}

fn search_all(doc: &mut CreDocument, query: &str, budget: std::time::Duration) -> (Vec<SearchHit>, usize) {
    doc.search_start(query).unwrap();
    let (mut hits, mut steps) = (Vec::new(), 0);
    loop {
        let batch = doc.search_step(budget).unwrap();
        steps += 1;
        assert!(batch.searched_pages <= batch.pages);
        hits.extend(batch.hits);
        if batch.status != SearchStatus::Searching {
            assert_eq!(batch.status, SearchStatus::Finished);
            assert_eq!(batch.searched_pages, batch.pages);
            return (hits, steps);
        }
        assert!(steps < 10_000, "search must finish");
    }
}

/// A generated EPUB 2 with one spine section per entry of `sections` and
/// `ncx` (navPoints) as its contents.
fn write_ncx_epub(path: &std::path::Path, sections: &[String], ncx: &str) {
    use std::io::Write;
    let mut out = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    out.start_file("mimetype", opts).unwrap();
    out.write_all(b"application/epub+zip").unwrap();
    out.start_file("META-INF/container.xml", opts).unwrap();
    out.write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
    let items: String = (0..sections.len())
        .map(|i| format!(r#"<item id="s{i}" href="s{i}.xhtml" media-type="application/xhtml+xml"/>"#))
        .collect();
    let spine: String = (0..sections.len()).map(|i| format!(r#"<itemref idref="s{i}"/>"#)).collect();
    out.start_file("content.opf", opts).unwrap();
    write!(out, r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Contents</dc:title></metadata><manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>{items}</manifest><spine toc="ncx">{spine}</spine></package>"#).unwrap();
    out.start_file("toc.ncx", opts).unwrap();
    write!(out, r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/><docTitle><text>Contents</text></docTitle><navMap>{ncx}</navMap></ncx>"#).unwrap();
    for (i, body) in sections.iter().enumerate() {
        out.start_file(format!("s{i}.xhtml"), opts).unwrap();
        write!(out, r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>S{i}</title></head><body>{body}</body></html>"#).unwrap();
    }
    out.finish().unwrap();
}

#[test]
fn size_and_contrast_step_coarser_past_their_fine_range() {
    let s = Typography::SIZE_HALF_PT;
    let up: Vec<_> = std::iter::successors(Some(44), |&v| Some(s.next(v, true)).filter(|&n| n != v)).collect();
    assert_eq!(
        up,
        [
            44, 45, 46, 47, 48, 50, 52, 54, 56, 58, 60, 62, 64, 66, 68, 70, 72, 74, 76, 78, 80, 82, 84, 86, 88, 90, 92,
            94, 96
        ]
    );
    assert_eq!((s.next(50, false), s.next(48, false), s.next(12, false)), (48, 47, 12));
    let c = Typography::CONTRAST;
    let up: Vec<_> = std::iter::successors(Some(14), |&v| Some(c.next(v, true)).filter(|&n| n != v)).collect();
    assert_eq!(up, [14, 15, 16, 22, 28, 34]);
    let down: Vec<_> =
        std::iter::successors(Some(34), |&v| Some(c.next(v, false)).filter(|&n| n != v)).take(6).collect();
    assert_eq!(down, [34, 28, 22, 16, 15, 14]);
}

#[test]
fn normalize_page_text_preserves_paragraphs_strips_soft_hyphens_and_bounds() {
    let raw = "  First\u{AD}line  \r\n\r\n  Second line  \nThird line  ";
    let (text, truncated) = super::normalize_page_text(raw, 100);
    assert_eq!(text, "Firstline\nSecond line\nThird line");
    assert!(!truncated);

    let (bounded, truncated) = super::normalize_page_text(raw, 21);
    assert_eq!(bounded, "Firstline\nSecond line");
    assert!(truncated);

    let (clipped, truncated) = super::normalize_page_text("abcdefghij", 5);
    assert_eq!(clipped, "abcde");
    assert!(truncated);
}
