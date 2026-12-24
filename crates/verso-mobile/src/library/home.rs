//! Home: the snapshot built from the core's summary and the unopened book
//! offered under Continue reading.

use std::sync::Mutex;

use verso_core::library::groups::ReadingStatus;
use verso_core::library::worker::Worker;
use verso_core::library::{Book, LibraryIndex};
use verso_core::lock::MutexExt;
use verso_core::store::{BookState, Store};

use super::{BookItem, BookStatus, HomeBook, HomeSnapshot, LibraryEvent};
use crate::bridge::Bridge;

/// Leaves Home for the next drain, from the saved summary. Only the library
/// job thread calls it and it always reads the newest summary, so an older
/// Home never replaces a newer one, whichever event asked for it.
pub(super) fn load_home(
    store: &Store,
    worker: &Worker,
    bridge: &Bridge<LibraryEvent>,
    ready: &Mutex<Option<HomeSnapshot>>,
) {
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

pub(super) fn home_book_of_start(book: &Book, state: &BookState) -> HomeBook {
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

pub(super) fn home_book_of(entry: &verso_core::library::home::Entry) -> HomeBook {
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

pub(super) fn post_home_update(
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
