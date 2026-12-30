//! Storyteller downloads: the `verso-storyteller` thread.
//!
//! Jobs run one at a time, in order, and each accepted one has exactly one
//! outcome ([`Downloads::take_done`]), a cancelled or panicked one too. The
//! thread lives only while there are jobs. A cancel doesn't wait for a read
//! from the server, which nothing can stop and may take minutes: that thread
//! is left to end by itself, and another goes on with the queue.
//!
//! A file streams into intake's part file beside the shared free-space
//! reserve, is checked like any received book, and enters the library through
//! its worker, marked with its [`StorytellerSource`]. A book the library
//! already has, byte for byte, is marked instead of kept twice.
//!
//! Books go to `storyteller/` in the books folder. The scan makes tracks side
//! by side one audiobook, so an audiobook gets a folder of its own there,
//! unless it is one `.m4b`. The server sends an audiobook of several files as
//! a ZIP: it is unpacked into a hidden folder first, its files laid flat, since
//! folders inside would split the book. Every name is made here or cleaned,
//! and an entry that would leave the folder refuses the whole archive. So does
//! a track Verso can't play: the book would lack it without a word.
//!
//! ponytail: the ZIP and its unpacked files are on storage together, so a
//! large audiobook briefly needs twice its size. Unpacking while it streams
//! would save that, but the ZIP's sizes only come at its end.

use std::collections::{HashSet, VecDeque};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use zip::ZipArchive;

use super::client::{Client, Error, Login};
use super::{Edition, StorytellerSource, is_uuid};
use crate::device::Waker;
use crate::download::Pacer;
use crate::library::audiobook::{MAX_BYTES, MAX_TRACKS, TrackFile, cover_rank};
use crate::library::format::{BookFormat, is_audio_name, split_name};
use crate::library::intake::{self, PartFile, StrideReservation};
use crate::library::worker::{audio_folders, stamp};
use crate::library::{Book, audio, collections, files, fingerprint, source};
use crate::lock::MutexExt;
use crate::net::{Answer, FetchError, SaveError};
use crate::network::{self, CONNECT_WAIT, Network, Unreached};
use crate::opds::client::{ClientError, content_disposition_filename};
use crate::opds::downloads::{clean_stem, fit_name};
use crate::store::Store;

/// Where downloads go in the books folder.
const FOLDER: &str = "storyteller";
/// Where an audiobook is unpacked, in [`FOLDER`]. Hidden, so no scan looks.
const STAGING: &str = ".verso-storyteller";
/// Files in an audiobook's ZIP, pictures and notes included.
const MAX_ENTRIES: usize = 4 * MAX_TRACKS;
const MAX_ENTRY_NAME: usize = 1024;
const ZIP: &[u8] = b"PK\x03\x04";
/// What else Storyteller takes for audio (its media-types `table.ts`), beside
/// the names [`track_extension`] changes.
const UNPLAYABLE: [&str; 6] = ["aac", "aiff", "alac", "mogg", "wav", "weba"];
/// What telling an audio file by its bytes takes.
const HEAD: usize = 36;

/// A book to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub source: StorytellerSource,
    /// For the file's name.
    pub title: String,
    pub author: String,
    /// As the catalogue has it: for progress, and to hold room early.
    pub size: Option<u64>,
}

/// Why a download wasn't accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The book's id isn't a UUID.
    BadBook,
    /// The same edition is waiting or running.
    AlreadyQueued,
}

/// Why a download ended without a book. No text in it names an address.
#[derive(Clone, Debug, PartialEq)]
pub enum DownloadError {
    Unreached(Unreached),
    Server(Error),
    TooLarge,
    /// No room beside the reserve.
    SpaceFull,
    /// Not the book it should be, or damaged.
    Invalid(String),
    /// Audio that Verso can't play, or can't keep as one book.
    Unsupported(String),
    Io(String),
    /// Nothing is saved until Verso starts again (`Store::freeze`).
    Frozen,
    Cancelled,
    /// It panicked.
    Stopped,
}

