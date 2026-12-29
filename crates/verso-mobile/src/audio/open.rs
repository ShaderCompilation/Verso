//! Opening and closing: the session's own worker waits for the book's turn,
//! reads the saved state, then the files' chapters; a closing thread writes
//! what is left and lets the book go.

use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::turns::Writer;
use verso_core::annotations::audio::Words;
use verso_core::audio::smil::{self, SmilTimeline};
use verso_core::library::Book;
use verso_core::library::audio::{
    BookChapter, Chapter, MAX_CHAPTERS, TrackInfo, book_chapters, bookmark_chapter, read_track, read_track_from_reader,
};
use verso_core::library::source;
use verso_core::reader::status::ReadStatus;
use verso_core::stats::Title;
use verso_core::stats::tracker::Moment;
use verso_core::store::audio::{self as saved_audio, AudioPosition, playing_time_ms};
use verso_core::store::{BookState, Store};
use verso_core::storyteller::sync::SpineMap;

use super::bookmarks::{Reply, Work};
use super::storyteller::ReadaloudMap;
use super::{
    AudioChapter, AudioEvent, AudioFailure, AudioOpened, AudioPoint, AudioSession, AudioSource, AudioTrack, Phase,
    ReadaloudMode, Session,
};
use crate::bridge::{self, Bridge, Waker, dirty};
use crate::error::MobileError;
use crate::handoff::{Ask, Chapters, Found, Places, Request};
use crate::jobs::JobWorker;
use crate::library::{AudioKind, Library};
use crate::settings::SavedSettings;
use crate::source::Links;
use crate::storyteller::StorytellerSyncHub;
use crate::turns::{Claim, Ticket};

/// Work for the session's worker.
pub(super) enum Job {
    /// Reads what the book opens with, once it is this session's turn.
    Load(Ticket),
    Bookmark {
        request_id: u64,
        work: Work,
        reply: Reply,
    },
    Handoff {
        request_id: u64,
        ask: Ask,
        used: u64,
        chapters: Chapters<BookChapter>,
    },
    #[cfg(test)]
    Panic,
}

/// What the session's threads tell it.
pub(super) enum Note {
    /// The saved state, tracks as the player finds them, optional EPUB source,
    /// and optional Readaloud SMIL+spine map for Storyteller Listen-Only sync.
    Loaded(Box<BookState>, Vec<AudioTrack>, Option<AudioSource>, Option<Box<ReadaloudMap>>),
    LoadFailed(AudioFailure, String),
    Chapters {
        chapters: Vec<BookChapter>,
        complete: bool,
    },
    Handoff {
        request_id: u64,
        found: Option<Found>,
    },
    Event(AudioEvent),
    /// The record after something else saved books, and `status_changes` when
    /// it was asked for.
    Record {
        saved: Box<BookState>,
        status_changes: u64,
    },
    Closed {
        saved: bool,
    },
    WorkerGone,
}

/// The file of track `track` of `book`, a real or a linked one.
fn track_path(book: &Book, track: usize) -> PathBuf {
    match book.audio.as_ref().and_then(|folder| folder.tracks.get(track)) {
        Some(track) => book.path.join(&track.file.name),
        None => book.path.clone(),
    }
}

/// A linked document's bytes until the session ends, however slow they come.
struct Stoppable<'a> {
    reader: source::Reader,
    stop: &'a AtomicBool,
}

impl Read for Stoppable<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // Not `Interrupted`, which readers take as a reason to go on.
        if self.stop.load(Ordering::Relaxed) { Err(io::Error::other("closed")) } else { self.reader.read(buf) }
    }
}

impl Seek for Stoppable<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.reader.seek(to)
    }
}

type LoadedTracks = (Vec<AudioTrack>, Option<Box<ReadaloudMap>>);

