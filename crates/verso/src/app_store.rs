//! The app's own store: the core's [`Store`](verso_core::store::Store), which it
//! derefs to, with the settings (`settings`, `saved`), what the device has and
//! shows, and the app's services (updates, Wi-Fi).
//!
//! Only app code names this type. The core's modules take `verso_core::store::Store`,
//! and their workers hold clones of that one, so they can't keep a handle of
//! the app's. A method here must not share its name with one of the core
//! store's (the deref would hide it), except `at`, `with_color` and
//! `with_store_books`, which make the app's store.
pub mod navigation;
mod saved;
mod settings;
use crate::library::sleep::Sleep;
pub use crate::platform::{DarkPictures, DarkRefresh, Orientation};
pub use crate::reader::TapZones;
use anyhow::Result;
pub use saved::SavedSettings;
#[allow(unused_imports)]
pub use settings::MAX_DAILY_GOAL_PAGES;
use settings::normalize_settings;
pub use settings::{
    AutoRotate, BookGroup, DRAWER_TILES, KeptLight, LayoutSlot, LibraryView, MAX_DAILY_GOAL_MINS, MAX_DRAWER_TILES,
    MIN_MARGIN_MM, PageLayouts, PrelayoutMode, ProgressStyle, Settings, SleepBackground, SleepFit, SleepOrder,
    SleepShow, UiFont, fix_drawer_tiles,
};
#[cfg(test)]
pub(crate) use settings::{DEFAULT_PAGE_FLASH, LEGACY_DRAWER_TILES};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use verso_core::config::{CoreConfig, SharedConfig};
use verso_core::device::{AwakeGuard, KeepAwake};
use verso_core::host::Host;
use verso_core::library::collections::{Navigation, distinct_roots, normalize};
use verso_core::lock::MutexExt;
use verso_core::network::Network;
pub use verso_core::online::translate::Provider as TranslateProvider;
use verso_core::paths::CorePaths;
use verso_core::store::{atomic, read};
use verso_core::sync::config::ReadestLogin;

