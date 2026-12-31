//! Text settings: the Page layout screen, the font picker and the Text
//! sheet.

use super::*;
use crate::screens::reader::draw::bar_data;

#[test]
fn text_settings_errors_survive_rendering_and_retry_without_overwriting_other_settings() -> anyhow::Result<()> {
    let (mut r, _commands) = test_reader("text-settings-retry");
    let root = r.store.dictionary_preferences().parent().unwrap().to_owned();
    let path = root.join("settings.json");
    std::fs::remove_file(&path)?;
    std::fs::create_dir_all(&path)?; // Atomic file replacement must fail.
    r.layout = LayoutState::Idle { trying: false };
    r.settings.typography.size_pt += 2.0;
    r.changed();
    assert!(r.unsaved.any());
    test_cx(&Theme::for_dpi(150), |cx| {
        cx.now += Duration::from_secs(1);
        r.on_tick(cx);
        r.receive(
            Reply::Opened {
                columns: 1,
                contents_pending: false,
                generation: 2,
                metadata: Metadata::default(),
                toc: Default::default(),
                page_map: Default::default(),
                pages: 10,
                current: 0,
                part: 0,
                pdf: None,
                lost: false,
                flows: vec![],
                starts: vec![],
            },
            cx,
        );
        r.receive(Reply::Page(test_page(2, 0)), cx);
        assert!(r.unsaved.any(), "page display cannot acknowledge a failed settings save");
    });
    assert!(r.on_quit().is_err(), "lifecycle save retries and reports a continuing failure");
    std::fs::remove_dir(&path)?;
    let settings =
        Settings { orientation: crate::platform::Orientation::Landscape, developer: true, ..Default::default() };
    r.store.save_settings(&settings)?;
    r.on_quit()?;
    assert!(!r.unsaved.any());
    let saved = r.store.settings();
    assert_eq!(saved.typography.size_pt, r.settings.typography.size_pt);
    assert_eq!(saved.page_layout, settings.page_layout, "a layout it didn't change isn't written");
    assert_eq!(saved.orientation, settings.orientation);
    assert!(saved.developer);
    drop(r);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// Opens the Page layout screen from the Reader Menu's Layout button.
fn open_layout(r: &mut Reader, theme: &Theme) {
    test_cx(theme, |cx| {
        r.menu(cx);
        let Overlay::Menu(menu) = &r.overlay else { unreachable!() };
        let layout = menu.button_rects()[3].center();
        r.on_gesture(Gesture::Down(layout), cx);
        r.on_gesture(Gesture::Tap(layout), cx);
    });
    assert!(matches!(r.overlay, Overlay::Layout(_)));
}

fn edit_layout(r: &mut Reader, f: impl FnOnce(&mut PageLayout)) {
    let Overlay::Layout(view) = &mut r.overlay else { panic!("layout screen is not open") };
    view.edit(f);
}

/// Taps the open Page layout screen's `1 | 2` selector.
fn select_layout(r: &mut Reader, theme: &Theme, slot: LayoutSlot) {
    let Overlay::Layout(view) = &r.overlay else { panic!("layout screen is not open") };
    let p = view.selector_rect(slot).unwrap().center();
    tap_at(r, theme, p);
}

/// Taps the back arrow, then lets any debounced layout start.
fn leave_layout_screen(r: &mut Reader, theme: &Theme) {
    let back = verso_core::geom::Point::new(theme.margin + theme.target / 2 - theme.mm(2.0), theme.top_bar / 2);
    test_cx(theme, |cx| {
        r.on_gesture(Gesture::Down(back), cx);
        r.on_gesture(Gesture::Tap(back), cx);
        assert!(matches!(r.overlay, Overlay::None), "back returns to reading");
        cx.now += Duration::from_secs(1);
        r.on_tick(cx);
    });
}

fn layouts(commands: &std::sync::mpsc::Receiver<Command>) -> Vec<PageLayout> {
    commands
        .try_iter()
        .filter_map(|c| match c {
            Command::Layout { page, .. } => Some(page),
            _ => None,
        })
        .collect()
}

#[test]
fn leaving_page_layout_relays_out_once_only_when_the_text_moves() {
    let (mut r, commands) = test_reader("page-layout-leave");
    let _ = std::fs::remove_file(settings_path(&r));
    let theme = Theme::for_dpi(150);
    r.layout = LayoutState::Idle { trying: false };
    r.pages = 20;
    r.shown = Some(test_page(1, 3));
    // No changes: nothing to lay out or save.
    open_layout(&mut r, &theme);
    leave_layout_screen(&mut r, &theme);
    assert!(layouts(&commands).is_empty());
    assert_eq!(r.cache.generation, 1);
    assert!(!settings_path(&r).exists(), "an unchanged layout is not saved");
    // Slots and chapter marks only redraw, but are saved.
    open_layout(&mut r, &theme);
    edit_layout(&mut r, |l| {
        l.bottom.slots[1] = Some(verso_core::page_layout::BarItem::Battery);
        l.chapter_marks = false;
    });
    leave_layout_screen(&mut r, &theme);
    assert!(layouts(&commands).is_empty(), "slot picks keep the layout");
    assert_eq!(r.cache.generation, 1);
    assert!(r.layout.due().is_none() && !r.unsaved.any());
    let saved = r.store.settings().page_layout;
    assert_eq!(saved.bottom.slots[1], Some(verso_core::page_layout::BarItem::Battery));
    assert_eq!(saved, r.settings.page_layout);
    // Several margin and bar changes in one visit: one layout, on leaving.
    open_layout(&mut r, &theme);
    edit_layout(&mut r, |l| {
        l.margins.sides += 2;
        l.margins.top = 9;
        l.top.on = true;
    });
    test_cx(&theme, |cx| {
        cx.now += Duration::from_secs(1);
        r.on_tick(cx);
    });
    assert!(layouts(&commands).is_empty(), "nothing is laid out while the screen is open");
    leave_layout_screen(&mut r, &theme);
    let sent = layouts(&commands);
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].margins.sides, sent[0].margins.top, sent[0].top.on), (5, 9, true));
    assert_eq!(r.cache.generation, 2);
    assert_eq!(r.store.settings().page_layout, sent[0]);
    let _ = std::fs::remove_dir_all(settings_path(&r).parent().unwrap());
}

