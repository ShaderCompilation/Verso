//! The phone app object: folders, the core store and its services, phone
//! network and settings.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use verso_core::device::KeepAwake;
use verso_core::download::SPACE_MARGIN;
use verso_core::host::Host;
use verso_core::library::collections::normalize;
use verso_core::lock::MutexExt;
use verso_core::network::{Hold, Link, Network};
use verso_core::paths::CorePaths;
use verso_core::store::Store;
use verso_core::sync::config::ReadestLogin;
use verso_core::sync::service::{Job as SyncJob, Trigger};

use crate::bridge::{self, Waker};
use crate::credentials::{Credentials, SecretCipher, SecretStore};
use crate::dictionary::{Dictionary, DictionarySlot};
use crate::error::MobileError;
use crate::fonts::BookFont;
use crate::library::Library;
use crate::notes::{Notes, OpenReader};
use crate::online::Online;
use crate::reader::{BookThread, OpenBook, ReaderScreen, ReaderSession};
use crate::settings::{PhoneSettings, ReadingReset, SavedSettings, settings_error};
use crate::source::{BookSource, Links};
use crate::stats::Stats;
use crate::strings::Strings;
use crate::sync::ProgressSync;

/// The folders the Android app hands over on first open.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AppConfig {
    /// The app's `filesDir`.
    pub files_dir: String,
    /// The app's `cacheDir`.
    pub cache_dir: String,
}

/// Android connectivity as the core's network sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NetworkLink {
    Off,
    Connecting,
    Connected,
}

impl From<NetworkLink> for Link {
    fn from(link: NetworkLink) -> Self {
        match link {
            NetworkLink::Off => Link::Off,
            NetworkLink::Connecting => Link::Connecting,
            NetworkLink::Connected => Link::Connected,
        }
    }
}

impl From<Link> for NetworkLink {
    fn from(link: Link) -> Self {
        match link {
            Link::Off => NetworkLink::Off,
            Link::Connecting => NetworkLink::Connecting,
            Link::Connected => NetworkLink::Connected,
        }
    }
}

/// The phone's network: `link` comes from Android connectivity, and there is
/// no automatic hold (the phone leaves Wi-Fi to the system).
pub(crate) struct PhoneNetwork {
    link: AtomicU8,
}

impl PhoneNetwork {
    fn new() -> Self {
        Self { link: AtomicU8::new(NetworkLink::Off as u8) }
    }

    /// True when the network just came up.
    fn set(&self, link: NetworkLink) -> bool {
        let before = self.link.swap(link as u8, Ordering::AcqRel);
        link == NetworkLink::Connected && before != link as u8
    }

    /// The phone has no network, and none is coming up.
    pub(crate) fn is_off(&self) -> bool {
        self.get() == NetworkLink::Off
    }

    fn get(&self) -> NetworkLink {
        match self.link.load(Ordering::Acquire) {
            1 => NetworkLink::Connecting,
            2 => NetworkLink::Connected,
            _ => NetworkLink::Off,
        }
    }
}

impl Network for PhoneNetwork {
    fn link(&self) -> anyhow::Result<Link> {
        Ok(self.get().into())
    }

    fn auto_hold(&self, _reason: &'static str) -> Option<Hold> {
        None
    }
}

/// Android's fonts for scripts the bundled ones lack, added only by these exact
/// file names when present: scanning /system/fonts would let an OS update add
/// or remove fonts and change crengine's font hash, invalidating every cached
/// book layout.
const ANDROID_FONT_FILES: [&str; 6] = [
    "/system/fonts/NotoSansCJK-Regular.ttc",
    "/system/fonts/NotoSerifCJK-Regular.ttc",
    "/system/fonts/NotoNaskhArabic-Regular.ttf",
    "/system/fonts/NotoNaskhArabic-Bold.ttf",
    "/system/fonts/NotoSansHebrew-Regular.ttf",
    "/system/fonts/NotoSansHebrew-Bold.ttf",
];

