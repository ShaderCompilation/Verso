//! User-made collections of books (`collections.json`), separate from the
//! folder view in `library::collections`.
//!
//! Collections hold book ids only — never paths — so files are never moved
//! and a book linked from a folder keeps its membership across unlink and
//! reconnect. Format 1 is
//! `{ "version": 1, "collections": [{ "id", "name", "books": [id, ...] }] }`.
//! Names are trimmed, at most `MAX_COLLECTION_NAME_CHARS` characters and
//! unique ignoring case across scripts (NFC + full case fold). Ids are stable
//! random hex strings, so renaming never changes a reference.
//!
//! Writes go through `Store::update_collections`-style edits serialized
//! under one lock and through `store::atomic_bytes`. A missing file is an
//! empty list. A file that can't be parsed or breaks the format's rules is
//! moved to `collections.json.bad`, logged, and reads empty, like
//! `catalogs.json`. A file from a newer version, one over the
//! size limit, or one that can't be read for I/O reasons is refused and left
//! untouched. `Store` caches the parsed document, so queries and edits don't
//! re-read and re-parse the file each time.
//! Unknown root and per-collection fields in version 1 are preserved when the
//! file is rewritten. A real delete (`Store::remove_books`) removes the book
//! from every collection; a merely missing file leaves its membership alone.

use super::{Store, atomic_bytes, set_aside};
use crate::lock::MutexExt;
use caseless::Caseless;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fmt;
use std::io::Read;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// The longest collection name, in characters (not bytes).
pub const MAX_COLLECTION_NAME_CHARS: usize = 50;
/// The most collections Verso keeps.
pub const MAX_COLLECTIONS: usize = 200;
/// The most books in one collection.
pub const MAX_COLLECTION_BOOKS: usize = 20_000;
/// The largest collections file read or written.
pub const MAX_COLLECTIONS_BYTES: u64 = 4 * 1024 * 1024;
/// Format written by this version. A newer file is left untouched.
pub const VERSION: u32 = 1;
/// The file name under the store's data folder.
pub const FILE: &str = "collections.json";
const MAX_ID_BYTES: usize = 64;

/// One collection: its stable id, display name and member book ids.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub books: Vec<String>,
    /// Unknown fields from a version 1 file, kept when the file is rewritten.
    #[serde(flatten)]
    extra: serde_json::Map<String, Value>,
}

/// Why a collection edit or read didn't happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollectionError {
    InvalidName,
    DuplicateName,
    NotFound,
    TooManyCollections,
    TooManyBooks,
    Failed { message: String },
}
impl fmt::Display for CollectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName => write!(f, "enter a collection name of at most {MAX_COLLECTION_NAME_CHARS} characters"),
            Self::DuplicateName => write!(f, "a collection with that name already exists"),
            Self::NotFound => write!(f, "collection not found"),
            Self::TooManyCollections => write!(f, "at most {MAX_COLLECTIONS} collections can be kept"),
            Self::TooManyBooks => write!(f, "a collection can hold at most {MAX_COLLECTION_BOOKS} books"),
            Self::Failed { message } => write!(f, "{message}"),
        }
    }
}
impl std::error::Error for CollectionError {}

/// What one collection operation changed, and the inverse needed to undo it.
#[derive(Clone, Debug, PartialEq)]
pub struct CollectionChange {
    /// The created, changed or deleted collection; for a move, the source.
    pub id: String,
    /// The destination collection of a move.
    pub other: Option<String>,
    /// The resulting name of a create or rename.
    pub name: Option<String>,
    /// Books actually added, removed or moved.
    pub books: Vec<String>,
    /// Existing collections after the change that should be summarized.
    pub touched: Vec<String>,
    pub undo: Option<CollectionUndo>,
}

/// A single inverse edit, kept in memory by the bridge for an Undo notice.
/// It is never written to disk; a restart starts with no pending undo.
#[derive(Clone, Debug, PartialEq)]
pub enum CollectionUndo {
    Delete { id: String },
    Rename { id: String, name: String },
    Restore { collection: Collection, index: usize },
    RemoveBooks { id: String, books: Vec<String> },
    InsertBooks { id: String, books: Vec<(usize, String)> },
    MoveBooks { from: String, to: String, removed: Vec<(usize, String)>, added: Vec<String> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Document {
    version: u32,
    collections: Vec<Collection>,
    #[serde(flatten)]
    extra: serde_json::Map<String, Value>,
}
impl Document {
    fn empty() -> Self {
        Self { version: VERSION, collections: Vec::new(), extra: serde_json::Map::new() }
    }
}

fn failed(message: impl Into<String>) -> CollectionError {
    CollectionError::Failed { message: message.into() }
}

fn name_key(name: &str) -> String {
    let trimmed = name.trim();
    let folded: String = trimmed.nfc().default_case_fold().collect();
    folded.nfc().collect()
}

fn clean_name(raw: &str) -> Result<String, CollectionError> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > MAX_COLLECTION_NAME_CHARS {
        return Err(CollectionError::InvalidName);
    }
    Ok(name.to_owned())
}

fn clean_books(books: &[String]) -> Result<Vec<String>, CollectionError> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for book in books {
        if book.is_empty() || !seen.insert(book.as_str()) {
            continue;
        }
        if result.len() >= MAX_COLLECTION_BOOKS {
            return Err(CollectionError::TooManyBooks);
        }
        result.push(book.clone());
    }
    Ok(result)
}

