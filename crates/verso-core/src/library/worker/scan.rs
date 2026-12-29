//! The scan of the library folders: `scan_roots` lists book files with
//! `enumerate` (and the device store's books with `enumerate_store`, shown
//! only once read and readable), reuses entries whose `stamp` is unchanged
//! and returns a `Scan`; `audio_folders` decides which folders are one
//! audiobook; `library::fingerprint` gives each its content identity. The
//! test-only `scan` and `fingerprint_for_test` call them directly.
use super::audio_folders::{self, AudioFolder, Settled};
use super::types::{push_error, working_time};
use super::*;
use crate::disk;
use crate::library::audiobook::{AudioBookMeta, TrackFile, cover_rank, is_sound, total_stamp};
use crate::library::{epub, fingerprint, format};
pub(super) use fingerprint::Cancelled;

pub struct Scan {
    pub index: LibraryIndex,
    pub errors: Vec<String>,
    /// Library folders that don't exist (renamed, moved or deleted). Their
    /// books stay listed like those of any unreadable folder.
    pub missing: Vec<PathBuf>,
    pub metadata_reads: usize,
}
/// The device store's book folder (`CorePaths::store_books`) and whether the
/// library lists its books (`CoreConfig::show_store_books`).
/// The scan takes it from the worker rather than reading the folder itself,
/// so the scan and its tests don't depend on where they run.
#[derive(Clone, Copy, Debug)]
pub struct StoreBooks<'a> {
    pub dir: &'a Path,
    pub shown: bool,
}
impl StoreBooks<'_> {
    pub fn holds(&self, path: &Path) -> bool {
        format::is_store_book_in(path, self.dir)
    }
}

/// What the store folder held, for the log: a tester's report then says
/// whether their store keeps its books where and as Verso expects.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct StoreListing {
    /// The folder is there and was read.
    pub present: bool,
    pub books: usize,
    /// Skipped: subfolders, and files not named like store books (or
    /// symlinks). Dotfiles aren't counted.
    pub folders: usize,
    pub others: usize,
}

/// The store books `index` hides because they're DRM-protected, for
/// the app's settings to say: none while store books aren't shown. Missing
/// ones aren't kept (see `scan_roots`), so these are the ones on the device.
pub(super) fn hidden_store_books(index: &LibraryIndex, store_books: Option<StoreBooks<'_>>) -> usize {
    let Some(store) = store_books.filter(|s| s.shown) else { return 0 };
    index.books.iter().filter(|b| b.drm_protected && store.holds(&b.path)).count()
}

pub fn stamp(meta: &std::fs::Metadata) -> Result<Stamp> {
    let modified = meta.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default();
    Ok(Stamp { size: meta.len(), modified_secs: modified.as_secs(), modified_nanos: modified.subsec_nanos() })
}
#[cfg(any(test, feature = "test-support"))]
pub fn fingerprint_for_test(path: &Path) -> Result<String> {
    fingerprint(path, &[], &|| false)
}

