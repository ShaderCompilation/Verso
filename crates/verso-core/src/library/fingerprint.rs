//! A book's content fingerprint, which reunites a moved or re-imported book
//! with its reading state and annotations. It is persisted, so a book must keep
//! the value it has: every path that makes or checks one comes through here.
//!
//! Most books hash whole, to their SHA-256. With `audio`, audiobooks and EPUBs
//! or comics over [`SAMPLED_OVER`] hash their size and three slices instead,
//! and a folder audiobook its tracks' names, sizes and first bytes: no dates,
//! nothing of the folder's own name or place. An audiobook only a listing tells
//! of hashes that ([`of_listing`]). All are 64 hex characters.
//!
//! A library can already hold a whole-file hash for a file that samples now, so
//! when a stored book of the same size, or an annotation of the book, has
//! another value, the file is also hashed whole, and a match wins.

use super::Book;
use super::audiobook::{TrackFile, is_file_name};
use super::format::BookFormat;
use super::source;
use crate::annotations::Collection;
use crate::store::Store;
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// An EPUB or comic larger than this is sampled.
pub const SAMPLED_OVER: u64 = 64 << 20;
/// The bytes of one slice.
const SLICE: u64 = 64 << 10;
const DOMAIN: &[u8] = b"v2-sampled:";

/// A read stopped by its caller, not by the file.
#[derive(Debug)]
pub struct Cancelled;
impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("scan cancelled")
    }
}
impl std::error::Error for Cancelled {}

/// Whether a file of this format and size is sampled.
pub fn is_sampled(format: Option<BookFormat>, size: u64) -> bool {
    cfg!(feature = "audio")
        && match format {
            Some(BookFormat::Audio) => true,
            Some(BookFormat::Epub | BookFormat::Comic) => size > SAMPLED_OVER,
            _ => false,
        }
}

/// The fingerprint of `book`'s file, or of its folder's tracks. `stored` are
/// the books whose fingerprints may be matched: the library's.
pub fn of_book<'a>(
    book: &Book,
    stored: impl IntoIterator<Item = &'a Book>,
    cancelled: &impl Fn() -> bool,
) -> Result<String> {
    match &book.audio {
        Some(audio) => of_folder(&book.path, audio.files(), cancelled),
        None => of_file(&book.path, book.format(), stored, cancelled),
    }
}

/// [`of_book`] for a book of the library whose record has no fingerprint, as
/// after its index was lost: its annotations still have the one they were made
/// with, and it wins as a stored book's does.
pub fn of_library_book<'a>(
    store: &Store,
    book: &Book,
    stored: impl IntoIterator<Item = &'a Book>,
    cancelled: &impl Fn() -> bool,
) -> Result<String> {
    let mut annotated = Vec::new();
    // Audiobooks were never hashed whole.
    if matches!(book.format(), Some(BookFormat::Epub | BookFormat::Comic)) && is_sampled(book.format(), book.stamp.size)
    {
        let key = if book.annotation_id.is_empty() { &book.id } else { &book.annotation_id };
        // Annotations that can't be read are reported where they are shown.
        let records = Collection::load(store, key).map(|c| c.records).unwrap_or_default();
        let known: BTreeSet<String> = records.into_iter().map(|a| a.fingerprint).collect();
        annotated.extend(known.into_iter().map(|fingerprint| Book { fingerprint, ..book.clone() }));
    }
    let mut known: Vec<&Book> = stored.into_iter().collect();
    known.extend(&annotated);
    of_book(book, known, cancelled)
}

/// The fingerprint of the file at `path`.
pub fn of_file<'a>(
    path: &Path,
    format: Option<BookFormat>,
    stored: impl IntoIterator<Item = &'a Book>,
    cancelled: &impl Fn() -> bool,
) -> Result<String> {
    let mut reader = source::open(path)?;
    let size = reader.size()?;
    of_reader(&mut reader, size, format, stored, cancelled)
}

/// [`of_file`] for an open file of `size` bytes, read from its start.
pub fn of_reader<'a>(
    reader: &mut (impl Read + Seek),
    size: u64,
    format: Option<BookFormat>,
    stored: impl IntoIterator<Item = &'a Book>,
    cancelled: &impl Fn() -> bool,
) -> Result<String> {
    if !is_sampled(format, size) {
        return whole(reader, cancelled);
    }
    let sample = sample(reader, size, cancelled)?;
    settle(sample, size, stored, || {
        reader.seek(SeekFrom::Start(0))?;
        whole(reader, cancelled)
    })
}

/// [`of_file`] for a file just written to `saved`, whose whole hash `streamed`
/// was made on the way.
pub fn of_stream<'a>(
    streamed: String,
    saved: &Path,
    format: Option<BookFormat>,
    stored: impl IntoIterator<Item = &'a Book>,
) -> Result<String> {
    let mut reader = source::open(saved)?;
    let size = reader.size()?;
    if !is_sampled(format, size) {
        return Ok(streamed);
    }
    let sample = sample(&mut reader, size, &|| false)?;
    settle(sample, size, stored, || Ok(streamed))
}

