//! Books read where they are through an app's document provider, which gives
//! descriptors instead of paths (Android's chosen folders).
//!
//! A linked book has a display path below [`ROOT`] (`/verso-linked/<store>/
//! <slot>/Novels/Dune.epub`). It names the book for formats, titles and
//! filename sync keys, and no file is ever there. The slot tells versions and
//! equal names apart and ends in the chosen folder's key; [`folder`] gives the
//! place people browse, without it. The app's [`Opener`] turns the path into
//! a descriptor. Everything that reads a book goes through [`open`],
//! [`descriptor`] and [`stamp`]; an ordinary path costs one prefix check.
//!
//! An open book is [`hold`]: its one descriptor serves every reader until it
//! closes, so laying it out again asks the provider nothing and losing access
//! doesn't break the page. Its readers read by position, since duplicated
//! descriptors share one offset. A provider that only streams is copied once
//! to a file with no name ([`Staging`]), which the system frees on close or
//! when the process dies.
//!
//! What the provider gives is checked against what was added
//! ([`Opener::check`]), so a place or highlight never lands in other bytes.
//! Its calls can hang and can't be interrupted, only left behind: [`Calls`]
//! limits how many do, and keeps some for the reader. A book likely to be read
//! next can be opened a moment early ([`open_early`]).

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock, mpsc};
use std::time::{Duration, Instant, SystemTime};

use super::Stamp;
use super::intake::{self, Space, StrideReservation};
use crate::lock::MutexExt;

mod early;
use early::Early;

/// Where linked books' display paths start.
pub const ROOT: &str = "/verso-linked";
/// How often a wait on a slow provider looks at its stop flag.
const PATIENCE: Duration = Duration::from_millis(50);
/// How long background work waits for an answer, and a new staged copy for
/// the last one to go. A reader waits for its answer until it is closed.
const ANSWER: Duration = Duration::from_secs(30);
/// How long anyone waits while hung calls hold every place.
const PLACE: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(5) };
/// Calls a provider may have outstanding, hung ones included.
const CALLS: usize = 4;
/// Of those, how many background work may hold: the rest are the reader's.
const BACKGROUND_CALLS: usize = 2;

/// The app's provider.
pub trait Opener: Send + Sync {
    /// A new read-only descriptor with an offset of its own. May block; it
    /// runs on a thread that can be left behind.
    fn open(&self, path: &Path) -> io::Result<File>;
    /// Fails with [`stale`] when `file`, `size` bytes long, isn't the book
    /// that was added at `path`. `file` is what `open` gave, or with `staged`
    /// our copy of a stream, whose own date means nothing. A staged stream may
    /// have no listed size. May block, as `open`; leaves the offset alone.
    fn check(&self, path: &Path, file: &File, size: u64, staged: bool) -> io::Result<()>;
    /// Remember a change detected on a held descriptor, without provider I/O.
    fn changed(&self, _path: &Path) {}
    /// The stamp the book was added with, without asking the provider.
    fn stamp(&self, path: &Path) -> io::Result<Stamp>;
}

/// Where and how much a streaming provider's book may be copied.
pub struct Staging<'a> {
    pub dir: &'a Path,
    pub space: &'a Space,
    pub limit: u64,
}

/// The book changed since it was added. It must be added again before it is
/// read, or its saved state would be applied to other content.
pub fn stale(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::StaleNetworkFileHandle, why)
}

/// Whether `error` comes from [`stale`].
pub fn is_stale(error: &anyhow::Error) -> bool {
    has_kind(error, io::ErrorKind::StaleNetworkFileHandle)
}

/// Whether the provider didn't answer in time: the book may be fine.
pub fn timed_out(error: &anyhow::Error) -> bool {
    has_kind(error, io::ErrorKind::TimedOut)
}

fn has_kind(error: &anyhow::Error, kind: io::ErrorKind) -> bool {
    error.chain().filter_map(|e| e.downcast_ref::<io::Error>()).any(|e| e.kind() == kind)
}

/// The slot part of a display path: `number` is never used twice, `tree` (no
/// `/`) is the key of the chosen folder the book is shown in.
pub fn slot(number: u64, tree: &str) -> String {
    format!("{number}-{tree}")
}

