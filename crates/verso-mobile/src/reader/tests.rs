//! The session over the real engine. crengine is one per process, so these
//! tests take turns, each with a book thread that ends before the test does.
//! Books are fixtures in the app's books folder.

use std::path::Path;
use std::sync::{Arc, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use verso_core::document::thread::{Command, Worker};
use verso_core::reader::offer::page_by_progress;

use super::*;
use crate::app::App;
use crate::library::LibraryEvent;
use crate::library::tests::{TestWaker, test_app, wait_event};
use crate::settings::Theme;

pub(super) const SCREEN: ReaderScreen = ReaderScreen { width: 400, height: 600, dpi: 160, header_outside: false };

static ENGINE: Mutex<()> = Mutex::new(());
static ENGINE_ROOT: OnceLock<std::path::PathBuf> = OnceLock::new();

extern "C" fn remove_engine_root() {
    if let Some(root) = ENGINE_ROOT.get() {
        let _ = std::fs::remove_dir_all(root);
    }
}

/// One engine folder per test process, removed when the process exits.
fn engine_root() -> &'static Path {
    ENGINE_ROOT.get_or_init(|| {
        let dir =
            tempfile::Builder::new().prefix(&format!("verso-mobile-engine-{}-", std::process::id())).tempdir().unwrap();
        let path = dir.path().to_path_buf();
        std::fs::create_dir_all(verso_core::store::test_paths(path.clone()).cache).unwrap();
        std::mem::forget(dir);
        // SAFETY: the handler only reads the static path, which is set before
        // the process can exit.
        unsafe {
            libc::atexit(remove_engine_root);
        }
        path
    })
}

/// An app with fixtures as its library and a running book thread, holding the
/// engine until that thread has ended.
pub(super) struct Shelf {
    pub(super) app: Arc<App>,
    pub(super) dir: tempfile::TempDir,
    _engine: MutexGuard<'static, ()>,
}

impl Drop for Shelf {
    /// Waits for the book thread. A session only asks it to close the book, so
    /// one left running after the last test would still be in crengine while
    /// `exit` destroys crengine's C++ statics, and the process would crash.
    fn drop(&mut self) {
        let thread = self.app.book_thread.lock_unpoisoned().take();
        let ended = thread.is_none_or(|thread| Arc::into_inner(thread).map(drop).is_some());
        assert!(ended || std::thread::panicking(), "a session outlived its shelf, so the book thread still runs");
    }
}

impl Shelf {
    pub(super) fn new(fixtures: &[&str]) -> Self {
        Self::with_books(fixtures.len(), |books| {
            let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures");
            for name in fixtures {
                std::fs::copy(from.join(name), books.join(name)).unwrap();
            }
        })
    }

    pub(super) fn with_books(count: usize, populate: impl FnOnce(&Path)) -> Self {
        let engine = ENGINE.lock_unpoisoned();
        let (dir, app) = test_app(TestWaker::new());
        let mut paths = verso_core::store::test_paths(engine_root().to_path_buf());
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        paths.font_dirs = vec![repo.join("assets/fonts"), repo.join("mobile/androidApp/src/main/assets/engine/fonts")];
        paths.font_face.clone_from(&app.paths.font_face);
        paths.fallback_face = app.paths.fallback_face;
        let thread = BookThread::start(Arc::new(paths), SCREEN, verso_core::device::Waker::new(|| {}));
        *app.book_thread.lock_unpoisoned() = Some(Arc::new(thread));
        populate(&dir.path().join("files/books"));
        wait_event(&app.library().unwrap(), |event| match event {
            LibraryEvent::Snapshot { snapshot } => snapshot.books.len() == count && !snapshot.partial,
            _ => false,
        });
        // Reader session tests keep a fixed classic layout and font so fixture
        // pagination and labels don't move with phone defaults.
        let mut settings = app.settings().unwrap();
        settings.typography.font = crate::settings::DEFAULT_BOOK_FONT.into();
        settings.page_layout = crate::settings::PageLayoutSettings {
            top: crate::settings::BarSettings {
                on: false,
                left: Some(crate::settings::BarItem::BookTitle),
                center: None,
                right: Some(crate::settings::BarItem::Clock24h),
            },
            bottom: crate::settings::BarSettings {
                on: true,
                left: Some(crate::settings::BarItem::ChapterTitle),
                center: Some(crate::settings::BarItem::PageTotal),
                right: Some(crate::settings::BarItem::Percent),
            },
            progress: crate::settings::ProgressLineMode::Bottom,
            chapter_marks: true,
            two_pages: false,
            margins_sides: 3,
            margins_top: 2,
            margins_bottom: 2,
        };
        settings.progress_scope = crate::settings::ProgressScope::Book;
        settings.page_numbers = crate::settings::PageNumberSource::Screen;
        app.update_settings(settings).unwrap();
        Self { app, dir, _engine: engine }
    }

    pub(super) fn id(&self, fixture: &str) -> String {
        let index = self.app.library().unwrap().worker().current_nowait().unwrap();
        index.books.iter().find(|book| book.path.ends_with(fixture)).unwrap().id.clone()
    }

    pub(super) fn open(&self, fixture: &str) -> Arc<ReaderSession> {
        self.open_mode(fixture, false)
    }

    pub(super) fn open_mode(&self, fixture: &str, app_dark: bool) -> Arc<ReaderSession> {
        self.app.open_reader(self.id(fixture), SCREEN, app_dark).unwrap()
    }

    /// Where `books/<id>.json` says the book is.
    pub(super) fn saved(&self, session: &ReaderSession) -> Option<verso_core::store::BookState> {
        self.app.store.book_state_to_edit(&session.book_id()).unwrap()
    }
}

