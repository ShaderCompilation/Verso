//! Temporary mid-page reading mark: margin long-press, drag, toggle, draw and
//! auto-clear on page turn.

use super::*;
use crate::gfx::{Canvas, IconRenderer, TextRenderer};
use crate::screens::reader::reading_mark::{detect_line_centers, dot_center, text_scan_range};
use verso_core::geom::Point;
use verso_core::store::{MarginSide, ReadingMark};

/// Paints a horizontal band of ink across the text column on a 600x800 Gray8 page.
fn paint_band(pixels: &mut [u8], x0: usize, x1: usize, y0: usize, y1: usize, gray: u8) {
    for y in y0..=y1 {
        for x in x0..x1 {
            pixels[y * 600 + x] = gray;
        }
    }
}

fn ready_reader(name: &str) -> (Reader, std::sync::mpsc::Receiver<Command>, Theme) {
    let (mut r, commands) = test_reader(name);
    let theme = Theme::for_dpi(150);
    r.pages = 10;
    r.layout = LayoutState::Idle { trying: false };
    r.target = 5;
    r.shown = Some(test_page(1, 5));
    r.cache.insert(test_page(1, 5), (5, 0));
    r.cache.insert(test_page(1, 6), (5, 0));
    (r, commands, theme)
}

#[test]
fn margin_long_press_places_drags_draws_and_toggles_dot() {
    let (mut r, commands, theme) = ready_reader("reading-mark-basic");
    let geometry = r.page_geometry(theme.dpi);
    let left_p = Point::new(geometry.side / 2, 320);

    // Long-press in the left margin places a dot without starting selection.
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(left_p), cx);
        r.on_gesture(Gesture::LongPress(left_p), cx);
        r.on_gesture(Gesture::End(left_p), cx);
        assert!(*cx.needs_redraw);
    });
    assert!(commands.try_iter().all(|c| !matches!(c, Command::Select { .. })));
    let placed = r.reading_mark.mark.clone().expect("dot should be placed");
    assert_eq!(placed.side, MarginSide::Left);
    assert_eq!(placed.page_position, Position("page-5".into()));

    // Drawing paints the dot at its computed center on the matching page.
    let center = dot_center(&placed, r.screen, &geometry, &theme);
    let (mut canvas, mut text, mut icons) = (Canvas::new(600, 800), TextRenderer::new(), IconRenderer::default());
    let mut hints = vec![];
    r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, crate::i18n::L10n::english(), &mut hints));
    assert_eq!(canvas.gray_data()[(center.y * 600 + center.x) as usize], INK);
    assert!(hints.is_empty());

    // Long-press in the right margin moves the dot; dragging shifts it with Fast hint.
    let right_start = Point::new(r.screen.w - geometry.side / 2, 420);
    let right_drag = Point::new(r.screen.w - geometry.side / 2, 540);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(right_start), cx);
        r.on_gesture(Gesture::LongPress(right_start), cx);
        r.on_gesture(Gesture::Move(right_drag), cx);
    });
    let dragged = r.reading_mark.mark.clone().expect("dot should follow drag");
    assert_eq!(dragged.side, MarginSide::Right);
    assert!(dragged.y_bp > placed.y_bp);

    let mut drag_hints = vec![];
    r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, crate::i18n::L10n::english(), &mut drag_hints));
    assert!(drag_hints.iter().any(|u| u.mode == RefreshMode::Fast));

    // Lifting saves the drag; the app's fast debt cleans up its trail.
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::End(right_drag), cx);
    });
    assert!(!r.reading_mark.active());

    // Long-press inside the text column does not move the dot (routes to selection).
    let text_p = Point::new(300, 260);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(text_p), cx);
        r.on_gesture(Gesture::LongPress(text_p), cx);
        r.on_gesture(Gesture::End(text_p), cx);
    });
    assert_eq!(r.reading_mark.mark.as_ref(), Some(&dragged));
    assert!(commands.try_iter().any(|c| matches!(c, Command::Select { .. })));

    // Long-pressing near the existing dot removes it, and the held finger's
    // jitter doesn't put it back.
    let jitter = Point::new(right_drag.x + 1, right_drag.y + 1);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(right_drag), cx);
        r.on_gesture(Gesture::LongPress(right_drag), cx);
        r.on_gesture(Gesture::Move(jitter), cx);
        r.on_gesture(Gesture::End(jitter), cx);
    });
    assert!(r.reading_mark.mark.is_none());

    // With the setting off, a margin long-press is an ordinary one.
    r.settings.reading_mark = false;
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(left_p), cx);
        r.on_gesture(Gesture::LongPress(left_p), cx);
        r.on_gesture(Gesture::End(left_p), cx);
    });
    assert!(r.reading_mark.mark.is_none());

    remove_store("reading-mark-basic");
}

