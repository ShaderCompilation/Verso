//! Reading-position sync with a server, opt in (Settings → Reading →
//! *Progress sync*). The core is protocol-free: a [`Server`] names books
//! and moves positions, and the pure rules here decide when a remote
//! position is offered ([`offer`]) and when ours may overwrite it
//! ([`may_push`]). Both compare only server timestamps, so the Kindle's
//! clock can be wrong; `service` also sends over a position earlier in the
//! book where the server itself only moves forward
//! ([`config::Preset::forward_only`]). Komga gives none: its records are numbered instead
//! ([`Remote::number`]). `sync-state.json` (`state`) keeps this device's id,
//! the cached book keys and what is still to send; the last remote position
//! offered for a book is `BookState::sync_seen`. `service` is the
//! `verso-sync` thread that applies them. `kosync` is the one adapter: the
//! KOReader sync protocol, which BookOrbit and Readest speak too.
//! `clippings` carries highlights to CrossPoint Sync or Readest (upload
//! only). `readest` is Readest's sign-in with a code; its login
//! ([`ReadestLogin`]) is kept apart from the other servers'.
use crate::document::Position;
use crate::sync::config::Matching;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

pub mod clippings;
pub mod config;
pub mod kosync;
pub mod readest;
pub mod service;
pub mod state;
#[cfg(test)]
mod tests;

/// How a server names a book (kosync: the partial MD5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key(pub String);

/// Optional metadata sent when [`Config::send_details`] is on. Servers can
/// use it to name a book and link copies of it. Empty fields are left out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    pub filename: String,
    pub title: String,
    pub authors: String,
    /// The book's language tag (`dc:language`).
    pub language: String,
}
impl Details {
    /// The most bytes of each field. A book file can claim a title of any
    /// length, and these are kept in `sync-state.json` and sent.
    const FIELD_BYTES: usize = 1024;

    pub fn of(path: &Path, metadata: &crate::library::Metadata) -> Self {
        let cap = |text: &str| crate::opds::feed::cap_bytes(text, Self::FIELD_BYTES).to_owned();
        Self {
            filename: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            title: cap(&metadata.title),
            authors: cap(&metadata.authors),
            language: cap(&metadata.language),
        }
    }
}

/// A server's record of a book.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Remote {
    /// An XPointer, or `pdf:<page>` for paged formats.
    pub position: Option<Position>,
    /// 0–1.
    pub percent: Option<f64>,
    /// The device's name, else its kind ("KOReader", "web").
    pub device: String,
    pub device_id: String,
    /// The server's clock, Unix seconds; a number in order when `undated`.
    pub timestamp: u64,
    /// The server gave no time (Komga): `timestamp` is from [`Self::number`]
    /// and never shown ([`Self::time`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undated: bool,
    /// The matching, key and login ([`Login::fingerprint`]) the record was
    /// read under (`service` sets them).
    #[serde(default, skip_serializing_if = "is_contents")]
    pub matching: Matching,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
    /// Certainly left after everything read here, so an app whose reader
    /// chose that may go to it without asking; any other is only offered.
    /// Set by `service` where the newest position wins (`Host::newest_wins`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub newest: bool,
}
impl Remote {
    /// The same record, however it was weighed.
    pub fn same_record(&self, other: &Self) -> bool {
        Self { newest: other.newest, ..self.clone() } == *other
    }
    /// Holds nothing to go to.
    pub fn is_empty(&self) -> bool {
        self.position.is_none() && self.percent.is_none()
    }
    /// The server's time for it, Unix seconds; None for an undated one.
    pub fn time(&self) -> Option<u64> {
        (!self.undated).then_some(self.timestamp)
    }
    /// Numbers an undated record against what was offered and what we sent.
    /// The server keeps one record per book, so one from another device after
    /// our send is newer than it, and one that isn't the record seen is newer
    /// than that. Call it once read under its key ([`Self::read_under`]).
    pub fn number(mut self, seen: Option<&Seen>, pushed: u64) -> Self {
        if self.undated {
            let seen = seen.filter(|s| s.covers(&self));
            let same = |s: &&Seen| {
                s.timestamp >= pushed
                    && s.device_id == self.device_id
                    && s.position == self.position
                    && (self.position.is_some() || (s.percent.is_some() && s.percent == self.basis_points()))
            };
            self.timestamp = seen.filter(same).map_or_else(|| next_number(seen, pushed), |s| s.timestamp);
        }
        self
    }
    fn basis_points(&self) -> Option<u32> {
        self.percent.filter(|p| p.is_finite()).map(|p| (p.clamp(0.0, 1.0) * 10_000.0).round() as u32)
    }
    /// Notes the matching, key and login fingerprint it was read under.
    pub fn read_under(mut self, matching: Matching, key: &Key, login: &str) -> Self {
        self.matching = matching;
        self.key = Some(key.clone());
        self.login = Some(login.to_owned());
        self
    }
}

