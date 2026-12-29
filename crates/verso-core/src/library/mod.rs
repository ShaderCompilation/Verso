//! The library index is independent of the reading engine.
//!
//! `epub`, `fb2`, `text` and `markdown` parse metadata/covers without opening crengine,
//! `pdf` reads a PDF's through MuPDF, `comic` a comic's `ComicInfo.xml`;
//! `worker` scans configured roots incrementally by `(size, mtime)`, generates
//! cover and tile thumbnails (`covers`), builds the folder hierarchy
//! (`collections`) and metadata groups (`groups`, `genres`), prepares sleep pictures (`sleep`) and book sleep
//! covers (`covers`), `links` pairs an ebook with its audiobook, and runs off-thread Home/Library warm-up (`home`, `previews`). Each book keeps a stable `id` (preserved across moves), an
//! `annotation_id` (content-based), and `legacy_id` for state lookup; `search`
//! filters cached metadata in memory and `sort` orders books.

pub mod app_work;
#[cfg(feature = "audio")]
pub mod audio;
/// Without the `audio` feature nothing is classified as audio; these keep the
/// matches over `BookFormat` free of `cfg`.
#[cfg(not(feature = "audio"))]
mod audio {
    use super::Metadata;
    use super::audiobook::{AudioBookMeta, TrackFile};
    use std::path::Path;

    pub const VERSION: u32 = 1;
    pub(crate) const COVER: &str = "embedded";

    pub fn magic(_name: &str, _first: &[u8]) -> bool {
        false
    }
    pub fn read(path: &Path) -> anyhow::Result<Metadata> {
        read_metadata(path)
    }
    pub fn read_metadata(path: &Path) -> anyhow::Result<Metadata> {
        anyhow::bail!("Unsupported book format: {}", path.display())
    }
    pub fn read_metadata_from_reader<R: std::io::Read + std::io::Seek>(_reader: R) -> anyhow::Result<Metadata> {
        anyhow::bail!("Unsupported book format")
    }
    pub fn cover(_path: &Path) -> anyhow::Result<Vec<u8>> {
        anyhow::bail!("Unsupported book format")
    }
    pub fn outdated(_path: &Path, _metadata: &Metadata) -> bool {
        false
    }
    /// Not a unit struct, so clippy takes `default()` as it does the real one's.
    #[derive(Default)]
    pub struct ReadAhead {}
    pub fn read_folder(
        _dir: &Path,
        _files: &[TrackFile],
        _known: Option<(&AudioBookMeta, &Metadata)>,
        _ahead: &mut ReadAhead,
        _reads: &mut usize,
        _errors: &mut Vec<String>,
        _cancelled: &impl Fn() -> bool,
    ) -> Option<(AudioBookMeta, Metadata)> {
        None
    }
}
pub mod audiobook;
pub mod collections;
pub mod comic;
pub mod covers;
pub mod epub;
pub mod fb2;
pub mod files;
pub mod fingerprint;
pub mod format;
pub mod genres;
pub mod groups;
pub mod home;
pub mod intake;
pub mod language;
#[cfg(feature = "audio")]
pub mod links;
pub mod next;
pub mod pdf;
pub mod preview;
pub mod previews;
pub mod query;
pub mod search;
pub mod sort;
pub mod source;
pub mod text;
pub mod worker;

use crate::disk;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Reading direction declared by the book (e.g. EPUB
/// `<spine page-progression-direction>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageProgression {
    Ltr,
    Rtl,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub size: u64,
    pub modified_secs: u64,
    pub modified_nanos: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metadata {
    pub identifier: String,
    pub title: String,
    /// The title's sort name (`Hobbit, The`) from the book's metadata;
    /// empty when it has none (and in records older than metadata version 5).
    /// Only sorting reads it: titles are shown and searched as written.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title_sort: String,
    pub authors: String,
    pub language: String,
    pub cover: Option<String>,
    /// Whether the package has a description (synopsis) with text; `None`
    /// in records older than metadata version 1. The text is read when shown.
    pub synopsis: Option<bool>,
    /// The series name from calibre or an EPUB 3 `series` collection.
    pub series: String,
    /// The book's number in its series as written (`"3"`, `"1.5"`,
    /// `"3.0"`); parsed when sorting so `Metadata` stays `Eq`.
    pub series_index: String,
    /// The first creator's `file-as` name (`Sanderson, Brandon`).
    pub author_sort: String,
    /// The authors one by one (other roles, such as translators, left out).
    /// Empty in records older than metadata version 3.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub creators: Vec<Creator>,
    /// Subject tags as written (trimmed, at most [`MAX_SUBJECTS`] of at most
    /// [`MAX_SUBJECT_CHARS`] characters). Cleaned into genres when groups are
    /// built, so changing those rules needs no re-read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subjects: Vec<String>,
    /// The book's length in text characters; 0 when unknown (and in records
    /// older than metadata version 4).
    pub length: u32,
    /// Reading direction from `<spine page-progression-direction>`; `None` when
    /// absent or in records older than metadata version 6.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_progression: Option<PageProgression>,
    /// Whether the book's content is DRM-encrypted, from the metadata read
    /// (store DRM scrambles EPUB entries; see `library::epub`).
    /// Persisted on [`Book`], not in the metadata record: the scan's
    /// decisions read it there, and old records aren't re-read for it.
    #[serde(skip)]
    pub drm_protected: bool,
    /// An audiobook's narrator; empty for other books.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub narrator: String,
    /// An audiobook's playing time; 0 when unknown, and for other books.
    #[serde(skip_serializing_if = "is_zero")]
    pub duration_ms: u64,
    /// The `audio::VERSION` that read this record; for an EPUB, the
    /// `epub::READALOUD_VERSION` that looked for Media Overlays. 0 for other
    /// books, and for EPUBs not looked at.
    #[serde(skip_serializing_if = "is_zero")]
    pub audio_version: u32,
    /// Whether an EPUB has Media Overlays (narration timed to its text).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_readaloud: bool,
    /// Whether a readaloud's cover picture is near square
    /// ([`covers::near_square`]); false for other books.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub square_cover: bool,
    /// An EPUB's narration time, as its package states it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_duration_secs: Option<u32>,
    /// The `read_metadata` version that produced this record. The scan
    /// re-reads older records in the background while they stay shown.
    pub version: u32,
}
impl Metadata {
    /// Bumped when `read_metadata` learns a field or changes parsing.
    pub const VERSION: u32 = 6;
}

fn is_zero<T: Default + PartialEq>(n: &T) -> bool {
    *n == T::default()
}

/// One author of a book.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Creator {
    /// As displayed (`Brandon Sanderson`).
    pub name: String,
    /// The `file-as` name (`Sanderson, Brandon`), empty when the book has none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sort: String,
}

pub const MAX_SUBJECTS: usize = 16;
pub const MAX_SUBJECT_CHARS: usize = 80;

