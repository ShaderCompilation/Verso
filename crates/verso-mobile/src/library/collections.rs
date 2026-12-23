//! User collections: queries, edits and Undo.

use std::collections::{HashMap, HashSet};

use verso_core::library::{Book, Cover, LibraryIndex};
use verso_core::store::Store;
use verso_core::store::collections::{
    Collection as StoredCollection, CollectionChange as CoreCollectionChange, CollectionError as CoreCollectionError,
    CollectionUndo,
};

use super::jobs::LibraryJob;
use super::{CollectionAction, CollectionChange, CollectionSummary, Library};
use crate::error::MobileError;

#[uniffi::export]
impl Library {
    /// Lists user collections (id, name, available count, a few cover keys)
    /// on the job thread. The file is never read on the bridge dispatcher.
    pub fn request_collections(&self) -> Result<u64, MobileError> {
        self.guarded("Library::request_collections", || {
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::Collections { request_id })?;
            Ok(request_id)
        })
    }

    /// The collections that contain every one of `ids`, on the job thread.
    pub fn request_collections_holding(&self, ids: Vec<String>) -> Result<u64, MobileError> {
        self.guarded("Library::request_collections_holding", || {
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::CollectionsHolding { request_id, ids })?;
            Ok(request_id)
        })
    }

    /// Creates a collection with `books` (trimmed, unique name) as one durable
    /// edit on the job thread.
    pub fn create_collection(&self, name: String, books: Vec<String>) -> Result<u64, MobileError> {
        self.guarded("Library::create_collection", || {
            let since = self.store.book_saves();
            self.validate_book_ids(&books)?;
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::CollectionEdit {
                request_id,
                op: CollectionOp::Create { name, books },
                since,
            })?;
            Ok(request_id)
        })
    }

    pub fn rename_collection(&self, id: String, name: String) -> Result<u64, MobileError> {
        self.guarded("Library::rename_collection", || {
            let since = self.store.book_saves();
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::CollectionEdit { request_id, op: CollectionOp::Rename { id, name }, since })?;
            Ok(request_id)
        })
    }

    pub fn delete_collection(&self, id: String) -> Result<u64, MobileError> {
        self.guarded("Library::delete_collection", || {
            let since = self.store.book_saves();
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::CollectionEdit { request_id, op: CollectionOp::Delete { id }, since })?;
            Ok(request_id)
        })
    }

    pub fn add_to_collection(&self, id: String, books: Vec<String>) -> Result<u64, MobileError> {
        self.guarded("Library::add_to_collection", || {
            let since = self.store.book_saves();
            self.validate_book_ids(&books)?;
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::CollectionEdit {
                request_id,
                op: CollectionOp::AddBooks { id, books },
                since,
            })?;
            Ok(request_id)
        })
    }

    pub fn remove_from_collection(&self, id: String, books: Vec<String>) -> Result<u64, MobileError> {
        self.guarded("Library::remove_from_collection", || {
            let since = self.store.book_saves();
            self.validate_book_ids(&books)?;
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::CollectionEdit {
                request_id,
                op: CollectionOp::RemoveBooks { id, books },
                since,
            })?;
            Ok(request_id)
        })
    }

    /// Moves `books` from `from` to `to` in one durable edit.
    pub fn move_to_collection(&self, from: String, to: String, books: Vec<String>) -> Result<u64, MobileError> {
        self.guarded("Library::move_to_collection", || {
            let since = self.store.book_saves();
            self.validate_book_ids(&books)?;
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::CollectionEdit {
                request_id,
                op: CollectionOp::MoveBooks { from, to, books },
                since,
            })?;
            Ok(request_id)
        })
    }

    /// Undoes `action_request_id`'s collection edit if it is still the latest;
    /// an older notice does nothing.
    pub fn undo_collection_action(&self, action_request_id: u64) -> Result<u64, MobileError> {
        self.guarded("Library::undo_collection_action", || {
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::CollectionUndo { request_id, action_request_id })?;
            Ok(request_id)
        })
    }
}

pub(super) const COLLECTION_COVER_KEYS: usize = 4;

