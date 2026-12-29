//! Highlights, bookmarks and notes across books, for lists of them (the
//! phone's Notes: every entry, the books with entries, one book's entries).
//! Reads only what manifests committed; edits go through `edit`, which
//! keeps to `owners`'s rule.
//!
//! - **Committed only.** A book's entries are the records its manifest
//!   names. Record files are immutable, so each is read once and kept by id.
//! - **Deleted books.** Every manifest is listed, whether or not its book is
//!   still in the library. A book is named by the library, else by the name
//!   its manifest kept (`Manifest::book`), else by its reading statistics
//!   (`stats/books.json`), else not at all.
//! - **Damage.** An unreadable manifest leaves out its book and an
//!   unreadable or inconsistent record its entry; both are counted
//!   (`Skipped`), and nothing is repaired.
//! - **Bounds.** At most `MAX_BOOKS` manifests and `MAX_ENTRIES` entries
//!   are read (`limited` says when more exist), and larger files than
//!   `MAX_MANIFEST_BYTES` and `MAX_RECORD_BYTES` are skipped as damaged.
//! - **Freshness.** `refresh` reads manifests again only after a commit
//!   (`Owners::saves`), so searching and sorting filter what is loaded.
//!   The lists it returns hold their entries, so a later refresh doesn't
//!   change a list being paged through.
use super::mark::{Color, Style};
use super::{Annotation, Attribution, Kind, Manifest, capped_note, valid_id};
use crate::library::{Book, search::fold};
use crate::store::Store;
use crate::store::audio::Track;
use anyhow::{Result, ensure};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

pub const MAX_BOOKS: usize = 5_000;
pub const MAX_ENTRIES: usize = 50_000;
pub const MAX_MANIFEST_BYTES: u64 = 4 << 20;
pub const MAX_RECORD_BYTES: u64 = 1 << 20;

/// A book with entries: `key` is its annotation identity (the manifest's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteBook {
    pub key: String,
    /// The library entry with this identity; None once deleted.
    pub library_id: Option<String>,
    /// Whether that entry's file is there to open.
    pub available: bool,
    /// Empty when nothing names it.
    pub title: String,
    pub authors: String,
    folded_title: String,
    folded: String,
    /// An audiobook's tracks, by name and length, which its bookmarks are
    /// found in.
    tracks: Vec<(String, u64)>,
}

impl NoteBook {
    fn tracks(&self) -> Vec<Track<'_>> {
        self.tracks.iter().map(|(name, duration_ms)| Track { name, duration_ms: *duration_ms }).collect()
    }
}

/// One record as listed, with what searching and sorting compare.
#[derive(Debug)]
pub struct Entry {
    pub record: Annotation,
    /// Quotation, note and chapter, folded for search.
    folded: String,
    /// The creation time in local time, which sorts as text.
    created: String,
}
impl Entry {
    fn of(record: Annotation) -> Self {
        let folded =
            fold(&format!("{}\n{}\n{}", record.quotation, record.note.as_deref().unwrap_or(""), record.chapter));
        let created = super::created_local(&record.created);
        Self { record, folded, created }
    }
    fn has_note(&self) -> bool {
        self.record.note.as_deref().is_some_and(|n| !n.trim().is_empty())
    }
}

/// An entry in a list: its book, and its place in the book's saved order.
#[derive(Clone, Debug)]
pub struct Item {
    pub book: Arc<NoteBook>,
    pub entry: Arc<Entry>,
    pub saved: usize,
    /// An audio bookmark's track and time into it (`Annotation::audio_position`).
    pub audio: Option<(usize, u64)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skipped {
    pub books: usize,
    pub records: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub highlights: usize,
    pub bookmarks: usize,
    /// Highlights and bookmarks with a note.
    pub notes: usize,
}
impl Counts {
    fn add(&mut self, entry: &Entry) {
        match entry.record.kind {
            Kind::Highlight => self.highlights += 1,
            Kind::Bookmark => self.bookmarks += 1,
        }
        self.notes += usize::from(entry.has_note());
    }
    pub fn entries(&self) -> usize {
        self.highlights + self.bookmarks
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    All,
    /// Entries with a note.
    Notes,
    Highlights,
    Bookmarks,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Newest,
    Oldest,
    /// By book title, then reading order.
    Book,
    /// Reading order: where in the book, then saved order. Audio bookmarks
    /// follow the text entries, by track and time.
    Reading,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BookSort {
    /// The newest entry first.
    #[default]
    Recent,
    /// The most entries first.
    Entries,
    Title,
}

/// How an export writes a query's entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Text,
}

/// An export of one query's entries: the text to show, copy, save or share,
/// and the file name to suggest for it.
#[derive(Clone, Debug)]
pub struct Export {
    /// The file name to suggest, without a directory.
    pub file_name: String,
    /// The formatted entries within [`MAX_EXPORT_BYTES`]: whole ones,
    /// except that the first entry's quotation and note are cut at a char
    /// boundary when it alone is over the cap. The header adds a few more
    /// bytes.
    pub text: String,
    /// The entries the query found.
    pub total: usize,
    /// The entries `text` holds; fewer than `total` when the cap cut it short.
    pub included: usize,
    pub truncated: bool,
}

/// The most an export's entries may take, in bytes. Whole entries only, so
/// the text stays valid; when the first entry alone is over this, its
/// quotation and note are cut at a char boundary to fit, and the header is
/// built to fit beside them.
pub const MAX_EXPORT_BYTES: usize = 256 << 10;

#[derive(Clone, Debug, Default)]
pub struct Query {
    /// One book's entries (its key), or every book's.
    pub book: Option<String>,
    pub show: Show,
    /// Highlights of one colour; bookmarks have none.
    pub color: Option<Color>,
    /// Words in the quotation, note, chapter, title or authors.
    pub text: String,
    pub sort: Sort,
}

/// A query's entries, sorted, and the counts of the scope and text before
/// `show` and `color` narrow it.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub items: Vec<Item>,
    pub counts: Counts,
}

#[derive(Clone, Debug)]
pub struct BookLine {
    pub book: Arc<NoteBook>,
    pub counts: Counts,
    /// The newest entry's local creation time.
    pub latest: String,
}

/// One manifest as read.
struct Loaded {
    key: String,
    /// The name the manifest or the statistics kept.
    kept: Option<Attribution>,
    records: Vec<Arc<Entry>>,
}

#[derive(Default)]
pub struct Notes {
    loaded: Vec<Loaded>,
    books: Vec<Arc<NoteBook>>,
    /// Records by id: their files never change.
    cache: HashMap<String, Arc<Entry>>,
    pub skipped: Skipped,
    /// More manifests or entries exist than were read.
    pub limited: bool,
    /// `Owners::saves` when the manifests were last read.
    saves: Option<u64>,
}

/// The file's bytes, or None when it is larger than `cap`.
fn read_capped(path: &Path, cap: u64) -> std::io::Result<Option<Vec<u8>>> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > cap {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(cap + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= cap).then_some(bytes))
}

