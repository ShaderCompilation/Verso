//! Puts listed documents into the library, on the import thread.
//!
//! [`Discovery::reconcile`] takes a batch. A new document whose size and date
//! are known joins by name at once and is read later, one book at a time
//! between other jobs ([`Discovery::read_next`]). One that could be a known
//! book's (its old document, or content of the same size) is read first,
//! because only its content tells whether it may keep that book's identity.
//! A stream stays by name until the reader opens and checks its staged copy.
//!
//! Whatever fails is reported by itself. A known book leaves only when a
//! complete listing doesn't have its document.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use verso_core::library::format::TextFiles;
use verso_core::library::intake::{self, Hasher};
use verso_core::library::source;
use verso_core::library::worker::{PROVIDER_TIMEOUTS, Worker};
use verso_core::library::{Book, Cover, LibraryIndex, PathChange};
use verso_core::lock::MutexExt;
use verso_core::store::atomic;

use super::{Directory, LinkFailure, LinkedDocument, LinkedFolder, LinkedListing, Links, Route, invalid};
use crate::import::{self, Unread};
use crate::library::{BookItem, LinkedBookCheck};
use crate::{ImportError, LibraryEvent};

/// Books read since the last save are saved together this often, the first at
/// once: every save writes the whole index.
const SAVE_EVERY: Duration = Duration::from_secs(1);

/// A provider's authority and a document's ID in it.
type Key = (String, String);

pub(crate) struct Discovery {
    pub(super) links: Arc<Links>,
    pub(super) worker: Worker,
    text: TextFiles,
    pub(super) post: Arc<dyn Fn(LibraryEvent) + Send + Sync>,
    /// Documents refused since the app started, so a listing that still has
    /// them doesn't read or show them again.
    refused: HashMap<Key, (LinkedDocument, ImportError)>,
    /// Books added by name, still to be read.
    pub(super) queue: VecDeque<Unfinished>,
    /// Mirror of `queue`'s paths for O(1) duplicate checks.
    pub(super) queued: HashSet<PathBuf>,
    /// Cached available unread `(path -> id)` map for the last index Arc.
    unread_ids: Option<(Arc<LibraryIndex>, HashMap<PathBuf, String>)>,
    pub(super) pending_delete: Option<(u64, super::ops::DeletePlan)>,
    /// The last rename or move, kept for one immediate Undo.
    pub(super) last_file_undo: Option<(u64, super::ops::UndoRecipe)>,
    /// Books read, and ones that turned out not to be books, not yet saved.
    read: Vec<Book>,
    /// Mirror of `read`'s paths so a batch listing doesn't re-queue them before save.
    read_paths: HashSet<PathBuf>,
    gone: Vec<PathBuf>,
    failures: Vec<LinkFailure>,
    saved: Option<Instant>,
    timeouts: usize,
    /// Books were queued and nobody was told yet that none is left.
    reading: bool,
    stops: u64,
}

pub(super) struct Unfinished {
    pub(super) path: PathBuf,
    /// The provider already timed out on it.
    late: bool,
}

/// One document of a batch, however many of the folders list it.
struct Found {
    document: LinkedDocument,
    /// The folders that list it, with its place in each.
    places: Vec<(String, Vec<String>)>,
    complete: bool,
}

/// A document to read before it can join.
struct Candidate {
    key: Key,
    route: Route,
    /// Where its known book is.
    prior: Option<PathBuf>,
    complete: bool,
    order: usize,
}

type Incoming = Vec<(Option<PathBuf>, Book)>;

impl Discovery {
    pub(crate) fn new(
        links: Arc<Links>,
        worker: Worker,
        text: TextFiles,
        post: impl Fn(LibraryEvent) + Send + Sync + 'static,
    ) -> Self {
        let stops = links.stops();
        Self {
            links,
            worker,
            text,
            post: Arc::new(post),
            refused: HashMap::new(),
            queue: VecDeque::new(),
            queued: HashSet::new(),
            unread_ids: None,
            last_file_undo: None,
            pending_delete: None,
            read: Vec::new(),
            read_paths: HashSet::new(),
            gone: Vec::new(),
            failures: Vec::new(),
            saved: None,
            timeouts: 0,
            reading: false,
            stops,
        }
    }

    /// Saves a newly picked folder before its first listing, so every list includes it
    /// even if the app stops before a batch arrives.
    pub(crate) fn add_folder(&self, folder: LinkedFolder) -> Result<(), ImportError> {
        let live = self.links.directory().map_err(invalid)?;
        let mut directory = live.lock_unpoisoned().clone();
        let mut changed = false;
        {
            let folders = &mut Arc::make_mut(&mut directory).folders;
            match folders.iter_mut().find(|existing| existing.uri == folder.uri) {
                Some(existing) if *existing != folder => {
                    *existing = folder;
                    changed = true;
                }
                Some(_) => {}
                None => {
                    folders.push(folder);
                    changed = true;
                }
            }
        }
        if changed {
            Self::persist(&self.links, &directory)?;
        }
        Ok(())
    }