/// The fingerprint of the book file at `path`; `stored` are the library's books.
pub(super) fn fingerprint(path: &Path, stored: &[Book], cancelled: &impl Fn() -> bool) -> Result<String> {
    fingerprint::of_file(path, BookFormat::from_path(path), stored, cancelled)
}
pub(super) fn fingerprint_status(path: &Path, result: Result<String>, errors: &mut Vec<String>) -> (String, bool) {
    match result {
        Ok(fingerprint) => (fingerprint, true),
        Err(e) => {
            if !e.is::<Cancelled>() {
                push_error(errors, format!("Couldn't fingerprint {}: {e}", path.display()));
            }
            // A transient read failure must be retried on the next scan.
            (String::new(), false)
        }
    }
}
/// Book files below `root`. Text files are checked by name here; their size
/// is checked once `scan_roots` has read it, so listing stats nothing. When
/// the library folder is the storage root itself, `skip` names the
/// device's and the apps' own folders in it, skipped in any case as setup's
/// discovery skips them, so Verso's reports and KOReader's files never
/// become books. Anywhere else they are the user's folders:
/// `documents/KOReader` holds books.
///
/// Returns whether there is audio in or below `root`. A folder with tracks
/// directly in it goes to `found.audio` instead of its tracks to
/// `found.files`, except `rules.imports`, where unrelated books lie side by side.
fn enumerate(
    root: &Path,
    skip: &[&str],
    rules: &Rules,
    cancelled: &impl Fn() -> bool,
    found: &mut Found,
    errors: &mut Vec<String>,
) -> bool {
    if cancelled() {
        return false;
    }
    let read = match std::fs::read_dir(root) {
        Ok(read) => read,
        Err(e) => {
            found.uncertain.push(root.to_owned());
            errors.push(format!("Couldn't read {}: {e}", root.display()));
            return false;
        }
    };
    let uncertain_before = found.uncertain.len();
    let mut empty = true;
    let (mut tracks, mut audio, mut nested) = (Vec::new(), false, false);
    let mut cover: Option<String> = None;
    for item in read {
        if cancelled() {
            return false;
        }
        let item = match item {
            Ok(item) => item,
            Err(e) => {
                empty = false;
                found.uncertain.push(root.to_owned());
                errors.push(format!("Couldn't enumerate {}: {e}", root.display()));
                continue;
            }
        };
        let name = item.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        empty = false;
        match item.file_type() {
            Ok(kind) if kind.is_file() && name.to_str().and_then(cover_rank).is_some() => {
                let name = name.to_string_lossy().into_owned();
                if cover.as_ref().is_none_or(|best| (cover_rank(&name), &name) < (cover_rank(best), best)) {
                    cover = Some(name);
                }
            }
            Ok(kind) if kind.is_dir() && !name.to_string_lossy().ends_with(".sdr") => {
                if !skip.iter().any(|skipped| name.eq_ignore_ascii_case(skipped)) {
                    nested |= enumerate(&item.path(), &[], rules, cancelled, found, errors)
                }
            }
            Ok(kind) if kind.is_file() && BookFormat::listed(&item.path(), rules.text_files, || None) => {
                match name.to_str() {
                    Some(track) if format::is_track_name(track) => tracks.push(track.to_owned()),
                    name => {
                        audio |= name.is_some_and(format::is_audio_name);
                        found.files.push(item.path());
                    }
                }
            }
            // Symlinks too: the library never follows them (see `discovery`).
            Ok(_) => {}
            Err(e) => {
                found.uncertain.push(item.path());
                errors.push(format!("Couldn't inspect {}: {e}", item.path().display()));
            }
        }
    }
    if empty {
        found.empty_folders.push(root.to_owned());
    }
    audio |= nested || !tracks.is_empty();
    if tracks.is_empty() {
    } else if rules.imports.as_deref() == Some(collections::normalize_cow(root).as_ref()) {
        found.files.extend(tracks.iter().map(|name| root.join(name)));
    } else {
        let certain = found.uncertain.len() == uncertain_before;
        found.audio.push(AudioFolder { path: root.to_owned(), tracks, nested, certain, cover });
    }
    audio
}

/// What every folder of a scan is listed by.
struct Rules<'a> {
    text_files: &'a TextFiles,
    /// `CorePaths::imports`, normalized.
    imports: Option<PathBuf>,
}

#[derive(Default)]
struct Found {
    files: Vec<PathBuf>,
    audio: Vec<AudioFolder>,
    /// Places that couldn't be read: what was known beneath them stays.
    uncertain: Vec<PathBuf>,
    empty_folders: Vec<PathBuf>,
}

