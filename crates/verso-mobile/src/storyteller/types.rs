//! The Storyteller server's flat records and enums.

use verso_core::net::FetchError;
use verso_core::opds::client::ClientError;
use verso_core::storyteller::client::{AddressError, CatalogBook, CatalogEdition, CatalogSeries, Error};
use verso_core::storyteller::downloads::{DownloadError, Running, Step};
use verso_core::storyteller::sync::{PositionSyncError, SyncOffer as CoreSyncOffer, SyncStatus as CoreSyncStatus};
use verso_core::storyteller::{Edition, StorytellerSource};

/// The forms the server keeps one book in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum StorytellerEdition {
    Ebook,
    Audiobook,
    /// The ebook with its narration.
    Readaloud,
}

impl From<StorytellerEdition> for Edition {
    fn from(edition: StorytellerEdition) -> Self {
        match edition {
            StorytellerEdition::Ebook => Self::Ebook,
            StorytellerEdition::Audiobook => Self::Audiobook,
            StorytellerEdition::Readaloud => Self::Readaloud,
        }
    }
}

impl From<Edition> for StorytellerEdition {
    fn from(edition: Edition) -> Self {
        match edition {
            Edition::Ebook => Self::Ebook,
            Edition::Audiobook => Self::Audiobook,
            Edition::Readaloud => Self::Readaloud,
        }
    }
}

/// Why something asked of the server didn't work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum StorytellerProblem {
    /// Nothing was typed.
    NoAddress,
    AddressSpaces,
    /// It needs `https://` or `http://`.
    AddressScheme,
    /// `https://user:password@host`.
    AddressHasLogin,
    AddressInvalid,
    /// The username, password or token is missing or can't be one.
    BadLogin,
    SignedOut,
    /// The server doesn't take the login, or no longer.
    LoginRejected,
    /// The server has no browser sign-in: it is too old, or no Storyteller.
    NoBrowserSignIn,
    /// The browser sign-in was denied on the server's page.
    SignInDenied,
    /// The browser sign-in wasn't approved in time.
    SignInExpired,
    /// The account or token may not list books. A token needs full access.
    NotAllowed,
    /// The account or token may not sync positions.
    SyncNotAllowed,
    /// Storyteller position sync is turned off in settings.
    SyncOff,
    /// The server asked to wait (`retry_after` seconds if it said).
    Busy {
        retry_after: Option<u64>,
    },
    Offline,
    Unreachable,
    /// The secure connection failed.
    NotSecure,
    /// The server sent the request on to another address: the typed one may be
    /// old, or lack its `https://`.
    Redirected,
    /// Something else answers at this address.
    NotStoryteller,
    /// The book, its file or its cover is gone from the server.
    NotFound,
    ServerStatus {
        code: u16,
    },
    TooLarge,
    NoSpace,
    /// The file is damaged or no such book.
    BadFile,
    /// The audiobook has a kind of audio Verso can't play, or tracks it would
    /// list as several books.
    Unsupported,
    /// Saving failed on the phone.
    Storage,
    Cancelled,
}

impl From<AddressError> for StorytellerProblem {
    fn from(e: AddressError) -> Self {
        match e {
            AddressError::Empty => Self::NoAddress,
            AddressError::Spaces => Self::AddressSpaces,
            AddressError::Scheme => Self::AddressScheme,
            AddressError::Login => Self::AddressHasLogin,
            AddressError::Invalid => Self::AddressInvalid,
        }
    }
}

impl StorytellerProblem {
    pub(super) fn of(error: &Error, offline: bool) -> Self {
        match error {
            Error::Elsewhere => Self::Redirected,
            Error::Malformed => Self::NotStoryteller,
            Error::Request(error) => match error {
                ClientError::Login => Self::LoginRejected,
                ClientError::Forbidden => Self::NotAllowed,
                ClientError::NotFound => Self::NotFound,
                ClientError::Status(code) => Self::ServerStatus { code: *code },
                ClientError::Fetch(FetchError::TooLarge(_)) => Self::TooLarge,
                ClientError::Fetch(_) if offline => Self::Offline,
                ClientError::Fetch(FetchError::Tls(_) | FetchError::Insecure(_)) => Self::NotSecure,
                ClientError::Fetch(_) => Self::Unreachable,
                ClientError::Save(_) => Self::Storage,
            },
        }
    }

    /// Whether the same request may work a little later.
    pub(super) fn may_pass(self) -> bool {
        match self {
            Self::Offline | Self::Unreachable | Self::Busy { .. } => true,
            Self::ServerStatus { code } => code == 429 || code >= 500,
            _ => false,
        }
    }