/// Where a linked book is browsed: the chosen folder's place and the book's
/// folder in it, without the slot. They name no real folders either, and only
/// the app knows the chosen folder's label.
pub fn folder(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut parts = path.parent()?.strip_prefix(ROOT).ok()?.components();
    let mut root = Path::new(ROOT).join(parts.next()?);
    if let Some((_, tree)) = parts.next()?.as_os_str().to_str()?.split_once('-') {
        root.push(tree);
    }
    let folder = root.join(parts.as_path());
    Some((root, folder))
}

/// A chosen folder's display root and the folder path for a linked
/// directory display path (`/verso-linked/<store>/<tree>/Folder`, without a
/// slot). None for paths outside the linked space or with non-normal parts.
pub fn linked_folder(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let relative = path.strip_prefix(ROOT).ok()?;
    let mut parts = relative.components();
    let store = parts.next()?;
    let tree = parts.next()?;
    let normal = |c: &std::path::Component<'_>| matches!(c, std::path::Component::Normal(_));
    if !normal(&store) || !normal(&tree) || !parts.all(|c| normal(&c)) {
        return None;
    }
    let root = Path::new(ROOT).join(store.as_os_str()).join(tree.as_os_str());
    Some((root, path.to_owned()))
}

struct HeldFile {
    id: u64,
    path: PathBuf,
    file: Arc<File>,
    seen: Option<(u64, SystemTime)>,
    opener: Arc<dyn Opener>,
}

/// Who waits for the provider.
#[derive(Clone, Copy)]
enum Caller<'a> {
    /// A book being opened, until this is set.
    Reader(&'a AtomicBool),
    Background(&'a dyn Fn() -> bool),
}

/// The provider calls that haven't returned.
#[derive(Default)]
struct Calls {
    out: Mutex<usize>,
    returned: Condvar,
}

/// One outstanding call's place, given back when the call returns.
struct Place(Arc<Calls>);

impl Calls {
    fn place(self: &Arc<Self>, caller: Caller) -> io::Result<Place> {
        let limit = if matches!(caller, Caller::Background(_)) { BACKGROUND_CALLS } else { CALLS };
        let asked = Instant::now();
        let mut out = self.out.lock_unpoisoned();
        while *out >= limit {
            if caller.stopped() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if asked.elapsed() >= PLACE {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the provider isn't answering earlier calls"));
            }
            out = self.returned.wait_timeout(out, PATIENCE).unwrap_or_else(|e| e.into_inner()).0;
        }
        *out += 1;
        Ok(Place(self.clone()))
    }

    /// A background place, if one is free now.
    fn free_place(self: &Arc<Self>) -> Option<Place> {
        let mut out = self.out.lock_unpoisoned();
        if *out >= BACKGROUND_CALLS {
            return None;
        }
        *out += 1;
        Some(Place(self.clone()))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        *self.0.out.lock_unpoisoned() -= 1;
        self.0.returned.notify_all();
    }
}

impl Caller<'_> {
    fn stopped(self) -> bool {
        match self {
            Self::Reader(stop) => stop.load(Ordering::Relaxed),
            Self::Background(stopped) => stopped(),
        }
    }
}

/// The next answer, or None after `limit`.
fn wait<T>(rx: &mpsc::Receiver<T>, caller: Caller, limit: Option<Duration>) -> io::Result<Option<T>> {
    let asked = Instant::now();
    loop {
        if caller.stopped() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let left = limit.map_or(PATIENCE, |limit| limit.saturating_sub(asked.elapsed()));
        if left.is_zero() {
            return Ok(None);
        }
        match rx.recv_timeout(left.min(PATIENCE)) {
            Ok(answer) => return Ok(Some(answer)),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(io::Error::other("the provider failed")),
        }
    }
}

type ProviderJob = Box<dyn FnOnce() + Send>;

#[derive(Clone)]
struct Provider {
    prefix: PathBuf,
    opener: Arc<dyn Opener>,
    calls: Arc<Calls>,
    idle: Arc<Mutex<Vec<mpsc::Sender<ProviderJob>>>>,
}

impl Provider {
    fn new(prefix: PathBuf, opener: Arc<dyn Opener>) -> Self {
        Self { prefix, opener, calls: Arc::default(), idle: Arc::default() }
    }

