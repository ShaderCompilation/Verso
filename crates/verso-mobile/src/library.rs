//! The phone library object: snapshots, covers, book import, delete and shared
//! book actions, all off the bridge thread through the core library worker,
//! the core store for menu edits, and two small mobile job threads (imports
//! have their own so a large import does not stall listings, covers or Home
//! loads).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::os::fd::FromRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use verso_core::library::collections::{self, Collections};
use verso_core::library::files::DeleteItem;
use verso_core::library::format::BookFormat;
use verso_core::library::groups::{Groups, ReadingStatus};
use verso_core::library::home::Summary as HomeSummary;
use verso_core::library::query::{self, GroupSort, Request as ListingRequest, Tab};
use verso_core::library::search::SearchCache;
use verso_core::library::sort::{Ranks, Sort};
use verso_core::library::worker::{DeleteOperation, DeleteRequest, DeleteResult, Snapshot, Status, Worker};
use verso_core::library::{Book, Cover, LibraryIndex, PathChange};
use verso_core::lock::MutexExt;
use verso_core::paths::CorePaths;
use verso_core::stats::Title;
use verso_core::store::collections::{
    Collection as StoredCollection, CollectionChange as CoreCollectionChange, CollectionError as CoreCollectionError,
    CollectionUndo,
};
use verso_core::store::{BookEdit, BookEditRequest, BookState, FinishUndo as CoreFinishUndo, StatusFields, Store};

use crate::bridge::{self, Bridge, Lane, Waker};
use crate::error::{ImportError, MobileError};
use crate::import;
use crate::jobs::JobWorker;
use crate::reader::FinishUndo;
use crate::source::{
    Discovery, FileAction, LinkFailure, LinkedFileChange, LinkedFileError, LinkedFileTarget, LinkedFolder,
    LinkedListing, Links,
};

/// A book in a library snapshot.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BookItem {
    pub id: String,
    pub title: String,
    pub authors: String,
    pub series: String,
    pub series_index: String,
    /// The series number formatted by the core's rules, empty without one.
    pub series_number: String,
    pub format: String,
    pub cover_key: Option<String>,
    pub available: bool,
    /// Reading state from the core's rules; listing replies carry the book's saved state.
    pub status: BookStatus,
    /// Progress in basis points (0..10000), from the book's saved state in listings.
    pub progress: u32,
    /// True for a book read in place from a chosen folder; false for Verso's own copy.
    pub linked: bool,
    /// True when pinned to Home, from the book's saved state in listings and details.
    pub pinned: bool,
    /// True when hidden from Home, from the book's saved state in listings and details.
    pub hidden: bool,
}

impl From<&Book> for BookItem {
    fn from(book: &Book) -> Self {
        Self {
            id: book.id.clone(),
            title: book.title(),
            authors: book.metadata.authors.clone(),
            series: book.metadata.series.clone(),
            series_index: book.metadata.series_index.clone(),
            series_number: verso_core::library::series_number(&book.metadata.series_index),
            format: BookFormat::label(&book.path).unwrap_or_default().to_owned(),
            cover_key: match &book.cover {
                Cover::Ready(key) => Some(key.clone()),
                Cover::Pending | Cover::Unavailable(_) => None,
            },
            available: book.available,
            status: BookStatus::Unread,
            progress: 0,
            linked: verso_core::library::source::is_linked(&book.path),
            pinned: false,
            hidden: false,
        }
    }
}

/// Whether a linked book can be opened now, answered off the bridge dispatcher.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LinkedBookCheck {
    Open,
    /// Its file changed since it was listed: scan these folders before opening it.
    Changed {
        folders: Vec<LinkedFolder>,
    },
    /// Access to the folder that shows it was lost: reconnect it.
    LostAccess {
        folder: Option<LinkedFolder>,
    },
}

/// How the phone orders library books.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LibrarySort {
    Title,
    Author,
    Series,
    RecentlyRead,
    RecentlyAdded,
}
impl From<LibrarySort> for Sort {
    fn from(sort: LibrarySort) -> Self {
        match sort {
            LibrarySort::Title => Sort::Title,
            LibrarySort::Author => Sort::Author,
            LibrarySort::Series => Sort::Series,
            LibrarySort::RecentlyRead => Sort::RecentlyRead,
            LibrarySort::RecentlyAdded => Sort::RecentlyAdded,
        }
    }
}

/// Which Library tab the phone shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LibraryBrowse {
    AllBooks,
    Folders,
    Authors,
    Series,
    Genres,
    Status,
    Collections,
}
impl From<LibraryBrowse> for Tab {
    fn from(browse: LibraryBrowse) -> Self {
        match browse {
            LibraryBrowse::AllBooks => Tab::Books,
            LibraryBrowse::Folders => Tab::Folders,
            LibraryBrowse::Authors => Tab::Authors,
            LibraryBrowse::Series => Tab::Series,
            LibraryBrowse::Genres => Tab::Genres,
            LibraryBrowse::Status => Tab::Status,
            LibraryBrowse::Collections => Tab::Collections,
        }
    }
}

/// How a view orders its top-level groups (except Status and Folders).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum LibraryGroupSort {
    #[default]
    Name,
    RecentlyRead,
    RecentlyAdded,
    MostBooks,
}
impl From<LibraryGroupSort> for GroupSort {
    fn from(sort: LibraryGroupSort) -> Self {
        match sort {
            LibraryGroupSort::Name => GroupSort::Name,
            LibraryGroupSort::RecentlyRead => GroupSort::RecentlyRead,
            LibraryGroupSort::RecentlyAdded => GroupSort::RecentlyAdded,
            LibraryGroupSort::MostBooks => GroupSort::MostBooks,
        }
    }
}

/// Which caller a listing request belongs to, so Home and Library queries
/// don't supersede each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LibraryQuerySource {
    Library,
    Home,
    /// Destination folder lists for the file manager, separate from the main Library view.
    Files,
}
impl LibraryQuerySource {
    fn lane(self) -> Lane {
        match self {
            Self::Library => Lane::LibraryQuery,
            Self::Home => Lane::HomeQuery,
            Self::Files => Lane::FilesQuery,
        }
    }
}

/// A library listing request: search text, sort orders, tab and current path.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LibraryQuery {
    pub query: String,
    pub sort: LibrarySort,
    pub group_sort: LibraryGroupSort,
    pub browse: LibraryBrowse,
    /// Folders: the open folder path, or None at the top.
    pub folder: Option<String>,
    /// Group tabs: the open group key, or None at the top.
    pub group: Option<String>,
    /// Authors and Genres: the open series sub-folder key.
    pub series: Option<String>,
}

/// One sample book for a group's mosaic or stack preview.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LibraryGroupCover {
    /// The book's cover key when its art is ready; None shows the shared placeholder.
    pub cover_key: Option<String>,
    pub title: String,
}

/// One folder, author, series, genre, status or collection group in the library.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LibraryGroup {
    pub key: String,
    /// Empty for Unknown author and Standalones, which the UI words.
    pub name: String,
    pub book_count: u32,
    /// Up to four sample books for mosaic and stack previews, those whose
    /// file has cover art first.
    pub covers: Vec<LibraryGroupCover>,
    /// Folders: true for an original folder in a chosen folder; false for a copy or other group.
    pub linked: bool,
}

/// The ordered books and groups for one library query.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LibraryListing {
    pub books: Vec<BookItem>,
    pub groups: Vec<LibraryGroup>,
    /// Books stay in series order rather than the chosen book sort.
    pub series_order: bool,
    /// Folders: the open folder key, including a single chosen root shown at the top.
    pub folder: Option<String>,
}

/// One Library group that holds a book, with its group key and display name.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BookLink {
    pub key: String,
    pub name: String,
}

/// A book's folder in the Folders tab: the folder names joined for display and
/// the route of folder keys/names from the tab's top level.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BookFolder {
    /// Empty for books at the top level of a single library root.
    pub name: String,
    pub segments: Vec<BookLink>,
}

/// A book's reading status, from the core's rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum BookStatus {
    Reading,
    Unread,
    Finished,
    DidNotFinish,
}
impl From<ReadingStatus> for BookStatus {
    fn from(status: ReadingStatus) -> Self {
        match status {
            ReadingStatus::Reading => BookStatus::Reading,
            ReadingStatus::Unread => BookStatus::Unread,
            ReadingStatus::Finished => BookStatus::Finished,
            ReadingStatus::DidNotFinish => BookStatus::DidNotFinish,
        }
    }
}

/// A book's details and reading state for the details screen.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BookDetails {
    pub book: BookItem,
    pub status: BookStatus,
    /// Progress in basis points (`0..=10_000`).
    pub progress: u32,
    pub last_opened: u64,
    pub finished: bool,
    pub pinned: bool,
    pub hidden: bool,
    /// The description text read from the book file, when it has one.
    pub synopsis: Option<String>,
    /// Saved highlights and bookmarks in the book's manifest (0 when it has
    /// none, or its manifest can't be read).
    pub annotations: u32,
    /// Author groups that hold the book; empty for Unknown author.
    pub authors: Vec<BookLink>,
    /// The series group that holds the book, when it has a series.
    pub series: Option<BookLink>,
    /// Genre groups that hold the book; empty when it has no linkable genres.
    pub genres: Vec<BookLink>,
    /// The book's folder in the Folders tab, when it is in the library.
    pub folder: Option<BookFolder>,
    pub file_name: String,
    pub file_size: u64,
    /// The language tag from the book's metadata, empty when absent.
    pub language: String,
    /// The local day the book was added (`YYYY-MM-DD`), empty when unknown.
    pub added_day: String,
}

/// Which rule chose the next book the finish screen offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NextBookKind {
    /// A higher series number of the same author, anywhere in the library.
    Series,
    /// An unread book in the finished book's folder.
    Folder,
}
impl From<verso_core::library::next::Kind> for NextBookKind {
    fn from(kind: verso_core::library::next::Kind) -> Self {
        match kind {
            verso_core::library::next::Kind::Series => NextBookKind::Series,
            verso_core::library::next::Kind::Folder => NextBookKind::Folder,
        }
    }
}

/// What follows a finished book, for the finish screen.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NextBook {
    /// The book to offer, with its saved reading state; None when nothing is left.
    pub book: Option<BookItem>,
    /// Which rule chose `book`; None when there is no book.
    pub kind: Option<NextBookKind>,
    /// The finished book was the last numbered volume of its series in the library.
    pub ended: bool,
    /// The finished book's series name, for the "last book" line; empty when it has none.
    pub series: String,
    /// The display name of the folder the offer came from; empty at a single root.
    pub folder: String,
}

/// The library's current index content.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LibrarySnapshot {
    pub revision: u64,
    pub partial: bool,
    pub cached: bool,
    pub books: Vec<BookItem>,
}

impl LibrarySnapshot {
    fn from_snapshot(snapshot: &Snapshot) -> Self {
        Self::from_index(&snapshot.index, snapshot.revision, snapshot.partial, snapshot.cached)
    }

    fn from_index(index: &LibraryIndex, revision: u64, partial: bool, cached: bool) -> Self {
        Self { revision, partial, cached, books: index.books.iter().map(BookItem::from).collect() }
    }
}

/// Maximum number of books a reader can pin to Home.
pub const HOME_PIN_LIMIT: usize = 3;

/// A book shown on Home with its progress and shared menu state.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HomeBook {
    pub book: BookItem,
    /// Progress in basis points (`0..=10_000`).
    pub progress: u32,
    pub last_opened: u64,
    /// Pinned to Home's row under the current book.
    pub pinned: bool,
    /// Finished and not being re-read.
    pub finished: bool,
    /// Opened or has a reading place; false for an unopened book offered to start.
    pub started: bool,
}

/// The parts of Home the phone shows, derived from the core's Home summary.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HomeSnapshot {
    /// The book most recently read (Continue reading), or an unopened book to
    /// start when nothing is in progress, if any.
    pub current: Option<HomeBook>,
    /// Books under the current one, pins first then recent, at most three,
    /// never repeating the current book.
    pub others: Vec<HomeBook>,
}

impl HomeSnapshot {
    fn from_summary(summary: &HomeSummary, start: Option<HomeBook>) -> Self {
        let current = summary.resume().map(home_book_of).or(start);
        let current_id = current.as_ref().map(|book| book.book.id.as_str());
        let others = summary
            .recents(4)
            .into_iter()
            .filter(|entry| Some(entry.book.id.as_str()) != current_id)
            .take(3)
            .map(home_book_of)
            .collect();
        Self { current, others }
    }
}

/// Leaves Home for the next drain, from the saved summary. Only the library
/// job thread calls it and it always reads the newest summary, so an older
/// Home never replaces a newer one, whichever event asked for it.
fn load_home(store: &Store, worker: &Worker, bridge: &Bridge<LibraryEvent>, ready: &Mutex<Option<HomeSnapshot>>) {
    let Some(summary) = store.home_summary() else { return };
    // With a book to resume, Home doesn't wait for the index to load.
    let start = if summary.resume().is_some() {
        None
    } else {
        start_book(store, &worker.current()).map(|(book, state)| home_book_of_start(&book, &state))
    };
    *ready.lock_unpoisoned() = Some(HomeSnapshot::from_summary(&summary, start));
    bridge.wake();
}

/// The phone's unopened book offered under Continue reading, chosen apart
/// from the Kindle shelf: newest first, available, never opened, not finished,
/// given up or hidden. Reads only the states that actually exist, stopping at
/// the first match. Runs on the library job thread.
fn start_book(store: &Store, index: &LibraryIndex) -> Option<(Book, BookState)> {
    let saved = store.saved_book_ids();
    let mut books: Vec<&Book> = index.books.iter().filter(|book| book.available && book.error.is_none()).collect();
    books.sort_by(|a, b| {
        let newest = |book: &Book| (book.stamp.modified_secs, book.stamp.modified_nanos);
        newest(b).cmp(&newest(a)).then_with(|| a.path.cmp(&b.path))
    });
    for book in books {
        let state = saved.book(store, &book.id);
        if state.last_opened == 0
            && state.position.0.is_empty()
            && !state.finished
            && !state.did_not_finish
            && !state.hidden_from_continue
        {
            return Some((book.clone(), state));
        }
    }
    None
}

fn home_book_of_start(book: &Book, state: &BookState) -> HomeBook {
    let status: BookStatus = ReadingStatus::of(state).into();
    let progress = state.progress.min(10_000);
    let pinned = state.pinned();
    let hidden = state.hidden_from_continue;
    HomeBook {
        book: BookItem { status, progress, pinned, hidden, ..BookItem::from(book) },
        progress,
        last_opened: state.last_opened,
        pinned,
        finished: status == BookStatus::Finished,
        started: !state.position.0.is_empty() || state.last_opened > 0,
    }
}

fn home_book_of(entry: &verso_core::library::home::Entry) -> HomeBook {
    let status: BookStatus = ReadingStatus::of_home(&entry.status).into();
    let progress = entry.status.progress.min(10_000);
    let pinned = entry.is_pinned();
    let hidden = entry.status.hidden_from_continue;
    HomeBook {
        book: BookItem { status, progress, pinned, hidden, ..BookItem::from(&entry.book) },
        progress,
        last_opened: entry.status.last_opened,
        pinned,
        finished: status == BookStatus::Finished,
        started: entry.status.has_position || entry.status.last_opened > 0,
    }
}

/// A shared book menu action, handled by the same rules on Home, Library and
/// search. Menu labels follow the book's displayed state; these apply it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum BookAction {
    MarkFinished,
    MarkUnfinished,
    MarkDidNotFinish,
    Pin,
    Unpin,
    HideFromHome,
    ShowOnHome,
}

/// Why a shared book action or its Undo didn't apply.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum BookActionError {
    /// All three pins are already used.
    PinLimit,
    Failed {
        message: String,
    },
}

/// One edit of a user collection, for the event that reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CollectionAction {
    Create,
    Rename,
    Delete,
    AddBooks,
    RemoveBooks,
    MoveBooks,
    Undo,
}

/// Why a collection edit or query didn't happen. A newer, over-limit or
/// unreadable file stays untouched; a damaged one is set aside and reads empty.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CollectionError {
    InvalidName,
    DuplicateName,
    NotFound,
    TooManyCollections,
    TooManyBooks,
    Failed { message: String },
}
impl From<CoreCollectionError> for CollectionError {
    fn from(error: CoreCollectionError) -> Self {
        match error {
            CoreCollectionError::InvalidName => Self::InvalidName,
            CoreCollectionError::DuplicateName => Self::DuplicateName,
            CoreCollectionError::NotFound => Self::NotFound,
            CoreCollectionError::TooManyCollections => Self::TooManyCollections,
            CoreCollectionError::TooManyBooks => Self::TooManyBooks,
            CoreCollectionError::Failed { message } => Self::Failed { message },
        }
    }
}

/// A collection as the phone lists it: its id and name, how many of its
/// books are currently available, and up to four ready cover keys.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct CollectionSummary {
    pub id: String,
    pub name: String,
    pub available_count: u32,
    pub cover_keys: Vec<String>,
}

/// What one collection edit or its Undo changed.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct CollectionChange {
    pub action: CollectionAction,
    /// The created, changed or deleted collection; for a move, the source.
    pub id: String,
    /// The destination collection of a move.
    pub other_id: Option<String>,
    /// The resulting name of a create or rename.
    pub name: Option<String>,
    /// Book ids whose membership actually changed.
    pub books: Vec<String>,
    /// The touched collections that still exist, with fresh counts and covers.
    pub collections: Vec<CollectionSummary>,
}

const COLLECTION_COVER_KEYS: usize = 4;

/// Scan/cover progress and errors.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LibraryStatus {
    pub scanning: bool,
    pub working: bool,
    pub errors: Vec<String>,
    pub missing: Vec<String>,
    pub rescan: u64,
}

impl From<&Status> for LibraryStatus {
    fn from(status: &Status) -> Self {
        Self {
            scanning: status.scanning,
            working: status.working,
            errors: status.errors.clone(),
            missing: status.missing.iter().map(|path| path.display().to_string()).collect(),
            rescan: status.rescan,
        }
    }
}

/// Events returned by [`Library::drain`].
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum LibraryEvent {
    Snapshot {
        snapshot: LibrarySnapshot,
    },
    Status {
        status: LibraryStatus,
    },
    Home {
        home: HomeSnapshot,
    },
    Imported {
        request_id: u64,
        book: BookItem,
    },
    /// A batch of linked documents is in the library: the books of those that
    /// are, some by name only, and the documents that aren't. `waiting` more
    /// hold content the library already has, and join with a complete listing.
    /// `stopped` when [`Library::stop_linking`] cut it short.
    Linked {
        request_id: u64,
        books: Vec<BookItem>,
        failures: Vec<LinkFailure>,
        waiting: u32,
        stopped: bool,
        /// Books accepted in this batch, kept even when `books` is held back while reading.
        found: u32,
        /// Books still queued to have their contents read.
        unread: u64,
    },
    /// A chosen folder was unlinked and the change saved. Its files weren't touched.
    Unlinked {
        request_id: u64,
        error: Option<ImportError>,
    },
    /// Some books added by name were read, or couldn't be. One with 0
    /// `remaining` always ends it, also after a stop or a hanging provider.
    LinkedRead {
        remaining: u64,
        failures: Vec<LinkFailure>,
        /// Why the books that were read couldn't be saved.
        error: Option<ImportError>,
    },
    /// The available linked book showing a provider document, answered on a worker.
    LinkedBook {
        request_id: u64,
        book: Option<BookItem>,
    },
    /// Whether a linked book opens now, answered on a worker.
    LinkedCheck {
        request_id: u64,
        check: LinkedBookCheck,
    },
    /// A newly picked folder was saved before its first listing.
    LinkedFolderSaved {
        request_id: u64,
        error: Option<ImportError>,
    },
    /// Reconcile uncertain provider results with a new complete scan.
    LinkedRescan,
    /// An original folder/file operation (or its Undo) finished. `change` is
    /// None when nothing changed; `error` is None for a stale Undo.
    LinkedFileEdited {
        request_id: u64,
        change: Option<LinkedFileChange>,
        error: Option<LinkedFileError>,
    },
    ImportFailed {
        request_id: u64,
        error: ImportError,
    },
    Listing {
        request_id: u64,
        listing: LibraryListing,
    },
    /// Every available book inside a tab/folder/group/series scope, with current saved state.
    ScopeBooks {
        request_id: u64,
        books: Vec<BookItem>,
    },
    Details {
        request_id: u64,
        details: Box<BookDetails>,
    },
    /// The next book to offer after a finish, with its current reading state.
    NextBook {
        request_id: u64,
        next: NextBook,
    },
    Cover {
        request_id: u64,
        key: String,
        png: Option<Vec<u8>>,
        small: bool,
    },
    Deleted {
        request_id: u64,
        deleted: u64,
        removed_books: Vec<String>,
        errors: Vec<String>,
    },
    Finished {
        request_id: u64,
        finished: bool,
        changed: Vec<String>,
        error: Option<String>,
    },
    /// A shared book menu action finished changing the same status, hidden
    /// and pin fields every menu uses.
    BookAction {
        request_id: u64,
        action: BookAction,
        changed: Vec<String>,
        error: Option<BookActionError>,
    },
    /// The last book action, or a finish made in the reader, was undone.
    Undo {
        request_id: u64,
        changed: Vec<String>,
        error: Option<BookActionError>,
    },
    /// The collection list with current availability counts and covers, or
    /// why the collections file couldn't be read.
    Collections {
        request_id: u64,
        collections: Vec<CollectionSummary>,
        error: Option<CollectionError>,
    },
    /// Collections that contain every requested book id, in saved order.
    CollectionsHolding {
        request_id: u64,
        ids: Vec<String>,
        error: Option<CollectionError>,
    },
    /// One collection edit finished: one durable file change, and what changed.
    CollectionEdited {
        request_id: u64,
        change: Option<CollectionChange>,
        error: Option<CollectionError>,
    },
    /// The latest collection edit was undone by its notice.
    CollectionUndo {
        request_id: u64,
        change: Option<CollectionChange>,
        error: Option<CollectionError>,
    },
    Contents {
        request_id: u64,
        books: u64,
        folders: u64,
        other_files: u64,
        error: Option<String>,
    },
    WorkerGone,
}

