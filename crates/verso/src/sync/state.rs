//! `<data>/sync-state.json`, owned by the sync thread alone: this device's
//! id, each book's key by library stamp and [`Matching`], the server's timestamp of our last
//! push per book, the positions still to send with each book's details, and the server records that
//! stopped one of our sends (`refused`, answered from memory when an open or
//! wake doesn't reach the server; `service` drops them). `pushed`, `refused`
//! and `backfilled` (the first *Sync now*'s backfill ran) belong to `login`
//! and are cleared when it changes ([`State::for_login`]); the keys and
//! `pending` stay, as they don't depend on the account. A book's `pushed` and
//! `refused` are also cleared when its key changes: they were the old key's. Everything here can be
//! rebuilt, so a missing or broken file loads empty (a broken one set aside
//! as `.bad`) with a new device id; load it once and keep it. One that can't
//! be read isn't replaced: the worker reads it again before each job.
use super::{Details, Key, Local, Matching, Remote};
use crate::library::Stamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub const FILE: &str = "sync-state.json";
/// Books whose refusal is remembered; the oldest record goes first.
pub const MAX_REFUSED: usize = 50;
/// A remembered record's JSON at most: an odd server answer (up to
/// kosync's 64 KB) mustn't swell a file rewritten with every send.
pub const MAX_REFUSED_BYTES: usize = 2048;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Sent with every push; a remote record with it is ours.
    pub device_id: String,
    /// By book id.
    keys: BTreeMap<String, CachedKey>,
    /// The server's timestamp of our last push, by book id.
    pub pushed: BTreeMap<String, u64>,
    /// Positions not sent yet, by book id: the newest only.
    pub pending: BTreeMap<String, Local>,
    /// The [`Details`] of books in `pending`, by book id, as they were when
    /// queued.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub details: BTreeMap<String, Details>,
    /// The server's record that stopped our last send, by book id: the
    /// newest per book, at most [`MAX_REFUSED`] books. Loaded entry by
    /// entry: one that doesn't parse (a field added by a later build) is
    /// dropped instead of failing the whole file.
    #[serde(deserialize_with = "read_refused")]
    pub refused: BTreeMap<String, Remote>,
    /// The [`super::Login::fingerprint`] that `pushed`, `refused`, and
    /// `backfilled` belong to.
    #[serde(alias = "refused_login")]
    pub login: String,
    /// Whether the first *Sync now* for `login` has queued previously opened
    /// syncable books from the library.
    pub backfilled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct CachedKey {
    stamp: Stamp,
    key: Key,
    /// Keys saved before matching was a choice are file contents ones.
    #[serde(default)]
    matching: Matching,
    /// The file it was computed for: a file name key holds while it's there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<PathBuf>,
}

