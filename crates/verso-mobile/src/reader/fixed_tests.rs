//! Fixed-page rendering (PDF and comic): shared defaults, per-book overrides
//! and reset, manual/auto crop, contrast, inversion, stale-tile rejection,
//! and reading-settings reset keeping per-book choices.

use std::sync::Arc;

use verso_core::document::pdf;
use verso_core::geom::Rect;
use verso_core::lock::MutexExt;

use super::tests::{Shelf, closed, endings, flushed, laid_out, present};
use crate::settings::{FixedCrop, FixedFit, FixedLayout, FixedPageView, fixed_page_limits};

#[test]
fn shared_defaults_per_book_override_and_reset() {
    let shelf = Shelf::new(&["text.pdf", "comic.cbz"]);

    // Fresh defaults are Page, Off crop, 4% trim, 100% contrast, invert off.
    let limits = fixed_page_limits();
    assert_eq!((limits.trim.min, limits.trim.max, limits.trim.default), (0, 24, 4));
    assert_eq!((limits.contrast.min, limits.contrast.max, limits.contrast.default), (60, 180, 100));

    let session = shelf.open("text.pdf");
    let (layout, first) = laid_out(&session);
    assert!(layout.fixed);
    assert_eq!(layout.fixed_view, Some(FixedPageView::default()));
    assert!(!layout.fixed_customized);
    assert_eq!(layout.background_color, 0xFFFF_FFFF);
    assert!(present(&session, &first));

    // Changing shared defaults updates an uncustomized open PDF live.
    let mut settings = shelf.app.settings().unwrap();
    settings.fixed_view = FixedPageView {
        fit: FixedFit::Width,
        crop: FixedCrop::Auto,
        contrast: 140,
        invert: true,
        ..FixedPageView::default()
    };
    let shared_view = settings.fixed_view;
    shelf.app.update_settings(settings).unwrap();
    assert!(session.settings_changed().unwrap());

    let (updated, page_after_default) = laid_out(&session);
    assert!(updated.generation > layout.generation, "view change bumps generation");
    assert_eq!(updated.fixed_view, Some(shared_view));
    assert!(!updated.fixed_customized);
    assert_eq!(updated.background_color, 0xFF00_0000);
    assert_eq!(updated.text_color, 0xFFFF_FFFF);

    // Stale tiles from the old generation are rejected and cannot be presented.
    assert!(session.pixels(first.generation, first.page, first.part).unwrap().is_none());
    assert!(!present(&session, &first));
    assert!(present(&session, &page_after_default));

    // Pixels of the inverted page have opaque black margins.
    let inv_pixels = session
        .pixels(page_after_default.generation, page_after_default.page, page_after_default.part)
        .unwrap()
        .expect("inverted page pixels");
    assert_eq!(&inv_pixels.rgba()[0..4], &[0, 0, 0, 255]);

    // Customize this PDF only with Manual crop, normal polarity, and Page fit.
    let custom = FixedPageView {
        fit: FixedFit::Page,
        crop: FixedCrop::Manual,
        crop_left: 10,
        crop_top: 12,
        crop_right: 8,
        crop_bottom: 6,
        contrast: 120,
        invert: false,
        ..FixedPageView::default()
    };
    assert!(session.set_fixed_view(custom).unwrap());
    let (custom_layout, custom_page) = laid_out(&session);
    assert!(custom_layout.generation > updated.generation);
    assert_eq!(custom_layout.fixed_view, Some(custom));
    assert!(custom_layout.fixed_customized);
    assert_eq!(custom_layout.background_color, 0xFFFF_FFFF);
    assert!(
        session
            .pixels(page_after_default.generation, page_after_default.page, page_after_default.part)
            .unwrap()
            .is_none()
    );
    assert!(!present(&session, &page_after_default));
    assert!(present(&session, &custom_page));
    assert!(flushed(&session));

    // Reopening keeps the per-book override and ignores a later shared default change.
    session.close_book().unwrap();
    closed(&session);
    let mut settings = shelf.app.settings().unwrap();
    settings.fixed_view = FixedPageView { fit: FixedFit::Width, crop: FixedCrop::Off, ..FixedPageView::default() };
    let newer_default = settings.fixed_view;
    shelf.app.update_settings(settings).unwrap();

    let reopened = shelf.open("text.pdf");
    let (reopened_layout, _) = laid_out(&reopened);
    assert!(reopened_layout.fixed_customized);
    assert_eq!(reopened_layout.fixed_view, Some(custom));

    // Changing shared defaults while a book is customized leaves that book alone.
    let mut settings = shelf.app.settings().unwrap();
    settings.fixed_view = FixedPageView { fit: FixedFit::Page, crop: FixedCrop::Auto, ..FixedPageView::default() };
    shelf.app.update_settings(settings).unwrap();
    assert!(!reopened.settings_changed().unwrap(), "customized book ignores shared default changes");
    let mut settings = shelf.app.settings().unwrap();
    settings.fixed_view = newer_default;
    shelf.app.update_settings(settings).unwrap();
    assert!(!reopened.settings_changed().unwrap());

    // Resetting reading settings resets shared defaults (with Undo) without touching the book override.
    let reset = shelf.app.reset_reading_settings().unwrap();
    assert_eq!(shelf.app.settings().unwrap().fixed_view, FixedPageView::default());
    // Shelf uses non-default page_layout, so settings_changed may relayout for chapter marks,
    // while keeping this book's own fixed_view override intact.
    if reopened.settings_changed().unwrap() {
        let (after_global_reset, _) = laid_out(&reopened);
        assert!(after_global_reset.fixed_customized);
        assert_eq!(after_global_reset.fixed_view, Some(custom));
    }
    assert!(shelf.app.undo_reading_reset(reset).unwrap());
    assert_eq!(shelf.app.settings().unwrap().fixed_view, newer_default);
    let _ = reopened.settings_changed().unwrap();

    // Resetting for this book restores the current shared default and keeps cached crop boxes.
    let had_boxes = shelf.saved(&reopened).and_then(|s| s.pdf).and_then(|p| p.boxes).is_some();
    assert!(had_boxes, "auto-crop boxes were cached");
    assert!(reopened.reset_fixed_view().unwrap());
    let (reset_layout, _) = laid_out(&reopened);
    assert!(!reset_layout.fixed_customized);
    assert_eq!(reset_layout.fixed_view, Some(newer_default));
    assert!(flushed(&reopened));
    let after_reset = shelf.saved(&reopened).and_then(|s| s.pdf).expect("pdf record kept");
    assert!(!after_reset.customized);
    assert!(after_reset.boxes.is_some(), "cached auto-crop boxes survive per-book reset");
    reopened.close_book().unwrap();
    closed(&reopened);

    // Comics share the exact same defaults and support invert/crop.
    let comic = shelf.open("comic.cbz");
    let (comic_layout, _) = laid_out(&comic);
    assert!(comic_layout.fixed);
    assert!(!comic_layout.fixed_customized);
    assert_eq!(comic_layout.fixed_view, Some(newer_default));
    comic.close_book().unwrap();
    closed(&comic);
}

