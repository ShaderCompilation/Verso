//! Dictionary downloads: the signed catalog and the `verso-dict-download`
//! thread. The thread fetches the catalog (`dictionaries/catalog.json`
//! beside the update manifest, signed with the catalog key) and installs
//! a pack: with enough battery and space, it downloads the archive
//! (resuming an earlier try), checks its hash and unpacks it into
//! `.staging/<id>`. The dictionary worker, the only owner of dictionary
//! files, then swaps it in ([`swap_in`]), adopts its prebuilt index,
//! records it, adds it to a set and rescans. Removing goes through the
//! worker too. The UI only queues jobs and reads [`Status`].
//!
//! The downloads folder (`/mnt/us/verso/dictionaries`, scanned as the
//! **Downloads** source):
//!
//! - `<id>/`: an installed pack, its StarDict files at the top
//! - `installed.json`: the catalog entries of installed packs
//! - `catalog.json` and its `.minisig`: the last verified catalog, shown offline
//! - `.download/`: the archive being downloaded, kept for a retry
//! - `.staging/<id>/`: an unpacked pack waiting for the worker
//! - `.old/<id>/`: the version an update replaces, until the new one is in;
//!   after a crash in between, [`recover`] puts it back
//! - `.removing/<id>/`: a pack being deleted
//! - `.removed/<id>/` and `.removed/<id>.json`: a pack set aside for an
//!   Undo (its folder and its `installed.json` record), until the next
//!   set-aside or a restart
use crate::disk;
use crate::lock::MutexExt;
use std::fs;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak, mpsc};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use verso_update::{Catalog, MAX_CATALOG_BYTES, MAX_SIGNATURE_BYTES, Pack, Version};

use super::worker::Service;
use crate::device::{Battery, KeepAwake, Waker};
#[cfg(test)]
use crate::download::SPACE_MARGIN;
use crate::download::{MIN_BATTERY, Pacer, archive_url, forget_other_downloads};
use crate::net::Timeouts;
use crate::net::{Client, FetchError, SaveError};
use crate::network::{self, CONNECT_WAIT, Hold, Network, Unreached};
use crate::store::{Store, atomic_bytes};

/// The public catalog, on the same bucket as releases.
pub const DEFAULT_URL: &str = "https://updates.verso-reader.app/dictionaries/catalog.json";
/// A catalog fetched this recently serves an install as it is.
const CATALOG_FRESH: Duration = Duration::from_secs(10 * 60);
/// More files than a pack has (StarDict's five, the index, `pack.json`,
/// the licence): an archive with more is refused.
const MAX_FILES: usize = 32;
const INSTALLED_FORMAT: u32 = 1;
/// `installed.json` holds at most a catalog's worth of entries.
const MAX_INSTALLED_BYTES: u64 = 4 << 20;

/// Where the catalog comes from and which keys may sign it.
#[derive(Clone, Debug)]
pub struct Source {
    pub url: String,
    pub keys: Vec<String>,
}

impl Source {
    /// The public catalog and the built-in signing keys. An app may replace
    /// the address, or add a throwaway test key for a local server.
    pub fn public() -> Self {
        let keys = verso_update::catalog_keys().into_iter().map(str::to_owned).collect();
        Self { url: DEFAULT_URL.to_owned(), keys }
    }

    fn signature_url(&self) -> String {
        format!("{}.minisig", self.url)
    }

    /// Plain HTTP only for a local test server someone configured.
    fn https_only(&self) -> bool {
        !self.url.starts_with("http://")
    }

    fn keys(&self) -> Vec<&str> {
        self.keys.iter().map(String::as_str).collect()
    }
}

/// The downloads folder and the places in it.
#[derive(Clone, Debug)]
pub struct Folder {
    pub root: PathBuf,
}

impl Folder {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    /// An installed pack. Catalog ids are path-safe and never start with a dot.
    pub fn pack(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }
    fn staging(&self, id: &str) -> PathBuf {
        self.root.join(".staging").join(id)
    }
    fn old(&self, id: &str) -> PathBuf {
        self.root.join(".old").join(id)
    }
    fn removing(&self, id: &str) -> PathBuf {
        self.root.join(".removing").join(id)
    }
    /// A pack set aside for an Undo.
    fn removed(&self, id: &str) -> PathBuf {
        self.root.join(".removed").join(id)
    }
    /// The set-aside pack's installed.json record, kept for the restore.
    fn removed_record(&self, id: &str) -> PathBuf {
        self.root.join(".removed").join(format!("{id}.json"))
    }
    fn download_dir(&self) -> PathBuf {
        self.root.join(".download")
    }
    fn installed(&self) -> PathBuf {
        self.root.join("installed.json")
    }
    fn catalog(&self) -> PathBuf {
        self.root.join("catalog.json")
    }
    fn signature(&self) -> PathBuf {
        self.root.join("catalog.json.minisig")
    }
}

/// `installed.json`: the catalog entry of each installed pack, as it was
/// installed, so its details show offline and a newer catalog version
/// means an update.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub format: u32,
    pub packs: Vec<Pack>,
}

impl Default for Installed {
    fn default() -> Self {
        Self { format: INSTALLED_FORMAT, packs: Vec::new() }
    }
}

/// What `installed.json` held when it was read.
enum Recorded {
    Found(Installed),
    Missing,
    /// It doesn't parse: lost either way.
    Damaged(anyhow::Error),
}

impl Installed {
    /// For showing: missing or unreadable is nothing recorded (the packs
    /// still work; the page offers them again).
    pub fn read(folder: &Folder) -> Self {
        let path = folder.installed();
        match Self::load(&path) {
            Ok(Recorded::Found(installed)) => installed,
            Ok(Recorded::Missing) => Self::default(),
            Ok(Recorded::Damaged(e)) | Err(e) => {
                log::warn!("{}: {e:#}", path.display());
                Self::default()
            }
        }
    }

    /// For a rewrite: only a missing or damaged file (set aside as
    /// `.bad`) starts from nothing. One that can't be read, or that a newer
    /// Verso wrote, is an error, so no other pack's record is dropped.
    fn read_to_edit(folder: &Folder) -> anyhow::Result<Self> {
        let path = folder.installed();
        match Self::load(&path)? {
            Recorded::Found(installed) => Ok(installed),
            Recorded::Missing => Ok(Self::default()),
            Recorded::Damaged(e) => {
                crate::store::set_aside(&path, &format!("{e:#}"))?;
                Ok(Self::default())
            }
        }
    }