pub(super) fn wait(session: &ReaderSession, mut found: impl FnMut(&ReaderEvent) -> bool) -> Vec<ReaderEvent> {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut all = Vec::new();
    loop {
        all.extend(session.drain().unwrap());
        if all.iter().any(&mut found) {
            return all;
        }
        assert!(Instant::now() < deadline, "timed out waiting for an event; got {all:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The next layout and its first page.
pub(super) fn laid_out(session: &ReaderSession) -> (ReaderLayout, ReaderPage) {
    let mut generation = None;
    let events = wait(session, |event| match event {
        ReaderEvent::Layout { layout } => {
            generation = Some(layout.generation);
            false
        }
        ReaderEvent::Page { page } => Some(page.generation) == generation,
        _ => false,
    });
    let layout = events.iter().rev().find_map(|event| match event {
        ReaderEvent::Layout { layout } => Some(layout.clone()),
        _ => None,
    });
    let page = events.iter().rev().find_map(|event| match event {
        ReaderEvent::Page { page } => Some(page.clone()),
        _ => None,
    });
    (layout.unwrap(), page.unwrap())
}

/// The page events bring for page number `number`.
pub(super) fn page_shown(session: &ReaderSession, number: u32) -> ReaderPage {
    let events = wait(session, |event| matches!(event, ReaderEvent::Page { page } if page.page == number));
    let page = events.into_iter().rev().find_map(|event| match event {
        ReaderEvent::Page { page } if page.page == number => Some(page),
        _ => None,
    });
    page.unwrap()
}

pub(super) fn present(session: &ReaderSession, page: &ReaderPage) -> bool {
    session.presented(page.generation, page.page, page.part).unwrap()
}

/// Sends the session to the background and takes the answer.
pub(super) fn flushed(session: &ReaderSession) -> bool {
    let request = session.background().unwrap();
    let events =
        wait(session, |event| matches!(event, ReaderEvent::Flushed { request_id, .. } if *request_id == request));
    events.contains(&ReaderEvent::Flushed { request_id: request, saved: true })
}

pub(super) fn closed(session: &ReaderSession) -> Vec<ReaderEvent> {
    wait(session, |event| matches!(event, ReaderEvent::Closed { .. }))
}

/// What `events` say of the end of the book: the finishes marked, and for each
/// advance past the end whether notes follow.
pub(super) fn endings(events: &[ReaderEvent]) -> (Vec<FinishUndo>, Vec<bool>) {
    let (mut finishes, mut advances) = (Vec::new(), Vec::new());
    for event in events {
        match event {
            ReaderEvent::Finished { undo } => finishes.push(undo.clone()),
            ReaderEvent::EndReached { notes_follow } => advances.push(*notes_follow),
            _ => {}
        }
    }
    (finishes, advances)
}

#[test]
fn a_theme_colours_the_page_and_only_its_layout_saves_a_place() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (light, old) = laid_out(&session);
    let corner = |page: &ReaderPage| {
        let pixels = session.pixels(page.generation, page.page, page.part).unwrap().expect("a drawn page");
        assert_eq!(pixels.rgba().len(), (pixels.width() * pixels.height() * 4) as usize);
        u32::from_be_bytes([pixels.rgba()[3], pixels.rgba()[0], pixels.rgba()[1], pixels.rgba()[2]])
    };
    assert_eq!((light.background_color, corner(&old)), (0xFFFF_FFFF, 0xFFFF_FFFF));

    let mut settings = shelf.app.settings().unwrap();
    settings.theme = Theme::Sepia;
    shelf.app.update_settings(settings).unwrap();
    assert!(session.settings_changed().unwrap());
    let (sepia, page) = laid_out(&session);
    assert!(sepia.generation > light.generation);
    assert_ne!(sepia.background_color, light.background_color);
    assert_eq!(corner(&page), sepia.background_color);

    assert!(!present(&session, &old), "a page of the old layout");
    assert!(flushed(&session));
    assert!(shelf.saved(&session).is_none(), "nothing was written");
    session.foreground(false).unwrap();
    assert!(present(&session, &page));
    assert!(flushed(&session));
    // No waiting here: the answer comes after the write.
    let saved = shelf.saved(&session).expect("the place is on disk");
    assert!(!saved.position.0.is_empty() && saved.last_opened > 0);
}

#[test]
fn contrast_redraws_the_page_in_the_same_layout() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (layout, first) = laid_out(&session);
    let before = session.pixels(first.generation, first.page, first.part).unwrap().expect("a drawn page");
    assert!(present(&session, &first));

    let mut settings = shelf.app.settings().unwrap();
    settings.typography.contrast += 8;
    shelf.app.update_settings(settings).unwrap();
    assert!(session.settings_changed().unwrap());
    assert!(
        session.pixels(first.generation, first.page, first.part).unwrap().is_none(),
        "pages drawn at the old contrast are dropped"
    );
    assert_eq!(session.state.lock_unpoisoned().cache.generation, layout.generation);
    // The open's text map can announce the same layout again, with its page
    // numbers; only another generation is a new layout.
    let relayout = |event: &ReaderEvent| matches!(event, ReaderEvent::Layout { layout: new } if new.generation != layout.generation);
    let events = wait(&session, |event| match event {
        ReaderEvent::Page { page } => {
            page.page == first.page && page.generation == layout.generation && page.revision > first.revision
        }
        event => relayout(event),
    });
    assert!(!events.iter().any(relayout), "contrast keeps the layout");
    let page = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Page { page } if page.page == first.page && page.generation == layout.generation => {
                Some(page.clone())
            }
            _ => None,
        })
        .expect("the page is redrawn");
    assert!(page.revision > first.revision);
    let after = session.pixels(page.generation, page.page, page.part).unwrap().expect("redrawn page pixels");
    assert_ne!(after.rgba(), before.rgba(), "the redrawn page has new pixels");
    assert!(present(&session, &page), "presented still works after a redraw");
    assert!(flushed(&session));
    assert!(shelf.saved(&session).is_some());
}