fn validate(document: &Document) -> Result<(), CollectionError> {
    if document.version != VERSION {
        return Err(failed(format!(
            "collections file is version {}; this Verso reads version {VERSION}",
            document.version
        )));
    }
    if document.collections.len() > MAX_COLLECTIONS {
        return Err(CollectionError::TooManyCollections);
    }
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    for collection in &document.collections {
        if collection.id.is_empty() || collection.id.len() > MAX_ID_BYTES || !ids.insert(collection.id.as_str()) {
            return Err(failed("invalid or duplicate collection id"));
        }
        let name = collection.name.trim();
        if name.is_empty() || name.chars().count() > MAX_COLLECTION_NAME_CHARS {
            return Err(CollectionError::InvalidName);
        }
        if !names.insert(name_key(name)) {
            return Err(CollectionError::DuplicateName);
        }
        if collection.books.len() > MAX_COLLECTION_BOOKS {
            return Err(CollectionError::TooManyBooks);
        }
        if collection.books.iter().any(String::is_empty) {
            return Err(failed("empty book id in collection"));
        }
    }
    Ok(())
}

/// What `collections.json` held when it was read.
enum Recorded {
    Found(Document),
    Missing,
    /// It doesn't parse or breaks the format's rules: moved aside and read empty.
    Damaged,
}

fn load(path: &Path) -> Result<Recorded, CollectionError> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Recorded::Missing),
        Err(e) => return Err(failed(format!("reading {}: {e}", path.display()))),
    };
    let mut bytes = Vec::new();
    file.take(MAX_COLLECTIONS_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| failed(format!("reading {}: {e}", path.display())))?;
    if bytes.len() as u64 > MAX_COLLECTIONS_BYTES {
        return Err(failed(format!("{} is over {MAX_COLLECTIONS_BYTES} bytes", path.display())));
    }
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }
    let version: Version = match serde_json::from_slice(&bytes) {
        Ok(version) => version,
        Err(_) => return Ok(Recorded::Damaged),
    };
    if version.version > VERSION {
        return Err(failed(format!("{} is from a newer Verso (format {})", path.display(), version.version)));
    }
    if version.version != VERSION {
        return Ok(Recorded::Damaged);
    }
    let document: Document = match serde_json::from_slice(&bytes) {
        Ok(document) => document,
        Err(_) => return Ok(Recorded::Damaged),
    };
    if validate(&document).is_err() {
        return Ok(Recorded::Damaged);
    }
    Ok(Recorded::Found(document))
}

fn write_document(store: &Store, document: &Document) -> Result<(), CollectionError> {
    validate(document)?;
    let bytes = serde_json::to_vec(document).map_err(|e| failed(format!("writing collections: {e}")))?;
    if bytes.len() as u64 > MAX_COLLECTIONS_BYTES {
        return Err(failed(format!("collections are over {MAX_COLLECTIONS_BYTES} bytes as saved")));
    }
    atomic_bytes(&store.collections_path(), &bytes).map_err(|e| failed(format!("saving collections: {e:#}")))
}

fn fresh_id(existing: &HashSet<&str>) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static FALLBACK: AtomicU64 = AtomicU64::new(0);
    loop {
        let mut bytes = [0u8; 8];
        let id = if std::fs::File::open("/dev/urandom").is_ok_and(|mut file| file.read_exact(&mut bytes).is_ok()) {
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        } else {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            let seq = FALLBACK.fetch_add(1, Ordering::Relaxed);
            format!("{nanos:x}{seq:x}")
        };
        if !existing.contains(id.as_str()) {
            return id;
        }
    }
}

/// Splits `members` into those that stay and the `wanted` ones with their positions.
fn take_books(members: &[String], wanted: &[String]) -> (Vec<String>, Vec<(usize, String)>) {
    let mut wanted: HashSet<&str> = wanted.iter().map(String::as_str).collect();
    let all = wanted.clone();
    let (mut kept, mut taken) = (Vec::with_capacity(members.len()), Vec::new());
    for (index, book) in members.iter().enumerate() {
        if wanted.remove(book.as_str()) {
            taken.push((index, book.clone()));
        } else if !all.contains(book.as_str()) {
            kept.push(book.clone());
        }
    }
    (kept, taken)
}

/// Puts books back at their old positions, skipping those gone or already there.
fn insert_positions(books: &mut Vec<String>, inserted: &[(usize, String)], keep: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut positions = inserted.to_vec();
    positions.sort_unstable_by_key(|(index, _)| *index);
    let mut present: HashSet<String> = books.iter().cloned().collect();
    let mut skipped = 0usize;
    let mut changed = Vec::new();
    for (index, id) in positions {
        if !keep(&id) || !present.insert(id.clone()) {
            skipped += 1;
            continue;
        }
        let at = index.saturating_sub(skipped).min(books.len());
        books.insert(at, id.clone());
        changed.push(id);
    }
    changed
}

impl Store {
    fn collections_path(&self) -> std::path::PathBuf {
        self.paths.data.join(FILE)
    }