    fn load(path: &Path) -> anyhow::Result<Recorded> {
        #[derive(Deserialize)]
        struct Format {
            format: u32,
        }
        let file = match fs::File::open(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Recorded::Missing),
            file => file?,
        };
        let mut bytes = Vec::new();
        file.take(MAX_INSTALLED_BYTES + 1).read_to_end(&mut bytes)?;
        anyhow::ensure!(bytes.len() as u64 <= MAX_INSTALLED_BYTES, "too large");
        // The format first: a newer one may not parse as this one.
        let format = match serde_json::from_slice::<Format>(&bytes) {
            Ok(f) => f.format,
            Err(e) => return Ok(Recorded::Damaged(e.into())),
        };
        anyhow::ensure!(format == INSTALLED_FORMAT, "format {format}, from a newer Verso");
        Ok(match serde_json::from_slice::<Self>(&bytes) {
            Ok(mut installed) => {
                // Verso only records catalog ids; anything else was edited
                // by hand and would name a folder outside the pack's own.
                installed.packs.retain(|p| {
                    let safe = verso_update::is_pack_id(&p.id);
                    if !safe {
                        log::warn!("{}: dropping the record with id {:?}", path.display(), p.id);
                    }
                    safe
                });
                Recorded::Found(installed)
            }
            Err(e) => Recorded::Damaged(e.into()),
        })
    }

    pub fn pack(&self, id: &str) -> Option<&Pack> {
        self.packs.iter().find(|p| p.id == id)
    }

    fn write(&self, folder: &Folder) -> anyhow::Result<()> {
        atomic_bytes(&folder.installed(), &serde_json::to_vec_pretty(self)?)
    }

    fn set(&mut self, pack: Pack) {
        self.packs.retain(|p| p.id != pack.id);
        self.packs.push(pack);
        self.packs.sort_by(|a, b| a.id.cmp(&b.id));
    }
}

/// What `pack.json` in a pack says about itself; the rest is the catalog's.
#[derive(Deserialize)]
struct PackFile {
    id: String,
    version: String,
}

/// None when the pack is gone or its `pack.json` is damaged; an error when
/// it can't be read (perhaps only for now).
fn read_pack_file(dir: &Path) -> io::Result<Option<PackFile>> {
    let file = match fs::File::open(dir.join("pack.json")) {
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return Ok(None),
        file => file?,
    };
    let mut bytes = Vec::new();
    file.take(64 * 1024).read_to_end(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes).ok())
}

/// Puts the downloads folder right after a crash, before anything scans
/// it. Runs on the dictionary worker. An update that stopped between
/// moving the old version aside and moving the new one in gets the old
/// one back; a removal that stopped is finished; `installed.json` loses
/// packs that are gone and takes each pack's own version. A set-aside pack
/// isn't touched: only a real start settles it ([`discard_set_aside`]).
pub fn recover(folder: &Folder) {
    if let Ok(entries) = fs::read_dir(folder.root.join(".old")) {
        for entry in entries.flatten() {
            let id = entry.file_name();
            let target = folder.root.join(&id);
            let result =
                if target.exists() { fs::remove_dir_all(entry.path()) } else { disk::replace(&entry.path(), &target) };
            match result {
                Ok(()) => log::info!("dictionary downloads: recovered {}", id.to_string_lossy()),
                Err(e) => log::warn!("dictionary downloads: recovering {}: {e}", entry.path().display()),
            }
        }
    }
    remove_all(&folder.root.join(".removing"));
    let mut installed = match Installed::read_to_edit(folder) {
        Ok(installed) => installed,
        Err(e) => {
            log::warn!("dictionary downloads: {e:#}");
            return;
        }
    };
    let before = installed.clone();
    installed.packs.retain_mut(|pack| match read_pack_file(&folder.pack(&pack.id)) {
        Ok(Some(file)) if file.id == pack.id => {
            pack.version = file.version;
            true
        }
        Ok(_) => false,
        Err(e) => {
            log::warn!("dictionary {}: reading pack.json: {e}", pack.id);
            true
        }
    });
    if installed != before
        && let Err(e) = installed.write(folder)
    {
        log::warn!("dictionary downloads: {e:#}");
    }
}

/// Discards any set-aside pack: its files and record are deleted, and the
/// dictionary IDs its `.ifo` files had are returned for the caller to
/// forget in every set. One Undo at a time: the next set-aside discards
/// the older copy this way, and a restart settles every one.
pub fn discard_set_aside(folder: &Folder) -> Vec<String> {
    let mut ids = Vec::new();
    if let Ok(entries) = fs::read_dir(folder.root.join(".removed")) {
        for entry in entries.flatten() {
            if let Some(id) = entry.file_name().to_str() {
                ids.extend(set_aside_ids(folder, id, &entry.path()));
            }
        }
    }
    remove_all(&folder.root.join(".removed"));
    ids.sort();
    ids
}

/// Discards one set-aside pack for good (its Undo offer went away) and
/// returns the dictionary IDs its files had, for the caller to forget in
/// every set. Called by the dictionary worker with every file closed.
pub fn discard(folder: &Folder, id: &str) -> anyhow::Result<Vec<String>> {
    anyhow::ensure!(verso_update::is_pack_id(id), "{id:?} isn't a pack id");
    let removed = folder.removed(id);
    anyhow::ensure!(removed.is_dir(), "{id} isn't set aside");
    let ids = set_aside_ids(folder, id, &removed);
    let _ = fs::remove_file(folder.removed_record(id));
    remove_all(&removed);
    // Gone when this was the only set-aside pack.
    let _ = fs::remove_dir(removed.parent().unwrap());
    Ok(ids)
}

