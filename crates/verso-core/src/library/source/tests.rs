use super::*;
use std::collections::HashMap;
use std::io::PipeWriter;
use std::sync::atomic::AtomicUsize;
use std::time::Instant;

pub(super) const FREE: fn(&Path) -> io::Result<u64> = |_| Ok(u64::MAX / 2);

/// A provider over a function, counting how often it is asked.
pub(super) struct Fake<F> {
    give: F,
    pub(super) asked: AtomicUsize,
    /// How long the book was when it was added, if that is checked.
    pub(super) added: Mutex<Option<u64>>,
}

impl<F: Fn() -> io::Result<File> + Send + Sync> Opener for Fake<F> {
    fn open(&self, _: &Path) -> io::Result<File> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        (self.give)()
    }
    fn check(&self, _: &Path, _: &File, size: u64, _: bool) -> io::Result<()> {
        if self.added.lock_unpoisoned().is_some_and(|added| added != size) { Err(stale("changed")) } else { Ok(()) }
    }
    fn stamp(&self, _: &Path) -> io::Result<Stamp> {
        Ok(Stamp::default())
    }
}

/// Sources of their own, so tests don't share the process's provider.
pub(super) fn sources<F: Fn() -> io::Result<File> + Send + Sync + 'static>(
    give: F,
) -> (&'static Sources, Arc<Fake<F>>) {
    let fake = Arc::new(Fake { give, asked: AtomicUsize::new(0), added: Mutex::default() });
    let sources = Sources {
        openers: RwLock::new(vec![Provider::new(ROOT.into(), fake.clone())]),
        held: Mutex::default(),
        early: Early::new(),
        next: AtomicU64::new(0),
    };
    (Box::leak(Box::new(sources)), fake)
}

pub(super) fn book() -> PathBuf {
    Path::new(ROOT).join("0/Novels/Book.epub")
}

/// How many of this process's descriptors are open on `file`. On Windows only
/// whether any is, found by opening it for itself alone for a moment: open the
/// file with [`disk::retrying`] if that can happen meanwhile.
pub(super) fn descriptors_on(file: &Path) -> usize {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let open = std::fs::read_dir("/proc/self/fd").unwrap().flatten();
        open.filter(|entry| std::fs::read_link(entry.path()).is_ok_and(|to| to == file)).count()
    }
    // /dev/fd entries aren't links there: ask each descriptor for its path.
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let open = std::fs::read_dir("/dev/fd").unwrap().flatten();
        let numbers = open.filter_map(|entry| entry.file_name().to_str()?.parse::<libc::c_int>().ok());
        numbers
            .filter(|&fd| {
                let mut path = [0u8; libc::PATH_MAX as usize];
                // SAFETY: F_GETPATH writes at most PATH_MAX bytes, NUL included.
                let got = unsafe { libc::fcntl(fd, libc::F_GETPATH, path.as_mut_ptr()) } == 0;
                let end = path.iter().position(|&b| b == 0).unwrap_or(0);
                got && std::ffi::OsStr::from_bytes(&path[..end]) == file.as_os_str()
            })
            .count()
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let alone = || File::options().read(true).share_mode(0).open(file);
        // A virus scanner has it open only for a moment.
        usize::from(crate::disk::retrying(alone).is_err())
    }
}

#[test]
fn an_open_book_keeps_one_descriptor_and_lets_it_go() {
    let dir = tempfile::tempdir().unwrap();
    let real = crate::disk::real(dir.path()).unwrap().join("original");
    let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&real, &bytes).unwrap();
    let denied = Arc::new(AtomicBool::new(false));
    let (sources, fake) = sources({
        let (real, denied) = (real.clone(), denied.clone());
        move || {
            if denied.load(Ordering::SeqCst) { Err(io::ErrorKind::PermissionDenied.into()) } else { File::open(&real) }
        }
    });
    let space = Space::with_free(Arc::new(FREE));
    let staging = Staging { dir: &dir.path().join("staging"), space: &space, limit: u64::MAX };
    let stop = AtomicBool::new(false);

    let held = sources.hold(&book(), &staging, &stop).unwrap();
    // Access lost while reading: the open book goes on, asking nothing.
    denied.store(true, Ordering::SeqCst);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let mut read = Vec::new();
                sources.open(&book()).unwrap().read_to_end(&mut read).unwrap();
                assert!(read == bytes, "readers don't move each other");
            });
        }
    });
    let mut reader = sources.open(&book()).unwrap();
    assert_eq!(reader.seek(SeekFrom::End(-1)).unwrap(), bytes.len() as u64 - 1);
    assert!(reader.seek(SeekFrom::Current(-400_000)).is_err());
    // Windows has none to give.
    let engine = sources.descriptor(&book()).ok();
    assert_eq!(fake.asked.load(Ordering::SeqCst), 1);
    assert!(!staging.dir.exists(), "a seekable book isn't copied");

    drop((held, reader));
    assert_eq!(descriptors_on(&real), usize::from(cfg!(unix)), "the engine's own");
    let _ = engine.map(drop);
    assert_eq!(descriptors_on(&real), 0);
    // Opening it again asks again, and says access is gone.
    assert_eq!(sources.open(&book()).err().unwrap().kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(sources.hold(&book(), &staging, &stop).err().unwrap().kind(), io::ErrorKind::PermissionDenied);

    // Written over while it is open: a relayout must not read the new bytes.
    denied.store(false, Ordering::SeqCst);
    let held = sources.hold(&book(), &staging, &stop).unwrap();
    std::fs::write(&real, b"another book").unwrap();
    assert_eq!(sources.open(&book()).err().unwrap().kind(), io::ErrorKind::StaleNetworkFileHandle);
    drop(held);
    // Changed before it is opened: neither the reader nor discovery gets it.
    *fake.added.lock_unpoisoned() = Some(bytes.len() as u64);
    assert!(is_stale(&sources.open(&book()).err().unwrap().into()));
    assert!(is_stale(&sources.hold(&book(), &staging, &stop).err().unwrap().into()));
    assert_eq!(descriptors_on(&real), 0);
}