enum ImportJob {
    Restore,
    Import { request_id: u64, file: File, display_name: String, mime_type: Option<String> },
    Link { request_id: u64, listings: Vec<LinkedListing>, retry: bool, stops: u64 },
    Unlink { request_id: u64, uri: String },
    LinkedBook { request_id: u64, authority: String, document_id: String },
    CheckLinkedBook { request_id: u64, book_id: String },
    AddLinkedFolder { request_id: u64, folder: LinkedFolder },
    FileAction { request_id: u64, action: FileAction },
}

#[derive(Clone)]
struct UndoEntry {
    id: String,
    before: StatusFields,
    after: StatusFields,
}

enum CollectionOp {
    Create { name: String, books: Vec<String> },
    Rename { id: String, name: String },
    Delete { id: String },
    AddBooks { id: String, books: Vec<String> },
    RemoveBooks { id: String, books: Vec<String> },
    MoveBooks { from: String, to: String, books: Vec<String> },
}
impl CollectionOp {
    fn action(&self) -> CollectionAction {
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

struct CollectionUndoRecord {
    request_id: u64,
    undo: Option<CollectionUndo>,
    /// `Store::book_saves` when the edit request was made: books deleted
    /// since stay out of the edit and an Undo.
    since: u64,
}

/// Metadata collected for a book's details before the job thread reads its
/// synopsis and reading state.
struct DetailsExtras {
    path: PathBuf,
    wants_synopsis: bool,
    authors: Vec<BookLink>,
    series: Option<BookLink>,
    genres: Vec<BookLink>,
    folder: Option<BookFolder>,
    file_name: String,
    file_size: u64,
    language: String,
    added_day: String,
}

fn group_contains(group: &verso_core::library::groups::Group, index: usize) -> bool {
    group.books.contains(&index) || group.series.iter().any(|series| series.books.contains(&index))
}

/// Maximum characters kept for a book's plain-text synopsis on the details screen.
const MAX_SYNOPSIS_CHARS: usize = 8_192;

/// Converts a raw synopsis (plain text or EPUB HTML description) into clean,
/// bounded plain-text paragraphs, returning `None` for empty or tag-only text.
fn plain_synopsis(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let has_html_tag = trimmed
        .as_bytes()
        .windows(2)
        .any(|pair| pair[0] == b'<' && (pair[1].is_ascii_alphabetic() || pair[1] == b'/' || pair[1] == b'!'));
    let mut paragraphs = Vec::new();
    if has_html_tag {
        for block in verso_core::dictionary::html_blocks(trimmed) {
            let text = block.text.trim();
            if !text.is_empty() {
                paragraphs.push(text.to_owned());
            }
        }
    } else {
        for chunk in trimmed.split("\n\n") {
            let piece = chunk.trim();
            if piece.is_empty() {
                continue;
            }
            for block in verso_core::dictionary::html_blocks(piece) {
                let text = block.text.trim();
                if !text.is_empty() {
                    paragraphs.push(text.to_owned());
                }
            }
        }
    }
    if paragraphs.is_empty() {
        return None;
    }
    let joined = paragraphs.join("\n\n");
    let bounded = if joined.chars().count() > MAX_SYNOPSIS_CHARS {
        joined.chars().take(MAX_SYNOPSIS_CHARS).collect::<String>().trim_end().to_owned()
    } else {
        joined
    };
    (!bounded.is_empty()).then_some(bounded)
}

fn root_labels(links: &Links, books_dir: &Path) -> HashMap<PathBuf, String> {
    let mut labels = links.root_labels();
    labels.insert(collections::normalize(books_dir), "Verso".to_owned());
    labels
}

/// The Folders tab route for a book file: the root is omitted when there is a
/// single root (the tab shows its children at the top level), and kept for
/// multiple roots, matching `query::listing`.
fn details_folder(
    collections: &Collections,
    book_path: &Path,
    root_labels: &HashMap<PathBuf, String>,
) -> Option<BookFolder> {
    let folder = verso_core::library::source::folder(book_path)
        .map(|(_, folder)| collections::normalize(&folder))
        .or_else(|| book_path.parent().map(collections::normalize))?;
    if !collections.folders.contains_key(&folder) {
        return None;
    }
    let mut roots: Vec<&PathBuf> =
        collections.roots.iter().filter(|root| folder == **root || folder.starts_with(root)).collect();
    roots.sort_by_key(|root| std::cmp::Reverse(root.as_os_str().len()));
    let root = *roots.first()?;
    let mut chain = Vec::new();
    let mut current = folder;
    loop {
        chain.push(current.clone());
        if current == *root {
            break;
        }
        current = collections.folders.get(&current)?.parent.clone()?;
    }
    chain.reverse();
    if collections.roots.len() == 1 && chain.first().is_some_and(|first| first == root) {
        chain.remove(0);
    }
    let segments: Vec<BookLink> = chain
        .iter()
        .map(|path| {
            let name = if path == root {
                root_labels
                    .get(path)
                    .filter(|label| !label.is_empty())
                    .cloned()
                    .unwrap_or_else(|| collections::name(path))
            } else {
                collections::name(path)
            };
            BookLink { key: path.to_string_lossy().into_owned(), name }
        })
        .collect();
    let name = segments.iter().map(|segment| segment.name.as_str()).collect::<Vec<_>>().join(" › ");
    Some(BookFolder { name, segments })
}

/// The Folders tab's name for the folder a book sits in: a root's label when
/// several roots exist, the folder's own name below it, and empty for a book
/// directly in the single root (the UI words it as the library).
fn folder_display_name(book: &Book, collections: &Collections, labels: &HashMap<PathBuf, String>) -> String {
    let Some(folder) = verso_core::library::next::folder_of(&book.path) else {
        return String::new();
    };
    if !collections.roots.contains(&folder) {
        return collections::name(&folder);
    }
    if collections.roots.len() == 1 {
        return String::new();
    }
    labels.get(&folder).filter(|label| !label.is_empty()).cloned().unwrap_or_else(|| collections::name(&folder))
}

enum LibraryJob {
    Cover {
        request_id: u64,
        key: String,
        small: bool,
    },
    LoadHome {
        /// Rebuild Home in full after a reader session, keeping the quick
        /// update that still keeps the phone responsive.
        rebuild: bool,
    },
    LoadOpened,
    Finished {
        request_id: u64,
        ids: Vec<String>,
        finished: bool,
        since: u64,
    },
    Action {
        request_id: u64,
        action: BookAction,
        ids: Vec<String>,
        since: u64,
    },
    Undo {
        request_id: u64,
        /// The action request a toast's Undo belongs to; older ones do nothing.
        action_request_id: u64,
        since: u64,
    },
    UndoFinish {
        request_id: u64,
        undo: FinishUndo,
        since: u64,
    },
    Listing {
        request_id: u64,
        lane: Lane,
        generation: u64,
        query: LibraryQuery,
        index: Arc<LibraryIndex>,
        collections: Arc<Collections>,
        groups: Arc<Groups>,
    },
    ScopeBooks {
        request_id: u64,
        query: LibraryQuery,
        index: Arc<LibraryIndex>,
        collections: Arc<Collections>,
        groups: Arc<Groups>,
    },
    Details {
        request_id: u64,
        generation: u64,
        book: BookItem,
        extras: Box<DetailsExtras>,
    },
    NextBook {
        request_id: u64,
        lane: Lane,
        generation: u64,
        finished_id: String,
        index: Arc<LibraryIndex>,
        collections: Arc<Collections>,
    },
    Collections {
        request_id: u64,
    },
    CollectionsHolding {
        request_id: u64,
        ids: Vec<String>,
    },
    CollectionEdit {
        request_id: u64,
        op: CollectionOp,
        since: u64,
    },
    CollectionUndo {
        request_id: u64,
        action_request_id: u64,
    },
}

struct LibraryState {
    snapshot: Option<LibrarySnapshot>,
    status: Option<LibraryStatus>,
    index: Option<Arc<LibraryIndex>>,
    collections: Option<Arc<Collections>>,
    groups: Option<Arc<Groups>>,
    /// Revision, partial and cached of an index whose full Snapshot was held back.
    deferred_snapshot: Option<(u64, bool, bool)>,
}

/// The library over the core worker, with a [`Bridge`] for wake-and-drain.
#[derive(uniffi::Object)]
pub struct Library {
    links: Arc<Links>,
    books_dir: PathBuf,
    worker: Worker,
    bridge: Arc<Bridge<LibraryEvent>>,
    jobs: JobWorker<LibraryJob>,
    import_jobs: JobWorker<ImportJob>,
    state: Mutex<LibraryState>,
    /// Shared with the job thread for status/removal counters taken when a
    /// request is made on the bridge.
    store: Store,
    /// The newest Home built on the job thread, waiting for a drain.
    ready_home: Arc<Mutex<Option<HomeSnapshot>>>,
    /// Cover requests still wanted; one that left the screen is dropped.
    covers: Arc<Mutex<HashSet<u64>>>,
    next_request: AtomicU64,
    core_worker_gone: AtomicBool,
    closed: AtomicBool,
}

impl Library {
    /// Covers are made again with `stretch`, in the background.
    pub(crate) fn set_stretch_covers(&self, stretch: bool) {
        self.worker.set_stretch_covers(stretch);
    }

    pub(crate) fn open(
        store: Store,
        paths: Arc<CorePaths>,
        waker: Arc<dyn Waker>,
        links: Arc<Links>,
    ) -> Result<Arc<Self>, MobileError> {
        let bridge = Arc::new(Bridge::new(waker.clone()));
        let worker = store.library_worker_with(bridge::core_waker(waker), || None);
        let books_dir = paths
            .library_folders
            .first()
            .cloned()
            .ok_or_else(|| MobileError::InvalidInput { message: "the app has no books folder".into() })?;
        std::fs::create_dir_all(&books_dir)
            .map_err(|e| MobileError::Io { message: format!("creating {}: {e}", books_dir.display()) })?;
        let covers = Arc::new(Mutex::new(HashSet::new()));
        let ready_home: Arc<Mutex<Option<HomeSnapshot>>> = Arc::new(Mutex::new(None));
        let job_worker = {
            let (store, bridge, links, books_dir) = (store.clone(), bridge.clone(), links.clone(), books_dir.clone());
            let covers = covers.clone();
            let ready_home = ready_home.clone();
            let mut ranks: Ranks = HashMap::new();
            let mut search = SearchCache::default();
            let mut search_index: Option<Arc<LibraryIndex>> = None;
            let mut last_action: Option<(u64, Vec<UndoEntry>, u64)> = None;
            let mut last_collection_action: Option<CollectionUndoRecord> = None;
            let worker = worker.clone();
            JobWorker::spawn("verso-mobile-library", bridge.clone(), LibraryEvent::WorkerGone, move |job| match job {
                LibraryJob::Cover { request_id, key, small } => {
                    if !covers.lock_unpoisoned().contains(&request_id) {
                        return;
                    }
                    let path = if small { store.small_cover_path(&key) } else { store.cover_path(&key) };
                    let png = std::fs::read(path).ok();
                    if covers.lock_unpoisoned().remove(&request_id) {
                        bridge.post_always(LibraryEvent::Cover { request_id, key, png, small });
                    }
                }
                LibraryJob::LoadHome { rebuild } => {
                    ranks = store.opened().map(|opened| opened.ranks()).unwrap_or_default();
                    load_home(&store, &worker, &bridge, &ready_home);
                    if rebuild {
                        worker.refresh_home();
                    }
                }
                LibraryJob::LoadOpened => {
                    ranks = store.opened().map(|opened| opened.ranks()).unwrap_or_default();
                }
                LibraryJob::Finished { request_id, ids, finished, since } => {
                    let action = if finished { BookAction::MarkFinished } else { BookAction::MarkUnfinished };
                    let index = worker.current();
                    let run = run_book_action(&store, &index, action, &ids, since);
                    last_action = Some((request_id, run.undo, since));
                    post_home_update(&store, &worker, &bridge, &ready_home);
                    bridge.post_always(LibraryEvent::Finished {
                        request_id,
                        finished,
                        changed: run.changed,
                        error: run.error.map(|error| match error {
                            BookActionError::PinLimit => "up to three books can be pinned".into(),
                            BookActionError::Failed { message } => message,
                        }),
                    });
                }
                LibraryJob::Action { request_id, action, ids, since } => {
                    let index = worker.current();
                    let run = run_book_action(&store, &index, action, &ids, since);
                    last_action = Some((request_id, run.undo, since));
                    post_home_update(&store, &worker, &bridge, &ready_home);
                    bridge.post_always(LibraryEvent::BookAction {
                        request_id,
                        action,
                        changed: run.changed,
                        error: run.error,
                    });
                }
                LibraryJob::Undo { request_id, action_request_id, since } => {
                    let (attempted, changed, error) = match last_action.take() {
                        Some((id, entries, action_since)) if id == action_request_id => {
                            let attempted = !entries.is_empty();
                            let (changed, error) = if attempted {
                                let index = worker.current();
                                run_undo(&store, &index, entries, action_since.min(since))
                            } else {
                                (Vec::new(), None)
                            };
                            (attempted, changed, error)
                        }
                        other => {
                            last_action = other;
                            (false, Vec::new(), None)
                        }
                    };
                    if attempted {
                        post_home_update(&store, &worker, &bridge, &ready_home);
                    }
                    bridge.post_always(LibraryEvent::Undo { request_id, changed, error });
                }
                LibraryJob::UndoFinish { request_id, undo, since } => {
                    let (changed, error) = run_finish_undo(&store, &worker.current(), &undo, since);
                    if !changed.is_empty() {
                        post_home_update(&store, &worker, &bridge, &ready_home);
                    }
                    bridge.post_always(LibraryEvent::Undo { request_id, changed, error });
                }
                LibraryJob::Listing { request_id, lane, generation, query, index, collections, groups } => {
                    if search_index.as_ref().is_none_or(|cached| !Arc::ptr_eq(cached, &index)) {
                        search.sync(&index);
                        search_index = Some(index.clone());
                    }
                    let user_collections = match store.collections() {
                        Ok(collections) => collections,
                        Err(error) => {
                            log::warn!("reading collections for a listing: {error}");
                            Vec::new()
                        }
                    };
                    // Only saved books are read, and each once per listing: Status groups need
                    // every status, while other tabs only read the listed books' progress.
                    let saved = store.saved_book_ids();
                    let states_cache: RefCell<HashMap<usize, (ReadingStatus, u32, bool, bool)>> =
                        RefCell::new(HashMap::new());
                    let states = |i: usize| -> (ReadingStatus, u32, bool, bool) {
                        if let Some(&found) = states_cache.borrow().get(&i) {
                            return found;
                        }
                        let value = match index.books.get(i).filter(|book| book.available) {
                            Some(book) => {
                                let state = saved.book(&store, &book.id);
                                (
                                    ReadingStatus::of(&state),
                                    state.progress.min(10_000),
                                    state.pinned(),
                                    state.hidden_from_continue,
                                )
                            }
                            None => (ReadingStatus::Unread, 0, false, false),
                        };
                        states_cache.borrow_mut().insert(i, value);
                        value
                    };
                    let labels = (query.browse == LibraryBrowse::Folders
                        && query.folder.is_none()
                        && collections.roots.len() > 1)
                        .then(|| root_labels(&links, &books_dir));
                    let listing = build_listing(
                        &index,
                        &collections,
                        &groups,
                        &user_collections,
                        &mut search,
                        &ranks,
                        &states,
                        labels.as_ref(),
                        &query,
                    );
                    bridge.post(lane, generation, LibraryEvent::Listing { request_id, listing });
                }
                LibraryJob::ScopeBooks { request_id, query, index, collections, groups } => {
                    let user_collections = match store.collections() {
                        Ok(collections) => collections,
                        Err(error) => {
                            log::warn!("reading collections for scope books: {error}");
                            Vec::new()
                        }
                    };
                    let saved = store.saved_book_ids();
                    let states_cache: RefCell<HashMap<usize, (ReadingStatus, u32, bool, bool)>> =
                        RefCell::new(HashMap::new());
                    let states = |i: usize| -> (ReadingStatus, u32, bool, bool) {
                        if let Some(&found) = states_cache.borrow().get(&i) {
                            return found;
                        }
                        let value = match index.books.get(i).filter(|book| book.available) {
                            Some(book) => {
                                let state = saved.book(&store, &book.id);
                                (
                                    ReadingStatus::of(&state),
                                    state.progress.min(10_000),
                                    state.pinned(),
                                    state.hidden_from_continue,
                                )
                            }
                            None => (ReadingStatus::Unread, 0, false, false),
                        };
                        states_cache.borrow_mut().insert(i, value);
                        value
                    };
                    let books =
                        build_scope_books(&index, &collections, &groups, &user_collections, &ranks, &states, &query);
                    bridge.post_always(LibraryEvent::ScopeBooks { request_id, books });
                }
                LibraryJob::Details { request_id, generation, mut book, extras } => {
                    let DetailsExtras {
                        path,
                        wants_synopsis,
                        authors,
                        series,
                        genres,
                        folder,
                        file_name,
                        file_size,
                        language,
                        added_day,
                    } = *extras;
                    let state = store.book(&book.id);
                    let status: BookStatus = ReadingStatus::of(&state).into();
                    let progress = state.progress.min(10_000);
                    let pinned = state.pinned();
                    let hidden = state.hidden_from_continue;
                    book.status = status;
                    book.progress = progress;
                    book.pinned = pinned;
                    book.hidden = hidden;
                    let synopsis = if wants_synopsis {
                        match verso_core::library::read_synopsis(&path) {
                            Ok(text) => text.and_then(|raw| plain_synopsis(&raw)),
                            Err(error) => {
                                log::debug!("reading synopsis for {}: {error}", path.display());
                                None
                            }
                        }
                    } else {
                        None
                    };
                    // The count behind the details screen's Notes row.
                    let annotations = worker
                        .current()
                        .books
                        .iter()
                        .find(|b| b.id == book.id)
                        .map(|b| if b.annotation_id.is_empty() { b.id.clone() } else { b.annotation_id.clone() })
                        .unwrap_or_else(|| book.id.clone());
                    // The manifest alone: reading every record file would cost
                    // thousands of reads for a book with many imported highlights.
                    let annotations =
                        u32::try_from(verso_core::annotations::notes::count(&store, &annotations)).unwrap_or(u32::MAX);
                    let details = BookDetails {
                        book,
                        status,
                        progress,
                        last_opened: state.last_opened,
                        finished: state.finished,
                        pinned,
                        hidden,
                        synopsis,
                        annotations,
                        authors,
                        series,
                        genres,
                        folder,
                        file_name,
                        file_size,
                        language,
                        added_day,
                    };
                    bridge.post(
                        crate::bridge::Lane::Details,
                        generation,
                        LibraryEvent::Details { request_id, details: Box::new(details) },
                    );
                }
                LibraryJob::NextBook { request_id, lane, generation, finished_id, index, collections } => {
                    let saved = store.saved_book_ids();
                    let state_of = |id: &str| saved.book(&store, id);
                    let next = match index.books.iter().find(|book| book.id == finished_id) {
                        Some(finished) => {
                            let offer = verso_core::library::next::next_book(&index, finished, state_of);
                            let book = offer.book.map(|book| {
                                let state = saved.book(&store, &book.id);
                                BookItem {
                                    status: ReadingStatus::of(&state).into(),
                                    progress: state.progress.min(10_000),
                                    pinned: state.pinned(),
                                    hidden: state.hidden_from_continue,
                                    ..BookItem::from(book)
                                }
                            });
                            NextBook {
                                book,
                                kind: offer.kind.map(NextBookKind::from),
                                ended: offer.ended,
                                series: finished.metadata.series.clone(),
                                folder: folder_display_name(finished, &collections, &root_labels(&links, &books_dir)),
                            }
                        }
                        // The dispatcher checked the book was there; a delete
                        // since then still answers.
                        None => NextBook {
                            book: None,
                            kind: None,
                            ended: false,
                            series: String::new(),
                            folder: String::new(),
                        },
                    };
                    bridge.post(lane, generation, LibraryEvent::NextBook { request_id, next });
                }
                LibraryJob::Collections { request_id } => {
                    let (collections, error) = match store.collections() {
                        Ok(collections) => {
                            let index = worker.current();
                            let books = available_books(&index);
                            let summaries = collections.iter().map(|c| collection_summary(c, &books)).collect();
                            (summaries, None)
                        }
                        Err(error) => (Vec::new(), Some(error.into())),
                    };
                    bridge.post_always(LibraryEvent::Collections { request_id, collections, error });
                }
                LibraryJob::CollectionsHolding { request_id, ids } => match store.collections() {
                    Ok(collections) => {
                        let held = collections_holding(&collections, &ids);
                        bridge.post_always(LibraryEvent::CollectionsHolding { request_id, ids: held, error: None });
                    }
                    Err(error) => bridge.post_always(LibraryEvent::CollectionsHolding {
                        request_id,
                        ids: Vec::new(),
                        error: Some(error.into()),
                    }),
                },
                LibraryJob::CollectionEdit { request_id, op, since } => {
                    let action = op.action();
                    match run_collection_op(&store, &op, since) {
                        Ok(core) => {
                            let undo = core.undo.clone();
                            let index = worker.current();
                            let change = collection_change(&store, &index, action, core);
                            last_collection_action = Some(CollectionUndoRecord { request_id, undo, since });
                            bridge.post_always(LibraryEvent::CollectionEdited {
                                request_id,
                                change: Some(change),
                                error: None,
                            });
                        }
                        Err(error) => bridge.post_always(LibraryEvent::CollectionEdited {
                            request_id,
                            change: None,
                            error: Some(error.into()),
                        }),
                    }
                }
                LibraryJob::CollectionUndo { request_id, action_request_id } => {
                    let record = last_collection_action.take();
                    match record {
                        Some(record) if record.request_id == action_request_id => match record.undo {
                            Some(undo) => {
                                let index = worker.current();
                                let keep = |id: &str| !store.book_removed_since(id, record.since);
                                match store.undo_collection(&undo, &keep) {
                                    Ok(core) => {
                                        let change = collection_change(&store, &index, CollectionAction::Undo, core);
                                        bridge.post_always(LibraryEvent::CollectionUndo {
                                            request_id,
                                            change: Some(change),
                                            error: None,
                                        });
                                    }
                                    Err(error) => bridge.post_always(LibraryEvent::CollectionUndo {
                                        request_id,
                                        change: None,
                                        error: Some(error.into()),
                                    }),
                                }
                            }
                            None => bridge.post_always(LibraryEvent::CollectionUndo {
                                request_id,
                                change: None,
                                error: None,
                            }),
                        },
                        Some(record) => {
                            last_collection_action = Some(record);
                            bridge.post_always(LibraryEvent::CollectionUndo { request_id, change: None, error: None });
                        }
                        None => {
                            bridge.post_always(LibraryEvent::CollectionUndo { request_id, change: None, error: None })
                        }
                    }
                }
            })
            .map_err(|e| MobileError::Io { message: format!("starting the library worker: {e}") })?
        };
        let import_worker = {
            let links = links.clone();
            let (store, worker, bridge, books_dir) = (store.clone(), worker.clone(), bridge.clone(), books_dir.clone());
            let gone = LibraryEvent::WorkerGone;
            let posts = bridge.clone();
            let text_files = store.config().text_files;
            let mut discovery =
                Discovery::new(links.clone(), worker.clone(), text_files, move |event| posts.post_always(event));
            JobWorker::spawn_with_idle("verso-mobile-import", bridge.clone(), gone, move |job| match job {
                None => discovery.read_next(),
                Some(ImportJob::Import { request_id, file, display_name, mime_type }) => {
                    let event = match import::import_book(
                        file,
                        &display_name,
                        mime_type.as_deref(),
                        &books_dir,
                        &store,
                        &worker,
                    ) {
                        Ok(book) => LibraryEvent::Imported { request_id, book: BookItem::from(&book) },
                        Err(error) => LibraryEvent::ImportFailed { request_id, error },
                    };
                    bridge.post_always(event);
                    true
                }
                Some(ImportJob::Restore) => {
                    links.restore();
                    bridge.wake();
                    discovery.resume();
                    true
                }
                Some(ImportJob::Link { request_id, listings, retry, stops }) => {
                    discovery.reconcile(request_id, listings, retry, stops);
                    true
                }
                Some(ImportJob::Unlink { request_id, uri }) => {
                    discovery.unlink(request_id, uri);
                    true
                }
                Some(ImportJob::LinkedBook { request_id, authority, document_id }) => {
                    discovery.linked_book_for(request_id, &authority, &document_id);
                    true
                }
                Some(ImportJob::CheckLinkedBook { request_id, book_id }) => {
                    discovery.check_linked_book(request_id, &book_id);
                    true
                }
                Some(ImportJob::AddLinkedFolder { request_id, folder }) => {
                    let error = discovery.add_folder(folder).err();
                    bridge.post_always(LibraryEvent::LinkedFolderSaved { request_id, error });
                    true
                }
                Some(ImportJob::FileAction { request_id, action }) => {
                    let outcome = discovery.file_action(request_id, action);
                    bridge.post_always(LibraryEvent::LinkedFileEdited {
                        request_id,
                        change: outcome.change,
                        error: outcome.error,
                    });
                    true
                }
            })
            .map_err(|e| MobileError::Io { message: format!("starting the import worker: {e}") })?
        };
        import_worker.send(ImportJob::Restore)?;
        job_worker
            .send(LibraryJob::LoadHome { rebuild: false })
            .map_err(|e| MobileError::Io { message: format!("loading Home: {e}") })?;
        Ok(Arc::new(Self {
            links,
            books_dir,
            worker,
            bridge,
            jobs: job_worker,
            import_jobs: import_worker,
            state: Mutex::new(LibraryState {
                snapshot: None,
                status: None,
                index: None,
                collections: None,
                groups: None,
                deferred_snapshot: None,
            }),
            store: store.worker_clone(),
            ready_home,
            covers,
            next_request: AtomicU64::new(0),
            core_worker_gone: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        }))
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// The core worker, for the reader: it pauses it while a book is open.
    pub(crate) fn worker(&self) -> &Worker {
        &self.worker
    }

    /// Called by the reader worker with the original descriptor still held.
    /// A rescan may have retired this path while the book was being read.
    pub(crate) fn confirm_link(&self, book: &Book, mut read: Book) -> Result<Option<Book>, ImportError> {
        let fingerprint = read.fingerprint.clone();
        if book.metadata_pending {
            read.id.clone_from(&book.id);
            Discovery::save_books(&self.worker, vec![(None, read)], Vec::new())?;
        }
        let index = self.worker.current();
        let verified = index
            .books
            .iter()
            .find(|b| b.available && b.id == book.id && b.path == book.path && b.fingerprint == fingerprint);
        if verified.is_none() {
            self.links.mark_changed(&book.path);
        }
        Ok(verified.cloned())
    }

    /// A book closed: reads Home and the opened order again, which its
    /// position writer updated, and rebuilds Home in case the session changed
    /// a status.
    pub(crate) fn reload_home(&self) {
        let _ = self.jobs.send(LibraryJob::LoadHome { rebuild: true });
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

    fn next_request(&self) -> u64 {
        self.next_request.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn current_index(&self) -> Option<Arc<LibraryIndex>> {
        self.state.lock_unpoisoned().index.clone().or_else(|| self.worker.current_nowait())
    }

    fn validate_book_ids(&self, ids: &[String]) -> Result<(), MobileError> {
        let index = self.current_index().ok_or(MobileError::NotReady)?;
        let known: HashSet<&str> = index.books.iter().map(|book| book.id.as_str()).collect();
        for id in ids {
            if !known.contains(id.as_str()) {
                return Err(MobileError::UnknownBook { id: id.clone() });
            }
        }
        Ok(())
    }
}

impl Drop for Library {
    /// Its import thread is joined next and must not read a whole book first.
    fn drop(&mut self) {
        self.links.stop();
    }
}

#[uniffi::export]
impl Library {
    /// The latest snapshot, without blocking. Drained replies update it.
    pub fn snapshot(&self) -> Result<Option<LibrarySnapshot>, MobileError> {
        self.guarded("Library::snapshot", || {
            let mut state = self.state.lock_unpoisoned();
            // It stays held back: the next ordinary drain still has to send its event.
            if let Some((revision, partial, cached)) = state.deferred_snapshot
                && let Some(index) = &state.index
            {
                state.snapshot = Some(LibrarySnapshot::from_index(index, revision, partial, cached));
            }
            Ok(state.snapshot.clone())
        })
    }

    /// The latest scan/cover status, without blocking.
    pub fn status(&self) -> Result<Option<LibraryStatus>, MobileError> {
        self.guarded("Library::status", || Ok(self.state.lock_unpoisoned().status.clone()))
    }

    /// Takes every ready reply and event, applying delete/finished side effects.
    pub fn drain(&self) -> Result<Vec<LibraryEvent>, MobileError> {
        self.drain_inner(false)
    }

    /// Takes replies while a book is open without lowering the full [LibraryEvent::Snapshot]
    /// or the book lists of [LibraryEvent::Linked]; a later [Self::drain] sends the latest
    /// snapshot. Listings and the other events still go on.
    pub fn drain_while_reading(&self) -> Result<Vec<LibraryEvent>, MobileError> {
        self.drain_inner(true)
    }

    fn drain_inner(&self, while_reading: bool) -> Result<Vec<LibraryEvent>, MobileError> {
        self.guarded("Library::drain", || {
            let mut events = Vec::new();
            {
                let mut state = self.state.lock_unpoisoned();
                if let Some(snapshot) = self.worker.take() {
                    let record = (!while_reading).then(|| LibrarySnapshot::from_snapshot(&snapshot));
                    state.index = Some(snapshot.index);
                    state.collections = snapshot.collections.map(|(_, collections)| collections);
                    state.groups = snapshot.groups;
                    if let Some(record) = record {
                        state.snapshot = Some(record.clone());
                        state.deferred_snapshot = None;
                        events.push(LibraryEvent::Snapshot { snapshot: record });
                    } else {
                        state.deferred_snapshot = Some((snapshot.revision, snapshot.partial, snapshot.cached));
                    }
                }
                if !while_reading
                    && let Some((revision, partial, cached)) = state.deferred_snapshot.take()
                    && let Some(index) = &state.index
                {
                    let record = LibrarySnapshot::from_index(index, revision, partial, cached);
                    state.snapshot = Some(record.clone());
                    events.push(LibraryEvent::Snapshot { snapshot: record });
                }
                if let Some(status) = self.worker.take_status() {
                    let record = LibraryStatus::from(&status);
                    state.status = Some(record.clone());
                    events.push(LibraryEvent::Status { status: record });
                }
            }
            while let Some(result) = self.worker.take_delete() {
                if let Some(event) = apply_delete(&self.worker, result) {
                    events.push(event);
                }
            }
            let opened_changed = self.worker.take_opened_changed();
            if self.worker.take_home().is_some() {
                // Already saved; the job thread reads it with the opened order.
                let _ = self.jobs.send(LibraryJob::LoadHome { rebuild: false });
            } else if opened_changed {
                let _ = self.jobs.send(LibraryJob::LoadOpened);
            }
            if let Some(home) = self.ready_home.lock_unpoisoned().take() {
                events.push(LibraryEvent::Home { home });
            }
            events.extend(self.bridge.drain());
            if while_reading {
                for event in &mut events {
                    if let LibraryEvent::Linked { books, .. } = event {
                        books.clear();
                    }
                }
            }
            if self.worker.is_stopped() && !self.core_worker_gone.swap(true, Ordering::SeqCst) {
                events.push(LibraryEvent::WorkerGone);
            }
            Ok(events)
        })
    }

    /// Asks the library worker to scan the library roots again.
    pub fn rescan(&self) -> Result<(), MobileError> {
        self.guarded("Library::rescan", || {
            self.worker.rescan();
            Ok(())
        })
    }

    /// Copies a book from an owned Android file descriptor into the books
    /// folder. The descriptor is closed when the worker finishes (or errors).
    pub fn import(&self, fd: i32, display_name: String, mime_type: Option<String>) -> Result<u64, MobileError> {
        // Owned before anything can fail, so a closed library still closes it.
        // SAFETY: Kotlin passes an owned, open file descriptor.
        let file = (fd >= 0).then(|| unsafe { File::from_raw_fd(fd) });
        self.guarded("Library::import", || {
            let Some(file) = file else {
                return Err(MobileError::InvalidFile { message: "negative descriptor".into() });
            };
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::Import { request_id, file, display_name, mime_type })?;
            Ok(request_id)
        })
    }

    /// Marks the start of a new provider walk. A complete listing from a
    /// walk already in flight cannot resolve an interrupted mutation.
    pub fn begin_linked_scan(&self) {
        self.links.begin_scan();
    }

    pub fn linked_folders(&self) -> Result<Vec<LinkedFolder>, MobileError> {
        self.guarded("Library::linked_folders", || self.links.folders())
    }

    /// The available linked book that shows the provider document `authority`/`document_id`,
    /// answered on the import thread since it may read `linked.json`.
    pub fn linked_book_for(&self, authority: String, document_id: String) -> Result<u64, MobileError> {
        self.guarded("Library::linked_book_for", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::LinkedBook { request_id, authority, document_id })?;
            Ok(request_id)
        })
    }

    /// Whether book `book_id` can be opened now: a linked book's lost folder or changed
    /// file is checked on the import thread, away from the bridge dispatcher.
    pub fn check_linked_book(&self, book_id: String) -> Result<u64, MobileError> {
        self.guarded("Library::check_linked_book", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::CheckLinkedBook { request_id, book_id })?;
            Ok(request_id)
        })
    }

