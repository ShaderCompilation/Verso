//! Persisted phone document locations. Only the import worker writes linked.json.
//! A display path names a version of a document. Publish its route before
//! publishing that path to the library, never reusing a path for new bytes.
//! If the process dies between the writes, the next listing can retry missing
//! additions and retire orphan paths without ever opening a replacement as the
//! old book. Only library.json assigns reading and annotation identities.
//!
//! `discovery` takes the listings: it adds documents by name, then reads them.
//! `ops` changes original folders and files through the same provider, then
//! reconciles the identities it actually finds with the library.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io;
use std::os::fd::FromRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use verso_core::library::format::BookFormat;
use verso_core::library::intake::Hasher;
use verso_core::library::source::{self, Opener};
use verso_core::library::{Stamp, format};
use verso_core::lock::MutexExt;
use verso_core::store::read_checked;

use crate::{ImportError, import};

mod discovery;
mod ops;
pub(crate) use discovery::Discovery;
pub(crate) use ops::FileAction;

/// What the provider allows on one of its documents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct DocumentCapabilities {
    pub can_create_folder: bool,
    pub can_rename: bool,
    pub can_move: bool,
    pub can_delete: bool,
}

/// One document as the provider reports it now.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ProviderDocument {
    pub id: String,
    pub name: String,
    pub folder: bool,
    pub size: Option<u64>,
    pub modified_ms: Option<u64>,
    pub mime_type: Option<String>,
    pub capabilities: DocumentCapabilities,
}

/// Why a provider call didn't answer cleanly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ProviderProblem {
    Access,
    Missing,
    Unavailable,
    Loading,
    Partial,
    Unsupported,
}

/// The direct children of a folder.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ProviderListing {
    pub documents: Vec<ProviderDocument>,
    pub problem: Option<ProviderProblem>,
}

/// One document looked up on its own.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ProviderDocumentReply {
    pub document: Option<ProviderDocument>,
    pub problem: Option<ProviderProblem>,
}

/// The outcome of a provider mutation. The provider may return the resulting
/// document ID; callers still list the folder to learn what actually changed.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ProviderMutation {
    pub document_id: Option<String>,
    pub problem: Option<ProviderProblem>,
}

/// The only provider calls. The tree URI and document ID are opaque to Rust.
/// All may block and are called from worker threads that may be left behind.
#[uniffi::export(rust, foreign)]
pub trait BookSource: Send + Sync {
    /// A detached read-only descriptor that Rust owns and closes, or a negative errno.
    fn open_book(&self, tree_uri: String, document_id: String) -> i32;
    /// The document's modification time now, read as for a listing. None when
    /// the provider doesn't know it or doesn't say.
    fn modified_ms(&self, tree_uri: String, document_id: String) -> Option<u64>;
    /// The chosen folder's own document and its capabilities.
    fn root_document(&self, tree_uri: String) -> ProviderDocumentReply;
    /// The folder's direct children, with their capabilities.
    fn document_children(&self, tree_uri: String, document_id: String) -> ProviderListing;
    /// Delete only an unchanged, non-directory document. Never delete a folder.
    fn delete_original_book(&self, tree_uri: String, expected: ProviderDocument) -> ProviderMutation;
    /// Creates an empty folder below `parent_id`.
    fn create_folder(&self, tree_uri: String, parent_id: String, name: String) -> ProviderMutation;
    /// Renames one document in its current folder.
    fn rename_document(&self, tree_uri: String, document_id: String, name: String) -> ProviderMutation;
    /// Moves one document below another folder in the same chosen tree.
    fn move_document(
        &self,
        tree_uri: String,
        document_id: String,
        from_parent_id: String,
        to_parent_id: String,
    ) -> ProviderMutation;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct LinkedDocument {
    /// The provider's document ID.
    pub id: String,
    /// The names of the folders it is in, from the chosen folder down.
    pub folders: Vec<String>,
    pub name: String,
    /// None when the provider doesn't know: a wrong one, 0 included, can keep
    /// the book from opening or a change from being noticed.
    pub size: Option<u64>,
    pub modified_ms: Option<u64>,
    /// The provider's MIME type. It only names the format of a file whose
    /// name doesn't, and is dropped for every other: providers get it wrong.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[uniffi(default = None)]
    pub mime_type: Option<String>,
}

impl LinkedDocument {
    /// The file name in the display path: the document's own, with the
    /// extension of its type when it has none, as an import names it.
    fn file_name(&self) -> String {
        match self.mime_type.as_deref().and_then(import::mime_extension) {
            Some(extension) => format!("{}.{extension}", self.name),
            None => self.name.clone(),
        }
    }