pub(super) enum CollectionOp {
    Create { name: String, books: Vec<String> },
    Rename { id: String, name: String },
    Delete { id: String },
    AddBooks { id: String, books: Vec<String> },
    RemoveBooks { id: String, books: Vec<String> },
    MoveBooks { from: String, to: String, books: Vec<String> },
}
impl CollectionOp {
    pub(super) fn action(&self) -> CollectionAction {
        match self {
            Self::Create { .. } => CollectionAction::Create,
            Self::Rename { .. } => CollectionAction::Rename,
            Self::Delete { .. } => CollectionAction::Delete,
            Self::AddBooks { .. } => CollectionAction::AddBooks,
            Self::RemoveBooks { .. } => CollectionAction::RemoveBooks,
            Self::MoveBooks { .. } => CollectionAction::MoveBooks,
        }
    }
}

pub(super) struct CollectionUndoRecord {
    pub(super) request_id: u64,
    pub(super) undo: Option<CollectionUndo>,
    /// `Store::book_saves` when the edit request was made: books deleted
    /// since stay out of the edit and an Undo.
    pub(super) since: u64,
}

pub(super) fn run_collection_op(
    store: &Store,
    op: &CollectionOp,
    since: u64,
) -> Result<CoreCollectionChange, CoreCollectionError> {
    match op {
        CollectionOp::Create { name, books } => store.create_collection_since(name, books, since),
        CollectionOp::Rename { id, name } => store.rename_collection(id, name),
        CollectionOp::Delete { id } => store.delete_collection(id),
        CollectionOp::AddBooks { id, books } => store.add_to_collection_since(id, books, since),
        CollectionOp::RemoveBooks { id, books } => store.remove_from_collection(id, books),
        CollectionOp::MoveBooks { from, to, books } => store.move_to_collection_since(from, to, books, since),
    }
}

pub(super) fn available_books(index: &LibraryIndex) -> HashMap<&str, &Book> {
    let mut books = HashMap::new();
    for book in index.books.iter().filter(|book| book.available) {
        books.entry(book.id.as_str()).or_insert(book);
    }
    books
}

pub(super) fn collection_summary(collection: &StoredCollection, books: &HashMap<&str, &Book>) -> CollectionSummary {
    let mut seen = HashSet::new();
    let mut available_count = 0u32;
    let mut cover_keys = Vec::new();
    for id in &collection.books {
        if !seen.insert(id.as_str()) {
            continue;
        }
        let Some(book) = books.get(id.as_str()) else { continue };
        available_count = available_count.saturating_add(1);
        if cover_keys.len() < COLLECTION_COVER_KEYS
            && let Cover::Ready(key) = &book.cover
        {
            cover_keys.push(key.clone());
        }
    }
    CollectionSummary { id: collection.id.clone(), name: collection.name.clone(), available_count, cover_keys }
}

pub(super) fn collections_holding(collections: &[StoredCollection], ids: &[String]) -> Vec<String> {
    if ids.is_empty() {
        return Vec::new();
    }
    collections
        .iter()
        .filter(|collection| {
            let members: HashSet<&str> = collection.books.iter().map(String::as_str).collect();
            ids.iter().all(|id| members.contains(id.as_str()))
        })
        .map(|collection| collection.id.clone())
        .collect()
}

pub(super) fn collection_change(
    store: &Store,
    index: &LibraryIndex,
    action: CollectionAction,
    core: CoreCollectionChange,
) -> CollectionChange {
    let stored = match store.collections() {
        Ok(collections) => collections,
        Err(error) => {
            log::warn!("summarizing collections after an edit: {error}");
            Vec::new()
        }
    };
    let books = available_books(index);
    let by_id: HashMap<&str, &StoredCollection> =
        stored.iter().map(|collection| (collection.id.as_str(), collection)).collect();
    let collections = core
        .touched
        .iter()
        .filter_map(|id| by_id.get(id.as_str()).map(|collection| collection_summary(collection, &books)))
        .collect();
    CollectionChange { action, id: core.id, other_id: core.other, name: core.name, books: core.books, collections }
}