    /// Drops books whose record was removed after `since`, checked under the
    /// book lock so a delete during the request can't leave deleted ids in a
    /// collection.
    fn keep_books(&self, books: &[String], since: Option<u64>) -> Vec<String> {
        match since {
            None => books.to_vec(),
            Some(since) => {
                let _lock = self.lock_books();
                books.iter().filter(|book| !self.book_removed_since(book, since)).cloned().collect()
            }
        }
    }

    /// The document to change and save again: cached like the catalogues, or
    /// read (see `load`). A damaged file is set aside as `.bad` and reads
    /// empty. The cold load runs under `collections_write`, serialized with
    /// writers; the cache is rechecked after locking.
    fn collections_to_edit(&self) -> Result<Document, CollectionError> {
        if let Some(cached) = self.collections_cache.lock_unpoisoned().as_ref() {
            return Ok(cached.clone());
        }
        let _guard = self.collections_write.lock_unpoisoned();
        self.collections_to_edit_locked()
    }

    /// [`Self::collections_to_edit`] with `collections_write` already held:
    /// cold load and cache fill, rechecked under the lock.
    fn collections_to_edit_locked(&self) -> Result<Document, CollectionError> {
        if let Some(cached) = self.collections_cache.lock_unpoisoned().as_ref() {
            return Ok(cached.clone());
        }
        let path = self.collections_path();
        let document = match load(&path)? {
            Recorded::Found(document) => document,
            Recorded::Missing => Document::empty(),
            Recorded::Damaged => {
                set_aside(&path, &"invalid collections file")
                    .map_err(|e| failed(format!("setting aside {}: {e:#}", path.display())))?;
                Document::empty()
            }
        };
        *self.collections_cache.lock_unpoisoned() = Some(document.clone());
        Ok(document)
    }

    fn update_collections(
        &self,
        edit: impl FnOnce(&mut Document) -> Result<(CollectionChange, bool), CollectionError>,
    ) -> Result<CollectionChange, CollectionError> {
        let _guard = self.collections_write.lock_unpoisoned();
        let mut document = self.collections_to_edit_locked()?;
        let (change, changed) = edit(&mut document)?;
        if changed {
            write_document(self, &document)?;
        }
        *self.collections_cache.lock_unpoisoned() = Some(document);
        Ok(change)
    }

    /// Every collection, in saved order. A missing file is empty; a damaged
    /// one is set aside and reads empty; a newer, over-limit or unreadable
    /// file is an error and stays on disk untouched.
    pub fn collections(&self) -> Result<Vec<Collection>, CollectionError> {
        Ok(self.collections_to_edit()?.collections)
    }

    /// Creates a collection (after trimming and unique-name checks) with
    /// `books` deduplicated in input order. An empty collection stays.
    pub fn create_collection(&self, name: &str, books: &[String]) -> Result<CollectionChange, CollectionError> {
        self.create_collection_guarded(name, books, None)
    }

    /// `create_collection` that skips books removed after `since` (the
    /// `book_saves` count when the request was made).
    pub fn create_collection_since(
        &self,
        name: &str,
        books: &[String],
        since: u64,
    ) -> Result<CollectionChange, CollectionError> {
        self.create_collection_guarded(name, books, Some(since))
    }

    fn create_collection_guarded(
        &self,
        name: &str,
        books: &[String],
        since: Option<u64>,
    ) -> Result<CollectionChange, CollectionError> {
        let name = clean_name(name)?;
        self.update_collections(|document| {
            let books = clean_books(&self.keep_books(books, since))?;
            if document.collections.iter().any(|c| name_key(&c.name) == name_key(&name)) {
                return Err(CollectionError::DuplicateName);
            }
            if document.collections.len() >= MAX_COLLECTIONS {
                return Err(CollectionError::TooManyCollections);
            }
            let existing: HashSet<&str> = document.collections.iter().map(|c| c.id.as_str()).collect();
            let id = fresh_id(&existing);
            document.collections.push(Collection {
                id: id.clone(),
                name: name.clone(),
                books: books.clone(),
                extra: Default::default(),
            });
            Ok((
                CollectionChange {
                    id: id.clone(),
                    other: None,
                    name: Some(name),
                    books,
                    touched: vec![id.clone()],
                    undo: Some(CollectionUndo::Delete { id }),
                },
                true,
            ))
        })
    }

    /// Renames a collection without changing its id or members.
    pub fn rename_collection(&self, id: &str, name: &str) -> Result<CollectionChange, CollectionError> {
        let name = clean_name(name)?;
        self.update_collections(|document| {
            if document.collections.iter().any(|c| c.id != id && name_key(&c.name) == name_key(&name)) {
                return Err(CollectionError::DuplicateName);
            }
            let collection = document.collections.iter_mut().find(|c| c.id == id).ok_or(CollectionError::NotFound)?;
            if collection.name == name {
                return Ok((
                    CollectionChange {
                        id: id.to_owned(),
                        other: None,
                        name: Some(name),
                        books: Vec::new(),
                        touched: Vec::new(),
                        undo: None,
                    },
                    false,
                ));
            }
            let old = std::mem::replace(&mut collection.name, name.clone());
            Ok((
                CollectionChange {
                    id: id.to_owned(),
                    other: None,
                    name: Some(name),
                    books: Vec::new(),
                    touched: vec![id.to_owned()],
                    undo: Some(CollectionUndo::Rename { id: id.to_owned(), name: old }),
                },
                true,
            ))
        })
    }