/// The dictionary IDs a set-aside pack's `.ifo` files had before they
/// moved: discovery's IDs keep the pack's own folder, so they are rebuilt
/// from the downloads root rather than the `.removed` path the files have
/// now. `dir` is where the files are.
fn set_aside_ids(folder: &Folder, id: &str, dir: &Path) -> Vec<String> {
    let real = disk::real(&folder.root).unwrap_or_else(|_| folder.root.clone());
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|e| e == "ifo"))
                .map(|entry| real.join(id).join(entry.file_name()).to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Moves the pack unpacked in `staged` into its folder, replacing an
/// installed version, adopts its prebuilt indexes into `cache` and
/// records it. Returns the dictionary IDs discovery gives its `.ifo`
/// files. Called by the dictionary worker with every file closed.
pub fn swap_in(folder: &Folder, pack: &Pack, staged: &Path, cache: &Path) -> anyhow::Result<Vec<String>> {
    let target = folder.pack(&pack.id);
    let old = folder.old(&pack.id);
    remove_all(&old);
    // Installing again replaces any set-aside copy kept for an Undo.
    remove_all(&folder.removed(&pack.id));
    let _ = fs::remove_file(folder.removed_record(&pack.id));
    let replacing = target.exists();
    if replacing {
        fs::create_dir_all(old.parent().unwrap())?;
        disk::replace(&target, &old)?;
    }
    if let Err(e) = disk::replace(staged, &target) {
        if replacing && let Err(back) = disk::replace(&old, &target) {
            log::error!("dictionary {}: putting the old version back: {back}", pack.id);
        }
        return Err(e.into());
    }
    // Discovery's IDs and index cache names use the real path.
    let real = disk::real(&target)?;
    // Listed before the loop below renames files in the same folder.
    let ifos = fs::read_dir(&real)?
        .map(|entry| entry.map(|e| e.path()))
        .filter(|path| path.as_ref().map_or(true, |p| p.extension().is_some_and(|e| e == "ifo")))
        .collect::<io::Result<Vec<_>>>()?;
    let mut ids = Vec::new();
    for path in ifos {
        ids.push(path.to_string_lossy().into_owned());
        let prebuilt = path.with_extension("vindex");
        if prebuilt.exists() {
            match verso_dict::adopt(&prebuilt, &path, cache) {
                Ok(true) => {}
                Ok(false) => log::info!("dictionary {}: index to be built on first use", pack.id),
                Err(e) => log::warn!("dictionary {}: adopting its index: {e:#}", pack.id),
            }
            // Left behind only when it wasn't adopted.
            let _ = fs::remove_file(&prebuilt);
        }
    }
    // A failed write keeps the old record, whose version `recover` takes
    // from the pack's own pack.json.
    if let Err(e) = Installed::read_to_edit(folder).and_then(|mut installed| {
        installed.set(pack.clone());
        installed.write(folder)
    }) {
        log::error!("dictionary {}: recording the install: {e:#}", pack.id);
    }
    remove_all(&old);
    ids.sort();
    Ok(ids)
}

/// Deletes an installed pack, its index caches and its record. Returns the
/// IDs its dictionaries had. Called by the dictionary worker with every
/// file closed.
pub fn remove(folder: &Folder, id: &str, cache: &Path) -> anyhow::Result<Vec<String>> {
    // An id like `..` would aim the deletion outside the downloads folder.
    anyhow::ensure!(verso_update::is_pack_id(id), "{id:?} isn't a pack id");
    let target = folder.pack(id);
    anyhow::ensure!(target.is_dir(), "{id} isn't installed");
    let real = disk::real(&target)?;
    let mut ids = Vec::new();
    for entry in fs::read_dir(&real)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "ifo") {
            super::remove_cache(&path, cache);
            ids.push(path.to_string_lossy().into_owned());
        }
    }
    // One rename hides it from discovery at once; a crash during the
    // deletion leaves only `.removing`, which `recover` clears.
    let removing = folder.removing(id);
    remove_all(&removing);
    fs::create_dir_all(removing.parent().unwrap())?;
    disk::replace(&target, &removing)?;
    // The pack is already gone; `recover` drops a record without one.
    if let Err(e) = Installed::read_to_edit(folder).and_then(|mut installed| {
        installed.packs.retain(|p| p.id != id);
        installed.write(folder)
    }) {
        log::error!("dictionary {id}: recording the removal: {e:#}");
    }
    remove_all(&removing);
    ids.sort();
    Ok(ids)
}

/// Sets an installed pack aside for an Undo: its index caches are dropped,
/// its folder moves to `.removed/<id>` and its `installed.json` record to
/// `.removed/<id>.json`, and it leaves `installed.json`; every file stays
/// until the copy is discarded or a restart, so `restore` can put it back.
/// The caller discards an older set-aside copy first
/// ([`discard_set_aside`]), one Undo at a time, and forgets its IDs. The
/// worker keeps its dictionaries' places in the sets. Called by the
/// dictionary worker with every file closed. Returns the IDs its
/// dictionaries had.
pub fn set_aside(folder: &Folder, id: &str, cache: &Path) -> anyhow::Result<Vec<String>> {
    anyhow::ensure!(verso_update::is_pack_id(id), "{id:?} isn't a pack id");
    let target = folder.pack(id);
    anyhow::ensure!(target.is_dir(), "{id} isn't installed");
    let real = disk::real(&target)?;
    let mut ids = Vec::new();
    for entry in fs::read_dir(&real)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "ifo") {
            super::remove_cache(&path, cache);
            ids.push(path.to_string_lossy().into_owned());
        }
    }
    // One Undo at a time: the caller discarded any older copy already.
    let removed = folder.removed(id);
    // The record travels with the folder, so restoring adds it back.
    let record = Installed::read_to_edit(folder).ok().and_then(|installed| installed.pack(id).cloned());
    if let Some(record) = record {
        fs::create_dir_all(removed.parent().unwrap())?;
        atomic_bytes(&folder.removed_record(id), &serde_json::to_vec(&record)?)?;
    }
    disk::replace(&target, &removed)?;
    // The pack is already gone; a failed write keeps the old record, which
    // the next rescan or `recover` drops.
    if let Err(e) = Installed::read_to_edit(folder).and_then(|mut installed| {
        installed.packs.retain(|p| p.id != id);
        installed.write(folder)
    }) {
        log::error!("dictionary {id}: recording the set-aside: {e:#}");
    }
    ids.sort();
    Ok(ids)
}