/// A position read here, to send.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Local {
    pub position: Position,
    /// As `BookState::progress` (0–10000).
    pub progress: u32,
    /// When it was read, Unix seconds on this device's clock.
    pub at: u64,
}

/// The last remote position offered or answered for a book
/// (`BookState::sync_seen`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// The server's timestamp.
    pub timestamp: u64,
    pub device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
    /// Basis points (0–10,000), for undated records without a position. One
    /// saved before they were noted can't tell whether the record moved, so
    /// that record is offered once more: calling it the same could hide a new
    /// place for good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u32>,
    /// The record's matching and key. One saved before they were noted
    /// reads as a file contents one with any key: that was the only
    /// matching then.
    #[serde(default, skip_serializing_if = "is_contents")]
    pub matching: Matching,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
    /// The login it was seen under ([`Login::fingerprint`]). One saved
    /// before it was noted matches any login.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
}
impl Seen {
    pub fn of(remote: &Remote) -> Self {
        Self {
            timestamp: remote.timestamp,
            device_id: remote.device_id.clone(),
            position: remote.position.clone(),
            percent: remote.basis_points(),
            matching: remote.matching,
            key: remote.key.clone(),
            login: remote.login.clone(),
        }
    }
    /// Whether it was seen under the record's matching, key and login: one
    /// seen under another (after the matching changed, a renamed file got
    /// a new name key, or the server or account changed) says nothing
    /// about this record. An unknown key or login matches any.
    pub fn covers(&self, remote: &Remote) -> bool {
        self.covers_key(remote.matching, remote.key.as_ref(), remote.login.as_deref())
    }

    fn covers_key(&self, matching: Matching, key: Option<&Key>, login: Option<&str>) -> bool {
        self.matching == matching
            && self.key.as_ref().zip(key).is_none_or(|(a, b)| a == b)
            && self.login.as_deref().zip(login).is_none_or(|(a, b)| a == b)
    }
}

/// The number after everything offered and sent for a book, for a record or
/// a send the server gives no time for.
pub fn next_number(seen: Option<&Seen>, pushed: u64) -> u64 {
    seen.map_or(0, |s| s.timestamp).max(pushed).saturating_add(1)
}

fn is_contents(matching: &Matching) -> bool {
    *matching == Matching::Contents
}

/// The position that stopped a send, for the message about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Newer {
    /// The book's title, else its file name; empty when neither is known.
    pub book: String,
    /// The record's [`Remote::device`]; may be empty.
    pub device: String,
    /// 0–100.
    pub percent: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncError {
    /// 401: wrong username or password. Automatic sync stops until the
    /// login changes.
    Unauthorized,
    /// 403.
    Forbidden,
    /// 429, with `Retry-After` in seconds when the server gave one.
    TooManyRequests { retry_after: Option<u64> },
    /// Any other status the server answered with.
    Status(u16),
    /// No answer: no network, a timeout, a refused connection. The text
    /// never names the server (`FetchError::reason`): it is logged.
    Network(String),
    /// An answer that isn't what the protocol says.
    Unreadable,
    /// The login check got a page, not a kosync answer: the address is a
    /// website, not the sync server's root.
    NotSyncServer,
    /// The server accepted a book's first position, but reading it back
    /// found no record: it didn't keep it.
    NotKept,
    /// A newer remote position stopped the send. The connection worked.
    Conflict(Newer),
    /// *Sync now* or *Test connection* with sync Off.
    Off,
    /// *Sync now* or *Test connection* without a complete server login.
    NoLogin,
    /// `sync-state.json` couldn't be read.
    Storage,
}
impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized => f.write_str("Wrong username or password"),
            Self::Forbidden => f.write_str("The server refused access"),
            Self::TooManyRequests { .. } => f.write_str("The server is busy"),
            Self::Status(code) => write!(f, "The server answered {code}"),
            Self::Network(e) => write!(f, "Couldn't reach the server: {e}"),
            Self::Unreadable => f.write_str("The server's answer couldn't be read"),
            Self::NotSyncServer => f.write_str("The address doesn't answer as a sync server"),
            Self::NotKept => f.write_str("The server didn't keep the position"),
            // Without the book's title: this goes into the log.
            Self::Conflict(_) => f.write_str("Another device has a newer position"),
            Self::Off => f.write_str("Progress sync is off"),
            Self::NoLogin => f.write_str("Server login isn't set"),
            Self::Storage => f.write_str("Couldn't read the saved sync state"),
        }
    }
}
impl std::error::Error for SyncError {}