/// The store's books: regular files directly in `dir` named like store books
/// (`format::is_store_book_in`). The folder belongs to the device's store,
/// so subfolders, dotfiles and symlinks are never followed or listed. A store
/// folder that isn't there is a store with no downloads yet, not an error.
pub(super) fn enumerate_store(
    dir: &Path,
    cancelled: &impl Fn() -> bool,
    files: &mut Vec<PathBuf>,
    uncertain: &mut Vec<PathBuf>,
    errors: &mut Vec<String>,
) -> StoreListing {
    let mut listing = StoreListing::default();
    let read = match std::fs::read_dir(dir) {
        Ok(read) => read,
        Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
            // With its parent (`.kobo`) gone too, the storage itself may be
            // away: keep what was known rather than drop the hidden entries.
            if dir.parent().is_some_and(|parent| !parent.exists()) {
                uncertain.push(dir.to_owned());
            }
            return listing;
        }
        Err(e) => {
            uncertain.push(dir.to_owned());
            errors.push(format!("Couldn't read {}: {e}", dir.display()));
            return listing;
        }
    };
    listing.present = true;
    for item in read {
        if cancelled() {
            return listing;
        }
        let item = match item {
            Ok(item) => item,
            Err(e) => {
                uncertain.push(dir.to_owned());
                errors.push(format!("Couldn't enumerate {}: {e}", dir.display()));
                continue;
            }
        };
        let path = item.path();
        if item.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let named = format::is_store_book_in(&path, dir);
        match item.file_type() {
            Ok(kind) if kind.is_dir() => listing.folders += 1,
            Ok(kind) if kind.is_file() && named => {
                listing.books += 1;
                files.push(path)
            }
            Ok(_) => listing.others += 1,
            Err(_) if !named => listing.others += 1,
            Err(e) => {
                errors.push(format!("Couldn't inspect {}: {e}", path.display()));
                uncertain.push(path);
            }
        }
    }
    listing
}

/// One line of counts, without names: they can be titles.
fn log_store_books<'a>(listing: &StoreListing, books: impl Iterator<Item = &'a Book>) {
    if !listing.present {
        log::info!("store books: store folder missing or unreadable");
        return;
    }
    let (mut shown, mut protected, mut unreadable) = (0, 0, 0);
    for book in books {
        match book {
            b if b.available => shown += 1,
            b if b.drm_protected => protected += 1,
            b if b.error.is_some() => unreadable += 1,
            // Gone from the folder, kept for its reading state.
            _ => {}
        }
    }
    log::info!(
        "store books: {} found, {shown} shown, {protected} DRM-protected, {unreadable} unreadable; \
         skipped {} folders, {} other files",
        listing.books,
        listing.folders,
        listing.others
    );
}

/// Lists and reads the books of `roots` and of `store_books` when shown.
/// Store books show only once read and readable: one that is DRM-protected
/// or fails to read stays in the index, hidden (`available` false), so later
/// scans don't read it again; one protected and gone is dropped, since it
/// has no reading state to keep. `storage` is the storage root with the
/// device's and apps' folders in it (`CorePaths::app_folders`), and
/// `imports` is `CorePaths::imports`.
#[allow(clippy::too_many_arguments)]
pub fn scan_roots(
    roots: &[PathBuf],
    storage: Option<(&Path, &[&str])>,
    imports: Option<&Path>,
    text_files: &TextFiles,
    store_books: Option<StoreBooks<'_>>,
    previous: &LibraryIndex,
    retry: bool,
    cancelled: &impl Fn() -> bool,
    mut checkpoint: impl FnMut(&LibraryIndex),
) -> Option<Scan> {
    let mut scan = |previous: &LibraryIndex, retry| {
        scan_once(roots, storage, imports, text_files, store_books, previous, retry, cancelled, &mut checkpoint)
    };
    let (mut first, again) = scan(previous, retry)?;
    if !again {
        return Some(first);
    }
    // A new folder read as an audiobook turned out not to be one. Its record
    // now says so, and this lists its files instead.
    let (mut second, _) = scan(&first.index, false)?;
    second.metadata_reads += first.metadata_reads;
    first.errors.retain(|e| !second.errors.contains(e));
    second.errors.append(&mut first.errors);
    Some(second)
}

