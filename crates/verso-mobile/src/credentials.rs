//! The phone's secrets: the DeepL API key and progress sync's logins.
//!
//! `settings.json` is backed up, so they have a file of their own in a folder
//! that never is (Android's `noBackupFilesDir`). Rust reads and writes that
//! file and Kotlin's [`SecretCipher`] seals its bytes with a key that stays in
//! the Android Keystore. A file that is missing or lost for good (a restored
//! or new phone, a lost key, damage) means signed out, and the next save
//! replaces it. One that only failed to open for now is never replaced: changes
//! fail until it opens, or until it has failed on [`GIVE_UP_DAYS`] different
//! days with no success between, when it counts as lost.
//!
//! A login's username is saved with its key: one write replaces a whole login,
//! so a failed one leaves the old login working. The server's address and
//! preset stay in the settings.
//!
//! The Keystore and the disk are slow, so [`Credentials`] works on its own
//! thread and answers through `drain`. [`SecretStore`] is the blocking part,
//! which progress sync's thread also uses to save a Readest login. The UI
//! never gets a secret back, only which DeepL plan a saved key is for.

#[cfg(test)]
pub(crate) mod tests;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use verso_core::lock::MutexExt;
use verso_core::online::translate::{DeepLTier as CoreTier, KeyError, deepl_tier, parse_deepl_key};
use verso_core::store::atomic_bytes;
use verso_core::sync::config::{Config, ReadestLogin};

use crate::bridge::{self, Bridge, Waker};
use crate::error::MobileError;
use crate::jobs::JobWorker;
use crate::settings::SavedSettings;

const FILE_NAME: &str = "secrets.bin";
/// Notes the days the file couldn't be opened: how many, and the last one.
const FAILED_NAME: &str = "secrets.failed";
/// A passing Keystore error is over by another day, so one that comes back on
/// this many days won't end by itself.
const GIVE_UP_DAYS: u64 = 3;

/// Seals the secrets file with a key the platform keeps. Both calls may block
/// and come only from worker threads. The platform logs why one failed.
#[uniffi::export(rust, foreign)]
pub trait SecretCipher: Send + Sync {
    /// None when it failed. A key that is gone is made anew, but one that only
    /// fails is replaced just when `may_replace_key`: nothing worth keeping is
    /// sealed with it.
    fn encrypt(&self, plain: Vec<u8>, may_replace_key: bool) -> Option<Vec<u8>>;
    fn decrypt(&self, sealed: Vec<u8>) -> Unsealed;
}

/// What became of opening sealed bytes. No `Debug`, so it can't reach a log.
#[derive(uniffi::Enum)]
pub enum Unsealed {
    Opened {
        plain: Vec<u8>,
    },
    /// Never again: the key is gone, or the bytes aren't its own or damaged.
    Lost,
    /// The key may work another time.
    FailedForNow,
}

/// Everything in the secrets file. No `Debug`, so it can't reach a log.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Secrets {
    pub deepl_key: Option<String>,
    pub sync: SyncLogins,
}

/// Progress sync's logins: the login fields of the core's sync config.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SyncLogins {
    pub username: String,
    pub key: String,
    /// The server `key` is for ([`server_tag`]): it is never used for
    /// another one. Empty, from an older version: the one in the settings.
    pub server: String,
    pub readest: ReadestLogin,
}

/// The server a login typed under `config` belongs to.
pub(crate) fn server_tag(config: &Config) -> String {
    let address = if config.preset.fixed_address() { "" } else { &config.address };
    format!("{:?} {address}", config.preset)
}

impl SyncLogins {
    /// The username and key for `config`'s server, empty when they are for
    /// another.
    pub(crate) fn typed_for(&self, config: &Config) -> (String, String) {
        if self.server.is_empty() || self.server == server_tag(config) {
            (self.username.clone(), self.key.clone())
        } else {
            Default::default()
        }
    }
}

