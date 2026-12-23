//! The flat records and enums the library exports over UniFFI, and the
//! conversions from the core's own types.

use verso_core::library::format::BookFormat;
use verso_core::library::groups::ReadingStatus;
use verso_core::library::home::Summary as HomeSummary;
use verso_core::library::query::{GroupSort, Tab};
use verso_core::library::sort::Sort;
use verso_core::library::worker::{Snapshot, Status};
use verso_core::library::{Book, Cover, LibraryIndex};
use verso_core::store::collections::CollectionError as CoreCollectionError;

use super::home::home_book_of;
use crate::bridge::Lane;
use crate::error::ImportError;
use crate::source::{LinkFailure, LinkedFileChange, LinkedFileError, LinkedFolder};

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
    pub(super) fn lane(self) -> Lane {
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
    pub(super) fn from_snapshot(snapshot: &Snapshot) -> Self {
        Self::from_index(&snapshot.index, snapshot.revision, snapshot.partial, snapshot.cached)
    }

    pub(super) fn from_index(index: &LibraryIndex, revision: u64, partial: bool, cached: bool) -> Self {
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
    pub(super) fn from_summary(summary: &HomeSummary, start: Option<HomeBook>) -> Self {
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
    /// A worker's thread died; every reply it had finished came before this.
    /// Only its requests are lost, and the next request that needs it starts
    /// it again.
    WorkerGone {
        worker: LibraryWorker,
    },
}

/// The library's threads, each dying and recovering on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LibraryWorker {
    /// Listings, details, covers, Home, book actions, collections and Undo.
    Job,
    /// Imports, linked folders and changes to original files.
    Import,
    /// The core library: scans and deletes.
    Core,
}