/// Puts a set-aside pack back where it was: its folder returns from
/// `.removed/<id>` and its `installed.json` record from
/// `.removed/<id>.json`. Its index is built again on first use. Called by
/// the dictionary worker with every file closed. Returns the IDs its
/// dictionaries have again.
pub fn restore(folder: &Folder, id: &str) -> anyhow::Result<Vec<String>> {
    anyhow::ensure!(verso_update::is_pack_id(id), "{id:?} isn't a pack id");
    let removed = folder.removed(id);
    anyhow::ensure!(removed.is_dir(), "{id} isn't set aside");
    let target = folder.pack(id);
    anyhow::ensure!(!target.exists(), "{id} is installed again");
    let record = fs::read(folder.removed_record(id)).ok().and_then(|bytes| serde_json::from_slice::<Pack>(&bytes).ok());
    disk::replace(&removed, &target)?;
    let real = disk::real(&target)?;
    let mut ids: Vec<String> = fs::read_dir(&real)?
        .map(|entry| entry.map(|e| e.path()))
        .filter(|path| path.as_ref().map_or(true, |p| p.extension().is_some_and(|e| e == "ifo")))
        .collect::<io::Result<Vec<_>>>()?
        .into_iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    if let Some(record) = record
        && let Err(e) = Installed::read_to_edit(folder).and_then(|mut installed| {
            installed.set(record);
            installed.write(folder)
        })
    {
        log::error!("dictionary {id}: recording the restore: {e:#}");
    }
    let _ = fs::remove_file(folder.removed_record(id));
    // Gone when this was the only set-aside pack.
    let _ = fs::remove_dir(removed.parent().unwrap());
    ids.sort();
    Ok(ids)
}

fn remove_all(path: &Path) {
    if let Err(e) = fs::remove_dir_all(path)
        && e.kind() != io::ErrorKind::NotFound
    {
        log::warn!("removing {}: {e}", path.display());
    }
}

/// Why fetching the dictionary catalog failed, before the app words it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkError {
    /// Getting on the network failed.
    Unreached(Unreached),
    /// Fetching the catalog or its signature failed.
    Fetch(FetchError),
    /// The catalog or its signature was refused.
    Release(verso_update::Error),
}
impl From<Unreached> for NetworkError {
    fn from(e: Unreached) -> Self {
        Self::Unreached(e)
    }
}
impl From<FetchError> for NetworkError {
    fn from(e: FetchError) -> Self {
        Self::Fetch(e)
    }
}
impl From<verso_update::Error> for NetworkError {
    fn from(e: verso_update::Error) -> Self {
        Self::Release(e)
    }
}

/// Why a catalog fetch, an install or a removal didn't happen. What was
/// installed before stays in every case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallError {
    /// Wi-Fi, fetching the catalog or verifying its signature.
    Network(NetworkError),
    /// A validly signed catalog older than the one already verified (a
    /// replay); `generated` dates, the offered one first.
    Stale(String, String),
    /// The catalog no longer lists the pack.
    NotOffered,
    /// The pack needs at least this app version.
    UpdateVerso(Version),
    /// Below [`MIN_BATTERY`] percent and not charging.
    LowBattery(u8),
    /// Found before downloading: bytes needed in all, and free.
    NotEnoughSpace {
        needed: u64,
        free: u64,
    },
    /// The storage filled up while writing.
    DiskFull,
    /// The archive's download stopped; what arrived is kept for a retry.
    Download(FetchError),
    /// The archive doesn't match the catalog.
    Damaged(String),
    /// Reading or writing the storage failed.
    Storage(String),
    /// Removing a pack that isn't installed.
    NotInstalled,
    /// Undoing a removal whose pack isn't set aside any more.
    NotSetAside,
    Cancelled,
}

fn storage(e: impl std::fmt::Display) -> InstallError {
    InstallError::Storage(e.to_string())
}

fn io_error(e: io::Error) -> InstallError {
    if e.kind() == io::ErrorKind::StorageFull { InstallError::DiskFull } else { storage(e) }
}

/// What the thread is doing for a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Battery, Wi-Fi, the catalog and free space.
    Preparing,
    /// Bytes of the archive, including a part kept from an earlier try.
    Downloading {
        done: u64,
        total: u64,
    },
    Unpacking,
    /// Waiting for the dictionary worker to swap it in.
    Installing,
    Removing,
}

/// A job for the download thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    Catalog,
    /// Only reads what is saved ([Downloads::load_saved]).
    Load,
    Install(String),
    Remove(String),
    /// A removal kept for an Undo ([Downloads::set_aside]).
    SetAside(String),
    /// Putting a set-aside pack back ([Downloads::restore]).
    Restore(String),
    /// Deleting a set-aside pack's kept files ([Downloads::discard]).
    Discard(String),
}

impl Job {
    /// The pack an install, removal or undo is about.
    pub fn pack(&self) -> Option<&str> {
        match self {
            Job::Catalog | Job::Load => None,
            Job::Install(id) | Job::Remove(id) | Job::SetAside(id) | Job::Restore(id) | Job::Discard(id) => Some(id),
        }
    }
}

/// What the Get dictionaries page shows.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// The saved catalog and `installed.json` were read.
    pub loaded: bool,
    /// The newest verified catalog: fetched, or saved from before.
    pub catalog: Option<Arc<Catalog>>,
    /// `catalog` was fetched in this session (otherwise it's the saved one).
    pub fresh: bool,
    /// A catalog fetch is queued or running.
    pub fetching: bool,
    /// Why the last catalog fetch failed.
    pub catalog_error: Option<InstallError>,
    pub installed: Installed,
    /// The pack being installed or removed, and how far it got.
    pub working: Option<(String, Step)>,
    /// Pack jobs waiting their turn, in order. The whole job, not just the
    /// pack: a stopped job stays in the channel, and must not run in place
    /// of the other kind asked for the same pack since.
    pub queued: Vec<Job>,
    /// The last failure of each pack, until it's tried again.
    pub failed: Vec<(String, InstallError)>,
    /// Counts the set-aside packs discarded. Each one's dictionaries left
    /// every set, which nothing else here tells.
    pub discarded: u64,
    /// Changes whenever anything above does.
    pub revision: u64,
}