#[test]
fn leaving_on_the_other_layout_switches_this_kind_of_book() -> anyhow::Result<()> {
    use LayoutSlot::{First, Second};
    let (mut r, commands) = test_reader("page-layout-switch");
    let theme = Theme::for_dpi(150);
    r.layout = LayoutState::Idle { trying: false };
    r.pages = 20;
    r.shown = Some(test_page(1, 3));
    let choices = |r: &Reader| {
        let l = r.store.settings().layout_for;
        [l.books, l.pdfs, l.comics]
    };
    // Layout 1 has no bars here, so an unedited Layout 2 equals it: nothing
    // moves, but the choice is saved, and Layout 2 still isn't.
    open_layout(&mut r, &theme);
    select_layout(&mut r, &theme, Second);
    leave_layout_screen(&mut r, &theme);
    assert!(layouts(&commands).is_empty() && r.layout.due().is_none());
    assert_eq!((choices(&r), r.store.settings().second_layout), ([Second, First, First], None));
    // It opens on the layout in use. Edits of both in one visit are saved,
    // the unused one's too, with one relayout for the one left on.
    open_layout(&mut r, &theme);
    edit_layout(&mut r, |l| l.margins.sides = 7);
    select_layout(&mut r, &theme, First);
    edit_layout(&mut r, |l| l.margins.sides = 9);
    leave_layout_screen(&mut r, &theme);
    let sides = |r: &Reader| {
        let s = r.store.settings();
        [s.page_layout, s.second_layout.unwrap()].map(|l| l.margins.sides)
    };
    assert_eq!(layouts(&commands).iter().map(|l| l.margins.sides).collect::<Vec<_>>(), [9]);
    assert_eq!((sides(&r), choices(&r)), ([9, 7], [First; 3]));
    // Editing only the unused one, and coming back, lays nothing out.
    r.layout = LayoutState::Idle { trying: false };
    open_layout(&mut r, &theme);
    select_layout(&mut r, &theme, Second);
    edit_layout(&mut r, |l| l.margins.sides = 5);
    select_layout(&mut r, &theme, First);
    leave_layout_screen(&mut r, &theme);
    assert!(layouts(&commands).is_empty() && r.layout.due().is_none());
    assert_eq!((sides(&r), choices(&r)), ([9, 5], [First; 3]));
    std::fs::remove_dir_all(settings_path(&r).parent().unwrap())?;
    Ok(())
}