fn tracks(book: &Book, store: &Store, stop: &AtomicBool) -> anyhow::Result<LoadedTracks> {
    let source = |path: PathBuf| AudioSource::File { path: path.display().to_string() };
    if book.metadata.has_readaloud {
        // Only Storyteller's places need the cues.
        let cache = &store.paths().cache;
        let timeline = book.storyteller.is_some().then(|| SmilTimeline::load(cache, book, stop)).transpose()?;
        let own;
        let zipped = match &timeline {
            Some(timeline) => &timeline.tracks,
            None => {
                own = smil::load_tracks(cache, book, stop)?;
                &own
            }
        };
        let list = zipped
            .iter()
            .map(|t| AudioTrack {
                source: AudioSource::Zip {
                    offset: t.offset,
                    compressed_size: t.compressed_size,
                    size: t.size,
                    deflated: t.deflated,
                    crc32: t.crc32,
                },
                name: t.path.clone(),
                title: String::new(),
                duration_ms: t.duration_ms,
            })
            .collect();
        let readaloud_map = timeline.and_then(|timeline| {
            SpineMap::from_epub(&book.path).ok().map(|spine| Box::new(ReadaloudMap::new(timeline, spine)))
        });
        return Ok((list, readaloud_map));
    }
    let list = match &book.audio {
        Some(folder) => folder
            .tracks
            .iter()
            .map(|track| AudioTrack {
                source: source(book.path.join(&track.file.name)),
                name: track.file.name.clone(),
                title: track.title.clone(),
                duration_ms: track.duration_ms,
            })
            .collect(),
        None => vec![AudioTrack {
            source: source(book.path.clone()),
            name: String::new(),
            title: String::new(),
            duration_ms: book.metadata.duration_ms,
        }],
    };
    Ok((list, None))
}

/// `tracks` as places find them.
pub(super) fn named(tracks: &[AudioTrack]) -> Vec<saved_audio::Track<'_>> {
    tracks.iter().map(|t| saved_audio::Track { name: &t.name, duration_ms: t.duration_ms }).collect()
}

/// Tells whether the book was deleted since the session opened. Reads no file.
#[derive(Clone)]
pub(super) struct Removal {
    store: Store,
    book_id: String,
    /// `Store::book_saves` when the session opened.
    opened_at: u64,
}

impl Removal {
    pub(super) fn happened(&self) -> bool {
        self.store.book_removed_since(&self.book_id, self.opened_at)
    }
}

/// The worker's side: the files' chapters as far as they are read.
struct Files {
    store: Store,
    links: Arc<Links>,
    book: Book,
    bridge: Arc<Bridge<Note>>,
    stop: Arc<AtomicBool>,
    tracks: Vec<AudioTrack>,
    /// `Store::book_saves` when the book opened: a removal since ends its edits.
    opened_at: u64,
    chapters: Vec<Option<Vec<Chapter>>>,
    /// How many more chapters are kept in all.
    room: usize,
    /// The tracks still to read, the next one last.
    unread: Vec<usize>,
}

