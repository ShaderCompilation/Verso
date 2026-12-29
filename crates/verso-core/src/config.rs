//! What core code reads of an app's settings. The app keeps its own settings
//! file and pushes a [`CoreConfig`] whenever it loads or saves it; nothing
//! here knows how the app stores them.

use crate::library::format::TextFiles;
use crate::lock::MutexExt;
use crate::sync::config::Config as SyncConfig;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Where the online lookup services are. Each app fills this in; the public
/// services are the defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineConfig {
    /// `{lang}` becomes the edition's language code.
    pub wikipedia: String,
    pub translate: String,
    /// DeepL's endpoint, with `{tier}` for `free`/`pro` or the built-in
    /// endpoint when `None`.
    pub deepl: Option<String>,
}

impl Default for OnlineConfig {
    fn default() -> Self {
        Self {
            wikipedia: "https://{lang}.wikipedia.org/w/api.php".into(),
            translate: "https://translate.googleapis.com/translate_a/single".into(),
            deepl: None,
        }
    }
}

/// The settings the library, catalogue downloads, progress sync and the
/// KOReader import work by. It has no default on purpose: a worker must never
/// start from values the user didn't save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreConfig {
    /// The library roots, resolved: absolute, distinct, and spelled under the
    /// storage.
    pub library_folders: Vec<PathBuf>,
    /// Which `.txt` files are books.
    pub text_files: TextFiles,
    /// List and accept audiobook files (`BookFormat::Audio`); needs the
    /// `audio` feature. Read once, when the store is made.
    pub allow_audio: bool,
    /// List the device store's DRM-free books, where
    /// [`CorePaths::store_books`](crate::paths::CorePaths) names a folder.
    pub show_store_books: bool,
    /// Stretch covers to fill their frame.
    pub stretch_covers: bool,
    /// Where downloaded catalogue books go; None is the root with the most
    /// books.
    pub catalog_folder: Option<PathBuf>,
    pub progress_sync: SyncConfig,
    /// Active Storyteller server id when Storyteller sync is enabled and signed
    /// in. KOSync/Readest skips books downloaded from that Storyteller server
    /// so both sync services don't fight over the same book.
    pub storyteller_sync: Option<String>,
    pub online: OnlineConfig,
}

/// The configuration shared by a store, its clones and their workers. The app
/// sets it from any thread; a worker reads it when a job needs it, so a change
/// made while the worker is busy counts from its next read.
#[derive(Clone, Debug)]
pub struct SharedConfig(Arc<Mutex<Arc<CoreConfig>>>);

impl SharedConfig {
    pub fn new(config: CoreConfig) -> Self {
        Self(Arc::new(Mutex::new(Arc::new(config))))
    }
    pub fn get(&self) -> Arc<CoreConfig> {
        self.0.lock_unpoisoned().clone()
    }
    pub fn set(&self, config: CoreConfig) {
        *self.0.lock_unpoisoned() = Arc::new(config);
    }
}