#[test]
fn switching_there_and_back_returns_to_the_same_page() {
    use LayoutSlot::{First, Second};
    let (mut r, commands) = test_reader("page-layout-anchor");
    let theme = Theme::for_dpi(150);
    r.store.update_settings(|s| s.page_layout.top.on = true).unwrap();
    test_cx(&theme, |cx| r.on_return(cx));
    commands.try_iter().for_each(drop);
    r.layout = LayoutState::Running { trying: false, notice: Notice::Hidden };
    // The layout under way lands on `number`, whose top is `position`.
    let land = |r: &mut Reader, number: usize, position: &str| {
        let generation = r.cache.generation;
        let opened = Reply::Opened {
            columns: 1,
            contents_pending: false,
            generation,
            metadata: Metadata::default(),
            toc: Default::default(),
            page_map: Default::default(),
            pages: 20,
            current: number,
            part: 0,
            pdf: None,
            lost: false,
            flows: vec![],
            starts: vec![],
        };
        let page = Page { position: Position(position.into()), ..(*test_page(generation, number)).clone() };
        test_cx(&theme, |cx| {
            r.receive(opened, cx);
            r.receive(Reply::Page(Arc::new(page)), cx);
        });
        assert_eq!(r.shown.as_ref().unwrap().position.0, position);
    };
    // Switches to `slot` with the menu's button, which closes the menu and
    // saves only the choice, and returns the position the relayout is sent.
    let switch = |r: &mut Reader, slot| {
        let mut expected = r.store.settings();
        expected.layout_for.set(BookGroup::Books, slot);
        test_cx(&theme, |cx| r.menu(cx));
        let Overlay::Menu(menu) = &r.overlay else { unreachable!() };
        let button = menu.button_rects()[4].center();
        tap_at(r, &theme, button);
        assert!(matches!(r.overlay, Overlay::None));
        let json = |s: &Settings| serde_json::to_value(s).unwrap();
        assert_eq!(json(&r.store.settings()), json(&expected));
        test_cx(&theme, |cx| {
            cx.now += Duration::from_secs(1);
            r.on_tick(cx);
        });
        let sent = commands.try_iter().filter_map(|c| match c {
            Command::Layout { position, .. } => Some(position.0),
            _ => None,
        });
        sent.last().expect("a relayout")
    };
    // A new book has no place yet: its opening page gives it one.
    land(&mut r, 0, "opening");
    assert_eq!(switch(&mut r, Second), "opening");
    // The other layout's page starts earlier; back asks for the first place.
    land(&mut r, 0, "earlier");
    assert_eq!(switch(&mut r, First), "opening");
    land(&mut r, 0, "opening");
    // A turn moves the place on.
    assert_eq!(switch(&mut r, Second), "opening");
    land(&mut r, 0, "earlier");
    r.target = 1;
    test_cx(&theme, |cx| r.display(test_page(r.cache.generation, 1), cx));
    assert_eq!(switch(&mut r, First), "page-1");
    // So does one still waiting for its input batch to end.
    land(&mut r, 1, "page-1");
    r.cache.insert(test_page(r.cache.generation, 2), (2, 0));
    r.batching = true;
    test_cx(&theme, |cx| r.go(2, cx));
    assert!(r.pending_turn);
    assert_eq!(switch(&mut r, Second), "page-2");
    let _ = std::fs::remove_dir_all(settings_path(&r).parent().unwrap());
}

#[test]
fn the_bottom_edge_tap_switches_layouts_when_on() -> anyhow::Result<()> {
    use LayoutSlot::{First, Second};
    let (mut r, _commands) = test_reader("footer-tap");
    let theme = Theme::for_dpi(150);
    r.layout = LayoutState::Idle { trying: false };
    r.pages = 20;
    place(&mut r, 3);
    let edge = verso_core::geom::Point::new(500, r.screen.h - theme.mm(reader::FOOTER_TAP_MM));
    let slot = |r: &Reader| r.store.settings().layout_for.books;
    // Off, the strip is the page's.
    tap_at(&mut r, &theme, edge);
    assert_eq!((r.target, slot(&r)), (4, First));
    // Turned on in Settings over the open book.
    r.store.update_settings(|s| s.footer_layout_tap = true)?;
    test_cx(&theme, |cx| r.on_background(cx));
    place(&mut r, 3);
    tap_at(&mut r, &theme, verso_core::geom::Point::new(edge.x, edge.y - 1));
    assert_eq!((r.target, slot(&r)), (4, First), "above the strip");
    // There and back, though neither layout has bars.
    place(&mut r, 3);
    for expected in [Second, First] {
        tap_at(&mut r, &theme, edge);
        assert_eq!((r.target, slot(&r)), (3, expected));
    }
    assert_eq!(r.store.settings().second_layout, None);
    // A link in the strip keeps its tap.
    let mut linked = test_page(1, 3);
    Arc::make_mut(&mut linked).links =
        vec![verso_core::document::PageLink { id: 0, rect: Rect::new(edge.x - 20, edge.y, 40, 20), external: false }];
    r.shown = Some(linked);
    tap_at(&mut r, &theme, edge);
    assert!(r.link_pending.is_some());
    assert_eq!(slot(&r), First);
    // Between a folded search bar's parts the page takes the tap.
    r.link_pending = None;
    place(&mut r, 3);
    let mut bar = SearchBar::new(&theme, r.screen, L10n::default());
    bar.set_folded(true);
    r.search_bar = Some(bar);
    draw_reader(&mut r, &theme);
    assert!(!r.search_bar.as_mut().unwrap().on_gesture(&Gesture::Down(edge)).0);
    tap_at(&mut r, &theme, edge);
    assert_eq!((r.target, slot(&r)), (4, First));
    let _ = std::fs::remove_dir_all(settings_path(&r).parent().unwrap());
    Ok(())
}

