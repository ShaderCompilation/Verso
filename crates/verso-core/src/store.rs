//! Small, versioned JSON records. Rename replaces a complete file atomically.
//!
//! The core [`Store`] owns paths under `<data>/` (`library.json`,
//! `home.json`, `opened.json`, `reading-speed.json`, `books/<id>.json`,
//! `covers/`, `annotations/`, `dictionaries.json`, `dictionary-folders.json`,
//! `catalogs.json`, `collections.json`, `book-links.json`) and the services that work on them, started on first use
//! (`Services`). Settings and device state are the app's (`app_store`).
//! Atomic counters (`catalog_saves`, `book_saves`, `bulk_saves`) keep cached
//! readers/writers coherent without polling FUSE. Worker clones hold no
//! services, so threads never hold `Arc` cycles. `Store::freeze` silences all
//! writes before `EXIT_RESTART` after developer live-data edits.
pub mod atomic;
pub mod audio;
mod catalogs;
pub mod collections;
mod dictionary_folders;
mod home;
pub mod position;
mod synopsis;
use crate::config::{CoreConfig, SharedConfig};
use crate::document::{Position, TextRange};
use crate::host::Host;
use crate::library::LibraryIndex;
use crate::library::collections::normalize;
use crate::library::format::{AudioBooks, StoreBooksFolder};
use crate::library::home::LibraryScope;
use crate::lock::MutexExt;
use crate::paths::CorePaths;
use anyhow::{Context, Result};
pub use atomic::{atomic, atomic_batch, atomic_bytes, read, read_checked, read_to_edit, set_aside};

/// Whether the data folder was used before: it has `settings.json` (or one set
/// aside as broken), or at least one book record. An app without it is a new
/// install and may take new defaults; with it, an update or a restored backup
/// must keep the older ones. Stops at the first sign, so it is cheap at start.
pub fn installed_before(data: &Path) -> std::io::Result<bool> {
    for name in ["settings.json", "settings.json.bad"] {
        if data.join(name).try_exists()? {
            return Ok(true);
        }
    }
    let records = match std::fs::read_dir(data.join("books")) {
        Ok(records) => records,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    for entry in records {
        if entry?.path().extension().is_some_and(|ext| ext == "json") {
            return Ok(true);
        }
    }
    Ok(false)
}
use atomic::{atomic_batch_with_progress, frozen, sync_removals};
#[cfg(test)]
pub(crate) use atomic::{batch_sync_count, removal_sync_count};
pub use catalogs::{Catalog, catalogs_for_redaction};
#[allow(unused_imports)]
pub use catalogs::{MAX_CATALOG_FIELD_BYTES, MAX_CATALOG_URL_BYTES, MAX_CATALOGS};
pub use dictionary_folders::{
    MAX_DICTIONARY_FOLDERS, find_dictionary_folder, with_dictionary_folder, without_dictionary_folder,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
pub use synopsis::Synopsis;

/// One catalogue's shared login, by catalogue id, with the address and
/// credentials it was built from (an edit rebuilds it): the scheme and
/// Digest nonce a fetch remembers carry over to a download, and back.
type CatalogAuths =
    std::collections::HashMap<String, (String, String, String, std::sync::Arc<crate::opds::client::Auth>)>;

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BookState {
    /// Chapter, pages and time left for Home. Derived: a malformed value
    /// reads as none rather than failing the whole file.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient_info")]
    pub reading_info: Option<Box<crate::reader::reading_info::ReadingInfo>>,
    pub position: Position,
    pub page: usize,
    pub progress: u32,
    pub last_opened: u64,
    /// I have read this book. Sticky: opening the book doesn't clear it, only
    /// *Mark unfinished*.
    pub finished: bool,
    /// When `finished` last changed, in either direction (Unix seconds, 0 =
    /// never). While finished, this is the finished date.
    pub status_at: u64,
    /// Finished, and being read again: back in Continue reading with its real
    /// progress. Meaningless unless `finished` is set.
    pub rereading: bool,
    /// Stopped reading without finishing. Sticky on open: only a forward page
    /// turn or changing the book's status clears it. Mutually exclusive with
    /// `finished`.
    pub did_not_finish: bool,
    pub hidden_from_continue: bool,
    /// Pinned to Home's Recent books row (Unix seconds, 0 = not pinned).
    #[serde(skip_serializing_if = "is_zero")]
    pub pinned_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dictionary_set: Option<String>,
    /// The Wikipedia chosen for this book, instead of its language's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wikipedia_language: Option<String>,
    /// Characters per second read in this book, for the time-left items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading_speed: Option<crate::reader::speed::ReadingSpeed>,
    /// The language detected from the book's text on its first open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<crate::library::language::DetectedLanguage>,
    /// While the book has only been opened since it was last read: when that
    /// was (Unix seconds). A KOReader position saved after it is still new.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_at: Option<u64>,
    /// The last KOReader position offered, taken or imported for this book.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub koreader_seen: Option<crate::koreader::Seen>,
    /// The last sync server position offered or answered for this book.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_seen: Option<crate::sync::Seen>,
    /// Reading time, pages and pace, kept by `verso-position` (`stats`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<crate::stats::BookStats>,
    /// How a PDF is shown, with its computed crop; None for books.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf: Option<crate::document::pdf::PdfView>,
    /// This book's chosen page-turn direction; None follows the book's own
    /// direction (declared progression, else language script).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading_direction: Option<crate::library::PageProgression>,
    /// Leave marked non-linear notes out of progress for this book; `None`
    /// follows `Settings::hide_notes`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_notes: Option<bool>,
    /// Raw text progress (basis points) when `progress` holds main progress
    /// that differs from it; feeds `known_progress` on reopen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_progress: Option<u32>,
    /// The Contents entries left out of progress, at most one per entry.
    /// Ones that no longer resolve are ignored, and dropped at the next
    /// position save; a malformed list or item reads as nothing.
    #[serde(skip_serializing_if = "Vec::is_empty", deserialize_with = "lenient_sections")]
    pub hidden_sections: Vec<HiddenSection>,
    /// Temporary mid-page reading mark (margin dot), cleared on page turn.
    /// A malformed value reads as none rather than failing the whole file.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient_mark")]
    pub reading_mark: Option<ReadingMark>,
    /// Fractional offset within the leading fixed page in Continuous mode,
    /// persisted so resize/reopen lands at the same spot. Older builds ignore it.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient_fixed_offset")]
    pub fixed_offset: Option<FixedOffset>,
    /// The place in the audio of an audiobook or readaloud, with its speed.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "audio::lenient")]
    pub audio: Option<audio::AudioState>,
}
/// The status and Home-visibility fields of a [`BookState`], without its place
/// in the book. Menu actions edit these fields and Undo restores them without
/// touching a position that moved on in the meantime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusFields {
    pub finished: bool,
    pub status_at: u64,
    pub rereading: bool,
    pub did_not_finish: bool,
    pub hidden_from_continue: bool,
    pub pinned_at: u64,
}
/// One finish made in the reader, enough to take back just that one. It lives
/// in memory only: once it is gone, undoing a finish leaves the book unfinished
/// rather than being re-read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinishUndo {
    /// When the book was marked (Unix seconds), as in `BookState::status_at`.
    pub finished_at: u64,
    /// The earlier finish of the re-read this one ended; None for a first read.
    pub reread_since: Option<u64>,
}
/// A menu edit to one book's status or Home visibility, applied in one durable
/// batch by [`Store::edit_books_since`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookEdit {
    /// Finished or unfinished at this time (Unix seconds).
    Finished { finished: bool, at: u64 },
    /// Did not finish (skipping finished books) or clear it at this time.
    DidNotFinish { did_not_finish: bool, at: u64 },
    /// Pinned at this time (clearing any hide) or unpinned.
    Pinned { pinned: bool, at: u64 },
    /// Hidden from Home (clearing a pin) or shown again.
    Hidden(bool),
    /// Undo an action: restore only the fields the action changed whose
    /// current value still equals `after`, keeping newer changes.
    Restore { before: StatusFields, after: StatusFields },
    /// Takes back one finish made in the reader, if it is still the latest change.
    TakeBackFinish { finish: FinishUndo, at: u64 },
}
/// One book a menu action edits, with the library metadata Home needs to add
/// or update its entry without touching the slot used by an opening book.
pub struct BookEditRequest<'a> {
    pub id: &'a str,
    pub edit: BookEdit,
    pub book: Option<&'a crate::library::Book>,
}
/// One changed book: its status fields before the edit and the whole state saved.
#[derive(Clone, Debug)]
pub struct BookEditOutcome {
    pub id: String,
    pub before: StatusFields,
    pub state: BookState,
}

/// Applies one edit to a book state in memory. False when it changed nothing.
fn apply_edit(state: &mut BookState, edit: &BookEdit) -> bool {
    match edit {
        BookEdit::Finished { finished, at } => state.mark_finished(*finished, *at),
        BookEdit::DidNotFinish { did_not_finish: true, at } => !state.finished && state.mark_did_not_finish(true, *at),
        BookEdit::DidNotFinish { did_not_finish: false, at } => state.mark_did_not_finish(false, *at),
        BookEdit::Pinned { pinned: true, at } => state.pin(*at),
        BookEdit::Pinned { pinned: false, .. } => state.unpin(),
        BookEdit::Hidden(true) => state.hide_from_home(),
        BookEdit::Hidden(false) => state.show_on_home(),
        BookEdit::Restore { before, after } => state.restore_after_action(*before, *after),
        BookEdit::TakeBackFinish { finish, at } => state.take_back_finish(finish, *at),
    }
}
/// Which side margin holds a temporary reading mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarginSide {
    Left,
    Right,
}
/// Temporary mid-page reading mark (a dot in the left or right margin),
/// persisted with the book so it survives sleep/reopen and auto-cleared on
/// page turn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingMark {
    pub side: MarginSide,
    /// Vertical position inside the page's text band, in basis points (`0..=10_000`).
    pub y_bp: u16,
    /// Start position of the page where the mark was placed (`Page::position`).
    pub page_position: Position,
    /// Anchored text on the marked line (reflowable books), so screen rotation
    /// or relayout relocates the dot to the same text line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<TextRange>,
}
/// Fractional pan/offset within the leading page of a continuous fixed-page
/// book (`0..=1` on both axes), persisted so reopening lands on the same spot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FixedOffset {
    /// Horizontal pan fraction across available travel (`0..=1`).
    pub x: f32,
    /// Vertical offset fraction within the leading page's slot (`0..=1`).
    pub y: f32,
}