#[test]
fn a_lent_picture_outlives_its_page_the_reader_and_the_book_thread() {
    let shelf = Shelf::new(&["reader.epub", "text.pdf"]);
    let lend = |session: &ReaderSession, page: &ReaderPage| {
        let lent = session.pixels(page.generation, page.page, page.part).unwrap().expect("a drawn page");
        let copy = lent.rgba().to_vec();
        (lent, copy)
    };

    // A zoomed page's view, which later zooms replace.
    let session = shelf.open("text.pdf");
    let (_, first) = laid_out(&session);
    assert!(session.set_fixed_zoom_pan(crate::settings::FixedFit::Zoom, 220, 0.0, 0.0).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.revision > first.revision));
    let zoomed = events.iter().rev().find_map(|event| match event {
        ReaderEvent::Page { page } => Some(page.clone()),
        _ => None,
    });
    let zoomed = lend(&session, &zoomed.unwrap());
    {
        let state = session.state.lock_unpoisoned();
        let region = state.fixed_state.region_pixels(first.generation, 0).expect("a zoomed view");
        assert_eq!(region.as_ptr() as u64, zoomed.0.address(), "lent, not copied");
    }
    session.close_book().unwrap();
    closed(&session);
    drop(session);

    // A text page, which a new contrast drops from the cache.
    let session = shelf.open("reader.epub");
    let (_, first) = laid_out(&session);
    let text = lend(&session, &first);
    let cached = session.state.lock_unpoisoned().cache.get(first.page as usize, 0).unwrap();
    assert_eq!(cached.pixels.as_ptr() as u64, text.0.address(), "lent, not copied");
    drop(cached);
    let mut settings = shelf.app.settings().unwrap();
    settings.typography.contrast += 8;
    shelf.app.update_settings(settings).unwrap();
    assert!(session.settings_changed().unwrap());
    // Drawn into other memory, though the first page is out of the cache.
    let redrawn = page_shown(&session, first.page);
    assert_ne!(lend(&session, &redrawn).0.address(), text.0.address());
    session.close_book().unwrap();
    closed(&session);
    drop(session);
    let thread = shelf.app.book_thread.lock_unpoisoned().take().unwrap();
    assert!(Arc::into_inner(thread).map(drop).is_some(), "the book thread has ended");

    for (lent, copy) in [zoomed, text] {
        // SAFETY: `lent` is alive, and vouches for this many bytes at its address.
        let bytes = unsafe { std::slice::from_raw_parts(lent.address() as *const u8, copy.len()) };
        assert_eq!(copy.len(), (lent.width() * lent.height() * 4) as usize);
        assert!(bytes == copy, "the pixels changed while they were lent");
    }
}

#[test]
fn a_buffer_shorter_than_its_picture_is_never_lent() {
    let lend =
        |width, height, len: usize| LentPixels::new(width, height, lent::Owner::Buffer(Arc::new(vec![0; len].into())));
    assert!(lend(2, 3, 24).is_some());
    assert!(lend(2, 3, 32).is_some(), "an area's buffer may be longer");
    for (width, height, len) in [(2, 3, 23), (2, 3, 0), (0, 3, 24), (u32::MAX, u32::MAX, 24)] {
        assert!(lend(width, height, len).is_none(), "{width}x{height} from {len}");
    }
}

#[test]
fn a_page_jump_survives_a_layout_before_its_page_is_drawn() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (layout, _) = laid_out(&session);
    assert!(layout.pages > 4);
    let target = layout.pages / 4;

    // A go_to_page whose page isn't drawn yet.
    assert!(session.go_to_page(target).unwrap());
    let mut settings = shelf.app.settings().unwrap();
    settings.theme = Theme::Sepia;
    shelf.app.update_settings(settings).unwrap();
    assert!(session.settings_changed().unwrap());
    let (sepia, first) = laid_out(&session);
    assert!(sepia.generation > layout.generation);
    let jumped = if first.page == target { first } else { page_shown(&session, target) };
    assert_eq!(jumped.page, target, "the page jump survived the relayout");
    assert!(present(&session, &jumped));

    // A go_to_progress whose page isn't drawn yet.
    assert!(session.go_to_progress(5_000).unwrap());
    session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
    let (landscape, first) = laid_out(&session);
    let expected = {
        let s = session.state.lock_unpoisoned();
        let (index, _) = page_by_progress(0.5, s.hidden.main_total(s.pages));
        s.hidden.main_page(index, s.pages) as u32
    };
    let halfway = if first.page == expected { first } else { page_shown(&session, expected) };
    assert_eq!(halfway.page, expected, "the progress jump survived the relayout");
    assert!(present(&session, &halfway));

    // A turn whose page isn't drawn yet.
    let next = halfway.page + 1;
    assert!(next < landscape.pages);
    assert!(session.state.lock_unpoisoned().cache.get(next as usize, 0).is_none());
    assert!(session.turn(true).unwrap());
    let mut settings = shelf.app.settings().unwrap();
    settings.theme = Theme::Light;
    shelf.app.update_settings(settings).unwrap();
    assert!(session.settings_changed().unwrap());
    let (light, first) = laid_out(&session);
    assert_eq!(light.pages, landscape.pages, "a theme change keeps the page count");
    let turned = if first.page == next { first } else { page_shown(&session, next) };
    assert_eq!(turned.page, next, "the turn survived the relayout");
}

#[test]
fn a_failed_jump_does_not_cancel_a_newer_one() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (layout, _) = laid_out(&session);
    let target = layout.pages / 2;
    assert!(target > 0 && target < layout.pages);
    assert!(session.go_to_page(target).unwrap());
    page_shown(&session, target);
    let destination = session.state.lock_unpoisoned().anchor.0.clone();
    assert!(!destination.is_empty());
    assert!(session.go_to_page(0).unwrap());
    page_shown(&session, 0);

    // The first jump fails; the newer one still decides where the reader lands.
    session.go_to_position("/no-such-element[999]".into()).unwrap();
    session.go_to_position(destination).unwrap();
    let events = wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page == target));
    assert!(
        events.iter().any(|event| matches!(event, ReaderEvent::Page { page } if page.page == target)),
        "the newer jump reaches its page: {events:?}"
    );
    let s = session.state.lock_unpoisoned();
    assert_eq!(s.target.0 as u32, target);
    assert_eq!(s.jump, 0);
}

#[test]
fn one_book_is_open_at_a_time_and_closing_leads_home() {
    let shelf = Shelf::new(&["reader.epub", "library2.epub"]);
    let session = shelf.open("reader.epub");
    let refused = |fixture: &str| match shelf.app.open_reader(shelf.id(fixture), SCREEN, false) {
        Err(MobileError::ReaderOpen { id }) => id,
        other => panic!("{:?}", other.map(|_| "opened")),
    };
    assert_eq!(refused("reader.epub"), session.book_id());
    assert_eq!(refused("library2.epub"), session.book_id());

    laid_out(&session);
    assert!(session.go_to_progress(5_000).unwrap());
    let target = session.state.lock_unpoisoned().target.0 as u32;
    assert!(target > 0);
    let page = page_shown(&session, target);
    assert!(present(&session, &page));
    session.close_book().unwrap();
    // Leaving the app right after: answered by the close's own writes.
    let request_id = session.background().unwrap();
    let ends = closed(&session);
    assert!(ends.ends_with(&[ReaderEvent::Flushed { request_id, saved: true }, ReaderEvent::Closed { saved: true }]));
    assert!(!present(&session, &page), "a closed session saves nothing more");
    wait_event(&shelf.app.library().unwrap(), |event| match event {
        LibraryEvent::Home { home } => home.current.as_ref().is_some_and(|book| book.book.id == session.book_id()),
        _ => false,
    });

    let again = shelf.open("reader.epub");
    assert_eq!(laid_out(&again).1.page, target, "it opens where it was left");
    // Dropped without `close_book`, it lets go too.
    drop(again);
    let other = shelf.open("library2.epub");
    laid_out(&other);
}