impl DownloadError {
    /// For the log.
    pub fn kind(&self) -> String {
        match self {
            Self::Server(e) => e.kind(),
            Self::Invalid(why) => format!("invalid: {why}"),
            Self::Unsupported(why) => format!("unsupported: {why}"),
            e => format!("{e:?}"),
        }
    }
}

impl From<Error> for DownloadError {
    fn from(e: Error) -> Self {
        match e {
            Error::Request(ClientError::Save(SaveError::Cancelled)) => Self::Cancelled,
            // The chunk check found no room.
            Error::Request(ClientError::Save(SaveError::Stalled)) => Self::SpaceFull,
            Error::Request(ClientError::Save(SaveError::Io(e))) => e.into(),
            Error::Request(ClientError::Fetch(FetchError::TooLarge(_))) => Self::TooLarge,
            e => Self::Server(e),
        }
    }
}

impl From<io::Error> for DownloadError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

impl From<intake::Error> for DownloadError {
    fn from(e: intake::Error) -> Self {
        match e {
            intake::Error::SpaceFull => Self::SpaceFull,
            intake::Error::TooLarge(_) => Self::TooLarge,
            intake::Error::SpaceUnreadable(e) | intake::Error::Io { error: e, .. } => e.into(),
            e @ (intake::Error::Name(_) | intake::Error::Invalid(_) | intake::Error::Metadata { .. }) => {
                Self::Invalid(e.to_string())
            }
            e => Self::Io(e.to_string()),
        }
    }
}

fn invalid(why: impl ToString) -> DownloadError {
    DownloadError::Invalid(why.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Queued,
    /// Getting on the network and asking.
    Preparing,
    /// Of the size the catalogue gave, None when it gave none.
    Downloading {
        done: u64,
        total: Option<u64>,
    },
    /// Checking, unpacking and adding to the library.
    Finishing,
}

/// A download that waits or runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub id: u64,
    pub source: StorytellerSource,
    pub step: Step,
}

/// How a download ended: the library book's id, or None when the file is saved
/// but no library was running to take it. The next scan finds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub id: u64,
    pub source: StorytellerSource,
    pub result: Result<Option<String>, DownloadError>,
}

#[derive(Clone)]
struct Job {
    id: u64,
    download: Download,
    login: Login,
    cancel: Arc<AtomicBool>,
}

impl Job {
    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn check(&self) -> Result<(), DownloadError> {
        if self.is_cancelled() { Err(DownloadError::Cancelled) } else { Ok(()) }
    }

    /// The name its file or folder starts from: `Title - Author`.
    fn stem(&self) -> String {
        let Download { title, author, .. } = &self.download;
        let stem = if author.trim().is_empty() { title.clone() } else { format!("{title} - {author}") };
        // A leading dot would hide the book from the library.
        let stem = clean_stem(&stem).trim_start_matches(['.', ' ']).to_owned();
        if stem.is_empty() { self.download.source.edition.as_str().to_owned() } else { stem }
    }
}

struct Working {
    job: Job,
    step: Step,
    /// The room held for its file while it reads from the server. Until that
    /// ends, its thread touches nothing but its own part file, so a cancel may
    /// leave it.
    reading: Option<Arc<Mutex<StrideReservation>>>,
}

#[derive(Default)]
struct State {
    queue: VecDeque<Job>,
    working: Option<Working>,
    done: Vec<Done>,
    /// The number of the thread that takes the jobs. It clears this under the
    /// lock when it finds no more; one that finds another here was left.
    thread: Option<u64>,
    last_thread: u64,
    last_id: u64,
    revision: u64,
    pacer: Pacer,
}

pub struct Downloads {
    store: Store,
    network: Arc<dyn Network>,
    waker: Waker,
    state: Mutex<State>,
}