    /// [`Self::of`] for an address every Storyteller server answers at.
    pub(super) fn of_server(error: &Error, offline: bool) -> Self {
        match Self::of(error, offline) {
            Self::NotFound => Self::NotStoryteller,
            problem => problem,
        }
    }

    pub(super) fn of_download(error: &DownloadError, offline: bool) -> Self {
        match error {
            DownloadError::Unreached(_) => Self::Offline,
            DownloadError::Server(error) => Self::of(error, offline),
            DownloadError::TooLarge => Self::TooLarge,
            DownloadError::SpaceFull => Self::NoSpace,
            DownloadError::Invalid(_) => Self::BadFile,
            DownloadError::Unsupported(_) => Self::Unsupported,
            DownloadError::Io(_) | DownloadError::Frozen | DownloadError::Stopped => Self::Storage,
            DownloadError::Cancelled => Self::Cancelled,
        }
    }

    pub(super) fn of_sync(error: &PositionSyncError, offline: bool) -> Self {
        match error {
            PositionSyncError::Off => Self::SyncOff,
            PositionSyncError::SignedOut => Self::SignedOut,
            PositionSyncError::Unauthorized => Self::LoginRejected,
            PositionSyncError::Forbidden => Self::SyncNotAllowed,
            PositionSyncError::NotFound => Self::NotFound,
            PositionSyncError::TooManyRequests { retry_after } => Self::Busy { retry_after: *retry_after },
            PositionSyncError::NotSecure => Self::NotSecure,
            PositionSyncError::TooLarge => Self::TooLarge,
            PositionSyncError::Elsewhere => Self::Redirected,
            PositionSyncError::Status(code) => Self::ServerStatus { code: *code },
            PositionSyncError::Network(_) if offline => Self::Offline,
            PositionSyncError::Network(_) => Self::Unreachable,
            PositionSyncError::Malformed => Self::NotStoryteller,
            PositionSyncError::BadBook => Self::BadFile,
            PositionSyncError::WorkerGone => Self::Storage,
        }
    }
}

/// The server as saved. No token comes back out.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StorytellerSetup {
    /// The server signed in to last, also when signed out; empty before that.
    pub address: String,
    pub signed_in: bool,
    /// Server UUID when signed in, matching `BookItem.storyteller.server_id`.
    pub server_id: Option<String>,
    /// Whether Storyteller bidirectional position sync is enabled.
    pub sync_enabled: bool,
}

/// Snapshot of Storyteller position sync status.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct StorytellerSyncStatus {
    /// True after a 401 paused automatic sync until the user signs in again.
    pub auth_paused: bool,
    /// Pending local positions waiting to be pushed.
    pub pending_count: u32,
    pub last_problem: Option<StorytellerProblem>,
}

impl StorytellerSyncStatus {
    pub(super) fn of(status: &CoreSyncStatus, offline: bool) -> Self {
        Self {
            auth_paused: status.auth_paused,
            pending_count: status.pending_count.min(u32::MAX as usize) as u32,
            last_problem: status.last_error.as_ref().map(|e| StorytellerProblem::of_sync(e, offline)),
        }
    }
}

/// A remembered newer remote Storyteller position for a library book.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct StorytellerSyncOffer {
    pub book_id: String,
    pub book_uuid: String,
    /// Total progression across the book (`0.0..=1.0`), if known.
    pub progress: Option<f64>,
    /// UTC Unix milliseconds.
    pub timestamp_ms: u64,
    pub title: Option<String>,
}

impl From<CoreSyncOffer> for StorytellerSyncOffer {
    fn from(offer: CoreSyncOffer) -> Self {
        Self {
            book_id: offer.book_id,
            book_uuid: offer.book_uuid,
            progress: offer.position.locator.total_progression(),
            timestamp_ms: offer.position.timestamp,
            title: offer.position.locator.title,
        }
    }
}

/// One book of the server's catalogue.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct StorytellerBook {
    pub uuid: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub authors: Vec<String>,
    pub narrators: Vec<String>,
    pub series: Vec<StorytellerSeries>,
    /// None, like the two below, when the server has no such file.
    pub ebook: Option<StorytellerFile>,
    pub audiobook: Option<StorytellerFile>,
    pub readaloud: Option<StorytellerFile>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct StorytellerSeries {
    pub name: String,
    pub position: Option<f64>,
}

