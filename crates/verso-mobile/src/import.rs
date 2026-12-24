//! Importing a book from Android's file descriptor through `library::intake`:
//! name sanitizing, MIME-type extension fallback, a hidden part file, a size
//! cap for every format, metadata reading, a SHA-256 duplicate check and the
//! library worker's add.

use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use verso_core::library::Book;
use verso_core::library::format::{BookFormat, TextFiles};
use verso_core::library::intake::{self, Error as IntakeError, Hasher, InvalidFormat, NameProblem};
use verso_core::library::source;
use verso_core::library::worker::Worker;
use verso_core::store::Store;

use crate::error::{ImportError, SizeLimit};

const CHUNK: usize = 64 * 1024;

/// The extension a MIME type supplies when a display name has none.
pub(crate) fn mime_extension(mime: &str) -> Option<&'static str> {
    let mime = mime.split(';').next()?.trim().to_ascii_lowercase();
    Some(match mime.as_str() {
        "application/epub+zip" => "epub",
        "application/pdf" => "pdf",
        "application/x-fictionbook+xml" | "application/fb2+xml" | "text/fb2+xml" | "application/x-fictionbook" => "fb2",
        "application/x-cbz" | "application/vnd.comicbook+zip" => "cbz",
        "application/x-cbt" | "application/vnd.comicbook+tar" => "cbt",
        "text/markdown" | "text/x-markdown" => "md",
        "text/plain" => "txt",
        _ => return None,
    })
}

/// Resolves the display name with the MIME type's extension when it has no
/// book extension (`Vol. 2` has a dot but no extension),
/// then sanitizes it the way the library names received books.
pub(crate) fn resolved_name(display_name: &str, mime_type: Option<&str>) -> Result<String, ImportError> {
    let trimmed = display_name.trim();
    if trimmed.is_empty() {
        return Err(ImportError::InvalidName);
    }
    let named = if BookFormat::is_book(Path::new(trimmed)) {
        trimmed.to_owned()
    } else {
        match mime_type.and_then(mime_extension) {
            Some(extension) => format!("{trimmed}.{extension}"),
            None => trimmed.to_owned(),
        }
    };
    intake::sanitize_book_name(&named).map_err(map_intake)
}

fn map_intake(error: IntakeError) -> ImportError {
    match error {
        IntakeError::Name(NameProblem::Invalid) => ImportError::InvalidName,
        IntakeError::Name(NameProblem::UnsupportedFormat) => ImportError::UnsupportedFormat,
        IntakeError::Name(NameProblem::TooLong) => ImportError::NameTooLong,
        IntakeError::Invalid(format) => ImportError::InvalidBook { detail: invalid_detail(format).to_owned() },
        IntakeError::Metadata { format, detail } => {
            ImportError::InvalidBook { detail: format!("{}: {detail}", format.name()) }
        }
        IntakeError::TooLarge(limit) => ImportError::TooLarge {
            limit: match limit {
                intake::SizeLimit::Markdown => SizeLimit::Markdown,
                intake::SizeLimit::Fb2OrText => SizeLimit::Fb2OrText,
            },
        },
        IntakeError::HiddenText(_) => ImportError::HiddenText,
        IntakeError::SpaceFull => ImportError::NoSpace,
        IntakeError::SpaceUnreadable(error) => ImportError::Io { detail: format!("free space: {error}") },
        IntakeError::Io { error, .. } => ImportError::Io { detail: error.to_string() },
        IntakeError::WorkerStopped => ImportError::WorkerGone,
        other => ImportError::InvalidBook { detail: other.to_string() },
    }
}

fn invalid_detail(format: InvalidFormat) -> &'static str {
    match format {
        InvalidFormat::Epub => "not a valid EPUB",
        InvalidFormat::Pdf => "not a valid PDF",
        InvalidFormat::Comic => "not a valid comic",
        InvalidFormat::Fb2 => "not a valid FB2 book",
        InvalidFormat::NotText => "not a text file",
        InvalidFormat::NotMarkdown => "not valid UTF-8 Markdown",
    }
}

fn io_error(error: std::io::Error) -> ImportError {
    ImportError::Io { detail: error.to_string() }
}

/// The format's own cap, and the phone import's hard cap for any book.
fn check_size(format: BookFormat, name: &str, size: u64) -> Result<(), ImportError> {
    intake::size_limit(format, name, size).map_err(map_intake)?;
    if size > intake::MAX_BOOK_BYTES {
        return Err(ImportError::TooLarge { limit: SizeLimit::Book });
    }
    Ok(())
}

fn file_fingerprint(path: &Path) -> Option<String> {
    let mut file = source::open(path).ok()?;
    let mut hasher = Hasher::new();
    let mut buf = [0u8; CHUNK];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return None,
        }
    }
    Some(hasher.finish())
}