/// The app's folder layout per §5: data in `files/verso`, books in
/// `files/books` as the only library root, dictionaries in
/// `files/dictionaries`, and the engine cache in `cache_dir`.
pub(crate) fn phone_paths(config: &AppConfig) -> Result<Arc<CorePaths>, MobileError> {
    let files = config.files_dir.trim();
    let cache = config.cache_dir.trim();
    if files.is_empty() || cache.is_empty() {
        return Err(MobileError::InvalidInput { message: "files_dir and cache_dir are required".into() });
    }
    let files = normalize(Path::new(files));
    let cache = normalize(Path::new(cache));
    let data = normalize(&files.join("verso"));
    let books = normalize(&files.join("books"));
    let dictionaries = normalize(&files.join("dictionaries"));
    let fonts = normalize(&data.join("fonts"));
    let user_fonts = normalize(&files.join("fonts"));
    let font_files = ANDROID_FONT_FILES.iter().map(PathBuf::from).filter(|path| path.is_file()).collect();
    Ok(Arc::new(CorePaths {
        storage: None,
        storage_alias: None,
        app_folders: &[],
        store_books: None,
        library_folders: vec![books],
        data: data.clone(),
        wordforms: data.join("wordforms"),
        dictionary_downloads: dictionaries,
        engine_data: data.join("cre"),
        cache,
        font_dirs: vec![fonts.clone(), user_fonts],
        font_files,
        font_face: crate::settings::DEFAULT_BOOK_FONT.into(),
        // Lora lacks most Greek letters. Try Literata before the CJK fonts.
        fallback_face: Some("Literata"),
        font_packs: Some(fonts),
        koreader: None,
        space_margin: SPACE_MARGIN,
        sync_storage,
        free_space: verso_core::download::free_space,
    }))
}

fn sync_storage(dir: &Path) -> io::Result<()> {
    std::fs::File::open(dir)?.sync_all()
}

struct AppHost {
    network: Arc<PhoneNetwork>,
    settings: Arc<SavedSettings>,
    secrets: Arc<OnceLock<Arc<SecretStore>>>,
}

impl Host for AppHost {
    fn network(&self) -> Arc<dyn Network> {
        self.network.clone()
    }

    fn keep_awake(&self) -> KeepAwake {
        Box::new(|| None)
    }

    fn login_saver(&self) -> Box<dyn Fn(ReadestLogin) -> bool + Send> {
        let secrets = self.secrets.clone();
        Box::new(move |login| secrets.get().is_some_and(|secrets| secrets.save_readest_login(login)))
    }

    fn newest_wins(&self) -> bool {
        true
    }

    fn refresh_config(&self) {
        self.settings.retry_unread();
    }
}

/// The phone app, opened once for the process and holding the core store and
/// its services.
#[derive(uniffi::Object)]
pub struct App {
    pub(crate) store: Store,
    pub(crate) paths: Arc<CorePaths>,
    network: Arc<PhoneNetwork>,
    pub(crate) links: Arc<Links>,
    settings: Arc<SavedSettings>,
    /// Set by `open_credentials`; shared with progress sync's login saver.
    secrets: Arc<OnceLock<Arc<SecretStore>>>,
    pub(crate) waker: Arc<dyn Waker>,
    library: Mutex<Option<Arc<Library>>>,
    dictionary: DictionarySlot,
    stats: Mutex<Option<Arc<Stats>>>,
    notes: Mutex<Option<Arc<Notes>>>,
    online: Mutex<Option<Arc<Online>>>,
    sync: Mutex<Option<Arc<ProgressSync>>>,
    /// The reader session last opened, for Notes' edits to its book.
    reader: OpenReader,
    /// The book thread, started with the first book and kept: crengine is
    /// one per process.
    pub(crate) book_thread: Mutex<Option<Arc<BookThread>>>,
    /// Android calls this phone low on memory.
    low_ram: AtomicBool,
    /// The id of the book open in a reader session.
    open_book: Arc<Mutex<Option<String>>>,
    closed: AtomicBool,
}

#[uniffi::export]
impl App {
    #[uniffi::constructor]
    pub fn new(config: AppConfig, waker: Arc<dyn Waker>) -> Result<Arc<Self>, MobileError> {
        bridge::call("App::new", || Self::open(config, waker))
    }

    /// The phone settings, resolved and normalized. An error while the file
    /// can't be read, so the UI doesn't save the defaults over it.
    pub fn settings(&self) -> Result<PhoneSettings, MobileError> {
        self.guarded("App::settings", || Ok(PhoneSettings::from(&self.settings.read().map_err(settings_error)?)))
    }

    /// Changes the settings the bridge exposes, keeping unknown keys and
    /// progress sync's options, and returns the normalized result.
    pub fn update_settings(&self, settings: PhoneSettings) -> Result<PhoneSettings, MobileError> {
        self.guarded("App::update_settings", || {
            self.settings.update(|file| file.apply(&settings)).map_err(settings_error)?;
            let saved = self.settings.get();
            if let Some(library) = self.library.lock_unpoisoned().as_ref() {
                library.set_stretch_covers(saved.stretch_covers);
            }
            Ok(PhoneSettings::from(&saved))
        })
    }