/// Collapses runs of whitespace into single spaces and trims the ends. Built
/// straight into the output: a list of the words would be several times the
/// size of a long field of short words.
pub(crate) fn squash(s: &str) -> String {
    let mut out = String::new();
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Adds a subject with its whitespace collapsed, cut to
/// [`MAX_SUBJECT_CHARS`]; empty ones, repeats and any past [`MAX_SUBJECTS`]
/// are left out.
pub fn push_subject(subjects: &mut Vec<String>, raw: &str) {
    if subjects.len() >= MAX_SUBJECTS {
        return;
    }
    let squashed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let subject = squashed.chars().take(MAX_SUBJECT_CHARS).collect::<String>().trim_end().to_owned();
    if !subject.is_empty() && !subjects.contains(&subject) {
        subjects.push(subject);
    }
}

/// Reads display metadata for a supported book file, filling an empty title
/// from the filename stem.
pub fn read_metadata(path: &std::path::Path) -> anyhow::Result<Metadata> {
    match format::BookFormat::from_path(path) {
        Some(format::BookFormat::Epub) => epub::read(path),
        Some(format::BookFormat::Markdown) => crate::markdown::read(path),
        Some(format::BookFormat::Pdf) => pdf::read(path),
        Some(format::BookFormat::Comic) => comic::read(path),
        Some(format::BookFormat::Fb2) => fb2::read(path),
        Some(format::BookFormat::Text) => text::read(path),
        Some(format::BookFormat::Audio) => audio::read(path),
        None => anyhow::bail!("Unsupported book format: {}", path.display()),
    }
}

/// Reads the book's synopsis text (`description` or `synopsis`), or `None` when absent.
pub fn read_synopsis(path: &std::path::Path) -> anyhow::Result<Option<String>> {
    match format::BookFormat::from_path(path) {
        Some(format::BookFormat::Epub) => epub::synopsis(path),
        Some(format::BookFormat::Markdown) => crate::markdown::synopsis(path),
        Some(format::BookFormat::Fb2) => fb2::synopsis(path),
        Some(
            format::BookFormat::Pdf | format::BookFormat::Comic | format::BookFormat::Text | format::BookFormat::Audio,
        ) => Ok(None),
        None => anyhow::bail!("Unsupported book format: {}", path.display()),
    }
}

/// The number badge on `book`'s cover, in every sort: its series number
/// from metadata. Guessed numbers move a book in Series sort but never label
/// it. Formatted with [`sort::format_number`].
pub fn series_badge(book: &Book) -> Option<String> {
    let m = &book.metadata;
    if m.series.trim().is_empty() {
        return None;
    }
    sort::parse_number(&m.series_index).map(sort::format_number)
}

/// A series number for display: parsed numbers are formatted with
/// [`sort::format_number`] (`2.50` → `2.5`, `01.0` → `1`, `.5` → `0.5`),
/// non-numeric values stay as trimmed text (`III`), and blank or bare `.`
/// return empty.
pub fn series_number(index: &str) -> String {
    let index = index.trim();
    if index.is_empty() || index == "." {
        String::new()
    } else if let Some(position) = sort::parse_number(index) {
        sort::format_number(position)
    } else {
        index.to_owned()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cover {
    #[default]
    Pending,
    Ready(String),
    Unavailable(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    pub path: PathBuf,
    pub id: String,
    #[serde(default)]
    pub annotation_id: String,
    pub legacy_id: String,
    pub fingerprint: String,
    #[serde(default)]
    pub fingerprint_attempted: bool,
    pub stamp: Stamp,
    pub metadata: Metadata,
    pub error: Option<String>,
    pub cover: Cover,
    /// The cover's colors for a player theme (`covers::refresh_seed`): an
    /// audiobook's or a readaloud's, on a color screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_seed: Option<covers::CoverSeed>,
    pub available: bool,
    #[serde(default)]
    pub metadata_pending: bool,
    /// Whether the book's content is DRM-encrypted (see [`Metadata`]).
    /// Store books are hidden while this is true; elsewhere such a book is
    /// shown and refused when it is opened. False in records from before
    /// the field.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drm_protected: bool,
    /// Set for an audiobook that is a folder of tracks: `path` is the folder,
    /// and `stamp` the tracks' total ([`audiobook::AudioBookMeta::stamp`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<Box<audiobook::AudioBookMeta>>,
    /// The Storyteller book this was downloaded from. It follows the reading
    /// identity (`id`) through scans, moves and edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storyteller: Option<crate::storyteller::StorytellerSource>,
}

impl Book {
    /// The book's format. Ask this rather than `BookFormat::from_path`: a
    /// folder audiobook's path has no extension of its own.
    pub fn format(&self) -> Option<format::BookFormat> {
        if self.audio.is_some() { Some(format::BookFormat::Audio) } else { format::BookFormat::from_path(&self.path) }
    }
    /// [`format::BookFormat::label`] of the book.
    pub fn format_label(&self) -> Option<&'static str> {
        if self.audio.is_some() {
            Some(format::BookFormat::Audio.name())
        } else {
            format::BookFormat::label(&self.path)
        }
    }
    /// The book's title for display, or its file's stem when metadata has
    /// none. A folder's name is taken whole: its dots start no extension.
    pub fn title(&self) -> String {
        if self.metadata.title.is_empty() && self.audio.is_some() {
            collections::name(&self.path)
        } else if self.metadata.title.is_empty() {
            self.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
        } else {
            self.metadata.title.clone()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryIndex {
    pub version: u32,
    pub books: Vec<Book>,
    #[serde(default)]
    pub empty_folders: Vec<PathBuf>,
}

impl LibraryIndex {
    pub const VERSION: u32 = 1;

    pub fn move_path(&mut self, from: &std::path::Path, to: &std::path::Path) {
        // A destination receiving a book or folder is no longer empty.
        self.empty_folders.retain(|p| !disk::within(to, p));
        for book in &mut self.books {
            rewrite_path(&mut book.path, from, to);
        }
        for folder in &mut self.empty_folders {
            rewrite_path(folder, from, to);
        }
    }
    pub fn remove_path(&mut self, path: &std::path::Path) {
        self.books.retain(|b| !disk::within(&b.path, path));
        self.empty_folders.retain(|p| !disk::within(p, path));
    }
    pub fn add_empty_folder(&mut self, path: PathBuf) {
        // A new child means its parent is no longer literally empty.
        self.empty_folders.retain(|p| !disk::within(&path, p));
        if !self.empty_folders.contains(&path) {
            self.empty_folders.push(path);
            self.empty_folders.sort();
        }
    }
    /// Inserts one newly received book using the same identity rules as a scan
    /// (`assign_ids`), without running a filesystem scan pass or cloning the
    /// index.
    pub fn add_book(&mut self, book: Book) -> Book {
        self.add_book_with_dropped(book).0
    }
    /// Like [`Self::add_book`], also returning any replaced same-path entry or
    /// taken-over tombstone dropped from the index.
    pub(crate) fn add_book_with_dropped(&mut self, mut book: Book) -> (Book, Vec<Book>) {
        book.path = collections::normalize(&book.path);
        book.available = true;
        book.metadata_pending = false;
        book.error = None;
        if !book.fingerprint.is_empty() {
            book.fingerprint_attempted = true;
        }
        // A destination receiving a book is no longer empty.
        self.empty_folders.retain(|p| !disk::within(&book.path, p));
        fn annotation_identity(o: &Book) -> &str {
            if o.annotation_id.is_empty() { o.id.as_str() } else { o.annotation_id.as_str() }
        }
        let replaced = self.books.iter().find(|b| b.path == book.path);
        // Pass 1: unambiguous content match (unique in `previous` and no other
        // available book at another path shares the fingerprint).
        let fp_match = if !book.fingerprint.is_empty() {
            let mut matched = None;
            let mut unique_in_previous = true;
            let mut other_available = false;
            for b in &self.books {
                if b.fingerprint == book.fingerprint && source::is_linked(&b.path) == source::is_linked(&book.path) {
                    if matched.is_none() {
                        matched = Some(b);
                    } else {
                        unique_in_previous = false;
                    }
                    if b.available && b.path != book.path {
                        other_available = true;
                    }
                }
            }
            if unique_in_previous && !other_available { matched } else { None }
        } else {
            None
        };
        // Reading identity: content match -> path match -> fresh.
        book.id = if let Some(old) = fp_match {
            old.id.clone()
        } else if let Some(old) = replaced
            && ((!book.fingerprint.is_empty() && book.fingerprint == old.fingerprint)
                || (book.fingerprint.is_empty() && old.fingerprint.is_empty() && book.stamp == old.stamp)
                || book.metadata.identifier == old.metadata.identifier)
        {
            old.id.clone()
        } else if !self.books.iter().any(|b| b.id == book.legacy_id || b.legacy_id == book.legacy_id) {
            book.legacy_id.clone()
        } else {
            let mut hash = 0xcbf29ce484222325u64;
            for &byte in book.path.as_os_str().as_encoded_bytes() {
                hash = (hash ^ byte as u64).wrapping_mul(0x100000001b3);
            }
            let base = format!("{}-{hash:016x}", book.legacy_id);
            let mut id = base.clone();
            let mut suffix = 0;
            while self.books.iter().any(|b| b.id == id) {
                suffix += 1;
                id = format!("{base}-{suffix}");
            }
            id
        };
        // Annotation identity: content match -> path match -> fresh.
        book.annotation_id = if let Some(old) = fp_match {
            annotation_identity(old).to_owned()
        } else if let Some(old) = replaced {
            annotation_identity(old).to_owned()
        } else {
            let mut id = book.id.clone();
            let mut suffix = 0;
            while self.books.iter().any(|b| annotation_identity(b) == id) {
                suffix += 1;
                id = format!("{}-n{suffix}", book.id);
            }
            id
        };
        if book.storyteller.is_none() {
            book.storyteller = self.books.iter().filter(|b| b.id == book.id).find_map(|b| b.storyteller.clone());
        }
        // Drop any replaced entry at `book.path` and any unavailable tombstone
        // whose identity moved onto this available book.
        let mut dropped = Vec::new();
        let mut i = 0;
        while i < self.books.len() {
            if self.books[i].path == book.path || (!self.books[i].available && self.books[i].id == book.id) {
                dropped.push(self.books.remove(i));
            } else {
                i += 1;
            }
        }
        let added = book.clone();
        self.books.push(book);
        (added, dropped)
    }
}
impl LibraryIndex {
    /// Applies one linked-source update: removed and added empty folder
    /// markers, books that moved or changed, and settled routes that are gone.
    /// Returns the ids of books the incoming entries took over.
    pub(crate) fn apply_linked_change(
        &mut self,
        incoming: &[(Option<PathBuf>, Book)],
        missing: &[PathBuf],
        empty_remove: &[PathBuf],
        empty_add: &[PathBuf],
    ) -> Vec<String> {
        // A walk may replace thousands of markers. Drop the parents supplied by
        // books or deeper markers in one pass and sort the combined list once.
        let mut remove: std::collections::HashSet<_> = empty_remove.iter().cloned().collect();
        for path in empty_add {
            remove.extend(path.ancestors().skip(1).map(PathBuf::from));
        }
        if !self.empty_folders.is_empty() || !empty_add.is_empty() {
            for (_, book) in incoming {
                if let Some((_, folder)) = source::folder(&book.path) {
                    remove.extend(folder.ancestors().map(PathBuf::from));
                }
                if book.audio.is_some()
                    && let Some((_, own)) = source::own_folder(&book.path)
                {
                    remove.insert(own);
                }
            }
            self.empty_folders.extend_from_slice(empty_add);
            self.empty_folders.retain(|p| !remove.contains(p));
            if !empty_add.is_empty() {
                self.empty_folders.sort_unstable();
                self.empty_folders.dedup();
            }
        }
        self.reconcile_links(incoming, missing)
    }

    /// External sources own availability. Keep missing entries as tombstones,
    /// so even a move across grants can recover the state. Never route through
    /// Remove, which means a deliberate deletion of the book and its state.
    /// Returns the incoming books' ids.
    fn reconcile_links(&mut self, incoming: &[(Option<PathBuf>, Book)], missing: &[PathBuf]) -> Vec<String> {
        use std::collections::{HashMap, HashSet};
        let mut retired: HashSet<_> = missing.iter().collect();
        retired.extend(incoming.iter().filter_map(|(old, _)| old.as_ref()));
        // Pending books have no fingerprint to recover them later. Keep an
        // explicit move until it can reclaim its id below, but drop missing ones.
        let pending_moves: HashMap<_, _> = incoming
            .iter()
            .filter(|(_, book)| book.metadata_pending && book.fingerprint.is_empty())
            .filter_map(|(old, book)| Some((old.as_ref()?, &book.stamp)))
            .collect();
        self.books.retain(|b| {
            !b.metadata_pending
                || !b.fingerprint.is_empty()
                || !retired.contains(&b.path)
                || pending_moves.get(&b.path).copied() == Some(&b.stamp)
        });
        let mut old_paths = HashMap::new();
        for (i, b) in self.books.iter_mut().enumerate() {
            if !source::is_linked(&b.path) {
                continue;
            }
            if retired.contains(&b.path) {
                b.available = false;
            }
            old_paths.insert(b.path.clone(), i);
        }
        // Built lazily: in-place updates for books already added by name never
        // need content matching or fresh IDs.
        let mut by_content: Option<HashMap<String, Option<usize>>> = None;
        let mut used: Option<HashSet<String>> = None;
        let mut multiple: Option<HashSet<&String>> = None;
        let mut ids = Vec::with_capacity(incoming.len());
        for (old, book) in incoming {
            let mut next = book.clone();
            // Added by name before, and now read.
            if let Some(&i) = old_paths.get(&book.path)
                && self.books[i].available
                && (book.id.is_empty() || book.id == self.books[i].id)
                && (self.books[i].fingerprint.is_empty()
                    || self.books[i].fingerprint == book.fingerprint
                    // Its tracks come and go, as on disk.
                    || (self.books[i].audio.is_some() && book.audio.is_some()))
            {
                next.id = self.books[i].id.clone();
                next.annotation_id = self.books[i].annotation_id.clone();
                ids.push(next.id.clone());
                self.books[i] = next;
                continue;
            }
            // A reader finishing a pending entry can race a new listing.
            // Its result is only for the existing entry, never a new book.
            if !book.id.is_empty() {
                continue;
            }
            let by_content = by_content.get_or_insert_with(|| {
                let mut map = HashMap::new();
                for (i, b) in self.books.iter().enumerate() {
                    if source::is_linked(&b.path) && !b.fingerprint.is_empty() {
                        map.entry(b.fingerprint.clone()).and_modify(|v| *v = None).or_insert(Some(i));
                    }
                }
                map
            });
            let multiple = multiple.get_or_insert_with(|| {
                let mut dup = HashSet::new();
                let mut seen = HashSet::new();
                for (_, book) in incoming {
                    if !seen.insert(&book.fingerprint) {
                        dup.insert(&book.fingerprint);
                    }
                }
                dup
            });
            let same = old.as_ref().and_then(|path| old_paths.get(path)).copied().or_else(|| {
                if multiple.contains(&book.fingerprint) {
                    return None;
                }
                by_content.get(&book.fingerprint).copied().flatten()
            });
            if let Some(i) = same
                && !self.books[i].available
                && same_linked_bytes(old.as_deref(), &self.books[i], book)
            {
                next.id = self.books[i].id.clone();
                next.annotation_id = self.books[i].annotation_id.clone();
                ids.push(next.id.clone());
                self.books[i] = next;
            } else {
                // A replacement gets its own display path and both new ids,
                // even for identical names, sizes or embedded identifiers.
                let used = used.get_or_insert_with(|| {
                    let mut set = HashSet::with_capacity(self.books.len() * 3);
                    for b in &self.books {
                        set.insert(b.id.clone());
                        set.insert(b.annotation_id.clone());
                        set.insert(b.legacy_id.clone());
                    }
                    set
                });
                let id = fresh_id(&next, used);
                used.insert(id.clone());
                next.annotation_id = id.clone();
                next.id = id.clone();
                ids.push(id);
                self.books.push(next);
            }
        }
        ids
    }
}

impl Default for LibraryIndex {
    fn default() -> Self {
        Self { version: Self::VERSION, books: Vec::new(), empty_folders: Vec::new() }
    }
}

pub(crate) fn rewrite_path(path: &mut PathBuf, from: &std::path::Path, to: &std::path::Path) {
    if let Some(tail) = disk::tail(path, from) {
        *path = if tail.as_os_str().is_empty() { to.to_owned() } else { to.join(tail) };
    }
}

/// Ordered edits shared by the worker and the screen's older publications.
#[derive(Clone, Debug)]
pub enum PathChange {
    Move(PathBuf, PathBuf),
    Remove(PathBuf),
    /// A folder audiobook whose `tracks` were deleted, with what is known of
    /// those as files of their own. Other books in the folder stay, where
    /// `Remove` would take them too.
    RemoveAudiobook {
        folder: PathBuf,
        tracks: Vec<String>,
    },
    AddEmpty(PathBuf),
    /// A newly added book with its metadata and fingerprint already read.
    Add(Box<Book>),
    /// A batch from an external provider. The old path, when known, is a
    /// provider identity hint. Only matching content may keep its state. A
    /// book already at its path (added by name) takes what was read of it.
    /// A nonempty incoming id restricts the update to that entry.
    Linked {
        incoming: Vec<(Option<PathBuf>, Book)>,
        missing: Vec<PathBuf>,
        /// Linked empty-folder display paths to drop and keep before the batch.
        empty_remove: Vec<PathBuf>,
        empty_add: Vec<PathBuf>,
        saved: std::sync::Arc<std::sync::atomic::AtomicBool>,
    },
}
impl PathChange {
    /// Whether this deletes `book`.
    pub(crate) fn removes(&self, book: &Book) -> bool {
        match self {
            Self::Remove(path) => disk::within(&book.path, path),
            Self::RemoveAudiobook { folder, tracks } => {
                (book.audio.is_some() && book.path == *folder)
                    || (book.path.parent() == Some(folder)
                        && book.path.file_name().is_some_and(|name| tracks.iter().any(|t| name == t.as_str())))
            }
            Self::Move(..) | Self::AddEmpty(_) | Self::Add(_) | Self::Linked { .. } => false,
        }
    }
    pub fn apply(&self, index: &mut LibraryIndex) {
        match self {
            Self::Linked { incoming, missing, empty_remove, empty_add, .. } => {
                index.apply_linked_change(incoming, missing, empty_remove, empty_add);
            }
            Self::Move(from, to) => index.move_path(from, to),
            Self::Remove(path) => index.remove_path(path),
            Self::RemoveAudiobook { .. } => index.books.retain(|b| !self.removes(b)),
            Self::AddEmpty(path) => index.add_empty_folder(path.clone()),
            Self::Add(book) => {
                index.add_book((**book).clone());
            }
        }
    }
    /// [`Self::apply`], noting in `touched` the ids an `Add` touched: the
    /// entry's at its path and the added book's (also the id of a tombstone it
    /// took over). Home looks at these again (`Store::add_to_home`).
    #[cfg(test)]
    pub fn apply_noting_adds(&self, index: &mut LibraryIndex, touched: &mut Vec<String>) {
        if let Self::Add(book) = self {
            let (added, dropped) = index.add_book_with_dropped((**book).clone());
            touched.extend(dropped.into_iter().map(|b| b.id));
            touched.push(added.id);
        } else {
            self.apply(index);
        }
    }
    /// Updates Home's library counts for this edit. A removed text file's
    /// size can't be read any more, so only its name decides (`text_files`);
    /// removed books come from the index, where they were listed.
    pub fn apply_home(&self, home: &mut home::Summary, roots: &[PathBuf], text_files: &format::TextFiles) {
        let is_top_child = |path: &std::path::Path| {
            let path = collections::normalize_cow(path);
            path.parent().is_some_and(|parent| roots.iter().any(|r| disk::same(parent, &collections::normalize_cow(r))))
        };
        let in_roots = |path: &std::path::Path| {
            let path = collections::normalize_cow(path);
            roots.iter().any(|r| disk::within(&path, &collections::normalize_cow(r)))
        };
        let is_book = |path: &std::path::Path| format::BookFormat::is_book(path);
        match self {
            Self::Linked { .. } => home.complete = false,
            Self::Move(from, to) => {
                for entry in &mut home.books {
                    rewrite_path(&mut entry.book.path, from, to);
                }
                if home.library_root_count == 1 && !is_book(from) {
                    let from_top = is_top_child(from);
                    let to_top = is_top_child(to);
                    if from_top != to_top {
                        if to_top {
                            home.library_folders += 1;
                        } else {
                            home.library_folders = home.library_folders.saturating_sub(1);
                        }
                    }
                }
            }
            Self::Remove(path) => {
                home.books.retain(|e| !disk::within(&e.book.path, path));
                if is_book(path) {
                    if in_roots(path) && format::BookFormat::listed(path, text_files, || None) {
                        home.library_books = home.library_books.saturating_sub(1);
                    }
                } else if home.library_root_count == 1 && is_top_child(path) {
                    home.library_folders = home.library_folders.saturating_sub(1);
                }
            }
            Self::RemoveAudiobook { folder, .. } => {
                home.books.retain(|e| !self.removes(&e.book));
                if in_roots(folder) {
                    home.library_books = home.library_books.saturating_sub(1);
                }
            }
            Self::AddEmpty(path) => {
                if home.library_root_count == 1 && is_top_child(path) {
                    home.library_folders += 1;
                }
            }
            Self::Add(book) => {
                if in_roots(&book.path) {
                    home.library_books += 1;
                }
            }
        }
    }
}

/// Whether a moved book still describes the bytes of the entry at its old
/// path. A never-read book has no fingerprint; only the operation's explicit
/// old-path hint and an unchanged stamp identify it.
fn same_linked_bytes(old: Option<&std::path::Path>, existing: &Book, incoming: &Book) -> bool {
    if !incoming.fingerprint.is_empty() || !existing.fingerprint.is_empty() {
        return !incoming.fingerprint.is_empty() && existing.fingerprint == incoming.fingerprint;
    }
    old.is_some_and(|path| path == existing.path) && existing.stamp == incoming.stamp
}

fn fresh_id(b: &Book, used: &std::collections::HashSet<String>) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for &byte in b.path.as_os_str().as_encoded_bytes() {
        hash = (hash ^ byte as u64).wrapping_mul(0x100000001b3);
    }
    let base = format!("{}-{hash:016x}", b.legacy_id);
    let mut id = base.clone();
    let mut suffix = 0;
    while used.contains(&id) {
        suffix += 1;
        id = format!("{base}-{suffix}");
    }
    id
}

/// Keep path identity on an edit; reuse a moved identity only with an unambiguous
/// content match. Legacy state is imported only for a unique filename/size pair.
/// A file at the same path is the same book unless its EPUB identifier names
/// another one: Markdown, PDF, comics and identifier-less EPUBs have no other
/// sign, and an edit changes their content and size. So a folder audiobook
/// keeps its identity as tracks come and go. A folder and a file never pass
/// theirs on at one path, nor does a track to the folder it joins: the file's
/// entry waits, hidden, for when it is a book of its own again.
fn assign_ids(books: &mut [Book], previous: &[Book]) {
    use std::collections::{HashMap, HashSet};
    let mut legacy_counts = HashMap::new();
    let mut fingerprints = HashMap::new();
    for b in books.iter().filter(|b| b.available) {
        *legacy_counts.entry(b.legacy_id.clone()).or_insert(0) += 1;
        if !source::is_linked(&b.path) {
            *fingerprints.entry(b.fingerprint.clone()).or_insert(0) += 1;
        }
    }
    let mut used: HashSet<String> = previous.iter().map(|b| b.id.clone()).collect();
    let mut previous_paths = HashMap::new();
    let mut previous_fingerprints = HashMap::new();
    let previous_legacy: HashSet<_> = previous.iter().map(|b| &b.legacy_id).collect();
    for old in previous {
        previous_paths.entry(&old.path).or_insert(old);
        if !old.fingerprint.is_empty() {
            // Only an unambiguous content match may transfer an identity.
            if source::is_linked(&old.path) {
                continue;
            }
            previous_fingerprints.entry(&old.fingerprint).and_modify(|entry| *entry = None).or_insert(Some(old));
        }
    }
    // Claim unique content before paths: an edited edition at the old path
    // must not steal the moved original's reading state. Reserved IDs prevent
    // fresh books from reusing old state; claims prevent duplicate transfers.
    let mut claimed = HashSet::new();
    let mut assigned = vec![None; books.len()];
    for (slot, b) in assigned.iter_mut().zip(books.iter()) {
        // A tombstone must not out-claim the available book of the same content.
        if b.available
            && !source::is_linked(&b.path)
            && let Some(Some(old)) = previous_fingerprints.get(&b.fingerprint)
            && fingerprints.get(&b.fingerprint) == Some(&1)
            && claimed.insert(old.id.clone())
        {
            *slot = Some(old.id.clone());
        }
    }
    for (slot, b) in assigned.iter_mut().zip(books.iter()) {
        if slot.is_none()
            && let Some(old) = previous_paths.get(&b.path).filter(|old| old.audio.is_some() == b.audio.is_some())
            && ((!b.fingerprint.is_empty() && b.fingerprint == old.fingerprint)
                || (b.fingerprint.is_empty() && old.fingerprint.is_empty() && b.stamp == old.stamp)
                || b.metadata.identifier == old.metadata.identifier)
            && claimed.insert(old.id.clone())
        {
            *slot = Some(old.id.clone());
        }
    }
    for (assigned, b) in assigned.into_iter().zip(books.iter_mut()) {
        if let Some(id) = assigned {
            b.id = id;
        } else if legacy_counts.get(&b.legacy_id) == Some(&1)
            && !used.contains(&b.legacy_id)
            && !previous_legacy.contains(&b.legacy_id)
        {
            b.id = b.legacy_id.clone();
        } else {
            // The source path is only a disambiguator, never the normal identity.
            b.id = fresh_id(b, &used);
        }
        used.insert(b.id.clone());
    }
    // Annotation identity is separate from reading identity. An unambiguous
    // content match wins over the path, because records were made against that
    // content; a same-path replacement keeps the identity only when no moved
    // copy claimed it. Each previous identity goes to at most one book, and a
    // fresh identity never reuses any previous one (its records may still exist).
    let annotation_identity =
        |o: &Book| if o.annotation_id.is_empty() { o.id.clone() } else { o.annotation_id.clone() };
    let reserved: HashSet<String> = previous.iter().map(annotation_identity).collect();
    let mut claimed = HashSet::new();
    let mut assigned: Vec<Option<String>> = vec![None; books.len()];
    for (slot, b) in assigned.iter_mut().zip(books.iter()) {
        if b.available
            && !source::is_linked(&b.path)
            && fingerprints.get(&b.fingerprint) == Some(&1)
            && let Some(Some(old)) = previous_fingerprints.get(&b.fingerprint)
            && claimed.insert(annotation_identity(old))
        {
            *slot = Some(annotation_identity(old));
        }
    }
    for (slot, b) in assigned.iter_mut().zip(books.iter()) {
        if slot.is_none()
            && let Some(old) = previous_paths.get(&b.path).filter(|old| old.audio.is_some() == b.audio.is_some())
            && claimed.insert(annotation_identity(old))
        {
            *slot = Some(annotation_identity(old));
        }
    }
    for (slot, b) in assigned.into_iter().zip(books.iter_mut()) {
        b.annotation_id = slot.unwrap_or_else(|| {
            let mut id = b.id.clone();
            let mut suffix = 0;
            while reserved.contains(&id) || !claimed.insert(id.clone()) {
                suffix += 1;
                id = format!("{}-n{suffix}", b.id);
            }
            id
        });
    }
    let downloaded: HashMap<&str, _> =
        previous.iter().filter_map(|o| Some((o.id.as_str(), o.storyteller.as_ref()?))).collect();
    if !downloaded.is_empty() {
        for b in books.iter_mut().filter(|b| b.storyteller.is_none()) {
            b.storyteller = downloaded.get(b.id.as_str()).map(|&source| source.clone());
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod selection_tests {
    use super::*;
    pub fn book(id: usize) -> Book {
        Book {
            path: format!("/books/{id}.epub").into(),
            id: id.to_string(),
            annotation_id: String::new(),
            legacy_id: id.to_string(),
            fingerprint: id.to_string(),
            fingerprint_attempted: true,
            stamp: Stamp { modified_secs: 10 + id as u64, ..Default::default() },
            metadata: Metadata { title: format!("Title {id}"), authors: String::new(), ..Default::default() },
            error: None,
            cover: Cover::Pending,
            cover_seed: None,
            available: true,
            metadata_pending: false,
            drm_protected: false,
            audio: None,
            storyteller: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{BookState, Store};

    #[test]
    fn version_2_record_loads_with_its_authors_and_is_read_again() {
        let m: Metadata = serde_json::from_str(
            r#"{"title":"T","authors":"Brandon Sanderson","author_sort":"Sanderson, Brandon","version":2}"#,
        )
        .unwrap();
        assert_eq!((m.title.as_str(), m.authors.as_str()), ("T", "Brandon Sanderson"));
        assert!(
            m.creators.is_empty() && m.subjects.is_empty() && m.title_sort.is_empty() && m.page_progression.is_none()
        );
        assert!(m.version < Metadata::VERSION);
    }

    #[test]
    fn old_state_defaults_flags_and_broken_index_preserves_state() -> anyhow::Result<()> {
        let root = std::env::temp_dir().join(format!("verso-library-store-{}", std::process::id()));
        std::fs::create_dir_all(root.join("books"))?;
        let store = Store::at(root.clone());
        std::fs::write(root.join("books/legacy.json"), br#"{"position":"anchor","progress":2500}"#)?;
        let old = store.book("legacy");
        assert_eq!(old.position.0, "anchor");
        assert!(!old.finished && !old.hidden_from_continue);
        store.save_book("legacy", &BookState { finished: true, ..old })?;
        store.save_library(&LibraryIndex::default())?;
        std::fs::write(root.join("library.json.tmp"), b"interrupted")?;
        assert_eq!(store.library().version, LibraryIndex::VERSION);
        let mut book = selection_tests::book(0);
        book.path = "/library/nested/../book.epub".into();
        store.save_library(&LibraryIndex { books: vec![book], ..Default::default() })?;
        assert_eq!(store.library().books[0].path, std::path::Path::new("/library/book.epub"));
        assert_eq!(store.library().books[0].id, "0", "root spelling changes preserve assigned identities");
        std::fs::write(root.join("library.json"), b"invalid")?;
        assert!(store.library().books.is_empty());
        assert!(store.book("legacy").finished);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn books_round_trip_the_drm_flag_and_old_records_default_it() {
        let book = selection_tests::book(0);
        let json = serde_json::to_string(&book).unwrap();
        assert!(!json.contains("drm_protected"), "false is left out: {json}");
        let mut drm = book.clone();
        drm.drm_protected = true;
        let back: Book = serde_json::from_str(&serde_json::to_string(&drm).unwrap()).unwrap();
        assert!(back.drm_protected);
        // A record from before the field (serialized without it) loads as false.
        let old: Book = serde_json::from_str(&json).unwrap();
        assert!(!old.drm_protected);
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;
    use std::collections::HashSet;
    fn book(path: &str, fingerprint: &str) -> Book {
        Book {
            path: path.into(),
            id: String::new(),
            annotation_id: String::new(),
            legacy_id: "legacy".into(),
            fingerprint: fingerprint.into(),
            fingerprint_attempted: true,
            stamp: Stamp::default(),
            metadata: Metadata { identifier: "same-edition".into(), ..Default::default() },
            error: None,
            cover: Cover::Pending,
            cover_seed: None,
            available: true,
            metadata_pending: false,
            drm_protected: false,
            audio: None,
            storyteller: None,
        }
    }
    #[test]
    fn moving_a_pending_linked_book_keeps_its_id_for_undo() {
        let mut index = LibraryIndex::default();
        let mut pending = intake::unread_book("/verso-linked/store/tree-slot/a.epub".as_ref(), Stamp::default());
        let ids = index.reconcile_links(&[(None, pending.clone())], &[]);
        let old = std::mem::replace(&mut pending.path, "/verso-linked/store/tree-slot/New/a.epub".into());
        assert_eq!(index.reconcile_links(&[(Some(old), pending)], &[]), ids);
        assert_eq!(index.books.len(), 1);
    }
    #[test]
    fn received_book_beats_tombstone_of_same_content() {
        let mut tomb = book("/a/old.epub", "one");
        tomb.id = "x".into();
        tomb.available = false;
        let mut index = LibraryIndex { books: vec![tomb], ..Default::default() };
        let added = index.add_book(book("/b/new.epub", "one"));
        assert_eq!(added.id, "x");
        assert_eq!(added.annotation_id, "x");
        assert!(index.books.iter().all(|b| b.available));
    }
    #[test]
    fn incremental_add_book_matches_assign_ids() {
        fn add_via_assign_ids(index: &mut LibraryIndex, mut b: Book) -> Book {
            b.path = collections::normalize(&b.path);
            b.available = true;
            b.metadata_pending = false;
            b.error = None;
            if !b.fingerprint.is_empty() {
                b.fingerprint_attempted = true;
            }
            index.empty_folders.retain(|p| !b.path.starts_with(p));
            let previous = index.books.clone();
            let old_ids: std::collections::HashMap<PathBuf, String> =
                previous.iter().map(|x| (x.path.clone(), x.id.clone())).collect();
            let path = b.path.clone();
            index.books.retain(|x| x.path != path);
            index.books.push(b);
            assign_ids(&mut index.books, &previous);
            let available_ids: HashSet<String> =
                index.books.iter().filter(|x| x.available).map(|x| x.id.clone()).collect();
            index.books.retain(|x| x.available || old_ids.get(&x.path).is_none_or(|id| !available_ids.contains(id)));
            index.books.iter().find(|x| x.path == path).cloned().unwrap()
        }
        let mut seed = vec![
            book("/a/one.epub", "fp-1"),
            book("/a/two.epub", "fp-2"),
            book("/a/tomb.epub", "fp-tomb"),
            book("/a/no-fp.epub", ""),
        ];
        seed[0].legacy_id = "leg-1".into();
        seed[1].legacy_id = "leg-2".into();
        seed[2].legacy_id = "leg-tomb".into();
        seed[3].legacy_id = "leg-nofp".into();
        seed[3].stamp = Stamp { size: 42, modified_secs: 100, modified_nanos: 0 };
        assign_ids(&mut seed, &[]);
        seed[2].available = false;
        let base = LibraryIndex { books: seed, empty_folders: vec!["/a/empty".into()], ..Default::default() };

        // Fresh unique legacy_id, legacy_id collision, tombstone content transfer,
        // same-path edit (same identifier), same-path replacement (different identifier),
        // duplicate fingerprint with an available book, empty-fingerprint same/changed stamp.
        let mut cases = Vec::new();
        let mut fresh = book("/a/empty/new.epub", "fp-new");
        fresh.legacy_id = "leg-new".into();
        cases.push(("fresh", fresh));

        let mut leg_clash = book("/a/clash.epub", "fp-clash");
        leg_clash.legacy_id = "leg-1".into();
        cases.push(("legacy clash", leg_clash));

        let mut tomb_move = book("/b/revived.epub", "fp-tomb");
        tomb_move.legacy_id = "leg-revived".into();
        cases.push(("tombstone transfer", tomb_move));

        let mut same_path_edit = book("/a/one.epub", "fp-1-edited");
        same_path_edit.legacy_id = "leg-1-edited".into();
        cases.push(("same-path edit", same_path_edit));

        let mut same_path_replace = book("/a/two.epub", "fp-2-other");
        same_path_replace.metadata.identifier = "other-book".into();
        same_path_replace.legacy_id = "leg-2".into();
        cases.push(("same-path replacement", same_path_replace));

        let mut dup_fp = book("/a/dup.epub", "fp-1");
        dup_fp.legacy_id = "leg-dup".into();
        cases.push(("duplicate available fingerprint", dup_fp));

        let mut no_fp_same = book("/a/no-fp.epub", "");
        no_fp_same.legacy_id = "leg-nofp".into();
        no_fp_same.stamp = Stamp { size: 42, modified_secs: 100, modified_nanos: 0 };
        no_fp_same.metadata.identifier = "different".into();
        cases.push(("empty fp same stamp", no_fp_same));

        let mut no_fp_diff = book("/a/no-fp.epub", "");
        no_fp_diff.legacy_id = "leg-nofp".into();
        no_fp_diff.stamp = Stamp { size: 99, modified_secs: 200, modified_nanos: 0 };
        no_fp_diff.metadata.identifier = "different".into();
        cases.push(("empty fp diff stamp", no_fp_diff));

        // Check each case independently against `base`, and also sequentially.
        for (name, b) in &cases {
            let mut inc = base.clone();
            let mut full = base.clone();
            let a = inc.add_book(b.clone());
            let e = add_via_assign_ids(&mut full, b.clone());
            assert_eq!(a, e, "{name}");
            assert_eq!(inc, full, "{name}");
        }
        let mut inc = base.clone();
        let mut full = base;
        for (name, b) in cases {
            let a = inc.add_book(b.clone());
            let e = add_via_assign_ids(&mut full, b);
            assert_eq!(a, e, "seq {name}");
            assert_eq!(inc, full, "seq {name}");
        }
    }
    #[test]
    fn unique_legacy_moves_edits_and_collisions() {
        let mut original = vec![book("/a/title.epub", "one")];
        assign_ids(&mut original, &[]);
        assert_eq!(original[0].id, "legacy");
        let mut moved = vec![book("/b/renamed.epub", "one")];
        assign_ids(&mut moved, &original);
        assert_eq!(moved[0].id, "legacy");
        let mut edited = vec![book("/a/title.epub", "new edition")];
        assign_ids(&mut edited, &original);
        assert_eq!(edited[0].id, "legacy");
        // Without identifiers (Markdown, PDF, comics), an edit is told by its path.
        let without_identifier = |mut b: Book| {
            b.metadata.identifier.clear();
            b
        };
        let mut notes = vec![without_identifier(book("/a/notes.md", "one"))];
        assign_ids(&mut notes, &[]);
        let mut edited_notes = vec![without_identifier(book("/a/notes.md", "edited"))];
        assign_ids(&mut edited_notes, &notes);
        assert_eq!(edited_notes[0].id, notes[0].id);
        let mut replacement = vec![book("/a/title.epub", "unrelated bytes")];
        replacement[0].metadata.identifier = "unrelated book".into();
        assign_ids(&mut replacement, &original);
        assert_ne!(replacement[0].id, "legacy");
        assert_eq!(replacement[0].annotation_id, "legacy");
        assert_eq!(moved[0].annotation_id, "legacy");
        let mut moved_replacement = vec![book("/moved/replacement.epub", "unrelated bytes")];
        assign_ids(&mut moved_replacement, &replacement);
        assert_eq!(moved_replacement[0].annotation_id, "legacy");
        let mut collisions = vec![book("/a/title.epub", "one"), book("/b/title.epub", "two")];
        assign_ids(&mut collisions, &[]);
        assert_ne!(collisions[0].id, collisions[1].id);
        assert!(collisions.iter().all(|b| b.id != "legacy"));
        assign_ids(&mut collisions, &original);
        assert_eq!(collisions[0].id, "legacy");
        assert_ne!(collisions[1].id, "legacy");
        let mut ambiguous = vec![book("/a/copy.epub", "one"), book("/b/copy.epub", "one")];
        assign_ids(&mut ambiguous, &original);
        assert!(ambiguous.iter().all(|b| b.id != "legacy"));
        assert_ne!(ambiguous[0].id, ambiguous[1].id);
    }
    #[test]
    fn moved_original_keeps_reading_identity_before_same_path_edition_in_either_order() {
        let mut original = vec![book("/a/title.epub", "one")];
        assign_ids(&mut original, &[]);
        for reverse in [false, true] {
            let mut current = vec![book("/a/title.epub", "new edition"), book("/b/moved.epub", "one")];
            if reverse {
                current.reverse();
            }
            assign_ids(&mut current, &original);
            let moved = current.iter().find(|b| b.path == std::path::Path::new("/b/moved.epub")).unwrap();
            let edited = current.iter().find(|b| b.path == std::path::Path::new("/a/title.epub")).unwrap();
            assert_eq!(moved.id, original[0].id);
            assert_ne!(edited.id, moved.id);
            // Subsequent scans preserve both independently assigned identities.
            let previous = current.clone();
            assign_ids(&mut current, &previous);
            assert_eq!(current, previous);
        }
    }
    #[test]
    fn reading_identity_transfers_repair_duplicate_previous_ids() {
        let mut previous = vec![book("/a/title.epub", "one"), book("/b/title.epub", "two")];
        previous[0].id = "shared".into();
        previous[1].id = "shared".into();
        let mut current = previous.clone();
        assign_ids(&mut current, &previous);
        assert_ne!(current[0].id, current[1].id);
        assert_eq!(current.iter().filter(|b| b.id == "shared").count(), 1);
    }
    #[test]
    fn annotation_identities_stay_unambiguous() {
        let mut original = vec![book("/a/title.epub", "one")];
        assign_ids(&mut original, &[]);
        // Replace the content at A while its old content moves to B in the same
        // rescan: the moved content keeps the records, A gets a fresh identity.
        let mut swapped = vec![book("/a/title.epub", "unrelated bytes"), book("/b/moved.epub", "one")];
        swapped[0].metadata.identifier = "unrelated book".into();
        assign_ids(&mut swapped, &original);
        assert_eq!(swapped[1].annotation_id, "legacy");
        assert_ne!(swapped[0].annotation_id, "legacy");
        // Also when A's edit shares the original EPUB identifier.
        let mut edited = vec![book("/a/title.epub", "new edition"), book("/b/moved.epub", "one")];
        assign_ids(&mut edited, &original);
        assert_eq!(edited[1].annotation_id, "legacy");
        assert_ne!(edited[0].annotation_id, "legacy");
        // Ambiguous copies fall back to the path; nobody else gets the identity.
        let mut copies = vec![book("/a/title.epub", "one"), book("/b/copy.epub", "one")];
        assign_ids(&mut copies, &original);
        assert_eq!(copies[0].annotation_id, "legacy");
        assert_ne!(copies[1].annotation_id, "legacy");
        // A previously reserved identity is never handed out fresh, even after
        // its book disappeared and a new book derives the same reading ID.
        let mut kept = vec![book("/a/title.epub", "unrelated bytes")];
        kept[0].metadata.identifier = "unrelated book".into();
        assign_ids(&mut kept, &original);
        assert_eq!(kept[0].annotation_id, "legacy");
        let mut fresh = vec![book("/c/other.epub", "three")];
        fresh[0].metadata.identifier = "other".into();
        assign_ids(&mut fresh, &kept);
        assert_ne!(fresh[0].annotation_id, "legacy");
        for books in [&swapped, &edited, &copies] {
            let ids: HashSet<_> = books.iter().map(|b| &b.annotation_id).collect();
            assert_eq!(ids.len(), books.len());
        }
    }
    #[test]
    fn path_change_apply_home_updates_recursive_book_counts() {
        let roots = vec![PathBuf::from("/books")];
        let text = format::TextFiles::default();
        let mut home = home::Summary::default();
        home.set_library_counts((1, 2, 5));

        // Moving a book between root and a subfolder leaves the total unchanged.
        PathChange::Move("/books/loose.epub".into(), "/books/Sub/loose.epub".into())
            .apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (2, 5));

        // Removing or adding a nested book updates the recursive total.
        PathChange::Remove("/books/Sub/nested.epub".into()).apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (2, 4));
        PathChange::Add(Box::new(book("/books/Sub/Deep/new.epub", "n"))).apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (2, 5));

        // Markdown files (.md and .markdown) follow the same count rules.
        PathChange::Add(Box::new(book("/books/notes.md", "md"))).apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (2, 6));
        PathChange::Move("/books/notes.md".into(), "/books/Sub/notes.md".into()).apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (2, 6));
        PathChange::Remove("/books/Sub/notes.md".into()).apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (2, 5));
        PathChange::Remove("/books/Sub/essay.markdown".into()).apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (2, 4));

        // Text files count by their name: one the library never lists doesn't.
        PathChange::Remove("/books/Sub/novel.txt".into()).apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (2, 3));
        PathChange::Remove("/books/Sub/README.txt".into()).apply_home(&mut home, &roots, &text);
        let off = format::TextFiles { show: false, ..text };
        PathChange::Remove("/books/Sub/other.txt".into()).apply_home(&mut home, &roots, &off);
        assert_eq!((home.library_folders, home.library_books), (2, 3));
        PathChange::Add(Box::new(book("/books/novel.txt", "txt"))).apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (2, 4));

        // Moving a top-level folder into a subfolder updates the folder count only.
        PathChange::Move("/books/Sub".into(), "/books/Archive/Sub".into()).apply_home(&mut home, &roots, &text);
        assert_eq!((home.library_folders, home.library_books), (1, 4));
    }

    /// Generated rescans and incremental adds agree, and identities never
    /// collide. The previous id set is built by `assign_ids` from an empty
    /// previous (a real scan's output), then a generated current set rescans
    /// against it: reading ids are unique among available books and non-empty,
    /// annotation ids are unique overall and non-empty, a fresh reading id
    /// never reuses an id its book did not inherit by path/content, and
    /// `add_book` of one generated book equals the full `assign_ids`
    /// recomputation (the `add_via_assign_ids` model from
    /// `incremental_add_book_matches_assign_ids`, tombstone eviction included).
    /// `assign_ids(x, x)` is a fixed point, generalizing the hand cases.
    /// Paths are unique within one list, as a scan makes them.
    #[tear_pbt::test]
    fn assign_ids_and_add_book_agree_on_generated_scans() {
        use tear_pbt::prelude::*;

        // Small pools everywhere: collisions are constant, fresh books are
        // common, and paths/fingerprints/legacy ids/identifiers clash often.
        let path = r#gen::constant_from(["/a/one.epub", "/a/two.epub", "/b/one.epub", "/b/three.epub"]);
        let fingerprint = r#gen::constant_from(["", "fp-1", "fp-2"]);
        let legacy = r#gen::constant_from(["leg-1", "leg-2"]);
        let identifier = r#gen::constant_from(["", "same-edition", "other-book"]);
        let stamp_secs = r#gen::u64_range(0..=1u64);
        let stamp_size = r#gen::u64_range(0..=1u64);
        let available = r#gen::bool();
        // (path, fingerprint, legacy, identifier, stamp_secs, stamp_size, available)
        let spec = r#gen::tuple((path, fingerprint, legacy, identifier, stamp_secs, stamp_size, available));
        fn build(spec: (&str, &str, &str, &str, u64, u64, bool)) -> Book {
            let (path, fingerprint, legacy, identifier, secs, size, available) = spec;
            Book {
                path: path.into(),
                id: String::new(),
                annotation_id: String::new(),
                legacy_id: legacy.into(),
                fingerprint: fingerprint.into(),
                fingerprint_attempted: true,
                stamp: Stamp { size, modified_secs: secs, ..Default::default() },
                metadata: Metadata { identifier: identifier.into(), ..Default::default() },
                error: None,
                cover: Cover::Pending,
                cover_seed: None,
                available,
                metadata_pending: false,
                drm_protected: false,
                audio: None,
                storyteller: None,
            }
        }
        fn annotation_identity(b: &Book) -> &str {
            if b.annotation_id.is_empty() { b.id.as_str() } else { b.annotation_id.as_str() }
        }
        // The differential model from `incremental_add_book_matches_assign_ids`.
        fn add_via_assign_ids(index: &mut LibraryIndex, mut b: Book) -> Book {
            b.path = collections::normalize(&b.path);
            b.available = true;
            b.metadata_pending = false;
            b.error = None;
            if !b.fingerprint.is_empty() {
                b.fingerprint_attempted = true;
            }
            index.empty_folders.retain(|p| !b.path.starts_with(p));
            let previous = index.books.clone();
            let old_ids: std::collections::HashMap<PathBuf, String> =
                previous.iter().map(|x| (x.path.clone(), x.id.clone())).collect();
            let path = b.path.clone();
            index.books.retain(|x| x.path != path);
            index.books.push(b);
            assign_ids(&mut index.books, &previous);
            let available_ids: HashSet<String> =
                index.books.iter().filter(|x| x.available).map(|x| x.id.clone()).collect();
            index.books.retain(|x| x.available || old_ids.get(&x.path).is_none_or(|id| !available_ids.contains(id)));
            index.books.iter().find(|x| x.path == path).cloned().unwrap()
        }

        let previous_specs = r#gen::vec(spec.clone(), 0..=5);
        let current_specs = r#gen::vec(spec.clone(), 0..=5);
        let added_spec = spec;
        let inputs = r#gen::tuple((previous_specs, current_specs, added_spec));

        tear_pbt::property(inputs, |cx, (previous_specs, current_specs, added_spec)| {
            let _ = cx;
            let unique = |specs: &[(&'static str, &'static str, &'static str, &'static str, u64, u64, bool)]| {
                let mut paths = HashSet::new();
                specs.iter().filter(|s| paths.insert(s.0)).map(|s| build(*s)).collect::<Vec<Book>>()
            };
            // A realistic previous index: a scan's output, one book tombstoned.
            let mut previous: Vec<Book> = unique(&previous_specs);
            for b in &mut previous {
                b.available = true;
            }
            assign_ids(&mut previous, &[]);
            if let Some(tomb) = previous.iter_mut().find(|b| b.available) {
                tomb.available = false;
            }
            let mut current: Vec<Book> = unique(&current_specs);
            assign_ids(&mut current, &previous);

            // Uniqueness: reading ids among available books, annotation ids
            // overall; both non-empty, so a book state file always has a name.
            let mut seen_ids = HashSet::new();
            let mut seen_annotations = HashSet::new();
            for b in current.iter().filter(|b| b.available) {
                prop_assert!(!b.id.is_empty(), "available book with empty id at {}", b.path.display());
                prop_assert!(seen_ids.insert(b.id.clone()), "duplicate reading id {} (current {current:?})", b.id);
            }
            for b in &current {
                prop_assert!(!b.annotation_id.is_empty(), "book with empty annotation id at {}", b.path.display());
                prop_assert!(
                    seen_annotations.insert(b.annotation_id.clone()),
                    "duplicate annotation id {} (current {current:?})",
                    b.annotation_id
                );
            }

            // Fresh ids never reuse a previous id the book did not inherit:
            // inheritance is by unambiguous content or by the same path.
            let inherited: HashSet<&str> = previous
                .iter()
                .filter(|old| {
                    current
                        .iter()
                        .any(|b| b.path == old.path || (!b.fingerprint.is_empty() && b.fingerprint == old.fingerprint))
                })
                .map(|old| old.id.as_str())
                .collect();
            let previous_ids: HashSet<&str> = previous.iter().map(|old| old.id.as_str()).collect();
            for b in current.iter().filter(|b| b.available) {
                if previous_ids.contains(b.id.as_str()) {
                    prop_assert!(
                        inherited.contains(b.id.as_str()),
                        "fresh book at {} reused unclaimed previous id {} (current {current:?}, previous {previous:?})",
                        b.path.display(),
                        b.id
                    );
                }
            }
            let previous_annotations: HashSet<&str> = previous.iter().map(annotation_identity).collect();
            let inherited_annotations: HashSet<&str> = previous
                .iter()
                .filter(|old| {
                    current
                        .iter()
                        .any(|b| b.path == old.path || (!b.fingerprint.is_empty() && b.fingerprint == old.fingerprint))
                })
                .map(annotation_identity)
                .collect();
            for b in &current {
                if previous_annotations.contains(b.annotation_id.as_str()) {
                    prop_assert!(
                        inherited_annotations.contains(b.annotation_id.as_str()),
                        "book at {} reused unclaimed previous annotation id {}",
                        b.path.display(),
                        b.annotation_id
                    );
                }
            }

            // A rescan of the result against itself changes nothing.
            let mut fixed_point = current.clone();
            assign_ids(&mut fixed_point, &current.clone());
            prop_assert_eq!(fixed_point, current, "assign_ids(x, x) is not a fixed point");

            // Differential: add_book on the previous index equals a full
            // assign_ids recomputation, returned book and whole index.
            let base =
                LibraryIndex { books: previous.clone(), empty_folders: vec!["/a/empty".into()], ..Default::default() };
            let added = build(added_spec);
            let mut inc = base.clone();
            let mut full = base;
            let a = inc.add_book(added.clone());
            let e = add_via_assign_ids(&mut full, added);
            prop_assert_eq!(a, e, "add_book returned book differs from assign_ids");
            prop_assert_eq!(inc, full, "add_book index differs from assign_ids");
        })
        .failure_dir("none")
        .check();
    }

    #[test]
    fn read_metadata_and_read_synopsis_dispatch_by_format() -> anyhow::Result<()> {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures");
        let epub_meta = read_metadata(&fixtures.join("library3.epub"))?;
        assert!(!epub_meta.title.is_empty());
        let md_meta = read_metadata(&fixtures.join("rich.md"))?;
        assert_eq!(md_meta.title, "Field Notes on E-Ink Typography");
        assert_eq!(md_meta.synopsis, Some(true));
        let md_syn = read_synopsis(&fixtures.join("rich.md"))?.expect("rich.md synopsis");
        assert!(md_syn.contains("Practical notes on layouts"));
        let prose_meta = read_metadata(&fixtures.join("prose.markdown"))?;
        assert_eq!(prose_meta.title, "Plain Prose Notes");
        assert_eq!(read_synopsis(&fixtures.join("prose.markdown"))?, None);
        assert_eq!(read_metadata(&fixtures.join("tale.fb2"))?.title, "Сказка о мостах");
        assert!(read_synopsis(&fixtures.join("tale.fbz"))?.is_some_and(|s| s.starts_with("Короткая")));
        assert!(read_metadata(&fixtures.join("markdown-cover.png")).is_err());
        assert!(read_synopsis(&fixtures.join("markdown-cover.png")).is_err());
        Ok(())
    }
}