/// Gets on the network, unless cancelled: `Device::reach`.
pub(crate) type Reach = dyn Fn(&dyn Fn() -> bool) -> Result<Option<Hold>, NetworkError> + Send + Sync;
/// A job and the battery reading taken when it was asked for.
type Queued = (Job, Option<Battery>);

/// Reads the bytes free on the storage holding a path.
type FreeSpace = dyn Fn(&Path) -> io::Result<u64> + Send + Sync;

/// What downloads ask of the device; tests replace it.
pub(crate) struct Device {
    /// Gets on the network; in Automatic Wi-Fi mode, holds Wi-Fi on.
    pub reach: Box<Reach>,
    /// Keeps the device awake while the guard lives.
    pub keep_awake: KeepAwake,
    pub free_space: Box<FreeSpace>,
    /// Free space kept on top of the archive and unpacked files.
    pub space_margin: u64,
}

struct State {
    status: Status,
    /// Set-aside packs waiting to be discarded. Not among `status.queued`:
    /// no row shows this cleanup, and it must not refuse the pack's next job.
    discards: Vec<String>,
    /// When `status.catalog` was fetched.
    fetched: Option<Instant>,
    waker: Option<Waker>,
    /// Paces the running job's progress.
    pacer: Pacer,
}

/// The catalog and downloads, shared by the screens that show them. One
/// job runs at a time on `verso-dict-download`; the others wait in order.
pub struct Downloads {
    folder: Folder,
    source: Source,
    app: Version,
    timeouts: Timeouts,
    device: Device,
    service: Arc<Service>,
    /// Set by Cancel for the running job.
    cancel: AtomicBool,
    state: Mutex<State>,
    jobs: Mutex<Option<mpsc::Sender<Queued>>>,
}

impl Downloads {
    pub fn new(
        store: &Store,
        network: Arc<dyn Network>,
        keep_awake: KeepAwake,
        app: Version,
        source: Source,
    ) -> Arc<Self> {
        let device = Device {
            reach: Box::new(move |cancelled| {
                network::reach(&*network, "a dictionary download", CONNECT_WAIT, cancelled).map_err(Into::into)
            }),
            keep_awake,
            free_space: Box::new(store.paths().free_space),
            space_margin: store.paths().space_margin,
        };
        let folder = Folder::new(store.dictionary_downloads_dir());
        Arc::new(Self::with(folder, source, app, device, Service::shared(store)))
    }

