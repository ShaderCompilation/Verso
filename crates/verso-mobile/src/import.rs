//! Importing a book from Android's file descriptor through `library::intake`:
//! name sanitizing, an extension from the MIME type (audio: from the bytes)
//! for a name without one, a hidden part file, a size cap for every format,
//! metadata reading, a SHA-256 duplicate check and the library worker's add.
//!
//! Audio tracks imported together stay separate books: the scan never groups
//! the books folder itself into a folder audiobook.

use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use verso_core::library::audio::{self, Refused};
use verso_core::library::audiobook::{self, is_too_short_to_link};
use verso_core::library::fingerprint;
use verso_core::library::format::{BookFormat, TextFiles};
use verso_core::library::intake::{self, Error as IntakeError, Hasher, InvalidFormat, NameProblem};
use verso_core::library::source;
use verso_core::library::worker::Worker;
use verso_core::library::{Book, LibraryIndex, Metadata};
use verso_core::store::Store;

use crate::error::{ImportError, SizeLimit};

const CHUNK: usize = 64 * 1024;

/// Enough of a file's start for [`audio::extension`].
const HEAD: u64 = 36;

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
        "audio/x-m4b" | "audio/m4b" => "m4b",
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" => "m4a",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/ogg" | "audio/x-ogg" | "application/ogg" => "ogg",
        "audio/opus" => "opus",
        "audio/flac" | "audio/x-flac" => "flac",
        _ => return None,
    })
}

/// The extension of an audio file from its first bytes, for a MIME type that
/// is audio's or says nothing. Providers name audio loosely, so the type only
/// settles what the bytes leave open.
fn audio_extension(mime: Option<&str>, head: &[u8]) -> Option<&'static str> {
    let named = mime.and_then(mime_extension);
    let vague = mime.is_none_or(|mime| {
        let mime = mime.trim().to_ascii_lowercase();
        mime.starts_with("audio/")
            || mime.starts_with("application/ogg")
            || mime.starts_with("application/octet-stream")
    });
    if !vague {
        return None;
    }
    Some(match (audio::extension(head)?, named) {
        // An audiobook without the M4B brand.
        ("m4a", Some("m4b")) => "m4b",
        // Some taggers put ID3 before FLAC's own marker.
        ("mp3", Some("flac")) if head.starts_with(b"ID3") => "flac",
        (found, _) => found,
    })
}