#[test]
fn turns_follow_the_pages_and_a_new_size_keeps_the_place() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (layout, first) = laid_out(&session);
    assert!(present(&session, &first));
    assert_eq!(session.neighbour(false).unwrap(), None);
    assert!(!session.turn(false).unwrap(), "nothing before the first page");
    wait(&session, |event| matches!(event, ReaderEvent::NeighbourReady { page } if page.page == 1));
    let next = session.neighbour(true).unwrap().expect("the next page is drawn ahead");
    assert!(session.pixels(next.generation, next.page, next.part).unwrap().is_some());
    assert!(session.turn(true).unwrap());
    assert_eq!(page_shown(&session, 1), next);
    assert!(present(&session, &next));

    assert!(session.go_to_page(layout.pages + 5).unwrap());
    let last = page_shown(&session, layout.pages - 1);
    assert_eq!(last.percent, 100);
    assert!(!session.turn(true).unwrap(), "nothing after the last page");
    // A jump to the end finishes nothing; a turn onto it does.
    assert!(present(&session, &last));
    assert!(flushed(&session));
    assert!(!shelf.saved(&session).unwrap().finished);
    assert!(session.turn(false).unwrap());
    assert!(present(&session, &page_shown(&session, layout.pages - 2)));
    assert!(session.turn(true).unwrap());
    assert!(present(&session, &page_shown(&session, layout.pages - 1)));
    assert!(flushed(&session));
    assert!(shelf.saved(&session).unwrap().finished);

    let place = session.state.lock_unpoisoned().anchor.clone();
    session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
    let (turned, page) = laid_out(&session);
    assert!(turned.generation > layout.generation && page.page > 0);
    let pixels = session.pixels(page.generation, page.page, page.part).unwrap().unwrap();
    assert_eq!((pixels.width(), pixels.height(), pixels.rgba().len()), (600, 400, 600 * 400 * 4));
    session.go_to_page(0).unwrap();
    page_shown(&session, 0);
    // A jump made while the book is laid out waits for the new pages.
    session.resize(SCREEN).unwrap();
    session.go_to_position(place.0).unwrap();
    laid_out(&session);
    assert!(page_shown(&session, layout.pages - 1).percent == 100);
}

#[test]
fn going_forward_from_the_end_marks_the_book_and_asks_for_finish_each_time() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (layout, first) = laid_out(&session);
    assert!(present(&session, &first));
    let last = layout.pages - 1;
    assert!(session.go_to_page(last).unwrap());
    let end = page_shown(&session, last);
    assert!(end.at_end && !first.at_end);
    assert_eq!(session.neighbour(true).unwrap(), None);
    // Before the page is on the screen, going forward only lets it show.
    assert!(!session.turn(true).unwrap());
    assert!(present(&session, &end));
    assert_eq!(endings(&session.drain().unwrap()), (vec![], vec![]));
    // The jump marked nothing, so the first advance does.
    assert!(!session.turn(true).unwrap());
    let (finishes, advances) = endings(&session.drain().unwrap());
    assert_eq!((finishes.len(), advances), (1, vec![false]));
    assert!(!session.turn(true).unwrap());
    assert_eq!(endings(&session.drain().unwrap()), (vec![], vec![false]));

    // Taken back, a turn marks it again, even when quick turns skipped the
    // pages before the last; a jump from the page before doesn't.
    assert!(session.undo_finish().unwrap());
    assert!(!session.undo_finish().unwrap(), "nothing left to take back");
    assert!(session.go_to_page(last - 1).unwrap());
    assert!(present(&session, &page_shown(&session, last - 1)));
    assert!(session.go_to_page(last).unwrap());
    assert!(present(&session, &page_shown(&session, last)));
    assert!(session.go_to_page(last - 2).unwrap());
    assert!(present(&session, &page_shown(&session, last - 2)));
    assert_eq!(endings(&session.drain().unwrap()), (vec![], vec![]));
    assert!(session.turn(true).unwrap() && session.turn(true).unwrap());
    assert!(present(&session, &page_shown(&session, last)));
    let (finishes, advances) = endings(&session.drain().unwrap());
    assert_eq!((finishes.len(), advances), (1, vec![]));
}