    pub(crate) fn with(folder: Folder, source: Source, app: Version, device: Device, service: Arc<Service>) -> Self {
        let state = State {
            status: Status::default(),
            discards: Vec::new(),
            fetched: None,
            waker: None,
            pacer: Pacer::default(),
        };
        Self {
            folder,
            source,
            app,
            timeouts: Timeouts::default(),
            device,
            service,
            cancel: AtomicBool::new(false),
            state: Mutex::new(state),
            jobs: Mutex::new(None),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock_unpoisoned()
    }

    pub fn status(&self) -> Status {
        self.lock().status.clone()
    }

    pub fn revision(&self) -> u64 {
        self.lock().status.revision
    }

    /// Reads the saved catalog and `installed.json` in the background,
    /// without the network.
    pub fn load_saved(self: &Arc<Self>, waker: &Waker) {
        if !self.lock().status.loaded {
            self.queue(Job::Load, None, waker);
        }
    }

    /// Fetches the catalog in the background (the saved one shows first).
    pub fn fetch_catalog(self: &Arc<Self>, waker: &Waker) {
        {
            let mut state = self.lock();
            if state.status.fetching {
                return;
            }
            state.status.fetching = true;
        }
        self.queue(Job::Catalog, None, waker);
    }

    /// Installs or updates pack `id` in the background. `battery` is the
    /// platform's reading (None: unknown, allowed).
    pub fn install(self: &Arc<Self>, id: &str, battery: Option<Battery>, waker: &Waker) {
        let job = Job::Install(id.into());
        if self.enqueue(&job) {
            self.queue(job, battery, waker);
        }
    }

    /// Removes pack `id` in the background.
    pub fn remove(self: &Arc<Self>, id: &str, waker: &Waker) {
        let job = Job::Remove(id.into());
        if self.enqueue(&job) {
            self.queue(job, None, waker);
        }
    }

    /// Sets pack `id` aside for an Undo in the background.
    pub fn set_aside(self: &Arc<Self>, id: &str, waker: &Waker) {
        let job = Job::SetAside(id.into());
        if self.enqueue(&job) {
            self.queue(job, None, waker);
        }
    }

    /// Puts a set-aside pack `id` back in the background.
    pub fn restore(self: &Arc<Self>, id: &str, waker: &Waker) {
        if self.enqueue_restore(id) {
            self.queue(Job::Restore(id.into()), None, waker);
        }
    }

    /// Deletes a set-aside pack's kept files in the background and forgets
    /// its dictionaries in every set; its Undo offer went away. It runs
    /// after the jobs asked for before it, so the set-aside may still be
    /// queued. A failure is only logged: the copy then goes with the next
    /// set-aside or a restart.
    pub fn discard(self: &Arc<Self>, id: &str, waker: &Waker) {
        self.lock().discards.push(id.into());
        self.queue(Job::Discard(id.into()), None, waker);
    }

    /// Notes an Undo for pack `id`. A set-aside that hasn't started yet (it
    /// waits behind a download) is dropped instead, which is the Undo; one
    /// that is running gets the restore queued behind it, where `enqueue`
    /// would refuse a second job for the pack and lose the Undo. True when
    /// the restore was queued and must be sent to the thread.
    fn enqueue_restore(&self, id: &str) -> bool {
        let mut state = self.lock();
        let status = &mut state.status;
        let set_aside = Job::SetAside(id.into());
        if let Some(at) = status.queued.iter().position(|q| *q == set_aside) {
            status.queued.remove(at);
            status.revision += 1;
            self.wake(state);
            return false;
        }
        let behind = status.working.as_ref().is_some_and(|(w, step)| w == id && *step == Step::Removing)
            && !status.queued.iter().any(|q| q.pack() == Some(id));
        if !behind {
            drop(state);
            return self.enqueue(&Job::Restore(id.into()));
        }
        status.queued.push(Job::Restore(id.into()));
        status.failed.retain(|(f, _)| f != id);
        status.revision += 1;
        true
    }

    /// Stops pack `id`'s job: a queued one never starts, a running one
    /// stops at its next step (a download within the idle timeout).
    pub fn cancel(&self, id: &str) {
        let mut state = self.lock();
        if state.status.queued.contains(&Job::SetAside(id.into())) {
            // The pack stays, and so must a copy that a later removal keeps.
            state.discards.retain(|d| d != id);
        }
        state.status.queued.retain(|q| q.pack() != Some(id));
        if state.status.working.as_ref().is_some_and(|(working, _)| working == id) {
            self.cancel.store(true, Ordering::Relaxed);
        }
        state.status.revision += 1;
    }

    /// Adds a pack's `job` to the queue unless one for its pack is already
    /// there or running.
    fn enqueue(&self, job: &Job) -> bool {
        let Some(id) = job.pack() else { return false };
        let mut state = self.lock();
        let status = &mut state.status;
        if status.queued.iter().any(|q| q.pack() == Some(id)) || status.working.as_ref().is_some_and(|(w, _)| w == id) {
            return false;
        }
        status.queued.push(job.clone());
        status.failed.retain(|(f, _)| f != id);
        status.revision += 1;
        true
    }

    /// Sends a job to the thread, starting it on first use. It holds only a
    /// weak reference, and ends when `Downloads` is dropped.
    fn queue(self: &Arc<Self>, job: Job, battery: Option<Battery>, waker: &Waker) {
        self.lock().waker = Some(waker.clone());
        let mut jobs = self.jobs.lock_unpoisoned();
        if jobs.is_none() {
            let (tx, rx) = mpsc::channel::<Queued>();
            let this = Arc::downgrade(self);
            let spawned = std::thread::Builder::new().name("verso-dict-download".into()).spawn(move || {
                let _exit = DiedOnPanic(this.clone());
                for (job, battery) in rx {
                    let Some(this) = Weak::upgrade(&this) else { break };
                    this.run(&job, battery);
                }
            });
            match spawned {
                Ok(_) => *jobs = Some(tx),
                Err(e) => {
                    log::error!("starting dictionary downloads: {e}");
                    // Undo what asking for the job set, or it would block
                    // every later try this session.
                    drop(jobs);
                    let mut state = self.lock();
                    match &job {
                        Job::Catalog => state.status.fetching = false,
                        Job::Load => {}
                        Job::Discard(id) => state.discards.retain(|d| d != id),
                        _ => state.status.queued.retain(|q| q != &job),
                    }
                    state.status.revision += 1;
                    return self.wake(state);
                }
            }
        }
        if let Some(tx) = jobs.as_ref() {
            let _ = tx.send((job, battery));
        }
    }

    /// The thread panicked in a job: fails what it did and what waited for
    /// it, and lets the next request start another.
    fn thread_died(&self) {
        // Held throughout, so that no job goes to a new thread before the
        // dead one's are cleared.
        let mut jobs = self.jobs.lock_unpoisoned();
        *jobs = None;
        let stopped = storage("the download thread stopped");
        let mut state = self.lock();
        state.discards.clear();
        let status = &mut state.status;
        if std::mem::take(&mut status.fetching) {
            status.catalog_error = Some(stopped.clone());
        }
        let waiting = std::mem::take(&mut status.queued);
        let ended = status.working.take().map(|(id, _)| id);
        for id in ended.into_iter().chain(waiting.iter().filter_map(Job::pack).map(str::to_owned)) {
            status.failed.retain(|(f, _)| *f != id);
            status.failed.push((id, stopped.clone()));
        }
        status.revision += 1;
        self.cancel.store(false, Ordering::Relaxed);
        self.wake(state);
    }

    fn wake(&self, state: MutexGuard<'_, State>) {
        let waker = state.waker.clone();
        drop(state);
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Runs one job on this thread and publishes how it ended.
    pub(crate) fn run(&self, job: &Job, battery: Option<Battery>) {
        self.load();
        let id = match job {
            Job::Load => return,
            Job::Catalog => {
                let result = self.fetch();
                let mut state = self.lock();
                state.status.fetching = false;
                state.status.catalog_error = result.err();
                state.status.revision += 1;
                return self.wake(state);
            }
            Job::Discard(id) => return self.discard_now(id),
            Job::Install(id) | Job::Remove(id) | Job::SetAside(id) | Job::Restore(id) => id,
        };
        {
            let mut state = self.lock();
            // Cancelled while queued (perhaps then asked for again as the
            // other kind of job, which runs from its own place in the channel).
            let Some(at) = state.status.queued.iter().position(|q| q == job) else { return };
            state.status.queued.remove(at);
            let step = match job {
                Job::Remove(_) | Job::SetAside(_) => Step::Removing,
                Job::Restore(_) => Step::Installing,
                _ => Step::Preparing,
            };
            state.status.working = Some((id.clone(), step));
            state.status.revision += 1;
            self.cancel.store(false, Ordering::Relaxed);
            self.wake(state);
        }
        let started = Instant::now();
        let result = match job {
            Job::Install(_) => self.install_now(id, battery),
            Job::SetAside(_) => self.set_aside_now(id),
            Job::Restore(_) => self.restore_now(id),
            _ => self.remove_now(id),
        };
        match &result {
            Ok(()) => log::info!("{job:?}: done in {:?}", started.elapsed()),
            Err(e) => log::warn!("{job:?}: stopped after {:?}: {e:?}", started.elapsed()),
        }
        let installed = Installed::read(&self.folder);
        let mut state = self.lock();
        state.status.working = None;
        state.status.installed = installed;
        if let Err(e) = result
            && e != InstallError::Cancelled
        {
            state.status.failed.push((id.clone(), e));
        }
        state.status.revision += 1;
        self.cancel.store(false, Ordering::Relaxed);
        self.wake(state);
    }

    /// Reads the saved catalog and `installed.json` once, on this thread.
    fn load(&self) {
        if self.lock().status.loaded {
            return;
        }
        let saved = fs::read(self.folder.catalog()).ok().zip(fs::read_to_string(self.folder.signature()).ok());
        let catalog = saved.and_then(|(bytes, signature)| {
            verso_update::verify_catalog(&bytes, &signature, &self.source.keys())
                .map_err(|e| log::warn!("the saved dictionary catalog was refused: {e}"))
                .ok()
        });
        let installed = Installed::read(&self.folder);
        let mut state = self.lock();
        state.status.loaded = true;
        if state.status.catalog.is_none() {
            state.status.catalog = catalog.map(Arc::new);
        }
        state.status.installed = installed;
        state.status.revision += 1;
        self.wake(state);
    }

    /// Fetches, verifies and saves the catalog. The signature is checked
    /// over the raw bytes before anything parses them. A catalog older than
    /// the one shown (the saved one after [`Self::load`]) is refused, as a
    /// replayed manifest is: pack versions are unordered hashes, so an old
    /// catalog would offer its packs as updates and install them over newer
    /// ones. Its signed `generated` date orders them.
    fn fetch(&self) -> Result<Arc<Catalog>, InstallError> {
        let cancelled = || self.cancel.load(Ordering::Relaxed);
        let _hold = (self.device.reach)(&cancelled).map_err(InstallError::Network)?;
        let client = Client::new(self.timeouts.connect, self.timeouts.total, self.source.https_only());
        let fetch = |e: FetchError| InstallError::Network(e.into());
        let bytes = client.get(&self.source.url, MAX_CATALOG_BYTES as u64).map_err(fetch)?;
        let signature = client.get(&self.source.signature_url(), MAX_SIGNATURE_BYTES as u64).map_err(fetch)?;
        let signature = String::from_utf8(signature)
            .map_err(|_| InstallError::Network(NetworkError::Release(verso_update::Error::BadSignatureFile)))?;
        let catalog = verso_update::verify_catalog(&bytes, &signature, &self.source.keys())
            .map_err(|e| InstallError::Network(e.into()))?;
        log::info!("dictionary catalog {}: {} packs", catalog.generated, catalog.packs.len());
        let shown = self.lock().status.catalog.as_ref().map(|c| c.generated.clone());
        // `YYYY-MM-DD` (checked by the parser), so strings order as dates.
        if let Some(shown) = shown
            && catalog.generated < shown
        {
            return Err(InstallError::Stale(catalog.generated, shown));
        }
        // The signature first: a crash in between leaves a pair that fails
        // verification, so no saved catalog rather than a wrong one.
        let saved = fs::create_dir_all(&self.folder.root)
            .map_err(anyhow::Error::from)
            .and_then(|()| atomic_bytes(&self.folder.signature(), signature.as_bytes()))
            .and_then(|()| atomic_bytes(&self.folder.catalog(), &bytes));
        if let Err(e) = saved {
            log::warn!("saving the dictionary catalog: {e:#}");
        }
        let catalog = Arc::new(catalog);
        self.set_catalog(catalog.clone());
        Ok(catalog)
    }

    /// Publishes a newly verified catalog.
    pub(crate) fn set_catalog(&self, catalog: Arc<Catalog>) {
        let mut state = self.lock();
        state.status.catalog = Some(catalog);
        state.status.fresh = true;
        state.fetched = Some(Instant::now());
        state.status.revision += 1;
        self.wake(state);
    }

    /// Reports a step; an error when the job was cancelled. Download
    /// progress is paced by [`Pacer`].
    fn step(&self, id: &str, step: Step) -> Result<(), InstallError> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(InstallError::Cancelled);
        }
        let mut state = self.lock();
        let progress = match step {
            Step::Downloading { done, total } => Some((done, total)),
            _ => None,
        };
        let shown = matches!(&state.status.working, Some((w, s)) if w == id && *s == step);
        if state.pacer.due(progress, Instant::now()) && !shown {
            state.status.working = Some((id.into(), step));
            state.status.revision += 1;
            self.wake(state);
        }
        Ok(())
    }