/// What the server returned for a position sent to it.
#[derive(Debug, PartialEq)]
pub enum PushReply {
    Timestamp(u64),
    NoTimestamp,
    /// The adapter already checked what the server kept.
    ReadBack(Remote),
}

/// A sync server, behind one protocol. URLs, headers and how a book is
/// named stay in the adapter.
pub trait Server: Send + Sync {
    /// How this server names a book; cached per file stamp (`state`).
    fn book_key(&self, path: &Path) -> io::Result<Key>;
    fn pull(&self, key: &Key) -> Result<Option<Remote>, SyncError>;
    /// Sends a position, with the book's details when given.
    fn push(&self, key: &Key, local: &Local, details: Option<&Details>) -> Result<PushReply, SyncError>;
    /// Sends a batch of highlight items for the book `key` named; returns
    /// how many the server accepted. The default answers 404 (no clippings
    /// API), which is what a server without one says.
    fn send_clippings(&self, _key: &Key, _items: &[clippings::Item]) -> Result<usize, SyncError> {
        Err(SyncError::Status(404))
    }
    /// *Test connection*.
    fn check(&self) -> Result<(), SyncError>;
}

/// What to do with a pulled position when a book opens or the Kindle wakes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Ours, old, or already dealt with.
    Nothing,
    /// New, but on the page shown (or Readest just behind it) or not in the
    /// book: recorded as seen without asking.
    Record,
    /// New and elsewhere: the card or the pill offers it.
    Show,
}

/// How many pages behind the page shown a Readest record may be and still be
/// recorded as seen without asking. Readest saves the top of its own, larger
/// page as soon as a book opens there, so a book opened in Readest and then
/// read on in Verso comes back from Readest a little behind the page Verso
/// shows; offering it would say "Readest: p. 10, behind this page" though
/// nobody moved. Further behind, or ahead by any amount, is still offered.
const READEST_BEHIND: usize = 3;

/// Whether a remote position on `page` is elsewhere than `here`, the page
/// shown, and so should be offered rather than recorded silently. `remote`
/// is the server record, or None for a KOReader sidecar, which keeps the
/// plain page rule. A Readest record at most [`READEST_BEHIND`] pages behind
/// `here` counts as on the same page.
pub fn elsewhere(remote: Option<&Remote>, page: usize, here: usize) -> bool {
    if page == here {
        return false;
    }
    if let Some(remote) = remote
        && remote.device_id == "readest"
        && page < here
        && here - page <= READEST_BEHIND
    {
        return false;
    }
    true
}

/// Decides an offer, as KOReader's check does. `ours` is this device's id,
/// `pushed` the server's timestamp of our last push for the book, `here`
/// the page shown and `page` the remote's page: by its position, else by
/// its percentage, None with neither.
pub fn offer(remote: &Remote, ours: &str, seen: Option<&Seen>, pushed: u64, here: usize, page: Option<usize>) -> Offer {
    if !fresh(remote, ours, seen, pushed) {
        return Offer::Nothing;
    }
    // 4. On another page.
    match page {
        Some(page) if elsewhere(Some(remote), page, here) => Offer::Show,
        _ => Offer::Record,
    }
}

/// Rules 1–3 of [`offer`], which need no page: a remote worth locating.
pub fn fresh(remote: &Remote, ours: &str, seen: Option<&Seen>, pushed: u64) -> bool {
    // 1. Somewhere to go, from another device.
    if remote.is_empty() || remote.device_id == ours {
        return false;
    }
    // 2. Newer than what was offered and what we sent.
    let seen = seen.filter(|s| s.covers(remote));
    let seen_at = seen.map_or(0, |s| s.timestamp);
    if remote.timestamp <= seen_at.max(pushed) {
        return false;
    }
    // 3. Ignore a resend of the position we acknowledged. If we pushed
    // since then, the other reader may have deliberately returned to it.
    // A percentage alone can't establish that the position is unchanged.
    pushed > seen_at || remote.position.is_none() || seen.and_then(|s| s.position.as_ref()) != remote.position.as_ref()
}

/// Only a record the reader can be offered may block a send.
pub fn may_push(remote: Option<&Remote>, ours: &str, seen: Option<&Seen>, pushed: u64) -> bool {
    remote.is_none_or(|r| !fresh(r, ours, seen, pushed))
}