    /// Without what providers write for "unknown", and without a MIME type
    /// that names nothing, so that neither makes a document look changed.
    fn normalized(mut self) -> Self {
        self.size = self.size.filter(|&size| size > 0);
        self.modified_ms = self.modified_ms.filter(|&ms| ms > 0);
        let extension = self.mime_type.as_deref().and_then(import::mime_extension);
        // Logs and source code are plain text too, and no books.
        let other = || {
            let own = format::split_name(&self.name).1.unwrap_or_default();
            own.chars().all(|c| c.is_ascii_alphanumeric()) && own.contains(|c: char| c.is_ascii_alphabetic())
        };
        if BookFormat::is_book(Path::new(&self.name)) || extension.is_none() || (extension == Some("txt") && other()) {
            self.mime_type = None;
        }
        self
    }

    /// Whether the provider says enough to notice that it changed.
    fn dated(&self) -> bool {
        self.size.is_some() && self.modified_ms.is_some()
    }

    /// Whether the provider still shows the same content.
    fn same_content(&self, other: &Self) -> bool {
        self.dated() && (self.size, self.modified_ms) == (other.size, other.modified_ms)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct LinkedFolder {
    pub uri: String,
    pub authority: String,
    pub label: String,
}

/// Documents seen in one chosen folder. An incomplete listing only adds and
/// updates. Only a complete successful one, with every document of the folder,
/// can retire what it doesn't have. Submit overlapping folders' complete
/// listings together, so a move is independent of enumeration order.
#[derive(Clone, Debug, uniffi::Record)]
pub struct LinkedListing {
    pub folder: LinkedFolder,
    pub complete: bool,
    pub documents: Vec<LinkedDocument>,
    /// Relative directory components, including [] for the chosen root on complete walks.
    pub directories: Vec<Vec<String>>,
}

/// A listed document that didn't get into the library, or a known book whose
/// document can't be read now (it stays as it was). [`ImportError::Io`] comes
/// from the provider or its storage and may pass; every other reason lasts
/// until the document changes.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct LinkFailure {
    /// The provider's authority and the document's ID in it.
    pub authority: String,
    pub id: String,
    pub name: String,
    pub error: ImportError,
}

/// One original folder or book selected for a file operation.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LinkedFileTarget {
    /// A folder's library path below its chosen folder (not the root itself).
    Folder { path: String },
    /// A linked book's library id.
    Book { id: String },
}

/// Why a linked file operation (or part of it) didn't change an item.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LinkedFileError {
    NotLinked,
    InvalidName,
    RootProtected,
    AlreadyExists,
    AlreadyHere,
    Unsupported,
    InsideItself,
    NotFound,
    Access,
    /// The provider's listing was incomplete or changed under the operation.
    Unverifiable,
    /// The thing to undo or continue with is no longer as it was left.
    Stale,
    Failed {
        message: String,
    },
}

/// One item that failed in a batch.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LinkedFileFailure {
    pub target: LinkedFileTarget,
    pub error: LinkedFileError,
}

/// Where one item started and where it actually ended up.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LinkedFileEdit {
    pub target: LinkedFileTarget,
    pub result: LinkedFileTarget,
}