impl Secrets {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What is known of the secrets file.
#[derive(Clone, Copy, Default, PartialEq)]
enum Known {
    /// Not read yet, or it (or the old secrets in the settings) only failed
    /// for now. Nothing may overwrite it.
    #[default]
    No,
    /// Missing or lost for good, so a save may replace it. What is held can
    /// still be old secrets that couldn't be moved into it.
    NoFile,
    /// It has what is held.
    InStep,
}

#[derive(Default)]
struct Held {
    secrets: Secrets,
    known: Known,
}

/// What reading the file gave.
enum Stored {
    Opened(Secrets),
    Nothing,
    FailedForNow,
}

/// The secrets file and what it holds. Its calls block, except [`Self::get`].
pub(crate) struct SecretStore {
    path: PathBuf,
    cipher: Arc<dyn SecretCipher>,
    settings: Arc<SavedSettings>,
    held: Mutex<Held>,
    /// Held across a load or save; `held` only to look or swap.
    write: Mutex<()>,
    /// The open [`Credentials`]' events, for a load that something else asked for.
    events: Mutex<Option<Arc<Bridge<CredentialsEvent>>>>,
}

impl SecretStore {
    pub(crate) fn new(dir: PathBuf, cipher: Arc<dyn SecretCipher>, settings: Arc<SavedSettings>) -> Self {
        Self {
            path: dir.join(FILE_NAME),
            cipher,
            settings,
            held: Mutex::default(),
            write: Mutex::new(()),
            events: Mutex::default(),
        }
    }

    pub(crate) fn get(&self) -> Secrets {
        self.held.lock_unpoisoned().secrets.clone()
    }

    /// Whether the secrets were read, so signed out means signed out.
    pub(crate) fn is_known(&self) -> bool {
        self.held.lock_unpoisoned().known != Known::No
    }

    /// The saved DeepL key; the outer None while the secrets aren't known.
    pub(crate) fn deepl_key(&self) -> Option<Option<String>> {
        let held = self.held.lock_unpoisoned();
        (held.known != Known::No).then(|| held.secrets.deepl_key.clone())
    }

    /// The saved DeepL key's plan, for the UI.
    fn deepl(&self) -> Option<DeepLTier> {
        match self.deepl_key() {
            Some(key) => key.map(|key| deepl_tier(&key).into()),
            None => Some(DeepLTier::Unknown),
        }
    }

    /// Reads the secrets unless they are known, only this store changing them.
    pub(crate) fn load(&self) {
        let _write = self.write.lock_unpoisoned();
        if self.held.lock_unpoisoned().known == Known::No {
            self.load_locked();
        }
    }

    /// [`Self::load`], and tells the UI what there is now.
    pub(crate) fn load_and_tell(&self) {
        self.load();
        if let Some(events) = self.events.lock_unpoisoned().as_ref() {
            events.post_always(CredentialsEvent::Loaded { deepl: self.deepl() });
        }
    }

    /// Reads the file, or moves the secrets an older version kept in the
    /// settings. They leave the settings only once the file has them, and any
    /// file that isn't lost wins over them: what is still there then is a
    /// leftover of an interrupted move.
    fn load_locked(&self) {
        match self.read() {
            Stored::Opened(secrets) => {
                self.hold(secrets, Known::InStep);
                self.settings.forget_secrets();
                return;
            }
            Stored::FailedForNow => {
                self.held.lock_unpoisoned().known = Known::No;
                return;
            }
            Stored::Nothing => {}
        }
        match self.settings.old_secrets() {
            Ok(old) if old.is_empty() => {
                self.hold(old, Known::NoFile);
                self.settings.forget_secrets();
            }
            Ok(old) => match self.write(&old, true) {
                Ok(()) => {
                    self.hold(old, Known::InStep);
                    self.settings.forget_secrets();
                    log::info!("moved the saved logins out of the settings");
                }
                Err(e) => {
                    log::error!("moving the saved logins out of the settings: {e:#}");
                    self.hold(old, Known::NoFile);
                }
            },
            Err(e) => {
                log::error!("looking for logins in the settings: {e:#}");
                self.held.lock_unpoisoned().known = Known::No;
            }
        }
    }