impl Downloads {
    /// `waker` is called when [`Self::revision`] moved.
    pub fn new(store: &Store, network: Arc<dyn Network>, waker: Waker) -> Arc<Self> {
        Arc::new(Self { store: store.catalog_context(), network, waker, state: Mutex::default() })
    }

    /// Queues a download under `login` and returns its id.
    pub fn download(self: &Arc<Self>, download: Download, login: Login) -> Result<u64, Refused> {
        if !is_uuid(&download.source.book_uuid) {
            return Err(Refused::BadBook);
        }
        let mut state = self.state.lock_unpoisoned();
        let running = state.working.iter().map(|working| &working.job);
        if state.queue.iter().chain(running).any(|job| job.download.source == download.source && !job.is_cancelled()) {
            return Err(Refused::AlreadyQueued);
        }
        state.last_id += 1;
        let id = state.last_id;
        state.queue.push_back(Job { id, download, login, cancel: Arc::default() });
        self.start(&mut state);
        self.changed(state);
        Ok(id)
    }

    /// Starts the thread if jobs wait for one.
    fn start(self: &Arc<Self>, state: &mut State) {
        if state.thread.is_some() || state.queue.is_empty() {
            return;
        }
        state.last_thread += 1;
        let (this, number) = (self.clone(), state.last_thread);
        match std::thread::Builder::new().name("verso-storyteller".into()).spawn(move || this.work(number)) {
            Ok(_) => state.thread = Some(number),
            Err(e) => {
                log::error!("starting Storyteller downloads: {e}");
                let failed = std::mem::take(&mut state.queue);
                state.done.extend(failed.into_iter().map(|job| Done {
                    id: job.id,
                    source: job.download.source,
                    result: Err(DownloadError::Io(e.to_string())),
                }));
            }
        }
    }

    /// Stops download `id`. One that is already being added to the library may
    /// still finish.
    pub fn cancel(self: &Arc<Self>, id: u64) {
        self.cancel_where(|job| job.id == id);
    }

    pub fn cancel_all(self: &Arc<Self>) {
        self.cancel_where(|_| true);
    }

    fn cancel_where(self: &Arc<Self>, which: impl Fn(&Job) -> bool) {
        let mut state = self.state.lock_unpoisoned();
        let (mut cancelled, queue): (VecDeque<_>, _) =
            std::mem::take(&mut state.queue).into_iter().partition(|j| which(j));
        state.queue = queue;
        if let Some(working) = state.working.take_if(|working| which(&working.job)) {
            working.job.cancel.store(true, Ordering::Relaxed);
            if let Some(room) = &working.reading {
                room.lock_unpoisoned().release();
                state.thread = None;
                cancelled.push_front(working.job);
            } else {
                state.working = Some(working);
            }
        }
        if cancelled.is_empty() {
            return;
        }
        state.done.extend(cancelled.into_iter().map(|job| Done {
            id: job.id,
            source: job.download.source,
            result: Err(DownloadError::Cancelled),
        }));
        self.start(&mut state);
        self.changed(state);
    }

    /// Moves with every change of [`Self::running`] or [`Self::take_done`].
    pub fn revision(&self) -> u64 {
        self.state.lock_unpoisoned().revision
    }

    /// The downloads that run or wait, in order.
    pub fn running(&self) -> Vec<Running> {
        let state = self.state.lock_unpoisoned();
        let working = state.working.iter().map(|working| (&working.job, working.step));
        working
            .chain(state.queue.iter().map(|job| (job, Step::Queued)))
            .map(|(job, step)| Running { id: job.id, source: job.download.source.clone(), step })
            .collect()
    }

    /// The downloads that ended since the last call.
    pub fn take_done(&self) -> Vec<Done> {
        std::mem::take(&mut self.state.lock_unpoisoned().done)
    }

    fn changed(&self, mut state: MutexGuard<'_, State>) {
        state.revision += 1;
        drop(state);
        self.waker.wake();
    }