    /// The available linked book that shows the provider document, if any. Runs on the
    /// import thread, which also owns reading `linked.json`.
    pub(crate) fn linked_book_for(&mut self, request_id: u64, authority: &str, document_id: &str) {
        let book = self.links.path_for_document(authority, document_id).and_then(|path| {
            let index = self.worker.current();
            index.books.iter().find(|book| book.available && book.path == path).map(BookItem::from)
        });
        (self.post)(LibraryEvent::LinkedBook { request_id, book });
    }

    /// Checks off the bridge dispatcher whether a linked book can be opened, naming
    /// a folder that lost access or the folders to scan again when its file changed.
    pub(crate) fn check_linked_book(&mut self, request_id: u64, book_id: &str) {
        let index = self.worker.current();
        let check = index
            .books
            .iter()
            .find(|book| book.available && book.id == book_id)
            .filter(|book| source::is_linked(&book.path))
            .map_or(LinkedBookCheck::Open, |book| check_open(&self.links, &book.path));
        (self.post)(LibraryEvent::LinkedCheck { request_id, check });
    }

    /// Goes on reading what the last run only added by name, and retires books whose
    /// routes are gone (for example after an unlink whose index save was interrupted).
    pub(crate) fn resume(&mut self) {
        let Ok(directory) = self.links.directory() else { return };
        let routes = directory.lock_unpoisoned().clone();
        let Ok(index) = self.worker.current_for_edit() else { return };
        let unrouted: Vec<PathBuf> = index
            .books
            .iter()
            .filter(|b| b.available && source::is_linked(&b.path) && !routes.routes.contains_key(&b.path))
            .map(|b| b.path.clone())
            .collect();
        let roots: HashSet<_> = routes.folders.iter().map(|f| self.links.prefix.join(tree_key(&f.uri))).collect();
        let orphaned: Vec<_> = index
            .empty_folders
            .iter()
            .filter(|path| path.starts_with(&self.links.prefix) && !path.ancestors().any(|p| roots.contains(p)))
            .cloned()
            .collect();
        if (!unrouted.is_empty() || !orphaned.is_empty())
            && let Err(error) = Self::save_books_folders(&self.worker, Vec::new(), unrouted, orphaned, Vec::new())
        {
            log::warn!("retiring unrouted linked books: {error}");
            return;
        }
        if routes.routes.is_empty() {
            return;
        }
        let Ok(index) = self.worker.current_for_edit() else { return };
        for book in index.books.iter().filter(|b| unread(b)) {
            if book.path.starts_with(&self.links.prefix) {
                self.read_later(book.path.clone());
            }
        }
    }

    fn read_later(&mut self, path: PathBuf) {
        if self.read_paths.contains(&path) {
            return;
        }
        self.reading = true;
        if self.queued.insert(path.clone()) {
            self.queue.push_back(Unfinished { path, late: false });
        }
    }

    pub(super) fn clear_queue(&mut self) {
        self.queue.clear();
        self.queued.clear();
    }

    pub(super) fn retain_queue(&mut self, mut keep: impl FnMut(&Path) -> bool) {
        let queued = &mut self.queued;
        self.queue.retain(|item| {
            let ok = keep(&item.path);
            if !ok {
                queued.remove(&item.path);
            }
            ok
        });
    }

    pub(super) fn rebuild_queued(&mut self) {
        self.queued.clear();
        self.queued.extend(self.queue.iter().map(|item| item.path.clone()));
    }

    /// Takes the batch `request_id`. `stops` is [`Links::stops`] when it was
    /// sent. With `retry`, documents refused before are read again.
    pub(crate) fn reconcile(&mut self, request_id: u64, listings: Vec<LinkedListing>, retry: bool, stops: u64) {
        let flush_read = listings.iter().any(|l| l.complete)
            || !self.gone.is_empty()
            || self.saved.is_none_or(|at| at.elapsed() >= SAVE_EVERY);
        if flush_read {
            self.save_read();
        }
        self.forget_stopped();
        self.timeouts = 0;
        let taken = self.take(listings, retry, stops);
        // Stopped after this batch was sent: its books stay by name.
        if self.links.stops() != stops {
            self.clear_queue();
        }
        let event = match taken {
            Ok((books, failures, waiting)) => {
                let stopped = self.links.stops() != stops;
                let found = books.len() as u32;
                let unread = self.queue.len() as u64;
                let books = books.iter().map(Into::into).collect();
                LibraryEvent::Linked { request_id, books, failures, waiting, stopped, found, unread }
            }
            Err(error) => LibraryEvent::ImportFailed { request_id, error },
        };
        (self.post)(event);
    }