    fn dispatch(&self, mut job: ProviderJob) -> io::Result<()> {
        loop {
            let worker = self.idle.lock_unpoisoned().pop();
            let Some(tx) = worker else { break };
            match tx.send(job) {
                Ok(()) => return Ok(()),
                Err(mpsc::SendError(unsent)) => job = unsent,
            }
        }
        let idle = Arc::downgrade(&self.idle);
        std::thread::Builder::new().name("verso-source".into()).spawn(move || {
            job();
            loop {
                let (tx, rx) = mpsc::channel::<ProviderJob>();
                {
                    let Some(idle) = idle.upgrade() else { return };
                    let mut pool = idle.lock_unpoisoned();
                    if pool.len() >= CALLS {
                        return;
                    }
                    pool.push(tx);
                }
                let Ok(next) = rx.recv() else { return };
                next();
            }
        })?;
        Ok(())
    }

    /// Runs `call` on a pooled worker thread (spawned only when none is idle,
    /// so hung calls stay isolated behind their slot). What a call left behind
    /// returns too late is dropped with its reply, which closes a descriptor.
    fn ask<T: Send + 'static>(
        &self,
        caller: Caller,
        call: impl FnOnce(&dyn Opener) -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        let (tx, rx) = mpsc::channel();
        self.send(caller, tx, call)?;
        let limit = matches!(caller, Caller::Background(_)).then_some(ANSWER);
        wait(&rx, caller, limit)?
            .unwrap_or_else(|| Err(io::Error::new(io::ErrorKind::TimedOut, "the provider didn't answer")))
    }

    /// Starts `call` once it has a place; its answer goes to `tx`.
    fn send<T: Send + 'static>(
        &self,
        caller: Caller,
        tx: mpsc::Sender<io::Result<T>>,
        call: impl FnOnce(&dyn Opener) -> io::Result<T> + Send + 'static,
    ) -> io::Result<()> {
        let place = self.calls.place(caller)?;
        if caller.stopped() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let opener = self.opener.clone();
        self.dispatch(Box::new(move || {
            let _place = place;
            let _ = tx.send(call(&*opener));
        }))
    }

    /// The book's descriptor, checked unless it is a stream, whose length
    /// isn't known yet.
    fn open(&self, path: &Path, caller: Caller, verify: bool) -> io::Result<File> {
        let path = path.to_owned();
        self.ask(caller, move |opener| {
            let file = opener.open(&path)?;
            if verify && is_seekable(&file) {
                opener.check(&path, &file, file.metadata()?.len(), false)?;
            }
            Ok(file)
        })
    }
}

struct Sources {
    openers: RwLock<Vec<Provider>>,
    held: Mutex<Vec<HeldFile>>,
    early: Early,
    next: AtomicU64,
}

static SOURCES: Sources = Sources {
    openers: RwLock::new(Vec::new()),
    held: Mutex::new(Vec::new()),
    early: Early::new(),
    next: AtomicU64::new(0),
};

/// Each store registers its own display prefix. A live reader keeps the
/// registration alive through its library, including during app teardown.
pub struct Registration(PathBuf);

/// Shares the registered provider's background slots and timeout with
/// document operations. A late answer is dropped on the provider thread.
pub fn background<T: Send + 'static>(
    prefix: &Path,
    stopped: &dyn Fn() -> bool,
    call: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    SOURCES.provider(prefix)?.ask(Caller::Background(stopped), move |_| Ok(call()))
}

pub fn register(prefix: PathBuf, opener: Arc<dyn Opener>) -> io::Result<Registration> {
    let mut openers = SOURCES.openers.write().unwrap_or_else(|e| e.into_inner());
    if !is_linked(&prefix) || openers.iter().any(|p| prefix.starts_with(&p.prefix) || p.prefix.starts_with(&prefix)) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    openers.push(Provider::new(prefix.clone(), opener));
    Ok(Registration(prefix))
}

impl Drop for Registration {
    fn drop(&mut self) {
        SOURCES.openers.write().unwrap_or_else(|e| e.into_inner()).retain(|p| p.prefix != self.0);
    }
}

pub fn is_linked(path: &Path) -> bool {
    path.starts_with(ROOT)
}

