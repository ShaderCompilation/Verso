//! Contents of one Library tab for the phone's queries.
//!
//! The library worker builds [`Groups`] once per index revision for the Kindle
//! screen. This module composes those groups with the folder hierarchy, user
//! collections, reading states and search cache for one listing request,
//! without changing the cached groups or the Kindle hot path. The Kindle screen
//! takes only its group order from here ([`order_by_book_sort`]).
//!
//! - Groups are listed before loose books (folders first, authors and genres
//!   with nested series sub-folders, and so on).
//! - Authors, Series, Genres and Collections keep independent group sorts;
//!   Status keeps its fixed order. Folders and nested series follow the book
//!   sort. Unknown author and Standalones stay last.
//! - Book sort applies everywhere except inside a series, which stays in
//!   series order.
//! - A media filter leaves out the other kind everywhere, groups it empties
//!   included. Folders and collections with no books at all stay.
//! - A search query is scoped to the current folder or group path (including
//!   nested books) and matches filenames too, like [`SearchCache`].

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::LibraryIndex;
use super::collections::{self, Collections};
use super::format::BookFormat;
use super::groups::{self, Browse, Groups, ReadingStatus};
use super::search::{self, Scope, SearchCache};
use super::sort::{self, Natural, Ranks, Sort};
use crate::store::collections::Collection;

/// The Library tabs a listing can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Books,
    Folders,
    Authors,
    Series,
    Genres,
    Status,
    Collections,
}

impl Tab {
    fn browse(self) -> Option<Browse> {
        match self {
            Self::Authors => Some(Browse::Authors),
            Self::Series => Some(Browse::Series),
            Self::Genres => Some(Browse::Genres),
            Self::Status => Some(Browse::Status),
            Self::Folders => Some(Browse::Folders),
            Self::Books => Some(Browse::Books),
            Self::Collections => None,
        }
    }
}

/// How a view orders its top-level groups (Authors, Series, Genres,
/// Collections). Folders follow the book sort, and Status is fixed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupSort {
    #[default]
    Name,
    RecentlyRead,
    RecentlyAdded,
    MostBooks,
}

/// Which kind of book a listing shows. A readaloud is both, so every filter
/// shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaFilter {
    #[default]
    All,
    Books,
    Audiobooks,
}

impl MediaFilter {
    fn shows(self, book: &super::Book) -> bool {
        self == Self::All
            || book.metadata.has_readaloud
            || (book.format() == Some(BookFormat::Audio)) == (self == Self::Audiobooks)
    }
}

/// One sample book for a group's mosaic or stack preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupCover {
    /// The book's cover key when its art is ready.
    pub cover_key: Option<String>,
    pub title: String,
    /// The cover's thumbnails are square ([`super::covers::square`]).
    pub square: bool,
}

/// One folder, author, series, genre, status or collection group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupSummary {
    pub key: String,
    /// Empty for Unknown author and Standalones, and for Status groups; the
    /// screen words those.
    pub name: String,
    pub book_count: usize,
    /// Up to three sample books for mosaic and stack previews, those whose
    /// file has cover art first.
    pub covers: Vec<GroupCover>,
}

/// One listing request.
pub struct Request<'a> {
    pub tab: Tab,
    /// Folders: the current folder path, or None at the top.
    pub folder: Option<&'a Path>,
    /// Group tabs: the open group key (author, series, genre, status or
    /// collection id), or None at the top.
    pub group: Option<&'a str>,
    /// Authors and Genres: the open series sub-folder key.
    pub series: Option<&'a str>,
    pub query: &'a str,
    /// The single book sort, except inside a series.
    pub sort: Sort,
    /// The current view's group sort; Status and Folders ignore it.
    pub group_sort: GroupSort,
    /// Groups, counts, sample covers and books cover only this kind.
    pub media: MediaFilter,
}

/// The groups and books for one Library view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// Folders or groups of the current path, folded in before books.
    pub groups: Vec<GroupSummary>,
    /// Book positions in the index, already sorted.
    pub books: Vec<usize>,
    /// True when books are in series order rather than the chosen book sort.
    pub series_order: bool,
}

/// Optional human-readable label for a folder root when multiple roots exist.
pub type RootLabel<'a> = &'a dyn Fn(&Path) -> Option<String>;

/// Inputs one listing reads. The caller keeps the index, collections, groups
/// and search cache in step.
pub struct Context<'a> {
    pub index: &'a LibraryIndex,
    pub collections: &'a Collections,
    pub groups: &'a Groups,
    pub user_collections: &'a [Collection],
    /// Book id to place in the opened order, newest first.
    pub ranks: &'a Ranks,
    /// A book position's reading status, used only by the Status tab.
    pub status_of: &'a dyn Fn(usize) -> ReadingStatus,
    /// Optional human-readable label for a folder root when multiple roots exist.
    pub root_label: Option<RootLabel<'a>>,
}

#[derive(Clone, Copy)]
enum GroupOrder {
    Name,
    RecentlyRead,
    RecentlyAdded,
    MostBooks,
}

struct GroupCandidate {
    key: String,
    name: String,
    order: Natural,
    count: usize,
    added: Option<(u64, u32)>,
    read: Option<u32>,
    special_last: bool,
    covers: Vec<GroupCover>,
    /// It has no books of any kind, as one just made.
    empty: bool,
}

/// Whether book `i` is part of a listing: there, and of the filtered kind.
fn shown(index: &LibraryIndex, media: MediaFilter, i: usize) -> bool {
    index.books.get(i).is_some_and(|book| book.available && media.shows(book))
}

fn shown_members(context: &Context<'_>, media: MediaFilter) -> Vec<usize> {
    groups::members(context.collections).into_iter().filter(|&i| shown(context.index, media, i)).collect()
}

fn recent_info(
    books: &[super::Book],
    ranks: &Ranks,
    indices: impl Iterator<Item = usize>,
) -> (usize, Option<(u64, u32)>, Option<u32>) {
    let mut count = 0;
    let mut added = None;
    let mut read = None;
    for i in indices {
        let Some(book) = books.get(i).filter(|book| book.available) else { continue };
        count += 1;
        let stamp = (book.stamp.modified_secs, book.stamp.modified_nanos);
        if added.is_none_or(|newest| stamp > newest) {
            added = Some(stamp);
        }
        if let Some(&rank) = ranks.get(&book.id) {
            read = Some(read.map_or(rank, |best: u32| best.min(rank)));
        }
    }
    (count, added, read)
}

/// How many sample books a group's preview draws.
const PREVIEW_COVERS: usize = 3;

/// A group's preview books: those whose file has cover art first, then the
/// rest, each part in group order. The pick reads only the book's metadata,
/// so a cover still being read, or one that fails later, never moves a jacket
/// the tile already shows.
fn sample_covers(books: &[super::Book], indices: impl Iterator<Item = usize>) -> Vec<GroupCover> {
    let (mut art, mut plain) = (Vec::new(), Vec::new());
    for book in indices.filter_map(|i| books.get(i)).filter(|book| book.available) {
        if book.metadata.cover.is_some() {
            art.push(book);
            if art.len() == PREVIEW_COVERS {
                break;
            }
        } else if plain.len() < PREVIEW_COVERS {
            plain.push(book);
        }
    }
    art.into_iter()
        .chain(plain)
        .take(PREVIEW_COVERS)
        .map(|book| GroupCover {
            cover_key: match &book.cover {
                super::Cover::Ready(key) => Some(key.clone()),
                super::Cover::Pending | super::Cover::Unavailable(_) => None,
            },
            title: book.title(),
            square: super::covers::square(book),
        })
        .collect()
}