    /// Unlinks a chosen folder without touching its files. Routes it still shares
    /// with another chosen folder stay; the rest leave the library as tombstones.
    pub(crate) fn unlink(&mut self, request_id: u64, uri: String) {
        self.save_read();
        self.forget_stopped();
        let result = self.take_unlink(&uri);
        match result {
            Ok(()) => {
                if let Ok(directory) = self.links.directory() {
                    let live = directory.lock_unpoisoned().clone();
                    self.retain_queue(|path| live.routes.contains_key(path));
                }
                if self.queue.is_empty() && self.reading {
                    self.save_read();
                }
                (self.post)(LibraryEvent::Unlinked { request_id, error: None });
            }
            Err(error) => (self.post)(LibraryEvent::Unlinked { request_id, error: Some(error) }),
        }
    }

    fn take_unlink(&mut self, uri: &str) -> Result<(), ImportError> {
        let links = self.links.clone();
        let live = links.directory().map_err(invalid)?;
        let mut directory = live.lock_unpoisoned().clone();
        let mut changed = false;
        let mut missing = Vec::new();
        let mut missing_set = HashSet::new();
        {
            let dir = Arc::make_mut(&mut directory);
            if let Some(index) = dir.folders.iter().position(|folder| folder.uri == uri) {
                dir.folders.remove(index);
                changed = true;
            }
            let mut removed = Vec::new();
            for (path, route) in dir.routes.iter_mut() {
                if let Some(index) = route.grants.iter().position(|grant| grant == uri) {
                    route.grants.remove(index);
                    changed = true;
                    if route.grants.is_empty() {
                        removed.push(path.clone());
                    }
                }
            }
            for path in removed {
                dir.routes.remove(&path);
                if missing_set.insert(path.clone()) {
                    missing.push(path);
                }
            }
        }
        let index = self.worker.current_for_edit().map_err(invalid)?;
        for book in &index.books {
            if book.available
                && source::is_linked(&book.path)
                && !directory.routes.contains_key(&book.path)
                && missing_set.insert(book.path.clone())
            {
                missing.push(book.path.clone());
            }
        }
        let tree_root = links.prefix.join(tree_key(uri));
        let empty_remove: Vec<PathBuf> =
            index.empty_folders.iter().filter(|path| path.starts_with(&tree_root)).cloned().collect();
        if changed || !missing.is_empty() || !empty_remove.is_empty() {
            Self::persist(&links, &directory)?;
            // linked.json is saved, so the unlink is done. resume() retires books
            // whose index update was cut short the next time the app starts.
            if let Err(error) = Self::save_books_folders(&self.worker, Vec::new(), missing, empty_remove, Vec::new()) {
                log::warn!("unlinking a folder: linked.json was saved but the library index was not: {error}");
            }
        }
        Ok(())
    }