impl Files {
    fn load(&mut self, turn: &Ticket) {
        // The session ended before its turn came.
        if !turn.wait() {
            return;
        }
        let linked = source::is_linked(&self.book.path);
        let there = if self.book.audio.is_some() { self.book.path.is_dir() } else { self.book.path.is_file() };
        if !linked && !there {
            let detail = format!("{} isn't there", self.book.path.display());
            return self.bridge.post_always(Note::LoadFailed(AudioFailure::Missing, detail));
        }
        let (loaded_tracks, readaloud_map) = match tracks(&self.book, &self.store, &self.stop) {
            Ok(loaded) => loaded,
            Err(error) => {
                return self.bridge.post_always(Note::LoadFailed(AudioFailure::Unavailable, format!("{error:#}")));
            }
        };
        self.tracks = loaded_tracks;
        let mut epub =
            self.book.metadata.has_readaloud.then(|| AudioSource::File { path: self.book.path.display().to_string() });
        if linked {
            for track in 0..self.tracks.len() {
                let Some(source) = self.links.audio_source(&track_path(&self.book, track)) else {
                    let detail = format!("{} was listed again", self.book.path.display());
                    return self.bridge.post_always(Note::LoadFailed(AudioFailure::Changed, detail));
                };
                if epub.is_some() {
                    epub = Some(source);
                    break;
                }
                self.tracks[track].source = source;
            }
        }
        // As in the reader: only an unreadable record is an error.
        let saved = match self.store.book_state_to_edit(&self.book.id) {
            Ok(saved) => saved.unwrap_or_default(),
            Err(e) => {
                return self.bridge.post_always(Note::LoadFailed(AudioFailure::StateUnreadable, format!("{e:#}")));
            }
        };
        let place = saved.audio.as_ref().and_then(|audio| audio.place.as_ref());
        let first = place.and_then(|place| place.find(&named(&self.tracks))).map_or(0, |(track, _)| track);
        if linked && let Err(e) = self.links.check_audio(&track_path(&self.book, first), Some(&self.stop)) {
            let reason = match e.kind() {
                // Of a folder's tracks, one was renamed or left; it is still a book.
                ErrorKind::NotFound if self.book.audio.is_none() => AudioFailure::Missing,
                ErrorKind::NotFound | ErrorKind::StaleNetworkFileHandle => AudioFailure::Changed,
                ErrorKind::PermissionDenied => AudioFailure::Access,
                _ => AudioFailure::Unavailable,
            };
            let detail = format!("{}: {e}", self.book.path.display());
            return self.bridge.post_always(Note::LoadFailed(reason, detail));
        }
        self.chapters = vec![None; self.tracks.len()];
        if self.book.metadata.has_readaloud {
            // Its audio is inside the EPUB. Never scan the archive as an MP3.
            self.chapters.fill(Some(Vec::new()));
            self.bridge.post_always(Note::Loaded(Box::new(saved), self.tracks.clone(), epub, readaloud_map));
            self.post_chapters(true);
            return;
        }
        self.unread = (0..self.tracks.len()).rev().filter(|&track| track != first).collect();
        if !self.tracks.is_empty() {
            self.unread.push(first);
        }
        self.bridge.post_always(Note::Loaded(Box::new(saved), self.tracks.clone(), epub, None));
        if self.tracks.is_empty() {
            self.post_chapters(true);
        }
    }

    /// One track's chapters. A file that can't be read, or makes the parser
    /// panic, still plays: it just has none. Nor has one that reading may
    /// download, or a linked one when the session ends first.
    fn read(&mut self, track: usize) -> &[Chapter] {
        let slot = &mut self.chapters[track];
        if slot.is_none() {
            let path = track_path(&self.book, track);
            let (links, stop) = (&self.links, &self.stop);
            let linked = source::is_linked(&path);
            let read = bridge::call("reading a track's chapters", || {
                let read = if !linked {
                    read_track(&path)
                } else if links.is_on_device(&path) {
                    read_linked(&path, stop)
                } else {
                    return Ok(Vec::new());
                };
                read.map(|info| info.chapters).map_err(|e| MobileError::Io { message: format!("{e:#}") })
            });
            if linked && read.is_err() && stop.load(Ordering::Relaxed) {
                return &[];
            }
            let mut own = read.unwrap_or_else(|e| {
                log::warn!("no chapters from {}: {e}", path.display());
                Vec::new()
            });
            if own.len() > self.room {
                own = Vec::new();
            }
            self.room -= own.len();
            *slot = Some(own);
        }
        slot.as_deref().unwrap_or_default()
    }

    /// Reads one more track; true while others are left.
    fn read_next(&mut self) -> bool {
        if self.stop.load(Ordering::Relaxed) {
            self.unread.clear();
        }
        let first = self.unread.len() == self.tracks.len();
        let Some(track) = self.unread.pop() else { return false };
        self.read(track);
        let complete = self.unread.is_empty();
        if first || complete {
            self.post_chapters(complete);
        }
        !complete
    }

