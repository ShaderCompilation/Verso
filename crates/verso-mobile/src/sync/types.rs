//! Progress sync's flat records and enums.

use std::time::Instant;

use verso_core::sync::config::{Config, Matching, Preset};
use verso_core::sync::service::{Service, SignInError, SignInStep};
use verso_core::sync::{Remote, SyncError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SyncServer {
    BookOrbit,
    KoReader,
    CrossPoint,
    Readest,
    /// Another server with KOReader's protocol.
    Other,
}

impl From<SyncServer> for Preset {
    fn from(server: SyncServer) -> Self {
        match server {
            SyncServer::BookOrbit => Self::BookOrbit,
            SyncServer::KoReader => Self::Koreader,
            SyncServer::CrossPoint => Self::CrossPoint,
            SyncServer::Readest => Self::Readest,
            SyncServer::Other => Self::Other,
        }
    }
}

impl From<Preset> for SyncServer {
    fn from(preset: Preset) -> Self {
        match preset {
            Preset::BookOrbit => Self::BookOrbit,
            Preset::Koreader => Self::KoReader,
            Preset::CrossPoint => Self::CrossPoint,
            Preset::Readest => Self::Readest,
            Preset::Other => Self::Other,
        }
    }
}

/// How the same book is found on the other devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SyncMatching {
    Contents,
    FileName,
}

impl From<SyncMatching> for Matching {
    fn from(matching: SyncMatching) -> Self {
        match matching {
            SyncMatching::Contents => Self::Contents,
            SyncMatching::FileName => Self::Filename,
        }
    }
}

/// The saved setup, without the login's secrets.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SyncSetup {
    pub on: bool,
    /// Off because the reader turned it off, not because it never was on.
    pub turned_off: bool,
    pub server: SyncServer,
    /// The typed address; None for a server that has its own.
    pub address: Option<String>,
    /// The account signed in to this server; None when signed out.
    pub username: Option<String>,
    pub matching: SyncMatching,
    /// None: this server takes no book details.
    pub send_details: Option<bool>,
    /// None: this server takes no highlights.
    pub send_highlights: Option<bool>,
    /// The server says which position is newer, so an automatic move is
    /// possible. For any other the app can only ask.
    pub can_move: bool,
}

impl SyncSetup {
    pub(super) fn of(config: &Config, turned_off: bool) -> Self {
        let preset = config.preset;
        let takes_more = !matches!(preset, Preset::BookOrbit | Preset::Koreader);
        Self {
            on: config.on,
            turned_off,
            server: preset.into(),
            address: (!preset.fixed_address()).then(|| config.address.clone()),
            username: config.has_login().then(|| config.login().username),
            matching: match config.matching {
                Matching::Contents => SyncMatching::Contents,
                Matching::Filename => SyncMatching::FileName,
            },
            send_details: takes_more.then(|| config.send_details()),
            send_highlights: takes_more.then(|| config.send_highlights()),
            can_move: preset.stamps_arrivals(),
        }
    }
}

/// Why sync, or a test of it, didn't work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SyncProblem {
    /// Wrong username or password, or a revoked key.
    LoginRejected,
    /// The server refused access.
    Refused,
    /// The server asked to wait, this many seconds if it said.
    Busy {
        retry_after: Option<u64>,
    },
    /// The server answered another error.
    ServerStatus {
        code: u16,
    },
    /// The phone has no network: nothing is wrong with the setup.
    Offline,
    /// No answer from the server.
    Unreachable,
    /// An answer that makes no sense.
    Unreadable,
    /// The address answers, but not as a sync server.
    NotSyncServer,
    /// The server took a position and didn't keep it.
    NotKept,
    /// It worked, and another device's newer position waits to be answered.
    NewerElsewhere,
    Off,
    NoLogin,
    /// The phone couldn't read or save its own files.
    Storage,
    /// A sign-in code ran out.
    Expired,
}

impl SyncProblem {
    pub(super) fn of(error: &SyncError, offline: bool) -> Self {
        match error {
            SyncError::Unauthorized => Self::LoginRejected,
            SyncError::Forbidden => Self::Refused,
            SyncError::TooManyRequests { retry_after } => Self::Busy { retry_after: *retry_after },
            SyncError::Status(code) => Self::ServerStatus { code: *code },
            SyncError::Network(_) if offline => Self::Offline,
            SyncError::Network(_) => Self::Unreachable,
            SyncError::Unreadable => Self::Unreadable,
            SyncError::NotSyncServer => Self::NotSyncServer,
            SyncError::NotKept => Self::NotKept,
            SyncError::Conflict(_) => Self::NewerElsewhere,
            SyncError::Off => Self::Off,
            SyncError::NoLogin => Self::NoLogin,
            SyncError::Storage => Self::Storage,
        }
    }