    /// Deletes a collection, keeping its members in other collections.
    pub fn delete_collection(&self, id: &str) -> Result<CollectionChange, CollectionError> {
        self.update_collections(|document| {
            let index = document.collections.iter().position(|c| c.id == id).ok_or(CollectionError::NotFound)?;
            let collection = document.collections.remove(index);
            let name = collection.name.clone();
            Ok((
                CollectionChange {
                    id: id.to_owned(),
                    other: None,
                    name: Some(name),
                    books: Vec::new(),
                    touched: Vec::new(),
                    undo: Some(CollectionUndo::Restore { collection, index }),
                },
                true,
            ))
        })
    }

    /// Adds books to the end of a collection; duplicates change nothing.
    pub fn add_to_collection(&self, id: &str, books: &[String]) -> Result<CollectionChange, CollectionError> {
        self.add_to_collection_guarded(id, books, None)
    }

    /// `add_to_collection` that skips books removed after `since` (the
    /// `book_saves` count when the request was made).
    pub fn add_to_collection_since(
        &self,
        id: &str,
        books: &[String],
        since: u64,
    ) -> Result<CollectionChange, CollectionError> {
        self.add_to_collection_guarded(id, books, Some(since))
    }

    fn add_to_collection_guarded(
        &self,
        id: &str,
        books: &[String],
        since: Option<u64>,
    ) -> Result<CollectionChange, CollectionError> {
        self.update_collections(|document| {
            let collection = document.collections.iter_mut().find(|c| c.id == id).ok_or(CollectionError::NotFound)?;
            let books = self.keep_books(books, since);
            let mut present: HashSet<String> = collection.books.iter().cloned().collect();
            let mut added = Vec::new();
            for book in &books {
                if book.is_empty() || !present.insert(book.clone()) {
                    continue;
                }
                if collection.books.len() + added.len() >= MAX_COLLECTION_BOOKS {
                    return Err(CollectionError::TooManyBooks);
                }
                added.push(book.clone());
            }
            let changed = !added.is_empty();
            if changed {
                collection.books.extend(added.iter().cloned());
            }
            let undo = changed.then(|| CollectionUndo::RemoveBooks { id: id.to_owned(), books: added.clone() });
            Ok((
                CollectionChange {
                    id: id.to_owned(),
                    other: None,
                    name: None,
                    books: added,
                    touched: if changed { vec![id.to_owned()] } else { Vec::new() },
                    undo,
                },
                changed,
            ))
        })
    }

    /// Removes books from a collection, leaving its other members in order.
    pub fn remove_from_collection(&self, id: &str, books: &[String]) -> Result<CollectionChange, CollectionError> {
        self.update_collections(|document| {
            let collection = document.collections.iter_mut().find(|c| c.id == id).ok_or(CollectionError::NotFound)?;
            let (kept, positions) = take_books(&collection.books, books);
            let removed: Vec<String> = positions.iter().map(|(_, book)| book.clone()).collect();
            let changed = !removed.is_empty();
            if changed {
                collection.books = kept;
            }
            let undo = changed.then(|| CollectionUndo::InsertBooks { id: id.to_owned(), books: positions });
            Ok((
                CollectionChange {
                    id: id.to_owned(),
                    other: None,
                    name: None,
                    books: removed,
                    touched: if changed { vec![id.to_owned()] } else { Vec::new() },
                    undo,
                },
                changed,
            ))
        })
    }

    /// Moves books that are in `from` into `to`, preserving their source
    /// order and not duplicating members already in `to`.
    pub fn move_to_collection(
        &self,
        from: &str,
        to: &str,
        books: &[String],
    ) -> Result<CollectionChange, CollectionError> {
        self.move_to_collection_guarded(from, to, books, None)
    }

    /// `move_to_collection` that skips books removed after `since` (the
    /// `book_saves` count when the request was made).
    pub fn move_to_collection_since(
        &self,
        from: &str,
        to: &str,
        books: &[String],
        since: u64,
    ) -> Result<CollectionChange, CollectionError> {
        self.move_to_collection_guarded(from, to, books, Some(since))
    }

