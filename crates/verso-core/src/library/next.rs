//! The book the finish screen offers after a finished one.
//!
//! The next volume comes first, from any folder: the same series name (folded
//! as the Series view folds it) and a shared author (the Authors view's keys),
//! with a higher number parsed as the library reads numbers. Among copies of
//! the same number, one in the finished book's folder wins, then library order.
//!
//! Otherwise the finished book's own folder (never its subfolders) offers an
//! unread book in Series order, from just after the finished book round the
//! end. Finished and did-not-finish books are left out, as are other copies of
//! the finished book (its title and an author of it), and a numbered book's
//! earlier volumes must never read as something new.
//!
//! A book is offered only when it can be read: available, without an error and
//! not the user guide. One hidden from Home still counts: it is hidden from
//! Continue reading, not from the library. `ended` says the finished
//! book was the last numbered volume of its series here, also when nothing is
//! offered.

use std::path::PathBuf;

use super::collections;
use super::groups::{self, ReadingStatus};
use super::sort::{self, Position, Ranks, Sort};
use super::{Book, LibraryIndex};
use crate::store::BookState;

/// How the offered book was chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A higher series number of the same author, anywhere in the library.
    Series,
    /// An unread book in the finished book's folder.
    Folder,
}

/// What follows a finished book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer<'a> {
    /// The book to offer; None when the library has nothing left in reach.
    pub book: Option<&'a Book>,
    /// Which rule chose `book`; None when there is no book.
    pub kind: Option<Kind>,
    /// The finished book was the last numbered volume of its series in the library.
    pub ended: bool,
}

/// The folder a book sits in as the Folders tab reads it: a chosen folder's
/// path below its root, without the slot, else the file's own directory.
pub fn folder_of(path: &std::path::Path) -> Option<PathBuf> {
    if let Some((_, folder)) = super::source::folder(path) {
        return Some(collections::normalize(&folder));
    }
    path.parent().map(collections::normalize)
}

/// The book's series number as the library reads it; None without a series or
/// when the index isn't a number (an unnumbered book in Series sort).
fn number_of(book: &Book) -> Option<Position> {
    if book.metadata.series.trim().is_empty() {
        return None;
    }
    sort::parse_number(&book.metadata.series_index)
}

/// The series name key the Series view groups books under; empty without one.
fn series_key(book: &Book) -> String {
    let name = book.metadata.series.trim();
    if name.is_empty() { String::new() } else { super::squash(&super::search::fold(name)) }
}

/// Whether the book may be offered at all.
fn offerable(book: &Book) -> bool {
    book.available && book.error.is_none() && !crate::guide::is(&book.id)
}