/// A book open for reading: a file with its own offset, or a held one read by
/// position.
pub enum Reader {
    File(File),
    Held { file: Arc<File>, at: u64 },
}

impl Reader {
    pub fn size(&self) -> io::Result<u64> {
        match self {
            Self::File(file) => Ok(file.metadata()?.len()),
            Self::Held { file, .. } => Ok(file.metadata()?.len()),
        }
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::File(file) => file.read(buf),
            Self::Held { file, at } => {
                let n = file.read_at(buf, *at)?;
                *at += n as u64;
                Ok(n)
            }
        }
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        match self {
            Self::File(file) => file.seek(to),
            Self::Held { file, at } => {
                let next = match to {
                    SeekFrom::Start(n) => Some(n),
                    SeekFrom::Current(n) => at.checked_add_signed(n),
                    SeekFrom::End(n) => file.metadata()?.len().checked_add_signed(n),
                };
                *at = next.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
                Ok(*at)
            }
        }
    }
}

/// Keeps a linked book's descriptor open; the readers it gave out may outlive it.
pub struct Held {
    sources: &'static Sources,
    id: u64,
    /// A stream's content can only be verified while the copy is held.
    pub staged: bool,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.sources.held.lock_unpoisoned().retain(|held| held.id != self.id);
    }
}

/// Opens the book at `path`.
pub fn open(path: &Path) -> io::Result<Reader> {
    if is_linked(path) { SOURCES.open(path) } else { File::open(path).map(Reader::File) }
}

/// Opens the book at `path` without calling [`Opener::check`]. For background
/// metadata reading of a newly listed book whose route size the caller checks
/// from the returned descriptor; the reader always calls [`open`] or [`hold`].
pub fn open_unchecked(path: &Path) -> io::Result<Reader> {
    if is_linked(path) { SOURCES.open_with(path, false) } else { File::open(path).map(Reader::File) }
}

/// A descriptor an engine may own, read by position only. None for an
/// ordinary path, which engines open themselves.
pub fn descriptor(path: &Path) -> io::Result<Option<OwnedFd>> {
    if is_linked(path) { SOURCES.descriptor(path).map(Some) } else { Ok(None) }
}

/// The book's size and modified time.
pub fn stamp(path: &Path) -> io::Result<Stamp> {
    if is_linked(path) {
        return SOURCES.provider(path)?.opener.stamp(path);
    }
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    super::worker::stamp(&meta).map_err(io::Error::other)
}

/// Opens the linked book at `path` for as long as the result lives. Ends
/// early with `Interrupted` once `stop` is set, however slow the provider is.
pub fn hold(path: &Path, staging: &Staging, stop: &AtomicBool) -> io::Result<Held> {
    SOURCES.hold(path, staging, stop)
}

/// Starts opening the linked book at `path`, which may be read next, for
/// [`hold`] to take. Never waits: false when background calls hold their
/// places. It replaces the last one, and closes by itself after two seconds.
/// The app numbers its presses and never uses a number twice.
pub fn open_early(path: &Path, press: u64) -> io::Result<bool> {
    SOURCES.open_early(path, press)
}

/// The book of `press` won't be read: closes its file, unless [`hold`] took it.
pub fn cancel_early(press: u64) {
    SOURCES.cancel_early(press);
}