    fn move_to_collection_guarded(
        &self,
        from: &str,
        to: &str,
        books: &[String],
        since: Option<u64>,
    ) -> Result<CollectionChange, CollectionError> {
        if from == to {
            return Ok(CollectionChange {
                id: from.to_owned(),
                other: Some(to.to_owned()),
                name: None,
                books: Vec::new(),
                touched: Vec::new(),
                undo: None,
            });
        }
        self.update_collections(|document| {
            let from_index = document.collections.iter().position(|c| c.id == from).ok_or(CollectionError::NotFound)?;
            let to_index = document.collections.iter().position(|c| c.id == to).ok_or(CollectionError::NotFound)?;
            let books = self.keep_books(books, since);
            let (kept, positions) = take_books(&document.collections[from_index].books, &books);
            let moved: Vec<String> = positions.iter().map(|(_, book)| book.clone()).collect();
            if moved.is_empty() {
                return Ok((
                    CollectionChange {
                        id: from.to_owned(),
                        other: Some(to.to_owned()),
                        name: None,
                        books: Vec::new(),
                        touched: Vec::new(),
                        undo: None,
                    },
                    false,
                ));
            }
            let already: HashSet<&str> = document.collections[to_index].books.iter().map(String::as_str).collect();
            let added: Vec<String> = moved.iter().filter(|book| !already.contains(book.as_str())).cloned().collect();
            if document.collections[to_index].books.len() + added.len() > MAX_COLLECTION_BOOKS {
                return Err(CollectionError::TooManyBooks);
            }
            document.collections[from_index].books = kept;
            document.collections[to_index].books.extend(added.iter().cloned());
            Ok((
                CollectionChange {
                    id: from.to_owned(),
                    other: Some(to.to_owned()),
                    name: None,
                    books: moved,
                    touched: vec![from.to_owned(), to.to_owned()],
                    undo: Some(CollectionUndo::MoveBooks {
                        from: from.to_owned(),
                        to: to.to_owned(),
                        removed: positions,
                        added,
                    }),
                },
                true,
            ))
        })
    }

    /// Applies the inverse of the latest collection edit. `keep` decides
    /// whether a removed book still exists (a deleted book must not return
    /// to a collection by an old Undo notice).
    pub fn undo_collection(
        &self,
        undo: &CollectionUndo,
        keep: &dyn Fn(&str) -> bool,
    ) -> Result<CollectionChange, CollectionError> {
        self.update_collections(|document| match undo {
            CollectionUndo::Delete { id } => {
                let index = document.collections.iter().position(|c| c.id == *id).ok_or(CollectionError::NotFound)?;
                let collection = document.collections.remove(index);
                Ok((
                    CollectionChange {
                        id: id.clone(),
                        other: None,
                        name: Some(collection.name),
                        books: Vec::new(),
                        touched: Vec::new(),
                        undo: None,
                    },
                    true,
                ))
            }
            CollectionUndo::Rename { id, name } => {
                if document.collections.iter().any(|c| c.id != *id && name_key(&c.name) == name_key(name)) {
                    return Err(CollectionError::DuplicateName);
                }
                let collection =
                    document.collections.iter_mut().find(|c| c.id == *id).ok_or(CollectionError::NotFound)?;
                let changed = collection.name != *name;
                collection.name = name.clone();
                Ok((
                    CollectionChange {
                        id: id.clone(),
                        other: None,
                        name: Some(name.clone()),
                        books: Vec::new(),
                        touched: if changed { vec![id.clone()] } else { Vec::new() },
                        undo: None,
                    },
                    changed,
                ))
            }
            CollectionUndo::Restore { collection, index } => {
                if document.collections.iter().any(|c| c.id == collection.id) {
                    return Err(failed("collection already exists"));
                }
                if document.collections.len() >= MAX_COLLECTIONS {
                    return Err(CollectionError::TooManyCollections);
                }
                let at = (*index).min(document.collections.len());
                let mut collection = collection.clone();
                collection.books.retain(|book| keep(book));
                document.collections.insert(at, collection.clone());
                Ok((
                    CollectionChange {
                        id: collection.id.clone(),
                        other: None,
                        name: Some(collection.name.clone()),
                        books: Vec::new(),
                        touched: vec![collection.id.clone()],
                        undo: None,
                    },
                    true,
                ))
            }
            CollectionUndo::RemoveBooks { id, books } => {
                let collection =
                    document.collections.iter_mut().find(|c| c.id == *id).ok_or(CollectionError::NotFound)?;
                let wanted: HashSet<&str> = books.iter().map(String::as_str).collect();
                let before = collection.books.len();
                collection.books.retain(|book| !wanted.contains(book.as_str()));
                let changed = collection.books.len() != before;
                Ok((
                    CollectionChange {
                        id: id.clone(),
                        other: None,
                        name: None,
                        books: if changed { books.clone() } else { Vec::new() },
                        touched: if changed { vec![id.clone()] } else { Vec::new() },
                        undo: None,
                    },
                    changed,
                ))
            }
            CollectionUndo::InsertBooks { id, books } => {
                let collection =
                    document.collections.iter_mut().find(|c| c.id == *id).ok_or(CollectionError::NotFound)?;
                let changed = insert_positions(&mut collection.books, books, keep);
                let any = !changed.is_empty();
                Ok((
                    CollectionChange {
                        id: id.clone(),
                        other: None,
                        name: None,
                        books: changed,
                        touched: if any { vec![id.clone()] } else { Vec::new() },
                        undo: None,
                    },
                    any,
                ))
            }
            CollectionUndo::MoveBooks { from, to, removed, added } => {
                let from_index =
                    document.collections.iter().position(|c| c.id == *from).ok_or(CollectionError::NotFound)?;
                let to_index =
                    document.collections.iter().position(|c| c.id == *to).ok_or(CollectionError::NotFound)?;
                let added_set: HashSet<&str> = added.iter().map(String::as_str).collect();
                let before = document.collections[to_index].books.len();
                document.collections[to_index].books.retain(|book| !added_set.contains(book.as_str()));
                let removed_from_to = document.collections[to_index].books.len() != before;
                let restored = insert_positions(&mut document.collections[from_index].books, removed, keep);
                let changed = removed_from_to || !restored.is_empty();
                let mut touched = Vec::new();
                if removed_from_to || !restored.is_empty() {
                    touched.push(from.clone());
                    touched.push(to.clone());
                }
                Ok((
                    CollectionChange {
                        id: from.clone(),
                        other: Some(to.clone()),
                        name: None,
                        books: restored,
                        touched,
                        undo: None,
                    },
                    changed,
                ))
            }
        })
    }