    /// Saves a chosen folder before its first listing so every list includes it at once.
    pub fn add_linked_folder(&self, folder: LinkedFolder) -> Result<u64, MobileError> {
        self.guarded("Library::add_linked_folder", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::AddLinkedFolder { request_id, folder })?;
            Ok(request_id)
        })
    }

    /// The chosen folders book `id` is in, to list them again when it changed.
    /// None for a book that isn't linked.
    pub fn linked_folders_of(&self, id: String) -> Result<Vec<LinkedFolder>, MobileError> {
        self.guarded("Library::linked_folders_of", || {
            let index = self.current_index().ok_or(MobileError::NotReady)?;
            let book = index.books.iter().find(|book| book.id == id);
            Ok(book.map(|book| self.links.folders_of(&book.path)).unwrap_or_default())
        })
    }

    /// Adds the documents seen through one or more chosen folders, in batches
    /// as they are listed. `Linked` follows once they are saved, or
    /// `ImportFailed` when nothing could be. New books join by name and are
    /// read afterwards (`LinkedRead`). Documents refused before are only read
    /// again when they change, or with `retry`.
    pub fn reconcile_links(&self, listings: Vec<LinkedListing>, retry: bool) -> Result<u64, MobileError> {
        self.guarded("Library::reconcile_links", || {
            let request_id = self.next_request();
            let stops = self.links.stops();
            self.import_jobs.send(ImportJob::Link { request_id, listings, retry, stops })?;
            Ok(request_id)
        })
    }

    /// Stops reading linked documents, also those of batches still waiting.
    /// What has joined stays, and the next listing or start goes on.
    pub fn stop_linking(&self) -> Result<(), MobileError> {
        self.guarded("Library::stop_linking", || {
            self.links.stop();
            Ok(())
        })
    }

    /// Creates an empty folder named `name` below the linked folder display
    /// path `parent`. `LinkedFileEdited` follows on the import thread.
    pub fn create_linked_folder(&self, parent: String, name: String) -> Result<u64, MobileError> {
        self.guarded("Library::create_linked_folder", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::CreateFolder { parent, name } })?;
            Ok(request_id)
        })
    }

    /// Renames the original folder at display path `folder` below a chosen
    /// folder. Chosen folder roots cannot be renamed.
    pub fn rename_linked_folder(&self, folder: String, name: String) -> Result<u64, MobileError> {
        self.guarded("Library::rename_linked_folder", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::RenameFolder { folder, name } })?;
            Ok(request_id)
        })
    }

    /// Moves original folders and linked books to the folder at display path
    /// `destination`. Items must be in the same chosen folder.
    pub fn move_linked_items(&self, items: Vec<LinkedFileTarget>, destination: String) -> Result<u64, MobileError> {
        self.guarded("Library::move_linked_items", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::MoveItems { items, destination } })?;
            Ok(request_id)
        })
    }

    /// Counts originals and checks every entry before offering confirmation.
    pub fn preview_linked_delete(&self, items: Vec<LinkedFileTarget>) -> Result<u64, MobileError> {
        self.guarded("Library::preview_linked_delete", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::FileAction { request_id, action: FileAction::PreviewDelete { items } })?;
            Ok(request_id)
        })
    }

    /// Consumes the latest preview once. A new file action supersedes it.
    pub fn confirm_linked_delete(&self, confirmation: u64) -> Result<u64, MobileError> {
        self.guarded("Library::confirm_linked_delete", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::ConfirmDelete { confirmation } })?;
            Ok(request_id)
        })
    }

    /// Undoes the last linked rename or move when `action_request_id` is the
    /// request id its event named. `LinkedFileEdited` follows; a stale id
    /// changes nothing and reports neither change nor error.
    pub fn undo_linked_file_action(&self, action_request_id: u64) -> Result<u64, MobileError> {
        self.guarded("Library::undo_linked_file_action", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::Undo { action_request_id } })?;
            Ok(request_id)
        })
    }

    /// Unlinks the chosen folder `uri` without touching its files. Its books
    /// leave the library; their reading state, annotations and history stay and
    /// come back when the folder is linked again. `Unlinked` follows once saved.
    pub fn unlink_folder(&self, uri: String) -> Result<u64, MobileError> {
        self.guarded("Library::unlink_folder", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::Unlink { request_id, uri })?;
            Ok(request_id)
        })
    }

    /// Reads a cached cover PNG (or its small thumbnail) on the job thread.
    pub fn request_cover(&self, key: String, small: bool) -> Result<u64, MobileError> {
        self.guarded("Library::request_cover", || {
            let request_id = self.next_request();
            self.covers.lock_unpoisoned().insert(request_id);
            if let Err(e) = self.jobs.send(LibraryJob::Cover { request_id, key, small }) {
                self.covers.lock_unpoisoned().remove(&request_id);
                return Err(e);
            }
            Ok(request_id)
        })
    }

    /// Drops a cover request whose view scrolled away: no reply is posted if
    /// it hasn't been read yet.
    pub fn cancel_cover(&self, request_id: u64) -> Result<(), MobileError> {
        self.guarded("Library::cancel_cover", || {
            self.covers.lock_unpoisoned().remove(&request_id);
            Ok(())
        })
    }

    /// Filters, groups and orders the library in memory for a query. A newer
    /// request from the same source supersedes an older one; Home and Library
    /// requests don't cancel each other.
    pub fn request_listing(&self, query: LibraryQuery, source: LibraryQuerySource) -> Result<u64, MobileError> {
        self.guarded("Library::request_listing", || {
            let (index, collections, groups) = {
                let state = self.state.lock_unpoisoned();
                match (state.index.clone(), state.collections.clone(), state.groups.clone()) {
                    (Some(index), Some(collections), Some(groups)) => (index, collections, groups),
                    _ => return Err(MobileError::NotReady),
                }
            };
            let request_id = self.next_request();
            let lane = source.lane();
            let generation = self.bridge.issue(lane);
            self.jobs.send(LibraryJob::Listing { request_id, lane, generation, query, index, collections, groups })?;
            Ok(request_id)
        })
    }

    /// Resolves every available book in a tab/folder/group/series scope,
    /// including nested subfolders and series, for group actions and selection.
    pub fn request_scope_books(&self, query: LibraryQuery) -> Result<u64, MobileError> {
        self.guarded("Library::request_scope_books", || {
            let (index, collections, groups) = {
                let state = self.state.lock_unpoisoned();
                match (state.index.clone(), state.collections.clone(), state.groups.clone()) {
                    (Some(index), Some(collections), Some(groups)) => (index, collections, groups),
                    _ => return Err(MobileError::NotReady),
                }
            };
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::ScopeBooks { request_id, query, index, collections, groups })?;
            Ok(request_id)
        })
    }

    /// Reads a book's metadata, links and synopsis on the job thread for the details screen.
    pub fn request_details(&self, id: String) -> Result<u64, MobileError> {
        self.guarded("Library::request_details", || {
            let (index, collections, groups) = {
                let state = self.state.lock_unpoisoned();
                match (state.index.clone(), state.collections.clone(), state.groups.clone()) {
                    (Some(index), Some(collections), Some(groups)) => (index, collections, groups),
                    _ => return Err(MobileError::NotReady),
                }
            };
            let (position, book) = index
                .books
                .iter()
                .enumerate()
                .find(|(_, book)| book.id == id)
                .ok_or_else(|| MobileError::UnknownBook { id: id.clone() })?;
            let mut authors: Vec<BookLink> = groups
                .authors
                .iter()
                .filter(|group| !group.key.is_empty() && group_contains(group, position))
                .map(|group| BookLink { key: group.key.clone(), name: group.name.clone() })
                .collect();
            let creator_order = |link: &BookLink| {
                book.metadata
                    .creators
                    .iter()
                    .position(|creator| creator.name == link.name)
                    .or_else(|| book.metadata.authors.find(&link.name))
                    .unwrap_or(usize::MAX)
            };
            authors.sort_by_key(creator_order);
            let series = groups
                .series
                .iter()
                .find(|group| !group.key.is_empty() && group_contains(group, position))
                .map(|group| BookLink { key: group.key.clone(), name: group.name.clone() });
            let genres = groups
                .genres
                .iter()
                .filter(|group| !group.key.is_empty() && group_contains(group, position))
                .map(|group| BookLink { key: group.key.clone(), name: group.name.clone() })
                .collect();
            let labels =
                if collections.roots.len() > 1 { root_labels(&self.links, &self.books_dir) } else { HashMap::new() };
            let folder = details_folder(&collections, &book.path, &labels);
            let file_name = book.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let added_day = if book.stamp.modified_secs == 0 {
                String::new()
            } else {
                verso_core::clock::LocalDateTime::at(book.stamp.modified_secs)
                    .map(|time| format!("{:04}-{:02}-{:02}", time.year, time.month, time.day))
                    .unwrap_or_default()
            };
            let extras = DetailsExtras {
                path: book.path.clone(),
                wants_synopsis: book.metadata.synopsis == Some(true),
                authors,
                series,
                genres,
                folder,
                file_name,
                file_size: book.stamp.size,
                language: book.metadata.language.trim().to_owned(),
                added_day,
            };
            let book = BookItem::from(book);
            let request_id = self.next_request();
            let generation = self.bridge.issue(crate::bridge::Lane::Details);
            self.jobs.send(LibraryJob::Details { request_id, generation, book, extras: Box::new(extras) })?;
            Ok(request_id)
        })
    }

    /// The next book to offer after `finished_id` was finished, answered by
    /// the job thread with the books' current reading states. A newer request
    /// supersedes an older one.
    pub fn request_next_book(&self, finished_id: String) -> Result<u64, MobileError> {
        self.guarded("Library::request_next_book", || {
            let (index, collections) = {
                let state = self.state.lock_unpoisoned();
                match (state.index.clone(), state.collections.clone()) {
                    (Some(index), Some(collections)) => (index, collections),
                    _ => return Err(MobileError::NotReady),
                }
            };
            if !index.books.iter().any(|book| book.id == finished_id) {
                return Err(MobileError::UnknownBook { id: finished_id });
            }
            let request_id = self.next_request();
            let lane = Lane::NextBook;
            let generation = self.bridge.issue(lane);
            self.jobs.send(LibraryJob::NextBook { request_id, lane, generation, finished_id, index, collections })?;
            Ok(request_id)
        })
    }

    /// Deletes books by id through the library worker.
    pub fn delete(&self, ids: Vec<String>) -> Result<u64, MobileError> {
        self.guarded("Library::delete", || {
            let index = self.current_index().ok_or(MobileError::NotReady)?;
            let mut items = Vec::with_capacity(ids.len());
            for id in &ids {
                let book = index
                    .books
                    .iter()
                    .find(|book| &book.id == id)
                    .ok_or_else(|| MobileError::UnknownBook { id: id.clone() })?;
                if !book.path.starts_with(&self.books_dir) {
                    return Err(MobileError::InvalidInput { message: "cannot delete a linked book".into() });
                }
                items.push(DeleteItem::book(book));
            }
            let seq = self.next_request();
            self.worker.delete_files(DeleteRequest { seq, operation: DeleteOperation::Selection(items) });
            Ok(seq)
        })
    }

    /// Deletes a folder through the library worker.
    pub fn delete_folder(&self, path: String) -> Result<u64, MobileError> {
        self.guarded("Library::delete_folder", || {
            let path = verso_core::library::collections::normalize(std::path::Path::new(&path));
            if path == self.books_dir || !path.starts_with(&self.books_dir) {
                return Err(MobileError::InvalidInput { message: "cannot delete an external folder".into() });
            }
            let seq = self.next_request();
            self.worker.delete_files(DeleteRequest { seq, operation: DeleteOperation::Folder(path) });
            Ok(seq)
        })
    }

    /// Marks books finished (or unfinished) through the shared book action rules.
    pub fn mark_finished(&self, ids: Vec<String>, finished: bool) -> Result<u64, MobileError> {
        self.guarded("Library::mark_finished", || {
            let since = self.store.book_saves();
            self.validate_book_ids(&ids)?;
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::Finished { request_id, ids, finished, since })?;
            Ok(request_id)
        })
    }

    /// Applies one shared status/Home action to `ids` on the same rules every
    /// menu calls. Status rules skip finished books for did-not-finish, hiding
    /// or giving up clears a pin, and finishing keeps it.
    pub fn apply_book_action(&self, action: BookAction, ids: Vec<String>) -> Result<u64, MobileError> {
        self.guarded("Library::apply_book_action", || {
            let since = self.store.book_saves();
            self.validate_book_ids(&ids)?;
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::Action { request_id, action, ids, since })?;
            Ok(request_id)
        })
    }

    /// Undoes `action_request_id`'s shared book action if it is still the
    /// latest, restoring its status, hidden and pin fields (including pin
    /// order) without overwriting a newer place. An older request does nothing.
    pub fn undo_book_action(&self, action_request_id: u64) -> Result<u64, MobileError> {
        self.guarded("Library::undo_book_action", || {
            let since = self.store.book_saves();
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::Undo { request_id, action_request_id, since })?;
            Ok(request_id)
        })
    }

    /// Takes back a finish made in the reader, with its date, once the book is
    /// closed (`Closed` came, so the finish is on disk); `Undo` follows. Nothing
    /// changes when the book's status changed since. For the open book, use
    /// `ReaderSession::undo_finish`.
    pub fn undo_finish(&self, undo: FinishUndo) -> Result<u64, MobileError> {
        self.guarded("Library::undo_finish", || {
            let since = self.store.book_saves();
            self.validate_book_ids(std::slice::from_ref(&undo.book_id))?;
            let request_id = self.next_request();
            self.jobs.send(LibraryJob::UndoFinish { request_id, undo, since })?;
            Ok(request_id)
        })
    }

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

