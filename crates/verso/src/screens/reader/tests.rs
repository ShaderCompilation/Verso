//! Shared helpers for the Reader tests: `test_reader`, `test_cx`, `test_page`,
//! `text_page`, `at`, `with_bars`, `draw_reader`, `tap_at`, `refreshes`.
//! The tests are in `tests/`.
use super::*;
use verso_core::document::thread::ImageRequest;
use verso_core::stats::tracker::PageMark;
use verso_core::store::BookState;

mod ending;
mod hidden;
mod jumping;
mod languages;
mod menus;
mod offers;
mod pdf_view;
mod reading_mark;
mod redrawing;
mod searching;
mod selecting;
mod server_sync;
mod stable_pages;
mod text_settings;

fn with_bars(top: bool, bottom: bool) -> Settings {
    let mut settings = Settings::default();
    settings.page_layout.top.on = top;
    settings.page_layout.bottom.on = bottom;
    if !bottom {
        // The default line would stay on its own.
        settings.page_layout.progress = verso_core::page_layout::ProgressLine::Off;
    }
    settings
}

fn test_reader(name: &str) -> (Reader, std::sync::mpsc::Receiver<Command>) {
    let (worker, commands) = Worker::recording_stub();
    let store = Store::at(std::env::temp_dir().join(format!("verso-{name}-{}", std::process::id())));
    // As when a book opens: the reader starts from what is saved.
    let settings = with_bars(false, false);
    store.save_settings(&settings).unwrap();
    let reader = Reader::new(
        Rect::new(0, 0, 600, 800),
        150,
        Rc::new(worker),
        store,
        "book".into(),
        1,
        settings,
        vec![],
        Position::default(),
    );
    (reader, commands)
}

fn test_page(generation: u64, number: usize) -> Arc<Page> {
    Arc::new(Page {
        generation,
        number,
        part: 0,
        parts: 1,
        color: verso_core::gfx::ColorMode::Gray8,
        pixels: vec![255; 600 * 800].into(),
        position: Position(format!("page-{number}")),
        progress: 0,
        offset: None,
        images: false,
        panels: false,
        grid: false,
        part_at: None,
        fixed_frame: None,
        annotation_revision: 0,
        cue_rects: Default::default(),
        storyteller_locator: Default::default(),
        contrast: 0,
        hinting: Default::default(),
        dark: false,
        annotations: vec![],
        painted: vec![],
        links: vec![],
        image_rects: vec![],
    })
}

fn test_cx(theme: &Theme, f: impl FnOnce(&mut EventCx)) {
    f(&mut EventCx {
        theme,
        screen: Rect::new(0, 0, 600, 800),
        now: Instant::now(),
        toast: &mut None,
        forced: &mut vec![],
        needs_redraw: &mut false,
        swipe: &mut None,
        battery: None,
        dark: false,
        l10n: L10n::default(),
    });
}

/// Page `number` of a book with 600 characters per page.
fn text_page(number: usize) -> Arc<Page> {
    let mut page = (*test_page(1, number)).clone();
    page.offset = Some(number as u64 * 600);
    Arc::new(page)
}

fn at(now: Instant, theme: &Theme, f: impl FnOnce(&mut EventCx)) {
    f(&mut EventCx {
        theme,
        screen: Rect::new(0, 0, 600, 800),
        now,
        toast: &mut None,
        forced: &mut vec![],
        needs_redraw: &mut false,
        swipe: &mut None,
        battery: None,
        dark: false,
        l10n: L10n::default(),
    });
}

fn draw_reader(r: &mut Reader, theme: &Theme) {
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    let (mut canvas, mut text, mut icons) = (Canvas::new(600, 800), TextRenderer::new(), IconRenderer::default());
    let mut hints = vec![];
    r.draw(&mut DrawCx::english(&mut canvas, &mut text, &mut icons, theme, &mut hints));
}

fn tap_at(r: &mut Reader, theme: &Theme, p: verso_core::geom::Point) {
    test_cx(theme, |cx| {
        r.on_gesture(Gesture::Down(p), cx);
        r.on_gesture(Gesture::Tap(p), cx);
    });
}

fn remove_store(name: &str) {
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("verso-{name}-{}", std::process::id())));
}

fn settings_path(r: &Reader) -> std::path::PathBuf {
    r.store.dictionary_preferences().parent().unwrap().join("settings.json")
}

/// Puts `number` on screen as a page turn would, without a tap.
fn place(r: &mut Reader, number: usize) {
    r.target = number;
    r.shown = Some(test_page(1, number));
}

/// What an event refreshed and whether it asked for a redraw.
fn refreshes(theme: &Theme, f: impl FnOnce(&mut EventCx)) -> (Vec<crate::platform::Update>, bool) {
    let (mut forced, mut redraw) = (Vec::new(), false);
    f(&mut EventCx {
        theme,
        screen: Rect::new(0, 0, 600, 800),
        now: Instant::now(),
        toast: &mut None,
        forced: &mut forced,
        needs_redraw: &mut redraw,
        swipe: &mut None,
        battery: None,
        dark: false,
        l10n: L10n::default(),
    });
    (forced, redraw)
}