#[derive(Clone)]
pub struct Store {
    /// First, so the core's services end before the app's that they use.
    core: verso_core::store::Store,
    services: Arc<Services>,
    /// The user's sleep pictures and their prepared copies.
    sleep_pictures: PathBuf,
    sleep_cache: PathBuf,
    /// The language `l10n` gives instead of the saved one (`with_l10n`).
    l10n_override: Option<crate::i18n::L10n>,
    /// The panel's size held in portrait, which sleep pictures are prepared
    /// at; `(0, 0)` until the main loop sets it.
    panel: (u32, u32),
    /// The model as a value for the About page ("Paperwhite 2 (2013)"),
    /// plumbed from `platform.model()` at startup; empty off-device or when
    /// the backend doesn't say.
    model_name: String,
    /// The device has page-turn buttons, so Settings offers to swap them.
    page_buttons: bool,
    /// The device reports frame double-taps, so Settings offers them.
    frame_tap: bool,
    /// The panel has eclipse waveforms, so Settings offers dark mode's Updates row.
    eclipse_waveforms: bool,
    /// The device has a motion sensor, so Settings and the drawer offer
    /// Auto-rotate.
    accelerometer: bool,
    /// The display can animate page turns, so Settings offers Page turn
    /// animation and the reader asks for it.
    page_animation: bool,
    /// The light's levels are kept in `Settings::light` (`DeviceModel::keeps_light`).
    keeps_light: bool,
    /// A Bluetooth reading found the radio (`App::sync_drawer`), so the
    /// Top Drawer editor lists its tile. Shared by every clone.
    bluetooth: Arc<std::sync::atomic::AtomicBool>,
    /// The startup reading found an ambient light sensor, so the Top Drawer
    /// shows its Auto button. Shared by every clone.
    light_sensor: Arc<std::sync::atomic::AtomicBool>,
    /// `Orientation::ALL` index of the way the screen is turned now, set by
    /// the main loop; out of range until then.
    shown: Arc<std::sync::atomic::AtomicU8>,
    /// The saved interface font's file couldn't be loaded, so the interface
    /// is in Inter; set by the app when it applies the setting.
    ui_font_failed: Arc<std::sync::atomic::AtomicBool>,
    /// Book fonts registered by `verso-book`, attached by `main` (`with_fonts`).
    /// `None` outer means no book thread is attached (tests); `None` inner means
    /// registration is still running.
    fonts: Option<verso_core::document::thread::SharedFonts>,
}
/// What the app's store and the core's services share. It holds no `Store`:
/// the core store keeps it as its [`Host`].
struct Services {
    settings: Arc<SavedSettings>,
    paths: Arc<CorePaths>,
    /// The update check, shared by startup and Settings; made on first use.
    updates: OnceLock<Arc<crate::update::Updates>>,
    /// Every Wi-Fi switch, made on first use.
    wifi: OnceLock<Arc<crate::platform::wifi::Keeper>>,
}
impl Services {
    fn updates(&self) -> Arc<crate::update::Updates> {
        self.updates
            .get_or_init(|| {
                let paths = crate::update::Paths::for_device(&self.paths.data);
                let source = crate::update::Source::configured();
                Arc::new(crate::update::Updates::new(paths, source, self.wifi()))
            })
            .clone()
    }
    fn wifi(&self) -> Arc<crate::platform::wifi::Keeper> {
        self.wifi
            .get_or_init(|| {
                let radio = Arc::new(crate::platform::wifi::DeviceRadio);
                let marker = crate::platform::storage::paths().temp.join(crate::platform::wifi::RESTORE_MARKER);
                let keeper = crate::platform::wifi::Keeper::new(radio, self.settings.get().wifi_auto);
                let mut keeper = keeper.with_restore_marker(marker);
                let protocol = verso_update::launcher::protocol();
                if !crate::platform::wifi::auto_available(protocol) {
                    log::info!("Wi-Fi: no Automatic mode under launcher protocol {protocol}");
                    keeper = keeper.without_auto();
                }
                Arc::new(keeper)
            })
            .clone()
    }
}
impl Host for Services {
    fn network(&self) -> Arc<dyn Network> {
        self.wifi()
    }
    fn keep_awake(&self) -> KeepAwake {
        let updates = self.updates();
        Box::new(move || Some(AwakeGuard::new(updates.hold_awake())))
    }
    fn login_saver(&self) -> Box<dyn Fn(ReadestLogin) -> bool + Send> {
        let settings = self.settings.clone();
        Box::new(move |login| settings.save_readest_login(login))
    }
    fn refresh_config(&self) {
        self.settings.retry_unread();
    }
}
impl std::ops::Deref for Store {
    type Target = verso_core::store::Store;
    fn deref(&self) -> &Self::Target {
        &self.core
    }
}
impl Store {
    /// A store on `paths`, with the folders of the user's sleep pictures and
    /// of their prepared copies.
    ///
    /// Reads the settings, so the core's configuration holds the saved values
    /// before any worker can start.
    pub fn new(paths: CorePaths, sleep_pictures: PathBuf, sleep_cache: PathBuf) -> Self {
        let paths = Arc::new(paths);
        let settings = Arc::new(SavedSettings::load(paths.clone()));
        let config = settings.config();
        let services = Arc::new(Services {
            settings,
            paths: paths.clone(),
            updates: Default::default(),
            wifi: Default::default(),
        });
        Self {
            core: verso_core::store::Store::new(paths, config, Some(services.clone())),
            services,
            sleep_pictures,
            sleep_cache,
            l10n_override: None,
            panel: (0, 0),
            model_name: String::new(),
            page_buttons: false,
            frame_tap: false,
            eclipse_waveforms: false,
            accelerometer: false,
            page_animation: false,
            keeps_light: false,
            bluetooth: Default::default(),
            light_sensor: Default::default(),
            shown: Arc::new(u8::MAX.into()),
            ui_font_failed: Default::default(),
            fonts: None,
        }
    }
    /// A core store for reading the library and the books' records beside a
    /// running Verso. It leaves `settings.json` alone (reading an invalid one
    /// sets it aside), so its configuration is the defaults.
    pub fn records_only(paths: CorePaths) -> verso_core::store::Store {
        let config = core_config(&paths, &normalize_settings(Settings::default()));
        verso_core::store::Store::new(Arc::new(paths), SharedConfig::new(config), None)
    }
    /// The core's store, for code that keeps one: `&store` is enough where
    /// it's only borrowed.
    pub fn core(&self) -> &verso_core::store::Store {
        &self.core
    }
    pub fn with_fonts(mut self, fonts: verso_core::document::thread::SharedFonts) -> Self {
        self.fonts = Some(fonts);
        self
    }
    /// The book fonts `verso-book` registered (empty before it finishes or in
    /// tests without a book thread).
    pub fn fonts(&self) -> Vec<verso_core::document::FontFace> {
        self.fonts.as_ref().and_then(|shared| shared.lock_unpoisoned().clone()).unwrap_or_default()
    }
    /// True while a book thread is attached and still registering fonts.
    pub fn fonts_pending(&self) -> bool {
        self.fonts.as_ref().is_some_and(|shared| shared.lock_unpoisoned().is_none())
    }
    pub fn with_color(self, color: verso_core::gfx::ColorMode) -> Self {
        Self { core: self.core.with_color(color), ..self }
    }
    /// This store on a device whose store keeps its books in `dir`, as a Kobo.
    #[cfg(test)]
    pub fn with_store_books(self, dir: impl AsRef<Path>) -> Self {
        Self { core: self.core.with_store_books(dir.as_ref()), ..self }
    }
    pub fn with_panel(mut self, portrait: (u32, u32)) -> Self {
        self.panel = portrait;
        self
    }
    /// The panel's size held in portrait; `(0, 0)` when unknown.
    pub fn panel(&self) -> (u32, u32) {
        self.panel
    }
    /// The model name for the About page, from `platform.model()`.
    pub fn with_model_name(mut self, model_name: String) -> Self {
        self.model_name = model_name;
        self
    }
    /// The model as a value field, or `None` when the backend didn't say
    /// (see `platform::sysinfo::display_model_name`).
    pub fn model_name(&self) -> Option<String> {
        crate::platform::sysinfo::display_model_name(&self.model_name)
    }
    pub fn with_page_buttons(mut self, page_buttons: bool) -> Self {
        self.page_buttons = page_buttons;
        self
    }
    pub fn has_page_buttons(&self) -> bool {
        self.page_buttons
    }
    pub fn with_frame_tap(mut self, frame_tap: bool) -> Self {
        self.frame_tap = frame_tap;
        self
    }
    pub fn has_frame_tap(&self) -> bool {
        self.frame_tap
    }
    pub fn with_eclipse_waveforms(mut self, eclipse_waveforms: bool) -> Self {
        self.eclipse_waveforms = eclipse_waveforms;
        self
    }
    pub fn has_eclipse_waveforms(&self) -> bool {
        self.eclipse_waveforms
    }
    pub fn with_keeps_light(mut self, keeps_light: bool) -> Self {
        self.keeps_light = keeps_light;
        self
    }
    pub fn keeps_light(&self) -> bool {
        self.keeps_light
    }
    pub fn with_accelerometer(mut self, accelerometer: bool) -> Self {
        self.accelerometer = accelerometer;
        self
    }
    pub fn has_accelerometer(&self) -> bool {
        self.accelerometer
    }
    pub fn with_page_animation(mut self, page_animation: bool) -> Self {
        self.page_animation = page_animation;
        self
    }
    pub fn has_page_animation(&self) -> bool {
        self.page_animation
    }
    pub fn set_has_bluetooth(&self) {
        self.bluetooth.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    /// Whether a reading this session found Bluetooth (`set_has_bluetooth`).
    pub fn has_bluetooth(&self) -> bool {
        self.bluetooth.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn set_has_light_sensor(&self) {
        self.light_sensor.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    /// Whether the startup reading found an ambient light sensor
    /// (`set_has_light_sensor`).
    pub fn has_light_sensor(&self) -> bool {
        self.light_sensor.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// The way the screen is turned now: where auto-rotate turned it, which
    /// isn't saved, or else the saved orientation.
    pub fn orientation(&self) -> Orientation {
        let shown = self.shown.load(std::sync::atomic::Ordering::Relaxed) as usize;
        Orientation::ALL.get(shown).copied().unwrap_or_else(|| self.settings().orientation)
    }
    pub fn set_orientation_shown(&self, orientation: Orientation) {
        let index = Orientation::ALL.iter().position(|&o| o == orientation).unwrap_or(0);
        self.shown.store(index as u8, std::sync::atomic::Ordering::Relaxed);
    }
    /// Whether the saved interface font failed to load (`set_ui_font_failed`).
    pub fn ui_font_failed(&self) -> bool {
        self.ui_font_failed.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn set_ui_font_failed(&self, failed: bool) {
        self.ui_font_failed.store(failed, std::sync::atomic::Ordering::Relaxed);
    }
    /// Returns the shared library worker, starting one if none is running.
    pub fn library_worker(&self, waker: verso_core::device::Waker) -> verso_core::library::worker::Worker {
        self.core.library_worker_with(waker, || Some(Box::new(Sleep::new(self))))
    }
    /// The saved settings on their own, for work that mustn't hold a store.
    pub fn saved_settings(&self) -> Arc<SavedSettings> {
        self.services.settings.clone()
    }
    /// The defaults while `settings.json` can't be read (see `read_settings`);
    /// they aren't cached, so the next call reads it again.
    pub fn settings(&self) -> Settings {
        self.services.settings.get()
    }
    /// Moves a saved choice of the old Atkinson Hyperlegible to its
    /// replacement (`Settings::replace_old_atkinson`). Call at startup,
    /// before anything reads the settings.
    pub fn replace_old_fonts(&self, dirs: impl FnOnce() -> Vec<PathBuf>) {
        let mut settings = self.settings();
        if !settings.uses_old_atkinson() {
            return;
        }
        settings.replace_old_atkinson(&dirs());
        if settings.uses_old_atkinson() {
            return;
        }
        let (font, ui_font) = (settings.typography.font, settings.ui_font);
        match self.update_settings(|s| (s.typography.font, s.ui_font) = (font, ui_font)) {
            Ok(_) => log::info!("Atkinson Hyperlegible is now Atkinson Hyperlegible Next"),
            Err(e) => log::error!("saving the replaced font: {e:#}"),
        }
    }
    /// Overwrites all settings. Tests only: elsewhere `update_settings`
    /// changes them, so concurrent edits of other fields aren't lost.
    #[cfg(test)]
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.services.settings.save(s)
    }
    /// Keeps the name the mDNS responder won (`verso-2` if another device
    /// had `verso`), so the Kindle is found by the same name next time.
    pub fn remember_hostname(&self, name: Option<&str>) {
        let Some(name) = name else { return };
        if self.settings().hostname == name {
            return;
        }
        if let Err(e) = self.update_settings(|s| s.hostname = name.to_owned()) {
            log::error!("saving the device name: {e:#}");
        }
    }
    /// Serialized read-modify-write of `settings.json`, returning the
    /// `(before, after)` `settings_saves` counters for this write.
    pub fn update_settings(&self, edit: impl FnOnce(&mut Settings)) -> Result<(u64, u64)> {
        self.services.settings.update(edit)
    }
    /// A clone whose `l10n` is `l10n` whatever the saved language, for
    /// building screens' text in another language (settings search indexes
    /// the English names too). Everything else is shared with `self`; the
    /// core's store knows no language, so a long-lived thread started
    /// through it still follows the saved one.
    pub fn with_l10n(&self, l10n: crate::i18n::L10n) -> Self {
        Self { l10n_override: Some(l10n), ..self.clone() }
    }
    /// Active UI localization bundle resolved from `Settings::language`.
    /// Called per row and per request, so it reads the cached language
    /// instead of cloning all the settings.
    pub fn l10n(&self) -> crate::i18n::L10n {
        self.l10n_override.unwrap_or_else(|| self.services.settings.l10n())
    }
    /// Changes whenever settings were saved; compare to notice edits.
    pub fn settings_saves(&self) -> u64 {
        self.services.settings.saves()
    }
    /// Lenient on purpose: a failed read opens Library at the top, and the
    /// next browse saves over it, as any move would.
    pub fn navigation(&self) -> Navigation {
        read(&self.paths().data.join("library-navigation.json")).unwrap_or_default()
    }
    pub fn save_navigation(&self, navigation: &Navigation) -> Result<()> {
        let started = std::time::Instant::now();
        let result = atomic(&self.paths().data.join("library-navigation.json"), navigation);
        log::debug!("navigation write: {:?}, ok={}", started.elapsed(), result.is_ok());
        result
    }
    /// The user's sleep pictures (`/mnt/us/verso/sleep`).
    pub fn sleep_dir(&self) -> PathBuf {
        self.sleep_pictures.clone()
    }
    /// Sleep pictures prepared for the screen, rebuildable
    /// (`/mnt/us/verso/cache/sleep`).
    pub fn sleep_cache_dir(&self) -> PathBuf {
        self.sleep_cache.clone()
    }
    pub fn updates(&self) -> Arc<crate::update::Updates> {
        self.services.updates()
    }
    /// The Wi-Fi keeper, in the mode the settings ask for.
    pub fn wifi(&self) -> Arc<crate::platform::wifi::Keeper> {
        self.services.wifi()
    }
    /// Syncs through `service` instead of the configured server.
    #[cfg(test)]
    pub fn with_sync(mut self, service: Arc<verso_core::sync::service::Service>) -> Self {
        self.core.set_sync(service);
        self
    }
    /// Looks things up through `service` instead of the internet.
    #[cfg(test)]
    pub fn with_online(mut self, service: Arc<verso_core::online::Service>) -> Self {
        self.core.set_online(service);
        self
    }
    /// The library roots a settings snapshot names, `VERSO_BOOKS` included,
    /// for a caller already holding the settings (so it is read once).
    pub fn folder_paths(&self, settings: &Settings) -> Vec<PathBuf> {
        folder_paths_with(self.paths(), settings, std::env::var_os("VERSO_BOOKS"))
    }
    /// `VERSO_BOOKS` replaces the saved folder list (for development).
    pub fn library_folders_overridden() -> bool {
        std::env::var_os("VERSO_BOOKS").is_some()
    }
    /// Saves the folder list edited in Settings.
    pub fn save_library_folders(&self, folders: Vec<PathBuf>) -> Result<()> {
        self.update_settings(|settings| {
            settings.library_folders = Some(folders);
            settings.library_folder = None;
        })
        .map(|_| ())
    }
    #[cfg(test)]
    pub fn at(root: PathBuf) -> Self {
        // Inside the test's own folder, not beside it: most tests root the
        // store directly in the temp folder, where folders beside it would
        // be shared between tests running side by side.
        let (pictures, cache) = (root.join("sleep"), root.join("cache").join("sleep"));
        Self::new(verso_core::store::test_paths(root), pictures, cache)
    }
}

/// Adds `folder` to `folders`, replacing folders inside it. None when it is
/// already part of the library (listed, or inside a listed folder).
pub fn with_folder(folders: &[PathBuf], folder: &Path) -> Option<Vec<PathBuf>> {
    let folder = normalize(folder);
    if folders.iter().any(|f| folder.starts_with(normalize(f))) {
        return None;
    }
    let mut result: Vec<_> = folders.iter().filter(|f| !normalize(f).starts_with(&folder)).cloned().collect();
    result.push(folder);
    Some(result)
}

/// Swaps the listed folder holding `folder` for `folder` itself, so a
/// library set to a wide folder (even the whole storage) can be narrowed.
/// None unless `folder` is strictly inside a listed folder.
pub fn narrowed_to(folders: &[PathBuf], folder: &Path) -> Option<Vec<PathBuf>> {
    let folder = normalize(folder);
    let outer = folders.iter().position(|f| {
        let f = normalize(f);
        folder != f && folder.starts_with(f)
    })?;
    let mut result = folders.to_vec();
    result[outer] = folder;
    Some(result)
}

/// The defaults, for settings that can't be read; logged once.
fn unread_settings(error: &anyhow::Error) -> Settings {
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        log::error!("reading settings, using the defaults: {error:#}");
    }
    normalize_settings(Settings::default())
}

/// What the core reads of `settings`.
fn core_config(paths: &CorePaths, settings: &Settings) -> CoreConfig {
    CoreConfig {
        library_folders: folder_paths_with(paths, settings, std::env::var_os("VERSO_BOOKS")),
        text_files: settings.text_files(),
        show_store_books: settings.show_store_books,
        // The e-readers have nothing to play audio with.
        allow_audio: false,
        stretch_covers: settings.stretch_covers,
        catalog_folder: settings.catalog_folder.clone(),
        progress_sync: settings.progress_sync.clone(),
        storyteller_sync: None,
        online: online_config(),
    }
}

/// Online lookup endpoints, with the development overrides (`VERSO_WIKIPEDIA_URL`,
/// `VERSO_TRANSLATE_URL`, `VERSO_DEEPL_URL`).
fn online_config() -> verso_core::config::OnlineConfig {
    let default = verso_core::config::OnlineConfig::default();
    let or = |name: &str, default: String| {
        std::env::var(name).ok().filter(|value| !value.trim().is_empty()).unwrap_or(default)
    };
    verso_core::config::OnlineConfig {
        wikipedia: or("VERSO_WIKIPEDIA_URL", default.wikipedia),
        translate: or("VERSO_TRANSLATE_URL", default.translate),
        deepl: std::env::var("VERSO_DEEPL_URL").ok().filter(|value| !value.trim().is_empty()).or(default.deepl),
    }
}

fn folder_paths_with(
    paths: &CorePaths,
    settings: &Settings,
    override_folders: Option<std::ffi::OsString>,
) -> Vec<PathBuf> {
    let folders = override_folders
        .map(|value| std::env::split_paths(&value).collect())
        .or_else(|| settings.library_folders.clone())
        .or_else(|| settings.library_folder.clone().map(|p| vec![p]))
        .unwrap_or_else(|| paths.library_folders.clone());
    let mut resolved = Vec::new();
    for folder in folders {
        let folder =
            if folder.is_relative() { std::env::current_dir().unwrap_or_default().join(folder) } else { folder };
        // Saved through KOReader's home folder as `/mnt/base-us/…` before
        // that was respelled: the same folder as `/mnt/us/…`.
        let folder = paths.on_storage(&folder);
        if !resolved.contains(&folder) {
            resolved.push(folder);
        }
    }
    distinct_roots(&resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use verso_core::document::typography::Typography;
    use verso_core::library::LibraryIndex;
    use verso_core::store::{BookState, test_paths};
    #[test]
    fn adding_folders_skips_covered_ones_and_absorbs_subfolders() {
        let folders = vec![PathBuf::from("/mnt/us/documents"), PathBuf::from("/mnt/us/books/Tolkien")];
        assert_eq!(with_folder(&folders, Path::new("/mnt/us/documents")), None);
        assert_eq!(with_folder(&folders, Path::new("/mnt/us/documents/Fiction")), None);
        assert_eq!(
            with_folder(&folders, Path::new("/mnt/us/books")),
            Some(vec![PathBuf::from("/mnt/us/documents"), PathBuf::from("/mnt/us/books")])
        );
        // A shared prefix that isn't a parent folder is a different folder.
        assert_eq!(with_folder(&folders, Path::new("/mnt/us/doc")).map(|f| f.len()), Some(3));
        // Narrowing swaps the folder holding it, and only a strict parent.
        assert_eq!(
            narrowed_to(&folders, Path::new("/mnt/us/documents/Fiction")),
            Some(vec![PathBuf::from("/mnt/us/documents/Fiction"), PathBuf::from("/mnt/us/books/Tolkien")])
        );
        assert_eq!(narrowed_to(&folders, Path::new("/mnt/us/documents")), None);
        assert_eq!(narrowed_to(&folders, Path::new("/mnt/us/books")), None);
    }
    #[test]
    fn freezing_stops_every_save_in_that_data_folder_only() -> Result<()> {
        let frozen = tempfile::tempdir()?;
        let other = tempfile::tempdir()?;
        let store = Store::at(frozen.path().to_path_buf());
        let elsewhere = Store::at(other.path().to_path_buf());
        store.save_book("kept", &BookState::default())?;
        assert!(!store.live_data_edited());
        store.clone().note_live_data_edit();
        assert!(store.live_data_edited(), "clones share it");
        store.clone().freeze();
        // Written when a new install's store opened.
        std::fs::remove_file(frozen.path().join("settings.json"))?;
        store.save_settings(&Settings::default())?;
        store.save_library(&LibraryIndex::default())?;
        store.save_navigation(&Navigation::default())?;
        store.save_book("new", &BookState::default())?;
        let (written, err) = store
            .save_books(&[("b1".into(), BookState::default()), ("b2".into(), BookState::default())], &mut |_, _| {});
        assert_eq!((written, err.is_none()), (2, true));
        store.remove_book("kept")?;
        store.save_dictionary_folders(&[])?;
        for name in [
            "settings.json",
            "library.json",
            "library-navigation.json",
            "books/new.json",
            "books/b1.json",
            "books/b2.json",
            "dictionary-folders.json",
        ] {
            assert!(!frozen.path().join(name).exists(), "{name} was written");
        }
        assert!(frozen.path().join("books/kept.json").exists(), "nor removed");
        elsewhere.save_settings(&Settings::default())?;
        assert!(other.path().join("settings.json").exists(), "another data folder still saves");
        assert!(!elsewhere.live_data_edited());
        Ok(())
    }
    #[test]
    fn settings_edits_set_aside_invalid_files_and_stop_at_unreadable_ones() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        store.save_settings(&Settings::default())?;
        assert_eq!(store.settings().typography, Typography::default());
        std::fs::remove_file(dir.path().join("settings.json"))?;
        // An unreadable file shows the defaults and isn't overwritten by
        // them; an invalid one is set aside.
        std::fs::create_dir(dir.path().join("settings.json"))?;
        let store = Store::at(dir.path().to_path_buf());
        assert_eq!(store.settings().page_flash, Settings::default().page_flash);
        assert!(store.update_settings(|s| s.page_flash = 3).is_err());
        assert!(dir.path().join("settings.json").is_dir());
        std::fs::remove_dir(dir.path().join("settings.json"))?;
        std::fs::write(dir.path().join("settings.json"), "[1]")?;
        // A store for records, opened beside a running Verso, leaves it.
        Store::records_only(test_paths(dir.path().to_path_buf())).book("some-book");
        assert!(!dir.path().join("settings.json.bad").exists());
        store.update_settings(|s| s.page_flash = 3)?;
        assert_eq!(std::fs::read(dir.path().join("settings.json.bad"))?, b"[1]");
        assert_eq!(store.settings().page_flash, 3);
        Ok(())
    }
    #[test]
    fn settings_are_cached_across_clones_and_updated_on_save() -> Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join("settings.json"), r#"{"page_flash":12,"hostname":"bad host!"}"#)?;
        let store = Store::at(dir.path().to_path_buf());
        let clone = store.clone();
        let initial = store.settings();
        assert_eq!(initial.page_flash, 12);
        assert_eq!(initial.hostname, verso_mdns::DEFAULT_LABEL);
        // External edits on disk are not re-read once cached.
        std::fs::write(dir.path().join("settings.json"), r#"{"page_flash":3}"#)?;
        assert_eq!(clone.settings().page_flash, 12);
        // Saving updates the cache across clones and normalizes the hostname.
        let updated = Settings { page_flash: 4, hostname: "still bad!".into(), ..initial };
        store.save_settings(&updated)?;
        let read_back = clone.settings();
        assert_eq!(read_back.page_flash, 4);
        assert_eq!(read_back.hostname, verso_mdns::DEFAULT_LABEL);
        // The file holds the normalized settings the cache does.
        store.update_settings(|s| s.text_files_min_kb = 100_001)?;
        let on_disk: Settings = serde_json::from_slice(&std::fs::read(dir.path().join("settings.json"))?)?;
        assert_eq!((on_disk.hostname.as_str(), on_disk.text_files_min_kb), (verso_mdns::DEFAULT_LABEL, 50));
        // A failed save leaves the cached settings untouched.
        std::fs::remove_file(dir.path().join("settings.json"))?;
        std::fs::create_dir_all(dir.path().join("settings.json"))?;
        let bad = Settings { page_flash: 99, ..read_back };
        assert!(store.save_settings(&bad).is_err());
        assert_eq!(clone.settings().page_flash, 4);
        Ok(())
    }
    /// The core's workers get the settings as configuration: their first job
    /// runs on the saved values, even when the file couldn't be read as Verso
    /// started, and a later save reaches a running one. (A running library
    /// worker is handed changes by the Library screen:
    /// `a_text_files_change_rescans`.)
    #[test]
    fn workers_start_on_the_saved_settings_and_follow_changes() -> Result<()> {
        use verso_core::sync::SyncError;
        use verso_core::sync::service::{Ask, Asker};
        let dir = tempfile::tempdir()?;
        let (data, books) = (dir.path().join("data"), dir.path().join("books"));
        std::fs::create_dir_all(&books)?;
        std::fs::write(books.join("novel.txt"), "Once upon a time. ".repeat(10_000))?;
        std::fs::write(books.join("notes.md"), "# Notes")?;
        std::fs::create_dir_all(data.join("settings.json"))?;
        let store = Store::at(data.clone());
        assert!(store.config().text_files.show, "the defaults stand in for settings that can't be read");
        std::fs::remove_dir(data.join("settings.json"))?;
        let saved = Settings {
            library_folders: Some(vec![books.clone()]),
            text_files: false,
            stretch_covers: true,
            ..Settings::default()
        };
        std::fs::write(data.join("settings.json"), serde_json::to_vec(&saved)?)?;

        let worker = store.library_worker(verso_core::device::Waker::new(|| {}));
        let started = std::time::Instant::now();
        while worker.scanned().is_none() {
            assert!(started.elapsed().as_secs() < 10, "the first pass ends");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(worker.scanned(), Some(vec![books]));
        let names: Vec<_> = worker.current().books.iter().map(|b| b.path.file_name().unwrap().to_owned()).collect();
        assert_eq!(names, ["notes.md"], "text files are off");
        assert!(!worker.set_stretch_covers(true), "stretched from the start");

        let service = store.sync().clone();
        let check = || {
            let id = service.ask(Asker::Settings, Ask::Check);
            service.wait_idle();
            service.answer(id)
        };
        assert_eq!(check(), Some(Err(SyncError::Off)));
        store.update_settings(|s| s.progress_sync.on = true)?;
        assert_eq!(check(), Some(Err(SyncError::NoLogin)), "the running service sees sync On");
        Ok(())
    }
    #[test]
    fn saving_the_login_uses_the_settings_writer_and_updates_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        store.update_settings(|s| s.page_flash = 2).unwrap();
        let saves = store.settings_saves();
        let login = ReadestLogin { username: "me@example.com".into(), key: "abc123".into(), key_id: "key-id".into() };
        assert!(store.saved_settings().save_readest_login(login.clone()));
        assert_eq!(store.settings_saves(), saves + 1);
        let settings = store.settings();
        assert_eq!(settings.progress_sync.readest, login);
        assert_eq!(settings.page_flash, 2, "a concurrent edit is kept");
        let disk: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.path().join("settings.json")).unwrap()).unwrap();
        assert_eq!(disk["progress_sync"]["readest"]["username"], "me@example.com");
        assert_eq!(disk["progress_sync"]["readest"]["key"], "abc123");
        assert_eq!(disk["progress_sync"]["readest"]["key_id"], "key-id");

        assert!(store.saved_settings().save_readest_login(ReadestLogin::default()));
        let settings = store.settings();
        assert_eq!(settings.progress_sync.readest, ReadestLogin::default());
        assert_eq!(settings.page_flash, 2, "clearing keeps other edits");
    }

    #[test]
    fn saving_settings_is_noticed_by_clones() -> Result<()> {
        let root = std::env::temp_dir().join(format!("verso-store-saves-{}", std::process::id()));
        let store = Store::at(root.clone());
        let other = store.clone();
        let before = other.settings_saves();
        store.save_library_folders(vec!["/books".into()])?;
        assert_ne!(other.settings_saves(), before);
        assert_eq!(other.settings().library_folders, Some(vec![PathBuf::from("/books")]));
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn concurrent_update_settings_never_corrupts_or_loses_fields() -> Result<()> {
        use verso_core::library::sort::Sort;
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let rounds = 20usize;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let key = "12345678-1234-1234-1234-1234567890ab:fx";

        let s1 = store.clone();
        let b1 = barrier.clone();
        let t1 = std::thread::spawn(move || {
            b1.wait();
            (0..rounds)
                .map(|i| {
                    let sort = if i + 1 == rounds { Sort::Series } else { Sort::ALL[i % Sort::ALL.len()] };
                    s1.update_settings(|s| s.library_sort = sort).unwrap()
                })
                .collect::<Vec<_>>()
        });
        let s2 = store.clone();
        let b2 = barrier.clone();
        let t2 = std::thread::spawn(move || {
            b2.wait();
            (0..rounds).map(|_| s2.update_settings(|s| s.page_flash += 1).unwrap()).collect::<Vec<_>>()
        });
        let s3 = store.clone();
        let b3 = barrier.clone();
        let t3 = std::thread::spawn(move || {
            b3.wait();
            (0..rounds)
                .map(|i| {
                    let provider = if i + 1 == rounds { TranslateProvider::DeepL } else { TranslateProvider::Google };
                    s3.update_settings(|s| {
                        s.translate_provider = provider;
                        s.deepl_api_key = Some(key.to_owned());
                    })
                    .unwrap()
                })
                .collect::<Vec<_>>()
        });

        let mut pairs = Vec::new();
        for t in [t1, t2, t3] {
            pairs.extend(t.join().unwrap());
        }
        assert_eq!(pairs.len(), rounds * 3);
        let mut befores: Vec<u64> = pairs
            .iter()
            .map(|&(before, after)| {
                assert_eq!(after, before + 1);
                before
            })
            .collect();
        befores.sort_unstable();
        assert_eq!(befores, (0..(rounds * 3) as u64).collect::<Vec<_>>());
        assert_eq!(store.settings_saves(), (rounds * 3) as u64);

        // Both cached and freshly read settings on disk preserve every thread's edits.
        for settings in [store.settings(), Store::at(dir.path().to_path_buf()).settings()] {
            assert_eq!(settings.library_sort, Sort::Series);
            assert_eq!(settings.page_flash, DEFAULT_PAGE_FLASH + rounds as u32);
            assert_eq!(settings.translate_provider, TranslateProvider::DeepL);
            assert_eq!(settings.deepl_api_key.as_deref(), Some(key));
        }
        Ok(())
    }
    #[test]
    fn folder_lists_preserve_spaces_and_override_legacy_settings() {
        let paths = test_paths("/data".into());
        let mut settings = Settings { library_folder: Some("/old".into()), ..Default::default() };
        assert_eq!(folder_paths_with(&paths, &settings, None), vec![PathBuf::from("/old")]);
        settings.library_folders =
            Some(vec!["/mnt/us/documents".into(), "/mnt/us/My Library".into(), "/mnt/us/My Library".into()]);
        assert_eq!(
            folder_paths_with(&paths, &settings, None),
            vec![PathBuf::from("/mnt/us/documents"), PathBuf::from("/mnt/us/My Library")]
        );
        assert_eq!(
            folder_paths_with(&paths, &settings, Some("/override one:/override two".into())),
            vec![PathBuf::from("/override one"), PathBuf::from("/override two")]
        );
    }
}