#[test]
fn page_turn_auto_clears_reading_mark_and_persists() {
    let (mut r, _commands, theme) = ready_reader("reading-mark-clear");
    let geometry = r.page_geometry(theme.dpi);
    let left_p = Point::new(geometry.side / 2, 400);

    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(left_p), cx);
        r.on_gesture(Gesture::LongPress(left_p), cx);
        r.on_gesture(Gesture::End(left_p), cx);
    });
    r.flush_position().expect("flush saved mark");
    let saved = r.store.book("book").reading_mark.expect("mark saved in BookState");
    assert_eq!(saved.side, MarginSide::Left);
    assert_eq!(saved.page_position, Position("page-5".into()));

    // A jump away and back (a link, Contents, Back) keeps the mark.
    test_cx(&theme, |cx| r.go_to(6, false, cx));
    assert_eq!(r.shown.as_ref().unwrap().number, 6);
    test_cx(&theme, |cx| r.go_to(5, false, cx));
    assert_eq!(r.shown.as_ref().unwrap().number, 5);
    assert_eq!(r.reading_mark.mark.as_ref(), Some(&saved));

    // Turning forward to page 6 auto-clears the mark in memory and on disk.
    tap_at(&mut r, &theme, Point::new(500, 400));
    assert_eq!(r.shown.as_ref().unwrap().number, 6);
    assert!(r.reading_mark.mark.is_none());
    r.flush_position().expect("flush cleared mark");
    assert!(r.store.book("book").reading_mark.is_none());

    // Restoring a mark whose page_position doesn't match the shown page draws nothing.
    r.reading_mark(Some(ReadingMark {
        side: MarginSide::Left,
        y_bp: 5000,
        page_position: Position("page-5".into()),
        anchor: None,
    }));
    let center = dot_center(r.reading_mark.mark.as_ref().unwrap(), r.screen, &geometry, &theme);
    let (mut canvas, mut text, mut icons) = (Canvas::new(600, 800), TextRenderer::new(), IconRenderer::default());
    let mut hints = vec![];
    r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, crate::i18n::L10n::english(), &mut hints));
    assert_eq!(canvas.gray_data()[(center.y * 600 + center.x) as usize], 255);

    remove_store("reading-mark-clear");
}