    /// Removes deleted book ids from every collection. Called by
    /// `Store::remove_books`; never creates the file and never touches an
    /// unreadable one.
    pub(crate) fn remove_books_from_collections(&self, ids: &[String]) -> Result<(), CollectionError> {
        if ids.is_empty() {
            return Ok(());
        }
        let _guard = self.collections_write.lock_unpoisoned();
        if self.collections_cache.lock_unpoisoned().is_none() && !self.collections_path().exists() {
            return Ok(());
        }
        let mut document = self.collections_to_edit_locked()?;
        let removed: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut changed = false;
        for collection in &mut document.collections {
            let before = collection.books.len();
            collection.books.retain(|book| !removed.contains(book.as_str()));
            changed |= collection.books.len() != before;
        }
        if changed {
            write_document(self, &document)?;
        }
        *self.collections_cache.lock_unpoisoned() = Some(document);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use serde_json::json;
    fn open_store(dir: &tempfile::TempDir) -> Store {
        Store::at(dir.path().to_path_buf())
    }
    fn file(dir: &tempfile::TempDir) -> std::path::PathBuf {
        dir.path().join(FILE)
    }
    fn ids(books: &[&str]) -> Vec<String> {
        books.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn trims_names_enforces_unique_names_by_id_and_keeps_empty_and_overlapping_collections()
    -> Result<(), CollectionError> {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        let made = store.create_collection("  Fiction  ", &ids(&["a", "b", "a"]))?;
        assert_eq!(made.name.as_deref(), Some("Fiction"));
        assert_eq!(made.books, ids(&["a", "b"]));
        let id = made.id.clone();
        let empty = store.create_collection("Empty", &[])?;
        assert!(empty.books.is_empty());
        assert_eq!(store.create_collection(" fiction ", &[]), Err(CollectionError::DuplicateName));
        // Non-Latin case folding, and full case folding beyond ASCII.
        let cyrillic = store.create_collection("Дюна", &ids(&["a"]))?;
        assert_eq!(store.create_collection("дюна", &[]), Err(CollectionError::DuplicateName));
        store.create_collection("Straße", &[])?;
        assert_eq!(store.create_collection("STRASSE", &[]), Err(CollectionError::DuplicateName));
        // Adding twice changes nothing, and undoing the first add restores the old members.
        let added = store.add_to_collection(&id, &ids(&["c", "a", "c"]))?;
        assert_eq!(added.books, ids(&["c"]));
        let noop = store.add_to_collection(&id, &ids(&["a", "b", "c"]))?;
        assert!(noop.books.is_empty() && noop.undo.is_none());
        let renamed = store.rename_collection(&id, "  Novels ")?;
        assert_eq!(renamed.id, id);
        assert_eq!(renamed.name.as_deref(), Some("Novels"));
        let read = store.collections()?;
        assert_eq!(read.len(), 4);
        assert_eq!(read[0].id, id);
        assert_eq!(read[0].name, "Novels");
        assert_eq!(read[0].books, ids(&["a", "b", "c"]));
        assert!(read[1].books.is_empty());
        assert_eq!(read[2].id, cyrillic.id);
        Ok(())
    }

    #[test]
    fn moves_remove_delete_and_undo_restore_exact_memberships() -> Result<(), CollectionError> {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        let a = store.create_collection("A", &ids(&["a", "b", "c"]))?;
        let b = store.create_collection("B", &ids(&["b", "d"]))?;
        let moved = store.move_to_collection(&a.id, &b.id, &ids(&["c", "b", "a"]))?;
        assert_eq!(moved.books, ids(&["a", "b", "c"]));
        let read = store.collections()?;
        assert!(read[0].books.is_empty());
        assert_eq!(read[1].books, ids(&["b", "d", "a", "c"]), "keeps source order, no duplicates");
        assert_eq!(store.collections()?[1].books, ids(&["b", "d", "a", "c"]));
        let undo = moved.undo.clone().unwrap();
        store.undo_collection(&undo, &|_| true)?;
        let restored = store.collections()?;
        assert_eq!(restored[0].books, ids(&["a", "b", "c"]));
        assert_eq!(restored[1].books, ids(&["b", "d"]));

        let removed = store.remove_from_collection(&a.id, &ids(&["b"]))?;
        assert_eq!(removed.books, ids(&["b"]));
        store.undo_collection(&removed.undo.clone().unwrap(), &|_| true)?;
        assert_eq!(store.collections()?[0].books, ids(&["a", "b", "c"]));
        // A deleted book is not restored by an old undo.
        store.remove_from_collection(&a.id, &ids(&["b"]))?;
        let removed = store.remove_from_collection(&a.id, &ids(&["a", "c"]))?;
        store.undo_collection(&removed.undo.clone().unwrap(), &|id| id != "a")?;
        assert_eq!(store.collections()?[0].books, ids(&["c"]), "still in original relative order");

        let deleted = store.delete_collection(&b.id)?;
        store.undo_collection(&deleted.undo.clone().unwrap(), &|id| id != "d")?;
        assert_eq!(store.collections()?[1].books, ids(&["b"]), "a book deleted meanwhile stays out");
        store.add_to_collection(&b.id, &ids(&["d"]))?;

        let deleted = store.delete_collection(&b.id)?;
        assert_eq!(store.collections()?.len(), 1);
        store.undo_collection(&deleted.undo.clone().unwrap(), &|_| true)?;
        let restored = store.collections()?;
        assert_eq!(restored.len(), 2);
        assert_eq!(restored[1].id, b.id);
        assert_eq!(restored[1].books, ids(&["b", "d"]));

        let created = store.create_collection("Temp", &ids(&["a"]))?;
        store.undo_collection(&created.undo.clone().unwrap(), &|_| true)?;
        assert!(store.collections()?.iter().all(|collection| collection.id != created.id));
        Ok(())
    }

    #[test]
    fn deleting_a_book_removes_it_from_all_collections_but_unavailable_members_remain() -> Result<(), CollectionError> {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        let a = store.create_collection("A", &ids(&["a", "b"]))?;
        let b = store.create_collection("B", &ids(&["b", "c"]))?;
        store.remove_books(["b"]).unwrap();
        let read = store.collections()?;
        assert_eq!(read[0].books, ids(&["a"]));
        assert_eq!(read[1].books, ids(&["c"]));
        assert!(a.id == read[0].id && b.id == read[1].id);
        // A missing book whose state was not removed stays in its collections.
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        let c = store.create_collection("C", &ids(&["a"]))?;
        let read = store.collections()?;
        assert_eq!(read[0].id, c.id);
        assert_eq!(read[0].books, ids(&["a"]));
        Ok(())
    }

    #[test]
    fn damaged_files_are_set_aside_and_collections_start_empty() -> Result<(), CollectionError> {
        for bad in [
            "{not json".to_owned(),
            r#"{"version":1,"collections":"bad"}"#.to_owned(),
            r#"{"version":1}"#.to_owned(),
            r#"{"version":0,"collections":[]}"#.to_owned(),
            r#"{"version":1,"collections":[{"id":"a","name":"A"},{"id":"b","name":"a"}]}"#.to_owned(),
            r#"{"version":1,"collections":[{"id":"a","name":"A","books":[""]}]}"#.to_owned(),
        ] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(file(&dir), &bad).unwrap();
            let store = open_store(&dir);
            assert_eq!(store.collections()?, Vec::<Collection>::new(), "{bad}");
            assert!(!file(&dir).exists(), "{bad}");
            assert_eq!(std::fs::read_to_string(dir.path().join(format!("{FILE}.bad"))).unwrap(), bad, "{bad}");
            let made = store.create_collection("New", &[])?;
            assert_eq!(made.name.as_deref(), Some("New"), "{bad}");
            assert_eq!(store.collections()?.len(), 1, "{bad}");
        }
        Ok(())
    }

    #[test]
    fn newer_oversized_and_unreadable_files_are_refused_and_left_alone() -> Result<(), CollectionError> {
        for bad in [
            r#"{"version":2,"collections":[],"future":true}"#.to_owned(),
            r#"{"version":2,"collections":"bogus"}"#.to_owned(),
        ] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(file(&dir), &bad).unwrap();
            let store = open_store(&dir);
            assert!(matches!(store.collections(), Err(CollectionError::Failed { .. })), "{bad}");
            assert!(store.create_collection("New", &[]).is_err(), "{bad}");
            assert_eq!(std::fs::read_to_string(file(&dir)).unwrap(), bad);
            assert!(!dir.path().join(format!("{FILE}.bad")).exists(), "{bad}");
        }
        // Oversized file is kept.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(file(&dir), b" ".repeat(MAX_COLLECTIONS_BYTES as usize + 1)).unwrap();
        let store = open_store(&dir);
        assert!(store.collections().is_err());
        assert_eq!(std::fs::metadata(file(&dir)).unwrap().len(), MAX_COLLECTIONS_BYTES + 1);
        assert!(!dir.path().join(format!("{FILE}.bad")).exists());
        // A file that can't be read is kept too (a folder at its path gives an I/O error).
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(file(&dir)).unwrap();
        let store = open_store(&dir);
        assert!(matches!(store.collections(), Err(CollectionError::Failed { .. })));
        assert!(file(&dir).is_dir());
        assert!(!dir.path().join(format!("{FILE}.bad")).exists());
        Ok(())
    }

