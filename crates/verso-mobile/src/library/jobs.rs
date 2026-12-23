//! The library and import threads and the jobs they take.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::Path;
use std::sync::{Arc, Mutex};

use verso_core::library::LibraryIndex;
use verso_core::library::collections::Collections;
use verso_core::library::groups::{Groups, ReadingStatus};
use verso_core::library::search::SearchCache;
use verso_core::library::sort::Ranks;
use verso_core::library::worker::Worker;
use verso_core::lock::MutexExt;
use verso_core::store::Store;

use super::actions::{UndoEntry, run_book_action, run_finish_undo, run_undo};
use super::collections::{
    CollectionOp, CollectionUndoRecord, available_books, collection_change, collection_summary, collections_holding,
    run_collection_op,
};
use super::details::{DetailsExtras, folder_display_name, plain_synopsis, root_labels};
use super::home::{load_home, post_home_update};
use super::listing::{build_listing, build_scope_books};
use super::{
    BookAction, BookDetails, BookItem, BookStatus, CollectionAction, HomeSnapshot, Library, LibraryBrowse,
    LibraryEvent, LibraryQuery, LibraryWorker, NextBook, NextBookKind,
};
use crate::bridge::{Bridge, Lane};
use crate::error::MobileError;
use crate::import;
use crate::jobs::JobWorker;
use crate::reader::FinishUndo;
use crate::source::{Discovery, FileAction, LinkedFolder, LinkedListing, Links};

pub(super) enum ImportJob {
    Restore,
    Import {
        request_id: u64,
        file: File,
        display_name: String,
        mime_type: Option<String>,
    },
    Link {
        request_id: u64,
        listings: Vec<LinkedListing>,
        retry: bool,
        stops: u64,
    },
    Unlink {
        request_id: u64,
        uri: String,
    },
    LinkedBook {
        request_id: u64,
        authority: String,
        document_id: String,
    },
    CheckLinkedBook {
        request_id: u64,
        book_id: String,
    },
    AddLinkedFolder {
        request_id: u64,
        folder: LinkedFolder,
    },
    FileAction {
        request_id: u64,
        action: FileAction,
    },
    #[cfg(test)]
    Die,
}

pub(super) enum LibraryJob {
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
        lane: Lane,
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
    #[cfg(test)]
    Die,
}

impl Library {
    /// Starts the library job thread. Its caches and Undo records live in the
    /// thread's closure.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn_jobs(
        store: &Store,
        bridge: &Arc<Bridge<LibraryEvent>>,
        links: &Arc<Links>,
        books_dir: &Path,
        covers: &Arc<Mutex<HashSet<u64>>>,
        ready_home: &Arc<Mutex<Option<HomeSnapshot>>>,
        worker: &Worker,
        language: &Arc<Mutex<String>>,
    ) -> Result<JobWorker<LibraryJob>, MobileError> {
        let job_worker = {
            let (store, bridge, links, books_dir) =
                (store.clone(), bridge.clone(), links.clone(), books_dir.to_path_buf());
            let covers = covers.clone();
            let ready_home = ready_home.clone();
            let language = language.clone();
            let mut ranks: Ranks = HashMap::new();
            let mut search = SearchCache::default();
            let mut search_index: Option<Arc<LibraryIndex>> = None;
            let mut last_action: Option<(u64, Vec<UndoEntry>, u64)> = None;
            let mut last_collection_action: Option<CollectionUndoRecord> = None;
            let worker = worker.clone();
            let gone = LibraryEvent::WorkerGone { worker: LibraryWorker::Job };
            JobWorker::spawn("verso-mobile-library", bridge.clone(), gone, move |job| match job {
                #[cfg(test)]
                LibraryJob::Die => panic!("the job thread died"),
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
                        .then(|| root_labels(&links, &books_dir, &language.lock_unpoisoned()));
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
                LibraryJob::Details { request_id, lane, generation, mut book, extras } => {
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
                    bridge.post(lane, generation, LibraryEvent::Details { request_id, details: Box::new(details) });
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
                                folder: folder_display_name(
                                    finished,
                                    &collections,
                                    &root_labels(&links, &books_dir, &language.lock_unpoisoned()),
                                ),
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
        Ok(job_worker)
    }

    /// Starts the import thread, which also owns linked-folder discovery.
    pub(super) fn spawn_import_jobs(
        store: &Store,
        worker: &Worker,
        bridge: &Arc<Bridge<LibraryEvent>>,
        books_dir: &Path,
        links: &Arc<Links>,
    ) -> Result<JobWorker<ImportJob>, MobileError> {
        let import_worker = {
            let links = links.clone();
            let (store, worker, bridge, books_dir) =
                (store.clone(), worker.clone(), bridge.clone(), books_dir.to_path_buf());
            let gone = LibraryEvent::WorkerGone { worker: LibraryWorker::Import };
            let posts = bridge.clone();
            let text_files = store.config().text_files;
            let mut discovery =
                Discovery::new(links.clone(), worker.clone(), text_files, move |event| posts.post_always(event));
            JobWorker::spawn_with_idle("verso-mobile-import", bridge.clone(), gone, move |job| match job {
                #[cfg(test)]
                Some(ImportJob::Die) => panic!("the import thread died"),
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
        Ok(import_worker)
    }
}