impl Sources {
    fn provider(&self, path: &Path) -> io::Result<Provider> {
        self.openers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|p| path.starts_with(&p.prefix))
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "no document provider"))
    }

    /// The open book's file, unless it was written over since it was opened:
    /// laying that out would put the saved place in other content.
    fn held(&self, path: &Path) -> io::Result<Option<Arc<File>>> {
        let held = self.held.lock_unpoisoned();
        let Some(held) = held.iter().find(|held| held.path == path) else { return Ok(None) };
        // A file that can't say (its storage went) fails in the reading.
        match (held.seen, seen(&held.file)) {
            (Some(then), Some(now)) if then != now => {
                held.opener.changed(path);
                Err(stale("the open book was written over"))
            }
            _ => Ok(Some(held.file.clone())),
        }
    }

    fn open(&self, path: &Path) -> io::Result<Reader> {
        self.open_with(path, true)
    }

    fn open_with(&self, path: &Path, verify: bool) -> io::Result<Reader> {
        if let Some(file) = self.held(path)? {
            return Ok(Reader::Held { file, at: 0 });
        }
        seekable(self.provider(path)?.open(path, Caller::Background(&|| false), verify)?).map(Reader::File)
    }

    fn descriptor(&self, path: &Path) -> io::Result<OwnedFd> {
        match self.held(path)? {
            Some(file) => Ok(file.try_clone()?.into()),
            None => Ok(seekable(self.provider(path)?.open(path, Caller::Background(&|| false), true)?)?.into()),
        }
    }

    fn hold(&'static self, path: &Path, staging: &Staging, stop: &AtomicBool) -> io::Result<Held> {
        let provider = self.provider(path)?;
        let mut file = self.open_for_reader(&provider, path, stop)?;
        let staged = !is_seekable(&file);
        if staged {
            file = stage(file, staging, stop)?;
            let (path, size, copy) = (path.to_owned(), file.metadata()?.len(), file.try_clone()?);
            provider.ask(Caller::Reader(stop), move |opener| opener.check(&path, &copy, size, true))?;
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let seen = seen(&file);
        self.held.lock_unpoisoned().push(HeldFile {
            id,
            path: path.to_owned(),
            file: Arc::new(file),
            seen,
            opener: provider.opener,
        });
        Ok(Held { sources: self, id, staged })
    }
}

/// What changes when a file is written over.
fn seen(file: &File) -> Option<(u64, SystemTime)> {
    let meta = file.metadata().ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

fn is_seekable(file: &File) -> bool {
    file.metadata().is_ok_and(|meta| meta.is_file()) && (&*file).stream_position().is_ok()
}

fn seekable(file: File) -> io::Result<File> {
    if is_seekable(&file) { Ok(file) } else { Err(io::ErrorKind::NotSeekable.into()) }
}

/// Whether a staged copy is still open here. The engine may hold the last
/// book's for a moment after it closed, on a descriptor only the system knows.
fn staged(dir: &Path) -> bool {
    let (Ok(dir), Ok(open)) = (dir.canonicalize(), std::fs::read_dir("/proc/self/fd")) else { return false };
    open.flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| to != dir && to.starts_with(&dir)))
}

/// Copies a stream into `staging`, one book at a time.
fn stage(mut from: File, staging: &Staging, stop: &AtomicBool) -> io::Result<File> {
    let full = |error| match error {
        intake::Error::SpaceFull => io::ErrorKind::StorageFull.into(),
        error => io::Error::other(error.to_string()),
    };
    std::fs::create_dir_all(staging.dir)?;
    let asked = Instant::now();
    while staged(staging.dir) {
        if stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if asked.elapsed() >= ANSWER {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "the last staged copy is still open"));
        }
        std::thread::sleep(PATIENCE);
    }
    // Only a process that died between the next two steps leaves a name.
    for left in std::fs::read_dir(staging.dir)?.flatten() {
        std::fs::remove_file(left.path())?;
    }
    let mut room = StrideReservation::new(staging.space, staging.dir, 0).map_err(full)?;
    let name = staging.dir.join(format!("{}-{}", std::process::id(), SOURCES.next.fetch_add(1, Ordering::Relaxed)));
    let mut to = File::options().read(true).write(true).create_new(true).open(&name)?;
    std::fs::remove_file(&name)?;
    let mut buf = vec![0; 64 * 1024];
    let mut total = 0u64;
    loop {
        // Waits here rather than in read, so `stop` ends a stalled stream.
        while !readable(&from)? {
            if stop.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
        }
        if stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(to);
        }
        total += n as u64;
        if total > staging.limit {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        room.cover(n as u64).map_err(full)?;
        to.write_all(&buf[..n])?;
        room.wrote(n as u64);
    }
}

fn readable(file: &File) -> io::Result<bool> {
    let mut poll = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    // SAFETY: one valid pollfd for a descriptor that stays open.
    match unsafe { libc::poll(&mut poll, 1, PATIENCE.as_millis() as libc::c_int) } {
        n if n >= 0 => Ok(n > 0),
        _ => match io::Error::last_os_error() {
            e if e.kind() == io::ErrorKind::Interrupted => Ok(false),
            e => Err(e),
        },
    }
}

#[cfg(test)]
mod tests;
