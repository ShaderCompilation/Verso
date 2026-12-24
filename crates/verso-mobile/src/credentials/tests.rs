//! Host tests for the secrets file, the move out of `settings.json` and the
//! DeepL key calls, with a cipher that can fail, lose its key or replace it.
//! The real Keystore is tested on Android (`KeystoreCipherTest`).

use std::sync::atomic::AtomicU8;
use std::time::{Duration, Instant};

use super::*;
use crate::app::{App, AppConfig, phone_paths};
use crate::library::tests::{TestWaker, test_app};

#[derive(Clone, Copy, PartialEq)]
enum Keystore {
    Works,
    /// The key it has fails, but a new one would work.
    KeyFails,
    Down,
}

/// Marks what it sealed with its key's number. A new key gets the next one.
pub(crate) struct FakeCipher {
    key: AtomicU8,
    keystore: Mutex<Keystore>,
}

impl FakeCipher {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self { key: AtomicU8::new(1), keystore: Mutex::new(Keystore::Works) })
    }
    fn set(&self, keystore: Keystore) {
        *self.keystore.lock_unpoisoned() = keystore;
    }
    pub(crate) fn set_down(&self, down: bool) {
        self.set(if down { Keystore::Down } else { Keystore::Works });
    }
    fn replace_key(&self) {
        self.key.fetch_add(1, Ordering::SeqCst);
    }
}

impl SecretCipher for FakeCipher {
    fn encrypt(&self, plain: Vec<u8>, may_replace_key: bool) -> Option<Vec<u8>> {
        let keystore = *self.keystore.lock_unpoisoned();
        if keystore == Keystore::KeyFails && may_replace_key {
            self.replace_key();
            self.set(Keystore::Works);
        } else if keystore != Keystore::Works {
            return None;
        }
        Some(std::iter::once(self.key.load(Ordering::SeqCst)).chain(plain.iter().map(|b| b ^ 0x80)).collect())
    }
    fn decrypt(&self, sealed: Vec<u8>) -> Unsealed {
        if *self.keystore.lock_unpoisoned() != Keystore::Works {
            return Unsealed::FailedForNow;
        }
        match sealed.split_first() {
            Some((key, sealed)) if *key == self.key.load(Ordering::SeqCst) => {
                Unsealed::Opened { plain: sealed.iter().map(|b| b ^ 0x80).collect() }
            }
            _ => Unsealed::Lost,
        }
    }
}

/// One phone's folders, reopened as after a restart.
struct Phone {
    dir: tempfile::TempDir,
    cipher: Arc<FakeCipher>,
}

impl Phone {
    fn new(settings: &str) -> Self {
        let phone = Self { dir: tempfile::tempdir().unwrap(), cipher: FakeCipher::new() };
        std::fs::create_dir_all(phone.dir.path().join("files/verso")).unwrap();
        std::fs::write(phone.settings_path(), settings).unwrap();
        phone
    }
    fn settings_path(&self) -> PathBuf {
        self.dir.path().join("files/verso/settings.json")
    }
    fn settings_text(&self) -> String {
        std::fs::read_to_string(self.settings_path()).unwrap()
    }
    fn secrets_path(&self) -> PathBuf {
        self.dir.path().join("no_backup").join(FILE_NAME)
    }
    fn start(&self) -> (Arc<SavedSettings>, SecretStore) {
        let paths = phone_paths(&AppConfig {
            files_dir: self.dir.path().join("files").display().to_string(),
            cache_dir: self.dir.path().join("cache").display().to_string(),
        })
        .unwrap();
        let settings = Arc::new(SavedSettings::load(paths));
        let store = SecretStore::new(self.dir.path().join("no_backup"), self.cipher.clone(), settings.clone());
        store.load();
        (settings, store)
    }
}