/// The id of an existing available book in the library with the same SHA-256.
/// A book the scan hasn't fingerprinted yet is hashed on demand, but only
/// when its size matches, so an import doesn't read the whole library.
fn duplicate(worker: &Worker, fingerprint: &str, size: u64) -> Option<String> {
    let index = worker.current();
    index
        .books
        .iter()
        .filter(|book| book.available)
        .find(|book| {
            if book.fingerprint.is_empty() {
                book.stamp.size == size && file_fingerprint(&book.path).is_some_and(|existing| existing == fingerprint)
            } else {
                book.fingerprint == fingerprint
            }
        })
        .map(|book| book.id.clone())
}

/// Why a linked document wasn't read.
pub(crate) enum Unread {
    /// Only the reader may stage a stream, on demand.
    Stream,
    /// It was told to stop.
    Stopped,
    /// The provider or its storage failed: reading it again may work.
    Provider(std::io::Error),
    /// It isn't a book the library takes, until it changes.
    Refused(ImportError),
}

/// A failed read of a provider's file. A file only streamed can't be indexed.
fn unread(error: std::io::Error) -> Unread {
    match error.kind() {
        std::io::ErrorKind::NotSeekable => Unread::Stream,
        _ => Unread::Provider(error),
    }
}

/// A metadata reader's failure: the provider's, or the book's own.
fn unparsed(format: BookFormat, error: anyhow::Error) -> Unread {
    use std::io::ErrorKind::{InvalidInput, NotConnected, StaleNetworkFileHandle, TimedOut};
    let provider = error.chain().filter_map(|e| e.downcast_ref::<std::io::Error>()).find(|e| {
        matches!(e.kind(), NotConnected | StaleNetworkFileHandle | TimedOut)
            || (e.raw_os_error().is_some() && e.kind() != InvalidInput)
    });
    match provider {
        Some(e) => Unread::Provider(std::io::Error::new(e.kind(), format!("{error:#}"))),
        None => Unread::Refused(map_intake(IntakeError::Metadata { format, detail: format!("{error:#}") })),
    }
}

/// What can be told of a linked document before reading it. Nothing is
/// written under its name, so it isn't changed, only checked.
pub(crate) fn linked_name(name: &str, size: Option<u64>, text: &TextFiles) -> Result<(), ImportError> {
    intake::check_book_name(name).map_err(map_intake)?;
    let format = BookFormat::from_path(Path::new(name)).ok_or(ImportError::UnsupportedFormat)?;
    if let Some(size) = size {
        check_size(format, name, size)?;
    }
    if format == BookFormat::Text {
        // Without a size only the name counts, as when a folder is scanned.
        intake::text_shown(&TextFiles { min_kb: size.map_or(0, |_| text.min_kb), ..*text }, name, size.unwrap_or(0))
            .map_err(map_intake)?;
    }
    Ok(())
}

/// Reads a linked book's entry for the library worker without making a copy:
/// first what refuses it cheaply, then its metadata and its fingerprint.
pub(crate) fn linked_book(path: &Path, text: &TextFiles, stopped: &dyn Fn() -> bool) -> Result<Book, Unread> {
    linked_book_inner(path, text, stopped, None)
}

/// Like [`linked_book`], for a freshly listed book whose route size is checked
/// locally from `fstat` without a separate provider `modified_ms` query.
pub(crate) fn linked_book_unchecked(
    path: &Path,
    text: &TextFiles,
    stopped: &dyn Fn() -> bool,
    expected_size: u64,
) -> Result<Book, Unread> {
    linked_book_inner(path, text, stopped, Some(expected_size))
}