    fn work(&self, number: u64) {
        loop {
            let job = {
                let mut state = self.state.lock_unpoisoned();
                let Some(job) = state.queue.pop_front() else {
                    state.thread = None;
                    return;
                };
                state.working = Some(Working { job: job.clone(), step: Step::Preparing, reading: None });
                self.changed(state);
                job
            };
            let started = Instant::now();
            // The phone goes on after a panic, and this job still needs its outcome.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run(&job)))
                .unwrap_or(Err(DownloadError::Stopped));
            match &result {
                Ok(_) => log::info!("Storyteller download: done in {:?}", started.elapsed()),
                Err(e) => log::info!("Storyteller download: stopped after {:?}: {}", started.elapsed(), e.kind()),
            }
            let mut state = self.state.lock_unpoisoned();
            if state.thread != Some(number) {
                return; // Left by a cancel, which told the outcome.
            }
            state.working = None;
            state.done.push(Done { id: job.id, source: job.download.source, result });
            self.changed(state);
        }
    }

    /// Lets a cancel leave `job` from here to [`Step::Finishing`], while it
    /// reads from the server into `room`.
    fn reading(&self, job: &Job, room: &Arc<Mutex<StrideReservation>>) -> Result<(), DownloadError> {
        let mut state = self.state.lock_unpoisoned();
        if let Some(working) = &mut state.working {
            working.reading = Some(room.clone());
        }
        state.pacer = Pacer::default();
        // Under the lock, as a cancel is: it comes before this or sees it.
        job.check()
    }

    /// Goes on from [`Self::reading`], unless a cancel left `job`.
    fn finishing(&self, job: &Job) -> Result<(), DownloadError> {
        let mut state = self.state.lock_unpoisoned();
        job.check()?;
        if let Some(working) = &mut state.working {
            (working.step, working.reading) = (Step::Finishing, None);
        }
        self.changed(state);
        Ok(())
    }

    /// Shows how much of `job` arrived, at most once a second.
    fn arrived(&self, job: &Job, done: u64, total: Option<u64>) {
        let mut state = self.state.lock_unpoisoned();
        // The working job may be another by now.
        if job.is_cancelled() || !state.pacer.due(Some((done, total.unwrap_or(u64::MAX))), Instant::now()) {
            return;
        }
        if let Some(working) = &mut state.working {
            working.step = Step::Downloading { done, total };
            self.changed(state);
        }
    }

    fn frozen(&self) -> bool {
        self.store.frozen() || self.store.live_data_edited()
    }

    fn run(&self, job: &Job) -> Result<Option<String>, DownloadError> {
        let Download { source, size, .. } = &job.download;
        // A saved index would overwrite the edits a restart is to read.
        if self.frozen() {
            return Err(DownloadError::Frozen);
        }
        let audiobook = source.edition == Edition::Audiobook;
        let most = if audiobook { MAX_BYTES } else { intake::MAX_EPUB_BYTES };
        if size.is_some_and(|size| size > most) {
            return Err(DownloadError::TooLarge);
        }
        let dir = self.folder()?;
        let hold = network::reach(&*self.network, "a Storyteller download", CONNECT_WAIT, &|| job.is_cancelled());
        job.check()?;
        let _hold = hold.map_err(DownloadError::Unreached)?;

        intake::sweep_stale_parts(&dir);
        remove_staging(&dir)?;
        let hold = |size| StrideReservation::new(self.store.space(), &dir, size);
        let room = Arc::new(Mutex::new(hold(size.unwrap_or(0))?));
        // For what a ZIP holds, so that a lack of it shows before the download.
        let mut unpacked = None;
        let mut part = intake::create_part(&dir, intake::UPLOAD_PART)?;
        let (mut hasher, mut head, mut written) = (intake::Hasher::new(), Vec::new(), 0);
        self.reading(job, &room)?;
        let saved = Client::for_downloads(&job.login).save(
            &source.book_uuid,
            source.edition,
            part.path(),
            most,
            &mut |bytes, _| {
                let missing = HEAD.saturating_sub(head.len()).min(bytes.len());
                head.extend_from_slice(&bytes[..missing]);
                if job.is_cancelled() || room.lock_unpoisoned().cover(bytes.len() as u64).is_err() {
                    return false;
                }
                if audiobook && unpacked.is_none() && head.starts_with(ZIP) {
                    let Ok(held) = hold(size.unwrap_or(0)) else { return false };
                    unpacked = Some(held);
                }
                hasher.update(bytes);
                true
            },
            &mut |done| {
                room.lock_unpoisoned().wrote(done - written);
                written = done;
                self.arrived(job, done, size.filter(|size| *size >= done));
                !job.is_cancelled()
            },
        );
        room.lock_unpoisoned().release();
        drop(unpacked);
        job.check()?;
        let answer = saved?;
        self.finishing(job)?;
        if audiobook && head.starts_with(ZIP) {
            self.add_tracks(job, &dir, part)
        } else {
            self.add_file(job, &dir, &mut part, &answer, &head, hasher)
        }
    }