#[test]
fn flipping_two_pages_relays_out_only_where_the_decision_flips() {
    let (mut r, commands) = test_reader("two-pages-flip");
    let _ = std::fs::remove_file(settings_path(&r));
    let theme = Theme::for_dpi(150);
    r.layout = LayoutState::Idle { trying: false };
    r.pages = 20;
    r.shown = Some(test_page(1, 3));
    // Portrait (the test reader's 600x800): turning two pages on saves
    // the switch but lays out nothing, because the decision stays off.
    open_layout(&mut r, &theme);
    edit_layout(&mut r, |l| l.two_pages = true);
    leave_layout_screen(&mut r, &theme);
    assert!(layouts(&commands).is_empty(), "no relayout in portrait");
    assert_eq!(r.cache.generation, 1);
    assert!(r.store.settings().page_layout.two_pages, "the switch is saved");
    // Landscape: both flips change the decision, so each relayouts once.
    r.screen = Rect::new(0, 0, 1200, 800);
    open_layout(&mut r, &theme);
    edit_layout(&mut r, |l| l.two_pages = false);
    leave_layout_screen(&mut r, &theme);
    let sent = layouts(&commands);
    assert_eq!(sent.len(), 1, "turning it off in landscape relayouts");
    assert!(!sent[0].two_pages);
    assert_eq!(r.cache.generation, 2);
    open_layout(&mut r, &theme);
    edit_layout(&mut r, |l| l.two_pages = true);
    leave_layout_screen(&mut r, &theme);
    let sent = layouts(&commands);
    assert_eq!(sent.len(), 1, "turning it on in landscape relayouts");
    assert!(sent[0].two_pages);
    assert_eq!(r.cache.generation, 3);
    let _ = std::fs::remove_dir_all(settings_path(&r).parent().unwrap());
}

#[test]
fn a_reader_saves_and_follows_only_its_own_groups_layout() -> anyhow::Result<()> {
    let (mut r, commands) = test_reader("page-layout-groups");
    let theme = Theme::for_dpi(150);
    r.store.update_settings(|s| s.layout_for.set(BookGroup::Comics, LayoutSlot::Second))?;
    let mut book = verso_core::library::selection_tests::book(1);
    book.path = "/books/a.cbz".into();
    r.annotations(book, &BookState::default());
    r.pdf = Some(PdfView::default());
    test_cx(&theme, |cx| r.on_return(cx));
    r.layout = LayoutState::Idle { trying: false };
    r.shown = Some(test_page(1, 3));
    let first = r.store.settings().page_layout;
    // The first edit of Layout 2 makes it one of its own; Layout 1 stays.
    r.open_layout(&theme, L10n::default());
    edit_layout(&mut r, |l| l.top.on = true);
    leave_layout_screen(&mut r, &theme);
    let sent = layouts(&commands);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].top.on);
    let saved = r.store.settings();
    assert_eq!((saved.page_layout, saved.second_layout), (first, Some(sent[0].clone())));
    // Layout 1, edited in Settings over the comic, is taken but lays nothing out.
    r.layout = LayoutState::Idle { trying: false };
    r.store.update_settings(|s| s.page_layout.bottom.on = true)?;
    test_cx(&theme, |cx| r.on_background(cx));
    assert!(r.settings.page_layout.bottom.on && r.layout.due().is_none());
    // A choice still to be saved keeps this group's slot, and only that; the
    // save then writes nothing else over what another screen saved.
    r.settings.layout_for.set(BookGroup::Comics, LayoutSlot::First);
    r.unsaved.group_slot = true;
    r.store.update_settings(|s| {
        s.layout_for.set(BookGroup::Pdfs, LayoutSlot::Second);
        s.page_layout.margins.sides = 9;
        s.typography.size_pt = 20.0;
    })?;
    test_cx(&theme, |cx| r.on_background(cx));
    assert_eq!((r.active_layout().margins.sides, r.settings.typography.size_pt), (9, 20.0));
    r.flush_text_settings()?;
    let saved = r.store.settings();
    let slots = [BookGroup::Books, BookGroup::Pdfs, BookGroup::Comics].map(|g| saved.layout_for.get(g));
    assert_eq!(slots, [LayoutSlot::First, LayoutSlot::Second, LayoutSlot::First]);
    assert_eq!((saved.page_layout.margins.sides, saved.second_layout), (9, Some(sent[0].clone())));
    std::fs::remove_dir_all(settings_path(&r).parent().unwrap())?;
    Ok(())
}