struct ActionRun {
    changed: Vec<String>,
    undo: Vec<UndoEntry>,
    error: Option<BookActionError>,
}

fn book_index(index: &LibraryIndex) -> HashMap<&str, &Book> {
    index.books.iter().map(|book| (book.id.as_str(), book)).collect()
}

fn ready_pin_count(store: &Store, index: &LibraryIndex) -> usize {
    if let Some(summary) = store.home_summary().filter(|summary| summary.complete) {
        let available: HashSet<&str> =
            index.books.iter().filter(|book| book.available).map(|book| book.id.as_str()).collect();
        return summary
            .books
            .iter()
            .filter(|entry| entry.is_pinned() && available.contains(entry.book.id.as_str()))
            .count();
    }
    index.books.iter().filter(|book| book.available).filter(|book| store.book(&book.id).pinned()).count()
}

fn max_pinned_at(store: &Store, states: &[BookState]) -> u64 {
    let from_summary = store
        .home_summary()
        .and_then(|summary| summary.books.iter().map(|entry| entry.status.pinned_at).max())
        .unwrap_or(0);
    let from_states = states.iter().map(|state| state.pinned_at).max().unwrap_or(0);
    from_summary.max(from_states)
}

fn apply_requests(
    store: &Store,
    books: &HashMap<&str, &Book>,
    requests: &[BookEditRequest<'_>],
    since: u64,
) -> ActionRun {
    let (outcomes, error) = store.edit_books_since(requests, since, &|id| books.get(id).map(|book| Title::of(book)));
    let changed = outcomes.iter().map(|outcome| outcome.id.clone()).collect();
    let undo = outcomes
        .into_iter()
        .map(|outcome| UndoEntry { id: outcome.id, before: outcome.before, after: outcome.state.status_fields() })
        .collect();
    ActionRun { changed, undo, error: error.map(|error| BookActionError::Failed { message: format!("{error:#}") }) }
}

fn run_book_action(store: &Store, index: &LibraryIndex, action: BookAction, ids: &[String], since: u64) -> ActionRun {
    let books_by_id = book_index(index);
    let mut seen = HashSet::new();
    let mut targets: Vec<&Book> = Vec::with_capacity(ids.len());
    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        let Some(book) = books_by_id.get(id.as_str()) else {
            return ActionRun {
                changed: Vec::new(),
                undo: Vec::new(),
                error: Some(BookActionError::Failed { message: format!("unknown book {id}") }),
            };
        };
        targets.push(*book);
    }
    let now = verso_core::clock::unix_now();
    let requests: Vec<BookEditRequest<'_>> = match action {
        BookAction::MarkFinished | BookAction::MarkUnfinished => {
            let finished = action == BookAction::MarkFinished;
            targets
                .iter()
                .map(|book| BookEditRequest {
                    id: book.id.as_str(),
                    edit: BookEdit::Finished { finished, at: now },
                    book: Some(*book),
                })
                .collect()
        }
        BookAction::MarkDidNotFinish => targets
            .iter()
            .map(|book| BookEditRequest {
                id: book.id.as_str(),
                edit: BookEdit::DidNotFinish { did_not_finish: true, at: now },
                book: Some(*book),
            })
            .collect(),
        BookAction::Pin => {
            let states: Vec<BookState> = targets.iter().map(|book| store.book(&book.id)).collect();
            let already = ready_pin_count(store, index);
            let adding = targets
                .iter()
                .zip(&states)
                .filter(|(book, state)| book.available && !state.did_not_finish && !state.pinned())
                .count();
            if already + adding > HOME_PIN_LIMIT {
                return ActionRun { changed: Vec::new(), undo: Vec::new(), error: Some(BookActionError::PinLimit) };
            }
            let mut at = now.max(max_pinned_at(store, &states).saturating_add(1));
            let mut requests = Vec::new();
            for (book, state) in targets.iter().zip(&states) {
                if state.did_not_finish || state.pinned() {
                    continue;
                }
                requests.push(BookEditRequest {
                    id: book.id.as_str(),
                    edit: BookEdit::Pinned { pinned: true, at },
                    book: Some(*book),
                });
                at = at.saturating_add(1);
            }
            requests
        }
        BookAction::Unpin => targets
            .iter()
            .map(|book| BookEditRequest {
                id: book.id.as_str(),
                edit: BookEdit::Pinned { pinned: false, at: now },
                book: Some(*book),
            })
            .collect(),
        BookAction::HideFromHome => targets
            .iter()
            .map(|book| BookEditRequest { id: book.id.as_str(), edit: BookEdit::Hidden(true), book: Some(*book) })
            .collect(),
        BookAction::ShowOnHome => targets
            .iter()
            .map(|book| BookEditRequest { id: book.id.as_str(), edit: BookEdit::Hidden(false), book: Some(*book) })
            .collect(),
    };
    if requests.is_empty() {
        return ActionRun { changed: Vec::new(), undo: Vec::new(), error: None };
    }
    apply_requests(store, &books_by_id, &requests, since)
}

fn run_undo(
    store: &Store,
    index: &LibraryIndex,
    entries: Vec<UndoEntry>,
    since: u64,
) -> (Vec<String>, Option<BookActionError>) {
    let books_by_id = book_index(index);
    let requests: Vec<BookEditRequest<'_>> = entries
        .into_iter()
        .filter_map(|entry| {
            let book = books_by_id.get(entry.id.as_str()).copied()?;
            Some(BookEditRequest {
                id: book.id.as_str(),
                edit: BookEdit::Restore { before: entry.before, after: entry.after },
                book: Some(book),
            })
        })
        .collect();
    if requests.is_empty() {
        return (Vec::new(), None);
    }
    let (outcomes, error) =
        store.edit_books_since(&requests, since, &|id| books_by_id.get(id).map(|book| Title::of(book)));
    let changed = outcomes.into_iter().map(|outcome| outcome.id).collect();
    let error = error.map(|error| BookActionError::Failed { message: format!("{error:#}") });
    (changed, error)
}

fn run_finish_undo(
    store: &Store,
    index: &LibraryIndex,
    undo: &FinishUndo,
    since: u64,
) -> (Vec<String>, Option<BookActionError>) {
    let finish = CoreFinishUndo { finished_at: undo.finished_at, reread_since: undo.reread_since };
    let book = index.books.iter().find(|book| book.id == undo.book_id);
    let edit = BookEdit::TakeBackFinish { finish, at: verso_core::clock::unix_now() };
    let request = BookEditRequest { id: &undo.book_id, edit, book };
    let (outcomes, error) = store.edit_books_since(&[request], since, &|_| book.map(Title::of));
    let error = error.map(|error| BookActionError::Failed { message: format!("{error:#}") });
    (outcomes.into_iter().map(|outcome| outcome.id).collect(), error)
}

