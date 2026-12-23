//! A book's details and the next book offered after it, with the synopsis
//! and folder wording.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use verso_core::library::Book;
use verso_core::library::collections::{self, Collections};
use verso_core::lock::MutexExt;

use super::jobs::LibraryJob;
use super::listing::group_contains;
use super::{BookFolder, BookItem, BookLink, DetailsConsumer, Library};
use crate::bridge::Lane;
use crate::error::MobileError;
use crate::source::Links;

#[uniffi::export]
impl Library {
    /// Reads a book's metadata, links and synopsis on the job thread for the details screen.
    pub fn request_details(&self, id: String, consumer: DetailsConsumer) -> Result<u64, MobileError> {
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
            let labels = if collections.roots.len() > 1 {
                root_labels(&self.links, &self.books_dir, &self.language.lock_unpoisoned())
            } else {
                HashMap::new()
            };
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
            let lane = consumer.lane();
            let generation = self.bridge.issue(lane);
            self.jobs.send(LibraryJob::Details { request_id, lane, generation, book, extras: Box::new(extras) })?;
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
}

/// Metadata collected for a book's details before the job thread reads its
/// synopsis and reading state.
pub(super) struct DetailsExtras {
    pub(super) path: PathBuf,
    pub(super) wants_synopsis: bool,
    pub(super) authors: Vec<BookLink>,
    pub(super) series: Option<BookLink>,
    pub(super) genres: Vec<BookLink>,
    pub(super) folder: Option<BookFolder>,
    pub(super) file_name: String,
    pub(super) file_size: u64,
    pub(super) language: String,
    pub(super) added_day: String,
}

/// Maximum characters kept for a book's plain-text synopsis on the details screen.
pub(super) const MAX_SYNOPSIS_CHARS: usize = 8_192;

/// Converts a raw synopsis (plain text or EPUB HTML description) into clean,
/// bounded plain-text paragraphs, returning `None` for empty or tag-only text.
pub(super) fn plain_synopsis(raw: &str) -> Option<String> {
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

/// The Folders names of the roots: the chosen folders' own, and the app's copies in `language`.
pub(super) fn root_labels(links: &Links, books_dir: &Path, language: &str) -> HashMap<PathBuf, String> {
    let mut labels = links.root_labels();
    let copies = crate::strings::locale(language).t("discovery-copies").into_owned();
    labels.insert(collections::normalize(books_dir), copies);
    labels
}

/// The Folders tab route for a book file: the root is omitted when there is a
/// single root (the tab shows its children at the top level), and kept for
/// multiple roots, matching `query::listing`.
pub(super) fn details_folder(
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
pub(super) fn folder_display_name(book: &Book, collections: &Collections, labels: &HashMap<PathBuf, String>) -> String {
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