#[test]
fn page_layout_save_failures_stay_pending_and_retry() -> anyhow::Result<()> {
    let (mut r, commands) = test_reader("page-layout-retry");
    let theme = Theme::for_dpi(150);
    let path = settings_path(&r);
    std::fs::remove_file(&path)?;
    std::fs::create_dir_all(&path)?; // Atomic file replacement must fail.
    r.layout = LayoutState::Idle { trying: false };
    r.shown = Some(test_page(1, 3));
    r.save_pending = true;
    r.after_present();
    open_layout(&mut r, &theme);
    edit_layout(&mut r, |l| l.top.slots = [None, Some(verso_core::page_layout::BarItem::Author), None]);
    leave_layout_screen(&mut r, &theme);
    assert!(r.unsaved.any(), "a failed save stays pending");
    assert!(layouts(&commands).is_empty());
    assert!(r.on_quit().is_err(), "exit retries and reports a continuing failure");
    assert_eq!(r.store.book(&r.id).page, 3, "the place is saved all the same");
    std::fs::remove_dir(&path)?;
    // Sleep with the screen open keeps its edits and retries the save.
    open_layout(&mut r, &theme);
    edit_layout(&mut r, |l| l.margins.bottom = 12);
    r.on_sleep();
    assert!(matches!(r.overlay, Overlay::None));
    assert!(!r.unsaved.any());
    let saved = r.store.settings().page_layout;
    assert_eq!(saved.top.slots[1], Some(verso_core::page_layout::BarItem::Author));
    assert_eq!(saved.margins.bottom, 12);
    assert!(r.layout.due().is_some(), "the margin change lays out once, after wake");
    // So does closing the book.
    open_layout(&mut r, &theme);
    edit_layout(&mut r, |l| l.margins.bottom = 14);
    r.close()?;
    assert_eq!(r.store.settings().page_layout.margins.bottom, 14);
    std::fs::remove_dir_all(path.parent().unwrap())?;
    Ok(())
}

#[test]
fn font_picker_back_returns_to_text_sheet_and_close_returns_to_book() {
    let (mut r, _) = test_reader("font-picker-routing");
    let theme = Theme::for_dpi(300);
    r.screen = Rect::new(0, 0, 1272, 1696);
    r.fonts = vec![
        verso_core::document::FontFace { name: "Bookerly".into(), file: None, index: 0 },
        verso_core::document::FontFace { name: "Literata".into(), file: None, index: 0 },
    ];
    let tap = |r: &mut Reader, p: verso_core::geom::Point| {
        test_cx(&theme, |cx| {
            r.on_gesture(Gesture::Down(p), cx);
            r.on_gesture(Gesture::Tap(p), cx);
        });
    };

    // Open TextSheet → FontList, then tap `← Font` → returns to TextSheet.
    r.text(&theme);
    let font_p = match &r.overlay {
        Overlay::Text(sheet) => sheet.font_rect().center(),
        _ => panic!("expected TextSheet"),
    };
    tap(&mut r, font_p);
    let back_p = match &r.overlay {
        Overlay::Fonts(list) => list.back_rect().center(),
        _ => panic!("expected FontList"),
    };
    tap(&mut r, back_p);
    assert!(matches!(r.overlay, Overlay::Text(_)), "`← Font` returns to TextSheet");

    // Re-open FontList and tap `×` → closes straight to the book.
    tap(&mut r, font_p);
    let close_p = match &r.overlay {
        Overlay::Fonts(list) => list.close_rect().center(),
        _ => panic!("expected FontList"),
    };
    tap(&mut r, close_p);
    assert!(matches!(r.overlay, Overlay::None), "`×` closes straight to the book");

    // Re-open FontList and pick a font → updates typography and returns to TextSheet.
    r.text(&theme);
    tap(&mut r, font_p);
    let pick_p = match &r.overlay {
        Overlay::Fonts(list) => list.row_rect(0).center(),
        _ => panic!("expected FontList"),
    };
    tap(&mut r, pick_p);
    assert_eq!(r.settings.typography.font, "Bookerly");
    assert!(matches!(r.overlay, Overlay::Text(_)), "picking a font returns to TextSheet");

    let _ = std::fs::remove_dir_all(settings_path(&r).parent().unwrap());
}

/// A reader on page 5 of 20 with the Text sheet open.
fn text_sheet_reader(name: &str, theme: &Theme) -> (Reader, std::sync::mpsc::Receiver<Command>) {
    remove_store(name);
    let (mut r, commands) = test_reader(name);
    r.pages = 20;
    r.layout = LayoutState::Idle { trying: false };
    r.opening_notice_at = None;
    place(&mut r, 5);
    r.anchor = Position("page-5".into());
    r.text(theme);
    (r, commands)
}