fn from_group(
    group: &super::groups::Group,
    index: &LibraryIndex,
    media: MediaFilter,
    ranks: &Ranks,
    special: bool,
) -> GroupCandidate {
    let books = &index.books;
    let indices: Vec<usize> = group.all_books().filter(|&i| shown(index, media, i)).collect();
    let (count, added, read) = recent_info(books, ranks, indices.iter().copied());
    let covers = sample_covers(books, indices.into_iter());
    GroupCandidate {
        key: group.key.clone(),
        name: group.name.clone(),
        order: group.order.clone(),
        count,
        added,
        read,
        special_last: special && group.key.is_empty(),
        covers,
        empty: false,
    }
}

/// Orders `groups`. Under a media filter, those with nothing of that kind are
/// left out, but not those with no books at all: a new folder or collection
/// must show where it was made.
fn sort_groups(mut groups: Vec<GroupCandidate>, order: GroupOrder, media: MediaFilter) -> Vec<GroupSummary> {
    if media != MediaFilter::All {
        groups.retain(|group| group.count > 0 || group.empty);
    }
    groups.sort_by(|a, b| {
        a.special_last
            .cmp(&b.special_last)
            .then_with(|| match order {
                GroupOrder::Name => std::cmp::Ordering::Equal,
                GroupOrder::RecentlyRead => read_key(a.read).cmp(&read_key(b.read)),
                GroupOrder::RecentlyAdded => Reverse(a.added).cmp(&Reverse(b.added)),
                GroupOrder::MostBooks => b.count.cmp(&a.count),
            })
            .then_with(|| a.order.cmp(&b.order))
            .then_with(|| a.key.cmp(&b.key))
    });
    groups
        .into_iter()
        .map(|group| GroupSummary { key: group.key, name: group.name, book_count: group.count, covers: group.covers })
        .collect()
}

/// Orders by place in the opened order, groups with no opened book last.
fn read_key(read: Option<u32>) -> (bool, Option<u32>) {
    (read.is_none(), read)
}

/// Puts the e-reader's group tiles, given in name order, in the order the book
/// sort asks for: by their most recent book in the Recently sorts, otherwise
/// left by name. `of` gives a tile's books and whether it stays last (Unknown
/// author, Standalones).
pub fn order_by_book_sort<T>(
    tiles: &mut [T],
    sort: Sort,
    books: &[super::Book],
    ranks: &Ranks,
    of: impl Fn(&T) -> (&[usize], bool),
) {
    let recent = |tile: &T| {
        let (indices, last) = of(tile);
        let (_, added, read) = recent_info(books, ranks, indices.iter().copied());
        (last, added, read)
    };
    match book_group_order(sort) {
        GroupOrder::RecentlyRead => tiles.sort_by_cached_key(|tile| {
            let (last, _, read) = recent(tile);
            (last, read_key(read))
        }),
        GroupOrder::RecentlyAdded => tiles.sort_by_cached_key(|tile| {
            let (last, added, _) = recent(tile);
            (last, Reverse(added))
        }),
        GroupOrder::Name | GroupOrder::MostBooks => {}
    }
}

fn group_order(group_sort: GroupSort) -> GroupOrder {
    match group_sort {
        GroupSort::Name => GroupOrder::Name,
        GroupSort::RecentlyRead => GroupOrder::RecentlyRead,
        GroupSort::RecentlyAdded => GroupOrder::RecentlyAdded,
        GroupSort::MostBooks => GroupOrder::MostBooks,
    }
}

fn book_group_order(sort: Sort) -> GroupOrder {
    match sort {
        Sort::RecentlyRead => GroupOrder::RecentlyRead,
        Sort::RecentlyAdded => GroupOrder::RecentlyAdded,
        Sort::Title | Sort::Author | Sort::Series => GroupOrder::Name,
    }
}

fn matching(books: &[super::Book], search: &SearchCache, folded: &str, indices: Vec<usize>) -> Vec<usize> {
    if folded.is_empty() {
        return indices;
    }
    indices
        .into_iter()
        .filter(|&i| books.get(i).is_some_and(|book| book.available && search.matches(book, folded, &Scope::All)))
        .collect()
}

fn sorted(books: &[super::Book], mut indices: Vec<usize>, sort: Sort, ranks: &Ranks) -> Vec<usize> {
    sort::order(books, &mut indices, sort, ranks);
    indices
}