/// Resolves the display name with the MIME type's extension, or the one the
/// file's `head` calls for, when it has no book extension (`Vol. 2` has a dot
/// but no extension), then sanitizes it the way the library names received
/// books.
pub(crate) fn resolved_name(display_name: &str, mime_type: Option<&str>, head: &[u8]) -> Result<String, ImportError> {
    let trimmed = display_name.trim();
    if trimmed.is_empty() {
        return Err(ImportError::InvalidName);
    }
    let named = if BookFormat::is_book(Path::new(trimmed)) {
        trimmed.to_owned()
    } else {
        match audio_extension(mime_type, head).or_else(|| mime_type.and_then(mime_extension)) {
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
        InvalidFormat::Audio => "not a valid audio file",
    }
}

fn io_error(error: std::io::Error) -> ImportError {
    ImportError::Io { detail: error.to_string() }
}

/// A saved file's metadata. DRM and video, which a user can tell apart from
/// damage, have errors of their own.
fn read_metadata(path: &Path, format: BookFormat) -> Result<Metadata, ImportError> {
    intake::metadata(path, format).map_err(|error| match error.downcast_ref::<Refused>() {
        Some(Refused::Drm) => ImportError::Drm,
        Some(Refused::Video) => ImportError::Video,
        _ => map_intake(IntakeError::Metadata { format, detail: format!("{error:#}") }),
    })
}

/// The format's own cap, and the phone import's hard cap for any book.
fn check_size(format: BookFormat, name: &str, size: u64) -> Result<(), ImportError> {
    intake::size_limit(format, name, size).map_err(map_intake)?;
    let (most, limit) = match format {
        // The message for `Book` names 2 GB.
        BookFormat::Epub if intake::MAX_EPUB_BYTES == intake::MAX_BOOK_BYTES => {
            (intake::MAX_BOOK_BYTES, SizeLimit::Book)
        }
        BookFormat::Epub | BookFormat::Audio => (audiobook::MAX_BYTES, SizeLimit::EpubOrAudio),
        BookFormat::Comic => (audiobook::MAX_BYTES, SizeLimit::Comic),
        _ => (intake::MAX_BOOK_BYTES, SizeLimit::Book),
    };
    if size > most {
        return Err(ImportError::TooLarge { limit });
    }
    Ok(())
}

/// The id of an existing available book in the library with the same content.
/// A book the scan hasn't fingerprinted yet is hashed on demand, but only
/// when its size matches, so an import doesn't read the whole library.
fn duplicate(index: &LibraryIndex, fingerprint: &str, size: u64) -> Option<String> {
    index
        .books
        .iter()
        .filter(|book| book.available)
        .find(|book| {
            if book.fingerprint.is_empty() {
                book.audio.is_none()
                    && book.stamp.size == size
                    && fingerprint::of_file(&book.path, book.format(), &index.books, &|| false)
                        .is_ok_and(|existing| existing == fingerprint)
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
        None => match error.downcast_ref::<Refused>() {
            Some(Refused::Drm) => Unread::Refused(ImportError::Drm),
            Some(Refused::Video) => Unread::Refused(ImportError::Video),
            _ => Unread::Refused(map_intake(IntakeError::Metadata { format, detail: format!("{error:#}") })),
        },
    }
}

/// A read of a folder audiobook that failed, which may work the next time.
pub(crate) fn unreadable(error: anyhow::Error) -> Unread {
    let cause = error.chain().find_map(|e| e.downcast_ref::<std::io::Error>());
    let kind = cause.map_or(std::io::ErrorKind::Other, std::io::Error::kind);
    unread(std::io::Error::new(kind, format!("{error:#}")))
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
/// `stored` are the library's books, whose fingerprints this one's may match.
pub(crate) fn linked_book(
    path: &Path,
    text: &TextFiles,
    stored: &[Book],
    stopped: &dyn Fn() -> bool,
) -> Result<Book, Unread> {
    linked_book_inner(path, text, stored, stopped, None)
}

/// Like [`linked_book`], for a freshly listed book whose route size is checked
/// locally from `fstat` without a separate provider `modified_ms` query.
pub(crate) fn linked_book_unchecked(
    path: &Path,
    text: &TextFiles,
    stored: &[Book],
    stopped: &dyn Fn() -> bool,
    expected_size: u64,
) -> Result<Book, Unread> {
    linked_book_inner(path, text, stored, stopped, Some(expected_size))
}

fn linked_book_inner(
    path: &Path,
    text: &TextFiles,
    stored: &[Book],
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
    // A song or a ringtone, which the app skips without a word.
    if format == BookFormat::Audio && is_too_short_to_link([metadata.duration_ms]) {
        return Err(refused(ImportError::UnsupportedFormat));
    }
    let mut size = 0;
    let mut hasher = Hasher::new();
    let mut sampled = None;
    if fingerprint::is_sampled(Some(format), file_size) {
        size = file_size;
        check_size(format, &name, size).map_err(refused)?;
        let read = fingerprint::of_reader(&mut reader, size, Some(format), stored, &|| stopped());
        sampled = Some(read.map_err(|error| {
            if error.is::<fingerprint::Cancelled>() {
                return Unread::Stopped;
            }
            unread(error.downcast::<std::io::Error>().unwrap_or_else(std::io::Error::other))
        })?);
    } else if whole_in_buf {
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
    let fingerprint = sampled.unwrap_or_else(|| hasher.finish());
    let mut book = intake::library_book(path, metadata, fingerprint).map_err(|e| refused(map_intake(e)))?;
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
    // Read ahead, for a name that needs the bytes to say what they are.
    let mut head = Vec::new();
    Read::by_ref(&mut source).take(HEAD).read_to_end(&mut head).map_err(io_error)?;
    let name = resolved_name(display_name, mime_type, &head)?;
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
    let mut source = Cursor::new(head).chain(source);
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

    let index = worker.current();
    let fingerprint = fingerprint::of_stream(hasher.finish(), part.path(), Some(format), &index.books)
        .map_err(|error| ImportError::Io { detail: format!("{error:#}") })?;
    if let Some(book_id) = duplicate(&index, &fingerprint, total) {
        return Err(ImportError::Duplicate { book_id });
    }
    let metadata = read_metadata(part.path(), format)?;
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