    fn take(
        &mut self,
        listings: Vec<LinkedListing>,
        retry: bool,
        stops: u64,
    ) -> Result<(Vec<Book>, Vec<LinkFailure>, u32), ImportError> {
        let links = self.links.clone();
        let stopped = || links.stops() != stops;
        let mut directory = links.directory().map_err(invalid)?.lock_unpoisoned().clone();
        let index = self.worker.current_for_edit().map_err(invalid)?;
        let linked = index.books.iter().filter(|b| b.path.starts_with(&links.prefix));
        let books: HashMap<&Path, &Book> = linked.map(|b| (b.path.as_path(), b)).collect();
        // Content that could be a known book's is recognized by its size first.
        let sizes: HashSet<u64> = books.values().filter(|b| !b.fingerprint.is_empty()).map(|b| b.stamp.size).collect();

        let mut failures = Vec::new();
        let mut leaves = HashSet::new();
        let mut roots = HashSet::new();
        for listing in listings.iter().filter(|l| l.complete) {
            let root = links.prefix.join(tree_key(&listing.folder.uri));
            roots.insert(root.clone());
            for parts in &listing.directories {
                if parts.iter().all(|part| intake::is_book_folder(part) && !part.trim().is_empty()) {
                    let mut path = root.clone();
                    path.extend(parts);
                    leaves.insert(path);
                }
            }
        }
        let (found, complete) = gather(listings, &mut directory, &mut failures)?;
        let routed: HashSet<PathBuf> = directory.routes.keys().cloned().collect();
        let routes: HashMap<Key, PathBuf> = directory.routes.iter().map(|(p, r)| (route_key(r), p.clone())).collect();

        let recovering = matches!(
            links.recovery.lock_unpoisoned().as_ref(),
            Some(super::Recovery::Scanning(uri)) if complete.contains(uri)
        );

        let mut accepted = Vec::new();
        let mut named: Incoming = Vec::new();
        let mut candidates = Vec::new();
        for (order, (key, found)) in found.iter().enumerate() {
            let prior = routes.get(key).map(|path| (path.clone(), directory.routes[path].clone()));
            let mut grants = prior.as_ref().map(|(_, route)| route.grants.clone()).unwrap_or_default();
            grants.retain(|uri| !complete.contains(uri) || found.places.iter().any(|(at, _)| at == uri));
            for (uri, _) in &found.places {
                if !grants.contains(uri) {
                    grants.push(uri.clone());
                }
            }
            // One folder shows it for as long as it has it, so overlapping
            // ones don't move it back and forth.
            let mut document = found.document.clone();
            match found.places.iter().find(|(uri, _)| *uri == grants[0]) {
                Some((_, folders)) => document.folders.clone_from(folders),
                None => document.folders = prior.as_ref().map(|(_, r)| r.document.folders.clone()).unwrap_or_default(),
            }
            let tree = tree_key(&grants[0]);
            let book = prior.as_ref().and_then(|(path, _)| books.get(path.as_path()).copied());
            if let Some((path, route)) = &prior {
                if route.grants != grants {
                    routes_mut(&mut directory).get_mut(path).expect("its route").grants.clone_from(&grants);
                }
                let current = book.is_some_and(|b| b.available) && !links.stale.lock_unpoisoned().contains(path);
                // One still to be read takes a new name or place after that.
                if current && book.is_some_and(unread) && document.same_content(&route.document) {
                    self.read_later(path.clone());
                    accepted.push((order, path.clone()));
                    continue;
                }
                if current
                    && document.dated()
                    && document == route.document
                    && source::folder(path).is_some_and(|(root, _)| root == links.tree_root(&tree))
                {
                    if route.previous.is_some() {
                        routes_mut(&mut directory).get_mut(path).expect("its route").previous = None;
                    }
                    accepted.push((order, path.clone()));
                    continue;
                }
            }
            let mut fail = |error| failures.push(failure(key, &document, error));
            if !document.folders.iter().all(|name| intake::is_book_folder(name)) {
                fail(ImportError::InvalidName);
                continue;
            }
            if let Err(error) = import::linked_name(&document.file_name(), document.size, &self.text) {
                fail(error);
                continue;
            }
            if let Some((_, error)) = self.refused.get(key).filter(|(refused, _)| !retry && *refused == document) {
                fail(error.clone());
                continue;
            }
            let previous = match (&prior, book) {
                (Some((path, _)), Some(_)) => Some(path.clone()),
                // The index was never saved with this route: the one before.
                (Some((_, route)), None) => route.previous.clone(),
                (None, _) => None,
            };
            let size = document.size.unwrap_or_default();
            let by_name = previous.is_none() && document.dated() && !sizes.contains(&size);
            let route = Route { authority: key.0.clone(), document, grants, size, previous };
            let prior = prior.map(|(path, _)| path);
            if by_name {
                let path = links.new_path(&mut directory, &route, &tree)?;
                if let Some(prior) = prior {
                    routes_mut(&mut directory).remove(&prior);
                }
                named.push((None, intake::unread_book(&path, route.stamp())));
                routes_mut(&mut directory).insert(path.clone(), route);
                accepted.push((order, path));
            } else {
                candidates.push(Candidate { key: key.clone(), route, prior, complete: found.complete, order });
            }
        }
        if !named.is_empty() {
            let paths: Vec<_> = named.iter().map(|(_, book)| book.path.clone()).collect();
            self.save(&directory, named, Vec::new())?;
            paths.into_iter().for_each(|path| self.read_later(path));
        }

        // Books no listing has any more. They go last and together with what
        // may replace them, or a stop in between would lose them.
        let retired: HashSet<PathBuf> = {
            let lost = |route: &Route| {
                !found.contains_key(&route_key(route)) && route.grants.iter().all(|uri| complete.contains(uri))
            };
            let unlisted = directory.routes.iter().filter(|(_, route)| lost(route)).map(|(path, _)| path.clone());
            // Left by an update that was cut short.
            let unrouted = books.values().filter(|b| b.available && !routed.contains(&b.path));
            unlisted.chain(unrouted.map(|b| b.path.clone())).collect()
        };
        let (mut waiting, mut halted, mut timeouts) = (0, false, 0);
        let (mut ready, mut last): (Incoming, Incoming) = (Vec::new(), Vec::new());
        let mut saved: Option<Instant> = None;
        let mut dropped = Vec::new();
        for Candidate { key, mut route, prior, complete, order } in candidates {
            if stopped() {
                halted = true;
                break;
            }
            let tree = tree_key(&route.grants[0]);
            let path = links.new_path(&mut directory, &route, &tree)?;
            let result = if timeouts >= PROVIDER_TIMEOUTS {
                Err(Unread::Provider(io::ErrorKind::TimedOut.into()))
            } else {
                *links.pending.lock_unpoisoned() = Some((path.clone(), route.clone()));
                let result = import::linked_book(&path, &self.text, &stopped);
                *links.pending.lock_unpoisoned() = None;
                result
            };
            let late = matches!(&result, Err(Unread::Provider(e)) if e.kind() == io::ErrorKind::TimedOut);
            timeouts = if late { timeouts + 1 } else { 0 };
            let book = match result {
                Ok(book) => book,
                Err(Unread::Stream) => {
                    // Listing a stream must never copy it. Keep its route across
                    // repeated listings, even when it has no size or date.
                    if let Some(old) = &prior
                        && directory.routes[old].document == route.document
                        && books.get(old.as_path()).is_some_and(|b| b.available)
                        && !links.stale.lock_unpoisoned().contains(old)
                    {
                        accepted.push((order, old.clone()));
                        continue;
                    }
                    intake::unread_book(&path, route.stamp())
                }
                Err(Unread::Stopped) => {
                    halted = true;
                    break;
                }
                Err(Unread::Provider(error)) => {
                    failures.push(failure(&key, &route.document, invalid(error)));
                    continue;
                }
                Err(Unread::Refused(error)) => {
                    failures.push(self.refuse(key, &route.document, error));
                    // Only a name until now, so there is no known book to keep.
                    if let Some(prior) = prior.filter(|p| books.get(p.as_path()).is_some_and(|b| unread(b))) {
                        routes_mut(&mut directory).remove(&prior);
                        dropped.push(prior);
                    }
                    continue;
                }
            };
            route.size = book.stamp.size;
            let mut undecided = false;
            if route.previous.is_none() {
                let same: Vec<&Book> = books
                    .values()
                    .copied()
                    .filter(|b| b.fingerprint == book.fingerprint && !b.fingerprint.is_empty())
                    .collect();
                if !same.is_empty() && !complete {
                    // A copy, or a known book that moved: the rest tells.
                    waiting += 1;
                    continue;
                }
                undecided = same.iter().any(|b| !b.available || retired.contains(&b.path));
            }
            accepted.push((order, path.clone()));
            let entry = (route.previous.clone(), book);
            if let Some(prior) = &prior {
                routes_mut(&mut directory).remove(prior);
            }
            if undecided {
                // Its route goes with it: nothing may open it before.
                last.push(entry);
                routes_mut(&mut directory).insert(path, route);
                continue;
            }
            ready.push(entry);
            routes_mut(&mut directory).insert(path, route);
            if last.is_empty() && saved.is_none_or(|at| at.elapsed() >= SAVE_EVERY) {
                self.save(&directory, std::mem::take(&mut ready), Vec::new())?;
                saved = Some(Instant::now());
            }
        }
        if halted {
            for (_, book) in &last {
                routes_mut(&mut directory).remove(&book.path);
                accepted.retain(|(_, path)| *path != book.path);
            }
            last.clear();
        }
        // A place can distinguish copies with the same content only when
        // exactly one book left it and exactly one has come back there.
        if !last.is_empty() {
            let place =
                |b: &Book| (b.fingerprint.clone(), source::folder(&b.path), b.path.file_name().map(ToOwned::to_owned));
            let mut places = HashMap::new();
            for b in books.values().filter(|b| !b.available || retired.contains(&b.path)) {
                places.entry(place(b)).and_modify(|old| *old = None).or_insert(Some(&b.path));
            }
            let mut seen = HashSet::new();
            for (_, b) in &last {
                let key = place(b);
                if !seen.insert(key.clone()) {
                    places.remove(&key);
                }
            }
            for (old, b) in &mut last {
                if let Some(Some(path)) = places.get(&place(b)) {
                    *old = Some((*path).clone());
                    routes_mut(&mut directory).get_mut(&b.path).expect("incoming route").previous.clone_from(old);
                }
            }
        }
        let mut missing = Vec::new();
        if !halted {
            let unlisted: Vec<PathBuf> = directory
                .routes
                .iter()
                .filter(|(_, r)| {
                    !found.contains_key(&route_key(r)) && r.grants.iter().any(|uri| complete.contains(uri))
                })
                .map(|(path, _)| path.clone())
                .collect();
            for path in unlisted {
                let routes = routes_mut(&mut directory);
                let grants = &mut routes.get_mut(&path).expect("listed above").grants;
                grants.retain(|uri| !complete.contains(uri));
                if grants.is_empty() {
                    routes.remove(&path);
                }
            }
            // One whose new document couldn't be read is still that book.
            let kept: HashSet<&PathBuf> = directory.routes.values().filter_map(|r| r.previous.as_ref()).collect();
            let gone = |p: &PathBuf| !kept.contains(p) && books.get(p.as_path()).is_some_and(|b| b.available);
            missing = retired.into_iter().filter(gone).collect();
        }
        missing.append(&mut dropped);
        ready.append(&mut last);
        // Covers that failed are tried again with the next change.
        let coverless = books.values().any(|b| b.available && !unread(b) && b.cover == Cover::Pending);
        let changed = **links.directory().map_err(invalid)?.lock_unpoisoned() != *directory;
        let mut remove = Vec::new();
        if halted || stopped() || roots.is_empty() {
            leaves.clear();
        } else {
            // Earlier batches may already have added books. Only leaves without a visible
            // book need a marker. Compare only against the trees that finished walking.
            let current = self.worker.current();
            let replaced: HashSet<_> = missing.iter().chain(ready.iter().filter_map(|(old, _)| old.as_ref())).collect();
            let kept = current.books.iter().filter(|b| b.available && !replaced.contains(&b.path));
            retain_empty(&mut leaves, kept.chain(ready.iter().map(|(_, b)| b)), &[]);
            for marker in &current.empty_folders {
                if !leaves.remove(marker) && marker.ancestors().any(|p| roots.contains(p)) {
                    remove.push(marker.clone());
                }
            }
        }
        if changed || coverless || !ready.is_empty() || !missing.is_empty() || !remove.is_empty() || !leaves.is_empty()
        {
            Self::persist(&links, &directory)?;
            Self::save_books_folders(&self.worker, ready, missing, remove, leaves.into_iter().collect())?;
        }

        let current = self.worker.current();
        let books: HashMap<_, _> = current.books.iter().filter(|b| b.available).map(|b| (&b.path, b)).collect();
        if recovering && !stopped() && !halted && failures.is_empty() && waiting == 0 {
            links.recovery.lock_unpoisoned().take();
        }
        accepted.sort_by_key(|(order, _)| *order);
        Ok((accepted.iter().filter_map(|(_, p)| books.get(p).copied().cloned()).collect(), failures, waiting))
    }

