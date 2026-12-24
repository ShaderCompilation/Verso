//! The open book's language: a reliable detection from its text, else its own
//! tag. Detection runs at most once per open on its own thread (`start`,
//! `receive`); the app saves the result through the position writer and lays
//! the book out again when `shaping` or its direction changed.
use crate::device::Waker;
use crate::document::typography::{TextShaping, effective_shaping};
use crate::library::language::{self, DetectedLanguage};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;

#[derive(Default)]
pub struct BookLanguage {
    /// The EPUB language tag from the library metadata.
    pub tag: String,
    /// The library's title, which decides the script of an untagged book
    /// as on opening and in pre-layout (the engine's title can differ).
    pub title: String,
    /// The language detected from the book's text, saved or just detected.
    pub detected: Option<DetectedLanguage>,
    /// When to detect the language in the background: with the dictionary
    /// warm-up, once per open book that has no current detection.
    pub detect_at: Option<Instant>,
    /// The running detection's result.
    running: Option<Receiver<anyhow::Result<DetectedLanguage>>>,
    /// The detected language promoted shaping to `Full` or flipped the
    /// two-page decision: relayout once any active layout or text-settings
    /// preview finishes.
    pub pending_relayout: bool,
}

impl BookLanguage {
    /// An open book's: its library metadata's language tag and title.
    pub fn new(tag: String, title: String) -> Self {
        Self { tag, title, ..Self::default() }
    }
    pub fn resolve(&self) -> String {
        language::resolve(&self.tag, self.detected.as_ref())
    }
    pub fn needs_detection(&self) -> bool {
        language::needs_detection(self.detected.as_ref())
    }
    /// A detection is due or running.
    pub fn busy(&self) -> bool {
        self.detect_at.is_some() || self.running.is_some()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn running(&self) -> bool {
        self.running.is_some()
    }
    /// Detects the language of the book at `path` on a background thread,
    /// unless one runs or the saved result is current; `waker` wakes the UI
    /// thread when it's done.
    pub fn start(&mut self, path: PathBuf, waker: Waker) {
        if self.running.is_some() || !self.needs_detection() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("verso-language".into()).spawn(move || {
            let started = Instant::now();
            let result = language::detect_book(&path);
            match &result {
                Ok(d) => log::info!(
                    "language detection: {:?} reliable={} elapsed_us={}",
                    d.code,
                    d.reliable,
                    started.elapsed().as_micros()
                ),
                Err(e) => log::warn!("language detection: {e:#}"),
            }
            let _ = tx.send(result);
            waker.wake();
        });
        match spawned {
            Ok(_) => self.running = Some(rx),
            Err(e) => log::warn!("starting language detection: {e}"),
        }
    }
    /// The finished detection, once. An unreadable book gives none and
    /// keeps its tag. The caller saves and sets it.
    pub fn receive(&mut self) -> Option<DetectedLanguage> {
        let rx = self.running.as_ref()?;
        match rx.try_recv() {
            Ok(result) => {
                self.running = None;
                result.ok()
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.running = None;
                None
            }
        }
    }
    /// How the book's text is shaped: `base`, or `Full` for right-to-left and
    /// complex scripts.
    pub fn shaping(&self, base: TextShaping) -> TextShaping {
        effective_shaping(base, &self.resolve(), &self.title)
    }
}