fn folder_subtree(collections: &Collections, path: &Path) -> Vec<usize> {
    let mut out = Vec::new();
    let mut pending = vec![path.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Some(node) = collections.folders.get(&current) else { continue };
        out.extend(node.indices.iter().copied());
        pending.extend(node.children.iter().cloned());
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn collection_indices(collection: &Collection, by_id: &HashMap<&str, usize>, books: &[super::Book]) -> Vec<usize> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for id in &collection.books {
        if !seen.insert(id.as_str()) {
            continue;
        }
        if let Some(&i) = by_id.get(id.as_str())
            && books.get(i).is_some_and(|book| book.available)
        {
            out.push(i);
        }
    }
    out
}

/// Each id's first shown book.
fn collections_by_id(index: &LibraryIndex, media: MediaFilter) -> HashMap<&str, usize> {
    let mut by_id = HashMap::new();
    for (i, book) in index.books.iter().enumerate().filter(|(_, book)| book.available && media.shows(book)) {
        by_id.entry(book.id.as_str()).or_insert(i);
    }
    by_id
}

/// Builds the groups and books for one Library view.
pub fn listing(context: &Context<'_>, request: &Request<'_>, search: &mut SearchCache) -> Listing {
    let books = &context.index.books;
    let folded = search::fold(request.query.trim());
    let searching = !folded.is_empty();
    let matched = |indices: Vec<usize>| matching(books, search, &folded, indices);

    match request.tab {
        Tab::Books => {
            let scope = shown_members(context, request.media);
            let indices = matched(scope);
            Listing { books: sorted(books, indices, request.sort, context.ranks), ..Listing::default() }
        }
        Tab::Folders => {
            let single_root = (context.collections.roots.len() == 1)
                .then(|| context.collections.roots.iter().next().expect("one root").clone());
            let current: Option<PathBuf> = match request.folder {
                Some(raw) => {
                    let path = collections::normalize(Path::new(raw));
                    if !context.collections.folders.contains_key(&path) {
                        return Listing::default();
                    }
                    Some(path)
                }
                None => single_root,
            };
            if searching {
                let scope: Vec<usize> = match &current {
                    Some(path) => folder_subtree(context.collections, path)
                        .into_iter()
                        .filter(|&i| shown(context.index, request.media, i))
                        .collect(),
                    None => shown_members(context, request.media),
                };
                return Listing {
                    groups: Vec::new(),
                    books: sorted(books, matched(scope), request.sort, context.ranks),
                    series_order: false,
                };
            }
            let children = context.collections.children(current.as_deref());
            let mut candidates = Vec::with_capacity(children.len());
            for child in children {
                let mut indices = folder_subtree(context.collections, &child);
                let empty = !indices.iter().any(|&i| shown(context.index, MediaFilter::All, i));
                indices.retain(|&i| shown(context.index, request.media, i));
                let (count, added, read) = recent_info(books, context.ranks, indices.iter().copied());
                let covers = sample_covers(books, indices.into_iter());
                let name = if current.is_none() {
                    context
                        .root_label
                        .and_then(|label| label(&child))
                        .filter(|label| !label.is_empty())
                        .unwrap_or_else(|| collections::name(&child))
                } else {
                    collections::name(&child)
                };
                candidates.push(GroupCandidate {
                    key: child.to_string_lossy().into_owned(),
                    order: Natural::new(&name),
                    name,
                    count,
                    added,
                    read,
                    special_last: false,
                    covers,
                    empty,
                });
            }
            let groups = sort_groups(candidates, book_group_order(request.sort), request.media);
            let direct: Vec<usize> = current
                .as_ref()
                .and_then(|path| context.collections.folders.get(path))
                .map(|folder| {
                    folder.indices.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect()
                })
                .unwrap_or_default();
            Listing { groups, books: sorted(books, direct, request.sort, context.ranks), series_order: false }
        }
        Tab::Authors | Tab::Series | Tab::Genres => {
            let tab = request.tab;
            let browse = tab.browse().expect("a grouped tab");
            let Some(group_key) = request.group else {
                if request.series.is_some() {
                    return Listing::default();
                }
                let source = context.groups.view(browse);
                if searching {
                    let scope: Vec<usize> = match tab {
                        Tab::Genres => {
                            let mut seen = HashSet::new();
                            let mut indices = Vec::new();
                            for group in source {
                                for i in group.all_books() {
                                    if shown(context.index, request.media, i) && seen.insert(i) {
                                        indices.push(i);
                                    }
                                }
                            }
                            indices
                        }
                        _ => shown_members(context, request.media),
                    };
                    return Listing {
                        groups: Vec::new(),
                        books: sorted(books, matched(scope), request.sort, context.ranks),
                        series_order: false,
                    };
                }
                let mut candidates = Vec::with_capacity(source.len());
                for group in source {
                    let special = matches!(tab, Tab::Authors | Tab::Series);
                    candidates.push(from_group(group, context.index, request.media, context.ranks, special));
                }
                let groups = sort_groups(candidates, group_order(request.group_sort), request.media);
                return Listing { groups, books: Vec::new(), series_order: false };
            };
            let Some(group) = context.groups.find(browse, group_key, None) else {
                return Listing::default();
            };
            match tab {
                Tab::Series => {
                    if request.series.is_some() {
                        return Listing::default();
                    }
                    let series_order = !group.key.is_empty();
                    let scope: Vec<usize> =
                        group.books.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect();
                    let indices = matched(scope);
                    Listing {
                        groups: Vec::new(),
                        books: if series_order { indices } else { sorted(books, indices, request.sort, context.ranks) },
                        series_order,
                    }
                }
                Tab::Authors | Tab::Genres => {
                    if let Some(series_key) = request.series {
                        let Some(series) = group.series.iter().find(|series| series.key == series_key) else {
                            return Listing::default();
                        };
                        let scope: Vec<usize> =
                            series.books.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect();
                        return Listing { groups: Vec::new(), books: matched(scope), series_order: true };
                    }
                    if searching {
                        let scope: Vec<usize> =
                            group.all_books().filter(|&i| shown(context.index, request.media, i)).collect();
                        return Listing {
                            groups: Vec::new(),
                            books: sorted(books, matched(scope), request.sort, context.ranks),
                            series_order: false,
                        };
                    }
                    let mut candidates = Vec::with_capacity(group.series.len());
                    for series in &group.series {
                        let indices: Vec<usize> =
                            series.books.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect();
                        let (count, added, read) = recent_info(books, context.ranks, indices.iter().copied());
                        let covers = sample_covers(books, indices.into_iter());
                        candidates.push(GroupCandidate {
                            key: series.key.clone(),
                            name: series.name.clone(),
                            order: series.order.clone(),
                            count,
                            added,
                            read,
                            special_last: false,
                            covers,
                            empty: false,
                        });
                    }
                    let groups = sort_groups(candidates, book_group_order(request.sort), request.media);
                    let loose: Vec<usize> =
                        group.books.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect();
                    Listing { groups, books: sorted(books, loose, request.sort, context.ranks), series_order: false }
                }
                _ => unreachable!(),
            }
        }
        Tab::Status => {
            if request.series.is_some() {
                return Listing::default();
            }
            let members = shown_members(context, request.media);
            let Some(key) = request.group else {
                if searching {
                    return Listing {
                        groups: Vec::new(),
                        books: sorted(books, matched(members), request.sort, context.ranks),
                        series_order: false,
                    };
                }
                let status_groups = Groups::status(&members, |i| (context.status_of)(i));
                let groups: Vec<GroupSummary> = status_groups
                    .iter()
                    .map(|group| {
                        let indices: Vec<usize> =
                            group.books.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect();
                        GroupSummary {
                            key: group.key.clone(),
                            name: group.name.clone(),
                            book_count: indices.len(),
                            covers: sample_covers(books, indices.into_iter()),
                        }
                    })
                    .collect();
                return Listing { groups, books: Vec::new(), series_order: false };
            };
            let status_groups = Groups::status(&members, |i| (context.status_of)(i));
            let Some(group) = status_groups.iter().find(|group| group.key == key) else {
                return Listing::default();
            };
            let scope: Vec<usize> =
                group.books.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect();
            let indices = matched(scope);
            Listing {
                groups: Vec::new(),
                books: sorted(books, indices, request.sort, context.ranks),
                series_order: false,
            }
        }
        Tab::Collections => {
            if request.series.is_some() {
                return Listing::default();
            }
            let by_id = collections_by_id(context.index, request.media);
            let Some(key) = request.group else {
                if searching {
                    let mut seen = HashSet::new();
                    let mut scope = Vec::new();
                    for collection in context.user_collections {
                        for i in collection_indices(collection, &by_id, books) {
                            if seen.insert(i) {
                                scope.push(i);
                            }
                        }
                    }
                    return Listing {
                        groups: Vec::new(),
                        books: sorted(books, matched(scope), request.sort, context.ranks),
                        series_order: false,
                    };
                }
                let all = collections_by_id(context.index, MediaFilter::All);
                let mut candidates = Vec::with_capacity(context.user_collections.len());
                for collection in context.user_collections {
                    let indices = collection_indices(collection, &by_id, books);
                    let (count, added, read) = recent_info(books, context.ranks, indices.iter().copied());
                    let covers = sample_covers(books, indices.into_iter());
                    candidates.push(GroupCandidate {
                        key: collection.id.clone(),
                        name: collection.name.clone(),
                        order: Natural::new(&collection.name),
                        count,
                        added,
                        read,
                        special_last: false,
                        covers,
                        empty: collection_indices(collection, &all, books).is_empty(),
                    });
                }
                let groups = sort_groups(candidates, group_order(request.group_sort), request.media);
                return Listing { groups, books: Vec::new(), series_order: false };
            };
            let Some(collection) = context.user_collections.iter().find(|collection| collection.id == key) else {
                return Listing::default();
            };
            let scope = collection_indices(collection, &by_id, books);
            let indices = matched(scope);
            Listing {
                groups: Vec::new(),
                books: sorted(books, indices, request.sort, context.ranks),
                series_order: false,
            }
        }
    }
}

/// Every available book position inside the requested tab/folder/group/series
/// scope, including nested subfolders and nested series. Used by group actions
/// and mixed selection without flattening the visible listing.
pub fn scope_books(context: &Context<'_>, request: &Request<'_>) -> Vec<usize> {
    match request.tab {
        Tab::Books => shown_members(context, request.media),
        Tab::Folders => {
            let single_root = (context.collections.roots.len() == 1)
                .then(|| context.collections.roots.iter().next().expect("one root").clone());
            let current: Option<PathBuf> = match request.folder {
                Some(raw) => {
                    let path = collections::normalize(Path::new(raw));
                    if !context.collections.folders.contains_key(&path) {
                        return Vec::new();
                    }
                    Some(path)
                }
                None => single_root,
            };
            match &current {
                Some(path) => folder_subtree(context.collections, path)
                    .into_iter()
                    .filter(|&i| shown(context.index, request.media, i))
                    .collect(),
                None => shown_members(context, request.media),
            }
        }
        Tab::Authors | Tab::Series | Tab::Genres => {
            let tab = request.tab;
            let browse = tab.browse().expect("a grouped tab");
            let Some(group_key) = request.group else {
                if request.series.is_some() {
                    return Vec::new();
                }
                return match tab {
                    Tab::Genres => {
                        let mut seen = HashSet::new();
                        let mut indices = Vec::new();
                        for group in context.groups.view(browse) {
                            for i in group.all_books() {
                                if shown(context.index, request.media, i) && seen.insert(i) {
                                    indices.push(i);
                                }
                            }
                        }
                        indices
                    }
                    _ => shown_members(context, request.media),
                };
            };
            let Some(group) = context.groups.find(browse, group_key, None) else {
                return Vec::new();
            };
            match tab {
                Tab::Series => {
                    if request.series.is_some() {
                        return Vec::new();
                    }
                    group.books.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect()
                }
                Tab::Authors | Tab::Genres => {
                    if let Some(series_key) = request.series {
                        let Some(series) = group.series.iter().find(|series| series.key == series_key) else {
                            return Vec::new();
                        };
                        series.books.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect()
                    } else {
                        group.all_books().filter(|&i| shown(context.index, request.media, i)).collect()
                    }
                }
                _ => unreachable!(),
            }
        }
        Tab::Status => {
            if request.series.is_some() {
                return Vec::new();
            }
            let members = shown_members(context, request.media);
            let Some(key) = request.group else {
                return members;
            };
            let status_groups = Groups::status(&members, |i| (context.status_of)(i));
            let Some(group) = status_groups.iter().find(|group| group.key == key) else {
                return Vec::new();
            };
            group.books.iter().copied().filter(|&i| shown(context.index, request.media, i)).collect()
        }
        Tab::Collections => {
            if request.series.is_some() {
                return Vec::new();
            }
            let by_id = collections_by_id(context.index, request.media);
            let Some(key) = request.group else {
                let mut seen = HashSet::new();
                let mut scope = Vec::new();
                for collection in context.user_collections {
                    for i in collection_indices(collection, &by_id, &context.index.books) {
                        if seen.insert(i) {
                            scope.push(i);
                        }
                    }
                }
                return scope;
            };
            let Some(collection) = context.user_collections.iter().find(|collection| collection.id == key) else {
                return Vec::new();
            };
            collection_indices(collection, &by_id, &context.index.books)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::testing::native;
    use crate::library::selection_tests::book as template;
    use crate::library::{Book, LibraryIndex, Metadata, Stamp};
    use crate::store::BookState;
    use std::path::{Path, PathBuf};

    #[allow(clippy::too_many_arguments)]
    fn book(
        i: usize,
        path: &str,
        title: &str,
        author: &str,
        series: &str,
        number: &str,
        subjects: &[&str],
        modified: u64,
    ) -> Book {
        let mut book = template(i);
        book.path = path.into();
        book.metadata = Metadata {
            title: title.into(),
            authors: author.into(),
            series: series.into(),
            series_index: number.into(),
            subjects: subjects.iter().map(|s| (*s).to_owned()).collect(),
            ..Default::default()
        };
        book.stamp = Stamp { modified_secs: modified, ..Default::default() };
        book
    }

    fn collection(id: &str, name: &str, books: &[usize]) -> Collection {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "name": name,
            "books": books.iter().map(|i| i.to_string()).collect::<Vec<_>>(),
        }))
        .unwrap()
    }

    #[allow(clippy::too_many_arguments)]
    fn run(
        index: &LibraryIndex,
        users: &[Collection],
        ranks: &Ranks,
        statuses: &[ReadingStatus],
        tab: Tab,
        folder: Option<&Path>,
        group: Option<&str>,
        series: Option<&str>,
        query: &str,
        sort: Sort,
        group_sort: GroupSort,
    ) -> Listing {
        let roots = [PathBuf::from("/books")];
        let collections = Collections::from_index(index, &roots, None);
        let groups = Groups::build(index, &collections);
        let status_of = |i: usize| statuses.get(i).copied().unwrap_or(ReadingStatus::Unread);
        let mut search = SearchCache::default();
        search.sync(index);
        let context = Context {
            index,
            collections: &collections,
            groups: &groups,
            user_collections: users,
            ranks,
            status_of: &status_of,
            root_label: None,
        };
        let request = Request { tab, folder, group, series, query, sort, group_sort, media: MediaFilter::All };
        listing(&context, &request, &mut search)
    }

    fn keys(listing: &Listing) -> Vec<&str> {
        listing.groups.iter().map(|group| group.key.as_str()).collect()
    }

    fn group_names(listing: &Listing) -> Vec<&str> {
        listing.groups.iter().map(|group| group.name.as_str()).collect()
    }

    fn counts(listing: &Listing) -> Vec<usize> {
        listing.groups.iter().map(|group| group.book_count).collect()
    }

    fn ids<'a>(index: &'a LibraryIndex, listing: &Listing) -> Vec<&'a str> {
        listing.books.iter().map(|&i| index.books[i].id.as_str()).collect()
    }

    fn rank(pairs: &[(&str, u32)]) -> Ranks {
        pairs.iter().map(|(id, r)| ((*id).to_owned(), *r)).collect()
    }

    #[test]
    fn author_surnames_order_names_and_special_groups_stay_last() {
        let index = LibraryIndex {
            books: vec![
                book(0, "/books/0.epub", "Earthsea", "Ursula K. Le Guin", "", "", &[], 10),
                book(1, "/books/1.epub", "Mort", "Terry Pratchett", "", "", &[], 20),
                book(2, "/books/2.epub", "Mistborn", "Brandon Sanderson", "", "", &[], 30),
                book(3, "/books/3.epub", "Anon One", "", "", "", &[], 100),
                book(4, "/books/4.epub", "Anon Two", "", "", "", &[], 110),
                book(5, "/books/5.epub", "Anon Three", "", "", "", &[], 120),
            ],
            ..Default::default()
        };
        let ranks = rank(&[("3", 0), ("1", 1), ("0", 2)]);
        let statuses: [ReadingStatus; 0] = [];
        let listing = |group_sort| {
            run(&index, &[], &ranks, &statuses, Tab::Authors, None, None, None, "", Sort::Title, group_sort)
        };
        assert_eq!(
            group_names(&listing(GroupSort::Name)),
            ["Ursula K. Le Guin", "Terry Pratchett", "Brandon Sanderson", ""]
        );
        assert_eq!(counts(&listing(GroupSort::Name)), [1, 1, 1, 3]);
        for group_sort in [GroupSort::RecentlyRead, GroupSort::RecentlyAdded, GroupSort::MostBooks] {
            let listing = listing(group_sort);
            assert_eq!(listing.groups.last().unwrap().key, "", "Unknown author stays last: {group_sort:?}");
        }
        let recent = listing(GroupSort::RecentlyRead);
        assert_eq!(
            group_names(&recent),
            ["Terry Pratchett", "Ursula K. Le Guin", "Brandon Sanderson", ""],
            "groups are as recent as their most recent book"
        );
        let added = listing(GroupSort::RecentlyAdded);
        assert_eq!(group_names(&added), ["Brandon Sanderson", "Terry Pratchett", "Ursula K. Le Guin", ""]);
        let most = listing(GroupSort::MostBooks);
        assert_eq!(most.groups.last().unwrap().key, "", "Unknown author stays last even when it has the most books");
    }

    #[test]
    fn series_keep_series_order_and_standalones_stay_last() {
        let index = LibraryIndex {
            books: vec![
                book(0, "/books/0.epub", "Saga Two", "A", "Saga", "2", &[], 10),
                book(1, "/books/1.epub", "Saga One", "A", "Saga", "1", &[], 5),
                book(2, "/books/2.epub", "Other One", "B", "Other", "1", &[], 20),
                book(3, "/books/3.epub", "Standalone Z", "C", "", "", &[], 100),
                book(4, "/books/4.epub", "Standalone A", "D", "", "", &[], 110),
            ],
            ..Default::default()
        };
        let ranks = Ranks::new();
        let statuses: [ReadingStatus; 0] = [];
        let listing = |group_sort, group, sort| {
            run(&index, &[], &ranks, &statuses, Tab::Series, None, group, None, "", sort, group_sort)
        };
        let top = listing(GroupSort::Name, None, Sort::Title);
        assert_eq!(group_names(&top), ["Other", "Saga", ""]);
        assert_eq!(keys(&top), ["other", "saga", ""]);
        let most = listing(GroupSort::MostBooks, None, Sort::Title);
        assert_eq!(group_names(&most), ["Saga", "Other", ""]);
        assert_eq!(counts(&most), [2, 1, 2]);
        let added = listing(GroupSort::RecentlyAdded, None, Sort::Title);
        assert_eq!(group_names(&added), ["Other", "Saga", ""], "Standalones stay last despite the newest book");
        assert_eq!(keys(&added).last(), Some(&""));

        let saga = listing(GroupSort::Name, Some("saga"), Sort::Title);
        assert_eq!(ids(&index, &saga), ["1", "0"], "series order wins over the book sort");
        assert!(saga.series_order);
        let saga_recent = listing(GroupSort::Name, Some("saga"), Sort::RecentlyAdded);
        assert_eq!(ids(&index, &saga_recent), ["1", "0"]);
        let standalones = listing(GroupSort::Name, Some(""), Sort::Title);
        assert_eq!(ids(&index, &standalones), ["4", "3"], "Standalones use the book sort");
        assert!(!standalones.series_order);
    }

    #[test]
    fn group_counts_and_recency_include_nested_series_and_collections() {
        let mut index = LibraryIndex {
            books: vec![
                book(0, "/books/0.epub", "Ancillary Justice", "Ann Leckie", "Imperial Radch", "1", &[], 10),
                book(1, "/books/1.epub", "Ancillary Sword", "Ann Leckie", "Imperial Radch", "2", &[], 20),
                book(2, "/books/2.epub", "Provenance", "Ann Leckie", "", "", &[], 30),
                book(3, "/books/3.epub", "Consider Phlebas", "Iain Banks", "", "", &[], 40),
                book(4, "/books/4.epub", "Player of Games", "Iain Banks", "", "", &[], 50),
                book(5, "/books/5.epub", "Unavailable", "Iain Banks", "", "", &[], 60),
            ],
            ..Default::default()
        };
        index.books[5].available = false;
        let ranks = rank(&[("0", 0), ("4", 1)]);
        let statuses: [ReadingStatus; 0] = [];
        let listing = |group_sort, group| {
            run(&index, &[], &ranks, &statuses, Tab::Authors, None, group, None, "", Sort::Title, group_sort)
        };
        let name = listing(GroupSort::Name, None);
        assert_eq!(group_names(&name), ["Iain Banks", "Ann Leckie"]);
        assert_eq!(counts(&name), [2, 3], "an author counts nested series books");
        let most = listing(GroupSort::MostBooks, None);
        assert_eq!(most.groups[0].name, "Ann Leckie");
        let added = listing(GroupSort::RecentlyAdded, None);
        assert_eq!(added.groups[0].name, "Iain Banks");
        let recent = listing(GroupSort::RecentlyRead, None);
        assert_eq!(recent.groups[0].name, "Ann Leckie");

        let inside = listing(GroupSort::Name, Some("ann leckie"));
        assert_eq!(group_names(&inside), ["Imperial Radch"]);
        assert_eq!(counts(&inside), [2], "a nested series group counts its books");
        assert_eq!(ids(&index, &inside), ["2"], "loose books stay beside nested series groups");
        let author_series_key = inside.groups[0].key.clone();
        let series = run(
            &index,
            &[],
            &ranks,
            &statuses,
            Tab::Authors,
            None,
            Some("ann leckie"),
            Some(&author_series_key),
            "",
            Sort::Title,
            GroupSort::Name,
        );
        assert_eq!(ids(&index, &series), ["0", "1"]);
        assert!(series.series_order);

        let users = [
            collection("fav", "Favorites", &[0, 1, 2, 5]),
            collection("empty", "Empty", &[]),
            collection("latest", "Latest", &[4]),
        ];
        let col = |group_sort, group, sort| {
            run(&index, &users, &ranks, &statuses, Tab::Collections, None, group, None, "", sort, group_sort)
        };
        let by_name = col(GroupSort::Name, None, Sort::Title);
        assert_eq!(keys(&by_name), ["empty", "fav", "latest"]);
        assert_eq!(group_names(&by_name), ["Empty", "Favorites", "Latest"]);
        assert_eq!(counts(&by_name), [0, 3, 1], "collections count available members only");
        let by_most = col(GroupSort::MostBooks, None, Sort::Title);
        assert_eq!(keys(&by_most), ["fav", "latest", "empty"]);
        let by_added = col(GroupSort::RecentlyAdded, None, Sort::Title);
        assert_eq!(keys(&by_added), ["latest", "fav", "empty"], "empty collections are last for recent sorts");
        let fav = col(GroupSort::Name, Some("fav"), Sort::Title);
        assert_eq!(ids(&index, &fav), ["0", "1", "2"]);
        let recent_fav = col(GroupSort::Name, Some("fav"), Sort::RecentlyAdded);
        assert_eq!(ids(&index, &recent_fav), ["2", "1", "0"]);
    }

    #[test]
    fn folders_come_first_with_recursive_counts_and_scoped_search() {
        let index = LibraryIndex {
            books: vec![
                book(0, "/books/Root.epub", "Root", "A", "", "", &[], 5),
                book(1, "/books/Fiction/Book.epub", "Fiction Book", "A", "", "", &[], 10),
                book(2, "/books/Fiction/Science fiction/Dune.epub", "Hidden Title", "B", "", "", &[], 100),
                book(3, "/books/Fiction/Science fiction/Other.epub", "Other", "B", "", "", &[], 50),
                book(4, "/books/Other/Other.epub", "Elsewhere", "C", "", "", &[], 60),
            ],
            empty_folders: vec!["/books/Empty".into()],
            ..Default::default()
        };
        let ranks = Ranks::new();
        let statuses: [ReadingStatus; 0] = [];
        let at = |folder: Option<&Path>, query: &str, sort| {
            run(&index, &[], &ranks, &statuses, Tab::Folders, folder, None, None, query, sort, GroupSort::Name)
        };
        let top = at(None, "", Sort::Title);
        assert_eq!(group_names(&top), ["Empty", "Fiction", "Other"], "folders list first, in name order");
        assert_eq!(counts(&top), [0, 3, 1], "folder counts include nested books");
        assert_eq!(ids(&index, &top), ["0"], "loose books follow folders");

        let recent = at(None, "", Sort::RecentlyAdded);
        assert_eq!(group_names(&recent), ["Fiction", "Other", "Empty"], "Recent sorts reorder folders, empty last");

        let fiction = at(Some(Path::new("/books/Fiction")), "", Sort::Title);
        assert_eq!(group_names(&fiction), ["Science fiction"]);
        assert_eq!(fiction.groups[0].key, native("/books/Fiction/Science fiction"));
        assert_eq!(ids(&index, &fiction), ["1"]);

        let found = at(Some(Path::new("/books/Fiction")), "dune", Sort::Title);
        assert_eq!(ids(&index, &found), ["2"], "search matches filenames recursively inside the folder");
        let outside = at(Some(Path::new("/books/Other")), "dune", Sort::Title);
        assert!(outside.books.is_empty(), "search stays scoped to the folder");
        let deep = at(Some(Path::new("/books/Fiction")), "other.epub", Sort::Title);
        assert_eq!(ids(&index, &deep), ["3"]);
        let missing = run(
            &index,
            &[],
            &ranks,
            &statuses,
            Tab::Folders,
            Some(Path::new("/books/Missing")),
            None,
            None,
            "",
            Sort::Title,
            GroupSort::Name,
        );
        assert!(missing.groups.is_empty());
    }

    #[test]
    fn genres_hold_multiple_genres_and_nest_series_per_genre() {
        let index = LibraryIndex {
            books: vec![
                book(0, "/books/0.epub", "Both One", "A", "Shared", "1", &["Fantasy", "Horror"], 10),
                book(1, "/books/1.epub", "Both Two", "B", "Shared", "2", &["Fantasy", "Horror"], 20),
                book(2, "/books/2.epub", "Fantasy Only", "C", "", "", &["Fantasy"], 30),
                book(3, "/books/3.epub", "Horror Only", "D", "", "", &["Horror"], 40),
                book(4, "/books/4.epub", "Poetry Only", "E", "", "", &["Poetry"], 50),
            ],
            ..Default::default()
        };
        let ranks = Ranks::new();
        let statuses: [ReadingStatus; 0] = [];
        let top = run(&index, &[], &ranks, &statuses, Tab::Genres, None, None, None, "", Sort::Title, GroupSort::Name);
        assert_eq!(group_names(&top), ["Fantasy", "Horror"]);
        assert_eq!(counts(&top), [3, 3], "a book with several genres counts in each");
        assert!(!keys(&top).contains(&"poetry"), "one-book genres stay hidden");

        let fantasy = run(
            &index,
            &[],
            &ranks,
            &statuses,
            Tab::Genres,
            None,
            Some("fantasy"),
            None,
            "",
            Sort::Title,
            GroupSort::Name,
        );
        assert_eq!(group_names(&fantasy), ["Shared"]);
        assert_eq!(counts(&fantasy), [2]);
        assert_eq!(ids(&index, &fantasy), ["2"]);
        let series = run(
            &index,
            &[],
            &ranks,
            &statuses,
            Tab::Genres,
            None,
            Some("fantasy"),
            Some("shared"),
            "",
            Sort::Title,
            GroupSort::Name,
        );
        assert_eq!(ids(&index, &series), ["0", "1"]);
        assert!(series.series_order);
        let horror = run(
            &index,
            &[],
            &ranks,
            &statuses,
            Tab::Genres,
            None,
            Some("horror"),
            None,
            "",
            Sort::Title,
            GroupSort::Name,
        );
        assert_eq!(ids(&index, &horror), ["3"]);
        assert_eq!(horror.groups.len(), 1);
    }

    #[test]
    fn scoped_search_matches_filenames_everywhere() {
        let index = LibraryIndex {
            books: vec![
                book(
                    0,
                    "/books/Fiction/Secret Harbor.epub",
                    "Hidden Treasure",
                    "Ann Leckie",
                    "Saga",
                    "1",
                    &["Fantasy"],
                    10,
                ),
                book(1, "/books/Fiction/Other.epub", "Secret Story", "Iain Banks", "", "", &["Fantasy"], 20),
                book(2, "/books/Other/Secret Harbor.epub", "Outside", "Ann Leckie", "Saga", "2", &["Fantasy"], 30),
                book(3, "/books/Fiction/Sub/Deep.epub", "Deep One", "Ann Leckie", "", "", &["Fantasy"], 40),
            ],
            ..Default::default()
        };
        let ranks = Ranks::new();
        let statuses: [ReadingStatus; 0] = [];
        let search = |tab, folder: Option<&Path>, group: Option<&str>, series: Option<&str>, query: &str| {
            run(&index, &[], &ranks, &statuses, tab, folder, group, series, query, Sort::Title, GroupSort::Name)
        };
        assert_eq!(ids(&index, &search(Tab::Books, None, None, None, "secret harbor")), ["0", "2"]);
        assert_eq!(
            ids(&index, &search(Tab::Folders, Some(Path::new("/books/Fiction")), None, None, "secret harbor")),
            ["0"]
        );
        assert_eq!(ids(&index, &search(Tab::Folders, Some(Path::new("/books/Fiction")), None, None, "deep")), ["3"]);
        assert_eq!(
            ids(&index, &search(Tab::Authors, None, Some("ann leckie"), None, "secret harbor")),
            ["0", "2"],
            "author search spans nested loose books and series"
        );
        assert_eq!(ids(&index, &search(Tab::Authors, None, None, None, "secret harbor")), ["0", "2"]);
        assert_eq!(ids(&index, &search(Tab::Genres, None, Some("fantasy"), None, "secret")), ["0", "2", "1"]);
        assert_eq!(ids(&index, &search(Tab::Series, None, Some("saga"), None, "harbor")), ["0", "2"]);
        assert_eq!(ids(&index, &search(Tab::Books, None, None, None, "  ")).len(), 4);
    }

    #[test]
    fn status_groups_keep_their_fixed_order_and_filter_books() {
        let index = LibraryIndex {
            books: vec![
                book(0, "/books/0.epub", "Reading One", "A", "", "", &[], 10),
                book(1, "/books/1.epub", "Unread", "B", "", "", &[], 40),
                book(2, "/books/2.epub", "Finished", "C", "", "", &[], 20),
                book(3, "/books/3.epub", "Abandoned", "D", "", "", &[], 30),
                book(4, "/books/4.epub", "Reading Two", "E", "", "", &[], 50),
            ],
            ..Default::default()
        };
        let ranks = Ranks::new();
        let statuses = [
            ReadingStatus::Reading,
            ReadingStatus::Unread,
            ReadingStatus::Finished,
            ReadingStatus::DidNotFinish,
            ReadingStatus::Reading,
        ];
        let top =
            run(&index, &[], &ranks, &statuses, Tab::Status, None, None, None, "", Sort::Title, GroupSort::MostBooks);
        assert_eq!(keys(&top), ["reading", "unread", "finished", "did-not-finish"]);
        assert_eq!(counts(&top), [2, 1, 1, 1]);
        let reading = run(
            &index,
            &[],
            &ranks,
            &statuses,
            Tab::Status,
            None,
            Some("reading"),
            None,
            "",
            Sort::RecentlyAdded,
            GroupSort::Name,
        );
        assert_eq!(ids(&index, &reading), ["4", "0"]);
        let unknown = run(
            &index,
            &[],
            &ranks,
            &statuses,
            Tab::Status,
            None,
            Some("missing"),
            None,
            "",
            Sort::Title,
            GroupSort::Name,
        );
        assert!(unknown.books.is_empty() && unknown.groups.is_empty());
        let state = BookState { finished: true, ..Default::default() };
        assert_eq!(ReadingStatus::of(&state), ReadingStatus::Finished);
    }

    #[test]
    fn groups_carry_at_most_three_sample_books_for_previews() {
        let mut books = Vec::new();
        for i in 0..6 {
            let mut item = book(
                i,
                &format!("/books/Fiction/{i}.epub"),
                &format!("Book {i}"),
                "Ann Leckie",
                "",
                "",
                &[],
                10 + i as u64,
            );
            item.metadata.cover = Some(format!("images/{i}.jpg"));
            item.cover = if i == 1 {
                crate::library::Cover::Pending
            } else {
                crate::library::Cover::Ready(format!("cover-{i}"))
            };
            books.push(item);
        }
        let index = LibraryIndex { books, ..Default::default() };
        let ranks = Ranks::new();
        let statuses: [ReadingStatus; 0] = [];
        let folders =
            run(&index, &[], &ranks, &statuses, Tab::Folders, None, None, None, "", Sort::Title, GroupSort::Name);
        let fiction = &folders.groups[0];
        assert_eq!(fiction.book_count, 6);
        assert_eq!(fiction.covers.len(), 3, "previews sample three books, not the whole group");
        assert_eq!(fiction.covers.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Book 0", "Book 1", "Book 2"]);
        assert_eq!(fiction.covers[0].cover_key.as_deref(), Some("cover-0"));
        assert_eq!(fiction.covers[1].cover_key, None, "pending art keeps the shared placeholder");
        assert_eq!(fiction.covers[2].cover_key.as_deref(), Some("cover-2"));

        let authors =
            run(&index, &[], &ranks, &statuses, Tab::Authors, None, None, None, "", Sort::Title, GroupSort::Name);
        assert_eq!(authors.groups[0].covers.len(), 3);
        assert_eq!(authors.groups[0].covers[0].title, "Book 0");
    }

    #[test]
    fn preview_covers_pick_books_with_cover_art_first_in_group_order() {
        // Each case: whether each book, in group order, has cover art in its
        // file, and the books a tile picks from that group.
        let cases: &[(&[bool], &[&str])] = &[
            (&[false, true], &["Book 1", "Book 0"]),
            (&[true; 6], &["Book 0", "Book 1", "Book 2"]),
            (&[false, true, false, true, false], &["Book 1", "Book 3", "Book 0"]),
            (&[false, false, false, false], &["Book 0", "Book 1", "Book 2"]),
        ];
        for (art, picked) in cases {
            let mut books = Vec::new();
            for (i, has_art) in art.iter().enumerate() {
                let mut item = book(
                    i,
                    &format!("/books/Fiction/{i}.epub"),
                    &format!("Book {i}"),
                    "Ann Leckie",
                    "",
                    "",
                    &[],
                    10 + i as u64,
                );
                item.cover = crate::library::Cover::Unavailable(format!("cover-{i}-2"));
                if *has_art {
                    item.metadata.cover = Some(format!("images/{i}.jpg"));
                    // Still being read or failed: the pick doesn't move.
                    item.cover = match i % 3 {
                        0 => crate::library::Cover::Pending,
                        1 => crate::library::Cover::Unavailable(format!("cover-{i}-2")),
                        _ => crate::library::Cover::Ready(format!("cover-{i}")),
                    };
                }
                books.push(item);
            }
            let index = LibraryIndex { books, ..Default::default() };
            let ranks = Ranks::new();
            let statuses: [ReadingStatus; 0] = [];
            let folders =
                run(&index, &[], &ranks, &statuses, Tab::Folders, None, None, None, "", Sort::Title, GroupSort::Name);
            let covers = &folders.groups[0].covers;
            let titles: Vec<&str> = covers.iter().map(|c| c.title.as_str()).collect();
            assert_eq!(titles.as_slice(), *picked, "art {art:?}");
            for cover in covers {
                let i: usize = cover.title.strip_prefix("Book ").unwrap().parse().unwrap();
                let ready = matches!(&index.books[i].cover, crate::library::Cover::Ready(_));
                assert_eq!(cover.cover_key.is_some(), ready, "{}", cover.title);
            }
        }
    }

    #[test]
    fn a_media_filter_narrows_every_tab_to_its_kind() {
        let item = |i: usize, path: &str, author: &str, series: &str, subject: &str| {
            let mut item = book(i, path, &format!("Book {i}"), author, series, "1", &[subject], 10 + i as u64);
            item.metadata.cover = Some("cover.jpg".into());
            item
        };
        let mut books = vec![
            item(0, "/books/Mixed/0.epub", "Ann", "Saga", "Fantasy"),
            item(1, "/books/Mixed/Deep/1", "Ann", "Saga", "Fantasy"),
            item(2, "/books/Text/2.epub", "Ben", "Prose", "History"),
            item(3, "/books/Sound/3", "Cat", "Radio", "History"),
            item(4, "/books/Told/4.epub", "Dee", "", "Fantasy"),
        ];
        for i in [1, 3] {
            books[i].audio = Some(Default::default());
        }
        books[4].metadata.has_readaloud = true;
        let index = LibraryIndex { books, empty_folders: vec!["/books/Empty".into()], ..Default::default() };
        let collections = Collections::from_index(&index, &[PathBuf::from("/books")], None);
        let groups = Groups::build(&index, &collections);
        let users =
            [collection("some", "Some", &[0, 1]), collection("text", "Text", &[2]), collection("none", "", &[])];
        let ranks = Ranks::new();
        // Only the text book is finished.
        let status_of = |i: usize| if i == 2 { ReadingStatus::Finished } else { ReadingStatus::Unread };
        let context = Context {
            index: &index,
            collections: &collections,
            groups: &groups,
            user_collections: &users,
            ranks: &ranks,
            status_of: &status_of,
            root_label: None,
        };
        let mut search = SearchCache::default();
        search.sync(&index);
        let mut ask = |media, tab, group, query| {
            let request = Request {
                tab,
                folder: None,
                group,
                series: None,
                query,
                sort: Sort::Title,
                group_sort: GroupSort::Name,
                media,
            };
            let found = listing(&context, &request, &mut search);
            let mut scope = scope_books(&context, &request);
            scope.sort_unstable();
            (found, scope)
        };
        let tabs = [Tab::Books, Tab::Folders, Tab::Authors, Tab::Series, Tab::Genres, Tab::Status, Tab::Collections];
        // A filter, each tab's group counts, and the books it keeps.
        type Case = (MediaFilter, [&'static [usize]; 7], &'static [usize]);
        let cases: [Case; 3] = [
            (
                MediaFilter::All,
                [&[], &[0, 2, 1, 1, 1], &[2, 1, 1, 1], &[1, 1, 2, 1], &[3, 2], &[4, 1], &[0, 2, 1]],
                &[0, 1, 2, 3, 4],
            ),
            (
                MediaFilter::Books,
                [&[], &[0, 1, 1, 1], &[1, 1, 1], &[1, 1, 1], &[2, 1], &[2, 1], &[0, 1, 1]],
                &[0, 2, 4],
            ),
            (MediaFilter::Audiobooks, [&[], &[0, 1, 1, 1], &[1, 1, 1], &[1, 1, 1], &[2, 1], &[3], &[0, 1]], &[1, 3, 4]),
        ];
        for (media, per_tab, members) in cases {
            for (tab, expected) in tabs.into_iter().zip(per_tab) {
                let (top, scope) = ask(media, tab, None, "");
                assert_eq!(counts(&top), expected, "{media:?} {tab:?}");
                for group in &top.groups {
                    let sampled = group.book_count.min(PREVIEW_COVERS);
                    assert_eq!(group.covers.len(), sampled, "{media:?} {tab:?} {}", group.key);
                }
                // A tab's scope and search hold what its groups count.
                let in_scope: &[usize] = match (tab, media) {
                    (Tab::Collections, MediaFilter::All) => &[0, 1, 2],
                    (Tab::Collections, MediaFilter::Books) => &[0, 2],
                    (Tab::Collections, MediaFilter::Audiobooks) => &[1],
                    _ => members,
                };
                assert_eq!(scope, in_scope, "{media:?} {tab:?}");
                let (mut found, _) = ask(media, tab, None, "book");
                found.books.sort_unstable();
                assert_eq!(found.books, in_scope, "{media:?} {tab:?} search");
            }
        }
        // Inside a group, its books and nested series are narrowed too.
        let (ann, scope) = ask(MediaFilter::Audiobooks, Tab::Authors, Some("ann"), "");
        assert_eq!((counts(&ann), scope), (vec![1], vec![1]));
        assert_eq!(
            (ann.groups[0].covers[0].title.as_str(), ann.groups[0].covers[0].square),
            ("Book 1", cfg!(feature = "audio"))
        );
        let (saga, _) = ask(MediaFilter::Books, Tab::Series, Some("saga"), "");
        assert_eq!(saga.books, [0]);
    }

    #[test]
    fn scope_books_collects_nested_folders_and_series_across_tabs() {
        let index = LibraryIndex {
            books: vec![
                book(
                    0,
                    "/books/Fiction/SciFi/dune.epub",
                    "Dune",
                    "Frank Herbert",
                    "Dune",
                    "1",
                    &["Science fiction"],
                    10,
                ),
                book(
                    1,
                    "/books/Fiction/SciFi/messiah.epub",
                    "Dune Messiah",
                    "Frank Herbert",
                    "Dune",
                    "2",
                    &["Science fiction"],
                    20,
                ),
                book(
                    2,
                    "/books/Fiction/standalone.epub",
                    "The Dosadi Experiment",
                    "Frank Herbert",
                    "",
                    "",
                    &["Science fiction"],
                    30,
                ),
                book(3, "/books/Classics/odyssey.epub", "The Odyssey", "Homer", "", "", &["Classics"], 40),
            ],
            ..Default::default()
        };
        let collections = Collections::from_index(&index, &[PathBuf::from("/books")], None);
        let groups = Groups::build(&index, &collections);
        let user_collections = vec![collection("fav", "Favorites", &[0, 3])];
        let ranks = Ranks::new();
        let statuses =
            [ReadingStatus::Reading, ReadingStatus::Finished, ReadingStatus::Unread, ReadingStatus::DidNotFinish];
        let status_of = |i: usize| statuses[i];
        let context = Context {
            index: &index,
            collections: &collections,
            groups: &groups,
            user_collections: &user_collections,
            ranks: &ranks,
            status_of: &status_of,
            root_label: None,
        };
        let ids = |tab: Tab, folder: Option<&str>, group: Option<&str>, series: Option<&str>| {
            let mut found = scope_books(
                &context,
                &Request {
                    tab,
                    folder: folder.map(Path::new),
                    group,
                    series,
                    query: "",
                    sort: Sort::Title,
                    group_sort: GroupSort::Name,
                    media: MediaFilter::All,
                },
            );
            found.sort_unstable();
            found
        };

        assert_eq!(ids(Tab::Folders, Some("/books/Fiction"), None, None), vec![0, 1, 2]);
        assert_eq!(ids(Tab::Folders, Some("/books/Fiction/SciFi"), None, None), vec![0, 1]);
        assert_eq!(ids(Tab::Authors, None, Some("frank herbert"), None), vec![0, 1, 2]);
        assert_eq!(ids(Tab::Authors, None, Some("frank herbert"), Some("dune")), vec![0, 1]);
        assert_eq!(ids(Tab::Series, None, Some("dune"), None), vec![0, 1]);
        assert_eq!(ids(Tab::Genres, None, Some("science fiction"), None), vec![0, 1, 2]);
        assert_eq!(ids(Tab::Status, None, Some("finished"), None), vec![1]);
        assert_eq!(ids(Tab::Collections, None, Some("fav"), None), vec![0, 3]);
    }

    #[test]
    fn searching_omits_groups_and_skips_status_lookup_at_top_level() {
        let index = LibraryIndex {
            books: vec![
                book(0, "/books/SciFi/dune.epub", "Dune", "Frank Herbert", "Dune", "1", &["Sci-Fi"], 10),
                book(1, "/books/SciFi/messiah.epub", "Dune Messiah", "Frank Herbert", "Dune", "2", &["Sci-Fi"], 20),
                book(2, "/books/plain.epub", "Dune Notes", "Other", "", "", &[], 30),
            ],
            ..Default::default()
        };
        let collections = Collections::from_index(&index, &[PathBuf::from("/books")], None);
        let groups = Groups::build(&index, &collections);
        let user_collections = vec![collection("c1", "Favorites", &[0])];
        let ranks = Ranks::new();
        let mut search = SearchCache::default();
        search.sync(&index);

        let panic_status = |_: usize| -> ReadingStatus {
            panic!("top-level Status search should not call status_of");
        };
        let context = Context {
            index: &index,
            collections: &collections,
            groups: &groups,
            user_collections: &user_collections,
            ranks: &ranks,
            status_of: &panic_status,
            root_label: None,
        };

        let cases = [
            (Tab::Folders, None, None, vec!["0", "1", "2"]),
            (Tab::Folders, Some("/books/SciFi"), None, vec!["0", "1"]),
            (Tab::Authors, None, None, vec!["0", "1", "2"]),
            (Tab::Authors, None, Some("frank herbert"), vec!["0", "1"]),
            (Tab::Series, None, None, vec!["0", "1", "2"]),
            (Tab::Genres, None, None, vec!["0", "1"]),
            (Tab::Status, None, None, vec!["0", "1", "2"]),
            (Tab::Collections, None, None, vec!["0"]),
        ];
        for (tab, folder, group, expected) in cases {
            let result = listing(
                &context,
                &Request {
                    tab,
                    folder: folder.map(Path::new),
                    group,
                    series: None,
                    query: "dune",
                    sort: Sort::Title,
                    group_sort: GroupSort::Name,
                    media: MediaFilter::All,
                },
                &mut search,
            );
            assert!(result.groups.is_empty(), "groups should be omitted when searching in {tab:?}");
            assert_eq!(ids(&index, &result), expected, "unexpected matches in {tab:?}");
        }
    }

    #[test]
    fn folders_multi_root_uses_root_labels_for_display_and_sorting() {
        let index = LibraryIndex {
            books: vec![
                book(0, "/books/local.epub", "Local", "", "", "", &[], 10),
                book(1, "/verso-linked/store/1-ffffffff/alpha.epub", "Alpha", "", "", "", &[], 20),
                book(2, "/verso-linked/store/2-00000000/zeta.epub", "Zeta", "", "", "", &[], 30),
            ],
            ..Default::default()
        };
        let collections = Collections::from_index(&index, &[PathBuf::from("/books")], None);
        let groups = Groups::build(&index, &collections);
        let ranks = Ranks::new();
        let status_of = |_: usize| ReadingStatus::Unread;
        let root_label = |path: &Path| match path.to_str()?.replace('\\', "/").as_str() {
            "/books" => Some("Verso".to_owned()),
            "/verso-linked/store/ffffffff" => Some("Archive".to_owned()),
            "/verso-linked/store/00000000" => Some("Zine Rack".to_owned()),
            _ => None,
        };
        let mut search = SearchCache::default();
        search.sync(&index);
        let context = Context {
            index: &index,
            collections: &collections,
            groups: &groups,
            user_collections: &[],
            ranks: &ranks,
            status_of: &status_of,
            root_label: Some(&root_label),
        };
        let result = listing(
            &context,
            &Request {
                tab: Tab::Folders,
                folder: None,
                group: None,
                series: None,
                query: "",
                sort: Sort::Title,
                group_sort: GroupSort::Name,
                media: MediaFilter::All,
            },
            &mut search,
        );
        assert_eq!(group_names(&result), ["Archive", "Verso", "Zine Rack"]);
        let folders: Vec<_> = keys(&result).into_iter().map(Path::new).collect();
        assert_eq!(folders, ["/verso-linked/store/ffffffff", "/books", "/verso-linked/store/00000000"].map(Path::new));
    }
}