    /// Counts settings saves, so Kotlin's UI can notice changes.
    pub fn settings_saves(&self) -> Result<u64, MobileError> {
        self.guarded("App::settings_saves", || Ok(self.settings.saves()))
    }

    /// Resets the reading settings (Text, paper, brightness, Page layout and
    /// the reader's turn and screen choices) to the fresh-install defaults in
    /// one save. Returns what Undo needs; app appearance, language, library,
    /// sync and goal settings and a book's own choices stay.
    pub fn reset_reading_settings(&self) -> Result<ReadingReset, MobileError> {
        self.guarded("App::reset_reading_settings", || self.settings.reset_reading().map_err(settings_error))
    }

    /// Undoes a reset: restores only the fields it changed whose current value
    /// nothing has changed since. True when anything was restored.
    pub fn undo_reading_reset(&self, reset: ReadingReset) -> Result<bool, MobileError> {
        self.guarded("App::undo_reading_reset", || self.settings.undo_reading(&reset).map_err(settings_error))
    }

    /// The registered book fonts the app can list for a book in `language`
    /// (None: no book open), sorted by name. Android lists its CJK families
    /// only for a book in that script, plus the font in use; every font still
    /// registers for books. Asks the book thread to start registering fonts
    /// when they aren't loaded yet, without waiting for the engine on this
    /// call; the list arrives on a later call.
    pub fn available_fonts(&self, language: Option<String>) -> Result<Vec<BookFont>, MobileError> {
        self.guarded("App::available_fonts", || {
            let thread = self.font_thread();
            let faces = thread.fonts();
            if faces.is_empty() {
                thread.load_fonts();
            }
            let language = language.as_deref().unwrap_or("");
            let current = self.settings.get().typography.font;
            Ok(crate::fonts::android_fonts(&faces, language, &current))
        })
    }

    /// Android's connectivity changed: the core sees it from the next `link()`.
    pub fn set_network_link(&self, link: NetworkLink) -> Result<(), MobileError> {
        self.guarded("App::set_network_link", || {
            if !self.network.set(link) {
                return Ok(());
            }
            // The open book is checked before anything is sent: sending first
            // would go over a position another device left meanwhile.
            let service = self.store.sync();
            service.send(SyncJob::Reconnected);
            let reader = self.reader.lock_unpoisoned().upgrade();
            if let Some(reader) = reader
                && let Err(e) = reader.reconnected()
            {
                log::warn!("checking the open book after a reconnect: {e}");
            }
            for job in [
                SyncJob::Flush { trigger: Trigger::Joined, battery: None },
                SyncJob::CheckBooks { trigger: Trigger::Joined, battery: None },
            ] {
                service.send(job);
            }
            Ok(())
        })
    }

    pub fn network_link(&self) -> Result<NetworkLink, MobileError> {
        self.guarded("App::network_link", || Ok(self.network.get()))
    }

    /// Where linked books are opened from, or `None` to let go of it.
    pub fn set_book_source(&self, source: Option<Arc<dyn BookSource>>) -> Result<(), MobileError> {
        self.guarded("App::set_book_source", || {
            self.links.install(source).map_err(|e| MobileError::Io { message: e.to_string() })
        })
    }

    /// The saved secrets, kept in `dir` (Android's `noBackupFilesDir`) and
    /// sealed by `cipher`. Call it once after opening the app, and again only
    /// after `WorkerGone`, which keeps the first `dir` and `cipher`. Until
    /// the secrets have loaded, sync reads as signed out.
    pub fn open_credentials(
        &self,
        dir: String,
        cipher: Arc<dyn SecretCipher>,
    ) -> Result<Arc<Credentials>, MobileError> {
        self.guarded("App::open_credentials", || {
            if dir.trim().is_empty() {
                return Err(MobileError::InvalidInput { message: "the secrets folder is required".into() });
            }
            let store = self
                .secrets
                .get_or_init(|| Arc::new(SecretStore::new(PathBuf::from(dir), cipher, self.settings.clone())));
            Credentials::open(store.clone(), self.waker.clone())
        })
    }

    /// Interface strings in the saved language.
    pub fn strings(&self) -> Result<Arc<Strings>, MobileError> {
        self.guarded("App::strings", || Ok(Strings::new(self.settings.get().language)))
    }

    /// The library object for this app: one per `App`, never replaced.
    pub fn library(&self) -> Result<Arc<Library>, MobileError> {
        self.guarded("App::library", || {
            let mut slot = self.library.lock_unpoisoned();
            if let Some(library) = slot.as_ref() {
                return Ok(library.clone());
            }
            let library =
                Library::open(self.store.clone(), self.paths.clone(), self.waker.clone(), self.links.clone())?;
            *slot = Some(library.clone());
            Ok(library)
        })
    }