#[test]
fn margin_long_press_snaps_to_nearest_line_center_and_moves_to_adjacent_line() {
    let (mut r, _commands, theme) = ready_reader("reading-mark-snap");
    let geometry = r.page_geometry(theme.dpi);
    let mut page = (*test_page(1, 5)).clone();
    let mut pixels = vec![255u8; 600 * 800];
    let (x0, x1) = (geometry.side as usize + 4, (600 - geometry.side) as usize - 4);
    // Line 1: dense x-height at y=200..=214, plus sparse descender tail at y=215..=219.
    paint_band(&mut pixels, x0, x1, 200, 214, 0);
    paint_band(&mut pixels, x0, x0 + 30, 215, 219, 0);
    // Line 2: close below at y=236..=250 (22 px / ~3.7 mm below line 1 center).
    paint_band(&mut pixels, x0, x1, 236, 250, 0);
    // Tall illustration block at y=400..=560 (> 18 mm at 150 dpi): ignored by line detection.
    paint_band(&mut pixels, x0, x1, 400, 560, 0);
    page.pixels = pixels.into();
    let page = Arc::new(page);
    r.shown = Some(page.clone());

    let lines = detect_line_centers(
        &page,
        r.screen,
        &geometry,
        &theme,
        text_scan_range(r.screen, &geometry, MarginSide::Left, 1, 0),
    );
    assert_eq!(lines.len(), 2, "expected 2 text lines and skipped illustration, got {lines:?}");
    // Weighted center stays inside the dense x-height body (near 207) rather than
    // being dragged to the geometric midpoint (210) by the sparse descender.
    assert!((lines[0] - 207).abs() <= 1, "line 1 optical center: {}", lines[0]);
    assert_eq!(lines[1], 243);

    // Long-pressing in the gap between lines (y=220, closer to line 1) snaps to line 1.
    let gap_near_1 = Point::new(geometry.side / 2, 220);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(gap_near_1), cx);
        r.on_gesture(Gesture::LongPress(gap_near_1), cx);
        r.on_gesture(Gesture::End(gap_near_1), cx);
    });
    let c1 = dot_center(r.reading_mark.mark.as_ref().unwrap(), r.screen, &geometry, &theme);
    assert!((c1.y - lines[0]).abs() <= 1, "expected snap to line 1 ({}), got {}", lines[0], c1.y);

    // Long-pressing on the adjacent line 2 moves the dot there instead of deleting it.
    let on_line_2 = Point::new(geometry.side / 2, 240);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(on_line_2), cx);
        r.on_gesture(Gesture::LongPress(on_line_2), cx);
        r.on_gesture(Gesture::End(on_line_2), cx);
    });
    let c2 = dot_center(r.reading_mark.mark.as_ref().unwrap(), r.screen, &geometry, &theme);
    assert!((c2.y - lines[1]).abs() <= 1, "expected move to line 2 ({}), got {}", lines[1], c2.y);

    // Long-pressing the same line 2 again toggles the dot off.
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(on_line_2), cx);
        r.on_gesture(Gesture::LongPress(on_line_2), cx);
        r.on_gesture(Gesture::End(on_line_2), cx);
    });
    assert!(r.reading_mark.mark.is_none());

    // Long-pressing beside the skipped illustration falls back to raw touch y (y=480).
    let beside_image = Point::new(geometry.side / 2, 480);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(beside_image), cx);
        r.on_gesture(Gesture::LongPress(beside_image), cx);
        r.on_gesture(Gesture::End(beside_image), cx);
    });
    let ci = dot_center(r.reading_mark.mark.as_ref().unwrap(), r.screen, &geometry, &theme);
    assert!((ci.y - 480).abs() <= 1, "expected unsnapped fallback at 480, got {}", ci.y);

    remove_store("reading-mark-snap");
}
#[test]
fn two_page_reading_mark_snaps_to_its_own_page() {
    let (mut r, _commands) = test_reader("reading-mark-two-pages");
    let theme = Theme::for_dpi(300);
    r.screen = verso_core::geom::Rect::new(0, 0, 1200, 800);
    r.dpi = 300;
    r.settings.page_layout.two_pages = true;
    r.columns = 2;
    r.pages = 10;
    r.layout = LayoutState::Idle { trying: false };
    let geometry = r.page_geometry(theme.dpi);
    let mut page = (*test_page(1, 5)).clone();
    let mut pixels = vec![255u8; 1200 * 800];
    let paint = |pixels: &mut [u8], (x0, x1): (i32, i32), y0: usize, y1: usize| {
        for y in y0..=y1 {
            for x in (x0 + 4)..(x1 - 4) {
                pixels[y * 1200 + x as usize] = 0;
            }
        }
    };
    let font_px = r.font_px();
    let left = text_scan_range(r.screen, &geometry, MarginSide::Left, 2, font_px);
    let right = text_scan_range(r.screen, &geometry, MarginSide::Right, 2, font_px);
    paint(&mut pixels, left, 200, 214);
    paint(&mut pixels, right, 260, 274);
    page.pixels = pixels.into();
    let page = Arc::new(page);
    r.shown = Some(page.clone());
    assert_eq!(detect_line_centers(&page, r.screen, &geometry, &theme, left), vec![207]);
    assert_eq!(detect_line_centers(&page, r.screen, &geometry, &theme, right), vec![267]);
    let left_p = Point::new(geometry.side / 2, 260);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(left_p), cx);
        r.on_gesture(Gesture::LongPress(left_p), cx);
        r.on_gesture(Gesture::End(left_p), cx);
    });
    let placed = r.reading_mark.mark.clone().expect("dot placed in the left margin");
    assert_eq!(placed.side, MarginSide::Left);
    let center = dot_center(&placed, r.screen, &geometry, &theme);
    assert!((center.y - 207).abs() <= 1, "snapped to the left page line: {}", center.y);
    let right_p = Point::new(r.screen.w - geometry.side / 2, 207);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(right_p), cx);
        r.on_gesture(Gesture::LongPress(right_p), cx);
        r.on_gesture(Gesture::End(right_p), cx);
    });
    let placed = r.reading_mark.mark.clone().expect("dot placed in the right margin");
    assert_eq!(placed.side, MarginSide::Right);
    let center = dot_center(&placed, r.screen, &geometry, &theme);
    assert!((center.y - 267).abs() <= 1, "snapped to the right page line: {}", center.y);
    remove_store("reading-mark-two-pages");
}