    /// The folder for downloads, made on first use. It must be one that the
    /// library scans.
    fn folder(&self) -> Result<PathBuf, DownloadError> {
        let roots = self.store.library_folders();
        let books = self.store.paths().imports.as_ref().or(roots.first());
        let dir = books.ok_or_else(|| DownloadError::Io("no books folder".into()))?.join(FOLDER);
        std::fs::create_dir_all(&dir)?;
        Ok(intake::validate_destination(&dir.to_string_lossy(), &roots, intake::list_names)?)
    }

    fn library(&self) -> Arc<crate::library::LibraryIndex> {
        self.store.running_library_worker().map(|worker| worker.current()).unwrap_or_default()
    }

    /// Adds a downloaded EPUB or single audio file.
    fn add_file(
        &self,
        job: &Job,
        dir: &Path,
        part: &mut PartFile,
        answer: &Answer,
        head: &[u8],
        hasher: intake::Hasher,
    ) -> Result<Option<String>, DownloadError> {
        let (format, extension) = if job.download.source.edition == Edition::Audiobook {
            (BookFormat::Audio, audio_extension(answer, head)?)
        } else {
            (BookFormat::Epub, "epub".to_owned())
        };
        let name = intake::sanitize_book_name(&fit_name(&job.stem(), &extension))?;
        intake::sniff(format, &name, head)?;
        let metadata = intake::read_book_metadata(part.path(), format)?;
        let library = self.library();
        let fingerprint = fingerprint::of_stream(hasher.finish(), part.path(), Some(format), &library.books)
            .map_err(|e| DownloadError::Io(format!("{e:#}")))?;
        job.check()?;
        if let Some(id) = self.adopt(job, &library.books, &fingerprint)? {
            return Ok(Some(id));
        }
        let own =
            if format == BookFormat::Audio && extension != "m4b" { Some(OwnFolder::create(dir, job)?) } else { None };
        let target = intake::finish_book_part(part, own.as_ref().map_or(dir, |own| &own.0), &name)?;
        self.add(job, intake::library_book(&target, metadata, fingerprint)?)
    }