    fn unread_id(&mut self, index: &Arc<LibraryIndex>, path: &Path) -> Option<String> {
        let stale = !matches!(&self.unread_ids, Some((cached, _)) if Arc::ptr_eq(cached, index));
        if stale {
            let map = index
                .books
                .iter()
                .filter(|b| b.available && unread(b))
                .map(|b| (b.path.clone(), b.id.clone()))
                .collect();
            self.unread_ids = Some((index.clone(), map));
        }
        self.unread_ids.as_ref().and_then(|(_, map)| map.get(path).cloned())
    }

    /// Reads one book added by name. Whether there is more to do.
    pub(crate) fn read_next(&mut self) -> bool {
        self.forget_stopped();
        let Some(item) = self.queue.pop_front() else {
            self.save_read();
            return false;
        };
        self.queued.remove(&item.path);
        let route = match self.links.directory() {
            Ok(directory) => directory.lock_unpoisoned().routes.get(&item.path).cloned(),
            Err(_) => None,
        };
        let index = self.worker.current();
        let wanted = self.unread_id(&index, &item.path);
        if let (Some(route), Some(pending_id)) = (route, wanted)
            && !self.links.stale.lock_unpoisoned().contains(&item.path)
        {
            let (links, stops) = (self.links.clone(), self.stops);
            let key = route_key(&route);
            let result = if route.document.dated() {
                import::linked_book_unchecked(&item.path, &self.text, &|| links.stops() != stops, route.size)
            } else {
                import::linked_book(&item.path, &self.text, &|| links.stops() != stops)
            };
            if matches!(&result, Err(Unread::Provider(e)) if e.kind() == io::ErrorKind::StaleNetworkFileHandle) {
                self.links.mark_changed(&item.path);
            }
            let late = matches!(&result, Err(Unread::Provider(e)) if e.kind() == io::ErrorKind::TimedOut);
            self.timeouts = if late { self.timeouts + 1 } else { 0 };
            match result {
                Ok(mut book) => {
                    book.id = pending_id;
                    self.read_paths.insert(book.path.clone());
                    self.read.push(book);
                }
                // It stays by name, for the next listing or start.
                Err(Unread::Stopped | Unread::Stream) => {}
                Err(Unread::Provider(error)) if late => {
                    self.queued.insert(item.path.clone());
                    self.queue.push_back(Unfinished { late: true, ..item });
                    if self.timeouts >= PROVIDER_TIMEOUTS {
                        self.give_up(&error);
                    }
                }
                Err(Unread::Provider(error)) if error.kind() == io::ErrorKind::NotConnected => self.clear_queue(),
                Err(Unread::Provider(error)) => {
                    self.failures.push(failure(&key, &route.document, invalid(error)));
                }
                Err(Unread::Refused(error)) => {
                    let failure = self.refuse(key, &route.document, error);
                    self.failures.push(failure);
                    self.gone.push(item.path);
                }
            }
        }
        if self.queue.is_empty() || self.saved.is_none_or(|at| at.elapsed() >= SAVE_EVERY) {
            self.save_read();
        }
        !self.queue.is_empty()
    }

