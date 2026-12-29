//! The session over real files: MP3s made here, and a readaloud made from the
//! reader's fixture.

use std::io::{Read, Write};
use std::path::Path;

use verso_core::store::BookState;
use verso_core::store::audio::ReadaloudMode as SavedMode;

use super::*;
use crate::app::App;
use crate::library::LibraryEvent;
use crate::library::tests::{TestWaker, test_app, wait_event};
use crate::reader::tests as reader;

/// About 6 s of silence: what one track needs to be in a book.
const FRAMES: usize = 230;

fn frame(id: &str, body: &[u8]) -> Vec<u8> {
    let size = body.len();
    let synchsafe = [(size >> 21) as u8 & 0x7f, (size >> 14) as u8 & 0x7f, (size >> 7) as u8 & 0x7f, size as u8 & 0x7f];
    [id.as_bytes(), &synchsafe, &[0, 0], body].concat()
}

/// An MP3 with chapters at these times.
fn mp3(path: &Path, chapters: &[(&str, u32)]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, mp3_bytes(&[], chapters, FRAMES)).unwrap();
}

/// An MP3 of so many `frames`, about 26 ms each, with these ID3 text tags.
pub(crate) fn mp3_bytes(tags: &[(&str, &str)], chapters: &[(&str, u32)], frames: usize) -> Vec<u8> {
    let text = |title: &str| frame("TIT2", &[&[3][..], title.as_bytes()].concat());
    let chapter = |(i, (title, start)): (usize, &(&str, u32))| {
        let times = [start.to_be_bytes(), [0; 4], [0xff; 4], [0xff; 4]].concat();
        frame("CHAP", &[format!("c{i}\0").as_bytes(), &times, &text(title)].concat())
    };
    let tags = tags.iter().flat_map(|(id, text)| frame(id, &[&[3][..], text.as_bytes()].concat()));
    let content: Vec<u8> = tags.chain(chapters.iter().enumerate().flat_map(chapter)).collect();
    let tag = frame("ID3\x04", &content);
    // The tag's header is a frame's without the flags' second half.
    let header = [&b"ID3\x04\0\0"[..], &tag[4..8]].concat();
    let audio = [&[0xff, 0xfb, 0x90, 0][..], &[0; 413]].concat().repeat(frames);
    [header, content, audio].concat()
}

/// A folder audiobook of two tracks, the second with chapters.
fn dune(books: &Path) {
    mp3(&books.join("Dune/1.mp3"), &[]);
    mp3(&books.join("Dune/2.mp3"), &[("Arrakis", 0), ("", 3_000)]);
}

/// `reader.epub` with a Media Overlay in its package.
pub(crate) fn readaloud(books: &Path) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures/reader.epub");
    let mut from = zip::ZipArchive::new(std::fs::File::open(from).unwrap()).unwrap();
    let mut to = zip::ZipWriter::new(std::fs::File::create(books.join("aloud.epub")).unwrap());
    for i in 0..from.len() {
        let mut entry = from.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        if name == "book.opf" {
            let opf = String::from_utf8(bytes).unwrap();
            bytes = opf
                .replace(
                    "</manifest>",
                    r#"<item id="smil" href="one.smil" media-type="application/smil+xml"/></manifest>"#,
                )
                .replace(r#"<item id="one""#, r#"<item id="one" media-overlay="smil""#)
                .into_bytes();
        }
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        to.start_file(name, stored).unwrap();
        to.write_all(&bytes).unwrap();
    }
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    to.start_file("one.smil", stored).unwrap();
    to.write_all(
        br#"<smil><body><par><text src="one.xhtml#p0"/><audio src="one.mp3" clipEnd="60s"/></par></body></smil>"#,
    )
    .unwrap();
    to.start_file("one.mp3", stored).unwrap();
    to.write_all(&mp3_bytes(&[], &[], FRAMES)).unwrap();
    to.finish().unwrap();
}