/// One edition of a book on the server.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StorytellerFile {
    pub size: Option<u64>,
    pub duration_ms: Option<u64>,
    /// Changes with the cover picture; None without one, or from an old server.
    pub cover_key: Option<String>,
}

impl From<CatalogBook> for StorytellerBook {
    fn from(book: CatalogBook) -> Self {
        let file = |edition: CatalogEdition| StorytellerFile {
            size: edition.size,
            duration_ms: edition.duration_ms,
            cover_key: edition.cover,
        };
        let series = |CatalogSeries { name, position }| StorytellerSeries { name, position };
        Self {
            uuid: book.uuid,
            title: book.title,
            subtitle: book.subtitle,
            description: book.description,
            language: book.language,
            authors: book.authors,
            narrators: book.narrators,
            series: book.series.into_iter().map(series).collect(),
            ebook: book.ebook.map(file),
            audiobook: book.audiobook.map(file),
            readaloud: book.readaloud.map(file),
        }
    }
}

/// What to download; the title, author and size are the catalogue's.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StorytellerRequest {
    pub book_uuid: String,
    pub edition: StorytellerEdition,
    pub title: String,
    pub author: String,
    pub size: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum StorytellerStep {
    Queued,
    Preparing,
    /// `total` is None when the server didn't say.
    Downloading {
        done: u64,
        total: Option<u64>,
    },
    Finishing,
}

/// A download that waits or runs.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StorytellerDownload {
    pub download_id: u64,
    pub book_uuid: String,
    pub edition: StorytellerEdition,
    pub step: StorytellerStep,
}

impl From<Running> for StorytellerDownload {
    fn from(Running { id, source, step }: Running) -> Self {
        let StorytellerSource { book_uuid, edition, .. } = source;
        let step = match step {
            Step::Queued => StorytellerStep::Queued,
            Step::Preparing => StorytellerStep::Preparing,
            Step::Downloading { done, total } => StorytellerStep::Downloading { done, total },
            Step::Finishing => StorytellerStep::Finishing,
        };
        Self { download_id: id, book_uuid, edition: edition.into(), step }
    }
}

/// Where a browser sign-in stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum StorytellerBrowserStep {
    /// Not approved yet, or the server can't be reached for now: check again
    /// after the interval.
    Waiting,
    /// The login is saved.
    SignedIn,
    Failed {
        problem: StorytellerProblem,
    },
}

/// No `Debug` prints a cover's bytes: tests and logs would drown in them.
#[derive(Clone, PartialEq, uniffi::Enum)]
pub enum StorytellerEvent {
    /// The end of a sign-in, sign-out or connection test: None when it worked.
    Answered {
        request_id: u64,
        problem: Option<StorytellerProblem>,
    },
    /// A browser sign-in waits for the user: open `link`, whose page shows
    /// `code`, and check again every `interval_ms`.
    BrowserSignInStarted {
        request_id: u64,
        link: String,
        code: String,
        interval_ms: u64,
    },
    BrowserSignInFailed {
        request_id: u64,
        problem: StorytellerProblem,
    },
    BrowserSignInChecked {
        request_id: u64,
        step: StorytellerBrowserStep,
    },
    /// Every book the account may see, in the server's order.
    Catalog {
        request_id: u64,
        books: Vec<StorytellerBook>,
    },
    CatalogFailed {
        request_id: u64,
        problem: StorytellerProblem,
    },
    /// A picture as the server has it, of a few megabytes at most.
    Cover {
        request_id: u64,
        image: Vec<u8>,
    },
    CoverFailed {
        request_id: u64,
        problem: StorytellerProblem,
    },
    /// What waits and runs changed; empty when all is done.
    Downloads {
        downloads: Vec<StorytellerDownload>,
    },
    /// The library has the book. `book_id` is None when the file is saved but
    /// the library wasn't open: its next scan finds it.
    Downloaded {
        download_id: u64,
        book_id: Option<String>,
    },
    /// `Cancelled` too.
    DownloadFailed {
        download_id: u64,
        problem: StorytellerProblem,
    },
    /// Answer to `sync_now`: None when it worked.
    SyncNowDone {
        request_id: u64,
        problem: Option<StorytellerProblem>,
    },
    /// Storyteller position sync status or remembered offers changed.
    SyncStatusChanged {
        status: StorytellerSyncStatus,
        offers: Vec<StorytellerSyncOffer>,
    },
    /// A 401 paused automatic Storyteller sync until the user signs in again.
    AuthPaused,
    /// A thread died: ask the app for a new object. Every request that was not
    /// answered yet failed; downloads go on in the new one.
    WorkerGone,
}