#[test]
fn a_provider_that_hangs_can_be_left_and_leaves_room_for_the_reader() {
    let dir = tempfile::tempdir().unwrap();
    let real = crate::disk::real(dir.path()).unwrap().join("late");
    std::fs::write(&real, b"late").unwrap();
    let hung = Arc::new(AtomicBool::new(true));
    let (sources, fake) = sources({
        let (real, hung) = (real.clone(), hung.clone());
        move || {
            while hung.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            File::open(&real)
        }
    });
    let outstanding = || *sources.openers.read().unwrap()[0].calls.out.lock_unpoisoned();
    let settle = |count: usize| {
        let asked = Instant::now();
        while outstanding() != count {
            assert!(asked.elapsed() < Duration::from_secs(10), "{} calls, not {count}", outstanding());
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let space = Space::with_free(Arc::new(FREE));
    let staging = Staging { dir: Path::new("/nonexistent"), space: &space, limit: 0 };
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        // Background work fills its share of the calls, and no more.
        for _ in 0..BACKGROUND_CALLS {
            scope.spawn(|| sources.open(&book()).unwrap());
        }
        settle(BACKGROUND_CALLS);
        assert_eq!(sources.open(&book()).err().unwrap().kind(), io::ErrorKind::TimedOut);
        // Each book opened and left meanwhile keeps its call until it returns.
        for left in BACKGROUND_CALLS..CALLS {
            let hold = scope.spawn(|| sources.hold(&book(), &staging, &stop).err().map(|e| e.kind()));
            settle(left + 1);
            let asked = Instant::now();
            stop.store(true, Ordering::Relaxed);
            assert_eq!(hold.join().unwrap(), Some(io::ErrorKind::Interrupted));
            assert!(asked.elapsed() < Duration::from_secs(2));
            stop.store(false, Ordering::Relaxed);
        }
        assert_eq!(sources.hold(&book(), &staging, &stop).err().unwrap().kind(), io::ErrorKind::TimedOut);
        assert_eq!(fake.asked.load(Ordering::SeqCst), CALLS);
        hung.store(false, Ordering::SeqCst);
    });
    settle(0);
    assert_eq!(descriptors_on(&real), 0, "descriptors that came too late are closed");
    assert!(sources.hold(&book(), &staging, &stop).is_ok());
}