    fn of_sign_in(error: &SignInError, offline: bool) -> Self {
        match error {
            SignInError::Expired => Self::Expired,
            SignInError::Refused => Self::Refused,
            SignInError::Network(_) if offline => Self::Offline,
            SignInError::Network(_) => Self::Unreachable,
            SignInError::Status(code) => Self::ServerStatus { code: *code },
            SignInError::Unreadable | SignInError::InvalidKeyId => Self::Unreadable,
            SignInError::Storage => Self::Storage,
        }
    }
}

/// How the last request to this server with this login ended.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SyncResult {
    /// Unix seconds.
    pub at: u64,
    pub problem: Option<SyncProblem>,
}

/// Signing in to Readest, and out.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SyncSignIn {
    SignedOut,
    /// Asking for a code.
    Asking,
    /// `code` waits to be confirmed at `link` until `expires_at` (Unix seconds).
    Code {
        code: String,
        link: String,
        expires_at: u64,
    },
    SignedIn,
    Failed {
        problem: SyncProblem,
    },
    SigningOut,
    /// Still signed in.
    SignOutFailed {
        problem: SyncProblem,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SyncStatus {
    /// Since the app started; None before the first request.
    pub last: Option<SyncResult>,
    /// The server refused the login while sync is on: nothing is sent or
    /// checked by itself until it changes. Being offline never sets it.
    pub login_rejected: bool,
    /// The server turned out to take no highlights.
    pub highlights_unsupported: bool,
    pub readest: SyncSignIn,
}

/// Unix seconds. Rounded, so reading a step twice gives the same.
fn unix_time(at: Instant) -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let at = now + at.saturating_duration_since(Instant::now());
    // To ten seconds: a code lasts minutes.
    (at.as_secs() + 5) / 10 * 10
}

pub(super) fn status(config: &Config, service: &Service, offline: bool) -> SyncStatus {
    let status = service.status();
    let last = status.last_for(config).map(|(at, result)| SyncResult {
        at: *at,
        problem: result.as_ref().err().map(|e| SyncProblem::of(e, offline)),
    });
    let readest = match service.sign_in_step() {
        SignInStep::Idle => SyncSignIn::SignedOut,
        SignInStep::Waiting => SyncSignIn::Asking,
        SignInStep::Code { code, link, expires } => SyncSignIn::Code { code, link, expires_at: unix_time(expires) },
        SignInStep::SignedIn => SyncSignIn::SignedIn,
        SignInStep::Failed(e) => SyncSignIn::Failed { problem: SyncProblem::of_sign_in(&e, offline) },
        SignInStep::SigningOut => SyncSignIn::SigningOut,
        SignInStep::SignOutFailed(e) => SyncSignIn::SignOutFailed { problem: SyncProblem::of_sign_in(&e, offline) },
    };
    SyncStatus {
        last,
        login_rejected: config.on && status.stopped_for(config),
        highlights_unsupported: status.clippings_unsupported_for(config),
        readest,
    }
}

/// Another device's newer position in a book.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct SyncOffer {
    pub book_id: String,
    /// Of the whole book, 0 to 1, when the device sent it.
    pub progress: Option<f64>,
    /// The device's name as the server has it; may be empty.
    pub device: String,
    /// Unix seconds, by the server's clock; 0 when it gave no time (Komga).
    /// Only for showing: whether it is
    /// later than what was read here is `newest`.
    pub left_at: u64,
    /// Certainly left after everything read here, so an app that may move by
    /// itself can go there. Any other is only a question.
    pub newest: bool,
}

impl SyncOffer {
    pub(super) fn of(book_id: String, remote: &Remote) -> Self {
        Self {
            book_id,
            progress: remote.percent,
            device: remote.device.clone(),
            left_at: remote.time().unwrap_or(0),
            newest: remote.newest,
        }
    }
}

/// What became of a change to the setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SyncChange {
    Saved,
    /// Nothing changed: the phone couldn't save it.
    NotSaved,
    /// The address is missing.
    NoAddress,
    /// It has spaces.
    AddressSpaces,
    /// It needs `https://` or `http://`.
    AddressScheme,
    /// It has a username or password in it, which belong in their own fields.
    AddressHasLogin,
    /// The username or password is missing.
    NoLogin,
    /// It can't be a login for this server.
    BadLogin,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum SyncEvent {
    /// A change to the setup ended.
    Changed {
        request_id: u64,
        result: SyncChange,
    },
    /// *Test connection* or *Sync now* ended; no problem: it worked.
    Answered {
        request_id: u64,
        problem: Option<SyncProblem>,
    },
    /// The status or the offers changed.
    Updated {
        status: SyncStatus,
        offers: Vec<SyncOffer>,
    },
    WorkerGone,
}