    fn post_chapters(&self, complete: bool) {
        let chapters = if self.tracks.is_empty() { Vec::new() } else { book_chapters(&self.book, &self.chapters) };
        self.bridge.post_always(Note::Chapters { chapters, complete });
    }

    fn bookmark(&mut self, request_id: u64, work: Work, reply: Reply) {
        let words = match &work {
            Work::Add(place) | Work::Toggle { place, .. } => {
                let track = place.track_index as usize;
                self.read(track);
                let own = self.chapters[track].as_deref().unwrap_or_default();
                Words {
                    chapter: bookmark_chapter(&self.book, own, track, place.position_ms),
                    spoken: self.spoken(track, place.position_ms),
                }
            }
            Work::List | Work::Remove(_) | Work::Note { .. } => Words::default(),
        };
        reply.answer(work.run(&self.store, &self.book, self.opened_at, words).note(request_id));
    }

    /// A readaloud's sentence there. Without one the bookmark is its time, as an audiobook's.
    fn spoken(&self, track: usize, ms: u64) -> String {
        if !self.book.metadata.has_readaloud {
            return String::new();
        }
        verso_core::audio::smil::spoken_text(&self.store.paths().cache, &self.book, track, ms, &self.stop)
            .unwrap_or_else(|e| {
                log::warn!("the sentence spoken in {}: {e:#}", self.book.id);
                None
            })
            .unwrap_or_default()
    }
}

fn read_linked(path: &Path, stop: &AtomicBool) -> anyhow::Result<TrackInfo> {
    read_track_from_reader(Stoppable { reader: source::open_until(path, stop)?, stop })
}

/// What a session leaves to its closing thread. The fields drop in this order
/// when that thread can't start: the claim only after the writer.
struct Closing {
    writer: Option<Writer>,
    jobs: Option<JobWorker<Job>>,
    claim: Option<Claim>,
    library: Weak<Library>,
    removal: Removal,
    /// Everything owed reached the writer.
    settled: bool,
    reply: Reply,
}

impl Closing {
    fn run(self) {
        let Self { writer, jobs, claim, library, removal, settled, reply } = self;
        let saved = writer.as_ref().is_none_or(|writer| match writer.flush() {
            Ok(()) => true,
            Err(e) => {
                log::error!("closing the audio: {e:#}");
                false
            }
        });
        let wrote = writer.is_some();
        drop(writer);
        // Finish accepted bookmark requests before announcing Closed.
        drop(jobs);
        drop(claim);
        if wrote && let Some(library) = library.upgrade() {
            let _ = library.reload_home();
        }
        reply.answer(Note::Closed { saved: saved && settled && !removal.happened() });
    }
}

