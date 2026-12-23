//! Library listings and the books of a whole view.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use verso_core::library::LibraryIndex;
use verso_core::library::collections::{self, Collections};
use verso_core::library::groups::{Groups, ReadingStatus};
use verso_core::library::query::{self, Request as ListingRequest};
use verso_core::library::search::SearchCache;
use verso_core::library::sort::Ranks;
use verso_core::lock::MutexExt;
use verso_core::store::collections::Collection as StoredCollection;

use super::jobs::LibraryJob;
use super::{
    BookItem, Library, LibraryBrowse, LibraryGroup, LibraryGroupCover, LibraryListing, LibraryQuery, LibraryQuerySource,
};
use crate::error::MobileError;

#[uniffi::export]
impl Library {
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
}

pub(super) fn group_contains(group: &verso_core::library::groups::Group, index: usize) -> bool {
    group.books.contains(&index) || group.series.iter().any(|series| series.books.contains(&index))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_listing(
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

pub(super) fn build_scope_books(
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
