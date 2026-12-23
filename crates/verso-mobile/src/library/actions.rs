//! Deletion and the shared book menu actions, with their Undo.

use std::collections::{HashMap, HashSet};

use verso_core::library::files::DeleteItem;
use verso_core::library::worker::{DeleteOperation, DeleteRequest, DeleteResult, Worker};
use verso_core::library::{Book, LibraryIndex, PathChange};
use verso_core::stats::Title;
use verso_core::store::{BookEdit, BookEditRequest, BookState, FinishUndo as CoreFinishUndo, StatusFields, Store};

use super::jobs::LibraryJob;
use super::{BookAction, BookActionError, HOME_PIN_LIMIT, Library, LibraryEvent};
use crate::error::MobileError;
use crate::reader::FinishUndo;

#[uniffi::export]
impl Library {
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
            let worker = self.core()?;
            let seq = self.next_request();
            worker.delete_files(DeleteRequest { seq, operation: DeleteOperation::Selection(items) });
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
            let worker = self.core()?;
            let seq = self.next_request();
            worker.delete_files(DeleteRequest { seq, operation: DeleteOperation::Folder(path) });
            Ok(seq)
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
}

#[derive(Clone)]
pub(super) struct UndoEntry {
    id: String,
    before: StatusFields,
    after: StatusFields,
}

pub(super) struct ActionRun {
    pub(super) changed: Vec<String>,
    pub(super) undo: Vec<UndoEntry>,
    pub(super) error: Option<BookActionError>,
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

pub(super) fn run_book_action(
    store: &Store,
    index: &LibraryIndex,
    action: BookAction,
    ids: &[String],
    since: u64,
) -> ActionRun {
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

pub(super) fn run_undo(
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

pub(super) fn run_finish_undo(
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

pub(super) fn apply_delete(worker: &Worker, result: DeleteResult) -> Option<LibraryEvent> {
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