impl State {
    pub fn path(data: &Path) -> PathBuf {
        data.join(FILE)
    }
    /// The saved state, or an empty one; with a device id either way. A
    /// file that can't be read is an error: an empty state would push under
    /// a new device id and save over the queue.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let mut state: Self = crate::store::read_to_edit(path)?.unwrap_or_default();
        if state.device_id.is_empty() {
            state.device_id = new_device_id();
        }
        Ok(state)
    }
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        crate::store::atomic(path, self)
    }
    /// The book's cached key under `matching` for sending a pending
    /// position. A file contents key holds whatever the stamp: the position
    /// was read from the file it was computed for. A file name key holds
    /// while its file is still there; after a rename the book needs naming
    /// again.
    pub fn known_key(&self, id: &str, matching: Matching) -> Option<Key> {
        self.keys
            .get(id)
            .filter(|c| c.matching == matching)
            .filter(|c| matching == Matching::Contents || c.path.as_deref().is_some_and(Path::is_file))
            .map(|c| c.key.clone())
    }
    /// The book's last key under `matching`, held or not: a pending position
    /// whose book can't be named again (its file is gone) still goes out
    /// under the name it was read with.
    pub fn last_key(&self, id: &str, matching: Matching) -> Option<Key> {
        self.keys.get(id).filter(|c| c.matching == matching).map(|c| c.key.clone())
    }
    /// Remembers the record that stopped a send of book `id`, unless a newer
    /// one is remembered or it is over [`MAX_REFUSED_BYTES`], dropping the
    /// oldest past [`MAX_REFUSED`].
    pub fn refuse(&mut self, id: &str, remote: Remote, login: &str) {
        self.for_login(login);
        if serde_json::to_vec(&remote).map_or(true, |json| json.len() > MAX_REFUSED_BYTES) {
            log::info!("sync: book {id}: the server's record is too large to remember");
            return;
        }
        if self.refused.get(id).is_some_and(|r| r.timestamp >= remote.timestamp) {
            return;
        }
        self.refused.insert(id.to_owned(), remote);
        while self.refused.len() > MAX_REFUSED {
            let oldest = self.refused.iter().min_by_key(|(_, r)| r.timestamp).map(|(id, _)| id.clone());
            self.refused.remove(&oldest.expect("not empty"));
        }
    }
    /// Scopes `pushed`, `refused`, and `backfilled` to `login`, clearing them
    /// when the login changes while keeping `keys` and `pending`. Returns
    /// `true` when any login-scoped data was cleared; otherwise the new login
    /// is saved with the next change, so a login change on an empty state
    /// writes nothing.
    pub fn for_login(&mut self, login: &str) -> bool {
        if self.login == login {
            return false;
        }
        self.login = login.to_owned();
        let cleared = !self.pushed.is_empty() || !self.refused.is_empty() || self.backfilled;
        self.pushed.clear();
        self.refused.clear();
        self.backfilled = false;
        cleared
    }
    /// The book's key for the file at `path`, computed when the file's stamp
    /// or `matching` isn't the cached one's (a changed file gets a new key).
    /// A file name key is always computed: a renamed file keeps its stamp.
    /// A new key forgets the book's `pushed` and `refused`. `compute` is
    /// `Server::book_key`. Returns the key and whether the state changed
    /// (and needs saving): a file name key computed again for the same file
    /// changes nothing.
    pub fn key(
        &mut self,
        id: &str,
        path: &Path,
        stamp: &Stamp,
        matching: Matching,
        compute: impl FnOnce() -> io::Result<Key>,
    ) -> io::Result<(Key, bool)> {
        if let Some(cached) =
            self.keys.get(id).filter(|c| c.stamp == *stamp && c.matching == matching && matching == Matching::Contents)
        {
            return Ok((cached.key.clone(), false));
        }
        let key = compute()?;
        let fresh = CachedKey { stamp: stamp.clone(), key: key.clone(), matching, path: Some(path.to_owned()) };
        match self.keys.get(id) {
            Some(cached) if *cached == fresh => return Ok((key, false)),
            Some(cached) if cached.key != key || cached.matching != matching => {
                self.pushed.remove(id);
                self.refused.remove(id);
            }
            _ => {}
        }
        self.keys.insert(id.to_owned(), fresh);
        Ok((key, true))
    }
}

fn read_refused<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Remote>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let Some(entries) = value.as_object() else { return Ok(BTreeMap::new()) };
    let parsed = entries.iter().filter_map(|(id, remote)| match Remote::deserialize(remote) {
        Ok(remote) => Some((id.clone(), remote)),
        Err(e) => {
            log::info!("sync: forgetting the remembered record of book {id}: {e}");
            None
        }
    });
    Ok(parsed.collect())
}

/// 32 random hex digits, as KOReader's device ids.
fn new_device_id() -> String {
    let mut bytes = [0u8; 16];
    if let Err(e) = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)) {
        // Not a secret: only needs to differ from other devices'.
        log::warn!("reading /dev/urandom: {e}");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        bytes = (now.as_nanos() ^ (u128::from(std::process::id()) << 64)).to_le_bytes();
    }
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}