#[test]
fn undoing_a_rereads_finish_keeps_everything_before_it() {
    use verso_core::stats::store::{Finish, read_books};
    let shelf = Shelf::new(&["reader.epub"]);
    let id = shelf.id("reader.epub");
    let earlier = verso_core::clock::unix_now() - 30 * 86_400;
    let mut state = verso_core::store::BookState { pinned_at: 5, ..Default::default() };
    let unread = state.clone();
    assert!(state.mark_finished(true, earlier));
    let finish = Finish::between(&id, &unread, &state, verso_core::clock::utc_offset).unwrap();
    // Recorded first: the scan running now adds the finishes it finds in the states.
    shelf.app.store.record_finished(&[(finish, None)]);
    shelf.app.store.save_book(&id, &state).unwrap();
    let dates = || read_books(&shelf.app.store.paths().data).books[&id].finished_dates.clone();
    let first_read = dates();
    assert_eq!(first_read.len(), 1);

    let session = shelf.open("reader.epub");
    let (layout, first) = laid_out(&session);
    let start = Moment::now();
    let show = |page: &ReaderPage, secs: u64| {
        let at = Moment { mono: start.mono + Duration::from_secs(secs), unix: start.unix + secs };
        assert!(session.state.lock_unpoisoned().presented(page.generation, page.page as usize, 0, at));
    };
    show(&first, 0);
    assert!(session.turn(true).unwrap());
    show(&page_shown(&session, 1), 30);
    let last = layout.pages - 1;
    assert!(session.go_to_page(last - 1).unwrap());
    show(&page_shown(&session, last - 1), 60);
    assert!(session.turn(true).unwrap());
    let end = page_shown(&session, last);
    show(&end, 90);
    let (finishes, _) = endings(&session.drain().unwrap());
    assert_eq!(finishes[0].reread_since, Some(earlier));
    assert!(flushed(&session));
    session.foreground(false).unwrap();
    assert_eq!(dates().len(), 2, "the second read has its own date");
    let finished = shelf.saved(&session).unwrap();
    assert!(finished.done());

    // As before the finish, whichever way it is taken back.
    let taken_back = |how: &str| {
        let state = shelf.app.store.book(&id);
        assert!(state.finished && state.rereading && state.status_at == earlier, "{how}");
        assert_eq!((state.pinned_at, state.page, &state.position), (5, finished.page, &finished.position), "{how}");
        assert!(state.stats.unwrap().read_secs >= finished.stats.as_ref().unwrap().read_secs, "{how}");
        assert_eq!(dates(), first_read, "{how}");
    };
    assert!(session.undo_finish().unwrap());
    assert!(present(&session, &end), "the same page again");
    assert!(flushed(&session));
    taken_back("while open");

    session.foreground(false).unwrap();
    assert!(!session.turn(true).unwrap());
    let (finishes, _) = endings(&session.drain().unwrap());
    session.close_book().unwrap();
    closed(&session);
    assert!(shelf.app.store.book(&id).done());
    assert!(!session.undo_finish().unwrap(), "the book is closed");
    let library = shelf.app.library().unwrap();
    for changed in [vec![id.clone()], vec![]] {
        let request = library.undo_finish(finishes[0].clone()).unwrap();
        let undone = LibraryEvent::Undo { request_id: request, changed, error: None };
        wait_event(&library, |event| *event == undone);
        taken_back("once closed");
    }
}

/// Reads `reader.epub` to its end and closes it, leaving it finished with
/// its saved place on the last page; the time it was finished.
fn finish_at_the_end(shelf: &Shelf) -> u64 {
    let session = shelf.open("reader.epub");
    let (layout, _) = laid_out(&session);
    let last = (layout.pages - 1) as usize;
    assert!(session.go_to_page(last as u32 - 1).unwrap());
    present(&session, &page_shown(&session, last as u32 - 1));
    assert!(session.turn(true).unwrap());
    present(&session, &page_shown(&session, last as u32));
    assert!(flushed(&session));
    let state = shelf.saved(&session).unwrap();
    assert!(state.done() && state.page == last);
    session.close_book().unwrap();
    closed(&session);
    drop(session);
    state.status_at
}

#[test]
fn read_again_from_the_finish_screen_restarts_at_the_start_and_keeps_the_earlier_read() {
    for laying_out in [false, true] {
        read_again_on_screen(laying_out);
    }
}

fn read_again_on_screen(laying_out: bool) {
    use verso_core::stats::aggregate::History;
    use verso_core::stats::store::read_books;
    let shelf = Shelf::new(&["reader.epub"]);
    let id = shelf.id("reader.epub");
    let earlier = finish_at_the_end(&shelf);
    let dates = || read_books(&shelf.app.store.paths().data).books[&id].finished_dates.clone();
    let first_read = dates();
    assert_eq!(first_read.len(), 1);

    // The finished book opens at its saved place; Read again goes back to the
    // first page, and the re-read is recorded once that page is presented.
    let session = shelf.open("reader.epub");
    let (layout, place) = laid_out(&session);
    assert_eq!(place.page as usize, layout.pages as usize - 1, "a finished book opens at its saved place");
    if laying_out {
        session.resize(ReaderScreen { width: 600, height: 400, dpi: 160, header_outside: false }).unwrap();
    }
    assert!(session.start_reread().unwrap());
    if laying_out {
        // The old place comes first in the new layout.
        let (_, place) = laid_out(&session);
        assert!(place.page > 0 && present(&session, &place));
    }
    let start = page_shown(&session, 0);
    if laying_out {
        assert!(flushed(&session));
        assert!(!shelf.saved(&session).unwrap().rereading, "the beginning isn't on the screen");
        session.foreground(false).unwrap();
    }
    assert_eq!(start.page, 0);
    assert!(present(&session, &start));
    assert!(flushed(&session));

    let state = shelf.saved(&session).unwrap();
    assert!(state.finished && state.rereading, "still finished, and being read again");
    assert_eq!(state.status_at, earlier, "the finished date stays");
    assert_eq!(state.page, 0, "the saved place is the beginning");
    assert_eq!(dates(), first_read, "the earlier read keeps its finish date");
    let history = History::load(&shelf.app.store.paths().data, None);
    let reads = history.reads(&id, false);
    assert_eq!(reads.len(), 1, "no session after the finish yet");
    assert!(reads[0].ended && reads[0].finish_day.is_some(), "the earlier read stays");
}

#[test]
fn read_again_before_the_first_page_opens_the_book_at_its_beginning() {
    let shelf = Shelf::new(&["reader.epub"]);
    let earlier = finish_at_the_end(&shelf);

    // The app asks for a re-read before the saved state is even read: the book
    // opens at the beginning rather than its saved place, and the first page
    // presented starts the re-read.
    let session = shelf.open("reader.epub");
    assert!(session.start_reread().unwrap());
    let (layout, start) = laid_out(&session);
    assert_eq!(start.page, 0, "it opens at the beginning, not the saved place");
    assert!(layout.pages > 1, "the fixture has more than one page");
    assert!(present(&session, &start));
    assert!(flushed(&session));
    let state = shelf.saved(&session).unwrap();
    assert!(state.finished && state.rereading && state.status_at == earlier && state.page == 0);

    // A closed session can't start one.
    session.close_book().unwrap();
    closed(&session);
    assert!(!session.start_reread().unwrap());
}

