//! Tests for the reader's annotation state, the Notes view and its note
//! editor.

use super::*;
use verso_core::annotations::{Collection, worker};
use verso_core::document::thread::{Command, Resolved};
use verso_core::document::{GeneratedPages, PageMap};
use verso_core::reader::annotations::testing::{entry, ready, with_bookmarks};
#[test]
fn the_import_summary_counts_by_kind_and_says_what_is_left_out() {
    let counts = ImportCounts {
        highlights: 1,
        unresolved_highlights: 1,
        bookmarks: 1,
        unresolved_bookmarks: 1,
        duplicates: 4,
        unsupported: 1,
    };
    let l10n = L10n::default();
    let summary = import_summary(&counts, l10n);
    assert!(summary.starts_with("New: 1 highlight, 1 bookmark · 4 already imported · 2 unresolved · 1 unsupported"));
    assert!(summary.contains("imported without a page") && summary.contains("are left out"));
    assert!(!import_summary(&ImportCounts { bookmarks: 1, ..Default::default() }, l10n).contains("left out"));
}
#[test]
fn koreader_import_prefills_the_books_own_sidecar() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1072, 1448);
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let dir = std::env::temp_dir().join(format!("verso-koreader-prefill-{}", std::process::id()));
    let store = crate::app_store::Store::at(dir.clone());
    let prefill_for = |name: &str| {
        let mut book = verso_core::library::selection_tests::book(0);
        book.path = format!("/books/{name}").into();
        let mut state = ready(&[]);
        state.service = Some(verso_core::annotations::worker::Worker::new(
            store.core().clone(),
            book,
            verso_core::device::Waker::new(|| {}),
            None,
        ));
        let view = View::new(&t, screen, &state, empty, None, None, &[], false, L10n::default());
        let value = view.field.value().to_owned();
        drop(view);
        value
    };
    assert_eq!(prefill_for("Book.epub"), "/books/Book.sdr/metadata.epub.lua");
    assert_eq!(prefill_for("Book.fb2"), "/books/Book.sdr/metadata.fb2.lua");
    let _ = std::fs::remove_dir_all(dir);
}
#[test]
fn notes_targets_follow_their_records_past_a_removal_and_a_removed_one_closes() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1072, 1448);
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let state = ready(&["a", "lost", "b", "c"]);
    let removed = [1];
    let l10n = L10n::default();
    let mut detail = View::new(&t, screen, &state, empty, None, None, &[], false, l10n);
    detail.detail(3);
    detail.records_removed(&removed, &t);
    assert!(matches!(detail.mode, Mode::Detail(2)), "still \"c\"");
    let mut note = View::new(&t, screen, &state, empty, None, None, &[], false, l10n);
    note.edit_note(NoteTarget::Existing(2), &state, &t);
    note.records_removed(&removed, &t);
    assert!(matches!(note.mode, Mode::Note(NoteTarget::Existing(1))), "Save writes to \"b\"");
    note.edit_note(NoteTarget::Existing(1), &state, &t);
    note.records_removed(&[1], &t);
    assert!(matches!(note.mode, Mode::List) && !note.keyboard.visible, "its record is gone");
    let mut subset = View::new(&t, screen, &state, empty, Some(vec![0, 1, 3]), None, &[], false, l10n);
    subset.records_removed(&removed, &t);
    assert_eq!(subset.ids, vec![0, 2]);
}
#[test]
fn a_held_tap_on_a_notes_row_is_dropped_when_the_rows_reorder_under_it() {
    let t = Theme::for_dpi(300);
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    // Still locating: saved order. Resolved: "b" comes first.
    let mut state = ready(&["a", "b"]);
    state.resolving = true;
    let mut view = View::new(&t, Rect::new(0, 0, 1072, 1448), &state, empty, None, None, &[], false, L10n::default());
    let p = view.list.row_rect(0).center();
    let held = |view: &mut View, state: &State| {
        view.gesture(&Gesture::Down(p), state, empty, &t, false);
        view.refresh_keep(state, empty);
        view.gesture(&Gesture::Tap(p), state, empty, &t, false);
        let opened = matches!(view.mode, Mode::Detail(_));
        view.mode = Mode::List;
        opened
    };
    assert!(held(&mut view, &state), "an unchanged refresh keeps the tap");
    state.resolving = false;
    state.resolved = [(1, 2), (0, 5)]
        .into_iter()
        .map(|(index, page)| Resolved { index, page: Some(page), last: page, offset: None })
        .collect();
    view.gesture(&Gesture::Down(p), &state, empty, &t, false);
    view.refresh_keep(&state, empty);
    assert_eq!(view.ids, vec![1, 0]);
    view.gesture(&Gesture::Tap(p), &state, empty, &t, false);
    assert!(matches!(view.mode, Mode::List), "no entry opens");
}
#[test]
fn the_note_editor_saves_on_submit_hides_its_keyboard_and_fits_short_screens() {
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    let mut state = ready(&["first"]);
    state.collection.records[0].note = Some("Old\nnote".into());
    let mut text = TextRenderer::new();
    let mut icons = IconRenderer::default();
    let t = Theme::for_dpi(300);
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    for (w, h) in [(1072, 1448), (1448, 1072), (1272, 1696), (1696, 1272)] {
        let screen = Rect::new(0, 0, w, h);
        let mut view = View::new(&t, screen, &state, empty, None, None, &[], false, L10n::default());
        view.detail(0);
        view.edit_note(NoteTarget::Existing(0), &state, &t);
        let mut canvas = Canvas::new(w as u32, h as u32);
        view.draw(&mut DrawCx::english(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()), &state, empty, false);
        let area = view.note.rect();
        assert!(area.h >= 3 * t.body.line_height() as i32, "{w}x{h}: room to type");
        assert!(area.bottom() <= view.keyboard.rect().y, "{w}x{h}: above the keyboard");
        view.input(&TextInput::Dismiss);
        view.draw(&mut DrawCx::english(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()), &state, empty, false);
        assert!(view.note.rect().bottom() <= view.save_note.rect().y, "{w}x{h}");
        assert!(view.save_note.rect().h >= t.target, "{w}x{h}");
    }
    // The flow, once.
    let mut view = View::new(&t, Rect::new(0, 0, 1072, 1448), &state, empty, None, None, &[], false, L10n::default());
    view.detail(0);
    view.edit_note(NoteTarget::Existing(0), &state, &t);
    assert!(view.editing_note() && view.keyboard.visible);
    assert_eq!(view.note.value(), "Old\nnote", "existing text (with its break) is editable");
    assert!(matches!(view.input(&TextInput::Insert(" more".into())), (true, None)));
    assert!(matches!(view.input(&TextInput::Dismiss), (true, None)));
    assert!(!view.keyboard.visible && view.editing_note(), "Hide keeps the editor");
    assert!(matches!(view.input(&TextInput::Insert("x".into())), (false, None)), "unfocused");
    view.focus_note(true, &t);
    match view.input(&TextInput::Submit) {
        (true, Some(Event::SaveNote(NoteTarget::Existing(0), text))) => assert_eq!(text, "Old\nnote more"),
        _ => panic!("Submit saves"),
    }
    view.close_note(&t);
    assert!(!view.editing_note() && !view.keyboard.visible);
}
#[test]
fn the_notes_list_mixes_kinds_in_reading_order_filters_them_and_opens_near_the_page() {
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    let state = with_bookmarks();
    let (mut text, mut icons) = (TextRenderer::new(), IconRenderer::default());
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    // 6" screens in both orientations, and the 300 dpi presets.
    for (w, h, dpi) in [(600, 800, 167), (800, 600, 167), (1072, 1448, 300), (1696, 1272, 300)] {
        let t = Theme::for_dpi(dpi);
        let screen = Rect::new(0, 0, w, h);
        let l10n = L10n::default();
        let mut view = View::new(&t, screen, &state, empty, None, Some(6), &[], false, l10n);
        assert_eq!(view.ids, vec![0, 1, 3, 4, 2], "{w}x{h}: reading order, both kinds");
        assert!(view.import.rect().bottom() < view.filter.rect().y, "{w}x{h}");
        assert!(view.filter.rect().bottom() < view.list_rect.y, "{w}x{h}");
        assert!(view.list_rect.bottom() < view.pager.rect().y, "{w}x{h}");
        let per_page = view.list.paging().range(0).len();
        assert!(per_page >= 2, "{w}x{h}: {per_page} rows a page");
        // Opens on the pager page with the last entry on or before p. 7
        // (page 6), the highlight that follows the page's bookmarks.
        assert_eq!(view.pager.page, view.list.paging().page_of(4), "{w}x{h}");
        let mut canvas = Canvas::new(w as u32, h as u32);
        view.draw(&mut DrawCx::english(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()), &state, empty, false);
        assert_eq!(
            View::new(&t, screen, &state, empty, None, Some(0), &[], false, l10n).pager.page,
            0,
            "before every entry"
        );
        // Opened while the entries were still being located.
        let mut located = with_bookmarks();
        let resolved = std::mem::take(&mut located.resolved);
        let mut early = View::new(&t, screen, &located, empty, None, Some(6), &[], false, l10n);
        located.resolved = resolved;
        early.refresh_keep(&located, empty);
        assert_eq!(early.pager.page, early.list.paging().page_of(4), "{w}x{h}: placed once located");
    }
    let t = Theme::for_dpi(300);
    let l10n = L10n::default();
    let mut view = View::new(&t, Rect::new(0, 0, 1072, 1448), &state, empty, None, None, &[], false, l10n);
    let rows = &view.list.rows;
    assert_eq!((rows[0].icon, rows[1].icon), (Some(Icon::Highlighter), Some(Icon::BookmarkFilled)));
    assert_eq!(rows[0].label, "Quote h0");
    assert_eq!(rows[1].label, "Quote b0…", "a bookmark shows its opening words");
    assert_eq!(rows[1].sub.as_deref(), Some("Chapter · p. 5"));
    // Screen mode: a page map appends `(book <label>)`.
    // Book mode: shows the first book label (`p. 12`), or omits it before the first marker.
    let pub_map = PageMap {
        entries: vec![
            verso_core::document::PageMapEntry { label: "12".into(), page: 4 },
            verso_core::document::PageMapEntry { label: "13".into(), page: 4 },
        ],
    };
    let pub_screen = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &pub_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let pub_view = View::new(&t, Rect::new(0, 0, 1072, 1448), &state, pub_screen, None, None, &[], false, l10n);
    assert_eq!(pub_view.list.rows[0].sub.as_deref(), Some("Chapter · p. 3"), "before first marker");
    assert_eq!(pub_view.list.rows[1].sub.as_deref(), Some("Chapter · p. 5 (book 12–13)"));
    let pub_book = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &pub_map,
        mode: PageNumbers::Book,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let mut book_view = View::new(&t, Rect::new(0, 0, 1072, 1448), &state, pub_book, None, None, &[], false, l10n);
    assert_eq!(book_view.list.rows[0].sub.as_deref(), Some("Chapter"), "before first marker in book mode");
    assert_eq!(book_view.list.rows[1].sub.as_deref(), Some("Chapter · p. 12"));
    // Refreshing while reading page 2 of a detail view must not clamp pager to the 1-page list.
    book_view.detail(1);
    book_view.pager.set(1, 2);
    book_view.refresh_keep(&state, pub_book);
    assert_eq!(book_view.pager.page, 1, "detail page survives refresh");
    // No chapter + before first marker in Book mode: omit empty sub and leading newline in detail.
    let mut no_chapter = with_bookmarks();
    no_chapter.collection.records[0].chapter.clear();
    let mut bare_view = View::new(&t, Rect::new(0, 0, 1072, 1448), &no_chapter, pub_book, None, None, &[], false, l10n);
    assert_eq!(bare_view.list.rows[0].sub, None);
    bare_view.detail(0);
    let mut canvas = Canvas::new(1072, 1448);
    bare_view.draw(
        &mut DrawCx::english(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()),
        &no_chapter,
        pub_book,
        false,
    );
    assert!(!bare_view.detail_pages[0].starts_with('\n'), "no blank leading line: {:?}", bare_view.detail_pages[0]);
    // The filter, from its segments' taps.
    let tap = |view: &mut View, segment: usize| {
        let r = view.filter.rect();
        let p = verso_core::geom::Point::new(r.x + r.w * (2 * segment as i32 + 1) / 6, r.center().y);
        view.gesture(&Gesture::Down(p), &state, empty, &t, false);
        view.gesture(&Gesture::Tap(p), &state, empty, &t, false)
    };
    assert!(tap(&mut view, 2).is_none());
    assert_eq!(view.ids, vec![1, 3, 4]);
    tap(&mut view, 1);
    assert_eq!(view.ids, vec![0, 2]);
    tap(&mut view, 0);
    assert_eq!(view.ids.len(), 5);
    // A tapped overlap subset has no filter; removing returns to the full list.
    let mut subset = View::new(&t, Rect::new(0, 0, 1072, 1448), &state, empty, Some(vec![2]), None, &[], false, l10n);
    assert_eq!(subset.list_rect.y, subset.body.y, "no room kept for a filter");
    subset.after_remove(&state, empty, &t);
    assert_eq!((subset.ids.len(), subset.list_rect.y > subset.filter.rect().bottom()), (5, true));
    // Unresolved and textless bookmarks.
    let mut state = with_bookmarks();
    state.collection.records[1].quotation.clear();
    state.resolved.retain(|e| e.index != 3);
    state.resolved.push(Resolved { index: 3, page: None, last: 0, offset: None });
    let view = View::new(&t, Rect::new(0, 0, 1072, 1448), &state, empty, None, None, &[], false, l10n);
    assert_eq!(view.list.rows[1].label, "A page without text");
    assert_eq!(view.list.rows[4].sub.as_deref(), Some("Chapter · Unresolved"));
}
#[test]
fn the_notes_list_order_and_offsets_with_many_annotations_equal_the_old_ones() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1072, 1448);
    const N: usize = 64;
    let ids: Vec<String> = (0..N).map(|i| format!("a{i}")).collect();
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut state = ready(&id_refs);
    for (i, a) in state.collection.records.iter_mut().enumerate() {
        a.range.start = verso_core::document::Position(format!("/p{i}"));
    }
    // Text-map fallback offsets, deliberately far from the resolved ones:
    // a row that picks the wrong source shows a wildly different label.
    for i in 0..N {
        let fallback = if i % 2 == 1 { i as u64 * 1_000 + 500 } else { 9_000_000 };
        state.offsets.insert(format!("/p{i}"), fallback);
    }
    // Reading order is the reverse of saved order. Even entries carry
    // their own offset; odd entries resolve with none and take the batch's.
    state.resolved = (0..N)
        .rev()
        .map(|i| Resolved { index: i, page: Some(i), last: i, offset: (i % 2 == 0).then_some(i as u64 * 1_000) })
        .collect();
    for i in 0..N {
        let expected = if i % 2 == 0 { i as u64 * 1_000 } else { i as u64 * 1_000 + 500 };
        assert_eq!(state.offset_of(i), Some(expected), "entry {i}");
    }
    let empty_map = PageMap::default();
    let numbering = PageNumbering {
        stable: GeneratedPages::Generated(verso_core::document::StablePages { length: 10_000_000, chars: 1_000 }),
        map: &empty_map,
        mode: PageNumbers::Book,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let view = View::new(&t, screen, &state, numbering, None, None, &[], false, L10n::default());
    let expected_ids: Vec<usize> = (0..N).rev().collect();
    assert_eq!(view.ids, expected_ids);
    assert_eq!(view.list.rows.len(), N);
    for (row, &i) in view.list.rows.iter().zip(&expected_ids) {
        assert_eq!(row.label, format!("Quote a{i}"));
        // At 1,000 chars a generated page, both offset kinds land entry
        // i on generated page i + 1.
        let expected_sub = format!("Chapter · p. {}", i + 1);
        assert_eq!(row.sub.as_deref(), Some(expected_sub.as_str()));
    }
    // A duplicate resolution for an entry does not replace the first one's
    // offset (what offset_of reads).
    let mut dup = ready(&["only"]);
    dup.resolved = vec![
        Resolved { index: 0, page: Some(0), last: 0, offset: Some(0) },
        Resolved { index: 0, page: Some(0), last: 0, offset: Some(9_000_000) },
    ];
    let dup_view = View::new(&t, screen, &dup, numbering, Some(vec![0]), None, &[], false, L10n::default());
    assert_eq!(dup_view.list.rows[0].sub.as_deref(), Some("Chapter · p. 1"));
}
/// Taps segment `k` of a row of `n`.
fn tap_segment(view: &mut View, row: Rect, k: usize, n: usize, state: &State) -> Option<Event> {
    let t = Theme::for_dpi(300);
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let p = verso_core::geom::Point::new(row.x + row.w * (2 * k as i32 + 1) / (2 * n as i32), row.center().y);
    view.gesture(&Gesture::Down(p), state, empty, &t, false);
    view.gesture(&Gesture::Tap(p), state, empty, &t, false)
}
#[test]
fn the_details_sheet_picks_a_style_and_on_colour_screens_a_colour_but_not_for_bookmarks() {
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    use verso_core::gfx::ColorMode;
    let state = with_bookmarks();
    let (mut text, mut icons) = (TextRenderer::new(), IconRenderer::default());
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    for (w, h, dpi, color) in [
        (600, 800, 167, false),
        (800, 600, 167, false),
        (1072, 1448, 300, false),
        (1264, 1680, 300, true),
        (1680, 1264, 300, true),
    ] {
        let t = Theme::for_dpi(dpi);
        let mut view = View::new(&t, Rect::new(0, 0, w, h), &state, empty, None, None, &[], color, L10n::default());
        assert_eq!(view.colors.is_some(), color, "{w}x{h}: a colour row only on colour screens");
        let rows_top = view.colors.as_ref().unwrap_or(&view.styles).rect().y;
        assert!(view.highlight_body.bottom() < rows_top, "{w}x{h}");
        assert!(view.styles.rect().bottom() < view.edit_note.rect().y, "{w}x{h}");
        let (styles, adjust) = (view.styles.rect(), view.adjust.rect());
        assert!(adjust.y == styles.y && styles.right() < adjust.x, "{w}x{h}: Adjust beside the styles");
        assert!(view.highlight_body.h >= 3 * t.body.line_height() as i32, "{w}x{h}: room for the passage");
        let mode = if color { ColorMode::Color32 } else { ColorMode::Gray8 };
        // Highlight 0 draws its rows; bookmark 1 none: the page is the same
        // with the rows placed nowhere.
        let mut drawn = |view: &mut View, detail| {
            view.detail(detail);
            let mut canvas = Canvas::with_mode(w as u32, h as u32, mode);
            view.draw(
                &mut DrawCx::english(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()),
                &state,
                empty,
                false,
            );
            canvas.raw().to_vec()
        };
        let (highlight, bookmark) = (drawn(&mut view, 0), drawn(&mut view, 1));
        for row in [Some(&mut view.styles), view.colors.as_mut()].into_iter().flatten() {
            row.place(Rect::default());
        }
        assert_ne!(drawn(&mut view, 0), highlight, "{w}x{h}: a highlight's rows");
        assert!(drawn(&mut view, 1) == bookmark, "{w}x{h}: a bookmark has no rows");
    }
    let t = Theme::for_dpi(300);
    let mut view = View::new(&t, Rect::new(0, 0, 1264, 1680), &state, empty, None, None, &[], true, L10n::default());
    view.detail(0);
    let (styles, colors) = (view.styles.rect(), view.colors.as_ref().unwrap().rect());
    assert!(tap_segment(&mut view, styles, 0, 3, &state).is_none(), "the current style");
    assert!(matches!(
        tap_segment(&mut view, styles, 1, 3, &state),
        Some(Event::Style(0, Style::Underline, Color::Yellow))
    ));
    assert!(matches!(
        tap_segment(&mut view, colors, 2, 5, &state),
        Some(Event::Style(0, Style::Highlight, Color::Blue))
    ));
    let mut saving = with_bookmarks();
    saving.pending = true;
    assert!(tap_segment(&mut view, styles, 1, 3, &saving).is_none(), "nothing saves while saving");
    view.detail(1);
    assert!(tap_segment(&mut view, styles, 1, 3, &state).is_none(), "a bookmark has no style");
    assert!(tap_segment(&mut view, colors, 2, 5, &state).is_none());
    assert!(view.detail_body(Kind::Bookmark).h > view.detail_body(Kind::Highlight).h, "its text uses the room");
}
#[test]
fn closing_highlight_details_skips_the_list_while_back_returns_to_it() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1264, 1680);
    let map = PageMap::default();
    let numbering = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let state = ready(&["a"]);
    let mut view = View::new(&t, screen, &state, numbering, None, None, &[], false, L10n::default());
    let tap = |view: &mut View, x| {
        let p = verso_core::geom::Point::new(x, t.top_bar / 2);
        view.gesture(&Gesture::Down(p), &state, numbering, &t, false);
        view.gesture(&Gesture::Tap(p), &state, numbering, &t, false)
    };
    view.detail(0);
    assert!(tap(&mut view, t.target).is_none());
    assert!(matches!(view.mode, Mode::List));
    assert!(tap(&mut view, screen.w - t.target).is_none());
    view.detail(0);
    assert!(matches!(tap(&mut view, screen.w - t.target), Some(Event::Close)));
}
#[test]
fn adjusting_is_offered_for_a_highlight_and_fires_only_when_enabled() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1264, 1680);
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let state = with_bookmarks();
    let p = |view: &View| view.adjust.rect().center();
    // A resolved highlight (index 0, page 2): the tap asks for Adjust.
    let mut view = View::new(&t, screen, &state, empty, None, None, &[], false, L10n::default());
    view.detail(0);
    let tap = |view: &mut View, state: &State, busy: bool| {
        let at = p(view);
        view.gesture(&Gesture::Down(at), state, empty, &t, busy);
        view.gesture(&Gesture::Tap(at), state, empty, &t, busy)
    };
    assert!(matches!(tap(&mut view, &state, false), Some(Event::Adjust(0))));
    // A bookmark's details have no Adjust to tap.
    view.detail(1);
    assert!(tap(&mut view, &state, false).is_none(), "bookmarks don't adjust");
    // While a check runs, Adjust is off.
    let mut checking = with_bookmarks();
    checking.resolving = true;
    view.detail(0);
    assert!(tap(&mut view, &checking, false).is_none(), "no adjust during a check");
    // While a layout runs, Adjust is off too, live at gesture time.
    assert!(tap(&mut view, &state, true).is_none(), "no adjust during a layout");
    // An unresolved highlight is off too.
    let mut unresolved = with_bookmarks();
    unresolved.resolved.retain(|e| e.page.is_some());
    unresolved.collection.records[0].id = "h0".into();
    unresolved.resolved.clear();
    assert!(tap(&mut view, &unresolved, false).is_none(), "no adjust without a page");
}
#[test]
fn colour_chips_list_one_colours_highlights_in_reading_order() {
    let mut state = with_bookmarks();
    let mut h2 = entry("h2", None);
    (h2.style, h2.color) = (Style::Underline, Color::Blue);
    state.collection.add(h2);
    state.collection.records[2].color = Color::Blue;
    state.resolved.insert(0, Resolved { index: 5, page: Some(1), last: 1, offset: None });
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1264, 1680);
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let l10n = L10n::default();
    let gray = View::new(&t, screen, &state, empty, None, None, &[], false, l10n);
    assert!(gray.chips.is_none() && gray.colors.is_none(), "gray screens pick and filter no colour");
    assert!(gray.list.rows.iter().all(|r| r.swatch.is_none()));
    let mut view = View::new(&t, screen, &state, empty, None, None, &[], true, l10n);
    let chips = view.chips.as_ref().unwrap().rect();
    assert!(view.filter.rect().bottom() < chips.y && chips.bottom() < view.list_rect.y);
    assert_eq!(view.list.rows[0].icon, Some(Icon::Underline));
    assert_eq!(view.list.rows[0].swatch, Some(crate::gfx::Tint::of(Color::Blue)));
    assert_eq!(view.list.rows[2].swatch, None, "bookmarks have no colour");
    let blue = 2;
    tap_segment(&mut view, chips, blue, 5, &state);
    assert_eq!((view.ids.clone(), view.filter.selected), (vec![5, 2], 1), "reading order; Highlights picked");
    tap_segment(&mut view, chips, blue, 5, &state);
    assert_eq!((view.ids.clone(), view.chip), (vec![5, 0, 2], None), "a second tap clears it");
    tap_segment(&mut view, chips, 0, 5, &state);
    assert_eq!(view.ids, vec![0]);
    let filter = view.filter.rect();
    tap_segment(&mut view, filter, 2, 3, &state);
    assert_eq!((view.ids.clone(), view.chip), (vec![1, 3, 4], None), "Bookmarks clears the chip");
    let subset = View::new(&t, screen, &state, empty, Some(vec![2]), None, &[], true, l10n);
    assert_eq!(subset.list_rect.y, subset.body.y, "a tapped overlap has no filter or chips");
}
#[test]
fn full_list_opened_while_loading_populates_when_loaded_while_subset_stays_narrow() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1072, 1448);
    let mut state = State::default();
    let empty_map = PageMap::default();
    let empty = PageNumbering {
        stable: GeneratedPages::Screen,
        map: &empty_map,
        mode: PageNumbers::Screen,
        hidden: crate::reader::hidden::Hidden::none(),
    };
    let l10n = L10n::default();
    let mut full = View::new(&t, screen, &state, empty, None, None, &[], false, l10n);
    assert!(full.ids.is_empty(), "empty while loading");

    let mut loaded = Collection::default();
    loaded.add(entry("first", None));
    loaded.add(entry("second", None));
    let mut send = |_: Command| {};
    state.apply(worker::Reply::Loaded(Ok((loaded, "fp".into()))), 1, &mut send);
    full.refresh_keep(&state, empty);
    assert_eq!(full.ids, vec![0, 1], "full list populates once the collection loads");
    assert_eq!(full.list.rows.len(), 2);

    let mut subset = View::new(&t, screen, &state, empty, Some(vec![1]), None, &[], false, l10n);
    subset.refresh_keep(&state, empty);
    assert_eq!(subset.ids, vec![1], "overlap subset stays narrowed across refreshes");
}
