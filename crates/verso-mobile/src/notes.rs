//! The phone Notes object: highlights, bookmarks and notes across books
//! (`verso_core::annotations::notes`), including books deleted from the
//! library, and edits to them from Notes.
//!
//! - **Off the dispatcher.** Queries and edits run on one background thread
//!   and come back through `drain`. A new query of a kind supersedes the
//!   older one. The list of every book and the list of one book are kept
//!   apart, so visiting a book leaves the other's later pages. Every page
//!   asked for is answered; one of a list that isn't kept any more says
//!   `ListGone`.
//! - **Bounded.** Each reply holds at most `MAX_PAGE` entries or books; the
//!   rest of a list comes from `entries_page` and `books_page`, out of
//!   the list as it was made, so commits meanwhile neither repeat nor skip
//!   anything (the page says `outdated`; querying again shows them).
//! - **One writer per book.** An edit to the book open in the reader goes to
//!   the reader session, which applies it at once and saves it as its own a
//!   little later (`Edited::saved` is false). While that save runs the reader
//!   takes no other edit, so the next waits here for it. Any other edit is made
//!   and committed on the Notes thread inside `Owners::edit`, which refuses a book a reader holds
//!   (`Busy`), so it can't be lost to a reader that is opening or still
//!   saving.
//!
//! Children: `types` (what crosses the bridge).

#[cfg(test)]
mod tests;
mod types;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use verso_core::annotations::notes::{self as core, Edit, Edited, Item, Notes as Loaded};
use verso_core::annotations::{Attribution, mark::Color};
use verso_core::library::LibraryIndex;
use verso_core::lock::MutexExt;
use verso_core::store::Store;
use verso_core::sync::service::Job as SyncJob;

use crate::bridge::{self, Bridge, Lane, Waker};
use crate::error::MobileError;
use crate::jobs::JobWorker;
use crate::library::Library;
use crate::reader::{HighlightColor, HighlightStyle, ReaderSession};

pub use types::{
    NoteEntry, NotesBook, NotesBookLine, NotesBookSort, NotesBooks, NotesCounts, NotesEditFailure, NotesEntries,
    NotesEvent, NotesExport, NotesExportFormat, NotesQuery, NotesScope, NotesShow, NotesSkipped, NotesSort,
};

/// The most entries or books one reply holds.
pub const MAX_PAGE: u32 = 100;
/// The longest search text, in characters.
const MAX_TEXT: usize = 200;

/// Why the open reader didn't make an edit.
pub(crate) enum Refused {
    /// It is still saving the edit before; try again when that ends.
    Saving,
    Failed(NotesEditFailure),
}

/// The reader session the app has open, for edits to its book.
pub(crate) type OpenReader = Arc<Mutex<Weak<ReaderSession>>>;

enum Job {
    #[cfg(test)]
    Die,
    Entries {
        request_id: u64,
        generation: u64,
        query: NotesQuery,
        limit: u32,
        library: Arc<LibraryIndex>,
    },
    EntriesPage {
        request_id: u64,
        list: u64,
        offset: u32,
        limit: u32,
    },
    Books {
        request_id: u64,
        generation: u64,
        text: String,
        sort: NotesBookSort,
        limit: u32,
        library: Arc<LibraryIndex>,
    },
    BooksPage {
        request_id: u64,
        list: u64,
        offset: u32,
        limit: u32,
    },
    Export {
        request_id: u64,
        generation: u64,
        query: NotesQuery,
        format: NotesExportFormat,
        library: Arc<LibraryIndex>,
    },
    Edit {
        edit: EntryEdit,
        library: Arc<LibraryIndex>,
    },
}

/// One accepted edit of entry `id` in book `key`.
struct EntryEdit {
    request_id: u64,
    key: String,
    id: String,
    edit: Edit,
}

/// A list as made, kept for its later pages.
struct EntriesList {
    id: u64,
    found: core::Found,
    book: Option<NotesBook>,
    skipped: NotesSkipped,
    limited: bool,
}

struct BooksList {
    id: u64,
    lines: Vec<core::BookLine>,
    skipped: NotesSkipped,
    limited: bool,
}