#[test]
fn reading_direction_overrides_turns_for_one_book_and_is_saved() {
    let shelf = Shelf::new(&["rtl.epub"]);
    let session = shelf.open("rtl.epub");
    let (layout, _) = laid_out(&session);
    assert!(layout.rtl, "the Arabic book turns right to left by itself");
    assert_eq!(layout.direction, ReadingDirection::Automatic);
    assert!(layout.auto_rtl);

    // Left to right for this book only: the book's own direction stays known.
    assert!(session.set_reading_direction(ReadingDirection::LeftToRight).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Layout { layout } if layout.direction == ReadingDirection::LeftToRight),
    );
    let layout = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Layout { layout } => Some(layout.clone()),
            _ => None,
        })
        .unwrap();
    assert!(!layout.rtl);
    assert!(layout.auto_rtl, "Automatic would still be right to left for this book");
    assert!(flushed(&session));
    assert_eq!(shelf.saved(&session).unwrap().reading_direction, Some(verso_core::library::PageProgression::Ltr));

    // A new session keeps the choice; Automatic clears it and follows the book again.
    session.close_book().unwrap();
    closed(&session);
    drop(session);
    let session = shelf.open("rtl.epub");
    let (layout, _) = laid_out(&session);
    assert_eq!(layout.direction, ReadingDirection::LeftToRight);
    assert!(!layout.rtl && layout.auto_rtl);
    assert!(session.set_reading_direction(ReadingDirection::Automatic).unwrap());
    let events = wait(
        &session,
        |event| matches!(event, ReaderEvent::Layout { layout } if layout.direction == ReadingDirection::Automatic),
    );
    let layout = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Layout { layout } => Some(layout.clone()),
            _ => None,
        })
        .unwrap();
    assert!(layout.rtl && layout.auto_rtl);
    assert!(flushed(&session));
    assert_eq!(shelf.saved(&session).unwrap().reading_direction, None);
}

#[test]
fn a_dictionary_group_choice_is_saved_for_the_book_and_kept_on_reopen() {
    let shelf = Shelf::new(&["rtl.epub"]);
    let session = shelf.open("rtl.epub");
    laid_out(&session);
    assert_eq!(session.dictionary_set().unwrap(), None, "the language decides at first");
    assert!(session.set_dictionary_set(Some("at-sea".into())).unwrap());
    assert!(!session.set_dictionary_set(Some("at-sea".into())).unwrap(), "the same group changes nothing");
    assert_eq!(session.dictionary_set().unwrap().as_deref(), Some("at-sea"));
    assert!(flushed(&session));
    assert_eq!(shelf.saved(&session).unwrap().dictionary_set.as_deref(), Some("at-sea"));

    // A new session keeps the choice.
    session.close_book().unwrap();
    closed(&session);
    drop(session);
    let session = shelf.open("rtl.epub");
    laid_out(&session);
    assert_eq!(session.dictionary_set().unwrap().as_deref(), Some("at-sea"));

    // Clearing it goes back to the book's language, saved too.
    assert!(session.set_dictionary_set(None).unwrap());
    assert!(!session.set_dictionary_set(None).unwrap(), "clearing again changes nothing");
    assert_eq!(session.dictionary_set().unwrap(), None);
    assert!(flushed(&session));
    assert_eq!(shelf.saved(&session).unwrap().dictionary_set, None);
    session.close_book().unwrap();
    closed(&session);
    drop(session);
    let session = shelf.open("rtl.epub");
    laid_out(&session);
    assert_eq!(session.dictionary_set().unwrap(), None, "the cleared choice stays cleared");
}

#[test]
fn the_background_and_covers_stop_reading_time() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_, page) = laid_out(&session);
    let start = Moment::now();
    let at = |secs: u64| Moment { mono: start.mono + Duration::from_secs(secs), unix: start.unix + secs };
    {
        let mut s = session.state.lock_unpoisoned();
        assert!(s.presented(page.generation, page.page as usize, page.part as usize, at(0)));
        s.leave(1, at(20));
        // A late settle of the same page isn't reading either.
        s.presented(page.generation, page.page as usize, page.part as usize, at(30));
        s.resume(false, at(60));
        s.set_covered(true, at(75));
        s.set_covered(false, at(100));
        s.leave(2, at(110));
    }
    wait(&session, |event| matches!(event, ReaderEvent::Flushed { request_id: 2, .. }));
    let read: u64 = shelf.saved(&session).unwrap().stats.unwrap().totals().secs;
    assert_eq!(read, 20 + 15 + 10);
}

#[test]
fn stats_from_a_reading_session_appear_in_the_summary() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    let (_, page) = laid_out(&session);
    let start = Moment::now();
    let at = |secs: u64| Moment { mono: start.mono + Duration::from_secs(secs), unix: start.unix + secs };
    {
        let mut s = session.state.lock_unpoisoned();
        assert!(s.presented(page.generation, page.page as usize, page.part as usize, at(0)));
        s.leave(1, at(40));
    }
    wait(&session, |event| matches!(event, ReaderEvent::Flushed { request_id: 1, .. }));
    let stats = shelf.app.stats().unwrap();
    let id = stats.overview(crate::StatsSpan::Week, 0).unwrap();
    let events = crate::stats::tests::wait_stats(&stats, |event| matches!(event, crate::StatsEvent::Overview { .. }));
    let overview = events
        .into_iter()
        .find_map(|event| match event {
            crate::StatsEvent::Overview { request_id, overview } if request_id == id => Some(overview),
            _ => None,
        })
        .unwrap();
    assert!(!overview.empty);
    assert_eq!((overview.totals.secs, overview.days_read), (40, 1));
    assert_eq!(overview.today.secs, 40);
    let id = stats.book(session.book_id()).unwrap();
    let events = crate::stats::tests::wait_stats(&stats, |event| matches!(event, crate::StatsEvent::Book { .. }));
    let book = events
        .into_iter()
        .find_map(|event| match event {
            crate::StatsEvent::Book { request_id, book, .. } if request_id == id => book,
            _ => None,
        })
        .unwrap();
    assert_eq!((book.book.book_id, book.book.totals.secs, book.book.sessions), (session.book_id(), 40, 1));
}

#[test]
fn a_dead_position_thread_still_answers_the_flush_and_the_close() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    laid_out(&session);
    let dies = |_| panic!("test: the position thread dies");
    session.state.lock_unpoisoned().writer.as_ref().unwrap().flush_then(dies).unwrap();
    let request = session.background().unwrap();
    let events = wait(&session, |event| matches!(event, ReaderEvent::Flushed { .. }));
    assert!(events.contains(&ReaderEvent::Flushed { request_id: request, saved: false }));
    session.close_book().unwrap();
    assert!(closed(&session).contains(&ReaderEvent::Closed { saved: false }));
    laid_out(&shelf.open("reader.epub"));
}

