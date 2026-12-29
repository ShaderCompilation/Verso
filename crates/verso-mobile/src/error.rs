//! Typed errors crossing the phone bridge. Core code returns semantic errors;
//! the Kotlin UI words them in the app's language.

/// Why a bridge call failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum MobileError {
    #[error("io error: {message}")]
    Io { message: String },
    #[error("invalid description: {message}")]
    InvalidInput { message: String },
    #[error("invalid file descriptor: {message}")]
    InvalidFile { message: String },
    #[error("unknown book: {id}")]
    UnknownBook { id: String },
    #[error("library not ready")]
    NotReady,
    #[error("worker gone")]
    WorkerGone,
    #[error("object closed")]
    Closed,
    /// A book is open in the reader: close it first. `id` is that book's,
    /// which may be the one asked for.
    #[error("a book is already open: {id}")]
    ReaderOpen { id: String },
    #[error("panic: {message}")]
    Panicked { message: String },
}

/// Which size cap an import hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SizeLimit {
    /// Markdown files over 16 MB.
    Markdown,
    /// Plain FB2 and text files over 256 MB.
    Fb2OrText,
    /// EPUBs, which may be readalouds, and audiobooks over 16 GB.
    EpubOrAudio,
    /// Comics over 16 GB.
    Comic,
    /// Any other book over 2 GB.
    Book,
}

/// Which limit of the audio files in chosen folders left some out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum AudioLimit {
    /// More than 20,000 files in all.
    Files,
    /// A file name over 1 KB, or a document ID over 8 KB.
    Names,
}

/// Why a book import didn't land in the library.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum ImportError {
    #[error("invalid file name")]
    InvalidName,
    #[error("unsupported book format")]
    UnsupportedFormat,
    #[error("file name too long")]
    NameTooLong,
    #[error("invalid book: {detail}")]
    InvalidBook { detail: String },
    #[error("book is too large")]
    TooLarge { limit: SizeLimit },
    #[error("hidden text file")]
    HiddenText,
    #[error("DRM-protected audio")]
    Drm,
    #[error("video, not audio")]
    Video,
    /// A limit of linked audio, told once for all it left out.
    #[error("linked audio left out: {limit:?}")]
    AudioLeftOut { limit: AudioLimit },
    #[error("already in library: {book_id}")]
    Duplicate { book_id: String },
    #[error("not enough free space")]
    NoSpace,
    #[error("io error: {detail}")]
    Io { detail: String },
    #[error("worker gone")]
    WorkerGone,
}
