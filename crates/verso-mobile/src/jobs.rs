//! A background thread for one object's slow work (files, decoding), so no
//! bridge call blocks.

use std::sync::mpsc::{self, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use verso_core::lock::MutexExt;

use crate::bridge::Bridge;
use crate::error::MobileError;

/// A single background thread taking jobs through a channel. If the thread
/// dies (for example on a panic), its guard posts `gone` so nothing waits
/// forever on a closed channel.
pub(crate) struct JobWorker<J> {
    tx: Mutex<Option<Sender<J>>>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl<J: Send + 'static> JobWorker<J> {
    pub(crate) fn spawn<E: Send + 'static>(
        name: &str,
        bridge: Arc<Bridge<E>>,
        gone: E,
        mut handle: impl FnMut(J) + Send + 'static,
    ) -> std::io::Result<Self> {
        Self::spawn_with_idle(name, bridge, gone, move |job| {
            if let Some(job) = job {
                handle(job);
            }
            false
        })
    }

    /// Like [`Self::spawn`], for a thread with work of its own: while
    /// `handle` returns true it is called with no job whenever none waits, so
    /// each such call must be short.
    pub(crate) fn spawn_with_idle<E: Send + 'static>(
        name: &str,
        bridge: Arc<Bridge<E>>,
        gone: E,
        mut handle: impl FnMut(Option<J>) -> bool + Send + 'static,
    ) -> std::io::Result<Self> {
        struct GoneGuard<E> {
            bridge: Arc<Bridge<E>>,
            gone: Option<E>,
        }
        impl<E> Drop for GoneGuard<E> {
            fn drop(&mut self) {
                if let Some(gone) = self.gone.take() {
                    self.bridge.post_always(gone);
                }
            }
        }
        let (tx, rx) = mpsc::channel();
        let join = std::thread::Builder::new().name(name.to_owned()).spawn(move || {
            let mut guard = GoneGuard { bridge, gone: Some(gone) };
            // Dropped before the guard speaks: a job sent after `gone` came
            // is refused, never left in a channel nobody reads.
            let rx = rx;
            let mut more = false;
            loop {
                let job = match if more { rx.try_recv() } else { rx.recv().map_err(|_| TryRecvError::Disconnected) } {
                    Ok(job) => Some(job),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => break,
                };
                more = handle(job);
            }
            guard.gone = None;
        })?;
        Ok(Self { tx: Mutex::new(Some(tx)), join: Mutex::new(Some(join)) })
    }

    pub(crate) fn send(&self, job: J) -> Result<(), MobileError> {
        let tx = self.tx.lock_unpoisoned();
        let Some(tx) = tx.as_ref() else {
            return Err(MobileError::WorkerGone);
        };
        tx.send(job).map_err(|_| MobileError::WorkerGone)
    }
}

impl<J> JobWorker<J> {
    /// Takes no more jobs and waits until the thread has done those it has. A
    /// dead thread has none.
    fn finish(&self) {
        drop(self.tx.lock_unpoisoned().take());
        if let Some(join) = self.join.lock_unpoisoned().take() {
            let _ = join.join();
        }
    }
}

impl<J> Drop for JobWorker<J> {
    fn drop(&mut self) {
        self.finish();
    }
}

/// Stops a thread that dies each time from being started over and over: one
/// restart is free, the next only after [`Self::REST`].
#[derive(Default)]
pub(crate) struct Restarts {
    last: Option<Instant>,
}

impl Restarts {
    const REST: Duration = Duration::from_secs(10);

    pub(crate) fn allow(&mut self) -> bool {
        self.allow_at(Instant::now())
    }

    fn allow_at(&mut self, now: Instant) -> bool {
        if self.last.is_some_and(|last| now.duration_since(last) < Self::REST) {
            return false;
        }
        self.last = Some(now);
        true
    }
}

type Start<J> = Box<dyn Fn(bool) -> Result<JobWorker<J>, MobileError> + Send + Sync>;

/// A [`JobWorker`] whose dead thread is replaced by the next job sent. Until
/// [`Self::reported`] says that the thread's death was handed over, jobs are
/// refused: whoever then fails the dead thread's requests can't fail one of
/// the new thread's.
pub(crate) struct RestartingWorker<J> {
    start: Start<J>,
    state: Mutex<Restarting<J>>,
}

struct Restarting<J> {
    worker: JobWorker<J>,
    reported: bool,
    restarts: Restarts,
}

impl<J: Send + 'static> RestartingWorker<J> {
    /// `start` makes the thread; it is told whether it replaces a dead one.
    pub(crate) fn open(
        start: impl Fn(bool) -> Result<JobWorker<J>, MobileError> + Send + Sync + 'static,
    ) -> Result<Self, MobileError> {
        let worker = start(false)?;
        let state = Mutex::new(Restarting { worker, reported: false, restarts: Restarts::default() });
        Ok(Self { start: Box::new(start), state })
    }

    pub(crate) fn send(&self, job: J) -> Result<(), MobileError> {
        let mut state = self.state.lock_unpoisoned();
        if state.reported {
            if !state.restarts.allow() {
                return Err(MobileError::WorkerGone);
            }
            // Finished before the new one starts, so two never run.
            state.worker.finish();
            state.worker = (self.start)(true)?;
            state.reported = false;
        }
        state.worker.send(job)
    }

    /// The thread died, and its event was drained.
    pub(crate) fn reported(&self) {
        self.state.lock_unpoisoned().reported = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_that_keeps_dying_rests_between_restarts() {
        let mut restarts = Restarts::default();
        let start = Instant::now();
        assert!(restarts.allow_at(start));
        assert!(!restarts.allow_at(start + Duration::from_secs(9)));
        assert!(restarts.allow_at(start + Duration::from_secs(10)));
        assert!(!restarts.allow_at(start + Duration::from_secs(19)));
    }
}