/// How many entries a book's committed manifest names, read as the lists
/// read it (capped, no record files); 0 when it has none or can't be read.
pub fn count(store: &Store, key: &str) -> usize {
    read_manifest(store, key).map_or(0, |m| m.records.iter().collect::<HashSet<_>>().len())
}

fn read_manifest(store: &Store, key: &str) -> Option<Manifest> {
    let path = super::manifest_path(store, key).ok()?;
    let bytes = read_capped(&path, MAX_MANIFEST_BYTES).ok()??;
    let manifest: Manifest = serde_json::from_slice(&bytes).ok()?;
    (manifest.version == 1).then_some(manifest)
}

fn read_record(dir: &Path, key: &str, id: &str) -> Option<Annotation> {
    if !valid_id(id) {
        return None;
    }
    let bytes = read_capped(&dir.join(format!("{id}.json")), MAX_RECORD_BYTES).ok()??;
    let record: Annotation = serde_json::from_slice(&bytes).ok()?;
    (record.version == 1 && record.id == id && record.book == key).then_some(record)
}

/// Compares two saved positions as text, with runs of digits as numbers,
/// which follows the book for its paths (`/body/DocFragment[12]/…/text().4`)
/// and page positions.
pub fn reading_order(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        match (a.first(), b.first()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let digits = |s: &[u8]| s.iter().take_while(|c| c.is_ascii_digit()).count();
                let (n, m) = (digits(a), digits(b));
                let trim = |s: &[u8]| -> usize { s.iter().take_while(|&&c| c == b'0').count() };
                let (x, y) = (&a[trim(&a[..n]).min(n)..n], &b[trim(&b[..m]).min(m)..m]);
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
                if order != Ordering::Equal {
                    return order;
                }
                a = &a[n..];
                b = &b[m..];
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(y);
                }
                a = &a[1..];
                b = &b[1..];
            }
        }
    }
}

impl Notes {
    /// Reads the manifests again if anything was committed since the last
    /// read, and names each book from `library` (or what was kept). Cheap
    /// when nothing was committed.
    pub fn refresh(&mut self, store: &Store, library: &[Book]) {
        // Read before the files: a commit while they are read shows next time.
        let saves = store.annotation_owners().saves();
        if self.saves != Some(saves) {
            self.read(store);
            self.saves = Some(saves);
        }
        self.name(store, library);
    }

    /// Whether a commit happened since the manifests were read.
    pub fn outdated(&self, store: &Store) -> bool {
        self.saves != Some(store.annotation_owners().saves())
    }

    fn read(&mut self, store: &Store) {
        let mut keys: Vec<String> = super::manifest_ids(store).unwrap_or_default().into_iter().collect();
        keys.sort();
        self.limited = keys.len() > MAX_BOOKS;
        keys.truncate(MAX_BOOKS);
        let dir = store.annotation_dir();
        let mut skipped = Skipped::default();
        let mut cache = HashMap::new();
        let mut loaded = Vec::with_capacity(keys.len());
        let mut entries = 0;
        let mut stats: Option<crate::stats::store::Books> = None;
        for key in keys {
            let Some(manifest) = read_manifest(store, &key) else {
                skipped.books += 1;
                continue;
            };
            let mut records = Vec::with_capacity(manifest.records.len().min(MAX_ENTRIES - entries));
            // A damaged manifest can name an id twice: list it once.
            let mut seen = HashSet::new();
            for id in manifest.records.iter().filter(|id| seen.insert(id.as_str())) {
                if entries == MAX_ENTRIES {
                    self.limited = true;
                    break;
                }
                let entry = match self.cache.get(id).filter(|e| e.record.book == key) {
                    Some(entry) => Some(entry.clone()),
                    None => read_record(&dir, &key, id).map(|r| Arc::new(Entry::of(r))),
                };
                match entry {
                    Some(entry) => {
                        cache.insert(id.clone(), entry.clone());
                        records.push(entry);
                        entries += 1;
                    }
                    None => skipped.records += 1,
                }
            }
            let kept = manifest.book.filter(|a| !a.title.trim().is_empty()).or_else(|| {
                let books = stats.get_or_insert_with(|| crate::stats::store::read_books(&store.root()));
                let named = books.books.get(&key)?;
                (!named.title.trim().is_empty())
                    .then(|| Attribution { title: named.title.clone(), authors: named.authors.clone() })
            });
            loaded.push(Loaded { key, kept, records });
        }
        self.cache = cache;
        self.loaded = loaded;
        self.skipped = skipped;
    }

    fn name(&mut self, store: &Store, library: &[Book]) {
        let mut by_key: HashMap<&str, &Book> = HashMap::new();
        for book in library {
            let key = if book.annotation_id.is_empty() { &book.id } else { &book.annotation_id };
            let slot = by_key.entry(key.as_str()).or_insert(book);
            if book.available && !slot.available {
                *slot = book;
            }
        }
        self.books = self
            .loaded
            .iter()
            .map(|l| {
                let found = by_key.get(l.key.as_str());
                let (title, authors) = match (found, &l.kept) {
                    (Some(book), _) => (book.title(), book.metadata.authors.clone()),
                    (None, Some(kept)) => (kept.title.clone(), kept.authors.clone()),
                    (None, None) => Default::default(),
                };
                Arc::new(NoteBook {
                    key: l.key.clone(),
                    library_id: found.map(|b| b.id.clone()),
                    available: found.is_some_and(|b| b.available),
                    folded_title: fold(&title),
                    folded: fold(&format!("{title}\n{authors}")),
                    title,
                    authors,
                    tracks: found.map_or_else(Vec::new, |b| super::audio::known_tracks(store, b)),
                })
            })
            .collect();
    }

    pub fn book(&self, key: &str) -> Option<&Arc<NoteBook>> {
        self.books.iter().find(|b| b.key == key)
    }