    fn install_now(&self, id: &str, battery: Option<Battery>) -> Result<(), InstallError> {
        // Refused before anything is downloaded.
        if let Some(b) = battery
            && !b.charging
            && b.percent < MIN_BATTERY
        {
            return Err(InstallError::LowBattery(b.percent));
        }
        let cancelled = || self.cancel.load(Ordering::Relaxed);
        let hold = (self.device.reach)(&cancelled);
        self.step(id, Step::Preparing)?;
        let _hold = hold.map_err(InstallError::Network)?;
        let recent = {
            let state = self.lock();
            state.status.catalog.clone().filter(|_| state.fetched.is_some_and(|t| t.elapsed() < CATALOG_FRESH))
        };
        let catalog = match recent {
            Some(catalog) => catalog,
            None => self.fetch()?,
        };
        let pack = catalog.pack(id).cloned().ok_or(InstallError::NotOffered)?;
        if pack.min_app > self.app {
            return Err(InstallError::UpdateVerso(pack.min_app));
        }
        if Installed::read(&self.folder).pack(id).is_some_and(|p| p.version == pack.version) {
            return Ok(());
        }

        let downloads = self.folder.download_dir();
        fs::create_dir_all(&downloads).map_err(io_error)?;
        // Named by its hash, so a part of another version is never continued.
        let archive = downloads.join(format!("{}.tar.gz", pack.sha256));
        forget_other_downloads(&downloads, std::slice::from_ref(&archive));
        let have = fs::metadata(&archive).map_or(0, |m| m.len()).min(pack.download);
        let needed = pack.download - have + pack.unpacked + self.device.space_margin;
        let free = (self.device.free_space)(&self.folder.root).map_err(storage)?;
        if free < needed {
            return Err(InstallError::NotEnoughSpace { needed, free });
        }

        let _awake = (self.device.keep_awake)();
        let client = Client::for_downloads(self.timeouts.connect, self.timeouts.idle, self.source.https_only());
        let url = archive_url(&self.source.url, &pack.archive);
        let total = pack.download;
        let saved =
            client.save(&url, &archive, total, &mut |done| self.step(id, Step::Downloading { done, total }).is_ok());
        match saved {
            Ok(()) => {}
            Err(SaveError::Cancelled) => return Err(InstallError::Cancelled),
            // `save` never stalls (only `save_chunked` asks before writing).
            Err(SaveError::Stalled) => return Err(InstallError::Cancelled),
            Err(SaveError::Fetch(e)) => return Err(InstallError::Download(e)),
            Err(SaveError::Io(e)) => {
                if e.kind() == io::ErrorKind::StorageFull {
                    let _ = fs::remove_file(&archive);
                }
                return Err(io_error(e));
            }
        }
        if let Err(e) = check_archive(&archive, &pack) {
            let _ = fs::remove_file(&archive);
            return Err(e);
        }

        self.step(id, Step::Unpacking)?;
        // One job at a time: anything staged is left from an earlier try.
        remove_all(&self.folder.root.join(".staging"));
        let staged = self.folder.staging(id);
        let unpacked = fs::create_dir_all(staged.parent().unwrap())
            .map_err(io_error)
            .and_then(|()| fs::File::open(&archive).map_err(io_error))
            .and_then(|file| unpack(BufReader::new(file), &pack, &staged, &|| self.cancel.load(Ordering::Relaxed)));
        if let Err(e) = unpacked {
            remove_all(&staged);
            if matches!(e, InstallError::Damaged(_) | InstallError::DiskFull) {
                let _ = fs::remove_file(&archive);
            }
            return Err(e);
        }

        // Past this point the install finishes even if cancelled.
        if let Err(e) = self.step(id, Step::Installing) {
            remove_all(&staged);
            return Err(e);
        }
        let installed = self.service.install(pack, staged.clone());
        remove_all(&staged);
        installed.map_err(storage)?;
        let _ = fs::remove_file(&archive);
        Ok(())
    }