    /// The dictionary object for this app: one per `App`, created lazily and
    /// reopened only after a panic or `WorkerGone` closed it.
    pub fn dictionary(&self) -> Result<Arc<Dictionary>, MobileError> {
        self.guarded("App::dictionary", || {
            let mut slot = self.dictionary.lock_unpoisoned();
            if let Some(dictionary) = slot.as_ref().filter(|dictionary| !dictionary.is_closed()) {
                return Ok(dictionary.clone());
            }
            let dictionary = Dictionary::open(
                self.store.clone(),
                app_version()?,
                verso_core::dictionary::downloads::Source::public(),
                self.waker.clone(),
            )?;
            if let Some(closed) = slot.replace(dictionary.clone()) {
                dictionary.take_over(&closed);
            }
            Ok(dictionary)
        })
    }

    /// The online lookups for this app: one per `App`, created lazily and
    /// reopened only after a panic closed it. Making it sends nothing.
    pub fn online(&self) -> Result<Arc<Online>, MobileError> {
        self.guarded("App::online", || {
            let mut slot = self.online.lock_unpoisoned();
            if let Some(online) = slot.as_ref().filter(|online| !online.is_closed()) {
                return Ok(online.clone());
            }
            let online = Online::open(self.store.online().clone(), self.secrets.clone(), self.waker.clone());
            *slot = Some(online.clone());
            Ok(online)
        })
    }

    /// Progress sync for this app: one per `App`, created lazily and reopened
    /// only after a panic closed it. `NotReady` until `CredentialsEvent::Loaded`
    /// came, and after it while the saved logins can't be read: sync would
    /// take that for signed out.
    pub fn sync(&self) -> Result<Arc<ProgressSync>, MobileError> {
        self.guarded("App::sync", || {
            let mut slot = self.sync.lock_unpoisoned();
            if let Some(sync) = slot.as_ref().filter(|sync| !sync.is_closed()) {
                return Ok(sync.clone());
            }
            let secrets = self.secrets.get().filter(|secrets| secrets.is_known()).ok_or(MobileError::NotReady)?;
            let sync = ProgressSync::open(
                self.store.sync().clone(),
                self.store.worker_clone(),
                self.settings.clone(),
                secrets.clone(),
                self.network.clone(),
                self.waker.clone(),
            )?;
            *slot = Some(sync.clone());
            Ok(sync)
        })
    }

    /// The stats object for this app: one per `App`, created lazily and
    /// reopened only after a panic closed it.
    pub fn stats(&self) -> Result<Arc<Stats>, MobileError> {
        self.guarded("App::stats", || {
            let mut slot = self.stats.lock_unpoisoned();
            if let Some(stats) = slot.as_ref().filter(|stats| !stats.is_closed()) {
                return Ok(stats.clone());
            }
            let stats = Stats::open(self.store.clone(), self.settings.clone(), self.waker.clone())?;
            *slot = Some(stats.clone());
            Ok(stats)
        })
    }

    /// The Notes object for this app: one per `App`, created lazily (with
    /// the library) and reopened only after a panic closed it.
    pub fn notes(&self) -> Result<Arc<Notes>, MobileError> {
        let library = self.library()?;
        self.guarded("App::notes", || {
            let mut slot = self.notes.lock_unpoisoned();
            if let Some(notes) = slot.as_ref().filter(|notes| !notes.is_closed()) {
                return Ok(notes.clone());
            }
            let notes = Notes::open(self.store.clone(), library, self.reader.clone(), self.waker.clone())?;
            *slot = Some(notes.clone());
            Ok(notes)
        })
    }

    /// Whether Android calls this phone low on memory: books opened from now on
    /// keep less of a Continuous one drawn ahead.
    pub fn set_low_ram(&self, low: bool) {
        self.low_ram.store(low, Ordering::SeqCst);
    }