    /// The key of the library book `id` has entries under, if any.
    pub fn key_of(&self, id: &str) -> Option<&str> {
        self.books.iter().find(|b| b.library_id.as_deref() == Some(id)).map(|b| b.key.as_str())
    }

    /// Each book's entries matching `text` (all when empty), with its book.
    fn matching<'a>(&'a self, book: Option<&'a str>, text: &'a str) -> impl Iterator<Item = Item> + 'a {
        let words: Vec<String> = fold(text).split_whitespace().map(str::to_owned).collect();
        self.loaded.iter().zip(&self.books).filter(move |(l, _)| book.is_none_or(|k| k == l.key)).flat_map(
            move |(l, b)| {
                let words = words.clone();
                let tracks = b.tracks();
                l.records.iter().enumerate().filter_map(move |(saved, entry)| {
                    let found =
                        words.iter().all(|w| entry.folded.contains(w.as_str()) || b.folded.contains(w.as_str()));
                    found.then(|| {
                        let audio = entry.record.audio_position(&tracks);
                        Item { book: b.clone(), entry: entry.clone(), saved, audio }
                    })
                })
            },
        )
    }

    /// The entries `query` asks for, sorted.
    pub fn find(&self, query: &Query) -> Found {
        let mut counts = Counts::default();
        let color = query.color.filter(|_| query.show != Show::Bookmarks);
        let mut items: Vec<Item> = self
            .matching(query.book.as_deref(), &query.text)
            .inspect(|item| counts.add(&item.entry))
            .filter(|item| {
                let e = &item.entry;
                let kind = e.record.kind;
                let shown = match query.show {
                    Show::All => true,
                    Show::Notes => e.has_note(),
                    Show::Highlights => kind == Kind::Highlight,
                    Show::Bookmarks => kind == Kind::Bookmark,
                };
                shown && color.is_none_or(|c| kind == Kind::Highlight && e.record.color == c)
            })
            .collect();
        let reading = |a: &Item, b: &Item| {
            // None, a text entry, comes first.
            a.audio
                .cmp(&b.audio)
                .then_with(|| reading_order(&a.entry.record.range.start.0, &b.entry.record.range.start.0))
                .then(a.saved.cmp(&b.saved))
        };
        let by_book = |a: &Item, b: &Item| {
            let title = |i: &Item| (i.book.folded_title.is_empty(), i.book.folded_title.clone());
            title(a).cmp(&title(b)).then_with(|| a.book.key.cmp(&b.book.key))
        };
        items.sort_by(|a, b| match query.sort {
            Sort::Newest => {
                b.entry.created.cmp(&a.entry.created).then_with(|| by_book(a, b)).then_with(|| reading(a, b))
            }
            Sort::Oldest => {
                a.entry.created.cmp(&b.entry.created).then_with(|| by_book(a, b)).then_with(|| reading(a, b))
            }
            Sort::Book | Sort::Reading => by_book(a, b).then_with(|| reading(a, b)),
        });
        Found { items, counts }
    }

    /// The books with entries matching `text`, with their counts.
    pub fn books(&self, text: &str, sort: BookSort) -> Vec<BookLine> {
        let mut lines: Vec<BookLine> = Vec::new();
        for item in self.matching(None, text) {
            if lines.last().is_none_or(|l| l.book.key != item.book.key) {
                lines.push(BookLine { book: item.book.clone(), counts: Counts::default(), latest: String::new() });
            }
            let line = lines.last_mut().expect("pushed above");
            line.counts.add(&item.entry);
            if item.entry.created > line.latest {
                line.latest.clone_from(&item.entry.created);
            }
        }
        let title = |l: &BookLine| (l.book.folded_title.is_empty(), l.book.folded_title.clone(), l.book.key.clone());
        lines.sort_by(|a, b| match sort {
            BookSort::Recent => b.latest.cmp(&a.latest).then_with(|| title(a).cmp(&title(b))),
            BookSort::Entries => b.counts.entries().cmp(&a.counts.entries()).then_with(|| title(a).cmp(&title(b))),
            BookSort::Title => title(a).cmp(&title(b)),
        });
        lines
    }

    /// Formats the entries `query` asks for as an export, filtered like a
    /// list. A one-book export reads in reading order and a cross-book one by
    /// book title, so each book's chapters stay together, whatever the list's
    /// sort. `MAX_EXPORT_BYTES` bounds the entries; `truncated` says the text
    /// left some out or cut the first entry short.
    pub fn export(&self, query: &Query, format: ExportFormat) -> Export {
        let scoped = query.book.as_deref().and_then(|key| self.book(key)).map(|b| b.as_ref());
        let sort = if query.book.is_some() { Sort::Reading } else { Sort::Book };
        let found = self.find(&Query { sort, ..query.clone() });
        let file_name = export_file_name(scoped.map(|b| b.title.as_str()), format);
        let exported = super::exported_now();
        // The header is part of the budget: its length is known before the
        // entries are, and when the cap cuts the list short it is rebuilt
        // from what stayed in (always shorter, so the text still fits).
        let mut header = match format {
            ExportFormat::Markdown => markdown_header(scoped, &counts_of(&found.items), &exported),
            ExportFormat::Text => String::new(),
        };
        let budget = MAX_EXPORT_BYTES.saturating_sub(header.len());
        // Plain text joins entries with a blank line; Markdown entries carry
        // their own spacing.
        let separator = usize::from(format == ExportFormat::Text) * 2;
        let mut chunks: Vec<String> = Vec::new();
        let mut counts = Counts::default();
        let mut len = 0;
        let mut last_book: Option<String> = None;
        let mut last_chapter: Option<String> = None;
        let mut cut = false;
        for item in &found.items {
            let chunk = match format {
                ExportFormat::Markdown => {
                    markdown_entry(item, &item.entry.record, scoped.is_some(), &mut last_book, &mut last_chapter)
                }
                ExportFormat::Text => text_entry(item, &item.entry.record),
            };
            if chunks.is_empty() {
                if chunk.len() > budget {
                    // The first entry alone is over the cap: keep it with its
                    // quotation and note cut so the text still fits.
                    let (chunk, shortened) = cut_first_entry(item, format, scoped.is_some(), budget);
                    counts.add(&item.entry);
                    chunks.push(chunk);
                    cut = shortened;
                    break;
                }
                len = chunk.len();
                counts.add(&item.entry);
                chunks.push(chunk);
                continue;
            }
            if len + separator + chunk.len() > budget {
                break;
            }
            len += separator + chunk.len();
            counts.add(&item.entry);
            chunks.push(chunk);
        }
        let total = found.items.len();
        let included = chunks.len();
        let truncated = included < total || cut;
        if truncated && format == ExportFormat::Markdown {
            header = markdown_header(scoped, &counts, &exported);
        }
        let text = match format {
            ExportFormat::Markdown => format!("{header}{}", chunks.concat()),
            ExportFormat::Text => chunks.join("\n\n"),
        };
        Export { file_name, text, total, included, truncated }
    }
}