    /// The provider hangs: what is left stays by name, for the next listing
    /// or start.
    fn give_up(&mut self, error: &io::Error) {
        log::warn!("linked books: {} left unread: {error}", self.queue.len());
        let Ok(directory) = self.links.directory() else { return };
        let directory = directory.lock_unpoisoned().clone();
        self.queued.clear();
        for item in self.queue.drain(..).filter(|item| item.late) {
            if let Some(route) = directory.routes.get(&item.path) {
                self.failures.push(failure(&route_key(route), &route.document, invalid(error)));
            }
        }
    }

    fn refuse(&mut self, key: Key, document: &LinkedDocument, error: ImportError) -> LinkFailure {
        let failure = failure(&key, document, error.clone());
        if document.dated() {
            self.refused.insert(key, (document.clone(), error));
        }
        failure
    }

    fn forget_stopped(&mut self) {
        let stops = self.links.stops();
        if std::mem::replace(&mut self.stops, stops) != stops {
            self.clear_queue();
        }
    }

    /// Saves what [`Self::read_next`] read and says how much is left.
    pub(super) fn save_read(&mut self) {
        let (mut read, mut gone) = (std::mem::take(&mut self.read), std::mem::take(&mut self.gone));
        self.read_paths.clear();
        let failures = std::mem::take(&mut self.failures);
        let ended = self.queue.is_empty() && std::mem::take(&mut self.reading);
        let nothing = read.is_empty() && gone.is_empty();
        if nothing && failures.is_empty() && !ended {
            return;
        }
        let mut error = None;
        if !nothing && let Ok(live) = self.links.directory() {
            let result = if gone.is_empty() {
                // Routes did not change: avoid cloning and comparing the whole directory.
                {
                    let directory = live.lock_unpoisoned();
                    read.retain(|book| directory.routes.contains_key(&book.path));
                }
                if read.is_empty() {
                    Ok(())
                } else {
                    Self::save_books(&self.worker, read.into_iter().map(|book| (None, book)).collect(), Vec::new())
                }
            } else {
                let mut directory = live.lock_unpoisoned().clone();
                read.retain(|book| directory.routes.contains_key(&book.path));
                gone.retain(|path| directory.routes.contains_key(path));
                for path in &gone {
                    routes_mut(&mut directory).remove(path);
                }
                self.save(&directory, read.into_iter().map(|book| (None, book)).collect(), gone)
            };
            if let Err(failure) = result {
                // They are still unread in the index.
                log::warn!("saving linked books: {failure}");
                self.clear_queue();
                error = Some(failure);
            }
        }
        self.saved = (!self.queue.is_empty()).then(Instant::now);
        (self.post)(LibraryEvent::LinkedRead { remaining: self.queue.len() as u64, failures, error });
    }