    /// Changes the secrets once the file has the change; when that fails, the
    /// old ones stay in use. Unless they came from the file, it is read again
    /// first, so only a file that is still lost is replaced.
    pub(crate) fn update(&self, edit: impl FnOnce(&mut Secrets)) -> anyhow::Result<()> {
        let _write = self.write.lock_unpoisoned();
        if self.held.lock_unpoisoned().known != Known::InStep {
            self.load_locked();
        }
        let known = self.held.lock_unpoisoned().known;
        anyhow::ensure!(known != Known::No, "the saved ones can't be read for now");
        let mut secrets = self.get();
        edit(&mut secrets);
        self.write(&secrets, known == Known::NoFile)?;
        self.hold(secrets, Known::InStep);
        self.settings.forget_secrets();
        Ok(())
    }

    /// Saves Readest's login, or clears it when it is empty, for progress
    /// sync's thread. False when it couldn't be saved.
    pub(crate) fn save_readest_login(&self, login: ReadestLogin) -> bool {
        let saved = self.update(|secrets| secrets.sync.readest = login);
        if let Err(e) = &saved {
            log::error!("saving the Readest login: {e:#}");
        }
        saved.is_ok()
    }

    fn hold(&self, secrets: Secrets, known: Known) {
        let logins = secrets.sync.clone();
        *self.held.lock_unpoisoned() = Held { secrets, known };
        self.settings.set_logins(logins);
    }

    fn read(&self) -> Stored {
        let unsealed = match std::fs::read(&self.path) {
            Ok(sealed) => self.cipher.decrypt(sealed),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.forget_failures();
                return Stored::Nothing;
            }
            Err(e) => {
                log::warn!("reading the saved logins: {e}");
                Unsealed::FailedForNow
            }
        };
        let stored = match unsealed {
            // serde's message can quote the text it stopped at, so it isn't logged.
            Unsealed::Opened { plain } => serde_json::from_slice(&plain).map_or(Stored::Nothing, Stored::Opened),
            Unsealed::Lost => Stored::Nothing,
            Unsealed::FailedForNow if self.count_failure() < GIVE_UP_DAYS => {
                log::warn!("the saved logins can't be opened for now");
                return Stored::FailedForNow;
            }
            // The count stays, so the next save may still replace the file.
            Unsealed::FailedForNow => {
                log::warn!("the saved logins haven't opened for {GIVE_UP_DAYS} days: starting signed out");
                return Stored::Nothing;
            }
        };
        if matches!(stored, Stored::Nothing) {
            log::warn!("the saved logins are lost: starting signed out");
        }
        self.forget_failures();
        stored
    }

    fn write(&self, secrets: &Secrets, may_replace_key: bool) -> anyhow::Result<()> {
        let sealed = self.cipher.encrypt(serde_json::to_vec(secrets)?, may_replace_key).context("encrypting failed")?;
        atomic_bytes(&self.path, &sealed)?;
        self.forget_failures();
        Ok(())
    }

    /// Notes that the file failed to open today, and returns on how many days
    /// it has since it last opened.
    fn count_failure(&self) -> u64 {
        let path = self.path.with_file_name(FAILED_NAME);
        let today = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() / (24 * 60 * 60);
        let noted = std::fs::read_to_string(&path).ok();
        let noted = noted.as_deref().and_then(|text| text.split_once(' '));
        let (days, last) =
            noted.and_then(|(days, last)| Some((days.parse().ok()?, last.parse().ok()?))).unwrap_or((0, 0));
        if last == today {
            return days;
        }
        let days = u64::saturating_add(days, 1);
        if let Err(e) = atomic_bytes(&path, format!("{days} {today}").as_bytes()) {
            log::warn!("noting that the saved logins didn't open: {e:#}");
        }
        days
    }

    fn forget_failures(&self) {
        let _ = std::fs::remove_file(self.path.with_file_name(FAILED_NAME));
    }
}

/// Which DeepL plan a key is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DeepLTier {
    Free,
    Pro,
    /// The saved secrets couldn't be read for now, so there may be a key.
    Unknown,
}

impl From<CoreTier> for DeepLTier {
    fn from(tier: CoreTier) -> Self {
        match tier {
            CoreTier::Free => Self::Free,
            CoreTier::Pro => Self::Pro,
        }
    }
}