    fn remove_now(&self, id: &str) -> Result<(), InstallError> {
        if !self.folder.pack(id).is_dir() {
            return Err(InstallError::NotInstalled);
        }
        self.service.remove(id).map_err(storage)
    }

    fn set_aside_now(&self, id: &str) -> Result<(), InstallError> {
        if !self.folder.pack(id).is_dir() {
            return Err(InstallError::NotInstalled);
        }
        self.service.set_aside(id).map_err(storage)
    }

    fn restore_now(&self, id: &str) -> Result<(), InstallError> {
        if !self.folder.removed(id).is_dir() {
            return Err(InstallError::NotSetAside);
        }
        self.service.restore(id).map_err(storage)
    }

    fn discard_now(&self, id: &str) {
        {
            let mut state = self.lock();
            // Its set-aside was cancelled while queued.
            let Some(at) = state.discards.iter().position(|d| d == id) else { return };
            state.discards.remove(at);
        }
        // Nothing to do after a set-aside that failed.
        if !self.folder.removed(id).is_dir() {
            return;
        }
        if let Err(e) = self.service.discard(id) {
            return log::warn!("dictionary {id}: discarding the set-aside copy: {e:#}");
        }
        let mut state = self.lock();
        state.status.discarded += 1;
        state.status.revision += 1;
        self.wake(state);
    }
}

/// Tells [`Downloads`] when a panic ends its thread, once the thread has let
/// go of its jobs. Only the phone goes on after one: the Kindle and Kobo
/// builds abort.
struct DiedOnPanic(Weak<Downloads>);

impl Drop for DiedOnPanic {
    fn drop(&mut self) {
        if std::thread::panicking()
            && let Some(downloads) = self.0.upgrade()
        {
            downloads.thread_died();
        }
    }
}

/// Whether a file can be called `name` here, once it is a safe path.
fn usable(name: &str) -> bool {
    disk::not_a_device(name.to_owned()) == name
}

/// Checks a downloaded archive's size and hash against the catalog.
fn check_archive(path: &Path, pack: &Pack) -> Result<(), InstallError> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path).map_err(io_error)?;
    let mut hasher = Sha256::new();
    let size = io::copy(&mut file, &mut hasher).map_err(io_error)?;
    let hash: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if size != pack.download || hash != pack.sha256 {
        return Err(InstallError::Damaged(format!("{}: the archive doesn't match the catalog", pack.id)));
    }
    Ok(())
}

/// Unpacks a pack's `.tar.gz`, already checked against the catalog's hash,
/// into `dest` (which must not exist). The catalog's signature vouches
/// for the archive, but it's still read like a stranger's: only plain
/// files at the top with safe names, each once, at most the catalog's
/// unpacked size in all, and a `pack.json` naming this pack and version.
fn unpack(archive: impl Read, pack: &Pack, dest: &Path, cancelled: &dyn Fn() -> bool) -> Result<(), InstallError> {
    let damaged = |why: String| InstallError::Damaged(format!("{}: {why}", pack.id));
    let corrupt = |e: io::Error| damaged(format!("can't be read ({e})"));
    fs::create_dir(dest).map_err(io_error)?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    let mut seen = std::collections::BTreeSet::new();
    let mut total = 0u64;
    let mut buf = vec![0; 64 * 1024];
    for entry in tar.entries().map_err(corrupt)? {
        if cancelled() {
            return Err(InstallError::Cancelled);
        }
        let mut entry = entry.map_err(corrupt)?;
        let name =
            String::from_utf8(entry.path_bytes().into_owned()).map_err(|_| damaged("a name isn't UTF-8".into()))?;
        if !entry.header().entry_type().is_file() {
            return Err(damaged(format!("{name:?} isn't a plain file")));
        }
        if name.contains('/') || name.starts_with('.') || !verso_update::is_safe_path(&name) || !usable(&name) {
            return Err(damaged(format!("unsafe name {name:?}")));
        }
        if !seen.insert(name.clone()) || seen.len() > MAX_FILES {
            return Err(damaged(format!("{name:?} repeats, or too many files")));
        }
        let mut out = fs::OpenOptions::new().write(true).create_new(true).open(dest.join(&name)).map_err(io_error)?;
        loop {
            let n = entry.read(&mut buf).map_err(corrupt)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > pack.unpacked {
                return Err(damaged("larger than the catalog says".into()));
            }
            if cancelled() {
                return Err(InstallError::Cancelled);
            }
            out.write_all(&buf[..n]).map_err(io_error)?;
        }
        out.sync_all().map_err(io_error)?;
    }
    match read_pack_file(dest).map_err(io_error)? {
        Some(file) if file.id == pack.id && file.version == pack.version => Ok(()),
        _ => Err(damaged("pack.json doesn't name this pack".into())),
    }
}

#[cfg(test)]
mod tests;