    /// Writes the routes file when it changed and takes the new directory into use.
    pub(super) fn persist(links: &Links, directory: &Arc<Directory>) -> Result<(), ImportError> {
        let live = links.directory().map_err(invalid)?;
        if **live.lock_unpoisoned() != **directory {
            atomic(&links.file, &**directory).map_err(invalid)?;
            links.stale.lock_unpoisoned().retain(|path| directory.routes.contains_key(path));
            *live.lock_unpoisoned() = directory.clone();
        }
        Ok(())
    }

    /// Saves the routes, then the books that need them.
    fn save(&self, directory: &Arc<Directory>, incoming: Incoming, missing: Vec<PathBuf>) -> Result<(), ImportError> {
        Self::persist(&self.links, directory)?;
        Self::save_books(&self.worker, incoming, missing)
    }

    pub(crate) fn save_books(worker: &Worker, incoming: Incoming, missing: Vec<PathBuf>) -> Result<(), ImportError> {
        Self::save_books_folders(worker, incoming, missing, Vec::new(), Vec::new())
    }

    pub(super) fn save_books_folders(
        worker: &Worker,
        incoming: Incoming,
        missing: Vec<PathBuf>,
        empty_remove: Vec<PathBuf>,
        empty_add: Vec<PathBuf>,
    ) -> Result<(), ImportError> {
        let saved = Arc::new(std::sync::atomic::AtomicBool::new(false));
        worker.apply_sync(vec![PathChange::Linked {
            incoming,
            missing,
            empty_remove,
            empty_add,
            saved: saved.clone(),
        }]);
        if !saved.load(std::sync::atomic::Ordering::Acquire) {
            return Err(invalid("library index was not saved"));
        }
        Ok(())
    }
}