/// Whether the file is the one `expected` was made of, sampled or whole.
pub fn matches(reader: &mut (impl Read + Seek), size: u64, format: Option<BookFormat>, expected: &str) -> Result<bool> {
    if is_sampled(format, size) {
        if sample(reader, size, &|| false)? == expected {
            return Ok(true);
        }
        reader.seek(SeekFrom::Start(0))?;
    }
    Ok(whole(reader, &|| false)? == expected)
}

/// The fingerprint of the folder audiobook in `dir` with these files.
pub fn of_folder<'a>(
    dir: &Path,
    files: impl Iterator<Item = &'a TrackFile>,
    cancelled: &impl Fn() -> bool,
) -> Result<String> {
    FolderHash::new(files).read(dir, cancelled)
}

/// [`of_folder`] in the making: a read that was cancelled or failed goes on
/// where it was.
pub struct FolderHash {
    hash: Sha256,
    names: Vec<String>,
    done: usize,
}

impl FolderHash {
    pub fn new<'a>(files: impl Iterator<Item = &'a TrackFile>) -> Self {
        let mut names: Vec<String> = files.map(|f| f.name.clone()).collect();
        names.sort_unstable();
        let mut hash = Sha256::new();
        hash.update(DOMAIN);
        hash.update(b"tracks:");
        hash.update((names.len() as u64).to_le_bytes());
        Self { hash, names, done: 0 }
    }

    /// Reads the files left. `cancelled` is asked before each.
    pub fn read(&mut self, dir: &Path, cancelled: &impl Fn() -> bool) -> Result<String> {
        let mut head = Vec::new();
        while let Some(name) = self.names.get(self.done) {
            if cancelled() {
                return Err(Cancelled.into());
            }
            ensure!(is_file_name(name), "not a track's file name");
            let reader = source::open(&dir.join(name))?;
            let size = reader.size()?;
            head.clear();
            reader.take(SLICE).read_to_end(&mut head)?;
            for bytes in [name.as_bytes(), &size.to_le_bytes(), &head] {
                self.hash.update((bytes.len() as u64).to_le_bytes());
                self.hash.update(bytes);
            }
            self.done += 1;
        }
        Ok(format!("{:x}", self.hash.clone().finalize()))
    }
}

/// The fingerprint of an audiobook that is known by its listing alone, as
/// reading it may download it: its files' names and sizes, and the `id` in
/// place of a size the listing lacks. Never equal to one made from bytes.
pub fn of_listing<'a>(files: impl Iterator<Item = (&'a str, Option<u64>, &'a str)>) -> String {
    let mut files: Vec<_> = files.collect();
    files.sort_unstable();
    let mut hash = Sha256::new();
    hash.update(DOMAIN);
    hash.update(b"listed:");
    for (name, size, id) in files {
        let size = size.map(u64::to_le_bytes);
        for bytes in [name.as_bytes(), size.as_ref().map_or(id.as_bytes(), |size| size)] {
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        }
    }
    format!("{:x}", hash.finalize())
}

fn whole(reader: &mut impl Read, cancelled: &impl Fn() -> bool) -> Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = [0; SLICE as usize];
    loop {
        if cancelled() {
            return Err(Cancelled.into());
        }
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

/// The size with the first, middle and last [`SLICE`] of the file.
fn sample(reader: &mut (impl Read + Seek), size: u64, cancelled: &impl Fn() -> bool) -> Result<String> {
    let mut hash = Sha256::new();
    hash.update(DOMAIN);
    hash.update(b"file:");
    hash.update(size.to_le_bytes());
    let len = size.min(SLICE);
    let mut buffer = vec![0; len as usize];
    for at in [0, (size - len) / 2, size - len] {
        if cancelled() {
            return Err(Cancelled.into());
        }
        reader.seek(SeekFrom::Start(at))?;
        reader.read_exact(&mut buffer)?;
        hash.update(&buffer);
    }
    Ok(format!("{:x}", hash.finalize()))
}

/// `sample`, unless a stored book of this size has the file's whole hash.
fn settle<'a>(
    sample: String,
    size: u64,
    stored: impl IntoIterator<Item = &'a Book>,
    whole: impl FnOnce() -> Result<String>,
) -> Result<String> {
    let stored: Vec<&str> = stored
        .into_iter()
        .filter(|b| b.stamp.size == size && b.audio.is_none() && !b.fingerprint.is_empty())
        .map(|b| b.fingerprint.as_str())
        .collect();
    if stored.is_empty() || stored.contains(&sample.as_str()) {
        return Ok(sample);
    }
    let whole = whole()?;
    Ok(if stored.contains(&whole.as_str()) { whole } else { sample })
}

#[cfg(all(test, feature = "audio"))]
mod tests;