    #[test]
    fn unknown_fields_and_limits_hold() -> Result<(), CollectionError> {
        // Unknown fields in version 1 survive every edit.
        let dir = tempfile::tempdir().unwrap();
        let original = json!({
            "version": 1,
            "collections": [{"id":"c1","name":"One","books":["a"],"color":"red","nested":{"x":1}}],
            "future": {"keep": true}
        });
        std::fs::write(file(&dir), serde_json::to_vec(&original).unwrap()).unwrap();
        let store = open_store(&dir);
        store.rename_collection("c1", "Two")?;
        store.add_to_collection("c1", &ids(&["b"]))?;
        let saved: Value = serde_json::from_slice(&std::fs::read(file(&dir)).unwrap()).unwrap();
        assert_eq!(saved["future"]["keep"], true);
        assert_eq!(saved["collections"][0]["color"], "red");
        assert_eq!(saved["collections"][0]["nested"]["x"], 1);
        assert_eq!(saved["collections"][0]["name"], "Two");
        assert_eq!(saved["version"], 1);
        // Undoing a delete restores the collection's unknown fields too.
        let deleted = store.delete_collection("c1")?;
        store.undo_collection(&deleted.undo.clone().unwrap(), &|_| true)?;
        let restored: Value = serde_json::from_slice(&std::fs::read(file(&dir)).unwrap()).unwrap();
        assert_eq!(restored["collections"][0]["color"], "red");
        assert_eq!(restored["collections"][0]["nested"]["x"], 1);
        assert_eq!(restored["future"]["keep"], true);
        // Limits: 50 chars fit, 51 do not; too many collections/members and oversized file fail.
        assert_eq!(
            store.rename_collection("c1", &"é".repeat(50))?.name.as_deref().map(|s| s.chars().count()),
            Some(50)
        );
        assert_eq!(store.rename_collection("c1", &"é".repeat(51)), Err(CollectionError::InvalidName));
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        let many: Vec<Collection> = (0..MAX_COLLECTIONS)
            .map(|i| Collection {
                id: format!("c{i}"),
                name: format!("Name {i}"),
                books: vec![],
                extra: Default::default(),
            })
            .collect();
        std::fs::write(file(&dir), serde_json::to_vec(&json!({"version":1,"collections": many})).unwrap()).unwrap();
        assert_eq!(store.collections()?.len(), MAX_COLLECTIONS);
        assert_eq!(store.create_collection("Extra", &[]), Err(CollectionError::TooManyCollections));
        let too_many: Vec<String> = (0..=MAX_COLLECTION_BOOKS).map(|i| format!("b{i}")).collect();
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        assert_eq!(store.create_collection("Big", &too_many), Err(CollectionError::TooManyBooks));
        assert!(!file(&dir).exists(), "refused create writes nothing");
        Ok(())
    }