const OLD_SETTINGS: &str = r#"{
    "theme": "sepia",
    "deepl_api_key": "old-deepl:fx",
    "future_key": 7,
    "progress_sync": {
        "on": true, "preset": "other", "address": "https://sync.test", "username": "alice", "key": "old-key",
        "readest": {"username": "me@readest.test", "key": "old-readest", "key_id": "old-id"}
    }
}"#;
const OLD_SECRETS: [&str; 4] = ["old-deepl:fx", "old-key", "old-readest", "old-id"];

fn readest(key: &str) -> ReadestLogin {
    ReadestLogin { username: "me@readest.test".into(), key: key.into(), key_id: format!("{key}-id") }
}

fn assert_moved(phone: &Phone) {
    let text = phone.settings_text();
    for secret in OLD_SECRETS {
        assert!(!text.contains(secret), "{secret} left in {text}");
    }
    assert!(text.contains("\"future_key\":7") && text.contains("https://sync.test"), "the rest stays: {text}");
}

#[test]
fn old_secrets_move_out_of_the_settings_and_stay_usable() {
    let phone = Phone::new(OLD_SETTINGS);
    let (settings, store) = phone.start();
    assert_moved(&phone);
    assert_eq!(store.get().deepl_key.as_deref(), Some("old-deepl:fx"));
    let config = settings.config().get();
    assert!(config.progress_sync.has_login() && config.progress_sync.readest_signed_in());

    // Whatever puts a secret in the settings later, the file never gets it.
    settings.update(|file| file.progress_sync.key = "old-key".into()).unwrap();
    assert_moved(&phone);

    let (settings, _store) = phone.start();
    assert_eq!(settings.config().get().progress_sync, config.progress_sync, "still signed in after a restart");
}

#[test]
fn an_interrupted_move_loses_nothing() {
    // The secrets file couldn't be written: the settings keep the secrets,
    // through other saves too, and the logins work meanwhile.
    let phone = Phone::new(OLD_SETTINGS);
    phone.cipher.set_down(true);
    let (settings, store) = phone.start();
    settings.update(|file| file.brightness = 50).unwrap();
    assert!(settings.config().get().progress_sync.has_login());
    assert_eq!(store.get().deepl_key.as_deref(), Some("old-deepl:fx"));
    assert!(OLD_SECRETS.iter().all(|secret| phone.settings_text().contains(secret)));
    phone.cipher.set_down(false);
    phone.start();
    assert_moved(&phone);

    // Stopped between the two writes, or the settings couldn't be saved: the
    // secrets file is ahead, so a login replaced since isn't undone.
    let (_settings, store) = phone.start();
    store.update(|secrets| secrets.sync.key = "new-key".into()).unwrap();
    std::fs::write(phone.settings_path(), OLD_SETTINGS).unwrap();
    let (settings, _store) = phone.start();
    assert_moved(&phone);
    assert_eq!(settings.config().get().progress_sync.key, "new-key");
}