/// The first entry's chunk cut to `budget` bytes. The note is the reader's
/// own writing, so the quotation is cut first, then the note, then the
/// chapter heading, all at char boundaries; `true` says the text holds less
/// than the whole entry.
fn cut_first_entry(item: &Item, format: ExportFormat, scoped: bool, budget: usize) -> (String, bool) {
    let record = &item.entry.record;
    let render = |record: &Annotation| {
        let mut last_book = None;
        let mut last_chapter = None;
        match format {
            ExportFormat::Markdown => markdown_entry(item, record, scoped, &mut last_book, &mut last_chapter),
            ExportFormat::Text => text_entry(item, record),
        }
    };
    if let Some(quotation) = fit_prefix(&render, record, &record.quotation, |r, q| r.quotation = q, budget) {
        let mut cut = record.clone();
        cut.quotation = quotation;
        return (render(&cut), true);
    }
    let mut empty = record.clone();
    empty.quotation = String::new();
    if let Some(note) =
        record.note.as_deref().and_then(|note| fit_prefix(&render, &empty, note, |r, n| r.note = Some(n), budget))
    {
        let mut cut = empty.clone();
        cut.note = Some(note);
        return (render(&cut), true);
    }
    let mut bare = empty;
    bare.note = None;
    if let Some(chapter) = fit_prefix(&render, &bare, &record.chapter, |r, c| r.chapter = c, budget) {
        let mut cut = bare.clone();
        cut.chapter = chapter;
        return (render(&cut), true);
    }
    // The headings and footer alone are over the budget: cut the rendered
    // text itself, so the cap still holds.
    let text = render(&bare);
    (text[..char_boundary(&text, budget)].to_owned(), true)
}

/// The longest prefix of `text` that keeps `render` within `budget`,
/// cut at a char boundary. None when even an empty `text` is over it.
fn fit_prefix(
    render: &impl Fn(&Annotation) -> String,
    record: &Annotation,
    text: &str,
    set: impl Fn(&mut Annotation, String),
    budget: usize,
) -> Option<String> {
    let mut candidate = record.clone();
    set(&mut candidate, String::new());
    if render(&candidate).len() > budget {
        return None;
    }
    // The search is over characters: a longer prefix never renders shorter.
    let (mut lo, mut hi) = (0, text.chars().count());
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        set(&mut candidate, text[..byte_at(text, mid)].to_owned());
        if render(&candidate).len() <= budget {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let end = byte_at(text, lo);
    set(&mut candidate, text[..end].to_owned());
    Some(text[..end].to_owned())
}

/// The byte index of the `n`th character, or the text's length past the end.
fn byte_at(text: &str, n: usize) -> usize {
    text.char_indices().nth(n).map_or(text.len(), |(i, _)| i)
}

/// The largest char boundary in `text` at or below `at`.
fn char_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The counts of the entries an export holds.
fn counts_of(items: &[Item]) -> Counts {
    let mut counts = Counts::default();
    for item in items {
        counts.add(&item.entry);
    }
    counts
}

/// An export's Markdown header: the book (or "Verso Notes"), its author, and
/// the counts of what the text holds.
fn markdown_header(scoped: Option<&NoteBook>, counts: &Counts, exported: &str) -> String {
    let mut out = String::new();
    match scoped {
        Some(book) => {
            out.push_str(&format!("# {}\n\n", book_name(book)));
            let author = super::export::one_line(&book.authors);
            if !author.is_empty() {
                out.push_str(&format!("{author}\n\n"));
            }
        }
        None => out.push_str("# Verso Notes\n\n"),
    }
    let mut parts: Vec<String> = Vec::new();
    if counts.highlights > 0 {
        parts.push(super::export::count(counts.highlights, "highlight", "highlights"));
    }
    if counts.bookmarks > 0 {
        parts.push(super::export::count(counts.bookmarks, "bookmark", "bookmarks"));
    }
    if counts.notes > 0 {
        parts.push(super::export::count(counts.notes, "note", "notes"));
    }
    if parts.is_empty() {
        parts.push(super::export::count(0, "highlight", "highlights"));
    }
    out.push_str(&format!("*{} · exported from Verso on {exported}*\n", parts.join(" · ")));
    out
}

/// One entry's Markdown, with the book and chapter headings that start it.
/// `last_book` and `last_chapter` carry the previous entry's so consecutive
/// ones share a heading; a one-book export has no book heading.
fn markdown_entry(
    item: &Item,
    record: &Annotation,
    scoped: bool,
    last_book: &mut Option<String>,
    last_chapter: &mut Option<String>,
) -> String {
    let mut out = String::new();
    let book = &item.book;
    if !scoped && last_book.as_deref() != Some(book.key.as_str()) {
        out.push_str(&format!("\n## {}\n", book_name(book)));
        *last_book = Some(book.key.clone());
        *last_chapter = None;
    }
    // As `export::markdown` heads audio bookmarks.
    let audio = item.audio.map(|(_, ms)| super::audio::label(ms, &record.chapter));
    let level = if scoped { "##" } else { "###" };
    if audio.is_some() {
        if last_chapter.take().is_some() {
            out.push_str(&format!("\n{level} Audio bookmarks\n"));
        }
    } else {
        let chapter = super::export::one_line(&record.chapter);
        if last_chapter.as_deref() != Some(chapter.as_str()) {
            out.push_str(&format!("\n{level} {}\n", chapter_name(&chapter)));
            *last_chapter = Some(chapter);
        }
    }
    out.push('\n');
    if let Some(label) = audio {
        out.push_str(&format!("**Bookmark** · {label}{}\n", super::export::spoken(&record.quotation)));
    } else if record.kind == Kind::Bookmark {
        out.push_str("**Bookmark**");
        let words = super::export::one_line(&record.quotation);
        if !words.is_empty() {
            out.push_str(&format!(" — \"{words}…\""));
        }
        out.push('\n');
    }
    for line in record.quotation.trim().lines().filter(|_| record.kind == Kind::Highlight) {
        let line = line.trim_end();
        out.push_str(if line.is_empty() { ">\n" } else { "> " });
        if !line.is_empty() {
            out.push_str(line);
            out.push('\n');
        }
    }
    if let Some(note) = record.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        out.push_str(&format!("\n**Note:** {note}\n"));
    }
    let created = Some(super::created_local(&record.created)).filter(|c| !c.is_empty());
    // A yellow fill, the default, goes unnamed.
    let styled = (record.kind == Kind::Highlight && (record.style, record.color) != Default::default())
        .then(|| format!("{} · {}", record.style.name(), record.color.name()));
    let footer: Vec<String> = [styled, created].into_iter().flatten().collect();
    if !footer.is_empty() {
        out.push_str(&format!("\n*{}*\n", footer.join(" · ")));
    }
    out
}