/// The book to offer after `finished` was finished, and whether it was the
/// last numbered volume of its series. `state_of` reads each book's saved
/// state, so a finish made just now counts.
pub fn next_book<'a>(index: &'a LibraryIndex, finished: &Book, state_of: impl Fn(&str) -> BookState) -> Offer<'a> {
    let number = number_of(finished);
    let series = series_key(finished);
    // Two books meet in an Authors group: they share a folded creator key, or
    // both have none (the Unknown author group).
    let authors = groups::author_keys(finished);
    let same_author = |book: &Book| -> bool {
        let keys = groups::author_keys(book);
        if keys.is_empty() || authors.is_empty() {
            return keys.is_empty() && authors.is_empty();
        }
        keys.iter().any(|key| authors.contains(key))
    };
    let same_series = |book: &Book| -> bool { !series.is_empty() && series_key(book) == series && same_author(book) };

    // The next volume: the lowest higher number anywhere, same folder breaking ties.
    if let Some(number) = number {
        let folder = folder_of(&finished.path);
        let mut later: Vec<usize> = index
            .books
            .iter()
            .enumerate()
            .filter(|(_, book)| book.id != finished.id && same_series(book))
            .filter(|(_, book)| number_of(book).is_some_and(|other| other > number) && offerable(book))
            .map(|(i, _)| i)
            .collect();
        later.sort_by_key(|&i| {
            let near = folder_of(&index.books[i].path) == folder;
            (number_of(&index.books[i]).expect("a higher number was checked"), !near)
        });
        if let Some(&i) = later.first() {
            return Offer { book: Some(&index.books[i]), kind: Some(Kind::Series), ended: false };
        }
    }

    // The last numbered volume, whether or not a folder book is offered.
    let ended = number.is_some()
        && !index.books.iter().any(|book| {
            book.id != finished.id && same_series(book) && number_of(book).is_some_and(|other| other > number.unwrap())
        });

    // The same book as another file, such as a PDF beside the EPUB. Without an
    // author a title alone is too little to tell.
    let title = super::squash(&super::search::fold(finished.metadata.title.trim()));
    let copy = |book: &Book| -> bool {
        !title.is_empty()
            && !authors.is_empty()
            && super::squash(&super::search::fold(book.metadata.title.trim())) == title
            && same_author(book)
    };

    // Else an unread book in the same folder, from just after this one round.
    let Some(folder) = folder_of(&finished.path) else {
        return Offer { book: None, kind: None, ended };
    };
    let mut ordered: Vec<usize> = Vec::new();
    for (i, book) in index.books.iter().enumerate() {
        if book.id == finished.id
            || folder_of(&book.path).as_deref() != Some(folder.as_path())
            || !offerable(book)
            || (number.is_some() && same_series(book))
            || copy(book)
        {
            continue;
        }
        ordered.push(i);
    }
    let Some(anchor) = index.books.iter().position(|book| book.id == finished.id) else {
        return Offer { book: None, kind: None, ended };
    };
    ordered.push(anchor);
    sort::order(&index.books, &mut ordered, Sort::Series, &Ranks::new());
    let at = ordered.iter().position(|&i| i == anchor).expect("the finished book is in the list");
    // Only as far as the first one unread: each state may be read from disk.
    let unread = |&i: &usize| {
        !matches!(
            ReadingStatus::of(&state_of(&index.books[i].id)),
            ReadingStatus::Finished | ReadingStatus::DidNotFinish
        )
    };
    let next = ordered[at + 1..].iter().chain(&ordered[..at]).copied().find(unread);
    Offer { book: next.map(|i| &index.books[i]), kind: next.map(|_| Kind::Folder), ended }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::selection_tests::book as template;
    use crate::library::{Creator, Metadata};

    fn book(i: usize, folder: &str, title: &str, author: &str, series: &str, number: &str) -> Book {
        let mut book = template(i);
        book.path = format!("/books/{folder}/{i}.epub").into();
        book.metadata = Metadata {
            title: title.into(),
            authors: author.into(),
            series: series.into(),
            series_index: number.into(),
            version: Metadata::VERSION,
            ..Default::default()
        };
        book
    }

    fn finished() -> BookState {
        BookState { finished: true, ..Default::default() }
    }

    fn rereading() -> BookState {
        BookState { finished: true, rereading: true, ..Default::default() }
    }

    fn did_not_finish() -> BookState {
        BookState { did_not_finish: true, ..Default::default() }
    }

    fn hidden() -> BookState {
        BookState { hidden_from_continue: true, ..Default::default() }
    }

    #[derive(Debug, PartialEq)]
    struct Got<'a> {
        book: Option<&'a str>,
        kind: Option<Kind>,
        ended: bool,
    }

    /// One table row: the books, the states of some of them, the finished
    /// book's position, and what must be offered. Every other book is Unread.
    fn check(
        books: Vec<Book>,
        states: &[(usize, BookState)],
        finished: usize,
        expected: (Option<usize>, Option<Kind>, bool),
    ) {
        let index = LibraryIndex { books, ..Default::default() };
        let state_of = |id: &str| {
            states.iter().find(|(i, _)| index.books[*i].id == id).map(|(_, state)| state.clone()).unwrap_or_default()
        };
        let offer = next_book(&index, &index.books[finished], state_of);
        let got = Got { book: offer.book.map(|book| book.id.as_str()), kind: offer.kind, ended: offer.ended };
        let want = Got { book: expected.0.map(|i| index.books[i].id.as_str()), kind: expected.1, ended: expected.2 };
        assert_eq!(got, want);
    }

    #[test]
    fn next_book_table() {
        // The lowest higher volume anywhere wins, across a gap in the numbers.
        check(
            vec![
                book(0, "a", "Dune", "Frank Herbert", "Dune", "1"),
                book(1, "a", "Dune Messiah", "Frank Herbert", "Dune", "2"),
                book(2, "b", "Children of Dune", "Frank Herbert", "Dune", "5"),
            ],
            &[],
            1,
            (Some(2), Some(Kind::Series), false),
        );

        // Numbers compare as numbers: 10 follows 9.
        check(
            vec![book(0, "a", "Nine", "A", "S", "9"), book(1, "a", "Ten", "A", "S", "10")],
            &[],
            0,
            (Some(1), Some(Kind::Series), false),
        );

        // Fractional numbers: 2.75 follows 2.5, and 2.50 is the same number.
        check(
            vec![
                book(0, "a", "Half", "A", "S", "2.5"),
                book(1, "a", "Half again", "A", "S", "2.50"),
                book(2, "a", "Quarter", "A", "S", "2.75"),
            ],
            &[],
            0,
            (Some(2), Some(Kind::Series), false),
        );

        // Duplicate volumes: the copy in the finished book's folder wins,
        // whatever its place in library order.
        check(
            vec![
                book(0, "a", "One", "A", "S", "1"),
                book(1, "b", "Two", "A", "S", "2"),
                book(2, "a", "Two again", "A", "S", "2"),
            ],
            &[],
            0,
            (Some(2), Some(Kind::Series), false),
        );

        // A finished next volume is still the next volume.
        check(
            vec![book(0, "a", "One", "A", "S", "1"), book(1, "a", "Two", "A", "S", "2")],
            &[(1, finished())],
            0,
            (Some(1), Some(Kind::Series), false),
        );

        // A re-read counts as reading, so it can be the next volume.
        check(
            vec![book(0, "a", "One", "A", "S", "1"), book(1, "a", "Two", "A", "S", "2")],
            &[(1, rereading())],
            0,
            (Some(1), Some(Kind::Series), false),
        );

        // A did-not-finish next volume is still offered, as the prototype
        // does; only the folder rule leaves those out.
        check(
            vec![book(0, "a", "One", "A", "S", "1"), book(1, "a", "Two", "A", "S", "2")],
            &[(1, did_not_finish())],
            0,
            (Some(1), Some(Kind::Series), false),
        );

        // The same series name by another author is not the next volume; it
        // can still be offered from the folder as something else to read.
        check(
            vec![book(0, "a", "One", "A", "S", "1"), book(1, "a", "Two", "B", "S", "2")],
            &[],
            0,
            (Some(1), Some(Kind::Folder), true),
        );

        // A co-author of the finished book's author is the same author.
        let mut alone = book(0, "a", "One", "A", "S", "1");
        alone.metadata.creators = vec![Creator { name: "A".into(), sort: String::new() }];
        let mut co = book(1, "a", "Two", "A", "S", "2");
        co.metadata.creators =
            vec![Creator { name: "A".into(), sort: String::new() }, Creator { name: "C".into(), sort: String::new() }];
        check(vec![alone, co], &[], 0, (Some(1), Some(Kind::Series), false));

        // Books without an author meet in the Unknown author group.
        check(
            vec![book(0, "a", "One", "", "S", "1"), book(1, "a", "Two", "", "S", "2")],
            &[],
            0,
            (Some(1), Some(Kind::Series), false),
        );

        // Without a number there is no next volume: a same-series folder book
        // is offered as a folder book instead.
        check(
            vec![book(0, "a", "One", "A", "S", ""), book(1, "a", "Two", "A", "S", "2")],
            &[],
            0,
            (Some(1), Some(Kind::Folder), false),
        );

        // The book just after the finished one comes before the earlier ones.
        check(
            vec![
                book(0, "a", "Alpha", "A", "", ""),
                book(1, "a", "Beta", "A", "", ""),
                book(2, "a", "Gamma", "A", "", ""),
            ],
            &[],
            0,
            (Some(1), Some(Kind::Folder), false),
        );

        // A chosen folder's slot is not part of the folder: two linked books
        // in the same folder meet there, as the Folders tab shows them.
        let mut linked_first = book(0, "a", "One", "A", "", "");
        linked_first.path = "/verso-linked/store/1-tree/Novels/0.epub".into();
        let mut linked_second = book(1, "a", "Two", "B", "", "");
        linked_second.path = "/verso-linked/store/2-tree/Novels/1.epub".into();
        check(vec![linked_first, linked_second], &[], 0, (Some(1), Some(Kind::Folder), false));

        // With nothing after the finished book in order, the folder wraps round.
        check(
            vec![
                book(0, "a", "Zulu", "A", "", ""),
                book(1, "a", "Alpha", "B", "", ""),
                book(2, "a", "Beta", "C", "", ""),
            ],
            &[],
            0,
            (Some(1), Some(Kind::Folder), false),
        );

        // Nothing left in the folder, and no series end to report.
        check(
            vec![book(0, "a", "One", "A", "", ""), book(1, "b", "Elsewhere", "B", "", "")],
            &[],
            0,
            (None, None, false),
        );

        // The last numbered volume: no book, but the screen says so.
        check(
            vec![book(0, "a", "One", "A", "S", "1"), book(1, "a", "Two", "A", "S", "2")],
            &[(1, finished())],
            1,
            (None, None, true),
        );

        // Earlier volumes are never offered as something new; another folder
        // book is.
        check(
            vec![
                book(0, "a", "Two", "A", "S", "2"),
                book(1, "a", "One", "A", "S", "1"),
                book(2, "a", "Other", "B", "", ""),
            ],
            &[],
            0,
            (Some(2), Some(Kind::Folder), true),
        );

        // Nor is another copy of it; the same title by someone else, or with no
        // author to compare, is another book.
        check(
            vec![
                book(0, "a", "Emma", "Jane Austen", "", ""),
                book(1, "a", "EMMA", "Jane Austen", "", ""),
                book(2, "a", "Emma", "B", "", ""),
            ],
            &[],
            0,
            (Some(2), Some(Kind::Folder), false),
        );
        check(
            vec![book(0, "a", "Untitled", "", "", ""), book(1, "a", "Untitled", "", "", "")],
            &[],
            0,
            (Some(1), Some(Kind::Folder), false),
        );

        // The finished book itself is never offered.
        check(vec![book(0, "a", "One", "A", "", "")], &[], 0, (None, None, false));

        // Never offered: missing, unreadable and guide books. One hidden from
        // Home is.
        let mut missing = book(2, "a", "Missing", "C", "", "");
        missing.available = false;
        let mut broken = book(3, "a", "Broken", "D", "", "");
        broken.error = Some("unreadable".into());
        let mut guide = book(4, "a", "Guide", "E", "", "");
        guide.id = "user-guide".into();
        check(
            vec![
                book(0, "a", "One", "A", "", ""),
                book(1, "a", "Finished", "B", "", ""),
                missing,
                broken,
                guide,
                book(5, "a", "Unread", "F", "", ""),
            ],
            &[(1, finished()), (5, hidden())],
            0,
            (Some(5), Some(Kind::Folder), false),
        );

        // Finished and did-not-finish folder books are left out; a re-read is
        // offered like any reading book.
        check(
            vec![
                book(0, "a", "One", "A", "", ""),
                book(1, "a", "Dnf", "B", "", ""),
                book(2, "a", "Done", "C", "", ""),
                book(3, "a", "Redo", "D", "", ""),
                book(4, "a", "Unread", "E", "", ""),
            ],
            &[(1, did_not_finish()), (2, finished()), (3, rereading())],
            0,
            (Some(3), Some(Kind::Folder), false),
        );
    }
}