/// The Notes thread's state.
struct Lists {
    store: Store,
    loaded: Loaded,
    next_list: u64,
    /// The latest list of every book's entries.
    entries: Option<EntriesList>,
    /// The latest list of one book's entries.
    scoped: Option<EntriesList>,
    books: Option<BooksList>,
}

/// The Notes object for one [`App`](crate::App).
#[derive(uniffi::Object)]
pub struct Notes {
    bridge: Arc<Bridge<NotesEvent>>,
    jobs: JobWorker<Job>,
    store: Store,
    library: Arc<Library>,
    reader: OpenReader,
    /// Library ids of books the thread edited, for progress sync to send.
    edited: Arc<Mutex<VecDeque<String>>>,
    /// Edits for the open reader that wait for its save in flight. The end of
    /// that save wakes the app, which drains the reader and then this.
    held: Mutex<VecDeque<EntryEdit>>,
    next_request: AtomicU64,
    closed: AtomicBool,
}

fn limit(limit: u32) -> usize {
    limit.clamp(1, MAX_PAGE) as usize
}

fn page<T>(all: &[T], offset: u32, limit: u32) -> &[T] {
    let start = (offset as usize).min(all.len());
    &all[start..(start + self::limit(limit)).min(all.len())]
}

/// The library book named `key`'s entries, preferring one that's there.
fn named(library: &LibraryIndex, key: &str) -> Option<Attribution> {
    let mut found = library.books.iter().filter(|b| {
        let identity = if b.annotation_id.is_empty() { &b.id } else { &b.annotation_id };
        identity == key
    });
    let first = found.next()?;
    let book = if first.available { first } else { found.find(|b| b.available).unwrap_or(first) };
    Some(Attribution::of(book))
}

/// The lane of queries for `scope`: every book's list and one book's are kept
/// apart.
fn entries_lane(scope: &NotesScope) -> Lane {
    if *scope == NotesScope::All { Lane::NotesEntries } else { Lane::NotesScoped }
}