/// Taps a Text sheet control (or, closed, the page) at `pick`'s point.
fn tap_sheet(r: &mut Reader, theme: &Theme, pick: impl FnOnce(&TextSheet) -> Rect) {
    let p = match &r.overlay {
        Overlay::Text(sheet) => pick(sheet).center(),
        _ => panic!("expected the Text sheet"),
    };
    tap_at(r, theme, p);
}

/// Steps the size up and lets the debounce pass: the layout it sent.
fn step_size(r: &mut Reader, theme: &Theme, commands: &std::sync::mpsc::Receiver<Command>) -> Command {
    tap_sheet(r, theme, |s| s.stepper_parts("Size").2);
    at(Instant::now() + Duration::from_secs(1), theme, |cx| {
        r.on_tick(cx);
    });
    commands.try_iter().filter(|c| matches!(c, Command::Layout { .. })).last().expect("a layout")
}

#[test]
fn text_sheet_previews_keep_the_anchor_refresh_calmly_and_save_nothing() {
    use verso_core::sync::config::{Config, Direction};
    use verso_core::sync::service::tests::setup_with;
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = text_sheet_reader("text-previews", &theme);
    let t = setup_with(Some(Direction::Automatic), Box::new(|_, _, _| Ok(None)));
    Arc::make_mut(r.shown.as_mut().unwrap()).offset = Some(7_250);
    test_cx(&theme, |cx| {
        r.receive(Reply::TextMap { generation: 1, map: Arc::new(TextMap { length: 40_000, ..Default::default() }) }, cx)
    });
    // Present the newly available Home details before starting a preview.
    r.after_present();
    let ui = |r: &Reader| vec![crate::platform::Update { rect: r.screen, mode: RefreshMode::Ui }];
    for generation in [2, 3] {
        let layout = step_size(&mut r, &theme, &commands);
        assert!(
            matches!(&layout, Command::Layout { generation: g, preview: true, position, .. }
                if *g == generation && position.0 == "page-5"),
            "each step previews at the pinned anchor"
        );
        // The preview lands earlier in the book than the anchor's page.
        let preview = Page { progress: 1234, offset: Some(6_900), ..(*test_page(generation, 3)).clone() };
        let (forced, _) = refreshes(&theme, |cx| r.receive(Reply::Preview(Arc::new(preview)), cx));
        assert_eq!(forced, ui(&r));
        assert_eq!(r.shown.as_ref().unwrap().number, 3);
        assert_eq!(r.anchor, Position("page-5".into()));
        assert!(r.bars.pages_stale && !r.save_pending);
        assert_eq!((r.pages, r.target), (20, 5));
        // The bars place the chapter by the anchor's page, not the preview's.
        let bars = bar_data(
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
        assert_eq!((bars.page, bars.progress), (5, 1234));
        assert_eq!(bars.offset, Some(6_900));
        assert_eq!(bars.text(verso_core::page_layout::BarItem::BookPage).unwrap().tail, "5 / 23");
        assert!(commands.try_recv().is_err(), "nothing is read ahead from a preview");
    }
    // A latch set over a preview (a TextMap with hidden ranges) waits for
    // the full layout: the preview's page number is no place to save.
    r.save_pending = true;
    r.after_present();
    assert!(r.save_pending, "nothing saved from a preview");
    // Nor is a preview page sent as a Reading push, however long since the
    // last one: the full layout's page goes out instead (checked below,
    // where the layout lands).
    {
        let now = Instant::now();
        r.settings.progress_sync = Config { on: true, send_every: 1, ..t.config.lock().unwrap().clone() };
        r.store = r.store.clone().with_sync(t.service.clone());
        let saved = BookState::default();
        r.start_sync(&t.book.path.clone(), &saved);
        // The open's pull goes with the first presented page, preview or
        // not; let it run. A full page then starts the Reading interval,
        // so it has elapsed by the preview below.
        r.sync_presented(now);
        t.service.wait_idle();
        assert_eq!(t.fake.requests(), ["GET a.epub"], "the open pull, no push");
        let preview_page = r.shown.clone().expect("the preview on screen");
        r.bars.pages_stale = false;
        r.shown = Some(test_page(3, 4));
        r.sync_presented(now);
        r.bars.pages_stale = true;
        r.shown = Some(Arc::new(Page { position: Position("page-2".into()), ..(*preview_page).clone() }));
        r.sync_presented(now + Duration::from_secs(60));
        t.service.wait_idle();
        assert_eq!(t.fake.requests(), ["GET a.epub"], "no push from a preview page");
        r.shown = Some(preview_page);
        // Sync off again for the rest of the test, as it was.
        r.settings.progress_sync.on = false;
        r.sync = Default::default();
    }
    // A preview of an older layout is dropped.
    refreshes(&theme, |cx| r.receive(Reply::Preview(test_page(2, 9)), cx));
    assert_eq!(r.shown.as_ref().unwrap().number, 3);
    // "Laying out…" waits 400 ms over the sheet.
    let sent = Instant::now();
    step_size(&mut r, &theme, &commands);
    let at_tick = |r: &mut Reader, ms: u64| {
        at(sent + Duration::from_millis(1000 + ms), &theme, |cx| {
            r.on_tick(cx);
        })
    };
    at_tick(&mut r, 300);
    assert!(!r.layout_notice());
    at_tick(&mut r, 600);
    assert!(r.layout_notice());
    // A book that can't preview lays out in full, still calmly, still anchored.
    let opened = Reply::Opened {
        columns: 1,
        contents_pending: false,
        generation: 4,
        metadata: Metadata::default(),
        toc: Default::default(),
        page_map: Default::default(),
        pages: 30,
        current: 4,
        part: 0,
        pdf: None,
        lost: false,
        flows: vec![],
        starts: vec![],
    };
    let (forced, _) = refreshes(&theme, |cx| {
        r.receive(opened, cx);
        let mut page = test_page(4, 4);
        Arc::make_mut(&mut page).offset = Some(6_900);
        r.receive(Reply::Page(page), cx);
    });
    assert_eq!(forced, ui(&r));
    assert!(!r.layout_notice() && !r.bars.pages_stale);
    assert_eq!(r.anchor, Position("page-5".into()));
    r.after_present();
    assert!(!r.save_pending, "the full layout's page saves");
    // And it is sent: the Reading push the preview held back fires now.
    {
        let now = Instant::now();
        r.settings.progress_sync.on = true;
        r.settings.progress_sync.send_every = 1;
        let saved = BookState::default();
        r.start_sync(&t.book.path.clone(), &saved);
        r.sync_presented(now);
        t.service.wait_idle();
        assert_eq!(t.fake.requests(), ["GET a.epub", "GET a.epub"], "the open pull again");
        r.shown = Some(test_page(4, 6));
        r.sync_presented(now + Duration::from_secs(60));
        t.service.wait_idle();
        assert!(
            t.fake.requests().iter().any(|q| q.starts_with("PUT")),
            "the full layout's page is sent: {:?}",
            t.fake.requests()
        );
        r.shown = Some(test_page(4, 4));
        r.sync = Default::default();
        r.settings.progress_sync.on = false;
    }
    // That layout is final: closing sends nothing.
    tap_sheet(&mut r, &theme, |s| s.close_rect());
    assert!(matches!(r.overlay, Overlay::None));
    assert!(commands.try_iter().all(|c| !matches!(c, Command::Layout { .. })));
    assert_eq!(r.shown_offset(), Some(7_250), "the full layout keeps the label");
    let mut next = test_page(4, 5);
    Arc::make_mut(&mut next).offset = Some(9_100);
    r.target = 5;
    test_cx(&theme, |cx| r.display(next, cx));
    assert_eq!(r.shown_offset(), Some(9_100), "navigation releases the label");
    remove_store("text-previews");
}

#[test]
fn a_page_landing_under_the_text_sheet_becomes_the_place_to_lay_out() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = text_sheet_reader("text-late-page", &theme);
    // The menu's slider asked for page 9 just before the sheet opened.
    r.target = 9;
    test_cx(&theme, |cx| r.receive(Reply::Page(test_page(1, 9)), cx));
    let layout = step_size(&mut r, &theme, &commands);
    assert!(matches!(layout, Command::Layout { position, .. } if position.0 == "page-9"));
    remove_store("text-late-page");
}

