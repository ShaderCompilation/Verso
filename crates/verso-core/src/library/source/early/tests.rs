use super::super::tests::{FREE, book, descriptors_on, sources};
use super::super::{BACKGROUND_CALLS, Held, Staging};
use super::*;
use crate::disk::retrying;
use crate::library::intake::Space;
use std::sync::atomic::AtomicUsize;

fn hold(sources: &'static Sources, stop: &AtomicBool) -> io::Result<Held> {
    let space = Space::with_free(Arc::new(FREE));
    sources.hold(&book(), &Staging { dir: Path::new("/nonexistent"), space: &space, limit: 0 }, stop)
}

fn until(what: &str, done: impl Fn() -> bool) {
    let asked = Instant::now();
    while !done() {
        assert!(asked.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn original() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let real = crate::disk::real(dir.path()).unwrap().join("original");
    std::fs::write(&real, b"the book").unwrap();
    (dir, real)
}

#[test]
fn only_the_reader_takes_the_file_and_only_while_it_is_the_book_that_was_added() {
    let (_dir, real) = original();
    let (sources, fake) = sources({
        let real = real.clone();
        move || retrying(|| File::open(&real))
    });
    *fake.added.lock_unpoisoned() = Some(8);
    let go = AtomicBool::new(false);
    let asked = || fake.asked.load(Ordering::SeqCst);
    let press = |number| {
        let before = asked();
        assert!(sources.open_early(&book(), number).unwrap());
        until("the early open", || asked() == before + 1 && descriptors_on(&real) == 1);
    };

    press(1);
    // Background readers ask for their own.
    drop(sources.open(&book()).unwrap());
    assert_eq!(asked(), 2);
    let held = hold(sources, &go).unwrap();
    assert_eq!(asked(), 2, "the reader has the early one");
    // Both come too late for a file the reader took.
    sources.cancel_early(1);
    std::thread::sleep(KEPT + Duration::from_millis(100));
    let mut read = String::new();
    io::Read::read_to_string(&mut sources.open(&book()).unwrap(), &mut read).unwrap();
    assert_eq!(read, "the book");
    #[cfg(unix)]
    {
        let mut engine = File::from(sources.descriptor(&book()).unwrap());
        assert_eq!(io::Seek::stream_position(&mut engine).unwrap(), 0);
    }
    drop(held);
    assert_eq!(descriptors_on(&real), 0);

    // Written over in place, then replaced by another file.
    press(2);
    std::fs::write(&real, b"another book").unwrap();
    assert_eq!(hold(sources, &go).err().unwrap().kind(), io::ErrorKind::StaleNetworkFileHandle);
    std::fs::write(&real, b"the book").unwrap();
    press(3);
    std::fs::write(real.with_extension("new"), b"another book").unwrap();
    std::fs::rename(real.with_extension("new"), &real).unwrap();
    assert_eq!(hold(sources, &go).err().unwrap().kind(), io::ErrorKind::StaleNetworkFileHandle);
}

#[test]
fn a_press_that_ends_or_is_replaced_closes_its_file_and_no_other() {
    let (_dir, real) = original();
    let hung = Arc::new(AtomicBool::new(false));
    let (sources, fake) = sources({
        let (real, hung) = (real.clone(), hung.clone());
        move || {
            while hung.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            retrying(|| File::open(&real))
        }
    });
    let open = || descriptors_on(&real);
    let waiting = || sources.early.slot.lock_unpoisoned().is_some();
    sources.open_early(&book(), 1).unwrap();
    until("opened", || open() == 1);
    sources.open_early(&book(), 2).unwrap();
    until("both asked", || fake.asked.load(Ordering::SeqCst) == 2);
    until("the first closed", || open() == 1);
    // The first press ends late.
    sources.cancel_early(1);
    assert!(waiting());
    sources.cancel_early(2);
    until("cancelled", || open() == 0);
    // Nobody cancels: it closes by itself.
    sources.open_early(&book(), 3).unwrap();
    until("opened", || open() == 1);
    until("expired", || !waiting() && open() == 0);

    // Cancelled while opening. Its call keeps its place, so presses use up
    // the background's and then open nothing.
    hung.store(true, Ordering::SeqCst);
    let before = fake.asked.load(Ordering::SeqCst);
    for number in 4..4 + BACKGROUND_CALLS as u64 {
        assert!(sources.open_early(&book(), number).unwrap());
        sources.cancel_early(number);
    }
    assert!(!sources.open_early(&book(), 9).unwrap());
    until("asked", || fake.asked.load(Ordering::SeqCst) == before + BACKGROUND_CALLS);
    hung.store(false, Ordering::SeqCst);
    let out = || *sources.openers.read().unwrap()[0].calls.out.lock_unpoisoned();
    until("returned", || out() == 0);
    until("files that came too late are closed", || open() == 0);
}

#[test]
fn the_reader_joins_a_running_open_but_is_never_stuck_behind_it() {
    let (_dir, real) = original();
    // How many calls hang, from the first.
    let hung = Arc::new(AtomicUsize::new(1));
    let calls = Arc::new(AtomicUsize::new(0));
    let (sources, fake) = sources({
        let (real, hung, calls) = (real.clone(), hung.clone(), calls.clone());
        move || {
            let call = calls.fetch_add(1, Ordering::SeqCst);
            while call < hung.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            retrying(|| File::open(&real))
        }
    });
    let asked = || fake.asked.load(Ordering::SeqCst);
    let go = AtomicBool::new(false);
    std::thread::scope(|scope| {
        sources.open_early(&book(), 1).unwrap();
        until("asked", || asked() == 1);
        let reader = scope.spawn(|| hold(sources, &go).unwrap());
        until("joined", || sources.early.slot.lock_unpoisoned().is_none());
        // Too late for a joined call, too.
        sources.cancel_early(1);
        hung.store(0, Ordering::SeqCst);
        drop(reader.join().unwrap());
        assert_eq!(asked(), 1);
    });

    // It never answers: the reader asks for itself, and can still leave.
    hung.store(2, Ordering::SeqCst);
    sources.open_early(&book(), 2).unwrap();
    until("asked", || asked() == 2);
    drop(hold(sources, &go).unwrap());
    assert_eq!(asked(), 3);
    hung.store(usize::MAX, Ordering::SeqCst);
    sources.open_early(&book(), 3).unwrap();
    let left = AtomicBool::new(true);
    assert_eq!(hold(sources, &left).err().unwrap().kind(), io::ErrorKind::Interrupted);
    hung.store(0, Ordering::SeqCst);
    until("late files are closed", || descriptors_on(&real) == 0);
}

#[test]
fn a_failed_open_is_reported_while_the_early_one_hangs() {
    let calls = AtomicUsize::new(0);
    let done = Arc::new(AtomicBool::new(false));
    let (sources, fake) = sources({
        let done = done.clone();
        move || {
            let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
            while first && !done.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(io::ErrorKind::PermissionDenied.into())
        }
    });
    sources.open_early(&book(), 1).unwrap();
    until("asked", || fake.asked.load(Ordering::SeqCst) == 1);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || tx.send(hold(sources, &AtomicBool::new(false)).err().map(|e| e.kind())));
    let answer = rx.recv_timeout(Duration::from_secs(5));
    done.store(true, Ordering::SeqCst);
    assert_eq!(answer.unwrap(), Some(io::ErrorKind::PermissionDenied));
}