use verso_core::document::{Selection, SelectionQuery, TextRange};

fn word(range: &TextRange, page: usize, rect: Rect) -> Selection {
    Selection {
        range: range.clone(),
        text: String::new(),
        start_page: page,
        end_page: page,
        start_visible: true,
        end_visible: true,
        start_rtl: false,
        end_rtl: false,
        rects: vec![rect],
        context: None,
        offset: None,
    }
}

#[test]
fn anchored_reading_mark_captures_word_with_retry_and_relocates_after_rotation() {
    let (mut r, commands, theme) = ready_reader("reading-mark-rotate");
    let geometry = r.page_geometry(theme.dpi);
    let mut page = (*test_page(1, 5)).clone();
    let mut pixels = vec![255u8; 600 * 800];
    let (x0, x1) = (geometry.side as usize + 4, (600 - geometry.side) as usize - 4);
    paint_band(&mut pixels, x0, x1, 200, 214, 0);
    page.pixels = pixels.into();
    r.shown = Some(Arc::new(page));

    // Long-press and release on line 1 (y~207): requests a Word anchor on that line.
    let left_p = Point::new(geometry.side / 2, 207);
    test_cx(&theme, |cx| {
        r.on_gesture(Gesture::Down(left_p), cx);
        r.on_gesture(Gesture::LongPress(left_p), cx);
        r.on_gesture(Gesture::End(left_p), cx);
    });
    let first_req = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Select { request, query: SelectionQuery::Word(p) } => Some((request, p)),
            _ => None,
        })
        .expect("should request a Word anchor on release");
    assert_eq!(first_req.1.y, 207);

    // First candidate hits punctuation (Ok(None)): retries at a second x on the same line.
    test_cx(&theme, |cx| {
        r.receive(Reply::Selection { request: first_req.0, result: Ok(None) }, cx);
    });
    let retry_req = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Select { request, query: SelectionQuery::Word(p) } => Some((request, p)),
            _ => None,
        })
        .expect("should retry anchor at another x on the same line");
    assert_eq!(retry_req.1.y, 207);
    assert_ne!(retry_req.1.x, first_req.1.x);

    // Reply with the anchored TextRange: stored on the mark and persisted.
    let anchor =
        TextRange { start: Position("/body/p[10]/text().0".into()), end: Position("/body/p[10]/text().5".into()) };
    let word_sel = word(&anchor, 5, Rect::new(100, 200, 50, 15));
    let mut split = word_sel.clone();
    split.rects.insert(0, Rect::new(500, 170, 40, 15));
    test_cx(&theme, |cx| {
        r.receive(Reply::Selection { request: retry_req.0, result: Ok(Some(split)) }, cx);
    });
    let request = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Select { request, query: SelectionQuery::Word(p) } if p.y == 207 => Some(request),
            _ => None,
        })
        .expect("skip a word starting on the previous line");
    test_cx(&theme, |cx| {
        r.receive(Reply::Selection { request, result: Ok(Some(word_sel)) }, cx);
    });
    r.flush_position().expect("flush anchored mark");
    let saved = r.store.book("book").reading_mark.expect("anchored mark persisted");
    assert_eq!(saved.anchor.as_ref(), Some(&anchor));

    // Simulate screen rotation: new Reader rebuilt in Landscape (800x600) with
    // restored mark, receiving a reflowed page whose start position changed
    // and where the anchored line moved to y~367.
    let (mut rotated, rot_commands) = test_reader("reading-mark-rotate");
    rotated.screen = Rect::new(0, 0, 800, 600);
    rotated.pages = 12;
    rotated.layout = LayoutState::Idle { trying: false };
    rotated.target = 6;
    rotated.cache.reset(2);
    rotated.reading_mark(Some(saved));
    let rot_geom = rotated.page_geometry(theme.dpi);
    let mut rot_page = (*test_page(2, 6)).clone();
    rot_page.position = Position("landscape-page-6".into());
    let mut rot_pixels = vec![255u8; 800 * 600];
    let (rx0, rx1) = (rot_geom.side as usize + 4, (800 - rot_geom.side) as usize - 4);
    for y in 360..=374 {
        for x in rx0..rx1 {
            rot_pixels[y * 800 + x] = 0;
        }
    }
    rot_page.pixels = rot_pixels.into();
    test_cx(&theme, |cx| {
        rotated.receive(Reply::Page(Arc::new(rot_page)), cx);
    });

    // Displaying the reflowed page requests SelectionQuery::Geometry(anchor).
    let geo_req = rot_commands
        .try_iter()
        .find_map(|c| match c {
            Command::Select { request, query: SelectionQuery::Geometry(range) } if range == anchor => Some(request),
            _ => None,
        })
        .expect("should relocate anchored mark via Geometry query");

    let geo_sel = word(&anchor, 6, Rect::new(120, 360, 50, 15));
    test_cx(&theme, |cx| {
        rotated.receive(Reply::Selection { request: geo_req, result: Ok(Some(geo_sel)) }, cx);
        assert!(*cx.needs_redraw);
    });

    // Mark moved to the new page_position and snapped to y~367, and draws there.
    let relocated = rotated.reading_mark.mark.as_ref().expect("mark survives rotation");
    assert_eq!(relocated.page_position, Position("landscape-page-6".into()));
    assert_eq!(relocated.anchor.as_ref(), Some(&anchor));
    let center = dot_center(relocated, rotated.screen, &rot_geom, &theme);
    assert!((center.y - 367).abs() <= 1, "dot relocated to line y=367, got {}", center.y);

    let (mut canvas, mut text, mut icons) = (Canvas::new(800, 600), TextRenderer::new(), IconRenderer::default());
    let mut hints = vec![];
    rotated.draw(&mut DrawCx::new(
        &mut canvas,
        &mut text,
        &mut icons,
        &theme,
        crate::i18n::L10n::english(),
        &mut hints,
    ));
    assert_eq!(canvas.gray_data()[(center.y * 800 + center.x) as usize], INK);

    remove_store("reading-mark-rotate");
}