#[test]
fn closing_the_text_sheet_lays_out_in_full_at_once_and_quietly() {
    let theme = Theme::for_dpi(150);
    // Without changes, closing sends nothing.
    let (mut r, commands) = text_sheet_reader("text-close", &theme);
    tap_sheet(&mut r, &theme, |s| s.close_rect());
    assert!(matches!(r.overlay, Overlay::None) && !matches!(r.layout, LayoutState::Finalizing { .. }));
    assert!(commands.try_recv().is_err());
    let images = |mut page: Page| {
        page.images = true;
        page.pixels = vec![0; 600 * 800].into();
        page
    };
    let darker = |mut page: Page| {
        page.pixels = vec![0; 600 * 800].into();
        page
    };
    type Final = fn(Page) -> Page;
    let cases: [(Final, Option<RefreshMode>); 3] =
        [(|p| p, None), (darker, Some(RefreshMode::Ui)), (images, Some(RefreshMode::Clean))];
    for (k, (finish, mode)) in cases.into_iter().enumerate() {
        let generation = 2 * k as u64;
        r.text(&theme);
        step_size(&mut r, &theme, &commands);
        refreshes(&theme, |cx| r.receive(Reply::Preview(test_page(generation + 2, 5)), cx));
        // Closing dismisses the sheet now and asks for the full layout.
        tap_sheet(&mut r, &theme, |s| s.close_rect());
        assert!(matches!(r.overlay, Overlay::None));
        assert!(matches!(commands.try_recv(), Ok(Command::Layout { generation: g, preview: false, position, .. })
            if g == generation + 3 && position.0 == "page-5"));
        assert!(
            matches!(r.layout, LayoutState::Finalizing { .. }) && !r.layout_notice(),
            "the full layout runs quietly"
        );
        // A page turn waits for it, with "Laying out…".
        tap_at(&mut r, &theme, verso_core::geom::Point::new(550, 400));
        assert_eq!(r.layout.pending_step(), Some(1));
        assert!(r.layout_notice());
        assert!(commands.try_recv().is_err());
        let opened = Reply::Opened {
            columns: 1,
            contents_pending: false,
            generation: generation + 3,
            metadata: Metadata::default(),
            toc: Default::default(),
            page_map: Default::default(),
            pages: 30,
            current: 5,
            part: 0,
            pdf: None,
            lost: false,
            flows: vec![],
            starts: vec![],
        };
        let (forced, redraw) = refreshes(&theme, |cx| {
            r.receive(opened, cx);
            r.receive(Reply::Page(Arc::new(finish((*test_page(generation + 3, 5)).clone()))), cx);
        });
        let expected: Vec<_> = mode.map(|mode| crate::platform::Update { rect: r.screen, mode }).into_iter().collect();
        assert_eq!(forced, expected, "case {k}");
        assert!(redraw && !matches!(r.layout, LayoutState::Finalizing { .. }) && !r.bars.pages_stale);
        // The queued turn goes on to the next page of the new layout.
        assert_eq!((r.pages, r.target, r.layout.pending_step()), (30, 6, None));
        assert!(commands.try_iter().any(|c| matches!(c, Command::Page { generation: g, number: 6, .. }
            if g == generation + 3)));
        refreshes(&theme, |cx| r.receive(Reply::Page(test_page(generation + 3, 6)), cx));
        assert_eq!(r.shown.as_ref().unwrap().number, 6);
        place(&mut r, 5);
        r.anchor = Position("page-5".into());
    }
    remove_store("text-close");
}