    /// Unpacks a ZIP of tracks and adds them as one audiobook.
    fn add_tracks(&self, job: &Job, dir: &Path, part: PartFile) -> Result<Option<String>, DownloadError> {
        let staging = Staging::create(dir)?;
        let names = self.unpack(job, part.path(), &staging.0)?;
        drop(part);
        let cancelled = || job.is_cancelled();
        let mut files = Vec::with_capacity(names.tracks.len());
        for name in names.tracks {
            files.push(track_file(&staging.0, name)?);
        }
        // Read in the hidden folder, and given its place below.
        let mut book = if let [track] = &files[..] {
            let path = staging.0.join(&track.name);
            let metadata = intake::read_book_metadata(&path, BookFormat::Audio)?;
            let fingerprint = fingerprint::of_file(&path, Some(BookFormat::Audio), &self.library().books, &cancelled);
            intake::library_book(&path, metadata, self.read(job, fingerprint)?)?
        } else {
            let cover = names.cover.map(|name| track_file(&staging.0, name)).transpose()?;
            let ahead = &mut audio::ReadAhead::default();
            let book = audio_folders::linked_folder_book(&staging.0, &files, cover, false, None, ahead, &cancelled);
            let mut book = self.read(job, book)?;
            if !book.available {
                // The library would list each track as a book of its own.
                return Err(DownloadError::Unsupported("the tracks are of different books".into()));
            }
            let fingerprint = fingerprint::of_folder(&staging.0, files.iter(), &cancelled);
            book.fingerprint = self.read(job, fingerprint)?;
            book
        };
        job.check()?;
        if let Some(id) = self.adopt(job, &self.library().books, &book.fingerprint)? {
            return Ok(Some(id));
        }
        let folder = staging.place(dir, job)?;
        book.path = if book.audio.is_some() { folder.clone() } else { folder.join(&files[0].name) };
        if book.audio.as_ref().is_some_and(|audio| audio.named_by_folder) {
            book.metadata.title = collections::name(&folder);
        }
        book.legacy_id = crate::store::book_id_with_size(&book.path, book.stamp.size).unwrap_or_default();
        self.add(job, book)
    }

    /// What reading the files gave, a cancelled read as such.
    fn read<T>(&self, job: &Job, result: anyhow::Result<T>) -> Result<T, DownloadError> {
        job.check()?;
        result.map_err(|e| match e.downcast::<io::Error>() {
            Ok(e) => e.into(),
            Err(e) => invalid(format!("{e:#}")),
        })
    }