impl FixedOffset {
    pub fn valid(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && (0.0..=1.0).contains(&self.x) && (0.0..=1.0).contains(&self.y)
    }

    pub fn clamped(self) -> Self {
        Self {
            x: if self.x.is_finite() { self.x.clamp(0.0, 1.0) } else { 0.0 },
            y: if self.y.is_finite() { self.y.clamp(0.0, 1.0) } else { 0.0 },
        }
    }
}

/// `BookState::fixed_offset` as read: anything outside finite `0..=1` reads as none.
fn lenient_fixed_offset<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<FixedOffset>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Offset {
        Offset(FixedOffset),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Offset::deserialize(d)? {
        Offset::Offset(offset) if offset.valid() => Some(offset),
        _ => None,
    })
}

/// `BookState::reading_info` as read: anything but valid details reads as none.
fn lenient_info<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Box<crate::reader::reading_info::ReadingInfo>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Info {
        Info(Box<crate::reader::reading_info::ReadingInfo>),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Info::deserialize(d)? {
        Info::Info(info) => Some(info),
        Info::Other(_) => None,
    })
}
/// `BookState::reading_mark` as read: anything but a valid mark reads as none.
fn lenient_mark<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<ReadingMark>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Mark {
        Mark(ReadingMark),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Mark::deserialize(d)? {
        Mark::Mark(mark) => Some(mark),
        Mark::Other(_) => None,
    })
}
pub use crate::reader::hidden::HiddenSection;
/// `BookState::hidden_sections` as read: items that aren't a
/// `HiddenSection` (an older bare position, say) are dropped, and anything
/// but a list reads as none, so a bad value never fails the whole file.
fn lenient_sections<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<HiddenSection>, D::Error> {
    use serde::de::IgnoredAny;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Item {
        Section(HiddenSection),
        Other(IgnoredAny),
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum List {
        Items(Vec<Item>),
        Other(IgnoredAny),
    }
    Ok(match List::deserialize(d)? {
        List::Items(items) => items
            .into_iter()
            .filter_map(|item| match item {
                Item::Section(section) => Some(section),
                Item::Other(_) => None,
            })
            .collect(),
        List::Other(_) => Vec::new(),
    })
}
/// Snapshot of the ids that have a `books/<id>.json` state file.
/// When the directory listing fails (`None`), every id is treated as possibly
/// present so callers fall back to per-book reads.
#[derive(Clone, Debug, Default)]
pub struct BookStateIds(Option<std::collections::HashSet<String>>);

impl BookStateIds {
    /// Whether `id` may have a saved reading state on disk.
    pub fn contains(&self, id: &str) -> bool {
        self.0.as_ref().is_none_or(|ids| ids.contains(id))
    }
    /// Reads `id`'s state, returning the default without touching disk when
    /// the listing proved no state file exists.
    pub fn book(&self, store: &Store, id: &str) -> BookState {
        if self.contains(id) { store.book(id) } else { BookState::default() }
    }
    /// The listed ids, or `None` when the directory listing failed.
    pub fn into_set(self) -> Option<std::collections::HashSet<String>> {
        self.0
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static BOOK_EDIT_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static REMOVE_BOOKS_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Reads on the current thread, so UI dispatch tests don't count worker I/O.
#[cfg(any(test, feature = "test-support"))]
pub fn book_edit_reads() -> usize {
    BOOK_EDIT_READS.with(std::cell::Cell::get)
}

/// Calls to [`Store::remove_books`] on the current thread.
#[cfg(any(test, feature = "test-support"))]
pub fn remove_books_calls() -> usize {
    REMOVE_BOOKS_CALLS.with(std::cell::Cell::get)
}

/// Verso's data folder and the services that work on it, the same for every
/// app. The app's own store holds its settings and derefs to this one
/// (`app_store`); the modules that become `verso-core` take and name only
/// this type, so nothing they hold can reach the app's handles.
///
/// Clones share everything. A service or worker keeps a [`Store::worker_clone`].
#[derive(Clone)]
pub struct Store {
    /// Where everything is, as the app gave it: the data folder (`root`),
    /// word-form packs, downloaded dictionaries, and the storage calls.
    paths: std::sync::Arc<CorePaths>,
    /// What the app's settings say to the code and workers here. The app
    /// pushes it whenever it loads or saves them.
    config: SharedConfig,
    /// Registers `CorePaths::store_books` for as long as a clone lives, so its
    /// books read as EPUBs from their paths alone.
    _store_books: Option<std::sync::Arc<StoreBooksFolder>>,
    /// Makes audio files books for as long as a clone lives
    /// (`CoreConfig::allow_audio`).
    _audio_books: Option<std::sync::Arc<AudioBooks>>,
    services: Services,
    pub(crate) dictionary_folder_revision: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// The one free-space reservation uploads and catalogue downloads share
    /// (`library::intake::Space`): neither can spend the 50 MB reserve the
    /// other is holding. Made on first use.
    space: std::sync::Arc<std::sync::OnceLock<crate::library::intake::Space>>,
    selected_home: std::sync::Arc<std::sync::Mutex<Vec<crate::library::Book>>>,
    /// The book known to lead `opened.json`, so its saves (page turns) skip
    /// reading the file. None when unknown.
    opened_leader: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// The catalogues (`catalogs.json`), cached like the settings and counted
    /// with `catalog_saves`, so screens notice one added without re-reading.
    catalogs_cache: std::sync::Arc<std::sync::Mutex<Option<Vec<Catalog>>>>,
    /// Serializes `catalogs.json` writes and read-modify-write updates.
    catalogs_write: std::sync::Arc<std::sync::Mutex<()>>,
    /// Serializes whole-file collection edits and delete cleanup.
    pub(crate) collections_write: std::sync::Arc<std::sync::Mutex<()>>,
    /// The collections (`collections.json`), cached like the catalogues so
    /// queries and edits read and parse the file once.
    collections_cache: std::sync::Arc<std::sync::Mutex<Option<collections::Document>>>,
    /// Counts catalogue saves through this store and its clones, like
    /// `settings_saves`.
    catalog_saves: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// One login per catalogue (see [`CatalogAuths`]), shared by its
    /// fetch threads and the download thread. Owned through `catalog_auth`.
    catalog_auths: std::sync::Arc<std::sync::Mutex<CatalogAuths>>,
    /// Counts external book-state writes through this store and its clones, so
    /// the position writer knows when to re-read its cached `BookState`.
    book_saves: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Each removed book record and the `book_saves` count its removal made,
    /// so a position writer opened before it knows not to bring it back.
    removed_books: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, u64>>>,
    /// Counts bulk state writes (the KOReader import), so the library
    /// reloads every cached state when it comes back from Settings.
    bulk_saves: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Counts saves of `book-links.json` (`library::links`).
    #[cfg(feature = "audio")]
    pub(crate) link_saves: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Set when the web app's Files tab wrote into Verso's live data
    /// (developer mode): Verso still holds the old values and would save
    /// over the edits, so they wait for Restart to apply.
    live_data_edited: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Who may write each book's annotations, and how many manifests were
    /// committed (`annotations::owners`).
    annotation_owners: std::sync::Arc<crate::annotations::owners::Owners>,
    /// Display color mode for cover cache keys, thumbnails and sleep covers.
    color: crate::gfx::ColorMode,
}
/// What a store starts on first use, and the app they need for it. Worker
/// clones get an empty one, so a thread never keeps its own service, or a
/// sibling, alive. A new service belongs here, not in [`Store`].
#[derive(Clone, Default)]
struct Services {
    /// Dictionary downloads.
    dictionary_downloads: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::dictionary::downloads::Downloads>>>,
    /// Catalogue downloads.
    #[allow(dead_code)] // the book sheet (Phase 10)
    catalog_downloads: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::opds::downloads::Downloads>>>,
    dictionary: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::dictionary::worker::Service>>>,
    /// Shared library worker: screens and Wi-Fi transfer share one handle while
    /// any is open, and dropping the last handle stops and joins its thread.
    library_worker: std::sync::Arc<std::sync::Mutex<std::sync::Weak<crate::library::worker::WorkerInner>>>,
    /// Online lookups; they hold no `Store`.
    online: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::online::Service>>>,
    /// Progress sync's `verso-sync` thread.
    sync: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::sync::service::Service>>>,
    /// None in worker clones, which start no services.
    host: Option<std::sync::Arc<dyn Host>>,
}
fn registered_store_books(paths: &CorePaths) -> Option<std::sync::Arc<StoreBooksFolder>> {
    paths.store_books.as_deref().map(|dir| std::sync::Arc::new(StoreBooksFolder::register(dir)))
}
impl Store {
    /// A store on `paths`. `config` holds the app's saved settings already,
    /// so no worker can start without them.
    ///
    /// Without a `host` it only reads and writes records, and starts no
    /// services.
    pub fn new(paths: std::sync::Arc<CorePaths>, config: SharedConfig, host: Option<std::sync::Arc<dyn Host>>) -> Self {
        Self {
            _audio_books: config.get().allow_audio.then(|| std::sync::Arc::new(AudioBooks::register())),
            _store_books: registered_store_books(&paths),
            paths,
            config,
            services: Services { host, ..Default::default() },
            dictionary_folder_revision: Default::default(),
            space: Default::default(),
            selected_home: Default::default(),
            opened_leader: Default::default(),
            catalogs_cache: Default::default(),
            catalogs_write: Default::default(),
            collections_write: Default::default(),
            collections_cache: Default::default(),
            catalog_saves: Default::default(),
            catalog_auths: Default::default(),
            book_saves: Default::default(),
            removed_books: Default::default(),
            bulk_saves: Default::default(),
            #[cfg(feature = "audio")]
            link_saves: Default::default(),
            live_data_edited: Default::default(),
            annotation_owners: Default::default(),
            color: crate::gfx::ColorMode::Gray8,
        }
    }
    /// This store on a device whose store keeps its books in `dir`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_store_books(mut self, dir: &std::path::Path) -> Self {
        std::sync::Arc::make_mut(&mut self.paths).store_books = Some(dir.to_owned());
        self._store_books = registered_store_books(&self.paths);
        self
    }
    /// What Home's Library counts for `roots` depend on besides the index.
    pub fn library_scope(&self, roots: &[std::path::PathBuf]) -> LibraryScope {
        let config = self.config();
        LibraryScope::new(roots, config.text_files, self.paths.store_books.is_some() && config.show_store_books)
    }
    pub fn with_color(mut self, color: crate::gfx::ColorMode) -> Self {
        self.color = color;
        self
    }
    pub fn color_mode(&self) -> crate::gfx::ColorMode {
        self.color
    }
    /// The clone a worker or service holds: the same data, caches and
    /// counters, without the services, so its thread never keeps alive the
    /// service that owns it.
    pub fn worker_clone(&self) -> Self {
        Self { services: Services::default(), ..self.clone() }
    }
    /// The clone the catalogue download service holds: a worker clone that
    /// still finds the running library worker (for intake). The library
    /// worker itself must not: its thread could end up joining itself.
    pub(crate) fn catalog_context(&self) -> Self {
        let library_worker = self.services.library_worker.clone();
        Self { services: Services { library_worker, ..Default::default() }, ..self.clone() }
    }
    /// The app, for a service that starts.
    fn host(&self) -> &dyn Host {
        self.services.host.as_deref().expect("a worker's store starts no services")
    }
    /// Returns the shared library worker, starting one if none is running.
    /// `work` makes the app's own work for a worker that starts.
    pub fn library_worker_with(
        &self,
        waker: crate::device::Waker,
        work: impl FnOnce() -> Option<Box<dyn crate::library::app_work::AppWork>>,
    ) -> crate::library::worker::Worker {
        let mut slot = self.services.library_worker.lock_unpoisoned();
        if let Some(inner) = slot.upgrade() {
            return crate::library::worker::Worker::from_inner(inner);
        }
        self.host().refresh_config();
        let worker =
            crate::library::worker::Worker::with_app(self.worker_clone(), self.library_folders(), work(), waker);
        *slot = worker.weak();
        worker
    }
    /// Pauses background cover and fingerprint work on the shared library
    /// worker, if one is running. Does not start a worker when none exists.
    pub fn pause_library_covers(&self) -> Option<crate::library::worker::CoverPause> {
        Some(self.running_library_worker()?.pause_covers())
    }
    /// The shared library worker, if one is running; never starts one.
    pub fn running_library_worker(&self) -> Option<crate::library::worker::Worker> {
        let inner = self.services.library_worker.lock_unpoisoned().upgrade()?;
        Some(crate::library::worker::Worker::from_inner(inner))
    }
    /// Test-only: make this worker the shared one, as a running
    /// [`Self::library_worker_with`] would leave it, so screens that look the
    /// worker up find this one.
    #[cfg(any(test, feature = "test-support"))]
    pub fn install_library_worker(&self, worker: &crate::library::worker::Worker) {
        *self.services.library_worker.lock_unpoisoned() = worker.weak();
    }
    /// The free-space reservation shared by book receives (uploads and
    /// catalogue downloads), made on first use. Worker clones keep it: it
    /// holds no `Store`, so it can't cycle.
    pub fn space(&self) -> &crate::library::intake::Space {
        self.space.get_or_init(|| crate::library::intake::Space::new(self.paths.free_space))
    }
    /// Test-only: report free space through `free` instead of the device,
    /// for this store's shared reservation.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_space_free(&self, free: crate::library::intake::FreeSpace) {
        let _ = self.space.set(crate::library::intake::Space::with_free(free));
    }
    /// What the code and workers here read of the app's settings.
    pub fn config(&self) -> std::sync::Arc<CoreConfig> {
        self.config.get()
    }
    /// Changes the configuration as the app's push does, without settings.
    #[cfg(any(test, feature = "test-support"))]
    pub fn edit_config(&self, edit: impl FnOnce(&mut CoreConfig)) {
        let mut config = CoreConfig::clone(&self.config());
        edit(&mut config);
        self.config.set(config);
    }
    /// The reading speed carried over from previous books. Lenient on
    /// purpose: it's an estimate, and a failed read only restarts it from
    /// this session's samples.
    pub fn reading_speed(&self) -> Option<crate::reader::speed::ReadingSpeed> {
        read(&self.paths.data.join("reading-speed.json"))
    }
    pub fn save_reading_speed(&self, speed: &crate::reader::speed::ReadingSpeed) -> Result<()> {
        atomic(&self.paths.data.join("reading-speed.json"), speed)
    }
    pub fn book(&self, id: &str) -> BookState {
        read(&self.book_path(id)).unwrap_or_default()
    }
    /// A book's state for a caller that decides a write from it outside the
    /// position writer (`read_checked`): a record that can't be read or parsed
    /// is an error rather than a fresh book, and is left in place.
    pub(crate) fn book_checked(&self, id: &str) -> Result<BookState> {
        Ok(read_checked(&self.book_path(id))?.unwrap_or_default())
    }
    /// A book's state to change and save again (see `read_to_edit`).
    pub fn book_to_edit(&self, id: &str) -> Result<BookState> {
        #[cfg(any(test, feature = "test-support"))]
        BOOK_EDIT_READS.with(|n| n.set(n.get() + 1));
        Ok(self.book_state_to_edit(id)?.unwrap_or_default())
    }
    /// Like `book_to_edit`, but None when the book has no record.
    pub fn book_state_to_edit(&self, id: &str) -> Result<Option<BookState>> {
        read_to_edit(&self.book_path(id))
    }
    /// Changes whenever an external caller writes or removes a book record.
    pub fn book_saves(&self) -> u64 {
        self.book_saves.load(std::sync::atomic::Ordering::Acquire)
    }
    /// Test-only: writes `books/<id>.json` and updates Home (an external write:
    /// the position writer re-reads the record before its next save). The app
    /// changes the current record instead (`edit_books_since`), so nothing it
    /// decided from an older read can replace a newer position.
    #[cfg(any(test, feature = "test-support"))]
    pub fn save_book(&self, id: &str, s: &BookState) -> Result<()> {
        let lock = self.lock_books();
        self.write_book(&lock, id, s)?;
        self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        drop(lock);
        self.sync_home(id, s);
        Ok(())
    }
    /// Holds off every other write of a book record. They share `<path>.tmp`,
    /// and the position writer checks `book_saves` and writes its cached
    /// state under it, so an external save can't land in between and be lost.
    /// External writers bump `book_saves` before letting go. A static, like
    /// Home's lock, so independent `Store` handles are covered too.
    pub(crate) fn lock_books(&self) -> BookWrite {
        static BOOK_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        BookWrite { _guard: BOOK_WRITE.lock_unpoisoned() }
    }
    /// Writes authoritative `books/<id>.json` under `lock_books`. Derived
    /// Home caches are the caller's (`sync_home`, after letting go).
    pub(crate) fn write_book(&self, _lock: &BookWrite, id: &str, s: &BookState) -> Result<()> {
        atomic(&self.book_path(id), s)
    }
    /// Updates derived `home.json` and `opened.json` for a book whose state is
    /// already durable. Failures only log: a rebuildable display cache must
    /// never make a durable position look failed, cause an old position to
    /// replay, or erase book state.
    pub(crate) fn sync_home(&self, id: &str, s: &BookState) {
        if let Err(error) = self.update_home_after_save(id, s) {
            log::warn!("updating Home summary: {error:#}");
        }
    }
    /// Sets the finished flag of many books, skipping those that already have
    /// it (see `BookState::mark_finished`) and those removed after `since` (see
    /// `edit_books_since`). Home is updated once, for the books it shows, rather than per
    /// book, and so are the statistics' finished dates, naming books by `title`.
    /// Returns the saved states, and the error that stopped the rest.
    pub fn set_finished(
        &self,
        ids: &[String],
        finished: bool,
        since: u64,
        title: &dyn Fn(&str) -> Option<crate::stats::Title>,
    ) -> (Vec<(String, BookState)>, Option<anyhow::Error>) {
        let saved = (!finished).then(|| self.saved_book_ids());
        let now = crate::clock::unix_now();
        let entries = ids
            .iter()
            .filter(|id| saved.as_ref().is_none_or(|saved| saved.contains(id.as_str())))
            .map(|id| (id.as_str(), BookEdit::Finished { finished, at: now }, None));
        let (outcomes, error) = self.apply_book_edits(entries, since, title);
        (outcomes.into_iter().map(|outcome| (outcome.id, outcome.state)).collect(), error)
    }
    /// Applies menu edits to one or many books in one durable batch. Reads and
    /// writes every changed `books/<id>.json` under the book lock, then updates
    /// Home and the finish history once. Returns the books it changed and the
    /// error that stopped the rest. Skips books whose record was removed after
    /// `since` (the `book_saves` count when the request was made), checked under
    /// the lock so a delete can't have its state written back.
    pub fn edit_books_since(
        &self,
        edits: &[BookEditRequest<'_>],
        since: u64,
        title: &dyn Fn(&str) -> Option<crate::stats::Title>,
    ) -> (Vec<BookEditOutcome>, Option<anyhow::Error>) {
        let entries = edits.iter().map(|request| (request.id, request.edit, request.book));
        self.apply_book_edits(entries, since, title)
    }
    fn apply_book_edits<'a>(
        &self,
        entries: impl IntoIterator<Item = (&'a str, BookEdit, Option<&'a crate::library::Book>)>,
        since: u64,
        title: &dyn Fn(&str) -> Option<crate::stats::Title>,
    ) -> (Vec<BookEditOutcome>, Option<anyhow::Error>) {
        let mut changed = Vec::new();
        let mut before = Vec::new();
        let mut files = Vec::new();
        let mut finishes = Vec::new();
        let mut staged = std::collections::HashMap::new();
        let mut error = None;
        let lock = self.lock_books();
        for (id, edit, book) in entries {
            if self.book_removed_since(id, since) {
                continue;
            }
            if let Some(book) = book {
                staged.insert(id, book);
            }
            let mut state = match self.book_to_edit(id) {
                Ok(state) => state,
                Err(e) => {
                    error = Some(e);
                    break;
                }
            };
            let old = state.clone();
            if !apply_edit(&mut state, &edit) {
                continue;
            }
            match serde_json::to_vec(&state) {
                Ok(bytes) => files.push((format!("{id}.json"), bytes)),
                Err(e) => {
                    error = Some(e.into());
                    break;
                }
            }
            finishes.push(
                crate::stats::store::Finish::between(id, &old, &state, crate::clock::utc_offset)
                    .map(|f| (f, title(id))),
            );
            changed.push((id.to_owned(), state));
            before.push(old.status_fields());
        }
        // One data sync for them all; a failure keeps those renamed before it.
        let (written, failed) = atomic_batch(self.paths.sync_storage, &self.paths.data.join("books"), &files);
        if let Some((_, e)) = failed {
            error = Some(e);
        }
        changed.truncate(written);
        before.truncate(written);
        finishes.truncate(written);
        if !changed.is_empty() {
            self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        // Under the lock, so statistics seeding never sees a finish without its date.
        self.record_finished(&finishes.into_iter().flatten().collect::<Vec<_>>());
        drop(lock);
        let shown = if staged.is_empty() {
            self.update_shown_after_saves(&changed)
        } else {
            self.update_shown_after_saves_with_books(&changed, &staged)
        };
        if let Err(e) = shown {
            log::warn!("updating Home summary: {e:#}");
        }
        let outcomes = changed
            .into_iter()
            .zip(before)
            .map(|((id, state), before)| BookEditOutcome { id, before, state })
            .collect();
        (outcomes, error)
    }
    /// `write_books` under its own lock.
    #[cfg(any(test, feature = "test-support"))]
    pub fn save_books(
        &self,
        states: &[(String, BookState)],
        progress: &mut dyn FnMut(usize, usize),
    ) -> (usize, Option<anyhow::Error>) {
        self.write_books(&self.lock_books(), states, progress)
    }
    /// Writes many books' states in one pass (the KOReader import, which
    /// decided them under `lock`), stopping at the first failure. Home and
    /// the opened order aren't updated per book: the caller rebuilds them
    /// once. Returns how many were written, and the error that stopped the
    /// rest. `progress(written, total)` hears of each committed book,
    /// starting with `(0, total)` when `states` isn't empty.
    pub(crate) fn write_books(
        &self,
        _lock: &BookWrite,
        states: &[(String, BookState)],
        progress: &mut dyn FnMut(usize, usize),
    ) -> (usize, Option<anyhow::Error>) {
        if states.is_empty() {
            return (0, None);
        }
        let total = states.len();
        progress(0, total);
        let mut files = Vec::with_capacity(total);
        for (id, state) in states {
            match serde_json::to_vec(state) {
                Ok(bytes) => files.push((format!("{id}.json"), bytes)),
                Err(e) => {
                    return (0, Some(anyhow::Error::from(e).context(format!("saving the reading state of {id}"))));
                }
            }
        }
        let (written, error) =
            atomic_batch_with_progress(self.paths.sync_storage, &self.paths.data.join("books"), &files, progress);
        let error = error.map(|(index, e)| match index.and_then(|i| states.get(i)) {
            Some((id, _)) => e.context(format!("saving the reading state of {id}")),
            None => e.context("saving reading states"),
        });
        if written > 0 {
            self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
            self.bulk_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        (written, error)
    }
    /// Resets reading statistics, of `book` or of every book: their sessions
    /// (`stats::store::reset_sessions`), then the totals cached in their
    /// states, in one pass under `lock_books`, so an open book's position
    /// writer reads its state again before its next save. Finished dates
    /// stay. A state that can't be read is left as it is and its error
    /// returned once the rest are written.
    pub fn reset_stats(&self, book: Option<&str>) -> Result<()> {
        crate::stats::store::reset_sessions(&self.paths.data, book, crate::stats::Day::today())?;
        let lock = self.lock_books();
        let ids: Vec<String> = match book {
            Some(id) => vec![id.to_owned()],
            None => self.book_state_ids().context("listing reading states")?.into_iter().collect(),
        };
        let (mut states, mut error) = (Vec::new(), None);
        for id in ids {
            match self.book_state_to_edit(&id) {
                Ok(Some(state)) if state.stats.is_some() => states.push((id, BookState { stats: None, ..state })),
                Ok(_) => {}
                Err(e) => {
                    error.get_or_insert(e.context(format!("resetting the statistics of {id}")));
                }
            }
        }
        let (_, failed) = self.write_books(&lock, &states, &mut |_, _| {});
        failed.or(error).map_or(Ok(()), Err)
    }
    /// Records finished changes in the statistics. Best effort: the
    /// books' states already hold them.
    pub fn record_finished(&self, changes: &[(crate::stats::store::Finish, Option<crate::stats::Title>)]) {
        if changes.is_empty() {
            return;
        }
        if let Err(e) = crate::stats::store::record_finished(&self.paths.data, changes) {
            log::warn!("saving finished dates in the statistics: {e:#}");
        }
    }
    /// Changes whenever `save_books` wrote something; compare to notice it.
    pub fn bulk_saves(&self) -> u64 {
        self.bulk_saves.load(std::sync::atomic::Ordering::Acquire)
    }
    /// Ids that have a reading-state record, from one directory listing, so
    /// books never opened cost no failed file open. None when listing fails.
    pub fn book_state_ids(&self) -> Option<std::collections::HashSet<String>> {
        let entries = match std::fs::read_dir(self.paths.data.join("books")) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Default::default()),
            Err(e) => {
                log::warn!("listing reading states: {e}");
                return None;
            }
        };
        let mut ids = std::collections::HashSet::new();
        for entry in entries {
            let name = entry.ok()?.file_name();
            if let Some(id) = name.to_str().and_then(|name| name.strip_suffix(".json")) {
                ids.insert(id.to_owned());
            }
        }
        Some(ids)
    }
    /// One directory listing of `books/*.json`, falling back to per-book reads
    /// when listing fails.
    pub fn saved_book_ids(&self) -> BookStateIds {
        BookStateIds(self.book_state_ids())
    }
    /// Removes a deleted book's reading state. A missing record is fine. Its
    /// statistics stay, named, under `stats/`.
    pub fn remove_book(&self, id: &str) -> Result<()> {
        self.remove_books([id])
    }
    /// `remove_book` for several books, with one folder sync for them all.
    /// Every record that can go goes; the first failure is returned.
    pub fn remove_books<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Result<()> {
        #[cfg(any(test, feature = "test-support"))]
        REMOVE_BOOKS_CALLS.with(|n| n.set(n.get() + 1));
        let ids: Vec<String> = ids.into_iter().map(str::to_owned).collect();
        let books = self.paths.data.join("books");
        if frozen(&books) {
            return Ok(());
        }
        let result = {
            let _lock = self.lock_books();
            let (mut removed, mut error) = (false, None);
            for id in &ids {
                match std::fs::remove_file(self.book_path(id)) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        error.get_or_insert(anyhow::Error::from(e).context(format!("removing the state of {id}")));
                        continue;
                    }
                    result => removed |= result.is_ok(),
                }
                let saves = self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release) + 1;
                self.removed_books.lock_unpoisoned().insert(id.clone(), saves);
            }
            // Only an actual removal: the worker repeats them for deleted books.
            if removed && let Err(e) = sync_removals(&books) {
                error = Some(e);
            }
            error.map_or(Ok(()), Err)
        };
        // The books are gone either way: an unreadable collections file is left as it is.
        if let Err(e) = self.remove_books_from_collections(&ids) {
            log::warn!("removing deleted books from collections: {e}");
        }
        #[cfg(feature = "audio")]
        if let Err(e) = self.remove_books_from_links(&ids) {
            log::warn!("removing deleted books from book links: {e}");
        }
        result
    }
    /// Whether `id`'s record was removed after `book_saves` read `since`.
    pub fn book_removed_since(&self, id: &str, since: u64) -> bool {
        self.removed_books.lock_unpoisoned().get(id).is_some_and(|&at| at > since)
    }
    /// The library index to show; anything but a readable current index is
    /// empty. The library worker, which saves over it, uses `library_to_edit`.
    pub fn library(&self) -> LibraryIndex {
        let started = std::time::Instant::now();
        let index = read::<LibraryIndex>(&self.paths.data.join("library.json"))
            .filter(|index| index.version == LibraryIndex::VERSION)
            .map(normalized)
            .unwrap_or_default();
        log_cached_index(&index, started);
        index
    }
    /// The index the library worker scans from and saves over. A missing or
    /// older file is empty, and an invalid one is set aside as
    /// `library.json.bad` and empty. One that can't be read, or that a newer
    /// Verso wrote, is an error: the book ids a scan assigns without it would
    /// orphan renamed and edited books' reading state, so it must never be
    /// replaced by that scan.
    pub(crate) fn library_to_edit(&self) -> Result<LibraryIndex> {
        #[derive(Deserialize)]
        struct Version {
            version: u32,
        }
        let started = std::time::Instant::now();
        let path = self.paths.data.join("library.json");
        let newer =
            |version: u32| anyhow::anyhow!("{} is from a newer Verso (index version {version})", path.display());
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(LibraryIndex::default()),
            Err(e) => return Err(anyhow::Error::from(e).context(format!("reading {}", path.display()))),
        };
        let index = match serde_json::from_slice::<LibraryIndex>(&bytes) {
            Ok(index) if index.version > LibraryIndex::VERSION => return Err(newer(index.version)),
            Ok(index) if index.version == LibraryIndex::VERSION => normalized(index),
            Ok(_) => LibraryIndex::default(),
            Err(e) => {
                // A newer index may not parse as this one.
                if let Ok(Version { version }) = serde_json::from_slice(&bytes)
                    && version > LibraryIndex::VERSION
                {
                    return Err(newer(version));
                }
                set_aside(&path, &e)?;
                LibraryIndex::default()
            }
        };
        log_cached_index(&index, started);
        Ok(index)
    }
    pub fn save_library(&self, index: &LibraryIndex) -> Result<()> {
        let started = std::time::Instant::now();
        let result = atomic(&self.paths.data.join("library.json"), index);
        // Every batch of covers saves the index: only a slow or failed save
        // is worth a line in a problem report.
        let elapsed = started.elapsed();
        let notable = result.is_err() || elapsed >= std::time::Duration::from_millis(500);
        log::log!(
            if notable { log::Level::Warn } else { log::Level::Debug },
            "startup stage: index persistence books={} elapsed_us={} ok={}",
            index.books.len(),
            elapsed.as_micros(),
            result.is_ok()
        );
        result
    }
    /// `covers/`: `sizes.json` and the shard folders the thumbnails are in.
    pub fn covers_dir(&self) -> PathBuf {
        self.paths.data.join("covers")
    }
    /// The shard folder of a cover key's thumbnails: `covers/<first two
    /// hex digits>`. One flat folder of a large library's thumbnails would
    /// pass FAT32's 65,534 entries a folder (long names take several).
    pub fn cover_shard(&self, key: &str) -> PathBuf {
        self.covers_dir().join(key.get(..2).unwrap_or("00"))
    }
    pub fn cover_path(&self, key: &str) -> PathBuf {
        self.cover_shard(key).join(format!("{key}.png"))
    }
    /// The quarter-size thumbnail for folder previews; same key as the full one.
    pub fn small_cover_path(&self, key: &str) -> PathBuf {
        self.cover_shard(key).join(format!("{key}-s.png"))
    }
    /// A thumbnail at a tile size the library draws covers at.
    pub fn tile_cover_path(&self, key: &str, width: u32, height: u32) -> PathBuf {
        self.cover_shard(key).join(format!("{key}-{width}x{height}.png"))
    }
    /// The tile sizes `tile_cover_path` files are kept for.
    pub fn tile_sizes_path(&self) -> PathBuf {
        self.covers_dir().join("sizes.json")
    }
    /// Full-resolution covers kept for Home's Continue reading card (at most
    /// one book at a time, separate from `covers/` shards).
    pub fn hero_cover_dir(&self) -> PathBuf {
        self.paths.data.join("home-covers")
    }
    /// A high-resolution cover for Home's Continue reading slot at `width × height`.
    pub fn hero_cover_path(&self, key: &str, width: u32, height: u32) -> PathBuf {
        self.hero_cover_dir().join(format!("{key}-{width}x{height}.png"))
    }
    pub fn annotation_owners(&self) -> &std::sync::Arc<crate::annotations::owners::Owners> {
        &self.annotation_owners
    }
    pub fn annotation_dir(&self) -> PathBuf {
        self.paths.data.join("annotations")
    }
    /// Markdown exports of highlights and notes, reachable over USB.
    pub fn export_dir(&self) -> PathBuf {
        self.paths.data.join("exports")
    }
    /// Screenshots taken in the app, reachable over USB.
    pub fn screenshot_dir(&self) -> PathBuf {
        self.paths.data.join("screenshots")
    }
    pub fn dictionary_dir(&self) -> PathBuf {
        self.paths.data.join("dictionaries")
    }
    /// User-installed Hunspell dictionaries (`.aff`/`.dic` pairs) for base
    /// forms, next to the native dictionaries folder.
    pub fn hunspell_dir(&self) -> PathBuf {
        self.paths.data.join("hunspell")
    }
    pub fn dictionary_cache(&self) -> PathBuf {
        self.paths.data.join("dictionary-cache")
    }
    pub fn dictionary_preferences(&self) -> PathBuf {
        self.paths.data.join("dictionaries.json")
    }
    /// Where downloaded dictionary packs are installed, one folder each.
    pub fn dictionary_downloads_dir(&self) -> PathBuf {
        self.paths.dictionary_downloads.clone()
    }
    /// The dictionary catalog and the `verso-dict-download` thread; `app` and
    /// `source` count only for the first call, which starts it.
    pub fn dictionary_downloads(
        &self,
        app: verso_update::Version,
        source: crate::dictionary::downloads::Source,
    ) -> std::sync::Arc<crate::dictionary::downloads::Downloads> {
        self.services
            .dictionary_downloads
            .get_or_init(|| {
                let keep_awake = self.host().keep_awake();
                crate::dictionary::downloads::Downloads::new(self, self.host().network(), keep_awake, app, source)
            })
            .clone()
    }
    /// The dictionary service, started on first use.
    pub(crate) fn dictionary_service(&self) -> std::sync::Arc<crate::dictionary::worker::Service> {
        self.services
            .dictionary
            .get_or_init(|| std::sync::Arc::new(crate::dictionary::worker::Service::new(self.clone())))
            .clone()
    }
    /// The dictionary service if it has started.
    pub fn dictionary_service_started(&self) -> Option<&std::sync::Arc<crate::dictionary::worker::Service>> {
        self.services.dictionary.get()
    }
    /// Catalogue book downloads and the `verso-opds-download` thread.
    pub fn catalog_downloads(&self) -> std::sync::Arc<crate::opds::downloads::Downloads> {
        self.services
            .catalog_downloads
            .get_or_init(|| {
                self.host().refresh_config();
                crate::opds::downloads::Downloads::new(self, self.host().network())
            })
            .clone()
    }
    /// Catalogue downloads if they have started.
    fn catalog_downloads_started(&self) -> Option<&std::sync::Arc<crate::opds::downloads::Downloads>> {
        self.services.catalog_downloads.get()
    }
    /// Test-only: register `service` as this store's catalogue download
    /// service, as `catalog_downloads` would have made it, so a removal
    /// through `update_catalogs` reaches a directly constructed service.
    /// `OnceLock` takes the first install only: a bench installs its
    /// service once per store.
    #[cfg(any(test, feature = "test-support"))]
    pub fn install_catalog_downloads(&self, service: std::sync::Arc<crate::opds::downloads::Downloads>) {
        let _ = self.services.catalog_downloads.set(service);
    }
    /// The shared login for `catalog` (by its id, address and credentials):
    /// its fetch threads and the download thread answer challenges on this
    /// one [`Auth`](crate::opds::client::Auth), so a scheme learned by one
    /// is remembered by the others. An edit to the address or credentials
    /// rebuilds it; until a login is remembered it is anonymous in effect.
    pub fn catalog_auth(&self, catalog: &Catalog) -> std::sync::Arc<crate::opds::client::Auth> {
        let mut auths = self.catalog_auths.lock_unpoisoned();
        let built = (catalog.url.clone(), catalog.username.clone(), catalog.password.clone());
        match auths.get(&catalog.id) {
            Some((url, username, password, auth)) if (url, username, password) == (&built.0, &built.1, &built.2) => {
                auth.clone()
            }
            _ => {
                let auth = std::sync::Arc::new(crate::opds::client::Auth::for_catalog(catalog));
                auths.insert(catalog.id.clone(), (built.0, built.1, built.2, auth.clone()));
                auth
            }
        }
    }
    pub fn online(&self) -> &std::sync::Arc<crate::online::Service> {
        self.services
            .online
            .get_or_init(|| crate::online::Service::new(self.host().network(), self.config().online.clone()))
    }
    /// Progress sync.
    pub fn sync(&self) -> &std::sync::Arc<crate::sync::service::Service> {
        self.services.sync.get_or_init(|| {
            let host = self.host();
            host.refresh_config();
            let newest = host.newest_wins();
            crate::sync::service::Service::new(self.worker_clone(), host.network(), host.login_saver(), newest)
        })
    }
    /// Progress sync if it has started: Settings reads its status without
    /// starting it.
    pub fn sync_started(&self) -> Option<&std::sync::Arc<crate::sync::service::Service>> {
        self.services.sync.get()
    }
    /// Syncs through `service` instead of the configured server.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_sync(&mut self, service: std::sync::Arc<crate::sync::service::Service>) {
        self.services.sync = std::sync::Arc::new(std::sync::OnceLock::from(service));
    }
    /// Looks things up through `service` instead of the internet.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_online(&mut self, service: std::sync::Arc<crate::online::Service>) {
        self.services.online = std::sync::Arc::new(std::sync::OnceLock::from(service));
    }
    /// Notes that the web app wrote into Verso's live data (`*.json`,
    /// `books`, `annotations`): see `live_data_edited`.
    pub fn note_live_data_edit(&self) {
        if !self.live_data_edited.swap(true, std::sync::atomic::Ordering::SeqCst) {
            log::info!("Verso's data was edited through the web app; it applies after a restart");
        }
    }
    /// True once the web app wrote into Verso's live data, until Verso
    /// starts again: Wi-Fi transfer offers Restart to apply and keeps its
    /// Books tab read-only.
    pub fn live_data_edited(&self) -> bool {
        self.live_data_edited.load(std::sync::atomic::Ordering::SeqCst)
    }
    /// Restart to apply: from now on nothing under the data folder is
    /// written, by this store, its clones or anything else that saves there
    /// (`atomic_bytes`). Verso is leaving so that it reads hand-edited data
    /// again, and its saves on the way out (screens, the library worker,
    /// the navigation and position writers, the dictionary service) would
    /// overwrite the edits. Never undone: the process exits.
    pub fn freeze(&self) {
        log::info!("not saving anything more in {}: restarting to apply edits", self.paths.data.display());
        atomic::freeze(self.paths.data.clone());
    }
    /// Whether `freeze` stopped saving: writes under the data folder are
    /// skipped (`atomic_bytes` returns `Ok`), so a writer that tells the
    /// reader "saved" checks this first.
    pub fn frozen(&self) -> bool {
        atomic::frozen(&self.paths.data)
    }
    /// The folders and storage calls the app gave.
    pub fn paths(&self) -> &CorePaths {
        &self.paths
    }
    /// Verso's data folder (`/mnt/us/verso/data` on the Kindle).
    pub fn root(&self) -> PathBuf {
        self.paths.data.clone()
    }
    pub fn wordforms_dir(&self) -> PathBuf {
        self.paths.wordforms.clone()
    }
    pub fn library_folders(&self) -> Vec<PathBuf> {
        self.config().library_folders.clone()
    }
    /// A store on a test's own folder, without an app's settings (`NoApp`).
    #[cfg(any(test, feature = "test-support"))]
    pub fn at(root: PathBuf) -> Self {
        let paths = test_paths(root);
        let config = CoreConfig {
            library_folders: paths.library_folders.clone(),
            text_files: Default::default(),
            show_store_books: true,
            allow_audio: false,
            stretch_covers: false,
            catalog_folder: None,
            progress_sync: Default::default(),
            storyteller_sync: None,
            online: Default::default(),
        };
        Self::new(std::sync::Arc::new(paths), SharedConfig::new(config), Some(std::sync::Arc::new(NoApp)))
    }
    fn book_path(&self, id: &str) -> PathBuf {
        self.paths.data.join("books").join(format!("{id}.json"))
    }
}
/// The app behind a test's store: the desktop's network, always connected,
/// and nothing to save with.
#[cfg(any(test, feature = "test-support"))]
struct NoApp;
#[cfg(any(test, feature = "test-support"))]
impl crate::network::Network for NoApp {
    fn link(&self) -> Result<crate::network::Link> {
        Ok(crate::network::Link::Connected)
    }
    fn auto_hold(&self, _: &'static str) -> Option<crate::network::Hold> {
        None
    }
}
#[cfg(any(test, feature = "test-support"))]
impl Host for NoApp {
    fn network(&self) -> std::sync::Arc<dyn crate::network::Network> {
        std::sync::Arc::new(Self)
    }
    fn keep_awake(&self) -> crate::device::KeepAwake {
        Box::new(|| None)
    }
    fn login_saver(&self) -> Box<dyn Fn(crate::sync::config::ReadestLogin) -> bool + Send> {
        Box::new(|_| false)
    }
    fn refresh_config(&self) {}
}
/// A test's own folders under `root`, with the repository's fonts and engine
/// data, and storage calls that always succeed.
#[cfg(any(test, feature = "test-support"))]
pub fn test_paths(root: PathBuf) -> CorePaths {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    CorePaths {
        storage: None,
        storage_alias: None,
        app_folders: &[],
        store_books: None,
        imports: None,
        library_folders: vec![root.join("documents")],
        wordforms: root.join("wordforms"),
        dictionary_downloads: root.join("dictionary-downloads"),
        engine_data: repo.join("third_party/crengine/cr3gui/data"),
        cache: root.join("cache"),
        font_dirs: vec![
            repo.join("assets/fonts"),
            repo.join("assets/fonts/sim-scripts"),
            repo.join("assets/font-packs/scripts"),
            "/usr/share/fonts/liberation-serif-fonts".into(),
            "/usr/share/fonts/liberation-mono-fonts".into(),
        ],
        font_files: Vec::new(),
        font_face: "Literata".into(),
        fallback_face: None,
        font_packs: None,
        koreader: None,
        space_margin: crate::download::SPACE_MARGIN,
        data: root,
        sync_storage: |_| Ok(()),
        free_space: |_| Ok(1 << 40),
    }
}
/// Proof that `Store::lock_books` is held.
pub(crate) struct BookWrite {
    _guard: std::sync::MutexGuard<'static, ()>,
}
/// A read index with its paths normalized. Older desktop defaults included
/// `crates/verso/../..`; normalizing cached paths too means a spelling change
/// in the scan roots can't be mistaken for a move or replacement.
fn normalized(mut index: LibraryIndex) -> LibraryIndex {
    for folder in &mut index.empty_folders {
        *folder = normalize(folder);
    }
    for book in &mut index.books {
        book.path = normalize(&book.path);
        if book.annotation_id.is_empty() {
            book.annotation_id = book.id.clone();
        }
    }
    index
}
fn log_cached_index(index: &LibraryIndex, started: std::time::Instant) {
    log::info!("startup stage: cached index books={} elapsed_us={}", index.books.len(), started.elapsed().as_micros());
}
pub fn book_id(path: &Path) -> Result<String> {
    book_id_with_size(path, std::fs::metadata(path)?.len())
}
pub fn book_id_with_size(path: &Path, size: u64) -> Result<String> {
    let mut hash = 0xcbf29ce484222325u64;
    let name = path.file_name().context("book has no filename")?.as_encoded_bytes();
    for &b in name.iter().chain([0].iter()).chain(size.to_le_bytes().iter()) {
        hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
    }
    Ok(format!("{hash:016x}"))
}