#[test]
fn a_streamed_book_is_staged_within_its_limits() {
    let sent: Vec<u8> = (0..200_000u32).map(|i| (i % 253) as u8).collect();
    // A stream that ends, and one that stalls with its writer open.
    let stalled: Arc<Mutex<HashMap<usize, PipeWriter>>> = Arc::default();
    let stall = Arc::new(AtomicBool::new(false));
    let (sources, fake) = sources({
        let (sent, stalled, stall) = (sent.clone(), stalled.clone(), stall.clone());
        move || {
            let (from, mut to) = io::pipe()?;
            let sent = sent.clone();
            if stall.load(Ordering::SeqCst) {
                stalled.lock_unpoisoned().insert(0, to);
            } else {
                std::thread::spawn(move || to.write_all(&sent));
            }
            #[cfg(unix)]
            let from = std::os::fd::OwnedFd::from(from);
            #[cfg(windows)]
            let from = std::os::windows::io::OwnedHandle::from(from);
            Ok(File::from(from))
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let staging_dir = dir.path().join("staging");
    let hold = |free: u64, limit: u64, stop: &AtomicBool| {
        // As statvfs, which needs the folder to be there.
        let space = Space::with_free(Arc::new(move |dir: &Path| dir.metadata().map(|_| free)));
        sources.hold(&book(), &Staging { dir: &staging_dir, space: &space, limit }, stop)
    };
    let go = AtomicBool::new(false);
    // Discovery never copies: only an open book does.
    assert_eq!(sources.open(&book()).err().unwrap().kind(), io::ErrorKind::NotSeekable);
    {
        let held = hold(u64::MAX / 2, sent.len() as u64, &go).unwrap();
        let mut read = Vec::new();
        sources.open(&book()).unwrap().read_to_end(&mut read).unwrap();
        assert!(read == sent);
        // Nothing to clean up after a crash: the copy has no name, or on
        // Windows goes when the process does.
        assert_eq!(std::fs::read_dir(&staging_dir).unwrap().count(), usize::from(cfg!(windows)));
        // One copy at a time: the next waits for the engine to let go of it.
        let engine = sources.open(&book()).unwrap();
        drop(held);
        let left = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let next = scope.spawn(|| hold(u64::MAX / 2, u64::MAX, &left).err().map(|e| e.kind()));
            std::thread::sleep(PATIENCE * 2);
            left.store(true, Ordering::Relaxed);
            assert_eq!(next.join().unwrap(), Some(io::ErrorKind::Interrupted));
        });
        let mut last = [0; 3];
        let mut engine = engine;
        engine.seek(SeekFrom::End(-3)).unwrap();
        engine.read_exact(&mut last).unwrap();
        assert_eq!(last, sent[sent.len() - 3..], "nor did it touch the open one");
        drop(engine);
    }
    // Died while naming its copy: the next one removes it.
    std::fs::write(staging_dir.join("1-1"), b"left").unwrap();
    *fake.added.lock_unpoisoned() = Some(1);
    assert!(is_stale(&hold(u64::MAX / 2, u64::MAX, &go).err().unwrap().into()), "its length is checked too");
    assert_eq!(std::fs::read_dir(&staging_dir).unwrap().count(), 0);
    *fake.added.lock_unpoisoned() = None;
    assert_eq!(hold(u64::MAX / 2, 100_000, &go).err().unwrap().kind(), io::ErrorKind::FileTooLarge);
    assert_eq!(hold(0, u64::MAX, &go).err().unwrap().kind(), io::ErrorKind::StorageFull);
    stall.store(true, Ordering::SeqCst);
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let held = scope.spawn(|| hold(u64::MAX / 2, u64::MAX, &stop).err().map(|e| e.kind()));
        std::thread::sleep(PATIENCE * 2);
        stop.store(true, Ordering::Relaxed);
        assert_eq!(held.join().unwrap(), Some(io::ErrorKind::Interrupted));
    });
    assert_eq!(std::fs::read_dir(&staging_dir).unwrap().count(), 0);
}

// Windows' engines take no descriptors.
#[cfg(unix)]
#[test]
fn every_format_reads_the_same_through_a_descriptor() {
    struct Fixtures(PathBuf);
    impl Opener for Fixtures {
        fn open(&self, path: &Path) -> io::Result<File> {
            File::open(self.0.join(path.file_name().unwrap()))
        }
        fn check(&self, path: &Path, _: &File, size: u64, _: bool) -> io::Result<()> {
            assert_eq!(size, self.stamp(path)?.size);
            Ok(())
        }
        fn stamp(&self, path: &Path) -> io::Result<Stamp> {
            super::stamp(&self.0.join(path.file_name().unwrap()))
        }
    }
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures");
    // The providers are the process's: each test registers a prefix of its own.
    let prefix = Path::new(ROOT).join("every-format-test");
    let _registered = register(prefix.clone(), Arc::new(Fixtures(fixtures.clone()))).unwrap();
    for name in
        ["images.epub", "text.pdf", "comic.cbz", "comic.cbt", "tale.fb2", "tale.fbz", "russian.txt", "prose.markdown"]
    {
        let (real, linked) = (fixtures.join(name), prefix.join(name));
        let both = |read: fn(&Path) -> String| assert_eq!(read(&linked), read(&real), "{name}");
        both(|path| format!("{:?}", crate::library::read_metadata(path).unwrap()));
        both(|path| format!("{:?}", crate::library::read_synopsis(path).unwrap()));
        both(|path| crate::library::language::sample(path).unwrap());
        both(|path| crate::library::worker::fingerprint_for_test(path).unwrap());
        both(|path| crate::sync::kosync::partial_md5(path).unwrap().0);
        both(|path| {
            let mut state = crate::sync::state::State::default();
            let matching = crate::sync::config::Matching::Filename;
            state
                .key("book", path, &stamp(path).unwrap(), matching, || crate::sync::kosync::filename_md5(path))
                .unwrap();
            state.known_key("book", matching).unwrap().0
        });
        both(|path| format!("{:?}", stamp(path).unwrap()));
    }
    for name in ["text.pdf", "comic.cbz"] {
        let draw = |path: &Path| crate::document::pdf::cover(path, 120, 180, false).unwrap();
        assert!(draw(&prefix.join(name)) == draw(&fixtures.join(name)), "{name}");
    }
}