#[test]
fn font_size_relayout_anchors_at_reading_mark_and_relocates_dot() {
    let (mut r, commands, theme) = ready_reader("reading-mark-relayout");
    let geometry = r.page_geometry(theme.dpi);
    let anchor =
        TextRange { start: Position("/body/p[12]/text().0".into()), end: Position("/body/p[12]/text().6".into()) };
    let mark = ReadingMark {
        side: MarginSide::Left,
        y_bp: 2000,
        page_position: Position("page-5".into()),
        anchor: Some(anchor.clone()),
    };
    r.reading_mark(Some(mark));

    let mut page = (*test_page(1, 5)).clone();
    let mut pixels = vec![255u8; 600 * 800];
    let (x0, x1) = (geometry.side as usize + 4, (600 - geometry.side) as usize - 4);
    paint_band(&mut pixels, x0, x1, 240, 254, 0);
    page.pixels = pixels.clone().into();
    r.shown = Some(Arc::new(page));
    r.anchor = Position("page-5".into());
    r.reading_mark.maybe_relocate(r.shown.as_ref().unwrap(), &r.worker);
    let request = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Select { request, .. } => Some(request),
            _ => None,
        })
        .unwrap();
    let initial = word(&anchor, 5, Rect::new(120, 140, 50, 15));
    test_cx(&theme, |cx| r.receive(Reply::Selection { request, result: Ok(Some(initial)) }, cx));
    let mark = r.reading_mark.mark.clone().unwrap();

    // 1. Both preview and finalized layouts anchor at anchor.start on the marked page,
    // and draw() hides the stale dot while trying_text().
    r.overlay =
        Overlay::Text(Box::new(TextSheet::new(&theme, r.screen, &r.settings.typography, crate::i18n::L10n::english())));
    r.layout = LayoutState::Idle { trying: true };
    r.send_layout(true);
    let preview_pos = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Layout { position, preview: true, .. } => Some(position),
            _ => None,
        })
        .expect("preview layout sent");
    assert_eq!(preview_pos, anchor.start);

    let (mut canvas, mut text, mut icons) = (Canvas::new(600, 800), TextRenderer::new(), IconRenderer::default());
    let mut hints = vec![];
    let stale_center = dot_center(&mark, r.screen, &geometry, &theme);
    r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, crate::i18n::L10n::english(), &mut hints));
    assert_ne!(canvas.gray_data()[(stale_center.y * 600 + stale_center.x) as usize], INK);

    r.close_text();
    let final_gen = r.cache.generation;
    let final_pos = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Layout { position, preview: false, .. } => Some(position),
            _ => None,
        })
        .expect("final layout sent");
    assert_eq!(final_pos, anchor.start);

    // 2. Delivering the finalized page relocates and draws the dot on the anchored line.
    let mut relaid = (*test_page(final_gen, 5)).clone();
    relaid.position = Position("relaid-page-5".into());
    relaid.pixels = pixels.clone().into();
    test_cx(&theme, |cx| {
        r.receive(Reply::Page(Arc::new(relaid)), cx);
    });
    let geo_req = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Select { request, query: SelectionQuery::Geometry(range) } if range == anchor => Some(request),
            _ => None,
        })
        .expect("relocate query sent");
    let geo_sel = word(&anchor, 5, Rect::new(120, 240, 50, 15));
    test_cx(&theme, |cx| {
        r.receive(Reply::Selection { request: geo_req, result: Ok(Some(geo_sel)) }, cx);
        assert!(*cx.needs_redraw);
    });
    let relocated = r.reading_mark.mark.clone().expect("mark kept");
    assert_eq!(relocated.page_position, Position("relaid-page-5".into()));
    let new_center = dot_center(&relocated, r.screen, &geometry, &theme);
    assert!((new_center.y - 247).abs() <= 1, "got {}", new_center.y);
    let mut canvas = Canvas::new(600, 800);
    r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, crate::i18n::L10n::english(), &mut hints));
    assert_eq!(canvas.gray_data()[(new_center.y * 600 + new_center.x) as usize], INK);

    // 2b. A second consecutive relayout still anchors at anchor.start even
    // though display() keeps self.anchor at the original page start.
    r.layout = LayoutState::Idle { trying: true };
    r.send_layout(true);
    test_cx(&theme, |cx| r.receive(Reply::Preview(test_page(final_gen, 7)), cx));
    assert_eq!(r.shown.as_ref().unwrap().number, 7);
    r.close_text();
    let second_pos = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Layout { position, preview: false, .. } => Some(position),
            _ => None,
        })
        .expect("second layout sent");
    assert_eq!(second_pos, anchor.start);

    // A preview can also finish as a full layout. After closing the sheet
    // and jumping elsewhere its pin must no longer override that page.
    r.shown = Some(Arc::new(Page { position: relocated.page_position.clone(), ..(*test_page(final_gen, 5)).clone() }));
    r.layout = LayoutState::Idle { trying: true };
    r.send_layout(true);
    r.layout.landed(true);
    r.close_text();
    let generation = r.cache.generation;
    r.shown = Some(Arc::new(Page {
        position: Position("other-page-9".into()),
        pixels: pixels.clone().into(),
        ..(*test_page(generation, 9)).clone()
    }));
    r.anchor = Position("other-page-9".into());
    r.send_layout(false);
    let other_pos = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Layout { position, preview: false, .. } => Some(position),
            _ => None,
        })
        .expect("other page layout sent");
    assert_eq!(other_pos, Position("other-page-9".into()));

    // 4. If Geometry(anchor) reports the anchor is on another page on this generation,
    // draw() hides the dot even if page.position still equals mark.page_position.
    let same_pos_page = Arc::new(Page {
        position: relocated.page_position.clone(),
        pixels: pixels.into(),
        ..(*test_page(generation, 5)).clone()
    });
    r.layout = LayoutState::Idle { trying: false };
    r.shown = Some(same_pos_page.clone());
    r.reading_mark(Some(relocated));
    r.reading_mark.maybe_relocate(&same_pos_page, &r.worker);
    let away_req = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Select { request, query: SelectionQuery::Geometry(range) } if range == anchor => Some(request),
            _ => None,
        })
        .expect("away relocate query sent");
    let away_sel = Selection {
        range: anchor,
        text: String::new(),
        start_page: 6,
        end_page: 6,
        start_visible: false,
        end_visible: false,
        start_rtl: false,
        end_rtl: false,
        rects: vec![],
        context: None,
        offset: None,
    };
    test_cx(&theme, |cx| {
        r.receive(Reply::Selection { request: away_req, result: Ok(Some(away_sel)) }, cx);
    });
    let mut canvas = Canvas::new(600, 800);
    r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, crate::i18n::L10n::english(), &mut hints));
    assert_ne!(canvas.gray_data()[(new_center.y * 600 + new_center.x) as usize], INK);

    // The invisible mark must not intercept a press at its old coordinates.
    test_cx(&theme, |cx| {
        assert!(r.margin_long_press(new_center, cx));
    });
    assert!(r.reading_mark.mark.as_ref().unwrap().anchor.is_none());
    // A relayout while holding the mark must not leave an obsolete word
    // request waiting for a reply that the book thread will never send.
    r.relayout();
    test_cx(&theme, |cx| {
        r.reading_mark_touch(&Gesture::End(new_center), cx);
    });
    assert!(!r.reading_mark.busy());
    remove_store("reading-mark-relayout");
}
