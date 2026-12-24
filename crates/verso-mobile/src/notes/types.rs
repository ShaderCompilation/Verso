//! What crosses the bridge for Notes: queries, lists and edits.

use verso_core::annotations::notes::{self, BookSort, Counts, Export, ExportFormat, NoteBook, Show, Skipped, Sort};

use crate::reader::{AnnotationKind, HighlightColor, HighlightStyle};

/// Which entries a list holds.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NotesScope {
    /// Every book's.
    All,
    /// One book's, by its `NotesBook::key` (also a deleted book's).
    Book { key: String },
    /// One library book's, by its library id (from the reader or details).
    LibraryBook { id: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NotesShow {
    All,
    /// Highlights and bookmarks with a note.
    Notes,
    Highlights,
    Bookmarks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NotesSort {
    Newest,
    Oldest,
    /// By title, then each book in reading order.
    ByBook,
    /// Reading order (for one book).
    BookOrder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NotesBookSort {
    /// The book with the newest entry first.
    Recent,
    /// The most highlights and bookmarks first.
    MostEntries,
    Title,
}

/// How a Notes export writes its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NotesExportFormat {
    /// Chapter-grouped Markdown, like the reader's annotations export.
    Markdown,
    /// The same entries as plain text.
    Text,
}

/// One export of a Notes query: the text to show, copy, save or share, and
/// the file name to suggest for it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NotesExport {
    /// The file name to suggest, without a directory.
    pub file_name: String,
    /// The formatted entries, whole ones within the core's cap.
    pub text: String,
    /// The entries the query found.
    pub total: u32,
    /// The entries `text` holds; fewer than `total` when the cap cut it short.
    pub included: u32,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NotesQuery {
    pub scope: NotesScope,
    pub show: NotesShow,
    /// Highlights of one colour; ignored when showing bookmarks.
    pub color: Option<HighlightColor>,
    /// Words to find in the quotation, note, chapter, title or authors.
    pub text: String,
    pub sort: NotesSort,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct NotesCounts {
    pub highlights: u32,
    pub bookmarks: u32,
    /// Entries with a note.
    pub notes: u32,
}

/// A book with entries.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NotesBook {
    /// Its entries' book identity: scopes a list and names it in edits.
    pub key: String,
    /// Its library entry; None when it was deleted (Removed).
    pub book_id: Option<String>,
    /// Whether the library entry's file is there to open.
    pub available: bool,
    /// Empty when nothing names it any more.
    pub title: String,
    pub authors: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NoteEntry {
    pub id: String,
    pub book: NotesBook,
    pub kind: AnnotationKind,
    pub style: HighlightStyle,
    pub color: HighlightColor,
    pub quotation: String,
    pub note: Option<String>,
    pub chapter: String,
    /// Local time to the minute, as the reader's list shows it.
    pub created: String,
    pub start_position: String,
    pub end_position: String,
}

/// Records Notes couldn't read and left out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct NotesSkipped {
    /// Books whose list of entries couldn't be read.
    pub books: u32,
    pub entries: u32,
}

/// Part of a list of entries: `entries` start at `offset` of `total`.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NotesEntries {
    /// Names the list for `Notes::entries_page`.
    pub list: u64,
    pub offset: u32,
    pub total: u32,
    pub entries: Vec<NoteEntry>,
    /// The scope and words' entries before `show` and `color` narrow them.
    pub counts: NotesCounts,
    /// The scoped book, when the list is one book's and it has entries.
    pub book: Option<NotesBook>,
    pub skipped: NotesSkipped,
    /// More was saved than Notes reads; the list holds only part of it.
    pub limited: bool,
    /// Something was saved since the list was made: ask again to see it.
    pub outdated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NotesBookLine {
    pub book: NotesBook,
    pub counts: NotesCounts,
    /// The newest entry's local time to the minute.
    pub latest: String,
}

/// Part of the list of books: `lines` start at `offset` of `total`.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NotesBooks {
    pub list: u64,
    pub offset: u32,
    pub total: u32,
    pub lines: Vec<NotesBookLine>,
    pub skipped: NotesSkipped,
    pub limited: bool,
    pub outdated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NotesEditFailure {
    /// The entry isn't saved any more (changed or removed since the list).
    Missing,
    /// The book is open and can't take the edit yet; try again.
    Busy,
    /// Saving failed.
    Failed { detail: String },
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NotesEvent {
    /// A list of entries, or a further page of one.
    Entries {
        request_id: u64,
        entries: NotesEntries,
    },
    /// The list of books, or a further page of it.
    Books {
        request_id: u64,
        books: NotesBooks,
    },
    /// A further page was asked of a list that isn't kept any more (replaced,
    /// or made before the thread died): query again.
    ListGone {
        request_id: u64,
    },
    /// An export of a query's entries, ready to show.
    Exported {
        request_id: u64,
        export: NotesExport,
    },
    /// An edit was made: `replacement` is the entry's new id (its old one
    /// when nothing changed), None when it was removed. Lists made before
    /// are outdated. `saved` is false when the open reader applied it, whose
    /// save follows: lists read before that still hold the old entry.
    Edited {
        request_id: u64,
        key: String,
        id: String,
        replacement: Option<String>,
        saved: bool,
    },
    EditFailed {
        request_id: u64,
        key: String,
        id: String,
        failure: NotesEditFailure,
    },
    /// The Notes thread died; the app opens a new object on the next request.
    WorkerGone,
}

impl From<NotesShow> for Show {
    fn from(show: NotesShow) -> Self {
        match show {
            NotesShow::All => Self::All,
            NotesShow::Notes => Self::Notes,
            NotesShow::Highlights => Self::Highlights,
            NotesShow::Bookmarks => Self::Bookmarks,
        }
    }
}

impl From<NotesSort> for Sort {
    fn from(sort: NotesSort) -> Self {
        match sort {
            NotesSort::Newest => Self::Newest,
            NotesSort::Oldest => Self::Oldest,
            NotesSort::ByBook => Self::Book,
            NotesSort::BookOrder => Self::Reading,
        }
    }
}

impl From<NotesBookSort> for BookSort {
    fn from(sort: NotesBookSort) -> Self {
        match sort {
            NotesBookSort::Recent => Self::Recent,
            NotesBookSort::MostEntries => Self::Entries,
            NotesBookSort::Title => Self::Title,
        }
    }
}

impl From<NotesExportFormat> for ExportFormat {
    fn from(format: NotesExportFormat) -> Self {
        match format {
            NotesExportFormat::Markdown => Self::Markdown,
            NotesExportFormat::Text => Self::Text,
        }
    }
}

impl From<Export> for NotesExport {
    fn from(e: Export) -> Self {
        Self {
            file_name: e.file_name,
            text: e.text,
            total: count(e.total),
            included: count(e.included),
            truncated: e.truncated,
        }
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl From<Counts> for NotesCounts {
    fn from(c: Counts) -> Self {
        Self { highlights: count(c.highlights), bookmarks: count(c.bookmarks), notes: count(c.notes) }
    }
}

impl From<Skipped> for NotesSkipped {
    fn from(s: Skipped) -> Self {
        Self { books: count(s.books), entries: count(s.records) }
    }
}

impl From<&NoteBook> for NotesBook {
    fn from(b: &NoteBook) -> Self {
        Self {
            key: b.key.clone(),
            book_id: b.library_id.clone(),
            available: b.available,
            title: b.title.clone(),
            authors: b.authors.clone(),
        }
    }
}

impl From<&notes::Item> for NoteEntry {
    fn from(item: &notes::Item) -> Self {
        let a = &item.entry.record;
        Self {
            id: a.id.clone(),
            book: item.book.as_ref().into(),
            kind: a.kind.into(),
            style: a.style.into(),
            color: a.color.into(),
            quotation: a.quotation.clone(),
            note: a.note.clone(),
            chapter: a.chapter.clone(),
            created: crate::reader::created_minute(&a.created),
            start_position: a.range.start.0.clone(),
            end_position: a.range.end.0.clone(),
        }
    }
}

pub(crate) fn total(n: usize) -> u32 {
    count(n)
}