/// An app whose library is one audiobook, and its id.
fn shelf(populate: impl FnOnce(&Path)) -> (tempfile::TempDir, Arc<App>, String) {
    let (dir, app) = test_app(TestWaker::new());
    populate(&dir.path().join("files/books"));
    let mut id = String::new();
    wait_event(&app.library().unwrap(), |event| match event {
        LibraryEvent::Snapshot { snapshot } if snapshot.books.len() == 1 && !snapshot.partial => {
            id.clone_from(&snapshot.books[0].id);
            true
        }
        _ => false,
    });
    (dir, app, id)
}

pub(crate) fn wait(session: &AudioSession, mut found: impl FnMut(&AudioEvent) -> bool) -> Vec<AudioEvent> {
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

fn opened(session: &AudioSession) -> AudioOpened {
    let events = wait(session, |event| matches!(event, AudioEvent::Opened { .. }));
    let book = events.into_iter().find_map(|event| match event {
        AudioEvent::Opened { book } => Some(book),
        _ => None,
    });
    book.unwrap()
}

/// Opens `id` and waits for its place; a readaloud gets a one-minute track.
pub(crate) fn play(app: &App, id: &str) -> (Arc<AudioSession>, AudioOpened) {
    let session = app.open_audio(id.to_owned()).unwrap();
    let book = opened(&session);
    if book.kind == AudioKind::Readaloud {
        assert_eq!((book.tracks[0].name.as_str(), book.tracks[0].duration_ms), ("one.mp3", 60_000));
    }
    (session, book)
}

fn in_minutes(minutes: u64) -> Moment {
    let now = Moment::now();
    Moment { mono: now.mono + Duration::from_secs(60 * minutes), unix: now.unix + 60 * minutes }
}

/// Plays on after a pause of some minutes.
pub(crate) fn resume_later(session: &AudioSession, track: u32, position_ms: u64, duration_ms: u64) {
    session.with("resume_later", |s| s.playing(track, position_ms, duration_ms, in_minutes(5))).unwrap();
}

/// Jumps while paused, some minutes after `resume_later`.
pub(crate) fn seek_later(session: &AudioSession, track: u32, position_ms: u64, duration_ms: u64) {
    session.request("seek_later", |s, id| s.seeked(id, track, position_ms, duration_ms, in_minutes(10))).unwrap();
}

/// Whether the request's flush was saved.
fn flushed(session: &AudioSession, request: Result<u64, MobileError>) -> bool {
    let request = request.unwrap();
    let answer = |event: &AudioEvent| matches!(event, AudioEvent::Flushed { request_id, .. } if *request_id == request);
    wait(session, answer).contains(&AudioEvent::Flushed { request_id: request, saved: true })
}

fn changed(session: &AudioSession, request: Result<u64, MobileError>) -> AudioBookmarkChange {
    let request = request.unwrap();
    let mut answer = None;
    wait(session, |event| match event {
        AudioEvent::BookmarkChanged { request_id, change } if *request_id == request => {
            answer = Some(change.clone());
            true
        }
        _ => false,
    });
    answer.unwrap()
}

fn closed(session: &AudioSession) -> Vec<AudioEvent> {
    wait(session, |event| matches!(event, AudioEvent::Closed { .. }))
}

pub(crate) fn close(session: &AudioSession) {
    session.close_book().unwrap();
    assert_eq!(closed(session).last(), Some(&AudioEvent::Closed { saved: true }));
}

fn saved(app: &App, id: &str) -> BookState {
    app.store.book_state_to_edit(id).unwrap().unwrap_or_default()
}

fn place(app: &App, id: &str) -> Option<(u32, u64)> {
    saved(app, id).audio?.place.map(|place| (place.track_index, place.position_ms))
}

#[test]
fn an_audiobook_opens_plays_and_comes_back_where_it_was() {
    let (_dir, app, id) = shelf(dune);
    let session = app.open_audio(id.clone()).unwrap();
    let mut chapters = Vec::new();
    let events = wait(&session, |event| match event {
        AudioEvent::Chapters { chapters: list, complete } => {
            chapters = list.iter().map(|c| (c.track, c.start_ms, c.title.clone())).collect();
            *complete
        }
        _ => false,
    });
    let Some(AudioEvent::Opened { book }) = events.first() else { panic!("{events:?}") };
    assert_eq!((book.kind, book.place, book.speed, book.last_mode), (AudioKind::Audiobook, None, None, None));
    assert_eq!(book.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["1.mp3", "2.mp3"]);
    assert!(book.tracks.iter().all(|t| {
        let AudioSource::File { path } = &t.source else { panic!("{t:?}") };
        Path::new(path).is_file() && t.duration_ms > 5_000
    }));
    assert_eq!(chapters, [(0, 0, "Ch. 1".into()), (1, 0, "Arrakis".into()), (1, 3_000, "Ch. 2".into())]);

    // Looking around starts nothing; playing does, with a checkpoint every `SAVE_EVERY`.
    assert!(flushed(&session, session.seeked(1, 1_000, 0)));
    assert_eq!(place(&app, &id), None);
    let start = Moment::now();
    let later = |secs| Moment { mono: start.mono + Duration::from_secs(secs), unix: start.unix + secs };
    let at = |secs, track, ms| session.state.lock_unpoisoned().playing(track, ms, 60_000, later(secs));
    let queued = || {
        let state = session.state.lock_unpoisoned();
        state.writer.as_ref().unwrap().flush().unwrap();
        place(&app, &id)
    };
    at(0, 0, 100);
    assert_eq!(queued(), Some((0, 100)));
    at(5, 0, 5_100);
    assert_eq!(queued(), Some((0, 100)));
    at(6, 1, 0);
    assert_eq!(queued(), Some((1, 0)), "another track");
    at(33, 1, 27_000);
    assert_eq!(queued(), Some((1, 0)));
    at(37, 1, 31_000);
    assert_eq!(queued(), Some((1, 31_000)));
    assert!(session.set_speed(Some(9.0)).unwrap() && !session.set_speed(Some(f32::NAN)).unwrap());
    // Past the end as the player knows it.
    session.state.lock_unpoisoned().paused(99, 1, 60_000, 54_500, later(60));
    wait(&session, |event| *event == AudioEvent::Flushed { request_id: 99, saved: true });
    let state = saved(&app, &id);
    assert_eq!(place(&app, &id), Some((1, 54_500)));
    assert_eq!(state.stats.unwrap().listening_secs, 60);
    wait_event(&app.library().unwrap(), |event| match event {
        LibraryEvent::Home { home } => {
            home.current.as_ref().is_some_and(|b| b.book.id == id && b.book.progress == state.progress)
        }
        _ => false,
    });
    // Tracks that aren't there are the last one's beginning.
    assert!(flushed(&session, session.seeked(u32::MAX, u64::MAX, u64::MAX)));
    assert_eq!(place(&app, &id), Some((1, 0)));
    close(&session);
    assert!(flushed(&session, session.flush()), "answered after the close");

    // The folder got a track; the place is found by its name.
    let mut moved = saved(&app, &id);
    let place = moved.audio.as_mut().unwrap().place.as_mut().unwrap();
    (place.track_index, place.position_ms) = (0, 4_000);
    app.store.save_book(&id, &moved).unwrap();
    let (session, book) = play(&app, &id);
    assert_eq!((book.place, book.speed), (Some(AudioPoint { track: 1, position_ms: 4_000 }), Some(3.0)));
    close(&session);
}

#[test]
fn time_listened_follows_the_place_at_its_speed_when_reports_are_far_apart() {
    let (_dir, app, id) = shelf(dune);
    let mut settings = app.settings().unwrap();
    settings.playback_speed = 2.0;
    app.update_settings(settings).unwrap();
    let (session, _) = play(&app, &id);
    let start = Moment::now();
    let later = |secs| Moment { mono: start.mono + Duration::from_secs(secs), unix: start.unix + secs };
    let playing = |secs, ms| session.state.lock_unpoisoned().playing(0, ms, 0, later(secs));
    playing(0, 0);
    // Held back an hour by sleep, two hours of audio later.
    playing(3_600, 7_200_000);
    // Stuck for the next one: only what the place may lag behind by.
    playing(7_200, 7_200_000);
    // Back near the start. The audio on both sides of the jump counts.
    session.state.lock_unpoisoned().seeked(98, 0, 1_000, 0, later(7_210));
    playing(7_230, 41_000);
    // A slower speed since then: as if it was slower all along.
    assert!(session.set_speed(Some(0.5)).unwrap());
    session.state.lock_unpoisoned().paused(99, 0, 61_000, 0, later(7_270));
    wait(&session, |event| *event == AudioEvent::Flushed { request_id: 99, saved: true });
    assert_eq!(saved(&app, &id).stats.unwrap().listening_secs, 3_600 + 5 + 10 + 20 + 40);
    close(&session);
}

#[test]
fn playing_to_the_end_finishes_the_book_and_playing_it_again_rereads_it() {
    let (_dir, app, id) = shelf(dune);
    let (session, _) = play(&app, &id);
    let finish = |session: &AudioSession| {
        session.playing(1, 3_000, 6_000).unwrap();
        let request = session.ended(6_000).unwrap();
        let events =
            wait(session, |event| matches!(event, AudioEvent::Flushed { request_id, .. } if *request_id == request));
        events.iter().filter(|event| matches!(event, AudioEvent::Finished { .. })).count()
    };
    assert!(flushed(&session, session.ended(6_000)));
    assert!(!saved(&app, &id).finished, "nothing was playing");
    assert_eq!(finish(&session), 1);
    let state = saved(&app, &id);
    assert_eq!((state.finished, state.progress, place(&app, &id)), (true, 10_000, Some((1, 6_000))));
    assert_eq!(finish(&session), 0, "it is finished already");
    // From before the end, and late: nothing starts again.
    session.playing(1, 5_900, 6_000).unwrap();
    assert!(!session.state.lock_unpoisoned().playing);
    let home = |shown: bool| {
        wait_event(&app.library().unwrap(), |event| match event {
            LibraryEvent::Home { home } => home.current.as_ref().is_some_and(|b| b.book.id == id) == shown,
            _ => false,
        });
    };
    home(false);
    assert!(session.undo_finish().unwrap());
    home(true);
    // The stop comes before the end; one in the middle isn't the end.
    for (ms, finished) in [(3_000, false), (5_500, true)] {
        session.playing(1, 3_000, 6_000).unwrap();
        session.paused(1, ms, 6_000).unwrap();
        assert!(flushed(&session, session.ended(6_000)));
        assert_eq!(saved(&app, &id).finished, finished, "{ms}");
    }
    // Played again from the start in the same session.
    session.playing(0, 0, 6_000).unwrap();
    session.playing(0, 500, 6_000).unwrap();
    assert!(flushed(&session, session.paused(0, 500, 6_000)));
    assert!(saved(&app, &id).rereading);
    // Marked in the library while paused, then played on: re-read again.
    let mark = |finished| {
        let ids = std::slice::from_ref(&id);
        let (_, error) = app.store.set_finished(ids, finished, app.store.book_saves(), &|_| None);
        assert!(error.is_none(), "{error:?}");
    };
    mark(true);
    assert!(!saved(&app, &id).rereading);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !saved(&app, &id).rereading {
        session.playing(1, 1_000, 6_000).unwrap();
        session.drain().unwrap();
        assert!(Instant::now() < deadline, "the re-read never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(finish(&session), 1);

    // Marked unfinished in the library while the session is open.
    let (_, error) = app.store.set_finished(std::slice::from_ref(&id), false, app.store.book_saves(), &|_| None);
    assert!(error.is_none(), "{error:?}");
    session.playing(1, 0, 6_000).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while session.state.lock_unpoisoned().status.finished() {
        session.drain().unwrap();
        assert!(Instant::now() < deadline, "the status never arrived");
    }
    assert_eq!(finish(&session), 1);
    close(&session);

    let (session, book) = play(&app, &id);
    assert_eq!(book.place, None, "from the beginning");
    session.playing(0, 0, 0).unwrap();
    session.playing(0, 1_000, 0).unwrap();
    assert!(flushed(&session, session.flush()));
    let state = saved(&app, &id);
    assert!(state.finished && state.rereading);
    assert_eq!(finish(&session), 1);
    close(&session);

    // Marked unfinished right before the session starts a re-read by itself.
    let (session, _) = play(&app, &id);
    session.playing(0, 0, 0).unwrap();
    let (_, error) = app.store.set_finished(std::slice::from_ref(&id), false, app.store.book_saves(), &|_| None);
    assert!(error.is_none(), "{error:?}");
    let deadline = Instant::now() + Duration::from_secs(20);
    while session.state.lock_unpoisoned().status.finished() {
        session.playing(0, 1_000, 0).unwrap();
        session.drain().unwrap();
        assert!(Instant::now() < deadline, "the status never arrived");
        std::thread::sleep(Duration::from_millis(5));
    }
    close(&session);
}

#[test]
fn deleting_the_book_ends_its_session_and_nothing_more_counts_as_saved() {
    let (_dir, app, id) = shelf(dune);
    for paused in [true, false] {
        let (session, _) = play(&app, &id);
        session.playing(0, 1_000, 6_000).unwrap();
        assert!(flushed(&session, session.paused(0, 2_000, 6_000)));
        app.store.remove_book(&id).unwrap();
        if paused {
            let request = session.flush().unwrap();
            let events = closed(&session);
            assert!(events.contains(&AudioEvent::Flushed { request_id: request, saved: false }), "{events:?}");
            assert_eq!(events.last(), Some(&AudioEvent::Closed { saved: false }));
        } else {
            session.playing(0, 3_000, 6_000).unwrap();
            assert_eq!(session.state.lock_unpoisoned().phase, Phase::Ended);
            closed(&session);
        }
        assert!(app.store.book_state_to_edit(&id).unwrap().is_none());
    }

    // Deleted after its record was read, before the session has it.
    let session = app.open_audio(id.clone()).unwrap();
    while session.bridge.is_empty() {
        std::thread::sleep(Duration::from_millis(5));
    }
    app.store.remove_book(&id).unwrap();
    let events = closed(&session);
    assert!(matches!(events[0], AudioEvent::OpenFailed { reason: AudioFailure::Missing, .. }), "{events:?}");
}

#[test]
fn bookmarks_are_added_listed_toggled_and_removed() {
    let (_dir, app, id) = shelf(dune);
    let (session, _) = play(&app, &id);
    let AudioBookmarkChange::Added { id: late } = changed(&session, session.add_bookmark(1, 4_000)) else { panic!() };
    assert_eq!(changed(&session, session.add_bookmark(1, 4_500)), AudioBookmarkChange::Added { id: late.clone() });
    assert!(matches!(changed(&session, session.toggle_bookmark(0, 2_000, false)), AudioBookmarkChange::Added { .. }));
    let list = |session: &AudioSession| {
        let request = session.bookmarks().unwrap();
        let mut found = None;
        wait(session, |event| match event {
            AudioEvent::Bookmarks { request_id, bookmarks } if *request_id == request => {
                found.clone_from(bookmarks);
                true
            }
            _ => false,
        });
        found.unwrap().into_iter().map(|b| (b.track, b.position_ms, b.chapter)).collect::<Vec<_>>()
    };
    assert_eq!(list(&session), [(0, 2_000, "Ch. 1".into()), (1, 4_000, "Ch. 2".into())]);
    assert_eq!(changed(&session, session.toggle_bookmark(0, 2_000, false)), AudioBookmarkChange::Removed);
    let note = session.set_bookmark_note(late.clone(), Some("spice".into()));
    assert_eq!(changed(&session, note), AudioBookmarkChange::Edited);
    let request = session.bookmarks().unwrap();
    let mut noted = String::new();
    wait(&session, |event| match event {
        AudioEvent::Bookmarks { request_id, bookmarks: Some(marks) } if *request_id == request => {
            noted = marks.iter().find(|mark| mark.note.as_deref() == Some("spice")).unwrap().id.clone();
            true
        }
        _ => false,
    });
    assert_eq!(changed(&session, session.set_bookmark_note(late, None)), AudioBookmarkChange::Failed);
    assert_eq!(changed(&session, session.remove_bookmark(noted)), AudioBookmarkChange::Removed);
    assert_eq!(list(&session), []);
    // Asked for right before the close, it is still done.
    let last = session.add_bookmark(0, 0).unwrap();
    session.close_book().unwrap();
    assert!(closed(&session).iter().any(|event| {
        matches!(event, AudioEvent::BookmarkChanged { request_id, change: AudioBookmarkChange::Added { .. } } if *request_id == last)
    }));
    assert_eq!(changed(&session, session.add_bookmark(0, 0)), AudioBookmarkChange::Failed);
}

#[test]
fn a_dead_worker_ends_the_session_with_every_answer_and_the_place_saved() {
    let (_dir, app, id) = shelf(dune);
    let (session, _) = play(&app, &id);
    session.playing(0, 1_000, 6_000).unwrap();
    session.playing(0, 2_000, 6_000).unwrap();
    session.state.lock_unpoisoned().jobs.as_ref().unwrap().send(Job::Panic).unwrap();
    let request = session.bookmarks().unwrap();
    let events = closed(&session);
    assert!(events.contains(&AudioEvent::Bookmarks { request_id: request, bookmarks: None }), "{events:?}");
    assert!(events.contains(&AudioEvent::WorkerGone), "{events:?}");
    assert_eq!(events.last(), Some(&AudioEvent::Closed { saved: true }));
    assert_eq!(place(&app, &id), Some((0, 2_000)));
    // The book is free again.
    let (session, book) = play(&app, &id);
    assert_eq!(book.place, Some(AudioPoint { track: 0, position_ms: 2_000 }));
    close(&session);
}

#[test]
fn an_opening_session_waits_for_its_turn_and_gives_it_up_when_it_ends() {
    let (dir, app, id) = shelf(dune);
    let turn = app.turns().claim(&id);
    let first = app.open_audio(id.clone()).unwrap();
    let second = app.open_audio(id.clone()).unwrap();
    // The second ended the first, which leaves the queue without its turn.
    assert_eq!(closed(&first), [AudioEvent::Closed { saved: true }]);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(second.drain().unwrap(), []);
    drop(turn);
    opened(&second);

    // Dropped without a close, it still saves before the next one reads.
    second.playing(0, 100, 6_000).unwrap();
    second.playing(0, 3_000, 6_000).unwrap();
    drop(second);
    let (third, book) = play(&app, &id);
    assert_eq!(book.place, Some(AudioPoint { track: 0, position_ms: 3_000 }));
    close(&third);

    // A failed open leaves the book free.
    let folder = dir.path().join("files/books/Dune");
    std::fs::rename(&folder, dir.path().join("away")).unwrap();
    let failed = app.open_audio(id.clone()).unwrap();
    let events = closed(&failed);
    assert!(matches!(events[0], AudioEvent::OpenFailed { reason: AudioFailure::Missing, .. }), "{events:?}");
    std::fs::rename(dir.path().join("away"), folder).unwrap();
    close(&play(&app, &id).0);
}

#[test]
fn a_readaloud_goes_between_the_reader_and_the_player_with_one_writer() {
    let shelf = reader::Shelf::with_books(1, readaloud);
    let app = &shelf.app;
    let id = shelf.id("aloud.epub");
    let session = shelf.open("aloud.epub");
    let (_, page) = reader::laid_out(&session);
    assert!(session.attach_narration().unwrap());
    reader::wait(&session, |event| matches!(event, crate::ReaderEvent::Narration { .. }));
    assert!(session.locate_cue(page.generation, 10, None, None, None).unwrap());
    let answer = reader::wait(&session, |event| matches!(event, crate::ReaderEvent::CueLocated { .. }));
    assert!(
        answer.iter().any(|event| matches!(event, crate::ReaderEvent::CueLocated { request_id: 10, cue: Some(0), .. }))
    );
    assert!(session.go_to_progress(5_000).unwrap());
    let events =
        reader::wait(&session, |event| matches!(event, crate::ReaderEvent::Page { page: p } if p.page > page.page));
    let page = events.iter().rev().find_map(|event| match event {
        crate::ReaderEvent::Page { page } => Some(page.clone()),
        _ => None,
    });
    let page = page.unwrap();
    let page_generation = page.generation;
    assert!(reader::present(&session, &page));
    assert!(!session.locate_cue(page_generation + 1, 1, None, None, None).unwrap());

    // The player joins the reader's FIFO and sees what it already presented.
    let (audio, book) = play(app, &id);
    assert_eq!((book.kind, book.place, book.last_mode), (AudioKind::Readaloud, None, None));
    let read = saved(app, &id);
    assert!(!read.position.0.is_empty() && read.progress > 0);
    assert!(session.locate_cue(page_generation, 1, Some(0), None, None).unwrap());
    reader::wait(&session, |event| {
        matches!(event, crate::ReaderEvent::CueLocated { request_id: 1, page: Some(_), .. })
    });
    session.close_book().unwrap();
    assert_eq!(reader::closed(&session).last(), Some(&crate::ReaderEvent::Closed { saved: true }));
    drop(session);
    let Some(AudioSource::File { path }) = &book.epub else { panic!() };
    let AudioSource::Zip { offset, size, compressed_size, deflated: false, .. } = book.tracks[0].source else {
        panic!()
    };
    assert_eq!(size, compressed_size);
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[offset as usize..(offset + size) as usize], mp3_bytes(&[], &[], FRAMES));
    audio.playing(0, 100, 0).unwrap();
    audio.playing(0, 45_000, 0).unwrap();
    // A bookmark keeps the sentence heard; past the clip there is none.
    for ms in [45_000, 60_000] {
        assert!(matches!(changed(&audio, audio.add_bookmark(0, ms)), AudioBookmarkChange::Added { .. }));
    }
    let request = audio.bookmarks().unwrap();
    let marks =
        wait(&audio, |event| matches!(event, AudioEvent::Bookmarks { request_id, .. } if *request_id == request));
    let Some(AudioEvent::Bookmarks { bookmarks: Some(marks), .. }) = marks.last() else { panic!("{marks:?}") };
    assert!(marks[0].spoken.starts_with("0. The quiet reader paused"), "{marks:?}");
    assert_eq!((marks.len(), marks[1].spoken.as_str()), (2, ""));

    // A player keeps going while its reader reopens.
    assert!(flushed(&audio, audio.flush()));
    let session = shelf.open("aloud.epub");
    let (_, page) = reader::laid_out(&session);
    let heard = saved(app, &id);
    assert_eq!(place(app, &id), Some((0, 45_000)));
    assert_eq!((heard.progress, &heard.position), (7_500, &read.position));
    assert_eq!(heard.audio.unwrap().last_mode, Some(SavedMode::Listen));
    assert!(reader::present(&session, &page));
    assert!(flushed(&audio, audio.paused(0, 45_200, 0)));
    assert_eq!(saved(app, &id).audio.unwrap().last_mode, Some(SavedMode::Listen));
    close(&audio);
    // Closed while the player opens, over and over: each waits for the last.
    for ms in [1_000, 2_000, 3_000] {
        let (audio, book) = play(app, &id);
        assert_eq!(book.last_mode, Some(ReadaloudMode::Listen));
        audio.playing(0, 100, 0).unwrap();
        audio.playing(0, ms, 0).unwrap();
        drop(app.open_audio(id.clone()).unwrap());
        drop(audio);
    }
    session.close_book().unwrap();
    reader::closed(&session);
    drop(session);
    let session = shelf.open("aloud.epub");
    let (_, page) = reader::laid_out(&session);
    assert_eq!(place(app, &id), Some((0, 3_000)));
    // The page it opens on isn't read yet, with the place heard still ahead.
    assert!(reader::present(&session, &page));
    for number in [6, page.page] {
        assert!(session.go_to_page(number).unwrap());
        assert!(reader::present(&session, &reader::page_shown(&session, number)));
    }
    session.close_book().unwrap();
    reader::closed(&session);
    let read_again = saved(app, &id);
    assert_eq!((read_again.progress, read_again.audio.unwrap().last_mode), (read.progress, Some(SavedMode::Read)));
}

#[test]
fn a_readaloud_read_and_heard_at_once_counts_its_time_and_its_finish_once() {
    let shelf = reader::Shelf::with_books(1, readaloud);
    let app = &shelf.app;
    let id = shelf.id("aloud.epub");
    let start = Moment::now();
    let at = |secs: u64| Moment { mono: start.mono + Duration::from_secs(secs), unix: start.unix + secs };
    // The player keeps the book's writer while readers come and go.
    let (audio, _) = play(app, &id);
    let session = shelf.open("aloud.epub");
    let (_, page) = reader::laid_out(&session);
    reader::present_at(&session, &page, at(0));
    reader::leave_at(&session, at(30));
    session.close_book().unwrap();
    reader::closed(&session);
    drop(session);
    let hidden = BookState { hidden_from_continue: true, ..saved(app, &id) };
    app.store.save_book(&id, &hidden).unwrap();

    let session = shelf.open("aloud.epub");
    let (layout, page) = reader::laid_out(&session);
    reader::present_at(&session, &page, at(100));
    audio.with("playing", |s| s.playing(0, 100, 0, at(120))).unwrap();
    // The reader hears of both only with its next call, when it is long over.
    audio.with("paused", |s| s.paused(u64::MAX, 0, 25_000, 0, at(145))).unwrap();
    reader::leave_at(&session, at(160));
    let state = saved(app, &id);
    assert!(!state.hidden_from_continue, "opened again");
    let stats = state.stats.unwrap();
    assert_eq!((stats.totals().secs, stats.listening_secs), (30 + 20 + 15, 25));

    // The narration finishes the book; turning to its end isn't another finish.
    audio.playing(0, 59_000, 0).unwrap();
    audio.playing(0, 59_500, 0).unwrap();
    assert!(flushed(&audio, audio.ended(60_000)));
    assert!(saved(app, &id).finished);
    assert!(session.go_to_page(layout.pages - 2).unwrap());
    assert!(reader::present(&session, &reader::page_shown(&session, layout.pages - 2)));
    assert!(session.turn(true).unwrap());
    assert!(reader::present(&session, &reader::page_shown(&session, layout.pages - 1)));
    assert_eq!(reader::endings(&session.drain().unwrap()).0, []);
    assert!(session.undo_finish().unwrap());
    close(&audio);
    session.close_book().unwrap();
    reader::closed(&session);
    assert!(!saved(app, &id).finished);
}

#[test]
fn another_book_is_read_while_the_audio_plays_and_both_are_saved() {
    let shelf = reader::Shelf::with_books(2, |books| {
        dune(books);
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures/reader.epub");
        std::fs::copy(from, books.join("reader.epub")).unwrap();
    });
    let app = &shelf.app;
    let id = shelf.id("Dune");
    let (audio, _) = play(app, &id);
    assert!(matches!(app.open_audio(shelf.id("reader.epub")), Err(MobileError::InvalidInput { .. })));
    let session = shelf.open("reader.epub");
    let (_, page) = reader::laid_out(&session);
    audio.playing(0, 1_000, 6_000).unwrap();
    assert!(reader::present(&session, &page));
    assert!(flushed(&audio, audio.paused(0, 2_000, 6_000)));
    session.close_book().unwrap();
    reader::closed(&session);
    assert_eq!(place(app, &id), Some((0, 2_000)));
    let home = app.store.home_summary().unwrap();
    assert_eq!(home.books.len(), 2, "both were opened");
    close(&audio);
}