fn run_collection_op(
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

fn available_books(index: &LibraryIndex) -> HashMap<&str, &Book> {
    let mut books = HashMap::new();
    for book in index.books.iter().filter(|book| book.available) {
        books.entry(book.id.as_str()).or_insert(book);
    }
    books
}

fn collection_summary(collection: &StoredCollection, books: &HashMap<&str, &Book>) -> CollectionSummary {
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

fn collections_holding(collections: &[StoredCollection], ids: &[String]) -> Vec<String> {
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

fn collection_change(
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

fn post_home_update(
    store: &Store,
    worker: &Worker,
    bridge: &Bridge<LibraryEvent>,
    ready: &Mutex<Option<HomeSnapshot>>,
) {
    load_home(store, worker, bridge, ready);
    // Also rebuild from the whole library so books that left the bounded
    // quick summary are replaced; the quick update above keeps Home immediate.
    worker.refresh_home();
}

#[allow(clippy::too_many_arguments)]
fn build_listing(
    index: &LibraryIndex,
    collections: &Collections,
    groups: &Groups,
    user_collections: &[StoredCollection],
    search: &mut SearchCache,
    ranks: &Ranks,
    states: &dyn Fn(usize) -> (ReadingStatus, u32, bool, bool),
    root_labels: Option<&HashMap<PathBuf, String>>,
    query: &LibraryQuery,
) -> LibraryListing {
    let status_of = |i: usize| states(i).0;
    let label_of = |path: &Path| root_labels.and_then(|labels| labels.get(path).cloned());
    let context = query::Context {
        index,
        collections,
        groups,
        user_collections,
        ranks,
        status_of: &status_of,
        root_label: root_labels.map(|_| &label_of as &dyn Fn(&Path) -> Option<String>),
    };
    let request = ListingRequest {
        tab: query.browse.into(),
        folder: query.folder.as_deref().map(std::path::Path::new),
        group: query.group.as_deref(),
        series: query.series.as_deref(),
        query: &query.query,
        sort: query.sort.into(),
        group_sort: query.group_sort.into(),
    };
    let result = query::listing(&context, &request, search);
    let folder = if query.browse == LibraryBrowse::Folders {
        match query.folder.as_deref() {
            Some(raw) => {
                let normalized = collections::normalize(std::path::Path::new(raw));
                collections.folders.contains_key(&normalized).then(|| normalized.to_string_lossy().into_owned())
            }
            None if collections.roots.len() == 1 => {
                collections.roots.iter().next().map(|root| root.to_string_lossy().into_owned())
            }
            None => None,
        }
    } else {
        None
    };
    LibraryListing {
        books: result
            .books
            .into_iter()
            .filter_map(|i| {
                let book = index.books.get(i)?;
                let (status, progress, pinned, hidden) = states(i);
                Some(BookItem { status: status.into(), progress, pinned, hidden, ..BookItem::from(book) })
            })
            .collect(),
        groups: result
            .groups
            .into_iter()
            .map(|group| LibraryGroup {
                linked: query.browse == LibraryBrowse::Folders
                    && verso_core::library::source::linked_folder(std::path::Path::new(&group.key)).is_some(),
                key: group.key,
                name: group.name,
                book_count: u32::try_from(group.book_count).unwrap_or(u32::MAX),
                covers: group
                    .covers
                    .into_iter()
                    .map(|cover| LibraryGroupCover { cover_key: cover.cover_key, title: cover.title })
                    .collect(),
            })
            .collect(),
        series_order: result.series_order,
        folder,
    }
}

fn build_scope_books(
    index: &LibraryIndex,
    collections: &Collections,
    groups: &Groups,
    user_collections: &[StoredCollection],
    ranks: &Ranks,
    states: &dyn Fn(usize) -> (ReadingStatus, u32, bool, bool),
    query: &LibraryQuery,
) -> Vec<BookItem> {
    let status_of = |i: usize| states(i).0;
    let context =
        query::Context { index, collections, groups, user_collections, ranks, status_of: &status_of, root_label: None };
    let request = ListingRequest {
        tab: query.browse.into(),
        folder: query.folder.as_deref().map(std::path::Path::new),
        group: query.group.as_deref(),
        series: query.series.as_deref(),
        query: "",
        sort: query.sort.into(),
        group_sort: query.group_sort.into(),
    };
    query::scope_books(&context, &request)
        .into_iter()
        .filter_map(|i| {
            let book = index.books.get(i)?;
            let (status, progress, pinned, hidden) = states(i);
            Some(BookItem { status: status.into(), progress, pinned, hidden, ..BookItem::from(book) })
        })
        .collect()
}

fn apply_delete(worker: &Worker, result: DeleteResult) -> Option<LibraryEvent> {
    match result {
        DeleteResult::Selection { seq, item_count: _, result } => {
            if !result.changes.is_empty() {
                worker.change_paths(result.changes.clone());
            }
            let mut errors = result.errors;
            errors.extend(result.sidecar_errors);
            Some(LibraryEvent::Deleted {
                request_id: seq,
                deleted: result.deleted as u64,
                removed_books: result.removed_books,
                errors,
            })
        }
        DeleteResult::Folder { seq, path, parent_empty, deletion } => {
            let mut changes = Vec::new();
            let mut errors = Vec::new();
            let deleted = match deletion.error {
                None => {
                    changes.push(PathChange::Remove(path.clone()));
                    if parent_empty && let Some(parent) = path.parent() {
                        changes.push(PathChange::AddEmpty(parent.to_owned()));
                    }
                    1
                }
                Some(error) => {
                    errors.push(format!("{error:#}"));
                    for (_, book_path) in &deletion.books {
                        changes.push(PathChange::Remove(book_path.clone()));
                    }
                    0
                }
            };
            if !changes.is_empty() {
                worker.change_paths(changes);
            }
            Some(LibraryEvent::Deleted {
                request_id: seq,
                deleted,
                removed_books: deletion.books.into_iter().map(|(id, _)| id).collect(),
                errors,
            })
        }
        DeleteResult::Contents { seq, result } => Some(match result {
            Ok(contents) => LibraryEvent::Contents {
                request_id: seq,
                books: contents.books as u64,
                folders: contents.folders as u64,
                other_files: contents.other_files as u64,
                error: None,
            },
            Err(error) => LibraryEvent::Contents {
                request_id: seq,
                books: 0,
                folders: 0,
                other_files: 0,
                error: Some(format!("{error:#}")),
            },
        }),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::error::SizeLimit;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    pub(crate) struct TestWaker {
        pub(crate) woken: AtomicUsize,
    }

    impl TestWaker {
        pub(crate) fn new() -> Arc<Self> {
            Arc::new(Self { woken: AtomicUsize::new(0) })
        }
    }

    impl Waker for TestWaker {
        fn wake(&self) {
            self.woken.fetch_add(1, Ordering::SeqCst);
        }
    }

    pub(crate) fn wait_event(library: &Library, mut found: impl FnMut(&LibraryEvent) -> bool) -> Vec<LibraryEvent> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut all = Vec::new();
        loop {
            all.extend(library.drain().expect("drain"));
            if all.iter().any(&mut found) {
                return all;
            }
            assert!(Instant::now() < deadline, "timed out waiting for an event; got {all:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub(crate) fn test_app(waker: Arc<TestWaker>) -> (tempfile::TempDir, Arc<crate::app::App>) {
        let dir = tempfile::tempdir().unwrap();
        let config = crate::app::AppConfig {
            files_dir: dir.path().join("files").display().to_string(),
            cache_dir: dir.path().join("cache").display().to_string(),
        };
        let app = crate::app::App::new(config, waker).unwrap();
        (dir, app)
    }

    fn fixture_book() -> File {
        fixture("reader.epub")
    }

    pub(crate) fn fixture(name: &str) -> File {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures").join(name);
        File::open(path).unwrap()
    }

    pub(crate) fn import_file(
        library: &Library,
        file: File,
        name: &str,
        mime: Option<&str>,
    ) -> (u64, Vec<LibraryEvent>) {
        use std::os::fd::IntoRawFd;
        let request = library.import(file.into_raw_fd(), name.to_owned(), mime.map(str::to_owned)).unwrap();
        let events = wait_event(library, |event| match event {
            LibraryEvent::Imported { request_id, .. } | LibraryEvent::ImportFailed { request_id, .. } => {
                *request_id == request
            }
            _ => false,
        });
        (request, events)
    }

    #[test]
    fn continue_reading_follows_the_last_opened_book() {
        use verso_core::document::Position;
        use verso_core::store::BookState;

        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let id_of = |events: &[LibraryEvent]| {
            events
                .iter()
                .find_map(|event| match event {
                    LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                    _ => None,
                })
                .expect("imported book")
        };
        let (_a, events) = import_file(&library, fixture("reader.epub"), "a.epub", None);
        let id_a = id_of(&events);
        let (_b, events) = import_file(&library, fixture("library2.epub"), "b.epub", None);
        let id_b = id_of(&events);
        wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id_b)),
        );

        let state = |last_opened, progress| BookState {
            position: Position("page".into()),
            last_opened,
            progress,
            ..Default::default()
        };
        app.store.save_book(&id_a, &state(10, 2500)).unwrap();
        app.store.save_book(&id_b, &state(20, 5000)).unwrap();
        library.worker.refresh_home();
        let home = |events: &[LibraryEvent]| {
            events.iter().rev().find_map(|event| match event {
                LibraryEvent::Home { home } => Some(home.clone()),
                _ => None,
            })
        };
        let events = wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Home { home }
                    if home.current.as_ref().is_some_and(|book| book.book.id == id_b && book.progress == 5000)
            )
        });
        assert_eq!(home(&events).unwrap().current.unwrap().progress, 5000);

        app.store.save_book(&id_a, &state(30, 7500)).unwrap();
        library.worker.refresh_home();
        let events = wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Home { home }
                    if home.current.as_ref().is_some_and(|book| book.book.id == id_a)
            )
        });
        assert_eq!(home(&events).unwrap().current.unwrap().progress, 7500);
    }

    fn import_fixture(library: &Library, fixture_name: &str, name: &str) -> String {
        let (_request, events) = import_file(library, fixture(fixture_name), name, None);
        events
            .iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                _ => None,
            })
            .expect("imported book")
    }

    fn test_state(position: &str, last_opened: u64, progress: u32) -> BookState {
        BookState {
            position: verso_core::document::Position(position.into()),
            last_opened,
            progress,
            ..Default::default()
        }
    }

    fn latest_home(events: &[LibraryEvent]) -> Option<HomeSnapshot> {
        events.iter().rev().find_map(|event| match event {
            LibraryEvent::Home { home } => Some(home.clone()),
            _ => None,
        })
    }

    /// Home once it matches, starting from `seen`: an action's own events may
    /// already hold it, and earlier, partial Homes can come first.
    fn settled_home(
        library: &Library,
        mut seen: Vec<LibraryEvent>,
        matches: impl Fn(&HomeSnapshot) -> bool,
    ) -> HomeSnapshot {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            seen.extend(library.drain().expect("drain"));
            let home = latest_home(&seen);
            if let Some(home) = home.as_ref().filter(|home| matches(home)) {
                return home.clone();
            }
            assert!(Instant::now() < deadline, "Home didn't settle; last {home:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn other_ids(home: &HomeSnapshot) -> Vec<String> {
        home.others.iter().map(|book| book.book.id.clone()).collect()
    }

    fn current_is(home: &HomeSnapshot, id: &str) -> bool {
        home.current.as_ref().is_some_and(|book| book.book.id == id)
    }

    fn apply_action(
        library: &Library,
        action: BookAction,
        ids: &[String],
    ) -> (u64, Vec<LibraryEvent>, Option<BookActionError>) {
        let request = library.apply_book_action(action, ids.to_vec()).unwrap();
        let events = wait_event(
            library,
            |event| matches!(event, LibraryEvent::BookAction { request_id, .. } if *request_id == request),
        );
        let error = events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::BookAction { request_id, error, .. } if *request_id == request => Some(error.clone()),
                _ => None,
            })
            .flatten();
        (request, events, error)
    }

    fn wait_collection_edits(library: &Library, requests: &[u64]) -> Vec<LibraryEvent> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut all = Vec::new();
        loop {
            all.extend(library.drain().unwrap());
            if requests.iter().all(|request| {
                all.iter().any(
                    |event| matches!(event, LibraryEvent::CollectionEdited { request_id, .. } if request_id == request),
                )
            }) {
                return all;
            }
            assert!(Instant::now() < deadline, "timed out waiting for collection edits; got {all:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn collection_edit(library: &Library, request: u64) -> (Option<CollectionChange>, Option<CollectionError>) {
        let events = wait_collection_edits(library, &[request]);
        events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::CollectionEdited { request_id, change, error } if *request_id == request => {
                    Some((change.clone(), error.clone()))
                }
                _ => None,
            })
            .unwrap()
    }

    fn collection_edit_ok(library: &Library, request: u64) -> CollectionChange {
        let (change, error) = collection_edit(library, request);
        assert!(error.is_none(), "unexpected collection error: {error:?}");
        change.expect("collection change")
    }

    fn collection_undo(library: &Library, request: u64) -> (Option<CollectionChange>, Option<CollectionError>) {
        let events = wait_event(
            library,
            |event| matches!(event, LibraryEvent::CollectionUndo { request_id, .. } if *request_id == request),
        );
        events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::CollectionUndo { request_id, change, error } if *request_id == request => {
                    Some((change.clone(), error.clone()))
                }
                _ => None,
            })
            .unwrap()
    }

    fn listed_collections(library: &Library) -> (Vec<CollectionSummary>, Option<CollectionError>) {
        let request = library.request_collections().unwrap();
        let events = wait_event(
            library,
            |event| matches!(event, LibraryEvent::Collections { request_id, .. } if *request_id == request),
        );
        events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Collections { request_id, collections, error } if *request_id == request => {
                    Some((collections.clone(), error.clone()))
                }
                _ => None,
            })
            .unwrap()
    }

    fn holding_collections(library: &Library, ids: Vec<String>) -> (Vec<String>, Option<CollectionError>) {
        let request = library.request_collections_holding(ids).unwrap();
        let events = wait_event(
            library,
            |event| matches!(event, LibraryEvent::CollectionsHolding { request_id, .. } if *request_id == request),
        );
        events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::CollectionsHolding { request_id, ids, error } if *request_id == request => {
                    Some((ids.clone(), error.clone()))
                }
                _ => None,
            })
            .unwrap()
    }

    fn undo_action(library: &Library, action_request_id: u64) -> (Vec<LibraryEvent>, Option<BookActionError>) {
        let request = library.undo_book_action(action_request_id).unwrap();
        let events = wait_event(
            library,
            |event| matches!(event, LibraryEvent::Undo { request_id, .. } if *request_id == request),
        );
        let error = events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Undo { request_id, error, .. } if *request_id == request => Some(error.clone()),
                _ => None,
            })
            .flatten();
        (events, error)
    }

    #[test]
    fn home_orders_current_pins_and_recent_without_repeats() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        let c = import_fixture(&library, "library3.epub", "c.epub");
        let d = import_fixture(&library, "lookup.epub", "d.epub");
        let e = import_fixture(&library, "search.epub", "e.epub");

        let mut state_b = test_state("b", 55, 100);
        state_b.pinned_at = 10;
        let mut state_c = test_state("c", 45, 200);
        state_c.pinned_at = 30;
        state_c.finished = true;
        app.store.save_book(&a, &test_state("a", 100, 1234)).unwrap();
        app.store.save_book(&b, &state_b).unwrap();
        app.store.save_book(&c, &state_c).unwrap();
        app.store.save_book(&d, &test_state("d", 65, 300)).unwrap();
        app.store.save_book(&e, &test_state("e", 80, 4321)).unwrap();
        library.worker.refresh_home();
        // Pins lead (newest pin first), then recents; the row stops at three
        // and never repeats the current book.
        let home = settled_home(&library, Vec::new(), |home| {
            current_is(home, &a) && other_ids(home) == [c.clone(), b.clone(), e.clone()]
        });
        assert_eq!(home.current.as_ref().unwrap().progress, 1234);
        assert!(!home.current.as_ref().unwrap().pinned);
        assert!(home.current.as_ref().unwrap().started);
        let c_entry = home.others.iter().find(|book| book.book.id == c).unwrap();
        assert!(c_entry.pinned && c_entry.finished && c_entry.started);
        let b_entry = home.others.iter().find(|book| book.book.id == b).unwrap();
        assert!(b_entry.pinned && !b_entry.finished);
        let e_entry = home.others.iter().find(|book| book.book.id == e).unwrap();
        assert!(!e_entry.pinned && !e_entry.finished && e_entry.progress == 4321);

        // Without the older pin, recents follow by last opened.
        let mut state_b = app.store.book(&b);
        state_b.pinned_at = 0;
        app.store.save_book(&b, &state_b).unwrap();
        library.worker.refresh_home();
        settled_home(&library, Vec::new(), |home| other_ids(home) == [c.clone(), e.clone(), d.clone()]);

        // A pinned current book shows in the hero only, not repeated in others.
        let mut pinned_current = app.store.book(&a);
        pinned_current.pinned_at = 40;
        app.store.save_book(&a, &pinned_current).unwrap();
        library.worker.refresh_home();
        settled_home(&library, Vec::new(), |home| {
            home.current.as_ref().is_some_and(|book| book.book.id == a && book.pinned)
                && other_ids(home) == [c.clone(), e.clone(), d.clone()]
        });
    }

    #[test]
    fn home_offers_an_unopened_book_to_start_when_nothing_is_in_progress() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        library.worker.refresh_home();
        let events =
            wait_event(&library, |event| matches!(event, LibraryEvent::Home { home } if home.current.is_some()));
        let home = latest_home(&events).expect("home update");
        let current = home.current.expect("start reading book");
        assert_eq!(current.book.id, a);
        assert!(!current.started);
        assert_eq!((current.progress, current.last_opened), (0, 0));
        assert!(!current.pinned && !current.finished);
        assert!(home.others.is_empty());
    }

    #[test]
    fn finishing_several_books_refills_the_home_row() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let fixtures = [
            ("reader.epub", "one.epub"),
            ("library2.epub", "two.epub"),
            ("library3.epub", "three.epub"),
            ("lookup.epub", "four.epub"),
            ("search.epub", "five.epub"),
            ("footnotes.epub", "six.epub"),
            ("page-list.epub", "seven.epub"),
            ("selection.epub", "eight.epub"),
        ];
        let mut ids = Vec::new();
        for (fixture_name, name) in fixtures {
            ids.push(import_fixture(&library, fixture_name, name));
        }
        for (i, id) in ids.iter().enumerate() {
            app.store.save_book(id, &test_state(&format!("p{i}"), (i as u64 + 1) * 10, 100 * (i as u32 + 1))).unwrap();
        }
        library.worker.refresh_home();
        settled_home(&library, Vec::new(), |home| {
            current_is(home, &ids[7]) && other_ids(home) == [ids[6].clone(), ids[5].clone(), ids[4].clone()]
        });

        // Finishing the resume book and the next two leaves a row that must be
        // refilled from older books outside the bounded quick summary.
        let mut seen = Vec::new();
        for id in [&ids[7], &ids[6], &ids[5]] {
            seen.extend(apply_action(&library, BookAction::MarkFinished, std::slice::from_ref(id)).1);
        }
        settled_home(&library, seen, |home| {
            current_is(home, &ids[4]) && other_ids(home) == [ids[3].clone(), ids[2].clone(), ids[1].clone()]
        });
    }

    #[test]
    fn hiding_the_offered_book_offers_the_next_unopened_book() {
        let (_dir, app) = test_app(TestWaker::new());
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Snapshot { snapshot }
                    if snapshot.books.iter().any(|book| book.id == a)
                        && snapshot.books.iter().any(|book| book.id == b)
            )
        });
        library.worker.refresh_home();
        let events =
            wait_event(&library, |event| matches!(event, LibraryEvent::Home { home } if home.current.is_some()));
        let offered = latest_home(&events).unwrap().current.unwrap().book.id;
        let other = if offered == a { b.clone() } else { a.clone() };
        let (_, seen, _) = apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&offered));
        settled_home(&library, seen, |home| current_is(home, &other));
        let (_, seen, _) = apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&other));
        settled_home(&library, seen, |home| home.current.is_none());
    }

    #[test]
    fn a_finished_pinned_book_does_not_remove_the_start_offer() {
        let (_dir, app) = test_app(TestWaker::new());
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Snapshot { snapshot }
                    if snapshot.books.iter().any(|book| book.id == a)
                        && snapshot.books.iter().any(|book| book.id == b)
            )
        });
        apply_action(&library, BookAction::Pin, std::slice::from_ref(&b));
        apply_action(&library, BookAction::MarkFinished, std::slice::from_ref(&b));
        let finished = app.store.book(&b);
        assert!(finished.finished && finished.pinned());
        library.worker.refresh_home();
        settled_home(&library, Vec::new(), |home| {
            home.current.as_ref().is_some_and(|book| book.book.id == a && !book.started)
                && matches!(home.others.as_slice(), [entry] if entry.book.id == b && entry.pinned && entry.finished)
        });
    }

    #[test]
    fn a_pinned_unopened_start_book_shows_only_as_current() {
        let (_dir, app) = test_app(TestWaker::new());
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        library.worker.refresh_home();
        wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Home { home }
                    if home.current.as_ref().is_some_and(|book| book.book.id == a)
            )
        });
        let (_, seen, _) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
        settled_home(&library, seen, |home| {
            home.current.as_ref().is_some_and(|book| book.book.id == a && book.pinned) && home.others.is_empty()
        });
    }

    #[test]
    fn shared_actions_follow_status_pin_rules_and_undo_keeps_new_positions() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        let c = import_fixture(&library, "library3.epub", "c.epub");
        let d = import_fixture(&library, "lookup.epub", "d.epub");
        app.store.save_book(&a, &test_state("a", 10, 100)).unwrap();
        app.store.save_book(&b, &test_state("b", 20, 200)).unwrap();
        app.store.save_book(&c, &test_state("c", 30, 300)).unwrap();
        app.store.save_book(&d, &test_state("d", 40, 400)).unwrap();
        library.worker.refresh_home();
        wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

        apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
        apply_action(&library, BookAction::Pin, std::slice::from_ref(&b));
        let (_, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&c));
        assert_eq!(error, None);
        let before_a = app.store.book(&a);
        assert!(before_a.pinned());
        let (_, events, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&d));
        assert_eq!(error, Some(BookActionError::PinLimit));
        assert!(!app.store.book(&d).pinned());
        settled_home(&library, events, |home| other_ids(home) == [c.clone(), b.clone(), a.clone()]);

        // Hiding clears the pin; Undo restores hidden and the exact pin order.
        let (hide_request, events, _) = apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&a));
        let hidden = app.store.book(&a);
        assert!(hidden.hidden_from_continue && hidden.pinned_at == 0);
        settled_home(&library, events, |home| other_ids(home) == [c.clone(), b.clone()]);
        let (events, error) = undo_action(&library, hide_request);
        assert_eq!(error, None);
        assert!(events.iter().any(|event| matches!(
            event,
            LibraryEvent::Undo { changed, .. } if changed.as_slice() == std::slice::from_ref(&a)
        )));
        let restored = app.store.book(&a);
        assert_eq!(restored.status_fields(), before_a.status_fields());
        settled_home(&library, events, |home| other_ids(home) == [c.clone(), b.clone(), a.clone()]);

        // Finishing keeps a pin; giving up clears it and skips finished books
        // in a batch. Undo restores status and pins without touching a newer place.
        apply_action(&library, BookAction::MarkFinished, std::slice::from_ref(&c));
        let finished = app.store.book(&c);
        assert!(finished.finished && finished.pinned());
        let (dnf_request, events, error) =
            apply_action(&library, BookAction::MarkDidNotFinish, &[c.clone(), a.clone()]);
        assert_eq!(error, None);
        assert!(events.iter().any(|event| matches!(
            event,
            LibraryEvent::BookAction { changed, .. } if changed.as_slice() == std::slice::from_ref(&a)
        )));
        let given_up = app.store.book(&a);
        assert!(given_up.did_not_finish && given_up.pinned_at == 0);
        assert!(app.store.book(&c).finished && app.store.book(&c).pinned());

        let mut moved = given_up.clone();
        moved.position = verso_core::document::Position("moved on".into());
        moved.page = 9;
        moved.progress = 9999;
        moved.last_opened = 500;
        app.store.save_book(&a, &moved).unwrap();
        let (events, error) = undo_action(&library, dnf_request);
        assert_eq!(error, None);
        let after = app.store.book(&a);
        assert_eq!(after.status_fields(), before_a.status_fields());
        assert_eq!(
            (after.position.0.as_str(), after.page, after.progress, after.last_opened),
            ("moved on", 9, 9999, 500)
        );
        settled_home(&library, events, |home| {
            home.current.as_ref().is_some_and(|book| book.book.id == a && book.pinned)
                && other_ids(home) == [c.clone(), b.clone(), d.clone()]
        });
    }

    #[test]
    fn undo_restores_every_book_of_a_batch_and_their_pin_order() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        let c = import_fixture(&library, "library3.epub", "c.epub");
        app.store.save_book(&a, &test_state("a", 30, 100)).unwrap();
        app.store.save_book(&b, &test_state("b", 20, 200)).unwrap();
        app.store.save_book(&c, &test_state("c", 10, 300)).unwrap();
        library.worker.refresh_home();
        wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

        apply_action(&library, BookAction::Pin, std::slice::from_ref(&b));
        apply_action(&library, BookAction::Pin, std::slice::from_ref(&c));
        let before_b = app.store.book(&b).status_fields();
        let before_c = app.store.book(&c).status_fields();
        let (unpin_request, events, error) = apply_action(&library, BookAction::Unpin, &[b.clone(), c.clone()]);
        assert_eq!(error, None);
        let changed: Vec<String> = events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::BookAction { changed, .. } => Some(changed.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(changed, [b.clone(), c.clone()]);
        assert!(!app.store.book(&b).pinned());
        assert!(!app.store.book(&c).pinned());
        settled_home(&library, events, |home| {
            other_ids(home) == [b.clone(), c.clone()] && home.others.iter().all(|book| !book.pinned)
        });

        let (events, error) = undo_action(&library, unpin_request);
        assert_eq!(error, None);
        assert_eq!(app.store.book(&b).status_fields(), before_b);
        assert_eq!(app.store.book(&c).status_fields(), before_c);
        let changed: Vec<String> = events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Undo { changed, .. } => Some(changed.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(changed, [b.clone(), c.clone()]);
        settled_home(&library, events, |home| {
            other_ids(home) == [c.clone(), b.clone()] && home.others.iter().all(|book| book.pinned)
        });
    }

    #[test]
    fn undo_for_an_older_action_does_nothing() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        app.store.save_book(&a, &test_state("a", 20, 100)).unwrap();
        app.store.save_book(&b, &test_state("b", 10, 200)).unwrap();
        library.worker.refresh_home();
        wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

        let (pin_a, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
        assert_eq!(error, None);
        let (pin_b, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&b));
        assert_eq!(error, None);

        // A toast for the older pin cannot undo the newer one, and leaves the
        // newer toast's Undo usable.
        let (events, error) = undo_action(&library, pin_a);
        assert_eq!(error, None);
        let changed = events.iter().rev().find_map(|event| match event {
            LibraryEvent::Undo { changed, .. } => Some(changed.clone()),
            _ => None,
        });
        assert_eq!(changed, Some(Vec::new()));
        assert!(app.store.book(&a).pinned() && app.store.book(&b).pinned());

        let (events, error) = undo_action(&library, pin_b);
        assert_eq!(error, None);
        assert_eq!(app.store.book(&b).pinned_at, 0);
        assert!(app.store.book(&a).pinned());
        let changed = events.iter().rev().find_map(|event| match event {
            LibraryEvent::Undo { changed, .. } => Some(changed.clone()),
            _ => None,
        });
        assert_eq!(changed, Some(vec![b]));
    }

    #[test]
    fn undo_keeps_a_newer_finish_after_pinning() {
        let (_dir, app) = test_app(TestWaker::new());
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        app.store.save_book(&a, &test_state("a", 10, 100)).unwrap();
        library.worker.refresh_home();
        wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

        let (pin_request, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
        assert_eq!(error, None);
        let pinned = app.store.book(&a);
        assert!(pinned.pinned());
        // The reader finishes the book outside the menu action.
        let mut finished = pinned.clone();
        finished.finished = true;
        finished.status_at = 1234;
        finished.last_opened = 99;
        finished.progress = 10_000;
        app.store.save_book(&a, &finished).unwrap();
        let (_, error) = undo_action(&library, pin_request);
        assert_eq!(error, None);
        let after = app.store.book(&a);
        assert_eq!(after.pinned_at, 0, "the pin is undone");
        assert_eq!((after.finished, after.status_at), (true, 1234), "the newer finish and date stay");
        assert_eq!((after.last_opened, after.progress), (99, 10_000));

        // Finished, its date, re-reading and did-not-finish are one group:
        // a newer status change in the group is never partially undone.
        let (unfinish_request, _, error) = apply_action(&library, BookAction::MarkUnfinished, std::slice::from_ref(&a));
        assert_eq!(error, None);
        let mut rereading = app.store.book(&a);
        rereading.finished = true;
        rereading.rereading = true;
        rereading.status_at = 5555;
        app.store.save_book(&a, &rereading).unwrap();
        let (_, error) = undo_action(&library, unfinish_request);
        assert_eq!(error, None);
        let after = app.store.book(&a);
        assert_eq!((after.finished, after.rereading, after.status_at), (true, true, 5555));
    }

    #[test]
    fn home_and_action_state_survive_restart() {
        let waker = TestWaker::new();
        let dir = tempfile::tempdir().unwrap();
        let config = crate::app::AppConfig {
            files_dir: dir.path().join("files").display().to_string(),
            cache_dir: dir.path().join("cache").display().to_string(),
        };
        let (a, b, c, d) = {
            let app = crate::app::App::new(config.clone(), waker.clone()).unwrap();
            let library = app.library().unwrap();
            let a = import_fixture(&library, "reader.epub", "a.epub");
            let b = import_fixture(&library, "library2.epub", "b.epub");
            let c = import_fixture(&library, "library3.epub", "c.epub");
            let d = import_fixture(&library, "lookup.epub", "d.epub");
            app.store.save_book(&a, &test_state("a", 40, 1000)).unwrap();
            app.store.save_book(&b, &test_state("b", 30, 2000)).unwrap();
            app.store.save_book(&c, &test_state("c", 20, 3000)).unwrap();
            app.store.save_book(&d, &test_state("d", 10, 4000)).unwrap();
            library.worker.refresh_home();
            wait_event(&library, |event| matches!(event, LibraryEvent::Home { .. }));

            apply_action(&library, BookAction::Pin, std::slice::from_ref(&c));
            apply_action(&library, BookAction::Pin, std::slice::from_ref(&d));
            apply_action(&library, BookAction::MarkFinished, std::slice::from_ref(&d));
            apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&c));
            apply_action(&library, BookAction::MarkDidNotFinish, std::slice::from_ref(&a));
            (a, b, c, d)
        };

        let app = crate::app::App::new(config, waker).unwrap();
        let library = app.library().unwrap();
        let events =
            wait_event(&library, |event| matches!(event, LibraryEvent::Home { home } if home.current.is_some()));
        let home = latest_home(&events).expect("home after restart");
        let ids = |books: &[HomeBook]| books.iter().map(|book| book.book.id.clone()).collect::<Vec<_>>();
        assert_eq!(home.current.as_ref().map(|book| book.book.id.as_str()), Some(b.as_str()));
        assert_eq!(home.current.as_ref().unwrap().progress, 2000);
        assert_eq!(ids(&home.others), vec![d.clone()]);
        assert!(home.others[0].pinned && home.others[0].finished && home.others[0].started);
        assert!(app.store.book(&a).did_not_finish);
        assert!(app.store.book(&c).hidden_from_continue);
        assert!(!app.store.book(&c).pinned());
        assert!(app.store.book(&d).finished && app.store.book(&d).pinned());
    }

    #[test]
    fn a_blocked_import_does_not_stall_listings() {
        use std::os::fd::IntoRawFd;

        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));

        let (reader, writer) = std::os::unix::net::UnixStream::pair().unwrap();
        let stream = File::from(std::os::fd::OwnedFd::from(reader));
        let import = library.import(stream.into_raw_fd(), "blocked.epub".into(), None).unwrap();
        // Let the import thread block reading the open pipe before listing.
        std::thread::sleep(Duration::from_millis(50));
        let request = library
            .request_listing(
                LibraryQuery {
                    query: String::new(),
                    sort: LibrarySort::Title,
                    group_sort: LibraryGroupSort::Name,
                    browse: LibraryBrowse::AllBooks,
                    folder: None,
                    group: None,
                    series: None,
                },
                LibraryQuerySource::Library,
            )
            .unwrap();
        let events = wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Listing { request_id, .. } if *request_id == request),
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event, LibraryEvent::Listing { request_id, .. } if *request_id == request))
        );

        drop(writer);
        wait_event(&library, |event| match event {
            LibraryEvent::Imported { request_id, .. } | LibraryEvent::ImportFailed { request_id, .. } => {
                *request_id == import
            }
            _ => false,
        });
    }

    #[test]
    fn import_lands_in_the_books_folder_with_a_sanitized_name() {
        let waker = TestWaker::new();
        let (dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let (request, events) = import_file(&library, fixture_book(), "Dune: Messiah?.epub", None);
        assert!(
            events.iter().any(|event| matches!(
                event,
                LibraryEvent::Imported { request_id, book } if *request_id == request && book.title == "Verso reader test"
            )),
            "{events:?}"
        );
        let books = dir.path().join("files/books");
        let names: Vec<_> = std::fs::read_dir(&books)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"Dune_ Messiah_.epub".to_owned()), "{names:?}");
        assert!(!names.iter().any(|name| name.ends_with(".part")), "{names:?}");
    }

    #[test]
    fn import_without_extension_takes_the_mime_types() {
        let waker = TestWaker::new();
        let (dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let (request, events) = import_file(&library, fixture_book(), "Dune", Some("application/epub+zip"));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, LibraryEvent::Imported { request_id, .. } if *request_id == request)),
            "{events:?}"
        );
        assert!(dir.path().join("files/books/Dune.epub").is_file());
        assert_eq!(import::resolved_name("Vol. 2", Some("application/epub+zip")).unwrap(), "Vol. 2.epub");
    }

    #[test]
    fn an_identical_file_is_refused() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let (_first, events) = import_file(&library, fixture_book(), "one.epub", None);
        let existing_id = events
            .iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                _ => None,
            })
            .expect("imported book");
        let (second, events) = import_file(&library, fixture_book(), "two.epub", None);
        assert!(
            events.iter().any(|event| matches!(
                event,
                LibraryEvent::ImportFailed { request_id, error: ImportError::Duplicate { book_id } }
                    if *request_id == second && *book_id == existing_id
            )),
            "{events:?}"
        );
    }

    #[test]
    fn an_extensionless_duplicate_is_refused_using_the_mime_types_extension() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let (_first, events) = import_file(&library, fixture_book(), "one.epub", None);
        let existing_id = events
            .iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                _ => None,
            })
            .expect("imported book");
        let (second, events) = import_file(&library, fixture_book(), "Copy", Some("application/epub+zip"));
        assert!(
            events.iter().any(|event| matches!(
                event,
                LibraryEvent::ImportFailed { request_id, error: ImportError::Duplicate { book_id } }
                    if *request_id == second && *book_id == existing_id
            )),
            "{events:?}"
        );
    }

    #[test]
    fn same_name_different_content_imports_a_second_copy() {
        let waker = TestWaker::new();
        let (dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let (_first, events) = import_file(&library, fixture("reader.epub"), "same.epub", None);
        let first_id = events
            .iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                _ => None,
            })
            .expect("first imported book");
        let (_second, events) = import_file(&library, fixture("library2.epub"), "same.epub", None);
        let second_id = events
            .iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                _ => None,
            })
            .expect("second imported book");
        assert_ne!(first_id, second_id);
        let books = dir.path().join("files/books");
        assert!(books.join("same.epub").is_file());
        assert!(books.join("same (2).epub").is_file());
    }

    #[test]
    fn over_the_cap_is_refused() {
        let waker = TestWaker::new();
        let (dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let path = dir.path().join("huge.md");
        let file = File::options().create_new(true).write(true).read(true).open(&path).unwrap();
        file.set_len(verso_core::markdown::MAX_BYTES as u64 + 1).unwrap();
        let file = File::open(&path).unwrap();
        let (request, events) = import_file(&library, file, "huge.md", None);
        assert!(
            events.iter().any(|event| matches!(
                event,
                LibraryEvent::ImportFailed { request_id, error: ImportError::TooLarge { limit: SizeLimit::Markdown } }
                    if *request_id == request
            )),
            "{events:?}"
        );
    }

    #[test]
    fn over_the_book_cap_is_refused_for_any_format() {
        let waker = TestWaker::new();
        let (dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let path = dir.path().join("huge.epub");
        let file = File::options().create_new(true).write(true).read(true).open(&path).unwrap();
        file.set_len(verso_core::library::intake::MAX_BOOK_BYTES + 1).unwrap();
        let file = File::open(&path).unwrap();
        let (request, events) = import_file(&library, file, "huge.epub", None);
        assert!(
            events.iter().any(|event| matches!(
                event,
                LibraryEvent::ImportFailed { request_id, error: ImportError::TooLarge { limit: SizeLimit::Book } }
                    if *request_id == request
            )),
            "{events:?}"
        );
    }

    #[test]
    fn an_unknown_length_stream_reserves_free_space_as_it_grows() {
        use std::io::Write;
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        app.store.with_space_free(Arc::new(|_| Ok(verso_core::library::intake::FREE_SPACE_RESERVE + 1)));
        let (reader, mut writer) = std::os::unix::net::UnixStream::pair().unwrap();
        let fixture =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures/reader.epub").to_owned();
        let bytes = std::fs::read(fixture).unwrap();
        writer.write_all(&bytes).unwrap();
        drop(writer);
        let stream = File::from(std::os::fd::OwnedFd::from(reader));
        let library = app.library().unwrap();
        let (request, events) = import_file(&library, stream, "pipe.epub", None);
        assert!(
            events.iter().any(|event| matches!(
                event,
                LibraryEvent::ImportFailed { request_id, error: ImportError::NoSpace } if *request_id == request
            )),
            "{events:?}"
        );
    }

    #[test]
    fn a_cancelled_cover_posts_no_reply() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        // Cancelled before its job runs: the steps of `request_cover`, in a fixed order.
        library.covers.lock_unpoisoned().insert(1000);
        library.cancel_cover(1000).unwrap();
        library.jobs.send(LibraryJob::Cover { request_id: 1000, key: "gone".into(), small: false }).unwrap();
        let wanted = library.request_cover("wanted".into(), false).unwrap();
        let events = wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Cover { request_id, .. } if *request_id == wanted),
        );
        assert!(!events.iter().any(|event| matches!(event, LibraryEvent::Cover { request_id: 1000, .. })));
        assert!(library.covers.lock_unpoisoned().is_empty());
    }

    #[test]
    fn library_and_home_queries_keep_separate_generations() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let listing = |id| LibraryEvent::Listing {
            request_id: id,
            listing: LibraryListing { books: Vec::new(), groups: Vec::new(), series_order: false, folder: None },
        };
        let home = library.bridge.issue(Lane::HomeQuery);
        let old_library = library.bridge.issue(Lane::LibraryQuery);
        let new_library = library.bridge.issue(Lane::LibraryQuery);
        assert!(!library.bridge.post(Lane::LibraryQuery, old_library, listing(1)));
        assert!(library.bridge.post(Lane::HomeQuery, home, listing(2)), "a Library query doesn't drop Home's");
        assert!(library.bridge.post(Lane::LibraryQuery, new_library, listing(3)));
        let events = library.drain().unwrap();
        assert!(events.contains(&listing(2)), "{events:?}");
        assert!(events.contains(&listing(3)), "{events:?}");
        assert!(!events.contains(&listing(1)), "{events:?}");

        // A real pair of requests from different sources both answer; the older Library
        // request from the same source is superseded.
        wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
        let query = |browse| LibraryQuery {
            query: String::new(),
            sort: LibrarySort::Title,
            group_sort: LibraryGroupSort::Name,
            browse,
            folder: None,
            group: None,
            series: None,
        };
        let old = library.request_listing(query(LibraryBrowse::AllBooks), LibraryQuerySource::Library).unwrap();
        let new = library.request_listing(query(LibraryBrowse::Authors), LibraryQuerySource::Library).unwrap();
        let home = library.request_listing(query(LibraryBrowse::AllBooks), LibraryQuerySource::Home).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut seen = HashSet::new();
        let mut all = Vec::new();
        while seen.len() < 2 {
            for event in library.drain().unwrap() {
                if let LibraryEvent::Listing { request_id, .. } = &event {
                    seen.insert(*request_id);
                }
                all.push(event);
            }
            assert!(Instant::now() < deadline, "both unrelated listings answer: {all:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(seen.contains(&new) && seen.contains(&home), "{all:?}");
        assert!(!all.contains(&listing(old)), "the older Library query is dropped: {all:?}");
    }

    #[test]
    fn stale_replies_never_reach_drain() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let lane = bridge::Lane::Snapshot;
        let cover =
            |id: u64, key: &str| LibraryEvent::Cover { request_id: id, key: key.to_owned(), png: None, small: false };
        let first = library.bridge.issue(lane);
        let second = library.bridge.issue(lane);
        assert!(!library.bridge.post(lane, first, cover(1, "old")));
        assert!(library.bridge.post(lane, second, cover(2, "new")));
        let events = library.drain().unwrap();
        assert!(events.contains(&cover(2, "new")), "{events:?}");
        assert!(!events.contains(&cover(1, "old")), "{events:?}");

        // A queued reply is dropped when a newer request takes the lane.
        let second = library.bridge.issue(lane);
        assert!(library.bridge.post(lane, second, cover(3, "stale")));
        assert!(!library.bridge.is_empty());
        let third = library.bridge.issue(lane);
        assert!(library.bridge.is_empty());
        assert!(!library.bridge.post(lane, second, cover(4, "older")));
        assert!(library.bridge.post(lane, third, cover(5, "latest")));
        let events = library.drain().unwrap();
        assert!(events.contains(&cover(5, "latest")), "{events:?}");
        assert!(
            !events.iter().any(|event| matches!(event, LibraryEvent::Cover { request_id, .. } if *request_id != 5)),
            "{events:?}"
        );
    }

    #[test]
    fn reading_defers_library_snapshots_until_an_ordinary_drain() {
        use std::os::fd::IntoRawFd;

        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));

        let request = library.import(fixture_book().into_raw_fd(), "reading.epub".into(), None).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let imported = loop {
            let events = library.drain_while_reading().unwrap();
            assert!(!events.iter().any(|event| matches!(event, LibraryEvent::Snapshot { .. })), "{events:?}");
            if let Some(book) = events.into_iter().find_map(|event| match event {
                LibraryEvent::Imported { request_id, book } if request_id == request => Some(book),
                LibraryEvent::ImportFailed { error, .. } => panic!("{error}"),
                _ => None,
            }) {
                break book;
            }
            assert!(Instant::now() < deadline, "the import finished");
            std::thread::sleep(Duration::from_millis(5));
        };
        let events = library.drain().unwrap();
        assert!(
            events.iter().any(|event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == imported.id))),
            "ordinary drain catches up: {events:?}"
        );

        // Asking for the snapshot directly also catches up, and the event still follows.
        let _ = library.import(fixture("library2.epub").into_raw_fd(), "reading2.epub".into(), None).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let second = loop {
            let events = library.drain_while_reading().unwrap();
            assert!(!events.iter().any(|event| matches!(event, LibraryEvent::Snapshot { .. })), "{events:?}");
            if let Some(id) = events.into_iter().find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id),
                _ => None,
            }) {
                break id;
            }
            assert!(Instant::now() < deadline, "the second import finished");
            std::thread::sleep(Duration::from_millis(5));
        };
        let snapshot = library.snapshot().unwrap().unwrap();
        assert!(snapshot.books.iter().any(|book| book.id == second));
        let events = library.drain().unwrap();
        assert!(
            events.iter().any(|event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == second))),
            "{events:?}"
        );
    }

    #[test]
    fn panic_inside_a_call_becomes_an_error_and_closes_the_object() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let error = app.panic_for_test().unwrap_err();
        assert!(matches!(error, MobileError::Panicked { .. }), "{error:?}");
        assert_eq!(app.settings().unwrap_err(), MobileError::Closed);
        let direct = bridge::call::<()>("test", || panic!("boom")).unwrap_err();
        assert!(matches!(&direct, MobileError::Panicked { message } if message == "boom"), "{direct:?}");
    }

    #[test]
    fn app_keeps_one_library_and_reopens_after_it_closes() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let first = app.library().unwrap();
        let second = app.library().unwrap();
        assert!(Arc::ptr_eq(&first, &second), "App::library returns the kept Library");
        first.closed.store(true, Ordering::SeqCst);
        let fresh = app.library().unwrap();
        assert!(!Arc::ptr_eq(&first, &fresh), "a closed Library is replaced");
    }

    #[test]
    fn listing_uses_core_search_sort_and_groups() {
        use verso_core::library::{Metadata, Stamp};
        let make = |id: usize, title: &str, authors: &str, series: &str, index: &str, modified: u64| {
            let mut book = verso_core::library::selection_tests::book(id);
            book.metadata = Metadata {
                title: title.to_owned(),
                authors: authors.to_owned(),
                series: series.to_owned(),
                series_index: index.to_owned(),
                ..Default::default()
            };
            book.stamp = Stamp { modified_secs: modified, ..Default::default() };
            book
        };
        let index = LibraryIndex {
            version: LibraryIndex::VERSION,
            books: vec![
                make(0, "Café", "Le Guin, Ursula K.", "Earthsea", "2", 10),
                make(1, "The Hobbit", "Ursula K. Le Guin", "Earthsea", "1", 20),
                make(2, "Alpha", "", "", "", 30),
            ],
            empty_folders: Vec::new(),
        };
        let roots = [PathBuf::from("/books")];
        let collections = Collections::from_index(&index, &roots, None);
        let groups = Groups::build(&index, &collections);
        let mut search = SearchCache::default();
        search.sync(&index);
        let ranks: Ranks = [("0".to_owned(), 2), ("1".to_owned(), 0), ("2".to_owned(), 1)].into_iter().collect();
        let states = |i: usize| match i {
            0 => (ReadingStatus::Reading, 4200, false, false),
            1 => (ReadingStatus::Finished, 10_000, false, false),
            _ => (ReadingStatus::Unread, 0, false, false),
        };
        let mut listing = |query: &str,
                           sort: LibrarySort,
                           browse: LibraryBrowse,
                           group: Option<&str>,
                           series: Option<&str>,
                           ranks: &Ranks| {
            build_listing(
                &index,
                &collections,
                &groups,
                &[],
                &mut search,
                ranks,
                &states,
                None,
                &LibraryQuery {
                    query: query.to_owned(),
                    sort,
                    group_sort: LibraryGroupSort::Name,
                    browse,
                    folder: None,
                    group: group.map(str::to_owned),
                    series: series.map(str::to_owned),
                },
            )
        };
        fn ids(listing: &LibraryListing) -> Vec<&str> {
            listing.books.iter().map(|book| book.id.as_str()).collect()
        }

        let all = listing("", LibrarySort::Title, LibraryBrowse::AllBooks, None, None, &ranks);
        assert_eq!(ids(&all), ["2", "0", "1"]);
        assert_eq!(all.books[1].series_number, "2");
        assert_eq!(all.books[1].status, BookStatus::Reading);
        assert_eq!(all.books[1].progress, 4200);
        assert_eq!(all.books[2].status, BookStatus::Finished);
        assert!(all.groups.is_empty());

        let found = listing("CAFE", LibrarySort::Title, LibraryBrowse::AllBooks, None, None, &ranks);
        assert_eq!(ids(&found), ["0"]);
        let found = listing("ursula", LibrarySort::Title, LibraryBrowse::AllBooks, None, None, &ranks);
        assert_eq!(ids(&found), ["0", "1"]);
        let found = listing("1.epub", LibrarySort::Title, LibraryBrowse::AllBooks, None, None, &ranks);
        assert_eq!(ids(&found), ["1"], "search matches filenames");

        let authors = listing("", LibrarySort::Title, LibraryBrowse::Authors, None, None, &ranks);
        assert_eq!(authors.groups.len(), 2);
        assert_eq!(authors.groups[0].book_count, 2);
        assert_eq!(authors.groups[1].key, "");
        assert_eq!(authors.groups[1].book_count, 1);
        let author_key = &groups.authors[0].key;
        let in_author = listing("", LibrarySort::Series, LibraryBrowse::Authors, Some(author_key), None, &ranks);
        assert_eq!(ids(&in_author), Vec::<&str>::new(), "nested series books aren't loose");
        assert_eq!(in_author.groups.len(), 1, "the shared series is a sub-folder");
        let in_series = listing(
            "",
            LibrarySort::Title,
            LibraryBrowse::Authors,
            Some(author_key),
            Some(&in_author.groups[0].key),
            &ranks,
        );
        assert_eq!(ids(&in_series), ["1", "0"], "books inside a series stay in series order");
        assert!(in_series.series_order);

        let series = listing("", LibrarySort::Title, LibraryBrowse::Series, None, None, &ranks);
        assert_eq!(series.groups.len(), 2);
        assert_eq!(series.groups[0].book_count, 2);
        assert_eq!(series.groups[1].key, "");

        let added = listing("", LibrarySort::RecentlyAdded, LibraryBrowse::AllBooks, None, None, &ranks);
        assert_eq!(ids(&added), ["2", "1", "0"]);
        let recent = listing("", LibrarySort::RecentlyRead, LibraryBrowse::AllBooks, None, None, &ranks);
        assert_eq!(ids(&recent), ["1", "2", "0"]);
    }

    #[test]
    fn listing_covers_status_collections_folders_and_group_sorts() {
        let make = |id: usize, path: &str, title: &str, authors: &str, series: &str, index: &str| {
            let mut book = verso_core::library::selection_tests::book(id);
            book.path = path.into();
            book.cover = verso_core::library::Cover::Ready(format!("cover-{id}"));
            book.metadata = verso_core::library::Metadata {
                title: title.into(),
                authors: authors.into(),
                series: series.into(),
                series_index: index.into(),
                ..Default::default()
            };
            book
        };
        let index = LibraryIndex {
            version: LibraryIndex::VERSION,
            books: vec![
                make(0, "/books/Fiction/a.epub", "A", "Zed", "Saga", "1"),
                make(1, "/books/Fiction/b.epub", "B", "Amy", "Saga", "2"),
                make(2, "/books/Other/c.epub", "C", "Amy", "", ""),
                make(3, "/books/Other/d.epub", "D", "", "", ""),
            ],
            empty_folders: Vec::new(),
        };
        let roots = [PathBuf::from("/books")];
        let collections = Collections::from_index(&index, &roots, None);
        let groups = Groups::build(&index, &collections);
        let users: Vec<StoredCollection> = serde_json::from_value(serde_json::json!([
            {"id": "f", "name": "Fav", "books": ["0", "2"]},
            {"id": "e", "name": "Empty", "books": []}
        ]))
        .unwrap();
        let statuses =
            [ReadingStatus::Reading, ReadingStatus::Unread, ReadingStatus::Finished, ReadingStatus::DidNotFinish];
        let states = |i: usize| (statuses[i], 1000 * (i as u32 + 1), false, false);
        let mut search = SearchCache::default();
        search.sync(&index);
        let ranks = Ranks::new();
        let list = |search: &mut SearchCache,
                    browse: LibraryBrowse,
                    group_sort: LibraryGroupSort,
                    folder: Option<&str>,
                    group: Option<&str>| {
            build_listing(
                &index,
                &collections,
                &groups,
                &users,
                search,
                &ranks,
                &states,
                None,
                &LibraryQuery {
                    query: String::new(),
                    sort: LibrarySort::Title,
                    group_sort,
                    browse,
                    folder: folder.map(str::to_owned),
                    group: group.map(str::to_owned),
                    series: None,
                },
            )
        };

        let authors = list(&mut search, LibraryBrowse::Authors, LibraryGroupSort::MostBooks, None, None);
        assert_eq!(authors.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Amy", "Zed", ""]);
        assert_eq!(authors.groups.iter().map(|g| g.book_count).collect::<Vec<_>>(), [2, 1, 1]);
        assert_eq!(authors.groups[0].covers.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["B", "C"]);
        assert_eq!(
            authors.groups[0].covers.iter().map(|c| c.cover_key.as_deref()).collect::<Vec<_>>(),
            [Some("cover-1"), Some("cover-2")]
        );

        let status = list(&mut search, LibraryBrowse::Status, LibraryGroupSort::Name, None, None);
        assert_eq!(
            status.groups.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(),
            ["reading", "unread", "finished", "did-not-finish"]
        );
        let reading = list(&mut search, LibraryBrowse::Status, LibraryGroupSort::Name, None, Some("reading"));
        assert_eq!(reading.books.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["0"]);

        let folders = list(&mut search, LibraryBrowse::Folders, LibraryGroupSort::Name, None, None);
        assert_eq!(folders.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Fiction", "Other"]);
        assert!(folders.books.is_empty());
        let fiction = list(&mut search, LibraryBrowse::Folders, LibraryGroupSort::Name, Some("/books/Fiction"), None);
        assert!(fiction.books.iter().all(|b| b.id == "0" || b.id == "1"));

        let collections_list = list(&mut search, LibraryBrowse::Collections, LibraryGroupSort::MostBooks, None, None);
        assert_eq!(collections_list.groups.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(), ["f", "e"]);
        assert_eq!(collections_list.groups.iter().map(|g| g.book_count).collect::<Vec<_>>(), [2, 0]);
        assert_eq!(collections_list.groups[0].covers.len(), 2);
        assert!(collections_list.groups[1].covers.is_empty(), "an empty collection has no sample covers");
        let favorites = list(&mut search, LibraryBrowse::Collections, LibraryGroupSort::MostBooks, None, Some("f"));
        assert_eq!(favorites.books.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["0", "2"]);
    }

    #[test]
    fn next_book_answers_from_a_scanned_library() {
        use verso_core::library::Metadata;
        use verso_core::library::selection_tests;
        use verso_core::library::worker::stamp;

        let waker = TestWaker::new();
        let (dir, app) = test_app(waker);
        let books_dir = dir.path().join("files/books");
        std::fs::create_dir_all(&books_dir).unwrap();
        let fixture_path =
            |name: &str| Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures").join(name);
        // The cached index is what the first scan keeps, since the files'
        // stamps match: this is the series metadata the library reads.
        let specs = [
            ("reader.epub", "Dune.epub", "Dune", "Frank Herbert", "Dune", "1"),
            ("library2.epub", "Dune Messiah.epub", "Dune Messiah", "Frank Herbert", "Dune", "2"),
            ("library3.epub", "Children of Dune.epub", "Children of Dune", "Frank Herbert", "Dune", "3"),
            ("images.epub", "The White Plague.epub", "The White Plague", "Frank Herbert", "", ""),
        ];
        let mut books = Vec::new();
        for (i, (source, name, title, author, series, number)) in specs.iter().enumerate() {
            let path = books_dir.join(name);
            std::fs::copy(fixture_path(source), &path).unwrap();
            let mut book = selection_tests::book(i);
            book.stamp = stamp(&std::fs::metadata(&path).unwrap()).unwrap();
            book.path = path;
            book.metadata = Metadata {
                title: (*title).into(),
                authors: (*author).into(),
                series: (*series).into(),
                series_index: (*number).into(),
                version: Metadata::VERSION,
                ..Default::default()
            };
            books.push(book);
        }
        app.store
            .save_library(&LibraryIndex { version: LibraryIndex::VERSION, books, empty_folders: Vec::new() })
            .unwrap();
        let library = app.library().unwrap();
        wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.len() == 4 && snapshot.books.iter().all(|book| book.available)),
        );
        let index = library.worker().current();
        let id_of = |title: &str| index.books.iter().find(|book| book.title() == title).unwrap().id.clone();
        let (dune, messiah, children, plague) =
            (id_of("Dune"), id_of("Dune Messiah"), id_of("Children of Dune"), id_of("The White Plague"));

        let next_of = |finished: &str| {
            let request = library.request_next_book(finished.to_owned()).unwrap();
            let events = wait_event(
                &library,
                |event| matches!(event, LibraryEvent::NextBook { request_id, .. } if *request_id == request),
            );
            events
                .into_iter()
                .find_map(|event| match event {
                    LibraryEvent::NextBook { request_id, next } if request_id == request => Some(next),
                    _ => None,
                })
                .expect("a next book answer")
        };

        // The finished book was marked just before asking, and the next
        // book's own state must come from the store too.
        app.store.save_book(&dune, &BookState { finished: true, status_at: 100, ..Default::default() }).unwrap();
        app.store.save_book(&messiah, &test_state("page", 50, 3300)).unwrap();
        let next = next_of(&dune);
        assert_eq!(next.kind, Some(NextBookKind::Series));
        let book = next.book.expect("the next volume");
        assert_eq!(book.id, messiah);
        assert_eq!(book.status, BookStatus::Reading);
        assert_eq!(book.progress, 3300);
        assert_eq!(next.series, "Dune");
        assert!(!next.ended);
        assert_eq!(next.folder, "", "the books folder is the single root");

        app.store.save_book(&messiah, &BookState { finished: true, status_at: 200, ..Default::default() }).unwrap();
        let next = next_of(&messiah);
        assert_eq!(next.book.expect("the next volume").id, children);
        assert_eq!(next.kind, Some(NextBookKind::Series));
        assert!(!next.ended);

        // The last volume of the series: the folder offers the book beside
        // it, and the screen can say the series is done.
        app.store.save_book(&children, &BookState { finished: true, status_at: 300, ..Default::default() }).unwrap();
        let next = next_of(&children);
        assert_eq!(next.book.expect("a folder book").id, plague);
        assert_eq!(next.kind, Some(NextBookKind::Folder));
        assert!(next.ended);
        assert_eq!(next.series, "Dune");
    }

    #[test]
    fn listing_badges_use_saved_reading_state() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let (_, events) = import_file(&library, fixture("reader.epub"), "reader.epub", None);
        let id = events
            .iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                _ => None,
            })
            .expect("imported book");
        let has_book = |events: &[LibraryEvent]| {
            events.iter().any(|event| {
                matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id))
            })
        };
        if !has_book(&events) {
            wait_event(
                &library,
                |event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id)),
            );
        } else {
            let _ = library.drain().unwrap();
        }
        let query = |sort| LibraryQuery {
            query: String::new(),
            sort,
            group_sort: LibraryGroupSort::Name,
            browse: LibraryBrowse::AllBooks,
            folder: None,
            group: None,
            series: None,
        };
        app.store.save_book(&id, &test_state("page", 40, 4200)).unwrap();
        let request = library.request_listing(query(LibrarySort::Title), LibraryQuerySource::Library).unwrap();
        let events = wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Listing { request_id, .. } if *request_id == request),
        );
        let listing = events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Listing { listing, .. } => Some(listing),
                _ => None,
            })
            .unwrap();
        let listed = listing.books.iter().find(|book| book.id == id).expect("listed book");
        assert_eq!(listed.status, BookStatus::Reading);
        assert_eq!(listed.progress, 4200);

        app.store.save_book(&id, &BookState { finished: true, ..test_state("page", 40, 4200) }).unwrap();
        let request = library.request_listing(query(LibrarySort::Title), LibraryQuerySource::Library).unwrap();
        let events = wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Listing { request_id, .. } if *request_id == request),
        );
        let listing = events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Listing { listing, .. } => Some(listing),
                _ => None,
            })
            .unwrap();
        let listed = listing.books.iter().find(|book| book.id == id).expect("listed book");
        assert_eq!(listed.status, BookStatus::Finished);
        assert_eq!(listed.progress, 4200);
    }

    #[test]
    fn listing_and_details_events_use_the_core_state() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let (_, events) = import_file(&library, fixture("reader.epub"), "reader.epub", None);
        let id = events
            .iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                _ => None,
            })
            .expect("imported book");
        let has_book = |events: &[LibraryEvent]| {
            events.iter().any(|event| {
                matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id))
            })
        };
        if !has_book(&events) {
            wait_event(
                &library,
                |event| matches!(event, LibraryEvent::Snapshot { snapshot } if snapshot.books.iter().any(|book| book.id == id)),
            );
        } else {
            // The snapshot event arrived with the import; drain once more so the state is current.
            let _ = library.drain().unwrap();
        }
        let request = library
            .request_listing(
                LibraryQuery {
                    query: "VERSO".into(),
                    sort: LibrarySort::Title,
                    group_sort: LibraryGroupSort::Name,
                    browse: LibraryBrowse::AllBooks,
                    folder: None,
                    group: None,
                    series: None,
                },
                LibraryQuerySource::Library,
            )
            .unwrap();
        let events = wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Listing { request_id, .. } if *request_id == request),
        );
        let listing = events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Listing { listing, .. } => Some(listing),
                _ => None,
            })
            .unwrap();
        assert_eq!(listing.books.iter().map(|book| &book.id).collect::<Vec<_>>(), [&id]);

        let request = library.request_details(id.clone()).unwrap();
        let events = wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Details { request_id, .. } if *request_id == request),
        );
        let details = events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Details { details, .. } => Some(details),
                _ => None,
            })
            .unwrap();
        assert_eq!(details.status, BookStatus::Unread);
        assert!(!details.finished);

        let seq = library.mark_finished(vec![id.clone()], true).unwrap();
        wait_event(&library, |event| matches!(event, LibraryEvent::Finished { request_id, .. } if *request_id == seq));
        let request = library.request_details(id).unwrap();
        let events = wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Details { request_id, .. } if *request_id == request),
        );
        let details = events
            .iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Details { details, .. } => Some(details),
                _ => None,
            })
            .unwrap();
        assert_eq!(details.status, BookStatus::Finished);
        assert!(details.finished);
    }

    fn wait_index_book(library: &Library, id: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let _ = library.drain().unwrap();
            if library.current_index().is_some_and(|index| index.books.iter().any(|book| book.id == id)) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting for the library index to include {id}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn request_details(library: &Library, id: String) -> BookDetails {
        let request = library.request_details(id).unwrap();
        let events = wait_event(
            library,
            |event| matches!(event, LibraryEvent::Details { request_id, .. } if *request_id == request),
        );
        events
            .into_iter()
            .rev()
            .find_map(|event| match event {
                LibraryEvent::Details { details, .. } => Some(*details),
                _ => None,
            })
            .expect("details reply")
    }

    #[test]
    fn details_include_synopsis_metadata_links_and_file_information() {
        use std::io::Read;

        let (dir, app) = test_app(TestWaker::new());
        let library = app.library().unwrap();
        wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
        let rich_id = import_fixture(&library, "rich.md", "Field Notes.md");
        let mut bytes = Vec::new();
        fixture("tale.fb2").read_to_end(&mut bytes).unwrap();
        // A second copy differs only by trailing whitespace, so the library
        // keeps both books and their shared Fantasy tag becomes a genre group.
        bytes.push(b'\n');
        let second = dir.path().join("tale-second.fb2");
        std::fs::write(&second, bytes).unwrap();
        let (_request, events) = import_file(&library, File::open(&second).unwrap(), "tale-second.fb2", None);
        let tale_id = events
            .iter()
            .find_map(|event| match event {
                LibraryEvent::Imported { book, .. } => Some(book.id.clone()),
                _ => None,
            })
            .expect("imported second tale");
        let _first_tale = import_fixture(&library, "tale.fb2", "tale-first.fb2");
        wait_index_book(&library, &tale_id);

        let details = request_details(&library, rich_id);
        assert_eq!(
            details.synopsis.as_deref(),
            Some("Practical notes on layouts, tables, code blocks, task lists, and footnotes in Markdown.")
        );
        let authors: Vec<&str> = details.authors.iter().map(|author| author.name.as_str()).collect();
        assert_eq!(authors, ["Ada Lovelace", "Charles Babbage"]);
        assert!(details.authors.iter().all(|author| !author.key.is_empty()));
        assert_eq!(details.series.as_ref().map(|series| series.name.as_str()), Some("Verso Guides"));
        assert!(details.series.as_ref().is_some_and(|series| !series.key.is_empty()));
        assert_eq!(details.file_name, "Field Notes.md");
        assert!(details.file_size > 0);
        assert_eq!(details.language, "en");
        assert!(!details.added_day.is_empty());
        assert!(details.folder.is_some(), "the imported book is in the library folder");

        let tale = request_details(&library, tale_id);
        assert!(tale.genres.iter().any(|genre| genre.name == "Fantasy" && !genre.key.is_empty()));
        assert!(tale.synopsis.is_some(), "FB2 annotation is read as the synopsis");
    }

    #[test]
    fn details_count_the_books_saved_passages() {
        let (_dir, app) = test_app(TestWaker::new());
        let library = app.library().unwrap();
        wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
        let id = import_fixture(&library, "rich.md", "Field Notes.md");
        wait_index_book(&library, &id);
        assert_eq!(request_details(&library, id.clone()).annotations, 0, "no saved passages yet");

        let key = {
            let index = library.current_index().unwrap();
            let book = index.books.iter().find(|book| book.id == id).unwrap();
            if book.annotation_id.is_empty() { book.id.clone() } else { book.annotation_id.clone() }
        };
        let mut collection = verso_core::annotations::Collection::load(&app.store, &key).unwrap();
        collection.add(verso_core::annotations::Annotation {
            version: 1,
            kind: Default::default(),
            style: Default::default(),
            color: Default::default(),
            id: "mark-1".into(),
            book: key.clone(),
            fingerprint: String::new(),
            range: verso_core::document::TextRange {
                start: verso_core::document::Position("/body[1]/p[1]/text()[1].0".into()),
                end: verso_core::document::Position("/body[1]/p[1]/text()[1].4".into()),
            },
            quotation: "note".into(),
            created: "2026-12-21 10:00:00 UTC".into(),
            chapter: "First".into(),
            note: None,
            provenance: None,
        });
        collection.commit(&app.store, &key).unwrap();

        assert_eq!(request_details(&library, id).annotations, 1);
    }

    #[test]
    fn details_omit_missing_metadata_and_link_the_minimal_file() {
        let (_dir, app) = test_app(TestWaker::new());
        let library = app.library().unwrap();
        wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
        let minimal_id = import_fixture(&library, "prose.txt", "minimal.txt");
        wait_index_book(&library, &minimal_id);
        let details = request_details(&library, minimal_id);
        assert_eq!(details.synopsis, None);
        assert!(details.authors.is_empty());
        assert_eq!(details.series, None);
        assert!(details.genres.is_empty());
        assert_eq!(details.file_name, "minimal.txt");
        assert!(details.file_size > 0);
        assert!(details.folder.is_some(), "the folder row is still available");
    }

    #[test]
    fn folder_routes_keep_root_rules_for_single_and_multiple_roots() {
        let book = |path: &str| Book {
            path: PathBuf::from(path),
            id: path.to_owned(),
            annotation_id: String::new(),
            legacy_id: String::new(),
            fingerprint: String::new(),
            fingerprint_attempted: false,
            stamp: Default::default(),
            metadata: Default::default(),
            error: None,
            cover: Cover::Pending,
            available: true,
            metadata_pending: false,
            drm_protected: false,
        };
        let index = LibraryIndex {
            version: LibraryIndex::VERSION,
            books: vec![book("/books/Fiction/Science fiction/dune.epub"), book("/books/top.epub")],
            empty_folders: Vec::new(),
        };
        let collections = Collections::from_index(&index, &[PathBuf::from("/books")], None);
        let empty = HashMap::new();
        let nested =
            details_folder(&collections, Path::new("/books/Fiction/Science fiction/dune.epub"), &empty).unwrap();
        assert_eq!(nested.name, "Fiction › Science fiction");
        assert_eq!(
            nested.segments,
            vec![
                BookLink { key: "/books/Fiction".into(), name: "Fiction".into() },
                BookLink { key: "/books/Fiction/Science fiction".into(), name: "Science fiction".into() },
            ]
        );
        let top = details_folder(&collections, Path::new("/books/top.epub"), &empty).unwrap();
        assert!(top.name.is_empty());
        assert!(top.segments.is_empty());
    }

    #[test]
    fn collection_queries_count_available_books_take_ready_covers_and_hold_sets() {
        let (_dir, app) = test_app(TestWaker::new());
        let library = app.library().unwrap();
        wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Snapshot { snapshot }
                    if [&a, &b].iter().all(|id| snapshot.books.iter().any(|book| &book.id == *id))
            )
        });
        let first = collection_edit(
            &library,
            library.create_collection("Favorites".into(), vec![a.clone(), b.clone()]).unwrap(),
        )
        .0
        .unwrap();
        let second =
            collection_edit(&library, library.create_collection("Overlap".into(), vec![b.clone(), b.clone()]).unwrap())
                .0
                .unwrap();
        assert_eq!(second.books, vec![b.clone()], "creating deduplicates books");
        let (listed, error) = listed_collections(&library);
        assert!(error.is_none());
        assert_eq!(listed.len(), 2);
        assert_eq!((listed[0].id.as_str(), listed[0].available_count), (first.id.as_str(), 2));
        assert_eq!((listed[1].id.as_str(), listed[1].available_count), (second.id.as_str(), 1));
        assert!(listed[0].cover_keys.len() <= COLLECTION_COVER_KEYS);

        // Cover keys come from available member books in collection order, up to four.
        let mut index = (*library.worker().current()).clone();
        for book in &mut index.books {
            if book.id == a {
                book.cover = Cover::Ready("cover-a".into());
            } else if book.id == b {
                book.cover = Cover::Ready("cover-b".into());
            }
        }
        let stored = app.store.collections().unwrap();
        let books = available_books(&index);
        let summary = collection_summary(&stored[0], &books);
        assert_eq!(summary.cover_keys, vec!["cover-a", "cover-b"]);
        assert_eq!(collection_summary(&stored[1], &books).cover_keys, vec!["cover-b"]);
        for book in &mut index.books {
            if book.id == a {
                book.available = false;
            }
        }
        let books = available_books(&index);
        let hidden = collection_summary(&stored[0], &books);
        assert_eq!(hidden.available_count, 1);
        assert_eq!(hidden.cover_keys, vec!["cover-b"]);

        let (ids, error) = holding_collections(&library, vec![a.clone(), b.clone()]);
        assert!(error.is_none());
        assert_eq!(ids, vec![first.id.clone()]);
        let (ids, _) = holding_collections(&library, vec![b.clone()]);
        assert_eq!(ids, vec![first.id.clone(), second.id.clone()], "saved order");
        collection_edit(&library, library.add_to_collection(second.id.clone(), vec![a.clone()]).unwrap());
        let (ids, _) = holding_collections(&library, vec![a.clone(), b.clone()]);
        assert_eq!(ids, vec![first.id, second.id]);
    }

    #[test]
    fn collection_edits_are_single_changes_undo_latest_and_survive_restart_without_moving_files() {
        let waker = TestWaker::new();
        let dir = tempfile::tempdir().unwrap();
        let config = crate::app::AppConfig {
            files_dir: dir.path().join("files").display().to_string(),
            cache_dir: dir.path().join("cache").display().to_string(),
        };
        let (a, b, first_id, second_id, third_id) = {
            let app = crate::app::App::new(config.clone(), waker.clone()).unwrap();
            let library = app.library().unwrap();
            wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
            let a = import_fixture(&library, "reader.epub", "a.epub");
            let b = import_fixture(&library, "library2.epub", "b.epub");
            wait_event(&library, |event| {
                matches!(
                    event,
                    LibraryEvent::Snapshot { snapshot }
                        if [&a, &b].iter().all(|id| snapshot.books.iter().any(|book| &book.id == *id))
                )
            });

            // Two quick edits back to back both land.
            let r1 = library.create_collection("One".into(), vec![a.clone()]).unwrap();
            let r2 = library.create_collection("Two".into(), vec![b.clone()]).unwrap();
            let events = wait_collection_edits(&library, &[r1, r2]);
            let change_of = |request: u64| {
                events
                    .iter()
                    .find_map(|event| match event {
                        LibraryEvent::CollectionEdited { request_id, change, error } if *request_id == request => {
                            assert!(error.is_none());
                            change.clone()
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            let first = change_of(r1);
            let second = change_of(r2);
            assert_eq!((first.action, first.name.as_deref()), (CollectionAction::Create, Some("One")));
            assert_eq!(first.books, vec![a.clone()]);
            assert_eq!(first.collections.len(), 1);
            assert_eq!(first.collections[0].available_count, 1);
            assert_eq!((second.action, second.name.as_deref()), (CollectionAction::Create, Some("Two")));
            assert_eq!(second.books, vec![b.clone()]);
            let one = first.id.clone();
            let two = second.id.clone();

            // Adding a member twice changes nothing and has nothing to undo.
            let duplicate =
                collection_edit_ok(&library, library.add_to_collection(one.clone(), vec![a.clone()]).unwrap());
            assert_eq!(duplicate.action, CollectionAction::AddBooks);
            assert!(duplicate.books.is_empty() && duplicate.collections.is_empty());
            let duplicate_request = library.add_to_collection(one.clone(), vec![a.clone()]).unwrap();
            collection_edit_ok(&library, duplicate_request);
            let undo_duplicate = library.undo_collection_action(duplicate_request).unwrap();
            let (change, error) = collection_undo(&library, undo_duplicate);
            assert!(change.is_none() && error.is_none());

            // An older Undo notice cannot undo a newer edit; the latest Undo does.
            let rename_request = library.rename_collection(one.clone(), "First".into()).unwrap();
            let renamed = collection_edit_ok(&library, rename_request);
            assert_eq!((renamed.action, renamed.name.as_deref()), (CollectionAction::Rename, Some("First")));
            let add_b = library.add_to_collection(one.clone(), vec![b.clone()]).unwrap();
            let added = collection_edit_ok(&library, add_b);
            assert_eq!(added.books, vec![b.clone()]);
            assert_eq!(added.collections[0].available_count, 2);
            let old_undo = library.undo_collection_action(rename_request).unwrap();
            let (old_change, old_error) = collection_undo(&library, old_undo);
            assert!(old_change.is_none() && old_error.is_none(), "an older notice does nothing");
            assert_eq!(listed_collections(&library).0[0].name, "First");
            assert_eq!(listed_collections(&library).0[0].available_count, 2);
            let undo_add = library.undo_collection_action(add_b).unwrap();
            let (undone, error) = collection_undo(&library, undo_add);
            assert!(error.is_none());
            let undone = undone.unwrap();
            assert_eq!(undone.action, CollectionAction::Undo);
            assert_eq!(undone.books, vec![b.clone()]);
            assert_eq!(undone.collections[0].name, "First");
            assert_eq!(undone.collections[0].available_count, 1);
            assert_eq!(app.store.collections().unwrap()[0].books, vec![a.clone()]);

            // Move a from One to Three, then undo it.
            let r3 = library.create_collection("Three".into(), vec![]).unwrap();
            let third = collection_edit_ok(&library, r3);
            let three = third.id.clone();
            let r_move = library.move_to_collection(one.clone(), three.clone(), vec![a.clone()]).unwrap();
            let moved = collection_edit_ok(&library, r_move);
            assert_eq!(
                (moved.action, moved.id.as_str(), moved.other_id.as_deref()),
                (CollectionAction::MoveBooks, one.as_str(), Some(three.as_str()))
            );
            assert_eq!(moved.books, vec![a.clone()]);
            let counts: Vec<_> = moved.collections.iter().map(|c| (c.id.clone(), c.available_count)).collect();
            assert_eq!(counts, vec![(one.clone(), 0), (three.clone(), 1)]);
            let undo_move = library.undo_collection_action(r_move).unwrap();
            let (undone_move, error) = collection_undo(&library, undo_move);
            assert!(error.is_none());
            let undone_move = undone_move.unwrap();
            assert_eq!(undone_move.books, vec![a.clone()]);
            assert_eq!(app.store.collections().unwrap()[0].books, vec![a.clone()]);
            assert!(app.store.collections().unwrap()[2].books.is_empty());

            // Delete Three and undo it; it returns in saved order.
            let delete_request = library.delete_collection(three.clone()).unwrap();
            let deleted = collection_edit_ok(&library, delete_request);
            assert_eq!((deleted.action, deleted.name.as_deref()), (CollectionAction::Delete, Some("Three")));
            assert!(listed_collections(&library).0.iter().all(|c| c.id != three));
            let undo_delete = library.undo_collection_action(delete_request).unwrap();
            let (undone_delete, error) = collection_undo(&library, undo_delete);
            assert!(error.is_none());
            let undone_delete = undone_delete.unwrap();
            assert_eq!(undone_delete.collections.len(), 1);
            assert_eq!(undone_delete.collections[0].id, three);
            assert_eq!(undone_delete.collections[0].name, "Three");
            assert_eq!(
                listed_collections(&library).0.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
                ["First", "Two", "Three"]
            );
            (a, b, one, two, three)
        };
        let app = crate::app::App::new(config, waker).unwrap();
        let library = app.library().unwrap();
        let (listed, error) = listed_collections(&library);
        assert!(error.is_none());
        assert_eq!(listed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["First", "Two", "Three"]);
        let stored = app.store.collections().unwrap();
        assert_eq!((stored[0].id.as_str(), stored[0].books.clone()), (first_id.as_str(), vec![a.clone()]));
        assert_eq!((stored[1].id.as_str(), stored[1].books.clone()), (second_id.as_str(), vec![b.clone()]));
        assert_eq!((stored[2].id.as_str(), stored[2].books.len()), (third_id.as_str(), 0));
        let text = std::fs::read_to_string(app.paths.data.join("collections.json")).unwrap();
        assert!(!text.contains(".epub") && !text.contains("books/"), "only ids, no paths: {text}");
        assert!(std::fs::read_dir(&app.paths.library_folders[0]).unwrap().count() >= 2);
    }

    #[test]
    fn deleting_a_book_removes_it_from_collections_but_a_missing_file_keeps_membership() {
        let (_dir, app) = test_app(TestWaker::new());
        let library = app.library().unwrap();
        wait_event(&library, |event| matches!(event, LibraryEvent::Snapshot { .. }));
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");
        wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Snapshot { snapshot }
                    if [&a, &b].iter().all(|id| snapshot.books.iter().any(|book| &book.id == *id))
            )
        });
        let collection =
            collection_edit_ok(&library, library.create_collection("Keep".into(), vec![a.clone(), b.clone()]).unwrap());
        let path_of =
            |id: &str| library.worker().current().books.iter().find(|book| book.id == id).unwrap().path.clone();
        let path = path_of(&a);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let _ = library.rescan();
        wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Snapshot { snapshot }
                    if snapshot.books.iter().any(|book| book.id == a && !book.available)
            )
        });
        let stored = app.store.collections().unwrap();
        assert_eq!(stored[0].books, vec![a.clone(), b.clone()], "a missing file keeps membership");
        assert_eq!(listed_collections(&library).0[0].available_count, 1);
        std::fs::write(&path, bytes).unwrap();
        let _ = library.rescan();
        wait_event(&library, |event| {
            matches!(
                event,
                LibraryEvent::Snapshot { snapshot }
                    if snapshot.books.iter().any(|book| book.id == a && book.available)
            )
        });
        assert_eq!(listed_collections(&library).0[0].available_count, 2);

        let request = library.delete(vec![a.clone()]).unwrap();
        wait_event(
            &library,
            |event| matches!(event, LibraryEvent::Deleted { request_id, .. } if *request_id == request),
        );
        let stored = app.store.collections().unwrap();
        assert_eq!(stored[0].id, collection.id);
        assert_eq!(stored[0].books, vec![b.clone()]);
        let (listed, _) = listed_collections(&library);
        assert_eq!(listed[0].available_count, 1);
        let (holding, _) = holding_collections(&library, vec![a]);
        assert!(holding.is_empty());
    }

    #[test]
    fn dead_worker_sends_worker_gone() {
        let waker = TestWaker::new();
        let bridge = Arc::new(Bridge::new(waker));
        enum TestJob {
            Panic,
        }
        let worker = JobWorker::spawn("verso-mobile-test-panic", bridge.clone(), LibraryEvent::WorkerGone, |_job| {
            panic!("worker died")
        })
        .unwrap();
        worker.send(TestJob::Panic).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if bridge.drain().contains(&LibraryEvent::WorkerGone) {
                break;
            }
            assert!(Instant::now() < deadline, "worker gone never arrived");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(worker.send(TestJob::Panic).unwrap_err().to_string(), "worker gone");

        // A panicking core library worker is reported once by drain too.
        struct PanickingWork;
        impl verso_core::library::app_work::AppWork for PanickingWork {
            fn job(&self, _book: &verso_core::library::Book) {
                panic!("core worker died");
            }
            fn pass(
                &mut self,
                _interrupted: &dyn Fn() -> bool,
                _publish: &mut dyn FnMut(verso_core::library::app_work::Pictures),
            ) -> verso_core::library::app_work::Outcome {
                panic!("core worker died");
            }
            fn prepared(&self) -> usize {
                0
            }
        }
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker.clone());
        let worker = Worker::with_app(
            app.store.worker_clone(),
            app.paths.library_folders.clone(),
            Some(Box::new(PanickingWork)),
            bridge::core_waker(waker),
        );
        app.store.install_library_worker(&worker);
        let library = app.library().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if library.drain().unwrap().contains(&LibraryEvent::WorkerGone) {
                break;
            }
            assert!(Instant::now() < deadline, "the dead core worker never reported WorkerGone");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!library.drain().unwrap().contains(&LibraryEvent::WorkerGone), "WorkerGone is reported once");
    }

    #[test]
    fn batch_status_undo_restores_prior_individual_statuses_and_pins() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let reading = import_fixture(&library, "reader.epub", "reading.epub");
        let unread = import_fixture(&library, "library2.epub", "unread.epub");
        let dnf = import_fixture(&library, "library3.epub", "dnf.epub");
        let finished = import_fixture(&library, "lookup.epub", "finished.epub");

        let mut reading_state = test_state("r", 100, 4200);
        reading_state.pinned_at = 50;
        app.store.save_book(&reading, &reading_state).unwrap();
        let mut dnf_state = test_state("d", 80, 1500);
        dnf_state.did_not_finish = true;
        app.store.save_book(&dnf, &dnf_state).unwrap();
        let mut finished_state = test_state("f", 90, 10_000);
        finished_state.finished = true;
        app.store.save_book(&finished, &finished_state).unwrap();

        let batch = [reading.clone(), unread.clone(), dnf.clone(), finished.clone()];
        let (finish_req, _, error) = apply_action(&library, BookAction::MarkFinished, &batch);
        assert!(error.is_none());
        for id in &batch {
            assert_eq!(ReadingStatus::of(&app.store.book(id)), ReadingStatus::Finished);
        }
        assert!(app.store.book(&reading).pinned(), "finishing keeps a pin");

        let (_, undo_error) = undo_action(&library, finish_req);
        assert!(undo_error.is_none());
        assert_eq!(ReadingStatus::of(&app.store.book(&reading)), ReadingStatus::Reading);
        assert!(app.store.book(&reading).pinned());
        assert_eq!(ReadingStatus::of(&app.store.book(&unread)), ReadingStatus::Unread);
        assert_eq!(ReadingStatus::of(&app.store.book(&dnf)), ReadingStatus::DidNotFinish);
        assert_eq!(ReadingStatus::of(&app.store.book(&finished)), ReadingStatus::Finished);

        // Batch DidNotFinish skips already-finished books and clears pins on the rest; Undo restores pins too.
        let (dnf_req, _, error) = apply_action(&library, BookAction::MarkDidNotFinish, &batch);
        assert!(error.is_none());
        assert_eq!(ReadingStatus::of(&app.store.book(&reading)), ReadingStatus::DidNotFinish);
        assert!(!app.store.book(&reading).pinned());
        assert_eq!(ReadingStatus::of(&app.store.book(&unread)), ReadingStatus::DidNotFinish);
        assert_eq!(ReadingStatus::of(&app.store.book(&finished)), ReadingStatus::Finished);

        let (_, undo_error) = undo_action(&library, dnf_req);
        assert!(undo_error.is_none());
        assert_eq!(ReadingStatus::of(&app.store.book(&reading)), ReadingStatus::Reading);
        assert!(app.store.book(&reading).pinned());
        assert_eq!(ReadingStatus::of(&app.store.book(&unread)), ReadingStatus::Unread);
        assert_eq!(ReadingStatus::of(&app.store.book(&finished)), ReadingStatus::Finished);
    }

    #[test]
    fn listing_details_and_scope_books_carry_pin_and_hidden_state() {
        let waker = TestWaker::new();
        let (_dir, app) = test_app(waker);
        let library = app.library().unwrap();
        let a = import_fixture(&library, "reader.epub", "a.epub");
        let b = import_fixture(&library, "library2.epub", "b.epub");

        let (_, _, error) = apply_action(&library, BookAction::Pin, std::slice::from_ref(&a));
        assert!(error.is_none());
        let (_, _, error) = apply_action(&library, BookAction::HideFromHome, std::slice::from_ref(&b));
        assert!(error.is_none());

        let req = library
            .request_scope_books(LibraryQuery {
                query: String::new(),
                sort: LibrarySort::Title,
                group_sort: LibraryGroupSort::Name,
                browse: LibraryBrowse::AllBooks,
                folder: None,
                group: None,
                series: None,
            })
            .unwrap();
        let events = wait_event(
            &library,
            |event| matches!(event, LibraryEvent::ScopeBooks { request_id, .. } if *request_id == req),
        );
        let books = events
            .into_iter()
            .find_map(|event| match event {
                LibraryEvent::ScopeBooks { request_id, books } if request_id == req => Some(books),
                _ => None,
            })
            .expect("scope books");
        let book_a = books.iter().find(|book| book.id == a).expect("book a");
        let book_b = books.iter().find(|book| book.id == b).expect("book b");
        assert!(book_a.pinned && !book_a.hidden);
        assert!(!book_b.pinned && book_b.hidden);

        let details_a = request_details(&library, a);
        assert!(details_a.pinned && !details_a.hidden);
        assert!(details_a.book.pinned && !details_a.book.hidden);
        let details_b = request_details(&library, b);
        assert!(!details_b.pinned && details_b.hidden);
        assert!(!details_b.book.pinned && details_b.book.hidden);
    }

    #[test]
    fn home_book_populates_status_progress_pinned_and_hidden_on_book_item() {
        let book = Book {
            path: PathBuf::from("/books/b1.epub"),
            id: "b1".into(),
            annotation_id: String::new(),
            legacy_id: String::new(),
            fingerprint: String::new(),
            fingerprint_attempted: false,
            stamp: Default::default(),
            metadata: verso_core::library::Metadata { title: "Dune".into(), ..Default::default() },
            error: None,
            cover: Cover::Pending,
            available: true,
            metadata_pending: false,
            drm_protected: false,
        };

        let state = BookState {
            progress: 4_200,
            last_opened: 100,
            pinned_at: 50,
            hidden_from_continue: false,
            ..Default::default()
        };
        let entry = verso_core::library::home::Entry::new(&book, &state);
        let from_entry = home_book_of(&entry);
        assert_eq!(from_entry.book.status, BookStatus::Reading);
        assert_eq!(from_entry.book.progress, 4_200);
        assert!(from_entry.book.pinned);
        assert!(!from_entry.book.hidden);

        let hidden_state = BookState {
            progress: 10_000,
            last_opened: 200,
            finished: true,
            hidden_from_continue: true,
            ..Default::default()
        };
        let from_start = home_book_of_start(&book, &hidden_state);
        assert_eq!(from_start.book.status, BookStatus::Finished);
        assert_eq!(from_start.book.progress, 10_000);
        assert!(!from_start.book.pinned);
        assert!(from_start.book.hidden);
    }

    #[test]
    fn details_folder_maps_linked_and_managed_root_labels_when_multiple_roots_exist() {
        let make_book = |id: &str, path: &str| Book {
            path: PathBuf::from(path),
            id: id.into(),
            annotation_id: String::new(),
            legacy_id: String::new(),
            fingerprint: String::new(),
            fingerprint_attempted: false,
            stamp: Default::default(),
            metadata: Default::default(),
            error: None,
            cover: Cover::Pending,
            available: true,
            metadata_pending: false,
            drm_protected: false,
        };
        let managed = make_book("m1", "/books/SciFi/local.epub");
        let linked = make_book("l1", "/verso-linked/store/1-deadbeef/Classics/odyssey.epub");
        let managed_top = make_book("m2", "/books/top.epub");
        let linked_top = make_book("l2", "/verso-linked/store/1-deadbeef/top.epub");

        let index = LibraryIndex {
            books: vec![managed.clone(), linked.clone(), managed_top.clone(), linked_top.clone()],
            ..Default::default()
        };
        let collections = Collections::from_index(&index, &[PathBuf::from("/books")], None);
        let labels = HashMap::from([
            (PathBuf::from("/books"), "Verso".to_owned()),
            (PathBuf::from("/verso-linked/store/deadbeef"), "Downloads".to_owned()),
        ]);

        let linked_folder = details_folder(&collections, &linked.path, &labels).unwrap();
        assert_eq!(linked_folder.name, "Downloads › Classics");
        assert_eq!(
            linked_folder.segments,
            vec![
                BookLink { key: "/verso-linked/store/deadbeef".into(), name: "Downloads".into() },
                BookLink { key: "/verso-linked/store/deadbeef/Classics".into(), name: "Classics".into() },
            ]
        );

        let managed_folder = details_folder(&collections, &managed.path, &labels).unwrap();
        assert_eq!(managed_folder.name, "Verso › SciFi");
        assert_eq!(
            managed_folder.segments,
            vec![
                BookLink { key: "/books".into(), name: "Verso".into() },
                BookLink { key: "/books/SciFi".into(), name: "SciFi".into() },
            ]
        );

        // The finish screen's folder line: the last name below a root, a
        // root's label at the top level of several roots, and empty for a
        // book directly in the single root (the UI words it as the library).
        assert_eq!(folder_display_name(&linked, &collections, &labels), "Classics");
        assert_eq!(folder_display_name(&managed, &collections, &labels), "SciFi");
        assert_eq!(folder_display_name(&linked_top, &collections, &labels), "Downloads");
        assert_eq!(folder_display_name(&managed_top, &collections, &labels), "Verso");
        let single = Collections::from_index(
            &LibraryIndex { books: vec![managed_top.clone()], ..Default::default() },
            &[PathBuf::from("/books")],
            None,
        );
        assert_eq!(folder_display_name(&managed_top, &single, &labels), "");
    }

    #[test]
    fn plain_synopsis_strips_html_decodes_entities_and_drops_empty_markup() {
        let html = "<p>First <i>italic</i> &amp; bold.</p><p>Second<br/>line &mdash; end.</p>";
        let plain = plain_synopsis(html).expect("plain synopsis");
        assert!(!plain.contains('<') && !plain.contains('>'), "got: {plain}");
        assert!(plain.contains("First italic & bold."), "got: {plain}");
        assert!(plain.contains("Second") && plain.contains("line \u{2014} end."), "got: {plain}");

        assert_eq!(plain_synopsis("<p>   </p><br/>"), None);
        assert_eq!(plain_synopsis("   \n\t  "), None);

        let plain_multi = plain_synopsis("Paragraph one.\n\nParagraph two.").unwrap();
        assert_eq!(plain_multi, "Paragraph one.\n\nParagraph two.");

        let huge = "a".repeat(MAX_SYNOPSIS_CHARS + 500);
        assert_eq!(plain_synopsis(&huge).unwrap().chars().count(), MAX_SYNOPSIS_CHARS);
    }
}