/// Fingerprints the new folder audiobooks that could be missing ones renamed or
/// moved, before identities are assigned, as [`scan_once`] does for files: only
/// a folder whose files take as much as a missing book's did.
fn identify_moved_folders(
    books: &mut [Book],
    folder_files: &HashMap<PathBuf, Vec<TrackFile>>,
    previous: &LibraryIndex,
    found: &HashSet<PathBuf>,
    old: &HashMap<&Path, &Book>,
    errors: &mut Vec<String>,
    cancelled: &impl Fn() -> bool,
) {
    let size = |audio: &AudioBookMeta| total_stamp(audio.files().map(|f| &f.stamp)).size;
    let missing: HashSet<u64> = previous
        .books
        .iter()
        .filter(|b| !b.fingerprint.is_empty() && !found.contains(&b.path) && !super::super::source::is_linked(&b.path))
        .filter_map(|b| b.audio.as_deref().map(size))
        .collect();
    for book in books {
        if !book.fingerprint.is_empty() || old.contains_key(book.path.as_path()) {
            continue;
        }
        let Some(audio) = &book.audio else { continue };
        let result = match folder_files.get(&book.path) {
            Some(files) if missing.contains(&total_stamp(files.iter().map(|f| &f.stamp)).size) => {
                fingerprint::of_folder(&book.path, files.iter(), cancelled)
            }
            None if missing.contains(&size(audio)) => fingerprint::of_folder(&book.path, audio.files(), cancelled),
            _ => continue,
        };
        (book.fingerprint, book.fingerprint_attempted) = fingerprint_status(&book.path, result, errors);
    }
}