#[test]
fn sleep_over_the_text_sheet_lays_out_tried_settings_without_waiting() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = text_sheet_reader("text-sleep", &theme);
    // A step still in its debounce.
    tap_sheet(&mut r, &theme, |s| s.stepper_parts("Size").2);
    assert!(r.layout.due().is_some());
    r.on_sleep();
    assert!(matches!(r.overlay, Overlay::None));
    assert!(r.layout.due().is_none() && matches!(r.layout, LayoutState::Finalizing { .. }));
    assert!(commands.try_iter().any(|c| matches!(c, Command::Layout { preview: false, .. })));
    remove_store("text-sleep");
}

#[test]
fn the_bookmark_ribbon_stays_through_text_previews() {
    use verso_core::document::{Opening, TextRange};
    use verso_core::geom::Point;
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = test_reader("preview-ribbon");
    r.pages = 20;
    r.layout = LayoutState::Idle { trying: false };
    r.target = 5;
    r.shown = Some(test_page(1, 5));
    r.cache.insert(test_page(1, 5), (5, 0));
    r.annotations.ready = true;
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(Point::new(598, 2)), cx);
        r.on_gesture(Gesture::Tap(Point::new(598, 2)), cx);
    });
    let request = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Opening(request) => Some(request),
            _ => None,
        })
        .expect("corner tap asks for opening words");
    test_cx(&theme, |cx| {
        r.receive(
            Reply::Opening {
                request,
                result: Ok(Opening {
                    range: TextRange { start: Position("/anchor".into()), end: Position("/anchor/1".into()) },
                    text: "Opening words".into(),
                    offset: None,
                }),
            },
            cx,
        );
    });
    r.annotations.pending = false;
    assert!(r.annotations.bookmarked(5) && r.page_bookmarked(), "page 5 bookmarked before preview");
    assert!(!r.annotations.bookmarked(3), "page 3 not bookmarked in old layout");
    r.text(&theme);
    let layout = step_size(&mut r, &theme, &commands);
    assert!(matches!(layout, Command::Layout { preview: true, .. }), "partial preview layout");
    test_cx(&theme, |cx| r.receive(Reply::Preview(test_page(2, 3)), cx));
    assert_eq!(r.shown.as_ref().unwrap().number, 3, "preview page on screen");
    assert!(r.layout.trying(), "text settings being tried");
    assert!(r.page_bookmarked(), "the ribbon stays");
    drop(r);
    remove_store("preview-ribbon");
}