impl AudioSession {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn open(
        store: Store,
        library: &Arc<Library>,
        links: Arc<Links>,
        claim: Claim,
        book: Book,
        kind: AudioKind,
        waker: Arc<dyn Waker>,
        places: Arc<Places>,
        storyteller_sync: Arc<StorytellerSyncHub>,
        settings: Arc<SavedSettings>,
    ) -> Result<Arc<Self>, MobileError> {
        let bridge = Arc::new(Bridge::new(waker, dirty::AUDIO));
        let stop = Arc::new(AtomicBool::new(false));
        let opened_at = store.book_saves();
        let removal = Removal { store: store.worker_clone(), book_id: book.id.clone(), opened_at };
        let mut files = Files {
            store: store.worker_clone(),
            links,
            book: book.clone(),
            bridge: bridge.clone(),
            stop: stop.clone(),
            tracks: Vec::new(),
            opened_at,
            chapters: Vec::new(),
            room: MAX_CHAPTERS,
            unread: Vec::new(),
        };
        let jobs = JobWorker::spawn_with_idle("verso-mobile-audio", bridge.clone(), Note::WorkerGone, move |job| {
            match job {
                Some(Job::Load(turn)) => files.load(&turn),
                Some(Job::Bookmark { request_id, work, reply }) => files.bookmark(request_id, work, reply),
                Some(Job::Handoff { request_id, ask, used, chapters }) => {
                    let cut = || {
                        chapters.names();
                    };
                    let found = ask.look(&files.store, &files.book.id, used, cut);
                    files.bridge.post_always(Note::Handoff { request_id, found });
                }
                #[cfg(test)]
                Some(Job::Panic) => panic!("test panic"),
                None => return files.read_next(),
            }
            !files.unread.is_empty()
        })
        .map_err(|e| MobileError::Io { message: format!("starting the audio thread: {e}") })?;
        jobs.send(Job::Load(claim.ticket()))?;
        let session = Session {
            kind,
            book_saves: opened_at,
            removal,
            store,
            library: Arc::downgrade(library),
            bridge: bridge.clone(),
            jobs: Some(jobs),
            claim: Some(claim),
            stop,
            phase: Phase::Loading,
            events: Vec::new(),
            writer: None,
            lengths: Vec::new(),
            tracks: Arc::default(),
            chapters: Chapters::new(Arc::default()),
            chapters_read: false,
            status: ReadStatus::default(),
            status_changes: 0,
            stats: Default::default(),
            settings,
            speed: None,
            slowest: f32::INFINITY,
            playing: false,
            went_on: false,
            ended: false,
            asked_at_start: false,
            heard: None,
            last_heard: (0, 0),
            here: (0, 0),
            last_used: 0,
            handoff: Request::default(),
            places: places.clone(),
            storyteller: Default::default(),
            storyteller_sync,
            readaloud_map: None,
            last_save: None,
            started: false,
            closing: None,
            closed: None,
            flushes_at_close: Vec::new(),
            book,
        };
        let book_id = session.book.id.clone();
        Ok(Arc::new(Self { book_id, bridge, state: Mutex::new(session), places, next_request: AtomicU64::new(0) }))
    }
}

impl Session {
    pub(super) fn note(&mut self, note: Note) {
        match note {
            Note::Loaded(saved, tracks, epub, readaloud_map) if self.phase == Phase::Loading => {
                self.lengths = tracks.iter().map(|t| t.duration_ms).collect();
                self.tracks = tracks.into();
                self.readaloud_map = readaloud_map;
                self.open(&saved, epub);
            }
            Note::LoadFailed(reason, detail) if self.phase == Phase::Loading => {
                self.open_failed(reason, detail);
            }
            // Closed before the state was read.
            Note::Loaded(..) | Note::LoadFailed(..) => {}
            Note::Chapters { chapters, complete } => {
                let chapter = |c: &BookChapter| AudioChapter {
                    track: c.track as u32,
                    start_ms: c.start_ms,
                    duration_ms: c.duration_ms,
                    title: c.title.clone(),
                };
                self.events.push(AudioEvent::Chapters { chapters: chapters.iter().map(chapter).collect(), complete });
                (self.chapters, self.chapters_read) = (Chapters::new(chapters.into()), complete);
            }
            Note::Handoff { request_id, found } => self.handoff_found(request_id, found),
            Note::Event(event) => self.events.push(event),
            Note::Record { saved, status_changes } => {
                if status_changes == self.status_changes {
                    self.status.changed_elsewhere(&saved);
                    // It was changed before the audio started, not during it.
                    if std::mem::take(&mut self.asked_at_start) {
                        self.status.audio_started();
                    }
                } else {
                    // Read before the session's own change: asked for again.
                    self.book_saves = u64::MAX;
                }
            }
            Note::Closed { saved } => self.closed(saved),
            Note::WorkerGone => self.lost(),
        }
    }

    fn open_failed(&mut self, reason: AudioFailure, detail: String) {
        log::warn!("not playing {}: {detail}", self.book.id);
        self.events.push(AudioEvent::OpenFailed { reason, detail });
        self.end(Moment::now());
    }