#[test]
fn contrast_change_bumps_generation_and_clamps_bounds() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = shelf.open("text.pdf");
    let (first_layout, first_page) = laid_out(&session);
    let normal_px = session.pixels(first_page.generation, first_page.page, first_page.part).unwrap().unwrap();
    assert!(present(&session, &first_page));

    let out_of_range = FixedPageView {
        crop: FixedCrop::Manual,
        crop_left: 99,
        crop_right: 99,
        contrast: 500,
        ..FixedPageView::default()
    };
    assert!(session.set_fixed_view(out_of_range).unwrap());
    let (high_layout, high_page) = laid_out(&session);
    assert!(high_layout.generation > first_layout.generation);
    assert_eq!(
        high_layout.fixed_view,
        Some(FixedPageView {
            crop: FixedCrop::Manual,
            crop_left: 24,
            crop_right: 24,
            contrast: 180,
            ..FixedPageView::default()
        })
    );
    assert!(session.pixels(first_page.generation, first_page.page, first_page.part).unwrap().is_none());
    let high_px = session.pixels(high_page.generation, high_page.page, high_page.part).unwrap().unwrap();
    assert_ne!(normal_px.rgba(), high_px.rgba());
    session.close_book().unwrap();
    closed(&session);
}

fn wait_viewport(session: &super::ReaderSession) -> super::FixedViewport {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut last = None;
    while std::time::Instant::now() < deadline {
        for event in session.drain().unwrap() {
            if let super::ReaderEvent::FixedViewport { viewport } = event {
                last = Some(viewport);
            }
        }
        if let Some(vp) = last {
            return vp;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("timed out waiting for FixedViewport");
}

#[derive(Default)]
struct StepUpdate {
    step: Option<(u32, u32, u32)>,
    vp: Option<super::FixedViewport>,
    page: Option<super::ReaderPage>,
}

fn wait_step_and_viewport(session: &super::ReaderSession) -> StepUpdate {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut out = StepUpdate::default();
    while std::time::Instant::now() < deadline {
        for event in session.drain().unwrap() {
            match event {
                super::ReaderEvent::FixedViewStep { page: p, view, views } => out.step = Some((p, view, views)),
                super::ReaderEvent::FixedViewport { viewport } => out.vp = Some(viewport),
                super::ReaderEvent::Page { page: p } => out.page = Some(p),
                _ => {}
            }
        }
        if out.vp.is_some() && (out.page.is_some() || out.step.is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    out
}

#[test]
fn zoom_steps_reverse_rtl_rotation_and_double_tap() {
    let shelf = Shelf::new(&["text.pdf", "comic.cbz"]);
    let session = shelf.open("text.pdf");
    let (layout, first) = laid_out(&session);
    assert_eq!(layout.fixed_view.unwrap().zoom, 180);
    let initial_vp = wait_viewport(&session);
    assert_eq!(initial_vp.cols * initial_vp.rows, 1);

    // Double-tap on Page fit switches to Width (when wider slack exists) or Zoom ×2.
    assert!(session.double_tap_fixed(150.0, 200.0).unwrap());
    let after_dt = wait_step_and_viewport(&session).vp.unwrap();
    assert!(after_dt.scale > initial_vp.base_scale * 1.01);

    // Zoom to 220% without tearing down the layout generation.
    let gen_before = layout.generation;
    assert!(session.set_fixed_zoom_pan(FixedFit::Zoom, 220, 0.0, 0.0).unwrap());
    let zoomed = wait_step_and_viewport(&session);
    let zoomed_vp = zoomed.vp.unwrap();
    assert_eq!(zoomed_vp.generation, gen_before, "zoom keeps the same generation");
    assert_eq!(zoomed_vp.zoom, 220);
    let total = (zoomed_vp.cols * zoomed_vp.rows) as usize;
    assert!(total > 1, "220% zoom creates multiple overlapping stops");
    assert!(zoomed.page.unwrap().revision > first.revision);

    // Step forward through every stop on page 0 until turning to page 1.
    let mut visited = vec![(zoomed_vp.pan_x, zoomed_vp.pan_y)];
    for expected_idx in 1..total {
        assert!(session.turn(true).unwrap());
        let update = wait_step_and_viewport(&session);
        let vp = update.vp.unwrap();
        assert_eq!(update.step, Some((1, expected_idx as u32 + 1, total as u32)));
        visited.push((vp.pan_x, vp.pan_y));
    }
    assert_eq!(*visited.last().unwrap(), (1.0, 1.0), "last stop reaches bottom-right edge");

    // One more forward turn enters page 1 at top-left (0, 0).
    assert!(session.turn(true).unwrap());
    let (_, p1_vp) = {
        let (_, p1_page) = {
            let mut got = None;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while std::time::Instant::now() < deadline {
                for ev in session.drain().unwrap() {
                    if let super::ReaderEvent::Page { page } = ev
                        && page.page == 1
                    {
                        got = Some(page);
                    }
                }
                if got.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            ((), got.expect("turned to page 1"))
        };
        let vp = wait_viewport(&session);
        (p1_page, vp)
    };
    assert_eq!(p1_vp.page, 1);
    assert_eq!((p1_vp.pan_x, p1_vp.pan_y), (0.0, 0.0));

    // Stepping backward from page 1 enters page 0 at its far bottom-right edge (1, 1).
    assert!(session.turn(false).unwrap());
    let back_vp = {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut got = None;
        while std::time::Instant::now() < deadline {
            for ev in session.drain().unwrap() {
                if let super::ReaderEvent::FixedViewport { viewport } = ev
                    && viewport.page == 0
                {
                    got = Some(viewport);
                }
            }
            if got.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        got.expect("returned to page 0")
    };
    assert_eq!((back_vp.pan_x, back_vp.pan_y), (1.0, 1.0));

    // Rotating the screen keeps the exact fractional edge (1.0, 1.0) in view.
    session.resize(super::ReaderScreen { width: 800, height: 480, dpi: 160, header_outside: false }).unwrap();
    let (_, _) = laid_out(&session);
    let rotated_vp = wait_viewport(&session);
    assert_eq!((rotated_vp.pan_x, rotated_vp.pan_y), (1.0, 1.0));

    // Reverse traversal reaches back to (0, 0) without skipping the first/last step.
    let rev_total = (rotated_vp.cols * rotated_vp.rows) as usize;
    let mut rev_last = (rotated_vp.pan_x, rotated_vp.pan_y);
    for _ in 1..rev_total {
        assert!(session.turn(false).unwrap());
        let vp = wait_step_and_viewport(&session).vp.unwrap();
        rev_last = (vp.pan_x, vp.pan_y);
    }
    assert_eq!(rev_last, (0.0, 0.0));

    // Pinch clamps zoom to 100..=500 and never enables panel detection.
    assert!(session.commit_fixed_pinch(200.0, 200.0, 200.0, 200.0, 10.0).unwrap());
    let pinched_vp = wait_step_and_viewport(&session).vp.unwrap();
    assert_eq!(pinched_vp.zoom, 500);
    assert!(flushed(&session));
    let saved_pdf = shelf.saved(&session).and_then(|s| s.pdf).expect("saved pdf view");
    assert!(!saved_pdf.panels, "mobile never enables panel detection");

    // Double-tap while zoomed returns to Page fit.
    assert!(session.double_tap_fixed(200.0, 200.0).unwrap());
    let reset_vp = wait_step_and_viewport(&session).vp.unwrap();
    assert_eq!(reset_vp.cols * reset_vp.rows, 1);
    session.close_book().unwrap();
    closed(&session);

    // RTL comic starts at top-right (1.0, 0.0) and steps right-to-left then down.
    let comic = shelf.open("comic.cbz");
    let (_, _) = laid_out(&comic);
    assert!(comic.set_reading_direction(super::ReadingDirection::RightToLeft).unwrap());
    let (_, _) = {
        let mut got = None;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            for ev in comic.drain().unwrap() {
                if let super::ReaderEvent::FixedViewport { viewport } = ev {
                    got = Some(viewport);
                }
            }
            if got.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        ((), got.expect("comic viewport"))
    };
    assert!(comic.set_fixed_zoom_pan(FixedFit::Zoom, 240, 1.0, 0.0).unwrap());
    let rtl_start = wait_step_and_viewport(&comic).vp.unwrap();
    assert_eq!((rtl_start.pan_x, rtl_start.pan_y), (1.0, 0.0));
    assert!(rtl_start.cols > 1);
    assert!(comic.turn(true).unwrap());
    let rtl_next = wait_step_and_viewport(&comic).vp.unwrap();
    assert!(rtl_next.pan_x < rtl_start.pan_x, "RTL steps left first");
    comic.close_book().unwrap();
    closed(&comic);
}

/// Opens `text.pdf` in Continuous at Width fit, its pages taller than the
/// screen, with its first area drawn.
fn continuous(shelf: &Shelf) -> Arc<super::ReaderSession> {
    let session = shelf.open("text.pdf");
    let (layout, first) = laid_out(&session);
    assert!(layout.pages >= 2, "fixture must have multiple pages");
    assert!(present(&session, &first));
    let view = FixedPageView { fit: FixedFit::Width, layout: FixedLayout::Continuous, ..FixedPageView::default() };
    assert!(session.set_fixed_view(view).unwrap());
    let (layout, first) = laid_out(&session);
    assert_eq!(layout.fixed_view.map(|v| v.layout), Some(FixedLayout::Continuous));
    assert!(!present(&session, &first), "only a place counts in Continuous");
    drawn(&session);
    session
}

/// Waits until `verso-book` has nothing more to draw; the place and the events.
fn drawn(session: &super::ReaderSession) -> (super::FixedViewport, Vec<super::ReaderEvent>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut events = Vec::new();
    loop {
        events.extend(session.drain().unwrap());
        let area = session.state.lock_unpoisoned().continuous.area_id();
        // The screen takes each area as it comes.
        let taken = area.and_then(|id| session.area_pixels(id).unwrap());
        drop(taken);
        let drawing = session.state.lock_unpoisoned().continuous.drawing();
        if area.is_some() && !drawing {
            return (session.fixed_viewport().unwrap().unwrap(), events);
        }
        assert!(std::time::Instant::now() < deadline, "timed out drawing");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The screen rests at `place` of the latest area.
fn show(session: &super::ReaderSession, place: &super::FixedViewport) -> bool {
    show_as(session, place, true)
}

fn show_as(session: &super::ReaderSession, place: &super::FixedViewport, settled: bool) -> bool {
    let area = session.state.lock_unpoisoned().continuous.area_id().unwrap();
    session.presented_place(area, place.page, place.pan_x, place.pan_y, settled).unwrap()
}

/// Moves the place by `dy` as the screen does, over pages that are all alike.
fn scroll(session: &super::ReaderSession, dy: f32) -> bool {
    let (id, page, pan, slot, pages) = {
        let s = session.state.lock_unpoisoned();
        (s.continuous_ids().0, s.target.0, s.fixed_state.pan, s.continuous.slot(), s.pages)
    };
    let row = ((page as f32 + pan.1) * slot + dy).max(0.0) / slot;
    let (page, y) = if row >= pages as f32 { (pages - 1, 1.0) } else { (row as usize, row.fract()) };
    session.move_fixed_place(id, page as u32, pan.0, y, 0.0, dy).unwrap()
}

/// Whether the place is at the end of the book.
fn at_end(session: &super::ReaderSession) -> bool {
    session.state.lock_unpoisoned().continuous.at_end
}

#[test]
fn continuous_keeps_its_place_and_goes_past_the_end_only_with_a_separate_pull() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = continuous(&shelf);
    let (vp, _) = drawn(&session);
    assert!(vp.continuous);
    assert!(show(&session, &vp));

    for _ in 0..8 {
        assert!(scroll(&session, 90.0));
    }
    let (scrolled, events) = drawn(&session);
    assert!(endings(&events).1.is_empty());
    assert!(scrolled.page > 0 || scrolled.pan_y > 0.1, "scrolled forward: {scrolled:?}");
    assert!(show(&session, &scrolled));
    assert!(flushed(&session));
    let saved = shelf.saved(&session).expect("saved state after present");
    assert_eq!(saved.page, scrolled.page as usize);
    assert!((saved.fixed_offset.expect("persisted fixed_offset").y - scrolled.pan_y).abs() < 1e-3);

    // Zoom preserves the leading page; resize (rotation) the page and offset.
    assert!(session.commit_fixed_pinch(200.0, 200.0, 200.0, 200.0, 1.5).unwrap());
    let (zoomed, _) = drawn(&session);
    assert_eq!(zoomed.page, scrolled.page);
    assert!(zoomed.zoom_id > scrolled.zoom_id && zoomed.travel_x > 0.0, "{zoomed:?}");
    assert!(show(&session, &zoomed));
    session.resize(super::ReaderScreen { width: 800, height: 480, dpi: 160, header_outside: false }).unwrap();
    laid_out(&session);
    let (rotated, _) = drawn(&session);
    assert_eq!(rotated.page, zoomed.page);
    assert!((rotated.pan_y - zoomed.pan_y).abs() < 1e-2);
    assert!(show(&session, &rotated));
    assert!(flushed(&session));

    // Reopen restores leading page and fractional fixed_offset.
    session.close_book().unwrap();
    closed(&session);
    let reopened = shelf.open("text.pdf");
    let (layout, _) = laid_out(&reopened);
    assert_eq!(layout.fixed_view.map(|v| v.layout), Some(FixedLayout::Continuous));
    let (vp, _) = drawn(&reopened);
    assert_eq!(vp.page, rotated.page);
    assert!((vp.pan_y - rotated.pan_y).abs() < 1e-2);
    assert!(show(&reopened, &vp));

    // Part of the last page showing doesn't mark the book.
    assert!(reopened.go_to_page(layout.pages - 2).unwrap());
    settle(&reopened, "the page before the last", |s| s.announced.is_some_and(|(_, page, _)| page + 2 == s.pages));
    let mut vp = drawn(&reopened).0;
    while vp.page + 1 != layout.pages {
        assert!(scroll(&reopened, 60.0));
        vp = drawn(&reopened).0;
        assert!(show(&reopened, &vp));
        assert!(!at_end(&reopened));
    }
    assert!(flushed(&reopened));
    assert!(!shelf.saved(&reopened).unwrap().finished, "a partial reveal must not finish");
    reopened.foreground(false).unwrap();

    // Scrolling to the end in one gesture (even with huge overscroll) stops at the
    // end, and marks the book once that is on the screen, without going past it.
    assert!(scroll(&reopened, 50_000.0));
    let (end, events) = drawn(&reopened);
    assert!(endings(&events).1.is_empty(), "single gesture reaching end must not finish");
    assert_eq!(end.page + 1, layout.pages);
    assert!(at_end(&reopened));
    assert!(flushed(&reopened));
    assert!(!shelf.saved(&reopened).unwrap().finished, "the end isn't on the screen yet");
    reopened.foreground(false).unwrap();
    assert!(show_as(&reopened, &end, false));
    assert!(!reopened.pull_past_end().unwrap(), "a fling still runs");
    assert!(flushed(&reopened));
    assert!(shelf.saved(&reopened).unwrap().finished, "reading to the end marks the book");
    // Taken back, only another way to the end or the pull marks it again.
    assert!(reopened.undo_finish().unwrap());
    assert!(show(&reopened, &end));
    assert!(flushed(&reopened));
    assert!(!shelf.saved(&reopened).unwrap().finished);

    // Moving back from the end, a pull no longer goes past it.
    assert!(scroll(&reopened, -80.0));
    assert!(!reopened.pull_past_end().unwrap());
    let (back, _) = drawn(&reopened);
    assert!(show(&reopened, &back));

    // Back at the end, a pull goes past it once: not while the screen still
    // shows the place before.
    assert!(scroll(&reopened, 200.0));
    assert!(!reopened.pull_past_end().unwrap());
    let (end, events) = drawn(&reopened);
    assert!(at_end(&reopened) && endings(&events).1.is_empty());
    assert!(show(&reopened, &end));
    assert!(reopened.undo_finish().unwrap(), "scrolling back to the end marked it");
    assert!(reopened.pull_past_end().unwrap());
    assert!(!reopened.pull_past_end().unwrap());
    let (_, events) = drawn(&reopened);
    assert_eq!(endings(&events).1, vec![false], "a separate forward pull goes past the end");
    assert!(flushed(&reopened));
    assert!(shelf.saved(&reopened).unwrap().finished);

    // Turns stop at the same end: they mark it there, and the next goes past it.
    reopened.foreground(false).unwrap();
    assert!(reopened.undo_finish().unwrap());
    assert!(reopened.go_to_page(layout.pages - 2).unwrap());
    settle(&reopened, "the page before the last", |s| s.announced.is_some_and(|(_, page, _)| page + 2 == s.pages));
    let step = || {
        let (vp, events) = drawn(&reopened);
        assert!(show(&reopened, &vp));
        // Zoomed in, the last page's bottom has columns to step through.
        let read = at_end(&reopened) && (vp.cols == 1 || vp.pan_x == 1.0);
        assert_eq!(reopened.state.lock_unpoisoned().status.finished(), read, "{vp:?}");
        events
    };
    step();
    reopened.drain().unwrap();
    while reopened.turn(true).unwrap() {
        // Each turn is answered, also one within the page.
        assert!(step().iter().any(|event| matches!(event, super::ReaderEvent::Page { .. })));
    }
    let (finishes, advances) = endings(&reopened.drain().unwrap());
    assert_eq!((finishes.len(), advances), (1, vec![false]));

    reopened.close_book().unwrap();
    closed(&reopened);
}

#[test]
fn continuous_jumps_leave_one_place_and_scrolls_count_turns() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = continuous(&shelf);
    let (start, _) = drawn(&session);
    assert!(show(&session, &start));
    let jump = |page: u32| {
        assert!(session.go_to_page(page).unwrap());
        let (vp, _) = drawn(&session);
        assert!(show(&session, &vp));
        vp
    };

    // A jump (Go to page) leaves a way back and counts no turn: the Return
    // label shows again.
    jump(2);
    let history = session.return_history().unwrap();
    assert_eq!((history.places, history.turns), (1, 0), "a jump is no turn: {history:?}");
    assert_eq!(history.page, Some(start.page), "the way back is where the jump left");

    // A second jump groups with the first: the way back stays the first place.
    let at_3 = jump(3);
    let history = session.return_history().unwrap();
    assert_eq!((history.places, history.turns), (1, 0), "seeks group until a turn: {history:?}");
    assert_eq!(history.page, Some(start.page), "the first seek's place stays");

    // Scrolling to another page is a turn: it ends the seek group...
    assert!(scroll(&session, 1500.0));
    let (scrolled, _) = drawn(&session);
    assert!(scrolled.page > at_3.page, "scrolled to a later page: {scrolled:?}");
    assert!(show(&session, &scrolled));
    assert_eq!(session.return_history().unwrap().turns, 1, "a scroll is a turn");

    // ...so a seek after it leaves a new place.
    jump(1);
    assert_eq!(session.return_history().unwrap().places, 2, "a turn ends the seek group");
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn continuous_reads_the_same_share_of_the_book_as_single_pages_and_draws_no_whole_page() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = shelf.open("text.pdf");
    let (layout, first) = laid_out(&session);
    assert!(present(&session, &first));
    let last = layout.pages - 1;
    let goes_to = |page: u32| {
        assert!(session.go_to_page(page).unwrap());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let found = session.drain().unwrap().into_iter().find_map(|event| match event {
                super::ReaderEvent::Page { page: p } if p.page == page => Some((p.progress, p.percent)),
                _ => None,
            });
            if let Some(found) = found {
                return found;
            }
            assert!(std::time::Instant::now() < deadline, "timed out: page {page}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let single = [1, last - 1, last].map(goes_to);
    assert_eq!(single[2].1, 100);

    let view = FixedPageView { fit: FixedFit::Width, layout: FixedLayout::Continuous, ..FixedPageView::default() };
    assert!(session.set_fixed_view(view).unwrap());
    laid_out(&session);
    drawn(&session);
    assert_eq!([1, last - 1, last].map(goes_to), single);
    session.go_to_position(pdf::position(1, 0).0).unwrap();
    let (vp, _) = drawn(&session);
    assert_eq!((vp.page, vp.pan_y), (1, 0.0));
    let state = session.state.lock_unpoisoned();
    assert!((0..layout.pages as usize).all(|page| state.cache.get(page, 0).is_none()));
    drop(state);
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn an_area_that_fails_leaves_the_place_on_the_screen() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = continuous(&shelf);
    assert!(scroll(&session, 200.0));
    let (shown, _) = drawn(&session);
    assert!(show(&session, &shown));
    for _ in 0..30 {
        assert!(scroll(&session, 60.0));
    }
    session.drain().unwrap();
    {
        let mut state = session.state.lock_unpoisoned();
        assert!(state.continuous.drawing());
        let request = state.continuous.requests();
        // Another request's failure, answered late, changes nothing.
        state.continuous_failed(request - 1, 0, "late".into());
        assert!(state.continuous.drawing());
        state.continuous_failed(request, 0, "failed".into());
        assert!(!state.continuous.drawing());
    }
    let failed = |event: &super::ReaderEvent| matches!(event, super::ReaderEvent::PageFailed { .. });
    assert_eq!(session.drain().unwrap().iter().filter(|event| failed(event)).count(), 1);
    let back = session.fixed_viewport().unwrap().unwrap();
    assert_eq!((back.page, back.pan_y), (shown.page, shown.pan_y));
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn a_failed_first_area_is_asked_once_more_and_a_turn_recovers() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = continuous(&shelf);

    // A fresh layout with nothing drawn asks for its first area; the failure
    // leaves no frame, so nothing would tell the screen of a place to move.
    let (request, page) = {
        let mut state = session.state.lock_unpoisoned();
        state.continuous.clear_for_layout();
        state.show_continuous(true);
        assert!(state.continuous.drawing(), "the first area is asked for");
        (state.continuous.requests(), state.target.0)
    };
    // The first failure is asked again...
    {
        let mut state = session.state.lock_unpoisoned();
        state.continuous_failed(request, page, "failed".into());
        assert!(state.continuous.drawing(), "the first failure is asked again");
        assert_eq!(state.continuous.requests(), request + 1);
    }
    // ...and the retry draws, telling the screen of a place it can move: the
    // finger is no longer refused.
    let (vp, events) = drawn(&session);
    assert!(vp.continuous);
    assert!(
        events.iter().any(
            |event| matches!(event, super::ReaderEvent::FixedViewport { viewport } if viewport.place_id == vp.place_id)
        ),
        "the screen hears of the place to move: {events:?}"
    );
    assert!(session.move_fixed_place(vp.place_id, vp.page, vp.pan_x, vp.pan_y, 0.0, 60.0).unwrap());

    // A failure that repeats isn't asked for again by itself: no loop over a
    // permanent failure...
    let (request, page) = {
        let mut state = session.state.lock_unpoisoned();
        state.continuous.clear_for_layout();
        state.show_continuous(true);
        (state.continuous.requests(), state.target.0)
    };
    {
        let mut state = session.state.lock_unpoisoned();
        state.continuous_failed(request, page, "failed".into());
        assert!(state.continuous.drawing(), "the first failure of a page is asked again");
        let retry = state.continuous.requests();
        state.continuous_failed(retry, page, "failed".into());
        assert!(!state.continuous.drawing(), "the same page's failure isn't asked again");
    }

    // ...and a turn asks again, so the reader recovers.
    assert!(session.turn(true).unwrap());
    let (vp, _) = drawn(&session);
    assert!(vp.continuous);
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn one_area_is_drawn_at_a_time_and_for_the_latest_place() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = continuous(&shelf);
    let (before, _) = drawn(&session);
    let requests = || session.state.lock_unpoisoned().continuous.requests();

    // A small move stays inside what is drawn.
    let first = requests();
    assert!(scroll(&session, 8.0));
    let (moved, events) = drawn(&session);
    assert!(moved.pan_y > before.pan_y);
    assert!(events.is_empty(), "the screen knows its own moves: {events:?}");
    assert_eq!(requests(), first);

    // A fast drag, with nothing drawn in between: one request, however many moves.
    for _ in 0..20 {
        assert!(scroll(&session, 60.0));
    }
    assert_eq!(requests(), first + 1);
    // Its reply asks once more, for where the drag has got to by then.
    let (after, events) = drawn(&session);
    assert_eq!(requests(), first + 2);
    let slot = f64::from(before.slot_height);
    let row = |vp: &super::FixedViewport| f64::from(vp.page) * slot + f64::from(vp.pan_y) * f64::from(vp.slot_height);
    assert!((row(&after) - row(&before) - 1208.0).abs() < 2.0, "every move counted: {after:?}");
    assert!(show(&session, &after), "the latest place is drawn");
    let areas: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            super::ReaderEvent::FixedArea { area } => Some(area),
            _ => None,
        })
        .collect();
    let (last, bytes) = (
        areas.last().unwrap(),
        pdf::area_bytes((super::tests::SCREEN.width, super::tests::SCREEN.height), 4, 40 << 20),
    );
    assert!(last.height as i32 > last.view_height, "more is drawn than the screen shows");
    // A jump or a zoom made while one is drawn isn't moved by its reply.
    let drag = || {
        for _ in 0..30 {
            assert!(scroll(&session, 60.0));
        }
        assert!(session.state.lock_unpoisoned().continuous.drawing());
    };
    drag();
    assert!(session.go_to_page(1).unwrap());
    settle(&session, "the jump", |s| s.announced.is_some_and(|(_, page, _)| page == 1));
    let (jumped, _) = drawn(&session);
    assert_eq!((jumped.page, jumped.pan_y), (1, 0.0));
    // Nor by a move from the place before it.
    assert!(!session.move_fixed_place(before.place_id, 0, 0.0, 0.5, 0.0, 10.0).unwrap());
    assert_eq!(session.fixed_viewport().unwrap().unwrap(), jumped);
    drag();
    let page = session.state.lock_unpoisoned().target.0 as u32;
    // Zoomed in as far as it goes, an area takes the same memory.
    assert!(session.set_fixed_zoom_pan(FixedFit::Zoom, 500, 0.5, 0.2).unwrap());
    settle(&session, "the zoomed area", |s| !s.continuous.drawing());
    let zoomed = session.fixed_viewport().unwrap().unwrap();
    assert_eq!((zoomed.page, zoomed.zoom), (page, 500));
    assert!((zoomed.pan_x - 0.5).abs() < 1e-3 && (zoomed.pan_y - 0.2).abs() < 1e-3, "{zoomed:?}");
    let id = session.state.lock_unpoisoned().continuous.area_id().unwrap();
    let pixels = session.area_pixels(id).unwrap().expect("its pixels");
    assert!((pixels.width() * pixels.height()) as usize * 4 <= bytes);
    assert!(session.area_pixels(id).unwrap().is_none(), "handed over once");
    drop(pixels);
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn only_the_presented_place_is_saved() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = continuous(&shelf);
    assert!(scroll(&session, 100.0));
    let (shown, _) = drawn(&session);
    let area = session.state.lock_unpoisoned().continuous.area_id().unwrap();
    assert!(show(&session, &shown));

    // The finger goes on and more is drawn, but the screen hasn't shown it.
    assert!(scroll(&session, 1500.0));
    let (ahead, _) = drawn(&session);
    assert!(ahead.page > shown.page, "{ahead:?}");
    // Neither a place the area on the screen doesn't hold, nor an unknown area.
    assert!(!session.presented_place(area, ahead.page, ahead.pan_x, ahead.pan_y, true).unwrap());
    assert!(!session.presented_place(area + 100, ahead.page, 0.0, 0.0, true).unwrap());
    assert!(flushed(&session));
    let saved = shelf.saved(&session).unwrap();
    assert_eq!(saved.page, shown.page as usize);
    assert!((saved.fixed_offset.unwrap().y - shown.pan_y).abs() < 1e-3);
    session.close_book().unwrap();
    closed(&session);
    assert_eq!(shelf.saved(&session).unwrap().page, shown.page as usize, "nor does closing save it");
}

/// Drains the session until `done` holds for its state.
fn settle(session: &super::ReaderSession, what: &str, mut done: impl FnMut(&super::Session) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        session.drain().unwrap();
        if done(&session.state.lock_unpoisoned()) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn a_zoomed_last_page_finishes_at_its_last_step() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = shelf.open("text.pdf");
    let (layout, first) = laid_out(&session);
    assert!(present(&session, &first));
    assert!(session.set_fixed_zoom_pan(FixedFit::Zoom, 220, 0.0, 0.0).unwrap());
    // Shows what is drawn now; what that says of the end of the book.
    let show = |what: &str| {
        let mut events = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            events.extend(session.drain().unwrap());
            let s = session.state.lock_unpoisoned();
            if s.fixed_state.drawn() && s.cache.get(s.target.0, 0).is_some() {
                break;
            }
            drop(s);
            assert!(std::time::Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let vp = session.fixed_viewport().unwrap().unwrap();
        assert!(session.presented(vp.generation, vp.page, 0).unwrap());
        events.extend(session.drain().unwrap());
        let (finishes, advances) = endings(&events);
        (vp, finishes.len(), advances.len())
    };
    let last = layout.pages - 1;
    // A jump there and panning to its far corner aren't reading.
    assert!(session.go_to_page(last).unwrap());
    show("the last page");
    assert!(session.set_fixed_pan(1.0, 1.0).unwrap());
    assert_eq!(show("its far corner").1, 0);

    assert!(session.go_to_page(last - 1).unwrap());
    show("the page before");
    assert!(session.set_fixed_pan(1.0, 1.0).unwrap());
    show("its far corner");
    assert!(session.turn(true).unwrap());
    let (vp, finishes, _) = show("the last page's first step");
    assert_eq!((vp.page, vp.view_index, finishes), (last, 0, 0));
    for step in 1..vp.view_count {
        assert!(session.turn(true).unwrap());
        let (vp, finishes, advances) = show("a step");
        assert_eq!((vp.view_index, finishes, advances), (step, usize::from(step + 1 == vp.view_count), 0));
    }
    assert!(!session.turn(true).unwrap());
    let (_, finishes, advances) = show("past the end");
    assert_eq!((finishes, advances), (0, 1));
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn a_gesture_changing_the_fit_redraws_the_pages_drawn_ahead() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = shelf.open("text.pdf");
    let (_, first) = laid_out(&session);
    assert!(present(&session, &first));
    let drawn = |s: &super::Session, number: usize| s.cache.get(number, 0).map(|p| p.pixels.to_vec());
    settle(&session, "the next page at Page fit", |s| drawn(s, 1).is_some());
    let (page0, page1) = {
        let state = session.state.lock_unpoisoned();
        (drawn(&state, 0).unwrap(), drawn(&state, 1).unwrap())
    };

    // Laid out zoomed, then back to Page with a gesture.
    let view = FixedPageView { fit: FixedFit::Zoom, zoom: 200, ..FixedPageView::default() };
    assert!(session.set_fixed_view(view).unwrap());
    let (_, wide) = laid_out(&session);
    assert!(present(&session, &wide));
    settle(&session, "the next page zoomed", |s| drawn(s, 1).is_some_and(|p| p != page1));
    assert!(session.neighbour(true).unwrap().is_none_or(|next| (next.page, next.part) == (1, 0)));
    assert!(session.set_fixed_zoom_pan(FixedFit::Page, 180, 0.0, 0.0).unwrap());
    settle(&session, "the next page at Page fit again", |s| drawn(s, 1).is_some_and(|p| p == page1));

    // The page left behind had the old fit too.
    assert!(session.turn(true).unwrap());
    settle(&session, "the page before at Page fit again", |s| drawn(s, 0).is_some_and(|p| p == page0));
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn a_pinch_keeps_the_point_under_the_fingers_below_a_top_bar() {
    let shelf = Shelf::new(&["text.pdf"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.page_layout.top.on = true;
    settings.page_layout.bottom.on = false;
    shelf.app.update_settings(settings).unwrap();
    let session = shelf.open("text.pdf");
    laid_out(&session);
    let before = wait_viewport(&session);
    let top = {
        let s = session.state.lock_unpoisoned();
        let layout = s.effective_page_layout();
        verso_core::document::pdf::viewport(s.screen.width, s.screen.height, s.thread.dpi(), &layout).y as f32
    };
    assert!(top > 0.0, "the top bar takes room");
    // The page's own height at a touch `y` screen pixels down.
    let content = |v: &super::FixedViewport, y: f32| (v.pan_y * v.travel_y + y - top - v.draw_y as f32) / v.scale;
    assert!(session.commit_fixed_pinch(200.0, 420.0, 200.0, 420.0, 3.0).unwrap());
    let after = wait_step_and_viewport(&session).vp.unwrap();
    assert!(after.travel_y > 0.0 && after.pan_y > 0.0 && after.pan_y < 1.0, "{after:?}");
    let moved = (content(&before, 420.0) - content(&after, 420.0)) * after.scale;
    assert!(moved.abs() < 2.0, "the point moved {moved} px");
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn a_search_hit_is_marked_on_its_page_and_scrolled_into_view() {
    let shelf = Shelf::new(&["text.pdf"]);
    let session = continuous(&shelf);
    // Zoomed in, so that the last words of the second page are below the view
    // and beside it.
    assert!(session.set_fixed_zoom_pan(FixedFit::Zoom, 250, 0.0, 0.0).unwrap());
    assert!(session.search("beside quiet the".into()).unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let events = || {
        assert!(std::time::Instant::now() < deadline, "timed out");
        let (vp, mut events) = drawn(&session);
        show(&session, &vp);
        events.extend(session.drain().unwrap());
        events
    };
    let (id, page) = loop {
        let found = events().into_iter().find_map(|event| match event {
            super::ReaderEvent::Search { search } if search.done => Some((search.id, search.matches[0].page)),
            _ => None,
        });
        if let Some(found) = found {
            break found;
        }
    };
    assert!(session.go_to_search_hit(id, 0).unwrap());
    let mark = loop {
        let found = events().into_iter().find_map(|event| match event {
            super::ReaderEvent::SearchHit { hit } => Some(hit),
            _ => None,
        });
        if let Some(found) = found {
            break found;
        }
    };
    assert!(mark.of_page && mark.page == page, "{mark:?}");
    let (vp, _) = drawn(&session);
    assert_eq!(vp.page, page);
    let hit = &mark.rects[0];
    let top = hit.y as f32 / 10_000.0 * vp.page_height - vp.pan_y * vp.slot_height;
    let left = hit.x as f32 / 10_000.0 * vp.page_width - vp.pan_x * vp.travel_x;
    let screen = super::tests::SCREEN;
    assert!(top > 0.0 && top < screen.height as f32 * 0.9, "{top} px down the view");
    assert!(left > 0.0 && left < screen.width as f32 * 0.9, "{left} px across the view");
    assert!(vp.pan_y > 0.0 && vp.pan_x > 0.0, "it wasn't in the view: {mark:?}");

    // One that the search bar at the bottom would cover moves too; one just above it stays.
    for (above_end, moves) in [(80.0, false), (30.0, true)] {
        assert!(session.go_to_page(page).unwrap());
        let (vp, _) = drawn(&session);
        let mut state = session.state.lock_unpoisoned();
        let layout = state.effective_page_layout();
        let view = pdf::viewport(screen.width, screen.height, state.thread.dpi(), &layout);
        let share = |px: f32| (px / vp.page_height * 10_000.0) as i32;
        let hit = Rect::new(0, share(view.h as f32 - above_end - 10.0), 1000, share(10.0));
        state.show_on_page(page as usize, hit);
        assert_eq!(state.fixed_state.pan.1 > 0.0, moves, "{above_end} px above the end");
    }
    session.close_book().unwrap();
    closed(&session);
}