    #[test]
    fn queries_and_edits_use_the_cached_collections_document() -> Result<(), CollectionError> {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        let made = store.create_collection("Cached", &ids(&["a"]))?;
        // Replace the file after the cache is warm with a newer format file;
        // queries still use the cached list instead of re-reading and failing.
        std::fs::write(file(&dir), r#"{"version":2,"collections":[]}"#).unwrap();
        assert_eq!(store.collections()?[0].name, "Cached");
        // Edits use the cache too, save through it, and refresh the cache.
        let renamed = store.rename_collection(&made.id, "Renamed")?;
        assert_eq!(renamed.name.as_deref(), Some("Renamed"));
        assert_eq!(store.collections()?[0].name, "Renamed");
        // A fresh store reads what the cached edit saved.
        let fresh = open_store(&dir);
        assert_eq!(fresh.collections()?[0].name, "Renamed");
        let clone = store.clone();
        assert_eq!(clone.collections()?[0].name, "Renamed");
        Ok(())
    }

    #[test]
    fn guarded_collection_edits_skip_books_deleted_after_the_request() -> Result<(), CollectionError> {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        let a = store.create_collection("A", &ids(&["keep"]))?;
        let b = store.create_collection("B", &ids(&["other"]))?;
        let since = store.book_saves();
        store.remove_books(["gone"]).unwrap();
        let created = store.create_collection_since("New", &ids(&["gone", "keep"]), since)?;
        assert_eq!(created.books, ids(&["keep"]));
        let added = store.add_to_collection_since(&a.id, &ids(&["gone", "fresh"]), since)?;
        assert_eq!(added.books, ids(&["fresh"]));
        let moved = store.move_to_collection_since(&a.id, &b.id, &ids(&["gone", "fresh"]), since)?;
        assert_eq!(moved.books, ids(&["fresh"]));
        let all = store.collections()?;
        assert!(all.iter().all(|collection| !collection.books.iter().any(|id| id == "gone")));
        assert_eq!(all.iter().find(|c| c.id == a.id).unwrap().books, ids(&["keep"]));
        assert!(all.iter().find(|c| c.id == b.id).unwrap().books.contains(&"fresh".to_string()));
        Ok(())
    }

    #[test]
    fn edits_are_serialized_across_store_clones() -> Result<(), CollectionError> {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir);
        let root = store.create_collection("Root", &[])?;
        let mut threads = Vec::new();
        for i in 0..8 {
            let store = store.clone();
            let id = root.id.clone();
            threads.push(std::thread::spawn(move || {
                store.add_to_collection(&id, &ids(&[&format!("b{i}")])).unwrap();
            }));
        }
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(store.collections()?[0].books.len(), 8);
        Ok(())
    }
}