#[test]
fn lora_renders_distinct_greek_letters_through_fallback() {
    // Neither letter is in Lora. Without fallback both pages show the same missing glyph.
    let shelf = Shelf::with_books(2, |books| {
        std::fs::write(books.join("a.txt"), "α".repeat(8)).unwrap();
        std::fs::write(books.join("b.txt"), "ε".repeat(8)).unwrap();
    });
    assert_eq!(shelf.app.settings().unwrap().typography.font, "Lora");
    let render = |name| {
        let session = shelf.open(name);
        let (_, page) = laid_out(&session);
        let pixels = session.pixels(page.generation, page.page, page.part).unwrap().unwrap();
        session.close_book().unwrap();
        closed(&session);
        pixels.rgba().to_vec()
    };
    assert!(render("a.txt") != render("b.txt"));
}

#[test]
fn available_fonts_lists_the_registered_book_fonts() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    laid_out(&session);
    let fonts = shelf.app.available_fonts(None).unwrap();
    assert!(fonts.iter().any(|font| font.name == "Lora"), "{fonts:?}");
    assert!(fonts.iter().any(|font| font.name == "Literata"), "{fonts:?}");
    assert!(fonts.iter().all(|font| font.file.is_some() && font.index == 0), "{fonts:?}");
    assert!(fonts.windows(2).all(|pair| pair[0].name <= pair[1].name), "sorted: {fonts:?}");
    let mut names: Vec<_> = fonts.iter().map(|font| font.name.clone()).collect();
    names.dedup();
    assert_eq!(fonts.len(), names.len(), "one entry per family: {fonts:?}");
}

#[test]
fn a_second_book_thread_in_the_process_still_has_fonts() {
    let shelf = Shelf::new(&["reader.epub"]);
    let session = shelf.open("reader.epub");
    laid_out(&session);
    session.close_book().unwrap();
    closed(&session);
    drop(session);
    // The app starts another once this one is gone, as after a panic in it.
    // crengine keeps its registered fonts, and takes none of them twice.
    shelf.app.book_thread.lock_unpoisoned().take();
    laid_out(&shelf.open("reader.epub"));
}

#[test]
fn a_book_that_does_not_open_says_why_and_lets_go() {
    let shelf = Shelf::new(&["locked.pdf", "truncated.pdf", "reader.epub"]);
    let open = |fixture: &str| {
        let events = closed(&shelf.open(fixture));
        events.into_iter().find_map(|event| match event {
            ReaderEvent::OpenFailed { reason, .. } => Some(reason),
            _ => None,
        })
    };
    assert_eq!(open("locked.pdf"), Some(ReaderFailure::Password));
    assert_eq!(open("truncated.pdf"), Some(ReaderFailure::Damaged));
    let book = shelf.dir.path().join("files/books/reader.epub");
    std::fs::rename(&book, book.with_extension("away")).unwrap();
    assert_eq!(open("reader.epub"), Some(ReaderFailure::Missing));
    std::fs::rename(book.with_extension("away"), &book).unwrap();

    // Settings changed while it opens still end in the reason.
    let session = shelf.open("truncated.pdf");
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        // Only the loaded state, so the engine's answer isn't read yet.
        let mut s = session.state.lock_unpoisoned();
        session.bridge.drain().into_iter().for_each(|note| s.note(note));
        if s.phase == Phase::Open {
            let mut settings = shelf.app.settings().unwrap();
            settings.page_layout.top.on = !settings.page_layout.top.on;
            shelf.app.update_settings(settings).unwrap();
            assert!(s.settings_changed());
            break;
        }
        assert!(Instant::now() < deadline);
        drop(s);
        std::thread::sleep(Duration::from_millis(1));
    }
    let events = closed(&session);
    assert!(
        events.iter().any(|e| matches!(e, ReaderEvent::OpenFailed { reason: ReaderFailure::Damaged, .. })),
        "{events:?}"
    );
    drop(session);

    // A dead book thread ends the session, and the next book gets a new one.
    let dead = Arc::new(BookThread::over(Worker::stub(), SCREEN).used_for_test());
    let running = shelf.app.book_thread.lock_unpoisoned().replace(dead.clone());
    let events = closed(&shelf.open("reader.epub"));
    assert!(events.contains(&ReaderEvent::WorkerGone), "{events:?}");
    assert!(dead.is_gone());
    *shelf.app.book_thread.lock_unpoisoned() = running;
    laid_out(&shelf.open("reader.epub"));
}

#[test]
fn themes_colour_the_page_and_override_book_colours_only_when_set() {
    use super::types::theme_colors;

    assert!(theme_colors(Theme::Light).is_none());
    let sepia = theme_colors(Theme::Sepia).expect("Sepia has theme colours");
    assert!(!sepia.override_book);
    assert!(sepia.link.is_none());
    for theme in [
        Theme::Dark,
        Theme::Black,
        Theme::NordLight,
        Theme::Nord,
        Theme::DraculaAlucard,
        Theme::Dracula,
        Theme::GithubLight,
        Theme::GithubDark,
        Theme::TokyoNightLight,
        Theme::TokyoNight,
    ] {
        let colors = theme_colors(theme).expect("theme has theme colours");
        assert!(colors.override_book, "{theme:?} overrides book colours");
        assert!(colors.link.is_some(), "{theme:?} sets a readable link colour");
    }
}