/// Why a DeepL key wasn't taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum DeepLKeyError {
    #[error("no key")]
    Empty,
    #[error("key too long")]
    TooLong,
    #[error("not a key")]
    Invalid,
    #[error("credentials not available")]
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CredentialsEvent {
    /// The saved secrets were read, or couldn't be for now. `deepl` is the
    /// saved key's plan, None without a key.
    Loaded {
        deepl: Option<DeepLTier>,
    },
    /// A change was saved, or not (`saved`): then the old key stays.
    DeepL {
        request_id: u64,
        saved: bool,
        deepl: Option<DeepLTier>,
    },
    WorkerGone,
}

enum Job {
    #[cfg(test)]
    Die,
    Load,
    DeepL {
        request_id: u64,
        key: Option<String>,
    },
}

/// The app's saved secrets, as the UI may change them.
#[derive(uniffi::Object)]
pub struct Credentials {
    bridge: Arc<Bridge<CredentialsEvent>>,
    jobs: JobWorker<Job>,
    next_request: AtomicU64,
    closed: AtomicBool,
}

impl Credentials {
    /// Starts the thread and loads the secrets on it; `Loaded` follows.
    pub(crate) fn open(store: Arc<SecretStore>, waker: Arc<dyn Waker>) -> Result<Arc<Self>, MobileError> {
        let bridge = Arc::new(Bridge::new(waker));
        let events = bridge.clone();
        *store.events.lock_unpoisoned() = Some(bridge.clone());
        let jobs = JobWorker::spawn("verso-mobile-secrets", bridge.clone(), CredentialsEvent::WorkerGone, move |job| {
            let deepl = || store.deepl();
            match job {
                #[cfg(test)]
                Job::Die => panic!("credentials thread killed by a test"),
                Job::Load => store.load_and_tell(),
                Job::DeepL { request_id, key } => {
                    let saved = store.update(|secrets| secrets.deepl_key = key);
                    if let Err(e) = &saved {
                        log::error!("saving the DeepL key: {e:#}");
                    }
                    events.post_always(CredentialsEvent::DeepL { request_id, saved: saved.is_ok(), deepl: deepl() });
                }
            }
        })
        .map_err(|e| MobileError::Io { message: format!("starting the credentials thread: {e}") })?;
        jobs.send(Job::Load)?;
        Ok(Arc::new(Self { bridge, jobs, next_request: AtomicU64::new(0), closed: AtomicBool::new(false) }))
    }

    fn guarded<T>(&self, what: &str, f: impl FnOnce() -> Result<T, MobileError>) -> Result<T, MobileError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(MobileError::Closed);
        }
        let result = bridge::call(what, f);
        // A dead thread closes the object only once `drain` handed over its last
        // answers and `WorkerGone`; the app then opens a fresh one.
        if matches!(result, Err(MobileError::Panicked { .. })) {
            self.closed.store(true, Ordering::SeqCst);
        }
        result
    }

    fn change_deepl_key(&self, key: Option<String>) -> Result<u64, MobileError> {
        self.guarded("Credentials::change_deepl_key", || {
            let request_id = self.next_request.fetch_add(1, Ordering::SeqCst) + 1;
            self.jobs.send(Job::DeepL { request_id, key })?;
            Ok(request_id)
        })
    }
}

#[uniffi::export]
impl Credentials {
    /// Checks a typed DeepL key and starts saving it in place of the old one.
    /// `DeepL` follows with the returned id.
    pub fn set_deepl_key(&self, key: String) -> Result<u64, DeepLKeyError> {
        let key = parse_deepl_key(&key).map_err(|why| match why {
            KeyError::TooLong => DeepLKeyError::TooLong,
            KeyError::Invalid => DeepLKeyError::Invalid,
        })?;
        let key = key.ok_or(DeepLKeyError::Empty)?;
        self.change_deepl_key(Some(key)).map_err(|_| DeepLKeyError::Unavailable)
    }

    /// Starts removing the saved DeepL key. `DeepL` follows with the
    /// returned id.
    pub fn remove_deepl_key(&self) -> Result<u64, MobileError> {
        self.change_deepl_key(None)
    }

    /// Takes the ready events.
    pub fn drain(&self) -> Result<Vec<CredentialsEvent>, MobileError> {
        self.guarded("Credentials::drain", || {
            let events = self.bridge.drain();
            if events.contains(&CredentialsEvent::WorkerGone) {
                self.closed.store(true, Ordering::SeqCst);
            }
            Ok(events)
        })
    }
}