/// A missing confirmation id means the provider cannot safely delete the selection.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LinkedDeletePreview {
    pub books: u32,
    pub folders: u32,
    pub confirmation: Option<u64>,
}

/// What a linked file operation actually changed.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LinkedFileChange {
    pub preview: Option<LinkedDeletePreview>,
    pub deleted_ids: Vec<String>,
    pub edits: Vec<LinkedFileEdit>,
    pub failures: Vec<LinkedFileFailure>,
    /// The operation's request id while Undo is available for it.
    pub undo: Option<u64>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Route {
    authority: String,
    document: LinkedDocument,
    /// The chosen folders that reach it. The first shows it, and
    /// `document.folders` are below that one.
    grants: Vec<String>,
    size: u64,
    // During recovery a duplicate fingerprint alone cannot identify a rename.
    previous: Option<PathBuf>,
}

impl Route {
    /// The stamp the book was added with.
    fn stamp(&self) -> Stamp {
        let modified_ms = self.document.modified_ms.unwrap_or_default();
        Stamp {
            size: self.size,
            modified_secs: modified_ms / 1000,
            modified_nanos: (modified_ms % 1000) as u32 * 1_000_000,
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Directory {
    version: u32,
    next: u64,
    folders: Vec<LinkedFolder>,
    routes: BTreeMap<PathBuf, Route>,
}

enum Recovery {
    Running,
    Returned(String),
    Scanning(String),
}

pub(crate) struct Links {
    file: PathBuf,
    prefix: PathBuf,
    directory: OnceLock<Result<Mutex<Arc<Directory>>, String>>,
    pending: Mutex<Option<(PathBuf, Route)>>,
    /// Paths whose document was found changed: the next listing reads them
    /// again, even one with the old size and date.
    stale: Mutex<HashSet<PathBuf>>,
    /// Keep edits blocked until a late mutation returns and a scan begun
    /// afterwards has reconciled the affected folder.
    recovery: Mutex<Option<Recovery>>,
    registration: Mutex<Option<source::Registration>>,
    /// The Android provider, also used for original file operations.
    book_source: Mutex<Option<Arc<dyn BookSource>>>,
    /// Counts [`Links::stop`].
    stops: AtomicU64,
}

struct PhoneOpener(std::sync::Weak<Links>, Arc<dyn BookSource>);
impl PhoneOpener {
    fn links(&self) -> io::Result<Arc<Links>> {
        self.0.upgrade().ok_or(io::ErrorKind::NotConnected.into())
    }

    fn route(&self, path: &Path) -> io::Result<Route> {
        let links = self.links()?;
        if let Some(route) = links.pending(path) {
            return Ok(route);
        }
        links
            .directory()
            .map_err(io::Error::other)?
            .lock_unpoisoned()
            .routes
            .get(path)
            .cloned()
            // The library names it, so a newer listing replaced the route.
            .ok_or_else(|| source::stale("the document was listed again"))
    }
}

impl Opener for PhoneOpener {
    fn open(&self, path: &Path) -> io::Result<File> {
        let route = self.route(path)?;
        let mut error: Option<io::Error> = None;
        for uri in route.grants {
            match self.1.open_book(uri, route.document.id.clone()) {
                // SAFETY: Kotlin detached the descriptor for us.
                fd if fd >= 0 => return Ok(unsafe { File::from_raw_fd(fd) }),
                errno => {
                    let failed = io::Error::from_raw_os_error(errno.saturating_neg());
                    // A grant that still works and finds nothing says the most.
                    if error.is_none() || failed.kind() == io::ErrorKind::NotFound {
                        error = Some(failed);
                    }
                }
            }
        }
        Err(error.unwrap_or_else(|| io::ErrorKind::PermissionDenied.into()))
    }

    fn check(&self, path: &Path, file: &File, size: u64, staged: bool) -> io::Result<()> {
        let links = self.links()?;
        // Being added: what is read now becomes what is expected.
        if links.pending(path).is_some() {
            return Ok(());
        }
        let route = self.route(path)?;
        let moved_on = || {
            let listed = route.document.modified_ms?;
            // The provider's own file still has the listed date: no need to
            // ask. The size is compared below, before this.
            if !staged && modified_ms(file) == Some(listed) {
                return Some(false);
            }
            let now = route.grants.iter().find_map(|uri| self.1.modified_ms(uri.clone(), route.document.id.clone()))?;
            Some(now != listed)
        };
        // A provider can stop reporting a date after it revealed a change.
        // Only a new listing can establish the identity of those bytes.
        if links.stale.lock_unpoisoned().contains(path)
            || (size != route.size && !(staged && route.size == 0))
            || moved_on() == Some(true)
        {
            self.changed(path);
            return Err(source::stale("the document changed since it was listed"));
        }
        Ok(())
    }

    fn changed(&self, path: &Path) {
        if let Some(links) = self.0.upgrade() {
            links.mark_changed(path);
        }
    }

    fn stamp(&self, path: &Path) -> io::Result<Stamp> {
        Ok(self.route(path)?.stamp())
    }
}

/// The open file's date as a provider lists one: whole milliseconds, where 0
/// means unknown. One that lists whole seconds just gets asked, unless the
/// file has no fraction either.
fn modified_ms(file: &File) -> Option<u64> {
    let meta = file.metadata().ok().filter(|meta| meta.is_file())?;
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok().filter(|&ms| ms > 0)
}

fn invalid(detail: impl ToString) -> ImportError {
    ImportError::Io { detail: detail.to_string() }
}

impl Links {
    pub(crate) fn load(data: &Path) -> Arc<Self> {
        let file = data.join("linked.json");
        let mut hash = Hasher::new();
        hash.update(data.as_os_str().as_encoded_bytes());
        let prefix = Path::new(source::ROOT).join(&hash.finish()[..16]);
        Arc::new(Self {
            file,
            prefix,
            pending: Mutex::default(),
            stale: Mutex::default(),
            recovery: Mutex::default(),
            directory: OnceLock::new(),
            registration: Mutex::new(None),
            book_source: Mutex::new(None),
            stops: AtomicU64::new(0),
        })
    }

    fn pending(&self, path: &Path) -> Option<Route> {
        self.pending.lock_unpoisoned().as_ref().filter(|(p, _)| p == path).map(|(_, route)| route.clone())
    }

    /// Called only on workers. A reader racing initial restoration can also
    /// load the directory, without a round trip to the bridge dispatcher.
    fn directory(&self) -> Result<&Mutex<Arc<Directory>>, String> {
        self.directory
            .get_or_init(|| {
                // Corrupt or newer mappings must neither be overwritten nor block
                // opening the user's ordinary managed library.
                let directory = read_checked::<Directory>(&self.file)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_else(|| Directory { version: 1, next: 0, folders: Vec::new(), routes: BTreeMap::new() });
                if directory.version != 1 || !directory.routes.keys().all(|p| p.starts_with(&self.prefix)) {
                    return Err("invalid or incompatible linked.json".into());
                }
                Ok(Mutex::new(Arc::new(directory)))
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// The import thread's first job. A thread that died adding a book left it
    /// pending.
    pub(crate) fn restore(&self) {
        self.pending.lock_unpoisoned().take();
        if let Err(error) = self.directory() {
            log::warn!("restoring linked folders: {error}");
        }
    }

    pub(crate) fn install(self: &Arc<Self>, source: Option<Arc<dyn BookSource>>) -> io::Result<()> {
        let mut slot = self.registration.lock_unpoisoned();
        *slot = None;
        *self.book_source.lock_unpoisoned() = source.clone();
        if let Some(source) = source {
            *slot = Some(source::register(self.prefix.clone(), Arc::new(PhoneOpener(Arc::downgrade(self), source)))?);
        }
        Ok(())
    }

    pub(crate) fn book_source(&self) -> Option<Arc<dyn BookSource>> {
        self.book_source.lock_unpoisoned().clone()
    }

    pub(crate) fn begin_scan(&self) {
        let mut recovery = self.recovery.lock_unpoisoned();
        if let Some(Recovery::Returned(uri)) = recovery.as_mut() {
            *recovery = Some(Recovery::Scanning(std::mem::take(uri)));
        }
    }

    pub(crate) fn folders(&self) -> Result<Vec<LinkedFolder>, crate::MobileError> {
        let directory = self
            .directory
            .get()
            .ok_or(crate::MobileError::NotReady)?
            .as_ref()
            .map_err(|message| crate::MobileError::Io { message: message.clone() })?;
        Ok(directory.lock_unpoisoned().folders.clone())
    }

    /// The display path of a document listed in a chosen folder, if any.
    pub(crate) fn path_for_document(&self, authority: &str, document_id: &str) -> Option<PathBuf> {
        let directory = self.directory().ok()?;
        let directory = directory.lock_unpoisoned();
        directory
            .routes
            .iter()
            .find(|(_, route)| route.authority == authority && route.document.id == document_id)
            .map(|(path, _)| path.clone())
    }

    /// Whether the book at `path` is a file in the phone's own storage, which
    /// Android's provider opens without fetching anything. Not a cloud
    /// provider's, and not on an SD card, whose document IDs start otherwise.
    pub(crate) fn opens_early(&self, path: &Path) -> bool {
        let Some(Ok(directory)) = self.directory.get() else { return false };
        directory.lock_unpoisoned().routes.get(path).is_some_and(|route| {
            route.authority == "com.android.externalstorage.documents" && route.document.id.starts_with("primary:")
        })
    }

    /// The chosen folders that reach the document shown at `path`.
    pub(crate) fn folders_of(&self, path: &Path) -> Vec<LinkedFolder> {
        let Some(Ok(directory)) = self.directory.get() else { return Vec::new() };
        let directory = directory.lock_unpoisoned().clone();
        let Some(route) = directory.routes.get(path) else { return Vec::new() };
        directory.folders.iter().filter(|folder| route.grants.contains(&folder.uri)).cloned().collect()
    }

    /// The normalized root path (`/verso-linked/<store>/<tree_key>`) that the chosen folder
    /// `uri` is browsed under.
    pub(crate) fn root_of(&self, uri: &str) -> PathBuf {
        verso_core::library::collections::normalize(&self.prefix.join(discovery::tree_key(uri)))
    }

    /// Maps each linked folder's [root](Self::root_of) to its human-readable label.
    pub(crate) fn root_labels(&self) -> HashMap<PathBuf, String> {
        let Some(Ok(directory)) = self.directory.get() else { return HashMap::new() };
        let directory = directory.lock_unpoisoned();
        directory
            .folders
            .iter()
            .filter_map(|folder| {
                let label = folder.label.trim();
                if label.is_empty() {
                    return None;
                }
                Some((self.root_of(&folder.uri), label.to_owned()))
            })
            .collect()
    }

    /// The chosen folder that shows the book at `path`, for naming it when its access is lost.
    pub(crate) fn folder_for_path(&self, path: &Path) -> Option<LinkedFolder> {
        let directory = self.directory().ok()?;
        let directory = directory.lock_unpoisoned();
        let route = directory.routes.get(path)?;
        let shown = route.grants.first()?;
        directory.folders.iter().find(|folder| &folder.uri == shown).cloned()
    }

    pub(crate) fn mark_changed(&self, path: &Path) {
        self.stale.lock_unpoisoned().insert(path.to_owned());
    }

    /// Ends the reading of documents' contents that was asked for until now.
    pub(crate) fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn stops(&self) -> u64 {
        self.stops.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod ops_tests;
#[cfg(test)]
mod tests;