#[test]
fn a_failed_replacement_keeps_the_login_and_a_logout_removes_it() {
    let phone = Phone::new(r#"{"progress_sync": {"on": true, "preset": "readest"}}"#);
    let (settings, store) = phone.start();
    assert!(!phone.secrets_path().exists(), "nothing to save yet");
    assert!(store.save_readest_login(readest("first")));

    // Not even a key that alone fails is replaced: the file still needs it.
    for keystore in [Keystore::Down, Keystore::KeyFails] {
        phone.cipher.set(keystore);
        assert!(!store.save_readest_login(readest("second")));
        assert_eq!(settings.config().get().progress_sync.readest, readest("first"));
    }
    phone.cipher.set_down(false);
    let (settings, store) = phone.start();
    assert_eq!(settings.config().get().progress_sync.readest, readest("first"));

    assert!(store.save_readest_login(readest("second")));
    assert_eq!(settings.config().get().progress_sync.readest, readest("second"));
    assert!(!phone.settings_text().contains("second"), "a refreshed login isn't in the settings");

    assert!(store.save_readest_login(ReadestLogin::default()));
    assert!(!settings.config().get().progress_sync.has_login());
    let (settings, _store) = phone.start();
    assert!(!settings.config().get().progress_sync.has_login(), "signed out after a restart too");
}

#[test]
fn missing_or_unreadable_secrets_read_as_signed_out_and_can_be_saved_again() {
    type Lose = fn(&Phone);
    let cases: [(&str, Lose); 3] = [
        ("restored", |phone| std::fs::remove_file(phone.secrets_path()).unwrap()),
        ("lost key", |phone| phone.cipher.replace_key()),
        ("damaged", |phone| std::fs::write(phone.secrets_path(), [1, 0, 0]).unwrap()),
    ];
    for (name, lose) in cases {
        let phone = Phone::new(OLD_SETTINGS);
        phone.start();
        lose(&phone);
        let (settings, store) = phone.start();
        let sync = &settings.config().get().progress_sync;
        assert!(!sync.has_login() && !sync.readest_signed_in(), "{name}");
        assert!(sync.on && sync.address == "https://sync.test", "{name}: the other settings stay");
        assert_eq!(settings.get().theme, crate::Theme::Sepia, "{name}");
        assert!(store.get().is_empty(), "{name}");

        store.update(|secrets| secrets.deepl_key = Some("new".into())).unwrap();
        assert_eq!(phone.start().1.get().deepl_key.as_deref(), Some("new"), "{name}");
    }
}

#[test]
fn secrets_that_only_failed_for_now_are_never_replaced() {
    let phone = Phone::new(OLD_SETTINGS);
    let (_settings, store) = phone.start();
    store.update(|secrets| secrets.sync.key = "new-key".into()).unwrap();
    let sealed = std::fs::read(phone.secrets_path()).unwrap();
    // Leftovers of an interrupted move, older than the file.
    std::fs::write(phone.settings_path(), OLD_SETTINGS).unwrap();

    phone.cipher.set(Keystore::KeyFails);
    let (settings, store) = phone.start();
    assert!(store.deepl_key().is_none() && !settings.config().get().progress_sync.has_login());
    assert!(store.update(|secrets| secrets.deepl_key = None).is_err());
    assert!(std::fs::read(phone.secrets_path()).unwrap() == sealed);

    // The Keystore answers by the time of the next save.
    phone.cipher.set_down(false);
    store.update(|secrets| secrets.deepl_key = None).unwrap();
    assert_eq!(settings.config().get().progress_sync.key, "new-key");
    assert_moved(&phone);
}

#[test]
fn a_key_that_fails_on_three_days_is_replaced() {
    let phone = Phone::new(OLD_SETTINGS);
    phone.start();
    let failed = phone.secrets_path().with_file_name(FAILED_NAME);
    phone.cipher.set(Keystore::KeyFails);
    // Any number of failures on one day count once.
    for _ in 0..4 {
        assert!(phone.start().1.update(|secrets| secrets.deepl_key = None).is_err());
    }
    // A success starts the count again.
    phone.cipher.set_down(false);
    phone.start();
    assert!(!failed.exists());

    phone.cipher.set(Keystore::KeyFails);
    for (noted, days) in [(None, 1), (Some("1 100"), 2)] {
        if let Some(noted) = noted {
            std::fs::write(&failed, noted).unwrap();
        }
        assert!(phone.start().1.deepl_key().is_none(), "day {days}");
        assert!(std::fs::read_to_string(&failed).unwrap().starts_with(&format!("{days} ")));
    }
    std::fs::write(&failed, "2 100").unwrap();
    let (_settings, store) = phone.start();
    assert_eq!(store.deepl_key(), Some(None), "signed out");
    store.update(|secrets| secrets.deepl_key = Some("new".into())).unwrap();
    assert!(!failed.exists());
    assert_eq!(phone.start().1.deepl_key(), Some(Some("new".into())));
}

#[test]
fn nothing_is_saved_while_the_old_secrets_cant_be_read() {
    let phone = Phone::new("");
    // A folder in its place can't be read as a file.
    std::fs::remove_file(phone.settings_path()).unwrap();
    std::fs::create_dir(phone.settings_path()).unwrap();
    let (_settings, store) = phone.start();
    assert!(store.deepl_key().is_none());
    assert!(store.update(|secrets| secrets.sync.key = "new-key".into()).is_err());
    assert!(!phone.secrets_path().exists());

    std::fs::remove_dir(phone.settings_path()).unwrap();
    std::fs::write(phone.settings_path(), OLD_SETTINGS).unwrap();
    store.update(|secrets| secrets.sync.key = "new-key".into()).unwrap();
    assert_eq!(store.get().deepl_key.as_deref(), Some("old-deepl:fx"));
    assert_moved(&phone);
}

#[test]
fn malformed_old_secrets_leave_the_settings_too() {
    for (secret, settings) in [
        ("two words", r#"{"deepl_api_key": "two words"}"#),
        ("half-login", r#"{"progress_sync": {"address": "https://sync.test", "readest": {"key": "half-login"}}}"#),
        // Read field by field, as the theme is invalid.
        ("half-login", r#"{"theme": 5, "progress_sync": {"username": ["half-login"]}}"#),
    ] {
        let phone = Phone::new(settings);
        assert!(phone.start().1.get().is_empty());
        assert!(!phone.settings_text().contains(secret), "{settings}");
    }
}

pub(crate) fn next_event(credentials: &Credentials) -> CredentialsEvent {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(event) = credentials.drain().unwrap().into_iter().next() {
            return event;
        }
        assert!(Instant::now() < deadline, "timed out waiting for a credentials event");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open(app: &App, dir: &tempfile::TempDir, cipher: &Arc<FakeCipher>) -> Arc<Credentials> {
    app.open_credentials(dir.path().join("no_backup").display().to_string(), cipher.clone()).unwrap()
}

#[test]
fn the_deepl_key_is_checked_saved_replaced_and_removed() {
    let (dir, app) = test_app(TestWaker::new());
    let cipher = FakeCipher::new();
    let credentials = open(&app, &dir, &cipher);
    assert_eq!(next_event(&credentials), CredentialsEvent::Loaded { deepl: None });

    for (typed, why) in [
        ("  ", DeepLKeyError::Empty),
        ("two words", DeepLKeyError::Invalid),
        (&"k".repeat(257), DeepLKeyError::TooLong),
    ] {
        assert_eq!(credentials.set_deepl_key(typed.into()), Err(why));
    }

    let free = Some(DeepLTier::Free);
    let request_id = credentials.set_deepl_key(" abc:fx\n".into()).unwrap();
    assert_eq!(next_event(&credentials), CredentialsEvent::DeepL { request_id, saved: true, deepl: free });

    cipher.set_down(true);
    let request_id = credentials.set_deepl_key("pro-key".into()).unwrap();
    assert_eq!(next_event(&credentials), CredentialsEvent::DeepL { request_id, saved: false, deepl: free });
    cipher.set_down(false);

    // A dead thread is replaced, with the saved key.
    credentials.jobs.send(Job::Die).unwrap();
    assert_eq!(next_event(&credentials), CredentialsEvent::WorkerGone);
    assert_eq!(credentials.set_deepl_key("pro-key".into()), Err(DeepLKeyError::Unavailable));
    let credentials = open(&app, &dir, &cipher);
    assert_eq!(next_event(&credentials), CredentialsEvent::Loaded { deepl: free });

    let request_id = credentials.remove_deepl_key().unwrap();
    assert_eq!(next_event(&credentials), CredentialsEvent::DeepL { request_id, saved: true, deepl: None });
    let credentials = open(&app, &dir, &cipher);
    assert_eq!(next_event(&credentials), CredentialsEvent::Loaded { deepl: None });
}