/// One entry's plain text: the book and chapter, the words or bookmark, and
/// the note, with a blank line between entries.
fn text_entry(item: &Item, record: &Annotation) -> String {
    let mut out = book_name(&item.book);
    let chapter = super::export::one_line(&record.chapter);
    if !chapter.is_empty() && item.audio.is_none() {
        out.push_str(&format!(" · {chapter}"));
    }
    out.push('\n');
    if let Some((_, ms)) = item.audio {
        let label = super::audio::label(ms, &record.chapter);
        out.push_str(&format!("Bookmark · {label}{}\n", super::export::spoken(&record.quotation)));
    } else if record.kind == Kind::Bookmark {
        out.push_str("Bookmark");
        let words = super::export::one_line(&record.quotation);
        if !words.is_empty() {
            out.push_str(&format!(" — \"{words}\""));
        }
        out.push('\n');
    } else {
        for line in record.quotation.trim().lines() {
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    if let Some(note) = record.note.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        out.push_str(&format!("Note: {note}\n"));
    }
    out.trim_end().to_owned()
}

/// A book's name as an export heading: one line, never empty.
fn book_name(book: &NoteBook) -> String {
    let title = super::export::one_line(&book.title);
    if title.is_empty() { "Untitled".into() } else { title }
}

/// A chapter as a heading: one line, never empty.
fn chapter_name(chapter: &str) -> &str {
    if chapter.is_empty() { "Untitled chapter" } else { chapter }
}

/// The file name to suggest for an export: the book's title (or "Verso
/// Notes"), made safe, with the format's extension.
fn export_file_name(title: Option<&str>, format: ExportFormat) -> String {
    let suffix = match format {
        ExportFormat::Markdown => ".md",
        ExportFormat::Text => ".txt",
    };
    let mut name = super::export::safe_title(title.unwrap_or("Verso Notes"));
    // FAT filenames are limited to 255 bytes, including the extension.
    while name.len() > 255usize.saturating_sub(suffix.len()) {
        name.pop();
    }
    name = name.trim_end().to_owned();
    format!("{name}{suffix}")
}

/// A change to one saved entry from outside the reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// None or blank removes the note.
    Note(Option<String>),
    /// Highlights only; None keeps what the record has.
    Style(Option<Style>, Option<Color>),
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edited {
    /// Committed: the replacement record's id, None for a removal.
    Saved(Option<String>),
    /// Nothing to change.
    Unchanged,
    /// No such entry in the committed manifest (or a bookmark's style).
    Missing,
    /// A reader holds the book: send the edit to it.
    Held,
}

/// Applies `edit` to record `id` of book `key` and commits it, unless a
/// reader holds the book. `name` names the book in the manifest when it is
/// still in the library; otherwise the kept name stays.
pub fn edit(store: &Store, key: &str, id: &str, edit: &Edit, name: Option<Attribution>) -> Result<Edited> {
    let owners = store.annotation_owners().clone();
    let result = owners.edit(key, || -> Result<Edited> {
        let mut c = super::Collection::load(store, key)?;
        let Some(index) = c.records.iter().position(|a| a.id == id) else { return Ok(Edited::Missing) };
        let record = &c.records[index];
        let next = match edit {
            Edit::Remove => None,
            Edit::Note(note) => {
                let note = note.as_deref().and_then(capped_note);
                if note == record.note {
                    return Ok(Edited::Unchanged);
                }
                Some(record.with_note(note))
            }
            Edit::Style(style, color) => {
                if record.kind != Kind::Highlight {
                    return Ok(Edited::Missing);
                }
                let (style, color) = (style.unwrap_or(record.style), color.unwrap_or(record.color));
                if (record.style, record.color) == (style, color) {
                    return Ok(Edited::Unchanged);
                }
                Some(record.with_style(style, color))
            }
        };
        let replacement = next.as_ref().map(|n| n.id.clone());
        match next {
            Some(next) => ensure!(c.replace(id, next), "the entry went"),
            None => c.remove(id),
        }
        if let Some(name) = name {
            c.manifest.book = Some(name);
        }
        c.commit(store, key)?;
        Ok(Edited::Saved(replacement))
    });
    result.unwrap_or(Ok(Edited::Held))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotations::{Collection, tests::record};
    use crate::document::Position;

    fn entry(book: &str, id: &str, start: &str, created: &str) -> Annotation {
        let mut a = record(id);
        a.book = book.into();
        a.range.start = Position(start.into());
        a.created = created.into();
        a.note = None;
        a
    }

    fn commit(store: &Store, key: &str, name: Option<&str>, records: Vec<Annotation>) {
        let mut c = Collection::load(store, key).unwrap();
        for r in records {
            c.add(r);
        }
        c.manifest.book = name.map(|t| Attribution { title: t.into(), authors: "Someone".into() });
        c.commit(store, key).unwrap();
    }

    fn in_library(id: &str, key: &str, title: &str) -> Book {
        let mut book = crate::library::selection_tests::book(0);
        (book.id, book.annotation_id, book.metadata.title) = (id.into(), key.into(), title.into());
        book
    }

    fn quotes(found: &[Item]) -> Vec<&str> {
        found.iter().map(|i| i.entry.record.id.as_str()).collect()
    }

    #[test]
    fn lists_committed_entries_of_every_book_skipping_damage_and_naming_deleted_books() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        commit(&store, "a", Some("Dune"), vec![entry("a", "a1", "/p[1]", "x"), entry("a", "a2", "/p[2]", "x")]);
        let b = ["b1", "b2", "b3", "b4", "b5"].map(|id| entry("b", id, "/p", "x"));
        commit(&store, "b", None, b.to_vec());
        commit(&store, "d", None, vec![entry("d", "d1", "/p", "x")]);
        let records = store.annotation_dir();
        std::fs::remove_file(records.join("b2.json"))?;
        std::fs::write(records.join("b3.json"), b"{broken")?;
        std::fs::write(records.join("b4.json"), serde_json::to_vec(&entry("other", "b4", "/p", "x"))?)?;
        let mut long = entry("b", "b5", "/p", "x");
        long.quotation = "x".repeat(MAX_RECORD_BYTES as usize);
        std::fs::write(records.join("b5.json"), serde_json::to_vec(&long)?)?;
        // A damaged manifest naming one entry twice lists it once.
        let manifest_a = records.join("book-a.json");
        let mut m: Manifest = serde_json::from_slice(&std::fs::read(&manifest_a)?)?;
        m.records.push("a1".into());
        std::fs::write(&manifest_a, serde_json::to_vec(&m)?)?;
        assert_eq!(count(&store, "a"), 2);
        // Written but never committed: not an entry.
        std::fs::write(records.join("orphan.json"), serde_json::to_vec(&entry("a", "orphan", "/p", "x"))?)?;
        std::fs::write(records.join("book-c.json"), b"{not a manifest")?;
        // A book only its reading statistics still name.
        let mut stats = crate::stats::store::Books::default();
        stats.books.insert("d".into(), crate::stats::store::BookRecord { title: "Emma".into(), ..Default::default() });
        std::fs::create_dir_all(crate::stats::store::dir(&store.root()))?;
        crate::store::atomic(&crate::stats::store::dir(&store.root()).join("books.json"), &stats)?;

        let mut notes = Notes::default();
        notes.refresh(&store, &[in_library("lib-b", "b", "Persuasion")]);
        assert_eq!(notes.skipped, Skipped { books: 1, records: 4 });
        let found = notes.find(&Query { sort: Sort::Book, ..Default::default() });
        assert_eq!(quotes(&found.items), ["a1", "a2", "d1", "b1"]);
        let named = |key: &str| {
            let b = notes.book(key).unwrap();
            (b.title.as_str(), b.library_id.as_deref(), b.available)
        };
        assert_eq!(named("a"), ("Dune", None, false), "deleted: the name its manifest kept");
        assert_eq!(named("b"), ("Persuasion", Some("lib-b"), true), "the library's name first");
        assert_eq!(named("d"), ("Emma", None, false), "else the statistics'");
        assert_eq!(notes.key_of("lib-b"), Some("b"));
        Ok(())
    }

    #[test]
    fn queries_filter_by_scope_kind_colour_and_words_and_sort_entries_and_books() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let mut noted = entry("a", "a-noted", "/body/p[10]/text().2", "2026-11-15 10:00:00 UTC");
        noted.note = Some("Café talk".into());
        let mut blue = entry("a", "a-blue", "/body/p[9]/text().30", "2026-11-17 10:00:00 UTC");
        blue.color = Color::Blue;
        let mut mark = entry("a", "a-mark", "/body/p[2]", "2026-11-16 10:00:00 UTC");
        mark.kind = Kind::Bookmark;
        commit(&store, "a", Some("Zola"), vec![noted, blue, mark]);
        let mut older = entry("b", "b-old", "/body/p[1]", "2026-11-01");
        older.chapter = "Preface".into();
        commit(&store, "b", Some("Austen"), vec![older, entry("b", "b-new", "/body/p[3]", "2026-11-20 08:00:00")]);
        let mut notes = Notes::default();
        notes.refresh(&store, &[]);

        let find = |query: Query| quotes(&notes.find(&query).items).join(" ");
        let sorted = |sort| find(Query { sort, ..Default::default() });
        assert_eq!(sorted(Sort::Newest), "b-new a-blue a-mark a-noted b-old");
        assert_eq!(sorted(Sort::Oldest), "b-old a-noted a-mark a-blue b-new");
        assert_eq!(sorted(Sort::Book), "b-old b-new a-mark a-blue a-noted", "titles, then where in the book");
        let scoped = |show, color| {
            find(Query { book: Some("a".into()), show, color, sort: Sort::Reading, ..Default::default() })
        };
        assert_eq!(scoped(Show::All, None), "a-mark a-blue a-noted");
        assert_eq!(scoped(Show::Notes, None), "a-noted");
        assert_eq!(scoped(Show::Highlights, None), "a-blue a-noted");
        assert_eq!(scoped(Show::Bookmarks, Some(Color::Blue)), "a-mark", "bookmarks have no colour to filter");
        assert_eq!(scoped(Show::All, Some(Color::Blue)), "a-blue");
        let words = |text: &str| find(Query { text: text.into(), ..Default::default() });
        assert_eq!(words("cafe"), "a-noted", "folded like library search");
        assert_eq!(words("preface"), "b-old");
        assert_eq!(words("AUSTEN someone"), "b-new b-old", "every word, in the entry or its book");
        let found = notes.find(&Query { book: Some("a".into()), show: Show::Notes, ..Default::default() });
        assert_eq!(found.counts, Counts { highlights: 2, bookmarks: 1, notes: 1 }, "counted before narrowing");

        let books = |text: &str, sort| {
            notes.books(text, sort).iter().map(|l| format!("{}{}", l.book.key, l.counts.entries())).collect::<Vec<_>>()
        };
        assert_eq!(books("", BookSort::Recent), ["b2", "a3"]);
        assert_eq!(books("", BookSort::Entries), ["a3", "b2"]);
        assert_eq!(books("", BookSort::Title), ["b2", "a3"]);
        assert_eq!(books("talk", BookSort::Title), ["a1"]);
        Ok(())
    }

    #[test]
    fn reading_order_compares_numbers_by_value() {
        assert_eq!(reading_order("/p[9]/text().30", "/p[10]/text().2"), Ordering::Less);
        assert_eq!(reading_order("/p[2]/text().07", "/p[2]/text().7"), Ordering::Equal);
        assert_eq!(reading_order("page-3", "page-12"), Ordering::Less);
        assert_eq!(reading_order("/p[2]", "/p[2]/text().0"), Ordering::Less);
    }

    #[test]
    fn a_list_stays_as_found_while_commits_wait_for_the_next_refresh() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        commit(&store, "a", None, vec![entry("a", "one", "/p[1]", "1"), entry("a", "two", "/p[2]", "2")]);
        let mut notes = Notes::default();
        notes.refresh(&store, &[]);
        let query = Query { sort: Sort::Reading, ..Default::default() };
        let listed = notes.find(&query).items;
        assert!(!notes.outdated(&store));

        let mut c = Collection::load(&store, "a")?;
        c.remove("one");
        c.add(entry("a", "zero", "/p[0]", "3"));
        c.commit(&store, "a")?;
        assert!(notes.outdated(&store));
        assert_eq!(quotes(&listed), ["one", "two"], "the list being paged keeps its entries");
        assert_eq!(quotes(&notes.find(&query).items), ["one", "two"], "searching doesn't read the files");
        notes.refresh(&store, &[]);
        assert_eq!(quotes(&notes.find(&query).items), ["zero", "two"]);
        Ok(())
    }

    #[test]
    fn edits_wait_while_a_reader_holds_the_book_and_name_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let mut mark = entry("book", "mark", "/p", "x");
        mark.kind = Kind::Bookmark;
        commit(&store, "book", Some("Old name"), vec![entry("book", "quote", "/p", "x"), mark]);
        let name = || Some(Attribution { title: "New name".into(), authors: String::new() });
        let note = Edit::Note(Some("  thoughts ".into()));

        let hold = store.annotation_owners().hold("book");
        assert_eq!(edit(&store, "book", "quote", &note, name())?, Edited::Held);
        drop(hold);
        let Edited::Saved(Some(id)) = edit(&store, "book", "quote", &note, None)? else { panic!("not saved") };
        let c = Collection::load(&store, "book")?;
        assert_eq!((c.records[0].id.as_str(), c.records[0].note.as_deref()), (id.as_str(), Some("thoughts")));
        assert_eq!(c.manifest.book.as_ref().map(|b| b.title.as_str()), Some("Old name"), "the kept name stays");
        assert_eq!(edit(&store, "book", &id, &note, None)?, Edited::Unchanged);
        let (style, color) = (c.records[0].style, Color::Blue);
        let Edited::Saved(Some(id)) = edit(&store, "book", &id, &Edit::Style(None, Some(color)), None)? else {
            panic!("not saved")
        };
        let c = Collection::load(&store, "book")?;
        let restyled = &c.records[0];
        assert_eq!((restyled.note.as_deref(), restyled.style, restyled.color), (Some("thoughts"), style, color));
        assert_eq!(edit(&store, "book", "quote", &note, None)?, Edited::Missing, "replaced since");
        assert_eq!(edit(&store, "book", "mark", &Edit::Style(Some(Style::Underline), None), None)?, Edited::Missing);
        assert_eq!(edit(&store, "book", "mark", &Edit::Remove, name())?, Edited::Saved(None));
        let c = Collection::load(&store, "book")?;
        assert_eq!((c.records.len(), c.manifest.book.unwrap().title.as_str()), (1, "New name"));

        // A reader's annotations worker holds its book while it runs, and
        // names the book in each commit.
        let mut book = in_library("1", "book", "Reader's name");
        book.path = dir.path().join("book.epub");
        std::fs::write(&book.path, b"book bytes")?;
        let worker = super::super::worker::Worker::new(store.clone(), book, crate::device::Waker::new(|| {}), None);
        worker.flush()?;
        assert_eq!(edit(&store, "book", &id, &Edit::Remove, None)?, Edited::Held);
        let mut c = Collection::load(&store, "book")?;
        c.add(entry("book", "added", "/p", "x"));
        worker.send(super::super::worker::Command::Save(c));
        drop(worker);
        let c = Collection::load(&store, "book")?;
        assert_eq!(c.manifest.book.unwrap().title, "Reader's name");
        assert_eq!(edit(&store, "book", &id, &Edit::Remove, None)?, Edited::Saved(None));
        Ok(())
    }

    /// Two named books with a highlight, a bookmark and notes, in Unicode.
    fn export_fixture(store: &Store) {
        let mut quote = entry("war", "w1", "/body/p[5]/text()[1].0", "2026-11-14 23:08:00 UTC");
        quote.quotation = "Первая строка\n\nsecond paragraph".into();
        quote.chapter = "Глава 1".into();
        quote.note = Some("  My *note*  ".into());
        let mut second = entry("war", "w2", "/body/p[9]/text()[1].0", "2026-11-16 10:00:00 UTC");
        second.chapter = "Глава 1".into();
        second.quotation = "a quote".into();
        second.note = None;
        let mut mark = entry("war", "w3", "/body/p[20]", "2026-11-17 10:00:00 UTC");
        mark.kind = Kind::Bookmark;
        mark.chapter = "Глава 2".into();
        mark.quotation = "bookmarked words".into();
        commit(store, "war", Some("Война и мир"), vec![quote, second, mark]);
        let mut dune = entry("dune", "d1", "/body/p[2]/text()[1].0", "2026-11-01 08:00:00");
        dune.chapter = "Arrakis".into();
        dune.quotation = "A beginning is a very delicate time".into();
        dune.color = Color::Blue;
        dune.note = Some("Remember this.".into());
        commit(store, "dune", Some("Dune"), vec![dune]);
    }

    #[test]
    fn a_scoped_export_holds_only_its_book_in_chapters_with_unicode_names() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        export_fixture(&store);
        let mut notes = Notes::default();
        notes.refresh(&store, &[]);
        let query = Query { book: Some("war".into()), sort: Sort::Newest, ..Default::default() };

        let md = notes.export(&query, ExportFormat::Markdown);
        assert_eq!(md.file_name, "Война и мир.md");
        assert_eq!((md.total, md.included, md.truncated), (3, 3, false));
        assert!(md.text.starts_with("# Война и мир\n\nSomeone\n\n"), "{}", md.text);
        assert!(md.text.contains("*2 highlights · 1 bookmark · 1 note · exported from Verso on "), "{}", md.text);
        assert_eq!(md.text.matches("## Глава 1").count(), 1, "consecutive entries share a chapter heading");
        assert!(md.text.contains("> Первая строка\n>\n> second paragraph\n"), "{}", md.text);
        assert!(md.text.contains("**Note:** My *note*\n"), "{}", md.text);
        assert!(md.text.contains("**Bookmark** — \"bookmarked words…\"\n"), "{}", md.text);
        assert!(!md.text.contains("delicate"), "another book's entry stays out");
        assert!(!md.text.contains("Arrakis"), "another book's chapter stays out");
        // The list's sort is not the export's: reading order, whatever was asked.
        let first = md.text.find("Первая строка").unwrap();
        let bookmark = md.text.find("**Bookmark**").unwrap();
        assert!(first < bookmark);

        // A filtered export asks for one kind, and another book's isn't in it.
        let only_marks = notes.export(
            &Query { book: Some("war".into()), show: Show::Bookmarks, ..Default::default() },
            ExportFormat::Markdown,
        );
        assert_eq!(only_marks.included, 1);
        assert!(only_marks.text.contains("**Bookmark**"));
        assert!(!only_marks.text.contains("> Первая строка"));
        let words = notes.export(&Query { text: "delicate".into(), ..Default::default() }, ExportFormat::Markdown);
        assert_eq!((words.total, words.file_name.as_str()), (1, "Verso Notes.md"));
        assert!(words.text.starts_with("# Verso Notes\n\n"));
        assert!(words.text.contains("## Dune\n\n### Arrakis\n"), "{}", words.text);
        assert!(!words.text.contains("Первая строка"));
        let txt = notes.export(&query, ExportFormat::Text);
        assert_eq!(txt.file_name, "Война и мир.txt");
        assert!(
            txt.text.starts_with("Война и мир · Глава 1\nПервая строка\n\nsecond paragraph\nNote: My *note*"),
            "{}",
            txt.text
        );
        assert!(txt.text.contains("\n\nВойна и мир · Глава 2\nBookmark — \"bookmarked words\""), "{}", txt.text);
        Ok(())
    }

    #[test]
    fn export_file_names_are_safe_and_bounded_for_any_title() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let mut nasty = entry("nasty", "n1", "/p", "x");
        nasty.chapter = String::new();
        commit(&store, "nasty", Some("A: B/C? ..  "), vec![nasty]);
        let mut long = entry("long", "l1", "/p", "x");
        long.quotation = "quote".into();
        commit(&store, "long", Some(&"Ж".repeat(200)), vec![long]);
        commit(&store, "device", Some("Con."), vec![entry("device", "d1", "/p", "x")]);
        let mut notes = Notes::default();
        notes.refresh(&store, &[]);

        let name =
            |key: &str, format| notes.export(&Query { book: Some(key.into()), ..Default::default() }, format).file_name;
        assert_eq!(name("nasty", ExportFormat::Markdown), "A_ B_C_.md");
        assert_eq!(name("nasty", ExportFormat::Text), "A_ B_C_.txt");
        let device = if cfg!(windows) { "_Con.md" } else { "Con.md" };
        assert_eq!(name("device", ExportFormat::Markdown), device);
        let long = name("long", ExportFormat::Markdown);
        assert!(long.len() <= 255, "{long}");
        assert!(long.ends_with(".md"));
        assert_eq!(long.chars().count(), 80 + ".md".len(), "bounded like the Kindle export");
        Ok(())
    }

    #[test]
    fn a_large_export_stops_at_the_cap_whole_entries_only() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let mut records = Vec::new();
        for i in 0..4_000 {
            let mut a = entry("big", &format!("{i:04}"), &format!("/body/p[{i}]"), "2026-11-01");
            a.chapter = format!("Chapter {}", i / 100 + 1);
            a.quotation = format!("quote {i} {}", "x".repeat(180));
            a.note = None;
            records.push(a);
        }
        commit(&store, "big", Some("Big Book"), records);
        let mut notes = Notes::default();
        notes.refresh(&store, &[]);
        let export = notes.export(&Query { book: Some("big".into()), ..Default::default() }, ExportFormat::Markdown);
        assert_eq!(export.total, 4_000);
        assert!(export.truncated);
        assert!(export.included > 0 && export.included < export.total, "{}", export.included);
        assert!(export.text.len() <= MAX_EXPORT_BYTES, "{}", export.text.len());
        assert!(export.text.contains("quote 0 "));
        assert!(export.text.contains(&format!("*{} highlights", export.included)), "the header counts what stayed");
        assert!(!export.text.contains("quote 3999 "));
        // Plain text is bounded the same way.
        let txt = notes.export(&Query { book: Some("big".into()), ..Default::default() }, ExportFormat::Text);
        assert!(txt.truncated && txt.included > 0 && txt.text.len() <= MAX_EXPORT_BYTES);
        Ok(())
    }

    #[test]
    fn an_oversized_first_entry_is_cut_to_the_cap_at_a_char_boundary() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        let mut huge = entry("big", "h1", "/body/p[1]", "2026-11-01");
        huge.chapter = "Chapter".into();
        // Twice the cap in two-byte characters: the cut must land on a char
        // boundary, and the note after it survives.
        huge.quotation = "é".repeat(MAX_EXPORT_BYTES);
        huge.note = Some("a note".into());
        commit(&store, "big", Some("Big Book"), vec![huge]);
        let mut notes = Notes::default();
        notes.refresh(&store, &[]);
        for format in [ExportFormat::Markdown, ExportFormat::Text] {
            let export = notes.export(&Query { book: Some("big".into()), ..Default::default() }, format);
            assert_eq!((export.total, export.included, export.truncated), (1, 1, true), "{format:?}");
            assert!(export.text.len() <= MAX_EXPORT_BYTES, "{format:?}: {}", export.text.len());
            assert!(export.text.contains('é'), "{format:?}: the quotation's start stays");
            assert!(export.text.contains("a note"), "{format:?}: the note survives the cut");
        }
        Ok(())
    }

    #[test]
    fn fit_prefix_keeps_the_longest_char_prefix_that_fits() {
        let record = entry("b", "id", "/p", "x");
        let render = |r: &Annotation| r.quotation.clone();
        let cut = |text: &str, budget| fit_prefix(&render, &record, text, |r, q| r.quotation = q, budget);

        // A three-byte character: its byte midpoint is not a char boundary,
        // so a byte-wise search would give up at nothing.
        assert_eq!(cut("€", 3).unwrap(), "€");
        assert_eq!(cut("€", 2).unwrap(), "");
        // The longest whole prefix, and none when even one char is over.
        assert_eq!(cut("éééé", 5).unwrap(), "éé");
        assert_eq!(cut("éééé", 1).unwrap(), "");
        // None when even an empty text is over the budget.
        let over = |_r: &Annotation| "way too long".to_owned();
        assert!(fit_prefix(&over, &record, "é", |r, q| r.quotation = q, 3).is_none());
    }
}