#[test]
fn every_reading_theme_keeps_readable_contrast_and_polarity() {
    use super::types::theme_colors;
    use verso_core::document::ThemeColors;
    use verso_core::gfx::Color;

    let luminance = |c: Color| {
        let channel = |v: u8| {
            let c = f64::from(v) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
    };
    let contrast = |a: Color, b: Color| {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    };
    let plain = ThemeColors { text: Color::gray(0), background: Color::gray(255), link: None, override_book: false };
    for (theme, dark) in [
        (Theme::Light, false),
        (Theme::Sepia, false),
        (Theme::Dark, true),
        (Theme::Black, true),
        (Theme::NordLight, false),
        (Theme::Nord, true),
        (Theme::DraculaAlucard, false),
        (Theme::Dracula, true),
        (Theme::GithubLight, false),
        (Theme::GithubDark, true),
        (Theme::TokyoNightLight, false),
        (Theme::TokyoNight, true),
    ] {
        assert_eq!(theme.is_dark(), dark, "{theme:?} dark page");
        let colors = theme_colors(theme).unwrap_or(plain);
        let text = contrast(colors.text, colors.background);
        assert!(text >= 7.0, "{theme:?} text contrast is {text:.2}");
        if let Some(link) = colors.link {
            let ratio = contrast(link, colors.background);
            assert!(ratio >= 4.5, "{theme:?} link contrast is {ratio:.2}");
        }
    }
}

#[test]
fn presented_prepares_dictionaries_for_the_book_language() {
    let shelf = Shelf::new(&["reader.epub"]);
    let dictionary = shelf.app.dictionary().unwrap();
    assert_eq!(dictionary.prepared_language_for_test(), None);
    let session = shelf.open("reader.epub");
    let (_layout, page) = laid_out(&session);
    assert_eq!(dictionary.prepared_language_for_test(), None);
    present(&session, &page);
    assert!(dictionary.prepared_language_for_test().is_some());
    // A dictionary reopened after a panic knows the language at once, and is
    // prepared for the open book too.
    let language = dictionary.prepared_language_for_test();
    dictionary.close_for_test();
    let fresh = shelf.app.dictionary().unwrap();
    assert!(!Arc::ptr_eq(&dictionary, &fresh));
    assert_eq!(fresh.prepared_language_for_test(), language);
    fresh.prepare(None, String::new());
    present(&session, &page);
    assert_eq!(fresh.prepared_language_for_test(), language);
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn reader_follows_app_dark_mode_without_saving_settings_and_skips_pdfs() {
    let shelf = Shelf::new(&["reader.epub", "text.pdf"]);
    let mut settings = shelf.app.settings().unwrap();
    settings.theme = Theme::Sepia;
    settings.theme_dark = Theme::Black;
    shelf.app.update_settings(settings).unwrap();
    let settings_path = shelf.app.paths.data.join("settings.json");
    let before_bytes = std::fs::read(&settings_path).unwrap();

    // Opens directly in dark mode with theme_dark.
    let session = shelf.open_mode("reader.epub", true);
    let (black, first) = laid_out(&session);
    assert_eq!(black.background_color, 0xFF00_0000);
    assert!(present(&session, &first));
    assert!(session.go_to_page(2).unwrap());
    let events = wait(&session, |event| matches!(event, ReaderEvent::Page { page } if page.page == 2));
    let at_two = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            ReaderEvent::Page { page } if page.page == 2 => Some(page),
            _ => None,
        })
        .unwrap();
    assert!(present(&session, &at_two));

    // Switching to light mode mid-book lays out once, keeps the passage, and doesn't save settings.
    assert!(!session.set_app_dark(true).unwrap(), "same mode does nothing");
    assert!(session.set_app_dark(false).unwrap());
    let (sepia, after) = laid_out(&session);
    assert_eq!(sepia.generation, black.generation + 1, "lays out exactly once");
    assert_eq!(sepia.background_color, 0xFFF6_ECD9);
    assert_eq!(after.page, at_two.page, "keeps the passage");
    assert_eq!(std::fs::read(&settings_path).unwrap(), before_bytes, "does not save settings");
    session.close_book().unwrap();
    closed(&session);

    // Editing the inactive theme does not relayout the open book.
    let session = shelf.open_mode("reader.epub", false);
    let (light_open, _) = laid_out(&session);
    let mut settings = shelf.app.settings().unwrap();
    settings.theme_dark = Theme::Dark;
    shelf.app.update_settings(settings).unwrap();
    assert!(!session.settings_changed().unwrap(), "inactive theme change does not relayout");
    assert!(session.set_app_dark(true).unwrap());
    let (dark_layout, _) = laid_out(&session);
    assert_eq!(dark_layout.generation, light_open.generation + 1);
    assert_eq!(dark_layout.background_color, 0xFF14_1926);
    session.close_book().unwrap();
    closed(&session);

    // Choosing the same theme for both modes avoids relayout on mode switch.
    let mut settings = shelf.app.settings().unwrap();
    settings.theme = Theme::Sepia;
    settings.theme_dark = Theme::Sepia;
    shelf.app.update_settings(settings).unwrap();
    let session = shelf.open_mode("reader.epub", false);
    laid_out(&session);
    assert!(!session.set_app_dark(true).unwrap(), "matching themes do not relayout");
    session.close_book().unwrap();
    closed(&session);

    // PDFs are not laid out again when switching modes.
    let session = shelf.open_mode("text.pdf", false);
    laid_out(&session);
    assert!(!session.set_app_dark(true).unwrap(), "PDF does not relayout for dark mode");
    let extra = session.drain().unwrap();
    assert!(!extra.iter().any(|e| matches!(e, ReaderEvent::Layout { .. })));
    session.close_book().unwrap();
    closed(&session);
}

#[test]
fn a_thread_started_for_fonts_gets_the_real_screen_once() {
    let (worker, commands) = Worker::recording_stub();
    let thread = BookThread::over(worker, ReaderScreen { width: 1, height: 1, dpi: 160, header_outside: false });
    let phone = ReaderScreen { width: 1080, height: 2400, dpi: 420, header_outside: false };
    thread.configure(phone);
    thread.configure(phone);
    let sent: Vec<_> = commands.try_iter().collect();
    assert!(
        matches!(sent[..], [Command::Configure { dpi: 420, page_budget }] if page_budget == phone.page_bytes()),
        "one Configure with the phone's density and budget"
    );
}

#[test]
fn a_thread_that_died_before_any_session_is_replaced() {
    assert!(BookThread::over(Worker::stub(), SCREEN).is_gone());
}

#[test]
fn the_books_wikipedia_is_its_language_until_one_is_chosen() {
    let shelf = Shelf::new(&["rtl.epub"]);
    let session = shelf.open("rtl.epub");
    laid_out(&session);
    let languages = session.online_languages().unwrap().unwrap();
    assert_eq!(Some(&languages.wikipedia), languages.book_wikipedia.as_ref(), "the language decides at first");
    assert!(!session.set_wikipedia_language("x-unknown".into()).unwrap());
    assert!(session.set_wikipedia_language("nb-NO".into()).unwrap());
    assert!(!session.set_wikipedia_language("no".into()).unwrap(), "the same one changes nothing");
    assert!(flushed(&session));
    assert_eq!(shelf.saved(&session).unwrap().wikipedia_language.as_deref(), Some("no"));
    session.close_book().unwrap();
    closed(&session);
    drop(session);
    let session = shelf.open("rtl.epub");
    laid_out(&session);
    assert_eq!(session.online_languages().unwrap().unwrap().wikipedia, "no");
    session.close_book().unwrap();
    closed(&session);
}