/// `query` as the core asks it: its scope as a book key, its words bounded,
/// and the rest as they are.
fn core_query(loaded: &Loaded, query: NotesQuery) -> core::Query {
    let book = match &query.scope {
        NotesScope::All => None,
        NotesScope::Book { key } => Some(key.clone()),
        // A library book without entries has none to list.
        NotesScope::LibraryBook { id } => Some(loaded.key_of(id).unwrap_or_default().to_owned()),
    };
    let mut text = query.text;
    if let Some((end, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(end);
    }
    core::Query { book, show: query.show.into(), color: query.color.map(Color::from), text, sort: query.sort.into() }
}

impl Lists {
    /// Makes `query`'s list, keeps it for its later pages and returns its first.
    fn entries(&mut self, query: NotesQuery, limit: u32, library: &LibraryIndex) -> NotesEntries {
        self.loaded.refresh(&self.store, &library.books);
        let every_book = query.scope == NotesScope::All;
        let core_query = core_query(&self.loaded, query);
        let found = self.loaded.find(&core_query);
        self.next_list += 1;
        let list = EntriesList {
            id: self.next_list,
            book: core_query.book.and_then(|key| self.loaded.book(&key)).map(|b| b.as_ref().into()),
            found,
            skipped: self.loaded.skipped.into(),
            limited: self.loaded.limited,
        };
        let first = self.entries_page(&list, 0, limit);
        *(if every_book { &mut self.entries } else { &mut self.scoped }) = Some(list);
        first
    }

    /// The kept list `id` of entries.
    fn entries_list(&self, id: u64) -> Option<&EntriesList> {
        [&self.entries, &self.scoped].into_iter().flatten().find(|list| list.id == id)
    }

    fn entries_page(&self, list: &EntriesList, offset: u32, limit: u32) -> NotesEntries {
        NotesEntries {
            list: list.id,
            offset: offset.min(types::total(list.found.items.len())),
            total: types::total(list.found.items.len()),
            entries: page(&list.found.items, offset, limit).iter().map(|i: &Item| i.into()).collect(),
            counts: list.found.counts.into(),
            book: list.book.clone(),
            skipped: list.skipped,
            limited: list.limited,
            outdated: self.loaded.outdated(&self.store),
        }
    }

    fn books(&mut self, text: &str, sort: NotesBookSort, library: &LibraryIndex) {
        self.loaded.refresh(&self.store, &library.books);
        let text: String = text.chars().take(MAX_TEXT).collect();
        self.next_list += 1;
        self.books = Some(BooksList {
            id: self.next_list,
            lines: self.loaded.books(&text, sort.into()),
            skipped: self.loaded.skipped.into(),
            limited: self.loaded.limited,
        });
    }

    fn books_page(&self, list: &BooksList, offset: u32, limit: u32) -> NotesBooks {
        NotesBooks {
            list: list.id,
            offset: offset.min(types::total(list.lines.len())),
            total: types::total(list.lines.len()),
            lines: page(&list.lines, offset, limit)
                .iter()
                .map(|l| NotesBookLine {
                    book: l.book.as_ref().into(),
                    counts: l.counts.into(),
                    latest: crate::reader::created_minute(&l.latest),
                })
                .collect(),
            skipped: list.skipped,
            limited: list.limited,
            outdated: self.loaded.outdated(&self.store),
        }
    }
}

impl Notes {
    pub(crate) fn open(
        store: Store,
        library: Arc<Library>,
        reader: OpenReader,
        waker: Arc<dyn Waker>,
    ) -> Result<Arc<Self>, MobileError> {
        let bridge = Arc::new(Bridge::new(waker));
        let edited: Arc<Mutex<VecDeque<String>>> = Arc::default();
        let jobs = {
            let (bridge, edited) = (bridge.clone(), edited.clone());
            let mut lists = Lists {
                store: store.worker_clone(),
                loaded: Loaded::default(),
                next_list: 0,
                entries: None,
                scoped: None,
                books: None,
            };
            // A query replaced while it waited isn't worked out.
            let replaced = {
                let bridge = bridge.clone();
                move |lane, generation| bridge.generation(lane) != Some(generation)
            };
            JobWorker::spawn("verso-mobile-notes", bridge.clone(), NotesEvent::WorkerGone, move |job| match job {
                #[cfg(test)]
                Job::Die => panic!("notes thread killed by a test"),
                Job::Entries { request_id, generation, query, limit, library } => {
                    let lane = entries_lane(&query.scope);
                    if replaced(lane, generation) {
                        return;
                    }
                    let entries = lists.entries(query, limit, &library);
                    bridge.post(lane, generation, NotesEvent::Entries { request_id, entries });
                }
                Job::EntriesPage { request_id, list, offset, limit } => {
                    bridge.post_always(match lists.entries_list(list) {
                        Some(made) => {
                            NotesEvent::Entries { request_id, entries: lists.entries_page(made, offset, limit) }
                        }
                        None => NotesEvent::ListGone { request_id },
                    });
                }
                Job::Books { generation, .. } if replaced(Lane::NotesBooks, generation) => {}
                Job::Books { request_id, generation, text, sort, limit, library } => {
                    lists.books(&text, sort, &library);
                    let list = lists.books.as_ref().expect("made above");
                    let books = lists.books_page(list, 0, limit);
                    bridge.post(Lane::NotesBooks, generation, NotesEvent::Books { request_id, books });
                }
                Job::BooksPage { request_id, list, offset, limit } => {
                    bridge.post_always(match lists.books.as_ref().filter(|l| l.id == list) {
                        Some(made) => NotesEvent::Books { request_id, books: lists.books_page(made, offset, limit) },
                        None => NotesEvent::ListGone { request_id },
                    });
                }
                Job::Export { generation, .. } if replaced(Lane::NotesExport, generation) => {}
                Job::Export { request_id, generation, query, format, library } => {
                    lists.loaded.refresh(&lists.store, &library.books);
                    let export =
                        NotesExport::from(lists.loaded.export(&core_query(&lists.loaded, query), format.into()));
                    bridge.post(Lane::NotesExport, generation, NotesEvent::Exported { request_id, export });
                }
                Job::Edit { edit: EntryEdit { request_id, key, id, edit }, library } => {
                    let name = named(&library, &key);
                    let event = match core::edit(&lists.store, &key, &id, &edit, name) {
                        Ok(Edited::Saved(replacement)) => {
                            let book = library
                                .books
                                .iter()
                                .find(|b| (if b.annotation_id.is_empty() { &b.id } else { &b.annotation_id }) == &key);
                            if let Some(book) = book {
                                edited.lock_unpoisoned().push_back(book.id.clone());
                            }
                            NotesEvent::Edited { request_id, key, id, replacement, saved: true }
                        }
                        Ok(Edited::Unchanged) => {
                            NotesEvent::Edited { request_id, key, replacement: Some(id.clone()), id, saved: true }
                        }
                        Ok(Edited::Missing) => {
                            NotesEvent::EditFailed { request_id, key, id, failure: NotesEditFailure::Missing }
                        }
                        Ok(Edited::Held) => {
                            NotesEvent::EditFailed { request_id, key, id, failure: NotesEditFailure::Busy }
                        }
                        Err(e) => NotesEvent::EditFailed {
                            request_id,
                            key,
                            id,
                            failure: NotesEditFailure::Failed { detail: format!("{e:#}") },
                        },
                    };
                    bridge.post_always(event);
                }
            })
            .map_err(|e| MobileError::Io { message: format!("starting the notes thread: {e}") })?
        };
        Ok(Arc::new(Self {
            bridge,
            jobs,
            store,
            library,
            reader,
            edited,
            held: Mutex::default(),
            next_request: AtomicU64::new(0),
            closed: AtomicBool::new(false),
        }))
    }

    #[cfg(test)]
    fn kill_for_test(&self) {
        self.jobs.send(Job::Die).unwrap();
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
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

    fn request_id(&self) -> u64 {
        self.next_request.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The library as last loaded; a list made without it would call every
    /// book deleted.
    fn library_index(&self) -> Result<Arc<LibraryIndex>, MobileError> {
        self.library.worker().current_nowait().ok_or(MobileError::NotReady)
    }

    fn edit(&self, key: String, id: String, edit: Edit) -> Result<u64, MobileError> {
        let request_id = self.request_id();
        self.make(EntryEdit { request_id, key, id, edit })?;
        Ok(request_id)
    }

    /// Makes `edit` in the open reader when it has the book, or sends it to
    /// the Notes thread. Holds it while the reader is still saving.
    fn make(&self, edit: EntryEdit) -> Result<(), MobileError> {
        let session = self.reader.lock_unpoisoned().upgrade();
        match session.and_then(|s| s.notes_edit(&edit.key, &edit.id, &edit.edit)) {
            Some(Ok(replacement)) => {
                let EntryEdit { request_id, key, id, .. } = edit;
                self.bridge.post_always(NotesEvent::Edited { request_id, key, id, replacement, saved: false });
            }
            Some(Err(Refused::Saving)) => self.held.lock_unpoisoned().push_back(edit),
            Some(Err(Refused::Failed(failure))) => {
                let EntryEdit { request_id, key, id, .. } = edit;
                self.bridge.post_always(NotesEvent::EditFailed { request_id, key, id, failure });
            }
            None => {
                let library = self.library_index()?;
                self.jobs.send(Job::Edit { edit, library })?;
            }
        }
        Ok(())
    }

    /// Tries the held edits again; one that can't be made fails.
    fn make_held(&self) {
        let held = std::mem::take(&mut *self.held.lock_unpoisoned());
        for edit in held {
            let (request_id, key, id) = (edit.request_id, edit.key.clone(), edit.id.clone());
            if let Err(e) = self.make(edit) {
                let failure = NotesEditFailure::Failed { detail: e.to_string() };
                self.bridge.post_always(NotesEvent::EditFailed { request_id, key, id, failure });
            }
        }
    }
}

#[uniffi::export]
impl Notes {
    /// Starts listing the entries `query` asks for, sorted; the first
    /// `limit` (at most `MAX_PAGE`) arrive as `Entries` with the list's
    /// total and counts. A newer query for every book, or for one book,
    /// replaces the older one of its kind.
    pub fn entries(&self, query: NotesQuery, limit: u32) -> Result<u64, MobileError> {
        self.guarded("Notes::entries", || {
            let library = self.library_index()?;
            let request_id = self.request_id();
            let generation = self.bridge.issue(entries_lane(&query.scope));
            self.jobs.send(Job::Entries { request_id, generation, query, limit, library })?;
            Ok(request_id)
        })
    }

    /// Starts loading entries `offset`… of list `list` (from `Entries`).
    /// `ListGone` arrives when the list was replaced.
    pub fn entries_page(&self, list: u64, offset: u32, limit: u32) -> Result<u64, MobileError> {
        self.guarded("Notes::entries_page", || {
            let request_id = self.request_id();
            self.jobs.send(Job::EntriesPage { request_id, list, offset, limit })?;
            Ok(request_id)
        })
    }

    /// Starts listing the books with entries matching `text` (all when
    /// empty), with their counts; like `entries`, a page at a time.
    pub fn books(&self, text: String, sort: NotesBookSort, limit: u32) -> Result<u64, MobileError> {
        self.guarded("Notes::books", || {
            let library = self.library_index()?;
            let request_id = self.request_id();
            let generation = self.bridge.issue(Lane::NotesBooks);
            self.jobs.send(Job::Books { request_id, generation, text, sort, limit, library })?;
            Ok(request_id)
        })
    }

    /// Starts loading books `offset`… of list `list` (from `Books`).
    pub fn books_page(&self, list: u64, offset: u32, limit: u32) -> Result<u64, MobileError> {
        self.guarded("Notes::books_page", || {
            let request_id = self.request_id();
            self.jobs.send(Job::BooksPage { request_id, list, offset, limit })?;
            Ok(request_id)
        })
    }

    /// Starts formatting the entries `query` asks for as an export: the same
    /// filters a list applies, built on this thread. The reply arrives as
    /// `Exported` with the text and the file name to suggest; a newer export
    /// replaces the older one and its reply.
    pub fn export(&self, query: NotesQuery, format: NotesExportFormat) -> Result<u64, MobileError> {
        self.guarded("Notes::export", || {
            let library = self.library_index()?;
            let request_id = self.request_id();
            let generation = self.bridge.issue(Lane::NotesExport);
            self.jobs.send(Job::Export { request_id, generation, query, format, library })?;
            Ok(request_id)
        })
    }

    /// Replaces entry `id`'s note in book `key` (None or blank removes it).
    /// The result arrives as `Edited` or `EditFailed`.
    pub fn set_note(&self, key: String, id: String, note: Option<String>) -> Result<u64, MobileError> {
        self.guarded("Notes::set_note", || self.edit(key, id, Edit::Note(note)))
    }

    /// Restyles highlight `id` in book `key`; None keeps its style or colour.
    pub fn set_style(
        &self,
        key: String,
        id: String,
        style: Option<HighlightStyle>,
        color: Option<HighlightColor>,
    ) -> Result<u64, MobileError> {
        self.guarded("Notes::set_style", || {
            self.edit(key, id, Edit::Style(style.map(Into::into), color.map(Into::into)))
        })
    }

    /// Removes entry `id` from book `key`.
    pub fn remove(&self, key: String, id: String) -> Result<u64, MobileError> {
        self.guarded("Notes::remove", || self.edit(key, id, Edit::Remove))
    }

    /// Counts saves of highlights and bookmarks in any book, so the app can
    /// tell whether a list it shows may be outdated without asking for it.
    pub fn saves(&self) -> Result<u64, MobileError> {
        self.guarded("Notes::saves", || Ok(self.store.annotation_owners().saves()))
    }

    /// Takes the ready results.
    pub fn drain(&self) -> Result<Vec<NotesEvent>, MobileError> {
        self.guarded("Notes::drain", || {
            let edited: Vec<String> = self.edited.lock_unpoisoned().drain(..).collect();
            for book in edited {
                self.store.sync().send(SyncJob::Annotated { book });
            }
            self.make_held();
            let events = self.bridge.drain();
            if events.contains(&NotesEvent::WorkerGone) {
                self.closed.store(true, Ordering::SeqCst);
            }
            Ok(events)
        })
    }
}