    fn open(&mut self, saved: &BookState, epub: Option<AudioSource>) {
        self.phase = Phase::Open;
        let writer =
            self.claim.as_ref().unwrap().writer(&self.store, saved, self.bridge.shared_waker(dirty::POSITION_WRITER));
        writer.stats_title(Title::of(&self.book));
        self.writer = Some(writer);
        // After making the writer, which only respects a later deletion itself.
        if self.removal.happened() {
            return self.open_failed(AudioFailure::Missing, "it was deleted".into());
        }
        self.status = ReadStatus::opened(saved);
        let audio = saved.audio.as_ref();
        let place = audio.and_then(|a| a.place.as_ref()).and_then(|place| place.find(&named(&self.tracks)));
        self.started = place.is_some();
        self.speed = audio.and_then(|a| a.speed);
        self.last_used = saved.last_opened;
        let over = |(track, ms)| {
            saved.progress_is_audio() && saved.progress >= 10_000
                || AudioPosition::new(&named(&self.tracks), track, ms, 0, 0).progress >= 10_000
        };
        let again = self.status.finished() && !self.status.rereading();
        let place = place.filter(|&place| !(again && over(place)));
        self.here = place.unwrap_or_default();
        self.start_storyteller();
        self.events.push(AudioEvent::Opened {
            book: AudioOpened {
                kind: self.kind,
                epub,
                tracks: self.tracks.to_vec(),
                duration_ms: playing_time_ms(&self.book),
                place: place.map(|(track, position_ms)| AudioPoint { track: track as u32, position_ms }),
                speed: self.speed,
                last_mode: audio.and_then(|a| a.last_mode).map(|mode| match mode {
                    saved_audio::ReadaloudMode::Read => ReadaloudMode::Read,
                    saved_audio::ReadaloudMode::Listen => ReadaloudMode::Listen,
                }),
            },
        });
    }

    /// Closes the book, however the session ends; `Closed` follows from the
    /// closing thread. Only the first call does anything.
    pub(super) fn end(&mut self, at: Moment) {
        if self.phase == Phase::Ended {
            return;
        }
        let _ = bridge::call("the audio's place at the end", || {
            if let Some(spot) = self.spot() {
                self.places.left_listening(&self.book.id, spot, at.unix);
            }
            Ok(())
        });
        if self.phase == Phase::Loading
            && let Some(claim) = &self.claim
        {
            // Nothing was written, and the worker may still wait for its turn.
            claim.cancel();
        }
        self.phase = Phase::Ended;
        self.bridge.wake_others(dirty::ALL);
        self.stop.store(true, Ordering::Relaxed);
        // Whatever panics here, the book is let go and `Closed` comes.
        let settled = bridge::call("saving the audio at the end", || {
            self.settle(at);
            self.storyteller_push_or_flush(true, at);
            Ok(())
        });
        let closing = Closing {
            writer: self.writer.take(),
            jobs: self.jobs.take(),
            claim: self.claim.take(),
            library: self.library.clone(),
            removal: self.removal.clone(),
            settled: settled.is_ok(),
            reply: Reply::new(&self.bridge, Note::Closed { saved: false }),
        };
        // Not the worker, which may be dead or reading a file.
        let spawned = std::thread::Builder::new().name("verso-mobile-audio-close".into()).spawn(|| closing.run());
        match spawned {
            Ok(closing) => self.closing = Some(closing),
            Err(e) => log::error!("closing the audio on the bridge thread: {e}"),
        }
    }

    /// Everything is written, or failed: answers what waited for it.
    fn closed(&mut self, saved: bool) {
        self.closed = Some(saved);
        let waiting = std::mem::take(&mut self.flushes_at_close);
        self.events.extend(waiting.into_iter().map(|request_id| AudioEvent::Flushed { request_id, saved }));
        self.events.push(AudioEvent::Closed { saved });
    }
}