impl BookState {
    pub fn presented(&mut self, p: &position::Presented, fresh_open: bool) {
        let old = self.reading_info.take().filter(|_| self.position == p.position);
        self.reading_info = match (p.reading_info.clone(), old) {
            (Some(new), Some(old)) => Some(Box::new(new.or(&old))),
            (new, old) => new.or(old),
        };
        if !p.untouched {
            self.read_at = None;
        } else if fresh_open && self.read_at.is_none() {
            // Before `last_opened` moves to this open.
            self.read_at = Some(self.text_at());
        }
        self.position = p.position.clone();
        self.page = p.page;
        self.progress = p.progress;
        self.raw_progress = p.raw_progress.filter(|&raw| raw != p.progress);
        if let Some(sections) = &p.hidden_sections {
            self.hidden_sections = sections.clone();
        }
        self.last_opened = p.at;
        if let Some(audio) = &mut self.audio {
            audio.text_at = None;
        }
        if p.speed.is_some() {
            self.reading_speed = p.speed;
        }
        self.fixed_offset = p.fixed_offset.filter(|o| o.valid());
        // Finished is sticky: opening a finished book to look something up
        // keeps it.
        if fresh_open {
            self.hidden_from_continue = false;
        }
    }
    /// Raw text progress for `known_progress`, falling back to `progress` when
    /// nothing was hidden (including files written before `raw_progress`).
    pub fn raw_progress(&self) -> u32 {
        self.raw_progress.unwrap_or(self.progress)
    }
    /// Marks the book finished or unfinished at `now`, ending any re-read and
    /// clearing *did not finish*. False when nothing changed.
    pub fn mark_finished(&mut self, finished: bool, now: u64) -> bool {
        if self.finished == finished && !self.rereading && !self.did_not_finish {
            return false;
        }
        self.finished = finished;
        self.did_not_finish = false;
        self.status_at = now;
        self.rereading = false;
        true
    }
    /// Takes back `finish` alone: the book is unfinished at `now`, or goes on
    /// being re-read since its earlier finish. False, changing nothing, when
    /// the status changed after that finish.
    pub fn take_back_finish(&mut self, finish: &FinishUndo, now: u64) -> bool {
        if !self.done() || self.status_at != finish.finished_at {
            return false;
        }
        match finish.reread_since {
            Some(since) => {
                self.rereading = true;
                self.status_at = since;
                true
            }
            None => self.mark_finished(false, now),
        }
    }
    /// Marks the book did not finish (or clears it) at `now`. Mutually
    /// exclusive with `finished`, and clears any Home pin. False when nothing changed.
    pub fn mark_did_not_finish(&mut self, did_not_finish: bool, now: u64) -> bool {
        if self.did_not_finish == did_not_finish && (!did_not_finish || (!self.finished && self.pinned_at == 0)) {
            return false;
        }
        self.did_not_finish = did_not_finish;
        if did_not_finish {
            self.finished = false;
            self.rereading = false;
            self.pinned_at = 0;
        }
        self.status_at = now;
        true
    }
    /// Whether the book is pinned to Home's Recent books row. Matches
    /// `home::Entry::is_pinned`: a stale pin on a hidden or did-not-finish
    /// book doesn't count.
    pub fn pinned(&self) -> bool {
        self.pinned_at > 0 && !self.did_not_finish && !self.hidden_from_continue
    }
    /// Whether the book belongs in Continue reading: it has a place, isn't
    /// hidden or did-not-finish, and is unfinished or being re-read.
    pub fn continues(&self) -> bool {
        self.has_place() && !self.hidden_from_continue && !self.did_not_finish && (!self.finished || self.rereading)
    }
    /// Finished and not being re-read: the solid 100% bar.
    pub fn done(&self) -> bool {
        self.finished && !self.rereading
    }
    /// The fields a menu action may change, without the reading position.
    pub fn status_fields(&self) -> StatusFields {
        StatusFields {
            finished: self.finished,
            status_at: self.status_at,
            rereading: self.rereading,
            did_not_finish: self.did_not_finish,
            hidden_from_continue: self.hidden_from_continue,
            pinned_at: self.pinned_at,
        }
    }
    /// Restores only the groups a menu action changed and whose current
    /// values still equal what the action left. Finished, its date, re-reading
    /// and did-not-finish are one group; a newer pin or hide is kept too.
    /// False when nothing changed.
    pub fn restore_after_action(&mut self, before: StatusFields, after: StatusFields) -> bool {
        let current = self.status_fields();
        let mut next = current;
        let same_status = |a: &StatusFields, b: &StatusFields| {
            a.finished == b.finished
                && a.status_at == b.status_at
                && a.rereading == b.rereading
                && a.did_not_finish == b.did_not_finish
        };
        if !same_status(&before, &after) && same_status(&current, &after) {
            next.finished = before.finished;
            next.status_at = before.status_at;
            next.rereading = before.rereading;
            next.did_not_finish = before.did_not_finish;
        }
        if before.pinned_at != after.pinned_at && current.pinned_at == after.pinned_at {
            next.pinned_at = before.pinned_at;
        }
        if before.hidden_from_continue != after.hidden_from_continue
            && current.hidden_from_continue == after.hidden_from_continue
        {
            next.hidden_from_continue = before.hidden_from_continue;
        }
        if next == current {
            return false;
        }
        self.restore_status_fields(next)
    }
    /// Restores exactly the captured status fields, keeping the position and
    /// every other field. False when they were already equal.
    pub fn restore_status_fields(&mut self, fields: StatusFields) -> bool {
        let current = self.status_fields();
        if current == fields {
            return false;
        }
        self.finished = fields.finished;
        self.status_at = fields.status_at;
        self.rereading = fields.rereading;
        self.did_not_finish = fields.did_not_finish;
        self.hidden_from_continue = fields.hidden_from_continue;
        self.pinned_at = fields.pinned_at;
        true
    }
    /// Pins the book at `at` and clears any hide-from-Home flag. Already
    /// pinned books keep their place and order.
    pub fn pin(&mut self, at: u64) -> bool {
        if self.did_not_finish || (self.pinned() && !self.hidden_from_continue) {
            return false;
        }
        self.pinned_at = at;
        self.hidden_from_continue = false;
        true
    }
    /// Clears the pin, keeping status and visibility. False when not pinned.
    pub fn unpin(&mut self) -> bool {
        if self.pinned_at == 0 {
            return false;
        }
        self.pinned_at = 0;
        true
    }
    /// Hides the book from Home and clears its pin.
    pub fn hide_from_home(&mut self) -> bool {
        if self.hidden_from_continue && self.pinned_at == 0 {
            return false;
        }
        self.hidden_from_continue = true;
        self.pinned_at = 0;
        true
    }
    /// Shows a hidden book on Home again; a cleared pin isn't restored.
    pub fn show_on_home(&mut self) -> bool {
        if !self.hidden_from_continue {
            return false;
        }
        self.hidden_from_continue = false;
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_data_folder_with_settings_or_a_book_record_was_used_before() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let used = || super::installed_before(dir.path());
        std::fs::create_dir(dir.path().join("books"))?;
        assert!(!used()?, "an empty books folder is no record");
        for name in ["books/a.json", "settings.json", "settings.json.bad"] {
            std::fs::write(dir.path().join(name), "{}")?;
            assert!(used()?, "{name}");
            std::fs::remove_file(dir.path().join(name))?;
        }
        Ok(())
    }
    use super::*;
    #[test]
    fn koreader_seen_and_pdf_view_round_trip_and_are_left_out_when_unset() -> Result<()> {
        let plain = serde_json::to_string(&BookState::default())?;
        assert!(!plain.contains("koreader") && !plain.contains("pdf") && !plain.contains("reading_mark"), "{plain}");
        // Files written before PDFs load without a view.
        let old: BookState = serde_json::from_str(r#"{"position":"/body/p[1]","page":3}"#)?;
        assert_eq!((old.page, old.pdf, old.reading_mark), (3, None, None));
        let view = crate::document::pdf::PdfView { contrast: 2, ..Default::default() };
        let state = BookState { pdf: Some(view.clone()), ..Default::default() };
        let restored: BookState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!(restored.pdf, Some(view));
        // Panels round-trips, and only when on: a build without the field
        // ignores it and keeps the book's place (and an old file without it
        // reads as off).
        let panels = crate::document::pdf::PdfView { panels: true, ..Default::default() };
        let json = serde_json::to_string(&BookState { pdf: Some(panels.clone()), ..Default::default() })?;
        assert!(json.contains("\"panels\":true"), "{json}");
        let restored: BookState = serde_json::from_str(&json)?;
        assert_eq!(restored.pdf, Some(panels));
        let old_json = json.replace(",\"panels\":true", "");
        let old: BookState = serde_json::from_str(&old_json)?;
        assert_eq!(old.pdf.as_ref().map(|v| v.panels), Some(false));
        // Direction round-trips when set, and is absent (reads as from
        // ComicInfo) when unset; a build without the field ignores it.
        let rtl = crate::document::pdf::PdfView {
            direction: Some(crate::library::PageProgression::Rtl),
            ..Default::default()
        };
        let json = serde_json::to_string(&BookState { pdf: Some(rtl.clone()), ..Default::default() })?;
        assert!(json.contains("\"direction\":\"rtl\""), "{json}");
        let restored: BookState = serde_json::from_str(&json)?;
        assert_eq!(restored.pdf, Some(rtl));
        let plain = serde_json::to_string(&BookState {
            pdf: Some(crate::document::pdf::PdfView::default()),
            ..Default::default()
        })?;
        assert!(!plain.contains("direction"), "{plain}");
        let old: BookState = serde_json::from_str(&plain)?;
        assert_eq!(old.pdf.as_ref().unwrap().direction, None);
        // An unknown direction or crop mode (a newer build's value) reads as
        // None without failing the whole file.
        let future: BookState = serde_json::from_str(
            r#"{"page":3,"finished":true,"pdf":{"view":"page","crop":true,"direction":"sideways","crop_mode":"smart","contrast":0,"boxes":null}}"#,
        )?;
        assert_eq!(future.page, 3);
        assert!(future.finished);
        assert_eq!(future.pdf.as_ref().unwrap().direction, None);
        assert_eq!(future.pdf.as_ref().unwrap().crop_mode, None);
        assert_eq!(future.pdf.as_ref().unwrap().effective_crop_mode(), crate::document::pdf::CropMode::Auto);
        // Phone fixed-page fields stay omitted by default and round-trip when set.
        assert!(!plain.contains("crop_mode") && !plain.contains("manual_crop"));
        assert!(!plain.contains("contrast_percent") && !plain.contains("invert") && !plain.contains("customized"));
        let phone = crate::document::pdf::PdfView {
            crop_mode: Some(crate::document::pdf::CropMode::Manual),
            manual_crop: Some(crate::document::pdf::ManualCrop { left: 6, top: 8, right: 4, bottom: 10 }),
            contrast_percent: Some(140),
            invert: true,
            customized: true,
            ..Default::default()
        };
        let phone_json = serde_json::to_string(&BookState { pdf: Some(phone.clone()), ..Default::default() })?;
        let phone_restored: BookState = serde_json::from_str(&phone_json)?;
        assert_eq!(phone_restored.pdf, Some(phone));
        // A build without the field reads the same file the same way.
        #[derive(serde::Deserialize, PartialEq, Debug)]
        struct OldPdfView {
            #[serde(default)]
            view: crate::document::pdf::View,
            #[serde(default)]
            crop: bool,
            #[serde(default)]
            contrast: i32,
        }
        let value: serde_json::Value = serde_json::from_str(&json)?;
        let old_view: OldPdfView = serde_json::from_value(value["pdf"].clone())?;
        assert_eq!(old_view, OldPdfView { view: crate::document::pdf::View::Page, crop: true, contrast: 0 });
        let seen = crate::koreader::Seen { modified: 1763800000, position: Position("/body/p[3]".into()) };
        let state = BookState { koreader_seen: Some(seen.clone()), ..Default::default() };
        let restored: BookState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!(restored.koreader_seen, Some(seen));
        let mark = ReadingMark {
            side: MarginSide::Left,
            y_bp: 4250,
            page_position: Position("/body/p[5]".into()),
            anchor: Some(TextRange {
                start: Position("/body/p[5]/text().10".into()),
                end: Position("/body/p[5]/text().15".into()),
            }),
        };
        let state = BookState { reading_mark: Some(mark.clone()), ..Default::default() };
        let restored: BookState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!(restored.reading_mark, Some(mark));
        // A malformed mark is dropped without losing the place.
        let bad: BookState = serde_json::from_str(r#"{"page":3,"reading_mark":{"side":"top","y_bp":-1}}"#)?;
        assert_eq!((bad.page, bad.reading_mark), (3, None));
        // So are malformed Home details; ones from another version keep what they have.
        let bad: BookState = serde_json::from_str(r#"{"page":3,"reading_info":{"left":"x"}}"#)?;
        assert_eq!((bad.page, bad.reading_info), (3, None));
        let partial: BookState = serde_json::from_str(r#"{"reading_info":{"left":2,"later":true}}"#)?;
        assert_eq!(partial.reading_info.map(|i| i.left), Some(2));
        // A phone's record has no details, a Kindle's no offset: each reads whole.
        let phone: BookState = serde_json::from_str(r#"{"page":3,"fixed_offset":{"x":0.0,"y":0.5}}"#)?;
        assert_eq!((phone.reading_info.is_none(), phone.fixed_offset), (true, Some(FixedOffset { x: 0.0, y: 0.5 })));
        assert!(!serde_json::to_string(&phone)?.contains("reading_info"));
        Ok(())
    }
    #[test]
    fn home_details_survive_a_reopen_at_the_same_place_only() {
        use crate::reader::reading_info::ReadingInfo;
        let full = ReadingInfo { left: 3, chapter_minutes: Some(4), book_minutes: Some(50), ..Default::default() };
        let early = ReadingInfo { left: 5, ..Default::default() };
        let after = |info: Option<&ReadingInfo>, at: &str| {
            let mut state = BookState {
                position: Position("/a".into()),
                reading_info: Some(Box::new(full.clone())),
                fixed_offset: Some(FixedOffset { x: 0.0, y: 0.25 }),
                ..Default::default()
            };
            let p = position::Presented {
                reading_info: info.cloned().map(Box::new),
                position: Position(at.into()),
                page: 4,
                progress: 4200,
                raw_progress: None,
                hidden_sections: None,
                speed: None,
                // A phone's pan within the same page is the same place.
                fixed_offset: Some(FixedOffset { x: 0.0, y: 0.5 }),
                untouched: false,
                at: 10,
            };
            state.presented(&p, true);
            assert_eq!(state.fixed_offset, p.fixed_offset);
            state.reading_info.map(|i| (i.left, i.book_minutes))
        };
        assert_eq!(after(Some(&early), "/a"), Some((5, Some(50))), "before the text map");
        assert_eq!(after(None, "/a"), Some((3, Some(50))), "before the Contents");
        assert_eq!(after(Some(&early), "/b"), Some((5, None)), "another page");
        assert_eq!(after(None, "/b"), None);
    }
    #[test]
    fn old_book_state_reads_as_raw_progress_and_writes_nothing_new() -> Result<()> {
        let old: BookState = serde_json::from_str(r#"{"position":"/body/p[1]","page":3,"progress":4200}"#)?;
        assert_eq!((old.hide_notes, old.raw_progress, old.raw_progress()), (None, None, 4200));
        assert!(old.hidden_sections.is_empty());
        let json = serde_json::to_string(&old)?;
        assert!(
            !json.contains("hide_notes") && !json.contains("raw_progress") && !json.contains("hidden_sections"),
            "{json}"
        );

        // Equal raw_progress is omitted; differing raw_progress is saved and read back.
        let mut state = old;
        state.presented(
            &position::Presented {
                reading_info: None,
                position: Position("/body/p[2]".into()),
                page: 4,
                progress: 4200,
                raw_progress: Some(4200),
                hidden_sections: None,
                speed: None,
                fixed_offset: None,
                untouched: false,
                at: 10,
            },
            false,
        );
        assert_eq!(state.raw_progress, None);
        assert!(!serde_json::to_string(&state)?.contains("raw_progress"));

        state.presented(
            &position::Presented {
                reading_info: None,
                position: Position("/body/p[2]".into()),
                page: 4,
                progress: 5000,
                raw_progress: Some(4000),
                hidden_sections: None,
                speed: None,
                fixed_offset: None,
                untouched: false,
                at: 11,
            },
            false,
        );
        state.hide_notes = Some(true);
        state.hidden_sections = vec![HiddenSection { position: "/body/DocFragment[9]".into(), level: 2 }];
        let round_trip: BookState = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!((round_trip.progress, round_trip.raw_progress, round_trip.raw_progress()), (5000, Some(4000), 4000));
        assert_eq!((round_trip.hide_notes, round_trip.hidden_sections), (Some(true), state.hidden_sections));

        // A bad list or item reads as nothing rather than failing the file.
        let mixed: BookState = serde_json::from_str(
            r#"{"page":3,"hidden_sections":["/body/p[1]",{"position":"/body/p[2]","level":1},{"level":"x"}]}"#,
        )?;
        assert_eq!(
            (mixed.page, mixed.hidden_sections),
            (3, vec![HiddenSection { position: "/body/p[2]".into(), level: 1 }])
        );
        let bad: BookState = serde_json::from_str(r#"{"page":3,"hidden_sections":"/body/p[1]"}"#)?;
        assert_eq!((bad.page, bad.hidden_sections), (3, vec![]));
        Ok(())
    }
    #[test]
    fn book_removals_are_synced_once_per_batch() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        for id in ["a", "b", "c"] {
            store.save_book(id, &BookState::default())?;
        }
        let before = removal_sync_count();
        store.remove_books(["a", "b", "missing"])?;
        assert_eq!(removal_sync_count() - before, 1);
        let exists = |id: &str| dir.path().join(format!("books/{id}.json")).exists();
        assert_eq!((exists("a"), exists("b"), exists("c")), (false, false, true));
        store.remove_book("a")?;
        assert_eq!(removal_sync_count() - before, 1, "nothing removed, nothing to sync");
        Ok(())
    }
    #[test]
    fn book_edits_set_aside_invalid_records_and_stop_at_unreadable_ones() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        std::fs::create_dir_all(dir.path().join("books"))?;
        assert!(store.book_to_edit("missing")?.position.0.is_empty());
        std::fs::write(dir.path().join("books/bad.json"), "{not json")?;
        assert!(store.book_to_edit("bad")?.position.0.is_empty());
        assert_eq!(std::fs::read(dir.path().join("books/bad.json.bad"))?, b"{not json");
        // Not a passing failure to read as a new book, and overwrite.
        std::fs::create_dir(dir.path().join("books/locked.json"))?;
        assert!(store.book_to_edit("locked").is_err());
        Ok(())
    }
    #[test]
    fn records_survive_interrupted_writes_removed_folders_and_moves() -> Result<()> {
        let root = std::env::temp_dir().join(format!("verso-store-{}", std::process::id()));
        std::fs::create_dir_all(&root)?;
        let store = Store::at(root.join("data"));
        let s = BookState {
            position: Position("/body/p[5]/text().23".into()),
            page: 6,
            progress: 3210,
            last_opened: 42,
            ..BookState::default()
        };
        store.save_book("abc", &s)?;
        // Saves remember the folder; one removed since is made again.
        std::fs::remove_dir_all(store.book_path("abc").parent().unwrap())?;
        store.save_book("abc", &s)?;
        std::fs::write(store.book_path("abc").with_extension("json.tmp"), b"{broken")?;
        assert_eq!(store.book("abc").position, s.position);
        assert_eq!(store.book("absent").progress, 0);
        let a = root.join("a.epub");
        std::fs::write(&a, b"book")?;
        let id = book_id(&a)?;
        std::fs::create_dir_all(root.join("moved"))?;
        let b = root.join("moved/a.epub");
        std::fs::rename(&a, &b)?;
        assert_eq!(id, book_id(&b)?);
        std::fs::write(&b, b"different edition")?;
        assert_ne!(id, book_id(&b)?);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn save_books_batches_cleans_up_tmp_files_and_uses_single_file_path_for_one() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let books_dir = dir.path().join("books");
        let tmp_files = || -> Vec<String> {
            std::fs::read_dir(&books_dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|name| name.ends_with(".tmp"))
                .collect()
        };
        let state = |pos: &str| BookState { position: Position(pos.into()), ..Default::default() };

        // Empty batch does nothing.
        let before_syncs = batch_sync_count();
        assert_eq!(store.save_books(&[], &mut |_, _| {}).0, 0);
        assert_eq!((batch_sync_count(), store.book_saves(), store.bulk_saves()), (before_syncs, 0, 0));

        // Single-file batch uses f.sync_all() rather than sync_batch_data().
        let (written, err) = store.save_books(&[("solo".into(), state("/solo"))], &mut |_, _| {});
        assert_eq!((written, err.is_none()), (1, true));
        assert_eq!(batch_sync_count(), before_syncs, "single file must not trigger a batch sync");
        assert_eq!(store.book("solo").position.0, "/solo");
        assert!(tmp_files().is_empty());

        // Multi-file batch uses one batch sync and recovers if the cached folder was removed.
        std::fs::remove_dir_all(&books_dir)?;
        let (written, err) = store.save_books(
            &[("a".into(), state("/a")), ("b".into(), state("/b")), ("c".into(), state("/c"))],
            &mut |_, _| {},
        );
        assert_eq!((written, err.is_none()), (3, true));
        assert_eq!(batch_sync_count(), before_syncs + 1);
        assert_eq!((store.book("a").position.0.as_str(), store.book("c").position.0.as_str()), ("/a", "/c"));
        assert!(tmp_files().is_empty());

        // Phase 1 (.tmp create) failure writes nothing and cleans up earlier .tmp files.
        let blocked_tmp = books_dir.join("p1.json.tmp");
        std::fs::create_dir(&blocked_tmp)?;
        let (written, err) = store.save_books(
            &[("p0".into(), state("/p0")), ("p1".into(), state("/p1")), ("p2".into(), state("/p2"))],
            &mut |_, _| {},
        );
        assert_eq!(written, 0);
        assert!(err.unwrap().to_string().contains("p1"));
        assert!(store.book("p0").position.0.is_empty());
        assert!(!books_dir.join("p0.json.tmp").exists(), "staged .tmp removed");
        std::fs::remove_dir(&blocked_tmp)?;

        // Phase 3 (mid-batch rename) failure stops at first error and removes all unrenamed .tmp files.
        let blocked_dst = books_dir.join("m1.json");
        std::fs::create_dir_all(blocked_dst.join("in-the-way"))?;
        let (written, err) = store.save_books(
            &[("m0".into(), state("/m0")), ("m1".into(), state("/m1")), ("m2".into(), state("/m2"))],
            &mut |_, _| {},
        );
        assert_eq!(written, 1);
        assert!(err.unwrap().to_string().contains("m1"));
        assert_eq!(store.book("m0").position.0, "/m0");
        assert!(store.book("m2").position.0.is_empty(), "stopped on first rename failure");
        assert!(tmp_files().is_empty(), "unrenamed .tmp files removed");
        std::fs::remove_dir_all(&blocked_dst)?;

        // Retrying the remaining entries succeeds.
        let (written, err) =
            store.save_books(&[("m1".into(), state("/m1")), ("m2".into(), state("/m2"))], &mut |_, _| {});
        assert_eq!((written, err.is_none()), (2, true));
        assert_eq!((store.book("m1").position.0.as_str(), store.book("m2").position.0.as_str()), ("/m1", "/m2"));
        assert!(tmp_files().is_empty());
        Ok(())
    }

    #[test]
    fn unfinishing_skips_books_with_no_state() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        store.save_book("saved", &BookState { finished: true, ..Default::default() })?;
        let ids: Vec<String> = ["missing-1", "saved", "missing-2", "missing-3"].map(str::to_owned).into();
        let before = BOOK_EDIT_READS.with(std::cell::Cell::get);
        let (changed, err) = store.set_finished(&ids, false, store.book_saves(), &|_| None);
        assert!(err.is_none());
        assert_eq!(BOOK_EDIT_READS.with(std::cell::Cell::get) - before, 1, "only saved book read");
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].0, "saved");
        assert!(!changed[0].1.finished);
        Ok(())
    }

    #[test]
    fn actions_and_undo_do_not_recreate_a_book_removed_after_the_request() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        store.save_book("gone", &BookState::default())?;
        store.save_book("kept", &BookState::default())?;
        let since = store.book_saves();
        store.remove_books(["gone"])?;
        let path = dir.path().join("books/gone.json");
        let pin = BookEditRequest { id: "gone", edit: BookEdit::Pinned { pinned: true, at: 10 }, book: None };
        let (outcomes, error) = store.edit_books_since(&[pin], since, &|_| None);
        assert!(error.is_none() && outcomes.is_empty());
        assert!(!path.exists(), "an action during a delete must not write the state back");
        let before = StatusFields::default();
        let after = StatusFields { pinned_at: 10, ..Default::default() };
        let restore = BookEditRequest { id: "gone", edit: BookEdit::Restore { before, after }, book: None };
        let (outcomes, error) = store.edit_books_since(&[restore], since, &|_| None);
        assert!(error.is_none() && outcomes.is_empty());
        assert!(!path.exists(), "undo during a delete must not write the state back");
        let (changed, error) = store.set_finished(&["gone".into(), "kept".into()], true, since, &|_| None);
        assert!(error.is_none());
        assert_eq!(changed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["kept"]);
        assert!(!path.exists(), "a batch queued before a delete must not write the state back");
        Ok(())
    }

    #[test]
    fn undo_restores_only_changed_fields_still_equal_to_the_action() {
        let state = BookState { pinned_at: 0, ..Default::default() };
        let before = state.status_fields();
        let mut pinned = state;
        assert!(pinned.pin(10));
        let after = pinned.status_fields();
        assert!(pinned.mark_finished(true, 1234));
        assert!(pinned.restore_after_action(before, after));
        let restored = pinned.status_fields();
        assert_eq!((restored.pinned_at, restored.finished, restored.status_at), (0, true, 1234));
        // A newer finish is one group: a re-read change keeps the whole group.
        let before = StatusFields::default();
        let mut finished = BookState::default();
        assert!(finished.mark_finished(true, 100));
        let after = finished.status_fields();
        finished.rereading = true;
        assert!(!finished.restore_after_action(before, after));
        assert!(finished.finished && finished.rereading && finished.status_at == 100);
    }

    #[test]
    fn worker_clones_hold_no_services_and_share_everything_else() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let same = |a: &Services, b: &Services| {
            use std::sync::Arc;
            [
                Arc::ptr_eq(&a.dictionary_downloads, &b.dictionary_downloads),
                Arc::ptr_eq(&a.catalog_downloads, &b.catalog_downloads),
                Arc::ptr_eq(&a.dictionary, &b.dictionary),
                Arc::ptr_eq(&a.online, &b.online),
                Arc::ptr_eq(&a.sync, &b.sync),
                Arc::ptr_eq(&a.library_worker, &b.library_worker),
            ]
        };
        assert_eq!(same(&store.clone().services, &store.services), [true; 6]);
        let worker = store.worker_clone();
        assert_eq!(same(&worker.services, &store.services), [false; 6]);
        assert!(worker.services.host.is_none());
        assert!(std::sync::Arc::ptr_eq(&worker.space, &store.space));
        assert!(std::sync::Arc::ptr_eq(&worker.book_saves, &store.book_saves));
        let catalog = store.catalog_context();
        assert_eq!(same(&catalog.services, &store.services), [false, false, false, false, false, true]);
        assert!(catalog.services.host.is_none());
    }
}