    /// Unpacks the tracks and the cover picture of the ZIP at `from` into
    /// `to`.
    fn unpack(&self, job: &Job, from: &Path, to: &Path) -> Result<Names, DownloadError> {
        let mut zip = ZipArchive::new(BufReader::new(File::open(from)?)).map_err(invalid)?;
        if zip.len() > MAX_ENTRIES {
            return Err(invalid("too many files"));
        }
        // Every name is looked at before any is used.
        let (mut tracks, mut cover, mut size) = (Vec::new(), None, 0u64);
        for i in 0..zip.len() {
            let entry = zip.by_index_raw(i).map_err(invalid)?;
            let parts = parts(&entry.name().map_err(invalid)?).map_err(invalid)?;
            let Some(file) = parts.last().filter(|_| !entry.is_dir() && !entry.is_symlink()) else { continue };
            if cover_rank(file).is_some() {
                // A disc's own picture isn't the book's.
                if parts.len() > 1 || cover.is_some() {
                    continue;
                }
                cover = Some((i, file.to_ascii_lowercase()));
            } else if let Some(extension) = track_extension(file)? {
                tracks.push((i, parts, extension));
            } else {
                continue;
            }
            size = size.saturating_add(entry.size());
        }
        if tracks.is_empty() || tracks.len() > MAX_TRACKS {
            return Err(invalid(format!("{} tracks", tracks.len())));
        }
        if size > MAX_BYTES {
            return Err(DownloadError::TooLarge);
        }
        let mut room = StrideReservation::new(self.store.space(), to, size)?;
        let names = Names { tracks: track_names(&tracks)?, cover: cover.as_ref().map(|(_, name)| name.clone()) };
        let wanted = tracks.iter().map(|(i, ..)| *i).zip(&names.tracks);
        let mut total = 0u64;
        let mut buf = vec![0; 64 * 1024];
        for (i, name) in wanted.chain(cover.iter().map(|(i, name)| (*i, name))) {
            let mut entry = zip.by_index(i).map_err(invalid)?;
            let mut out = File::options().write(true).create_new(true).open(to.join(name)).map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists { invalid("two files of one name") } else { e.into() }
            })?;
            loop {
                job.check()?;
                let n = entry.read(&mut buf).map_err(invalid)?;
                if n == 0 {
                    break;
                }
                total += n as u64;
                if total > MAX_BYTES {
                    return Err(DownloadError::TooLarge);
                }
                room.cover(n as u64)?;
                out.write_all(&buf[..n])?;
                room.wrote(n as u64);
            }
            out.sync_all()?;
        }
        Ok(names)
    }

    /// Marks the library's own copy of these bytes as this download, if it has
    /// one, and returns its id. A copy that can't be marked now is still the
    /// book: a second file would only be in the way.
    fn adopt(&self, job: &Job, books: &[Book], fingerprint: &str) -> Result<Option<String>, DownloadError> {
        let held = books.iter().find(|held| {
            // Its own files, which may be gone since the last scan.
            held.available && held.fingerprint == fingerprint && !source::is_linked(&held.path) && held.path.exists()
        });
        let Some(held) = held else { return Ok(None) };
        Ok(self.add(job, held.clone())?.or_else(|| Some(held.id.clone())))
    }

    fn add(&self, job: &Job, mut book: Book) -> Result<Option<String>, DownloadError> {
        if self.frozen() {
            log::info!("Storyteller download: the file stays for the next scan (saving is stopped)");
            return Ok(None);
        }
        book.storyteller = Some(job.download.source.clone());
        match intake::add_book(&self.store, book) {
            Ok(book) => Ok(Some(book.id)),
            Err(intake::Error::WorkerStopped) => {
                log::info!("Storyteller download: the file stays for the next scan (no library worker)");
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }
}

/// The files unpacked from an audiobook's ZIP.
#[derive(Default)]
struct Names {
    tracks: Vec<String>,
    cover: Option<String>,
}

/// The folders and file name of an audiobook's ZIP entry; none for a hidden
/// one (macOS adds a `._01.mp3` that is no audio). An error for one that would
/// leave the folder.
fn parts(entry: &str) -> Result<Vec<String>, &'static str> {
    if entry.len() > MAX_ENTRY_NAME || entry.starts_with('/') || entry.contains(['\\', '\0']) {
        return Err("a file with a bad path");
    }
    let parts: Vec<&str> = entry.split('/').filter(|part| !matches!(*part, "" | ".")).collect();
    if parts.contains(&"..") {
        return Err("a file with a bad path");
    }
    let hidden = parts.iter().any(|part| part.starts_with('.') || *part == "__MACOSX");
    Ok(if hidden { Vec::new() } else { parts.into_iter().map(str::to_owned).collect() })
}

/// The lowercase extension under which the library plays an audio file of the
/// server's; None for no audio.
fn track_extension(name: &str) -> Result<Option<String>, DownloadError> {
    let extension = split_name(name).1.unwrap_or_default().to_ascii_lowercase();
    if UNPLAYABLE.contains(&extension.as_str()) {
        return Err(DownloadError::Unsupported(format!("{extension} audio")));
    }
    Ok(match extension.as_str() {
        "mp4" => Some("m4a".into()),
        "oga" => Some("ogg".into()),
        _ => is_audio_name(name).then_some(extension),
    })
}