/// One pass of [`scan_roots`], and whether another must list the files of
/// folders this one read.
#[allow(clippy::too_many_arguments)]
fn scan_once(
    roots: &[PathBuf],
    storage: Option<(&Path, &[&str])>,
    imports: Option<&Path>,
    text_files: &TextFiles,
    store_books: Option<StoreBooks<'_>>,
    previous: &LibraryIndex,
    retry: bool,
    cancelled: &impl Fn() -> bool,
    checkpoint: &mut impl FnMut(&LibraryIndex),
) -> Option<(Scan, bool)> {
    let started = Instant::now();
    // `cancelled` also waits while a book is open.
    let paused = std::cell::Cell::new(Duration::ZERO);
    let cancelled = &|| {
        let asked = Instant::now();
        let cancelled = cancelled();
        paused.set(paused.get() + asked.elapsed());
        cancelled
    };
    let rules = Rules { text_files, imports: imports.map(collections::normalize) };
    let mut listed = Found::default();
    let mut errors = Vec::new();
    let mut missing = Vec::new();
    for root in roots {
        let found = match std::fs::metadata(root) {
            Ok(meta) => meta.is_dir(),
            Err(e) => !matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory),
        };
        if !found {
            listed.uncertain.push(root.to_owned());
            errors.push(format!("Can't find the library folder {}", root.display()));
            missing.push(root.to_owned());
            continue;
        }
        let skip = storage.filter(|(at, _)| *at == root.as_path()).map_or(&[][..], |(_, folders)| folders);
        let before = (listed.files.len(), listed.audio.len(), listed.empty_folders.len());
        enumerate(root, skip, &rules, cancelled, &mut listed, &mut errors);
        // A library folder with no books beneath it still shows, even when it
        // holds other files (Kindle books, notes), so two library folders
        // never look like one. Below it, such folders stay hidden.
        if (listed.files.len(), listed.audio.len(), listed.empty_folders.len()) == before && !cancelled() {
            listed.empty_folders.push(root.to_owned());
        }
    }
    let Found { files: mut paths, audio: mut folders, mut uncertain, mut empty_folders } = listed;
    let shown_store = store_books.filter(|s| s.shown);
    let store_listing =
        shown_store.map(|store| enumerate_store(store.dir, cancelled, &mut paths, &mut uncertain, &mut errors));
    let is_store = |path: &Path| store_books.is_some_and(|s| s.holds(path));
    if shown_store.is_none() {
        // A library folder holding the store folder lists its books too.
        paths.retain(|path| !is_store(path));
    }
    // Store books are EPUBs by their place alone; read them as such rather
    // than ask `BookFormat` for the folder again.
    let read = |path: &Path| if is_store(path) { epub::read(path) } else { read_metadata(path) };
    // Readable store books show; the others stay hidden in the index.
    // Ringtones and alerts don't, unless imported.
    let shows = |book: &Book| {
        let sound = book.audio.is_none() && is_sound(book.metadata.duration_ms);
        !(sound && rules.imports.as_ref().is_none_or(|imports| !disk::within(&book.path, imports)))
            && (!is_store(&book.path) || (!book.drm_protected && book.error.is_none()))
    };
    let old: HashMap<_, _> = previous.books.iter().map(|b| (b.path.as_path(), b)).collect();
    let mut books = Vec::new();
    let mut reads = 0;
    // Folders that are one book, whose tracks are no books of their own, and
    // folders whose files are.
    let (mut grouped, mut split) = (HashSet::new(), HashSet::new());
    let mut folder_files = HashMap::new();
    folders.sort_by(|a, b| a.path.cmp(&b.path));
    folders.dedup_by(|a, b| a.path == b.path);
    for folder in folders {
        let settled =
            audio_folders::settle(&folder, &|path| old.get(path).copied(), &mut reads, &mut errors, cancelled)?;
        match settled {
            Settled::Files(record) => {
                paths.extend(folder.tracks.iter().map(|name| folder.path.join(name)));
                books.extend(record);
                split.insert(folder.path);
            }
            Settled::Book(book) => {
                books.push(book);
                grouped.insert(folder.path);
            }
            Settled::Later(book, files) => {
                books.push(book);
                folder_files.insert(folder.path.clone(), files);
                grouped.insert(folder.path);
            }
        }
    }
    paths.sort();
    paths.dedup();
    log::info!(
        "startup stage: filesystem enumeration paths={} elapsed_us={}",
        paths.len(),
        started.elapsed().saturating_sub(paused.get()).as_micros()
    );
    let mut found: HashSet<_> = paths.iter().cloned().chain(books.iter().map(|b| b.path.clone())).collect();
    let mut dirty: HashSet<PathBuf> = folder_files.keys().cloned().collect();
    // A new file can take over a missing book's identity only with the same
    // content, so only one of a missing book's sizes is hashed before identity
    // assignment. Missing includes old tombstones: re-adding a deleted book
    // elsewhere keeps its reading state.
    let missing_sizes: HashSet<u64> = previous
        .books
        .iter()
        .filter(|b| !b.fingerprint.is_empty() && !found.contains(&b.path) && !super::super::source::is_linked(&b.path))
        .map(|b| b.stamp.size)
        .collect();
    identify_moved_folders(&mut books, &folder_files, previous, &found, &old, &mut errors, cancelled);
    for path in paths {
        if cancelled() {
            return None;
        }
        let file_stamp = match std::fs::metadata(&path).map_err(anyhow::Error::from).and_then(|m| stamp(&m)) {
            Ok(stamp) => stamp,
            Err(e) => {
                uncertain.push(path.clone());
                errors.push(format!("Couldn't inspect {}: {e}", path.display()));
                continue;
            }
        };
        // Too small to be a text book: like a missing file, it keeps its
        // entry as a tombstone, and its state, for when it shows again.
        if !is_store(&path) && !BookFormat::listed(&path, text_files, || Some(file_stamp.size)) {
            found.remove(&path);
            continue;
        }
        let cached = old.get(path.as_path());
        let changed = cached.is_none_or(|old| old.stamp != file_stamp);
        if let Some(cached) = cached
            && !changed
            && !(retry && cached.error.is_some())
            && !cached.metadata_pending
        {
            let mut b = (*cached).clone();
            b.available = shows(&b);
            // Read by an older `read_metadata`: read it again in the
            // background, keeping the record shown meanwhile.
            if (b.metadata.version < Metadata::VERSION || super::super::audio::outdated(&path, &b.metadata))
                && b.error.is_none()
            {
                dirty.insert(path.clone());
            }
            books.push(b);
            continue;
        }
        let legacy_id = book_id_with_size(&path, file_stamp.size).unwrap_or_default();
        let (fingerprint, fingerprint_attempted) =
            if changed && (cached.is_some() || missing_sizes.contains(&file_stamp.size)) {
                fingerprint_status(&path, fingerprint(&path, &previous.books, cancelled), &mut errors)
            } else if changed {
                (String::new(), false)
            } else {
                cached.map_or_else(|| (String::new(), false), |b| (b.fingerprint.clone(), b.fingerprint_attempted))
            };
        let mut metadata = Metadata {
            title: format::split_name(&path.file_name().unwrap_or_default().to_string_lossy()).0.to_owned(),
            ..Metadata::default()
        };
        let mut metadata_pending = true;
        let mut error = None;
        let mut drm_protected = false;
        if let Some(cached) = cached.filter(|_| changed) {
            reads += 1;
            match read(&path) {
                Ok(parsed) => {
                    drm_protected = parsed.drm_protected;
                    metadata = parsed;
                }
                // Keeps what was shown, like the dirty loop below: a read that
                // failed in passing would otherwise leave a filename title
                // that later scans reuse. The error retries on a manual rescan.
                Err(e) => {
                    metadata = cached.metadata.clone();
                    drm_protected = cached.drm_protected;
                    error = Some(format!("{e:#}"));
                }
            }
            metadata_pending = false;
        } else {
            dirty.insert(path.clone());
        }
        let mut book = Book {
            metadata,
            path,
            id: String::new(),
            annotation_id: String::new(),
            legacy_id,
            fingerprint,
            fingerprint_attempted,
            stamp: file_stamp,
            error,
            cover: Cover::Pending,
            cover_seed: None,
            available: true,
            metadata_pending,
            drm_protected,
            audio: None,
            storyteller: None,
        };
        // New books stay available until identities are assigned below.
        book.available = metadata_pending || shows(&book);
        books.push(book);
    }
    if cancelled() {
        return None;
    }
    // Retain tombstones, and leave inaccessible subtrees visible. Path lookups
    // must stay linear overall for large cached collections, including on exit.
    let mut present: HashSet<_> = books.iter().map(|b| b.path.clone()).collect();
    for cached in &previous.books {
        if cancelled() {
            return None;
        }
        let in_uncertain = || uncertain.iter().any(|p| disk::within(&cached.path, p));
        if !found.contains(&cached.path) || in_uncertain() {
            let store_book = is_store(&cached.path);
            // Hidden for protection or a failed read, it has no reading state.
            let hidden = cached.drm_protected || cached.error.is_some();
            if store_book && hidden && shown_store.is_some() && !in_uncertain() {
                continue;
            }
            let mut b = cached.clone();
            if super::super::source::is_linked(&b.path) {
                books.push(b);
                continue;
            }
            b.available = in_uncertain()
                && if store_book {
                    shown_store.is_some() && shows(&b)
                } else {
                    roots.iter().any(|root| disk::within(&cached.path, root))
                };
            // What is known of an audio file or folder is of one listing: a
            // folder's book and its tracks must not both come back.
            if b.available && b.format() == Some(BookFormat::Audio) {
                let folder = b.path.parent().is_some_and(|folder| grouped.contains(folder));
                b.available = cached.available && !split.contains(&b.path) && !folder;
            }
            if present.insert(b.path.clone()) {
                books.push(b);
            }
        }
    }
    assign_ids(&mut books, &previous.books);
    // A moved entry supersedes its unavailable old path. Identity assignment
    // keeps every current ID unique, so compare the tombstone's previous ID:
    // its freshly assigned ID no longer identifies the transferred state.
    let available_ids: HashSet<_> = books.iter().filter(|b| b.available).map(|b| b.id.clone()).collect();
    books.retain(|b| b.available || old.get(b.path.as_path()).is_none_or(|cached| !available_ids.contains(&cached.id)));
    empty_folders.extend(
        previous
            .empty_folders
            .iter()
            .filter(|p| roots.iter().any(|r| disk::within(p, r)) && uncertain.iter().any(|r| disk::within(p, r)))
            .cloned(),
    );
    // Linked folders are outside the filesystem roots and kept by linked updates.
    empty_folders.extend(previous.empty_folders.iter().filter(|p| super::super::source::is_linked(p)).cloned());
    empty_folders.sort();
    empty_folders.dedup();
    // New store books went through identity assignment like any book, but
    // show only once read: a protected or partly downloaded one must never
    // flash in, nor its UUID filename stand in for a title. New audio waits
    // too: it may be a ringtone, or no audiobook folder.
    for book in books.iter_mut().filter(|b| b.metadata_pending) {
        book.available &= !is_store(&book.path) && book.format() != Some(BookFormat::Audio);
    }
    let mut index = LibraryIndex { books, empty_folders, ..LibraryIndex::default() };
    // New books appear with filename titles before their metadata is read. An
    // unchanged, edit-only, or version-only scan has nothing to show early.
    // Linked books still to be read aren't this scan's, and store books show
    // only once read.
    if index.books.iter().any(|b| b.metadata_pending && b.available && dirty.contains(&b.path)) {
        checkpoint(&index);
    }
    let mut again = false;
    for i in 0..index.books.len() {
        if cancelled() {
            return None;
        }
        let book = &mut index.books[i];
        if !dirty.contains(&book.path) {
            continue;
        }
        if let Some(files) = folder_files.get(&book.path) {
            let before = reads;
            let ahead = &mut super::super::audio::ReadAhead::default();
            *book = audio_folders::read(&book.path, files, Some(book), ahead, &mut reads, &mut errors, cancelled)?;
            again |= !book.available;
            if reads / 64 != before / 64 {
                checkpoint(&index);
            }
            continue;
        }
        reads += 1;
        let outdated_audio = super::super::audio::outdated(&book.path, &book.metadata);
        match read(&book.path) {
            Ok(metadata) => {
                // A cover found missing by the older reader is looked for again.
                if outdated_audio {
                    book.cover = Cover::Pending;
                }
                book.drm_protected = metadata.drm_protected;
                book.metadata = metadata;
            }
            Err(e) => book.error = Some(format!("{e:#}")),
        }
        book.metadata_pending = false;
        if is_store(&book.path) || book.format() == Some(BookFormat::Audio) {
            book.available = shows(book);
        }
        if reads % 64 == 0 {
            checkpoint(&index);
        }
    }
    log::info!(
        "library scan: {} available, {reads} metadata reads, {}",
        index.books.iter().filter(|b| b.available).count(),
        working_time(started, paused.get())
    );
    if let Some(listing) = store_listing {
        log_store_books(&listing, index.books.iter().filter(|b| is_store(&b.path)));
    }
    Some((Scan { index, errors, missing, metadata_reads: reads }, again))
}

#[cfg(any(test, feature = "test-support"))]
pub fn scan(
    root: &Path,
    previous: &LibraryIndex,
    retry: bool,
    cancelled: &impl Fn() -> bool,
    checkpoint: impl FnMut(&LibraryIndex),
) -> Option<Scan> {
    scan_roots(&[root.to_owned()], None, None, &TextFiles::default(), None, previous, retry, cancelled, checkpoint)
}
