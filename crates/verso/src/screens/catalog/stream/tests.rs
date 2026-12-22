use super::*;
use crate::net::tests::{Reply as Http, Server};
use crate::platform::wifi::tests::FakeRadio;
use crate::platform::wifi::{Keeper, Radio as _};
use crate::store::{Catalog as SavedCatalog, Store};
use crate::ui::widgets::Toast;
use std::time::{Duration, Instant};

const SCREEN: Rect = Rect { x: 0, y: 0, w: 300, h: 400 };

/// A small gray PNG: a page as a server sends it.
fn png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::GrayImage::from_pixel(30, 40, image::Luma([90])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A viewer on a server with `pages` pages (404 past them), its stream
/// claiming far more, as servers that stream on across chapters do.
fn open(pages: u32, last_read: Option<u32>, start: StreamStart) -> (StreamViewer, Server) {
    open_logged(pages, last_read, start, Arc::default())
}

/// `open`, noting each page path the server is asked for, in order.
fn open_logged(
    pages: u32,
    last_read: Option<u32>,
    start: StreamStart,
    log: Arc<std::sync::Mutex<Vec<String>>>,
) -> (StreamViewer, Server) {
    let image = png();
    let server = Server::answering(move |req| {
        log.lock().unwrap().push(req.path.clone());
        match req.path.strip_prefix("/s/").and_then(|n| n.parse::<u32>().ok()) {
            Some(n) if n < pages => Http::Ok(image.clone()),
            _ => Http::Status(404),
        }
    });
    let catalog = SavedCatalog {
        id: "c".into(),
        name: "Comics".into(),
        url: server.url("/opds"),
        username: String::new(),
        password: String::new(),
        preset: String::new(),
    };
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    std::mem::forget(dir);
    let radio = FakeRadio::new(true);
    let keeper = Arc::new(Keeper::new(radio.clone(), true));
    let service = Service::for_test(
        keeper,
        Box::new(move || radio.link()),
        Duration::from_millis(50),
        &catalog,
        store.catalog_auth(&catalog),
    );
    let stream = Stream { href: server.url("/s/{pageNumber}"), count: 2000, last_read };
    let t = Theme::for_dpi(300);
    let viewer =
        StreamViewer::new(&t, SCREEN, "Book".into(), stream, start, service, crate::platform::Waker::new(|| {}));
    (viewer, server)
}

/// Runs `f` with an event context; returns the toast it showed, if any.
fn with_cx(f: impl FnOnce(&mut EventCx)) -> Option<Toast> {
    let t = Theme::for_dpi(300);
    let (mut toast, mut forced, mut redraw, mut swipe) = (None, Vec::new(), false, None);
    let mut cx = EventCx {
        theme: &t,
        screen: SCREEN,
        l10n: crate::i18n::L10n::english(),
        now: Instant::now(),
        toast: &mut toast,
        forced: &mut forced,
        needs_redraw: &mut redraw,
        swipe: &mut swipe,
        battery: None,
        dark: false,
    };
    f(&mut cx);
    toast
}

/// Hands the viewer its fetches until none is in flight.
fn settle(viewer: &mut StreamViewer) -> Option<Toast> {
    let mut last = None;
    for _ in 0..1000 {
        if let Some(t) = with_cx(|cx| viewer.on_background(cx)) {
            last = Some(t);
        }
        if viewer.pending.is_none() && viewer.pending_ahead.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    last
}

#[test]
fn resume_opens_the_last_read_page_and_a_missing_page_ends_the_stream() {
    // `pse:lastRead` is 1-based: page 3 is index 2, the last one there is.
    let (mut viewer, _server) = open(3, Some(3), StreamStart::Resume);
    assert_eq!(viewer.page, 2);
    settle(&mut viewer);
    assert!(viewer.cached(2).is_some(), "the page showing was fetched");
    // The read-ahead met the end, so turning on stays put and says so.
    assert_eq!(viewer.end, Some(3));
    let toast = with_cx(|cx| viewer.turn(true, cx));
    assert_eq!(viewer.page, 2);
    assert!(toast.is_some(), "the end is shown");
    // Back a page: fetched and shown.
    with_cx(|cx| viewer.turn(false, cx));
    settle(&mut viewer);
    assert_eq!(viewer.page, 1);
    assert!(viewer.cached(1).is_some());
    assert!(viewer.error.is_none());
}

#[test]
fn landing_past_the_end_goes_back_to_the_last_page() {
    // A server whose lastRead is past what it now has (a chapter shrank).
    let (mut viewer, _server) = open(2, Some(5), StreamStart::Resume);
    assert_eq!(viewer.page, 4);
    let toast = settle(&mut viewer);
    assert!(toast.is_some(), "the end is shown");
    assert!(viewer.page < 2, "back inside the stream: {}", viewer.page);
}

#[test]
fn closing_asks_for_the_page_showing_last() {
    // Servers keep the place from the last page asked for; the read-ahead
    // asked for later ones, so closing asks for the showing page again.
    let log: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
    let (mut viewer, _server) = open_logged(10, Some(3), StreamStart::Resume, log.clone());
    settle(&mut viewer);
    assert!(log.lock().unwrap().iter().any(|p| p == "/s/4"), "read ahead: {:?}", log.lock().unwrap());
    viewer.on_leave();
    for _ in 0..400 {
        if log.lock().unwrap().last().map(String::as_str) == Some("/s/2") && log.lock().unwrap().len() > 3 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(log.lock().unwrap().last().map(String::as_str), Some("/s/2"), "{:?}", log.lock().unwrap());
}