    /// Opens a library book for reading; its pages follow as the session's
    /// events. One book is open at a time (`ReaderOpen`): its place and
    /// highlights have one writer each, and the engine holds one book.
    /// After `close_book`, the next book can open once `Closed` arrived.
    pub fn open_reader(
        &self,
        book_id: String,
        screen: ReaderScreen,
        app_dark: bool,
    ) -> Result<Arc<ReaderSession>, MobileError> {
        self.guarded("App::open_reader", || {
            screen.check()?;
            let library = self.library.lock_unpoisoned().clone().ok_or(MobileError::NotReady)?;
            let index = library.worker().current_nowait().ok_or(MobileError::NotReady)?;
            let book = index.books.iter().find(|book| book.id == book_id && book.available).cloned();
            let book = book.ok_or(MobileError::UnknownBook { id: book_id })?;
            let hold = OpenBook::take(&self.open_book, library, &book.id)?;
            let thread = self.book_thread(screen);
            let session = ReaderSession::open(
                self.store.clone(),
                self.settings.clone(),
                thread,
                hold,
                book,
                screen,
                app_dark,
                self.waker.clone(),
                self.dictionary.clone(),
            )?;
            *self.reader.lock_unpoisoned() = Arc::downgrade(&session);
            Ok(session)
        })
    }
}

impl App {
    fn open(config: AppConfig, waker: Arc<dyn Waker>) -> Result<Arc<Self>, MobileError> {
        let paths = phone_paths(&config)?;
        create_dirs(&paths)?;
        crate::logging::init(&paths.data);
        let settings = Arc::new(SavedSettings::load(paths.clone()));
        let network = Arc::new(PhoneNetwork::new());
        let secrets = Arc::new(OnceLock::new());
        let host = Arc::new(AppHost { network: network.clone(), settings: settings.clone(), secrets: secrets.clone() });
        let store =
            Store::new(paths.clone(), settings.config(), Some(host)).with_color(verso_core::gfx::ColorMode::Color32);
        Ok(Arc::new(Self {
            store,
            links: Links::load(&paths.data),
            paths,
            network,
            settings,
            secrets,
            waker,
            library: Mutex::new(None),
            dictionary: Arc::new(Mutex::new(None)),
            stats: Mutex::new(None),
            notes: Mutex::new(None),
            online: Mutex::new(None),
            sync: Mutex::new(None),
            reader: Arc::default(),
            book_thread: Mutex::new(None),
            low_ram: AtomicBool::new(false),
            open_book: Arc::default(),
            closed: AtomicBool::new(false),
        }))
    }

    /// The running book thread, or a new one when there is none or it died.
    fn book_thread(&self, screen: ReaderScreen) -> Arc<BookThread> {
        let mut slot = self.book_thread.lock_unpoisoned();
        let thread = if let Some(thread) = slot.as_ref().filter(|thread| !thread.is_gone()) {
            thread.clone()
        } else {
            let thread =
                Arc::new(BookThread::start(self.paths.clone(), screen, bridge::core_waker(self.waker.clone())));
            slot.insert(thread).clone()
        };
        drop(slot);
        thread.configure(screen);
        thread.set_low_ram(self.low_ram.load(Ordering::SeqCst));
        thread
    }

    /// The running book thread, or one started only to load fonts.
    fn font_thread(&self) -> Arc<BookThread> {
        let mut slot = self.book_thread.lock_unpoisoned();
        if let Some(thread) = slot.as_ref().filter(|thread| !thread.is_gone()) {
            return thread.clone();
        }
        let thread = Arc::new(BookThread::start_fonts(self.paths.clone(), bridge::core_waker(self.waker.clone())));
        slot.insert(thread).clone()
    }

    fn guarded<T>(&self, what: &str, f: impl FnOnce() -> Result<T, MobileError>) -> Result<T, MobileError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(MobileError::Closed);
        }
        let result = bridge::call(what, f);
        if matches!(result, Err(MobileError::Panicked { .. })) {
            self.closed.store(true, Ordering::SeqCst);
        }
        result
    }

    #[cfg(test)]
    pub(crate) fn panic_for_test(&self) -> Result<(), MobileError> {
        self.guarded("App::panic_for_test", || panic!("test panic"))
    }
}

/// The app version the core's release and pack checks compare against.
pub(crate) fn app_version() -> Result<verso_update::Version, MobileError> {
    env!("CARGO_PKG_VERSION").parse().map_err(|e| MobileError::InvalidInput { message: format!("app version: {e}") })
}

fn create_dirs(paths: &CorePaths) -> Result<(), MobileError> {
    let mut dirs = vec![
        paths.data.clone(),
        paths.cache.clone(),
        paths.engine_data.clone(),
        paths.wordforms.clone(),
        paths.dictionary_downloads.clone(),
    ];
    dirs.extend(paths.library_folders.iter().cloned());
    dirs.extend(paths.font_dirs.iter().cloned());
    for dir in dirs {
        std::fs::create_dir_all(&dir)
            .map_err(|e| MobileError::Io { message: format!("creating {}: {e}", dir.display()) })?;
    }
    Ok(())
}