/// The names under which an audiobook's tracks (ZIP index, [`parts`] and
/// extension) are unpacked, folders made part of them: `Disc 1/01.mp3` is
/// `Disc 1 - 01.mp3`. When one is too long for that or two would be the same,
/// all are numbered instead, as the server has them in playing order.
fn track_names(tracks: &[(usize, Vec<String>, String)]) -> Result<Vec<String>, DownloadError> {
    // The library takes any `.m4b` for a whole book.
    let extension = |extension: &str| if extension == "m4b" && tracks.len() > 1 { "m4a" } else { extension }.to_owned();
    let named = |stem: &str, ending: &str| {
        intake::sanitize_book_name(&fit_name(stem, ending)).map_err(|_| invalid("a file with a bad name"))
    };
    let (mut names, mut seen, mut plain) = (Vec::new(), HashSet::new(), true);
    for (_, parts, ending) in tracks {
        let (stem, ending) = (clean_stem(split_name(&parts.join(" - ")).0), extension(ending));
        let name = named(&stem, &ending)?;
        plain &= fit_name(&stem, &ending).len() == stem.len() + 1 + ending.len() && seen.insert(name.to_lowercase());
        names.push(name);
    }
    if plain {
        return Ok(names);
    }
    let numbered = tracks.iter().enumerate().map(|(i, (_, parts, ending))| {
        let file = parts.last().map_or("", |file| split_name(file).0);
        named(&clean_stem(&format!("{:04} - {file}", i + 1)), &extension(ending))
    });
    numbered.collect()
}

/// The extension of a single audio file: the one the server names it with, if
/// its bytes agree, else what they call for.
fn audio_extension(answer: &Answer, head: &[u8]) -> Result<String, DownloadError> {
    let named = answer.content_disposition.as_deref().and_then(content_disposition_filename);
    if let Some(name) = named.as_deref().filter(|name| is_audio_name(name) && audio::magic(name, head)) {
        return Ok(split_name(name).1.unwrap_or_default().to_ascii_lowercase());
    }
    if let Some(extension) = audio::extension(head) {
        return Ok(extension.to_owned());
    }
    // An error for a kind of audio that can't be played.
    named.as_deref().map(track_extension).transpose()?;
    Err(invalid("not audio"))
}

fn track_file(dir: &Path, name: String) -> Result<TrackFile, DownloadError> {
    let stamp = stamp(&std::fs::metadata(dir.join(&name))?).map_err(|e| DownloadError::Io(format!("{e:#}")))?;
    Ok(TrackFile { name, stamp })
}

/// A free name in `dir` for the folder of `job`'s audiobook.
fn free_folder(dir: &Path, job: &Job) -> Result<PathBuf, DownloadError> {
    // `fit_name` cuts it as it would a file's.
    let name = fit_name(&job.stem(), "m4b");
    let name = intake::sanitize_book_name(&name)?;
    let name = split_name(&name).0;
    let plain = dir.join(name);
    let free = |path: &Path| files::target_free(path, false).map_err(|e| DownloadError::Io(format!("{e:#}")));
    if intake::is_book_folder(name) && free(&plain)? {
        return Ok(plain);
    }
    files::next_free_name(dir, OsStr::new(name), false).map_err(|e| DownloadError::Io(format!("{e:#}")))
}

/// A new folder for one audio file. It goes again if it stays empty.
struct OwnFolder(PathBuf);

impl OwnFolder {
    fn create(dir: &Path, job: &Job) -> Result<Self, DownloadError> {
        let folder = free_folder(dir, job)?;
        std::fs::create_dir(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for OwnFolder {
    fn drop(&mut self) {
        // Fails when it has its file.
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// The hidden folder an audiobook is unpacked into, deleted with what it holds
/// unless it gets its [`Self::place`].
struct Staging(PathBuf);

impl Staging {
    fn create(dir: &Path) -> Result<Self, DownloadError> {
        let path = dir.join(STAGING);
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }

    /// Makes it a visible folder of `dir`, and returns that.
    fn place(self, dir: &Path, job: &Job) -> Result<PathBuf, DownloadError> {
        let folder = free_folder(dir, job)?;
        intake::rename_noreplace(&self.0, &folder)?;
        Ok(folder)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let dir = self.0.parent().unwrap_or(Path::new(""));
        if let Err(e) = remove_staging(dir) {
            log::warn!("deleting an unpacked download: {e:?}");
        }
    }
}

/// Removes what an unpacking left in `dir`, a crashed one's too.
fn remove_staging(dir: &Path) -> Result<(), DownloadError> {
    match std::fs::remove_dir_all(dir.join(STAGING)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