fn linked_book_inner(
    path: &Path,
    text: &TextFiles,
    stopped: &dyn Fn() -> bool,
    expected_size: Option<u64>,
) -> Result<Book, Unread> {
    let refused = Unread::Refused;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let format = BookFormat::from_path(path).ok_or(refused(ImportError::UnsupportedFormat))?;
    let mut reader =
        if expected_size.is_some() { source::open_unchecked(path) } else { source::open(path) }.map_err(unread)?;
    // The file's own size, whatever the provider listed.
    let file_size = reader.size().map_err(unread)?;
    if let Some(expected) = expected_size
        && file_size != expected
    {
        return Err(Unread::Provider(source::stale("the document changed since it was listed")));
    }
    linked_name(&name, Some(file_size), text).map_err(refused)?;
    let mut buf = Vec::with_capacity(CHUNK);
    let next = |reader: &mut source::Reader, buf: &mut Vec<u8>| {
        buf.clear();
        reader.by_ref().take(CHUNK as u64).read_to_end(buf).map_err(unread)
    };
    next(&mut reader, &mut buf)?;
    intake::sniff(format, &name, &buf).map_err(|e| refused(map_intake(e)))?;
    // Reuse the open descriptor for formats that read from Rust streams; small
    // files that fit in the first chunk skip seeking and re-reading altogether.
    let whole_in_buf = (buf.len() as u64) == file_size;
    let metadata = if whole_in_buf && !matches!(format, BookFormat::Pdf | BookFormat::Comic) {
        intake::metadata_from_reader(path, format, Cursor::new(&buf), file_size)
    } else if !matches!(format, BookFormat::Pdf | BookFormat::Comic) {
        reader.seek(SeekFrom::Start(0)).map_err(unread)?;
        intake::metadata_from_reader(path, format, &mut reader, file_size)
    } else {
        intake::metadata(path, format)
    }
    .map_err(|e| unparsed(format, e))?;
    let mut size = 0;
    let mut hasher = Hasher::new();
    if whole_in_buf {
        if stopped() {
            return Err(Unread::Stopped);
        }
        size = buf.len() as u64;
        check_size(format, &name, size).map_err(refused)?;
        hasher.update(&buf);
    } else {
        if !matches!(format, BookFormat::Pdf | BookFormat::Comic) {
            reader.seek(SeekFrom::Start(buf.len() as u64)).map_err(unread)?;
        }
        while !buf.is_empty() {
            if stopped() {
                return Err(Unread::Stopped);
            }
            size += buf.len() as u64;
            // It may still be growing.
            check_size(format, &name, size).map_err(refused)?;
            hasher.update(&buf);
            next(&mut reader, &mut buf)?;
        }
    }
    let mut book = intake::library_book(path, metadata, hasher.finish()).map_err(|e| refused(map_intake(e)))?;
    book.stamp.size = size;
    book.legacy_id = verso_core::store::book_id_with_size(path, size).map_err(|_| refused(ImportError::InvalidName))?;
    Ok(book)
}

/// Copies `source` (owned, so its descriptor closes with it) into the books
/// folder under a free sanitized name through a hidden part file.
pub(crate) fn import_book(
    mut source: File,
    display_name: &str,
    mime_type: Option<&str>,
    books_dir: &Path,
    store: &Store,
    worker: &Worker,
) -> Result<Book, ImportError> {
    let name = resolved_name(display_name, mime_type)?;
    let format = BookFormat::from_path(Path::new(&name)).ok_or(ImportError::UnsupportedFormat)?;
    std::fs::create_dir_all(books_dir).map_err(io_error)?;
    intake::sweep_stale_parts(books_dir);

    let expected = source.metadata().ok().map(|meta| meta.len());
    if let Some(length) = expected {
        check_size(format, &name, length)?;
    }
    // A known length holds the whole file against other receives; a pipe's
    // zero or a wrong stated length renews room in strides as chunks arrive.
    let mut reservation =
        intake::StrideReservation::new(store.space(), books_dir, expected.unwrap_or(0)).map_err(map_intake)?;
    let mut part = intake::create_part(books_dir, intake::UPLOAD_PART).map_err(io_error)?;
    let mut hasher = Hasher::new();
    let head_len = intake::header_bytes(format, &name);
    let mut first = Vec::with_capacity(head_len);
    let mut buf = vec![0u8; CHUNK];
    let mut total = 0u64;
    loop {
        let n = source.read(&mut buf).map_err(io_error)?;
        if n == 0 {
            break;
        }
        total = total.checked_add(n as u64).ok_or(ImportError::TooLarge { limit: SizeLimit::Book })?;
        check_size(format, &name, total)?;
        reservation.cover(n as u64).map_err(map_intake)?;
        if first.len() < head_len {
            let take = (head_len - first.len()).min(n);
            first.extend_from_slice(&buf[..take]);
        }
        hasher.update(&buf[..n]);
        part.write_all(&buf[..n]).map_err(io_error)?;
        reservation.wrote(n as u64);
    }
    reservation.release();
    if format == BookFormat::Text {
        intake::text_shown(&store.config().text_files, &name, total).map_err(map_intake)?;
    }
    intake::sniff(format, &name, &first).map_err(map_intake)?;

    let fingerprint = hasher.finish();
    if let Some(book_id) = duplicate(worker, &fingerprint, total) {
        return Err(ImportError::Duplicate { book_id });
    }
    let metadata = intake::read_book_metadata(part.path(), format).map_err(map_intake)?;
    let target = intake::finish_book_part(&mut part, books_dir, &name).map_err(io_error)?;
    let book = intake::library_book(&target, metadata, fingerprint).map_err(map_intake)?;
    match intake::add_book(store, book) {
        Ok(book) => Ok(book),
        Err(intake::Error::WorkerStopped) => {
            log::warn!("library worker stopped; {} stays for the next scan", target.display());
            Err(ImportError::WorkerGone)
        }
        Err(error) => Err(map_intake(error)),
    }
}
