//! A linked book's file opened before the reader asks for it, while the user
//! may still be choosing it. Only [`hold`](super::hold) may take it.
//!
//! One slot holds the latest press, named by the app's own number, so a late
//! cancel or timeout never reaches a newer press or a file the reader took.
//! The file waits in the press's channel: whoever takes the press out of the
//! slot owns it, and dropping the press closes the file, also one that comes
//! later. The slot's lock is never held across a provider call or a close.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::{Caller, Provider, Sources, is_seekable, wait};
use crate::lock::MutexExt;

/// How long after the press its file may still be taken.
const KEPT: Duration = Duration::from_secs(2);
/// How long the reader waits for the early call alone. After that it asks the
/// provider itself too, so a hung early call can't hold it up.
const ALONE: Duration = Duration::from_millis(250);

struct Press {
    number: u64,
    path: PathBuf,
    asked: Instant,
    provider: Provider,
    answers: mpsc::Receiver<io::Result<File>>,
    /// For the reader's own call, when it stops waiting for this one alone.
    answer: mpsc::Sender<io::Result<File>>,
}

pub(super) struct Early {
    slot: Mutex<Option<Press>>,
    changed: Condvar,
}

impl Early {
    pub(super) const fn new() -> Self {
        Self { slot: Mutex::new(None), changed: Condvar::new() }
    }

    fn replace(&self, press: Option<Press>) {
        let old = std::mem::replace(&mut *self.slot.lock_unpoisoned(), press);
        self.changed.notify_all();
        discard(old);
    }

    /// Takes the press out if `which` says so.
    fn take(&self, which: impl FnOnce(&Press) -> bool) -> Option<Press> {
        let taken = self.slot.lock_unpoisoned().take_if(|press| which(press));
        if taken.is_some() {
            self.changed.notify_all();
        }
        taken
    }

    /// Closes the file of press `number` once it has waited long enough.
    fn expire(&self, number: u64, asked: Instant) {
        let left = KEPT.saturating_sub(asked.elapsed());
        let waiting = |slot: &mut Option<Press>| slot.as_ref().is_some_and(|press| press.number == number);
        drop(self.changed.wait_timeout_while(self.slot.lock_unpoisoned(), left, waiting));
        drop(self.take(|press| press.number == number));
    }
}

/// Closes a press's file on a provider thread, as closing may block.
fn discard(press: Option<Press>) {
    if let Some(press) = press {
        let provider = press.provider.clone();
        let _ = provider.dispatch(Box::new(move || drop(press)));
    }
}

/// Whether the file was deleted or replaced since it was opened, as far as
/// its file system says. Android's shared storage doesn't tell of a file
/// replaced by a rename: the book then opens as it was added, and the next
/// listing finds the new file.
#[cfg(unix)]
fn removed(file: &File) -> bool {
    use std::os::unix::fs::MetadataExt;
    file.metadata().is_ok_and(|meta| meta.nlink() == 0)
}
#[cfg(windows)]
use crate::disk::deleted as removed;

impl Sources {
    /// Starts opening the book at `path` for press `number`, in place of the
    /// last press. Never waits. False without a free background place.
    pub(super) fn open_early(&'static self, path: &Path, number: u64) -> io::Result<bool> {
        self.early.replace(None);
        let provider = self.provider(path)?;
        let Some(place) = provider.calls.free_place() else { return Ok(false) };
        let (answer, answers) = mpsc::channel();
        let (opener, to, asked) = (provider.opener.clone(), answer.clone(), Instant::now());
        let book = path.to_owned();
        self.early.replace(Some(Press {
            number,
            path: book.clone(),
            asked,
            provider: provider.clone(),
            answers,
            answer,
        }));
        let sent = provider.dispatch(Box::new(move || {
            let _ = to.send(opener.open(&book));
            drop((to, place));
            self.early.expire(number, asked);
        }));
        if sent.is_err() {
            self.cancel_early(number);
        }
        sent.map(|()| true)
    }

    /// Closes press `number`'s file, unless the reader took it.
    pub(super) fn cancel_early(&self, number: u64) {
        discard(self.early.take(|press| press.number == number));
    }

    /// The reader's descriptor: the one opened early, if it is still the book
    /// that was added, or else one opened now.
    pub(super) fn open_for_reader(&self, provider: &Provider, path: &Path, stop: &AtomicBool) -> io::Result<File> {
        let reader = Caller::Reader(stop);
        if let Some(press) = self.early.take(|press| press.path == path)
            && press.asked.elapsed() < KEPT
            && Arc::ptr_eq(&press.provider.opener, &provider.opener)
            && let Some(file) = join(press, provider, path, reader)?
            && is_seekable(&file)
            && !removed(&file)
        {
            // Checked now, not when it was opened: the book may have changed,
            // or left the library, since.
            let (book, copy) = (path.to_owned(), file.try_clone()?);
            let check = move |opener: &dyn super::Opener| {
                let size = copy.metadata()?.len();
                opener.check(&book, &copy, size, false)
            };
            match provider.ask(reader, check) {
                Ok(()) => {
                    log::info!("the book's file was opened early");
                    return Ok(file);
                }
                Err(e) if reader.stopped() => return Err(e),
                // The usual way says what is wrong.
                Err(_) => {}
            }
        }
        provider.open(path, reader, true)
    }
}

/// Waits for the early call's file, and after a while for the first of it and
/// a call of the reader's own. None when the early call failed, or both did.
fn join(press: Press, provider: &Provider, path: &Path, reader: Caller) -> io::Result<Option<File>> {
    let Press { answers, answer, .. } = press;
    if let Some(early) = wait(&answers, reader, Some(ALONE))? {
        return Ok(early.ok());
    }
    let book = path.to_owned();
    let failed = Arc::new(AtomicBool::new(false));
    let own = failed.clone();
    provider
        .send(reader, answer, move |opener| opener.open(&book).inspect_err(|_| own.store(true, Ordering::SeqCst)))?;
    loop {
        match wait(&answers, reader, None)? {
            Some(Ok(file)) => return Ok(Some(file)),
            // The early call may never answer, so don't wait for it alone.
            _ if failed.load(Ordering::SeqCst) => return Ok(None),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
