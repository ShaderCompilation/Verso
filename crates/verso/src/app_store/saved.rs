//! The saved settings: `settings.json`, cached and written by one writer at a
//! time. They hold no `Store`, so the app's services and the library
//! worker's sleep work can keep them.
use super::settings::{Settings, normalize_settings, read_settings};
use super::{core_config, unread_settings};
use anyhow::Result;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use verso_core::config::SharedConfig;
use verso_core::lock::MutexExt;
use verso_core::paths::CorePaths;
use verso_core::store::{atomic, installed_before};
use verso_core::sync::config::ReadestLogin;

/// [`read_settings`] normalized. A new install's values are saved at once: the
/// first book record would otherwise make the next start read the older ones.
fn read_and_keep(path: &Path) -> Result<Settings> {
    let new = matches!(installed_before(path.parent().unwrap_or(path)), Ok(false));
    let settings = normalize_settings(read_settings(path)?);
    if new && let Err(e) = atomic(path, &settings) {
        log::warn!("saving a new install's settings: {e:#}");
    }
    Ok(settings)
}

pub struct SavedSettings {
    paths: Arc<CorePaths>,
    /// What the core's code and workers read of the settings, pushed here on
    /// every load and save (`cache_settings`).
    config: SharedConfig,
    /// The normalized settings, populated on first read and updated on every
    /// save so repeated lookups avoid FUSE reads and JSON parses.
    cache: Mutex<Option<Settings>>,
    /// Serializes `settings.json` writes (shared `.tmp` file) and
    /// read-modify-write updates so concurrent writers never clobber each other.
    write: Mutex<()>,
    /// Counts saves, so screens can notice a change without rereading the file.
    saves: AtomicU64,
}

impl SavedSettings {
    /// Reads the settings, so the core's configuration holds the saved values
    /// before any worker can start.
    pub(super) fn load(paths: Arc<CorePaths>) -> Self {
        let read = read_and_keep(&paths.data.join("settings.json"));
        let (settings, cached) = match read {
            Ok(s) => (s.clone(), Some(s)),
            Err(e) => (unread_settings(&e), None),
        };
        Self {
            config: SharedConfig::new(core_config(&paths, &settings)),
            paths,
            cache: Mutex::new(cached),
            write: Default::default(),
            saves: Default::default(),
        }
    }
    /// The configuration the core's store shares.
    pub(super) fn config(&self) -> SharedConfig {
        self.config.clone()
    }
    /// The defaults while `settings.json` can't be read (see `read_settings`);
    /// they aren't cached, so the next call reads it again.
    pub fn get(&self) -> Settings {
        self.to_edit().unwrap_or_else(|e| unread_settings(&e))
    }
    /// Reads settings that couldn't be read before.
    pub(super) fn retry_unread(&self) {
        if self.cache.lock_unpoisoned().is_none() {
            self.get();
        }
    }
    /// The interface language, without cloning all the settings.
    pub(super) fn l10n(&self) -> crate::i18n::L10n {
        if let Some(cached) = self.cache.lock_unpoisoned().as_ref() {
            return crate::i18n::locale(&cached.language);
        }
        crate::i18n::locale(&self.get().language)
    }
    /// The one place settings become current: caches them and pushes what the
    /// core reads of them. Every load and save comes through here, and the
    /// cache's lock keeps both in the same order.
    fn cache_settings(&self, cache: &mut Option<Settings>, settings: Settings) {
        self.config.set(core_config(&self.paths, &settings));
        *cache = Some(settings);
    }
    /// The settings to change and save, or why they can't be read.
    fn to_edit(&self) -> Result<Settings> {
        let mut slot = self.cache.lock_unpoisoned();
        if let Some(cached) = slot.as_ref() {
            return Ok(cached.clone());
        }
        let s = read_and_keep(&self.paths.data.join("settings.json"))?;
        self.cache_settings(&mut slot, s.clone());
        Ok(s)
    }
    /// See `Store::save_settings`.
    #[cfg(test)]
    pub(super) fn save(&self, s: &Settings) -> Result<()> {
        let _guard = self.write.lock_unpoisoned();
        self.write_locked(s).map(|_| ())
    }
    /// See `Store::update_settings`.
    pub(super) fn update(&self, edit: impl FnOnce(&mut Settings)) -> Result<(u64, u64)> {
        let _guard = self.write.lock_unpoisoned();
        let mut settings = self.to_edit()?;
        edit(&mut settings);
        self.write_locked(&settings)
    }
    /// Writes the normalized settings, the same ones it caches.
    fn write_locked(&self, s: &Settings) -> Result<(u64, u64)> {
        let s = normalize_settings(s.clone());
        atomic(&self.paths.data.join("settings.json"), &s)?;
        self.cache_settings(&mut self.cache.lock_unpoisoned(), s);
        let before = self.saves.fetch_add(1, Ordering::Release);
        Ok((before, before + 1))
    }
    pub(super) fn saves(&self) -> u64 {
        self.saves.load(Ordering::Acquire)
    }
    /// Saves Readest's login, or clears it when it is empty, for the sync
    /// service: serialized with the UI's settings writes, so a stale copy never
    /// overwrites other edits. Call it off the UI thread. False when it
    /// couldn't be saved.
    pub(super) fn save_readest_login(&self, login: ReadestLogin) -> bool {
        match self.update(|settings| settings.progress_sync.readest = login) {
            Ok(_) => true,
            Err(e) => {
                log::error!("saving the Readest login: {e:#}");
                false
            }
        }
    }
}