impl Links {
    fn tree_root(&self, tree: &str) -> PathBuf {
        self.prefix.join(tree)
    }

    /// A path of its own for a version of a document. It keeps the name the
    /// engine, the title fallback and the sync key use.
    fn new_path(&self, directory: &mut Arc<Directory>, route: &Route, tree: &str) -> Result<PathBuf, ImportError> {
        let directory = Arc::make_mut(directory);
        directory.next = directory.next.checked_add(1).ok_or_else(|| invalid("linked path limit"))?;
        let mut path = self.prefix.join(source::slot(directory.next, tree));
        path.extend(&route.document.folders);
        path.push(route.document.file_name());
        Ok(path)
    }
}

/// A visible descendant already supplies all its parent folders.
pub(super) fn retain_empty<'a>(
    candidates: &mut HashSet<PathBuf>,
    books: impl Iterator<Item = &'a Book>,
    markers: &[PathBuf],
) {
    let parents: HashSet<_> = candidates.iter().chain(markers).flat_map(|path| path.ancestors().skip(1)).collect();
    let nested: HashSet<_> = candidates.iter().filter(|p| parents.contains(p.as_path())).cloned().collect();
    candidates.retain(|p| !nested.contains(p));
    for book in books {
        if candidates.is_empty() {
            break;
        }
        if let Some((_, folder)) = source::folder(&book.path) {
            for path in folder.ancestors() {
                candidates.remove(path);
            }
        }
    }
}

/// The listed documents, each once, and the folders listed completely.
/// Records the folders in `directory`.
fn gather(
    listings: Vec<LinkedListing>,
    directory: &mut Arc<Directory>,
    failures: &mut Vec<LinkFailure>,
) -> Result<(BTreeMap<Key, Found>, HashSet<String>), ImportError> {
    let mut complete = HashSet::new();
    let mut found: BTreeMap<Key, Found> = BTreeMap::new();
    for LinkedListing { folder, complete: whole, documents, .. } in listings {
        if folder.authority.is_empty() || !folder.uri.starts_with(&format!("content://{}/tree/", folder.authority)) {
            return Err(ImportError::InvalidName);
        }
        if whole {
            complete.insert(folder.uri.clone());
        }
        if !directory.folders.contains(&folder) {
            let folders = &mut Arc::make_mut(directory).folders;
            folders.retain(|f| f.uri != folder.uri);
            folders.push(folder.clone());
        }
        for document in documents {
            let document = document.normalized();
            let key = (folder.authority.clone(), document.id.clone());
            if document.id.is_empty() {
                failures.push(failure(&key, &document, ImportError::InvalidName));
                continue;
            }
            let place = (folder.uri.clone(), document.folders.clone());
            let found = found.entry(key).or_insert_with(|| Found { document, places: Vec::new(), complete: false });
            if !found.places.iter().any(|(uri, _)| *uri == place.0) {
                found.places.push(place);
            }
            found.complete |= whole;
        }
    }
    Ok((found, complete))
}

fn routes_mut(directory: &mut Arc<Directory>) -> &mut BTreeMap<PathBuf, Route> {
    &mut Arc::make_mut(directory).routes
}

fn route_key(route: &Route) -> Key {
    (route.authority.clone(), route.document.id.clone())
}

/// The chosen folder's part of a display path.
pub(super) fn tree_key(uri: &str) -> String {
    let mut hash = Hasher::new();
    hash.update(uri.as_bytes());
    hash.finish()[..8].to_owned()
}

/// Added by name and not read yet.
fn unread(book: &Book) -> bool {
    book.metadata_pending
}

fn failure(key: &Key, document: &LinkedDocument, error: ImportError) -> LinkFailure {
    LinkFailure { authority: key.0.clone(), id: key.1.clone(), name: document.name.clone(), error }
}

/// Whether a linked book opens now, lost its folder's access, or changed since its listing.
fn check_open(links: &Links, path: &Path) -> LinkedBookCheck {
    match source::open(path) {
        Ok(_) => LinkedBookCheck::Open,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => LinkedBookCheck::LostAccess {
            folder: links.folder_for_path(path).or_else(|| links.folders_of(path).into_iter().next()),
        },
        Err(error) if error.kind() == io::ErrorKind::StaleNetworkFileHandle => {
            let mut folders = links.folders_of(path);
            if folders.is_empty()
                && let Some(folder) = links.folder_for_path(path)
            {
                folders.push(folder);
            }
            LinkedBookCheck::Changed { folders }
        }
        Err(_) => LinkedBookCheck::Open,
    }
}
