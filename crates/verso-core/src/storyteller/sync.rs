//! Storyteller v2 bidirectional reading-position sync:
//! `GET` / `POST /api/v2/books/:uuid/positions` on the dedicated
//! `verso-storyteller-sync` worker thread.
//!
//! - Positions use Readium locators (`href`, `type`, `locations.totalProgression`,
//!   `locations.cssSelector` / `locations.fragments`) paired with UTC Unix
//!   millisecond timestamps (Storyteller v2's wire format).
//! - A pull resolves by last-update-wins ([`resolve_conflict`]): a strictly
//!   newer remote is offered to the reader, else the local position stands.
//! - A push never goes over a record this device hasn't seen, however old the
//!   push is: the server only compares timestamps, so the worker asks with
//!   `GET` before each `POST`. A record later than the last one pushed or
//!   settled is offered, and the push waits until the offer is settled. A `409`
//!   on `POST` means one came in between, and is fetched the same way.
//!   Unreadable replies leave that book queued without scheduling a retry
//!   or blocking later books.
//! - Offline pushes coalesce per book in `storyteller-sync-state.json`
//!   (written atomically while the store isn't frozen), back off on network and server
//!   errors (1, 5, 15 min, extended by `Retry-After` up to 1 h), and flush
//!   when the timer expires. Only network delays end on [`SyncJob::Reconnected`].
//! - A `401 Unauthorized` pauses automatic sync without losing queued pushes
//!   until the login changes ([`SyncJob::CredentialsChanged`]) or the user runs
//!   a manual sync ([`SyncJob::SyncNow`]).
//! - Tokens and server addresses never appear in `Debug` output or logs.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use super::client::{Client, Error as ClientHttpError, Login, MAX_CATALOG_BYTES};
use super::{StorytellerSource, is_uuid};
use crate::device::Waker;
use crate::document::{CreDocument, Document, Position};
use crate::lock::MutexExt;
use crate::net::FetchError;
use crate::network::{self, CONNECT_WAIT, Network};
use crate::opds::client::ClientError;
use crate::reader::offer::page_by_progress;
use crate::store::Store;

/// State file under `<data>/`, owned exclusively by `verso-storyteller-sync`.
pub const STATE_FILE: &str = "storyteller-sync-state.json";
/// Bound on a single position JSON reply from the server.
const MAX_POSITION_BYTES: u64 = 64 << 10;
/// Bound on `storyteller-sync-state.json` on disk.
const MAX_STATE_BYTES: u64 = 2 << 20;
/// Upper bound on plausible server timestamps (2999-12-31 / 3000-01-01 UTC in ms;
/// well below `i64::MAX` so Kotlin `.toLong()` can never overflow negative).
const MAX_TIMESTAMP_MS: u64 = 32_503_680_000_000;
const MAX_HREF_BYTES: usize = 1024;
const MAX_MEDIA_TYPE_BYTES: usize = 128;
const MAX_TITLE_BYTES: usize = 512;
const MAX_SELECTOR_BYTES: usize = 1024;
const MAX_FRAGMENTS: usize = 16;
const MAX_FRAGMENT_BYTES: usize = 256;
const MAX_OFFERS: usize = 50;
const MAX_PENDING: usize = 500;
const MAX_TRACKED_BOOKS: usize = 5_000;
const MAX_EVENTS: usize = 32;

/// Default backoff steps for network and server failures.
const DEFAULT_BACKOFF: [Duration; 3] =
    [Duration::from_secs(60), Duration::from_secs(5 * 60), Duration::from_secs(15 * 60)];
/// Longest server `Retry-After` honoured.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

/// Locations sub-object of a Readium locator.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReadiumLocations {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragments: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progression: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_progression: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub css_selector: Option<String>,
}

/// Readium locator exchanged with Storyteller v2 `/api/v2/books/:uuid/positions`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadiumLocator {
    pub href: String,
    #[serde(rename = "type")]
    pub media_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locations: Option<ReadiumLocations>,
}

impl ReadiumLocator {
    /// Keep chapter titles within the wire limit, even for multibyte text.
    pub fn set_title(&mut self, title: &str) {
        self.title = (!title.is_empty()).then(|| title[..title.floor_char_boundary(MAX_TITLE_BYTES)].to_owned());
    }

    /// The resource path without query, fragment or leading `/`.
    pub fn clean_href(&self) -> &str {
        let base = self.href.split(['#', '?']).next().unwrap_or("");
        base.trim_start_matches('/')
    }

    /// Validated `totalProgression` in `0.0..=1.0`, if present and finite.
    pub fn total_progression(&self) -> Option<f64> {
        let p = self.locations.as_ref()?.total_progression?;
        p.is_finite().then(|| p.clamp(0.0, 1.0))
    }

    /// Best-effort HTML element ID from `cssSelector`, `fragments`, or `#id` in
    /// `href`. Skips `key=value` media fragments such as `t=12.5` or `char=42`.
    pub fn element_id(&self) -> Option<Cow<'_, str>> {
        if let Some(locations) = &self.locations {
            if let Some(id) = locations.css_selector.as_deref().and_then(extract_css_id) {
                return Some(id);
            }
            if let Some(fragments) = &locations.fragments {
                for raw in fragments {
                    let candidate = raw.trim().trim_start_matches('#');
                    if !candidate.is_empty() && !candidate.contains('=') {
                        return Some(Cow::Borrowed(candidate));
                    }
                }
            }
        }
        let (_, frag) = self.href.split_once('#')?;
        let candidate = frag.trim();
        (!candidate.is_empty() && !candidate.contains('=')).then_some(Cow::Borrowed(candidate))
    }

    /// Bounds untrusted server strings and sanitizes non-finite floats.
    fn sanitize(&mut self) -> bool {
        if self.href.len() > MAX_HREF_BYTES || self.media_type.len() > MAX_MEDIA_TYPE_BYTES {
            return false;
        }
        if let Some(title) = &mut self.title
            && title.len() > MAX_TITLE_BYTES
        {
            title.truncate(title.floor_char_boundary(MAX_TITLE_BYTES));
        }
        if let Some(loc) = &mut self.locations {
            if let Some(sel) = &loc.css_selector
                && sel.len() > MAX_SELECTOR_BYTES
            {
                return false;
            }
            if let Some(frags) = &mut loc.fragments {
                if frags.len() > MAX_FRAGMENTS {
                    frags.truncate(MAX_FRAGMENTS);
                }
                frags.retain(|f| f.len() <= MAX_FRAGMENT_BYTES);
            }
            if loc.total_progression.is_some_and(|p| !p.is_finite()) {
                loc.total_progression = None;
            }
            if loc.progression.is_some_and(|p| !p.is_finite()) {
                loc.progression = None;
            }
        }
        !self.href.is_empty() || self.total_progression().is_some()
    }
}

/// Wire payload for `GET` / `POST /api/v2/books/:uuid/positions`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StorytellerPosition {
    pub locator: ReadiumLocator,
    /// UTC Unix timestamp in milliseconds.
    pub timestamp: u64,
}

/// Formats an HTML element ID as a CSS `#id` selector, escaping characters per
/// CSSOM `CSS.escape()` ("serialize an identifier") so `querySelector` and
/// [`extract_css_id`] round-trip IDs starting with digits or containing `.`,
/// `:`, whitespace, control characters, etc. Returns `None` for an empty ID.
pub fn css_id_selector(id: &str) -> Option<String> {
    use std::fmt::Write;
    if id.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(id.len() + 1);
    out.push('#');
    let mut chars = id.chars().enumerate().peekable();
    let mut first = None;
    while let Some((i, ch)) = chars.next() {
        if i == 0 {
            first = Some(ch);
        }
        let code = ch as u32;
        if code == 0 {
            out.push('\u{FFFD}');
        } else if (0x01..=0x1f).contains(&code)
            || code == 0x7f
            || (i == 0 && ch.is_ascii_digit())
            || (i == 1 && ch.is_ascii_digit() && first == Some('-'))
        {
            let _ = write!(out, "\\{code:x} ");
        } else if i == 0 && ch == '-' && chars.peek().is_none() {
            out.push_str("\\-");
        } else if code >= 0x80 || ch == '-' || ch == '_' || ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else {
            out.push('\\');
            out.push(ch);
        }
    }
    Some(out)
}

/// Extracts the last `#id` identifier from a CSS selector (e.g. `"#s1"`,
/// `"body > section#ch1 > p#para-2.lead"` → `Some("para-2")`), unescaping CSS
/// backslash escapes (`\#`, `\.`, `\:`, `\31 23`) and ignoring `#` inside
/// quoted strings or `[...]` attribute selectors.
pub fn extract_css_id(selector: &str) -> Option<Cow<'_, str>> {
    let mut found: Option<Cow<'_, str>> = None;
    let bytes = selector.as_bytes();
    let mut i = 0;
    let mut bracket_depth: usize = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\\' => i = (i + 2).min(bytes.len()),
            b'"' | b'\'' => {
                quote = Some(b);
                i += 1;
            }
            b'[' => {
                bracket_depth += 1;
                i += 1;
            }
            b']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                i += 1;
            }
            b'#' if bracket_depth == 0 => {
                let start = i + 1;
                let mut end = start;
                let mut has_escape = false;
                while end < bytes.len() {
                    let c = bytes[end];
                    if c == b'\\' {
                        has_escape = true;
                        end += 1;
                        if end >= bytes.len() || bytes[end] == b'\n' || bytes[end] == b'\r' {
                            break;
                        }
                        if hex_val(bytes[end]).is_some() {
                            let mut digits = 0;
                            while end < bytes.len() && digits < 6 && hex_val(bytes[end]).is_some() {
                                end += 1;
                                digits += 1;
                            }
                            if end < bytes.len() {
                                if bytes[end] == b'\r' && end + 1 < bytes.len() && bytes[end + 1] == b'\n' {
                                    end += 2;
                                } else if matches!(bytes[end], b' ' | b'\t' | b'\n' | b'\r' | 0x0c) {
                                    end += 1;
                                }
                            }
                        } else {
                            // Advance by one UTF-8 char.
                            let ch_len = selector[end..].chars().next().map_or(1, char::len_utf8);
                            end += ch_len;
                        }
                    } else if c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || !c.is_ascii() {
                        end += 1;
                    } else {
                        break;
                    }
                }
                if end > start {
                    let raw = &selector[start..end];
                    let id = if has_escape { Cow::Owned(unescape_css_ident(raw)) } else { Cow::Borrowed(raw) };
                    if !id.is_empty() {
                        found = Some(id);
                    }
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    found
}

fn unescape_css_ident(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 1;
            if i >= bytes.len() {
                break;
            }
            if hex_val(bytes[i]).is_some() {
                let mut code: u32 = 0;
                let mut digits = 0;
                while i < bytes.len()
                    && digits < 6
                    && let Some(v) = hex_val(bytes[i])
                {
                    code = (code << 4) | u32::from(v);
                    i += 1;
                    digits += 1;
                }
                if i < bytes.len() {
                    if bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                        i += 2;
                    } else if matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0c) {
                        i += 1;
                    }
                }
                let ch =
                    if code == 0 || code > 0x10_FFFF { '\u{FFFD}' } else { char::from_u32(code).unwrap_or('\u{FFFD}') };
                out.push(ch);
            } else if let Some(ch) = raw[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            }
        } else if let Some(ch) = raw[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Maps EPUB spine indices (crengine fragment order) ↔ archive `href` paths.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpineMap {
    hrefs: Vec<String>,
}

impl SpineMap {
    pub fn new(hrefs: Vec<String>) -> Self {
        Self { hrefs }
    }

    /// Reads the spine map from an EPUB file on disk.
    pub fn from_epub(path: &Path) -> anyhow::Result<Self> {
        Ok(Self::new(crate::library::epub::spine_hrefs_at(path)?))
    }

    pub fn is_empty(&self) -> bool {
        self.hrefs.is_empty()
    }

    pub fn last_spine(&self) -> usize {
        self.hrefs.len().saturating_sub(1)
    }

    pub fn href_for_spine(&self, spine: usize) -> Option<&str> {
        self.hrefs.get(spine).map(String::as_str)
    }

    /// Resolves a Readium `href` to a crengine spine index, matching exact
    /// archive paths first and OPF-relative suffixes second (e.g. `ch1.xhtml`
    /// matching `OEBPS/ch1.xhtml`).
    pub fn spine_for_href(&self, href: &str) -> Option<usize> {
        let clean = percent_decode(href.split(['#', '?']).next().unwrap_or("").trim_start_matches('/'));
        if clean.is_empty() {
            return None;
        }
        if let Some(idx) = self.hrefs.iter().position(|h| h == &clean || percent_decode(h) == clean) {
            return Some(idx);
        }
        let suffix = format!("/{clean}");
        self.hrefs.iter().position(|h| {
            let decoded = percent_decode(h);
            decoded.ends_with(&suffix) || clean.ends_with(&format!("/{decoded}"))
        })
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Result of resolving a [`ReadiumLocator`] against an open crengine document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedLocator {
    /// Matched by EPUB `href` + element ID (or spine start when no ID or
    /// `totalProgression` was given).
    Element { position: Position, page: usize },
    /// Fell back to `totalProgression` across the document's pages.
    TotalProgression { page: usize, progress: u32 },
}

/// Converts a crengine reading position into a Readium locator suitable for
/// `POST /api/v2/books/:uuid/positions`.
pub fn to_readium_locator(
    doc: &mut CreDocument,
    spine: &SpineMap,
    position: &Position,
    total_progression: f64,
    title: Option<String>,
) -> ReadiumLocator {
    let progression = if total_progression.is_finite() { Some(total_progression.clamp(0.0, 1.0)) } else { None };
    let (href, id) = if !spine.is_empty() {
        match doc.nearest_epub_id(position, spine.last_spine()) {
            Some((idx, id)) => (spine.href_for_spine(idx).unwrap_or_default().to_owned(), id),
            None => (String::new(), String::new()),
        }
    } else {
        (String::new(), String::new())
    };
    let has_id = !id.is_empty();
    ReadiumLocator {
        href,
        media_type: "application/xhtml+xml".to_owned(),
        title,
        locations: Some(ReadiumLocations {
            fragments: has_id.then(|| vec![id.clone()]),
            css_selector: css_id_selector(&id),
            total_progression: progression,
            progression: None,
            position: None,
        }),
    }
}

/// Resolves a [`ReadiumLocator`] onto an open crengine document:
/// 1. `href` + element ID (`cssSelector`, `fragments`, or `#id` on `href`) via
///    `CreDocument::resolve_id`.
/// 2. `totalProgression` fallback via [`page_by_progress`].
/// 3. `href` alone (start of spine item) when neither element ID nor
///    `totalProgression` is available.
pub fn resolve_readium_locator(
    doc: &mut CreDocument,
    spine: &SpineMap,
    locator: &ReadiumLocator,
) -> Option<ResolvedLocator> {
    let spine_idx = spine.spine_for_href(locator.clean_href());
    if let (Some(idx), Some(id)) = (spine_idx, locator.element_id())
        && let Some(target) = doc.resolve_id(idx, &id)
    {
        return Some(ResolvedLocator::Element { position: target.range.start, page: target.first_page });
    }
    if let Some(p) = locator.total_progression() {
        let pages = doc.page_count();
        if pages > 0 {
            let (page, progress) = page_by_progress(p, pages);
            return Some(ResolvedLocator::TotalProgression { page, progress });
        }
    }
    if let Some(idx) = spine_idx
        && let Some(target) = doc.resolve_id(idx, "")
    {
        return Some(ResolvedLocator::Element { position: target.range.start, page: target.first_page });
    }
    None
}

/// Last-update-wins comparison between a local UTC ms timestamp and a remote
/// Storyteller UTC ms timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// Local timestamp is strictly newer: push local to the server.
    PushLocal,
    /// Remote timestamp is strictly newer: offer remote to the reader.
    TakeRemote,
    /// Equal timestamps: nothing to push or offer.
    Equal,
}

/// Compares UTC millisecond timestamps using last-update-wins semantics.
pub fn resolve_conflict(local_timestamp_ms: u64, remote_timestamp_ms: u64) -> Resolution {
    match local_timestamp_ms.cmp(&remote_timestamp_ms) {
        Ordering::Greater => Resolution::PushLocal,
        Ordering::Less => Resolution::TakeRemote,
        Ordering::Equal => Resolution::Equal,
    }
}

/// Result of `POST /api/v2/books/:uuid/positions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushOutcome {
    /// 204 (or 200): server saved our position.
    Saved,
    /// 409: server already has a newer (or equal-timestamp differing) position.
    Conflict,
}

/// Why a Storyteller position sync request failed. Never contains tokens or URLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PositionSyncError {
    /// Sync is disabled in settings.
    Off,
    /// No Storyteller login is configured.
    SignedOut,
    /// 401: token expired or revoked. Pauses automatic sync until login changes.
    Unauthorized,
    /// 403: token lacks `bookRead` or server is in demo mode.
    Forbidden,
    /// 404 on `POST`: book does not exist on the server.
    NotFound,
    /// 429, with `Retry-After` in seconds if provided.
    TooManyRequests { retry_after: Option<u64> },
    /// TLS or insecure-transport failure.
    NotSecure,
    /// Server reply exceeded the position size limit.
    TooLarge,
    /// Redirected to another origin or invalid redirect.
    Elsewhere,
    /// Other HTTP status.
    Status(u16),
    /// Network / transport error (offline, timeout, refused).
    Network(String),
    /// Server reply was not valid Storyteller position JSON.
    Malformed,
    /// Book UUID was not a valid UUID.
    BadBook,
    /// The sync worker thread exited or panicked before answering.
    WorkerGone,
}

impl PositionSyncError {
    /// Whether this failure should trigger exponential backoff and keep pending
    /// pushes queued for retry.
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Status(400 | 413 | 422) => false,
            Self::Network(_)
            | Self::TooManyRequests { .. }
            | Self::Forbidden
            | Self::NotSecure
            | Self::Elsewhere
            | Self::Status(_) => true,
            _ => false,
        }
    }
}

impl From<ClientHttpError> for PositionSyncError {
    fn from(e: ClientHttpError) -> Self {
        match e {
            ClientHttpError::Request(ClientError::Login) => Self::Unauthorized,
            ClientHttpError::Request(ClientError::Forbidden) => Self::Forbidden,
            ClientHttpError::Request(ClientError::NotFound) => Self::NotFound,
            ClientHttpError::Request(ClientError::Status(code)) => Self::Status(code),
            ClientHttpError::Request(ClientError::Fetch(FetchError::TooLarge(_))) => Self::TooLarge,
            ClientHttpError::Request(ClientError::Fetch(FetchError::Tls(_) | FetchError::Insecure(_))) => {
                Self::NotSecure
            }
            ClientHttpError::Request(ClientError::Fetch(fe)) => Self::Network(fe.reason()),
            ClientHttpError::Request(ClientError::Save(se)) => Self::Network(format!("{se:?}")),
            ClientHttpError::Elsewhere => Self::Elsewhere,
            ClientHttpError::Malformed => Self::Malformed,
        }
    }
}

impl Client {
    /// `GET /api/v2/books/:uuid/positions`.
    /// Returns `Ok(None)` on `404` (server has no stored position).
    pub fn get_position(&self, book_uuid: &str) -> Result<Option<StorytellerPosition>, PositionSyncError> {
        if !is_uuid(book_uuid) {
            return Err(PositionSyncError::BadBook);
        }
        let path = format!("/api/v2/books/{book_uuid}/positions");
        let answer = self.get_answer(&path, MAX_POSITION_BYTES)?;
        match answer.status {
            200 => {
                let mut pos: StorytellerPosition =
                    serde_json::from_slice(&answer.body).map_err(|_| PositionSyncError::Malformed)?;
                if pos.timestamp > MAX_TIMESTAMP_MS || !pos.locator.sanitize() {
                    return Err(PositionSyncError::Malformed);
                }
                Ok(Some(pos))
            }
            404 => Ok(None),
            401 => Err(PositionSyncError::Unauthorized),
            403 => Err(PositionSyncError::Forbidden),
            429 => Err(PositionSyncError::TooManyRequests { retry_after: answer.retry_after }),
            status => Err(PositionSyncError::Status(status)),
        }
    }

    /// `POST /api/v2/books/:uuid/positions` (body `{locator, timestamp}`,
    /// `max_redirects(0)`).
    /// Returns `Saved` on 204/200 and `Conflict` on 409.
    pub fn post_position(
        &self,
        book_uuid: &str,
        position: &StorytellerPosition,
    ) -> Result<PushOutcome, PositionSyncError> {
        if !is_uuid(book_uuid) {
            return Err(PositionSyncError::BadBook);
        }
        let body = serde_json::to_vec(position).map_err(|_| PositionSyncError::Malformed)?;
        let path = format!("/api/v2/books/{book_uuid}/positions");
        let answer = self.post_json(&path, &body, MAX_POSITION_BYTES)?;
        match answer.status {
            200 | 204 => Ok(PushOutcome::Saved),
            409 => Ok(PushOutcome::Conflict),
            404 => Err(PositionSyncError::NotFound),
            401 => Err(PositionSyncError::Unauthorized),
            403 => Err(PositionSyncError::Forbidden),
            429 => Err(PositionSyncError::TooManyRequests { retry_after: answer.retry_after }),
            status => Err(PositionSyncError::Status(status)),
        }
    }

    /// Lightweight authenticated check (`GET /api/v2/books?limit=1`) used by
    /// manual sync when there are no pending pushes and no open book to pull.
    fn check_connection(&self) -> Result<(), PositionSyncError> {
        let answer = self.get_answer("/api/v2/books?limit=1", MAX_CATALOG_BYTES)?;
        match answer.status {
            200 => {
                serde_json::from_slice::<Vec<IgnoredAny>>(&answer.body).map_err(|_| PositionSyncError::Malformed)?;
                Ok(())
            }
            401 => Err(PositionSyncError::Unauthorized),
            403 => Err(PositionSyncError::Forbidden),
            404 => Err(PositionSyncError::NotFound),
            429 => Err(PositionSyncError::TooManyRequests { retry_after: answer.retry_after }),
            status => Err(PositionSyncError::Status(status)),
        }
    }
}

/// The server answered about a book, but not with a position.
fn unreadable_reply(error: &PositionSyncError) -> bool {
    matches!(error, PositionSyncError::TooLarge | PositionSyncError::Malformed)
}

/// Active Storyteller sync credentials read by the worker. No `Debug` so the
/// token can never reach a log.
#[derive(Clone, PartialEq)]
pub struct SyncCredentials {
    pub login: Login,
    pub server_id: String,
    pub enabled: bool,
}

impl SyncCredentials {
    fn server_key(&self) -> String {
        format!("{}|{}", self.server_id, self.login.address)
    }
}

/// A local position waiting to be pushed to Storyteller.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PendingPush {
    pub book_id: String,
    pub book_uuid: String,
    pub server_id: String,
    pub position: StorytellerPosition,
}

/// A newer remote Storyteller position ready to be offered to the reader.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncOffer {
    pub book_id: String,
    pub book_uuid: String,
    pub position: StorytellerPosition,
}

/// Persisted Storyteller sync state (`<data>/storyteller-sync-state.json`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncState {
    /// Server key (`server_id|address`) that `pushed`, `seen` and `offers` belong to.
    pub server_key: String,
    /// Pending local pushes, coalesced by library `book_id`.
    pub pending: BTreeMap<String, PendingPush>,
    /// Last successfully pushed UTC ms timestamp, by `book_id`.
    pub pushed: BTreeMap<String, u64>,
    /// Last acknowledged/seen remote UTC ms timestamp, by `book_id`.
    pub seen: BTreeMap<String, u64>,
    /// Remembered remote offers for offline open, by `book_id`.
    pub offers: BTreeMap<String, SyncOffer>,
}

impl SyncState {
    pub fn path(data: &Path) -> PathBuf {
        data.join(STATE_FILE)
    }

    pub fn load(path: &Path) -> Self {
        if let Ok(meta) = std::fs::metadata(path)
            && meta.len() > MAX_STATE_BYTES
        {
            log::warn!("storyteller sync: state file exceeds {} bytes, starting fresh", MAX_STATE_BYTES);
            return Self::default();
        }
        let mut state: Self = match crate::store::read_to_edit(path) {
            Ok(Some(state)) => state,
            Ok(None) => Self::default(),
            Err(e) => {
                log::warn!("storyteller sync: reading state failed, starting fresh: {e:#}");
                Self::default()
            }
        };
        state.enforce_bounds();
        state
    }

    fn save(&self, path: &Path, frozen: bool) {
        if frozen {
            return;
        }
        if let Err(e) = crate::store::atomic(path, self) {
            log::warn!("storyteller sync: saving state failed: {e:#}");
        }
    }

    fn scope_to_server(&mut self, server_id: &str, server_key: &str) -> bool {
        if self.server_key == server_key {
            return false;
        }
        self.server_key = server_key.to_owned();
        self.pushed.clear();
        self.seen.clear();
        self.offers.clear();
        self.pending.retain(|_, p| p.server_id == server_id);
        true
    }

    fn enforce_bounds(&mut self) {
        prune_by_timestamp(&mut self.offers, MAX_OFFERS, |o| o.position.timestamp);
        prune_by_timestamp(&mut self.pending, MAX_PENDING, |p| p.position.timestamp);
        prune_by_timestamp(&mut self.pushed, MAX_TRACKED_BOOKS, |&ts| ts);
        prune_by_timestamp(&mut self.seen, MAX_TRACKED_BOOKS, |&ts| ts);
    }

    fn record_offer(&mut self, offer: SyncOffer) {
        self.offers.insert(offer.book_id.clone(), offer);
        prune_by_timestamp(&mut self.offers, MAX_OFFERS, |o| o.position.timestamp);
    }

    fn record_pending(&mut self, book_id: String, pending: PendingPush) {
        self.pending.insert(book_id, pending);
        prune_by_timestamp(&mut self.pending, MAX_PENDING, |p| p.position.timestamp);
    }

    fn record_pushed(&mut self, book_id: String, timestamp: u64) {
        self.pushed.insert(book_id, timestamp);
        prune_by_timestamp(&mut self.pushed, MAX_TRACKED_BOOKS, |&ts| ts);
    }

    fn record_seen(&mut self, book_id: String, timestamp: u64) {
        let entry = self.seen.entry(book_id).or_insert(0);
        if timestamp > *entry {
            *entry = timestamp;
        }
        prune_by_timestamp(&mut self.seen, MAX_TRACKED_BOOKS, |&ts| ts);
    }
}

fn prune_by_timestamp<V>(map: &mut BTreeMap<String, V>, max: usize, ts: impl Fn(&V) -> u64) {
    while map.len() > max {
        let oldest = map.iter().min_by_key(|(_, v)| ts(v)).map(|(id, _)| id.clone());
        if let Some(id) = oldest {
            map.remove(&id);
        } else {
            break;
        }
    }
}

/// Information about the currently open book during a manual [`SyncJob::SyncNow`].
#[derive(Clone, Debug, PartialEq)]
pub struct OpenBookSync {
    pub book_id: String,
    pub source: StorytellerSource,
    pub generation: u64,
    pub local: Option<StorytellerPosition>,
}

/// Jobs sent to `verso-storyteller-sync`.
#[derive(Clone, Debug, PartialEq)]
pub enum SyncJob {
    /// Book opened: pull remote position (or serve remembered offer offline).
    Pull { book_id: String, source: StorytellerSource, local_timestamp_ms: Option<u64>, generation: u64 },
    /// Book closed, paused, or progressed: queue locally and push if allowed.
    Push { book_id: String, source: StorytellerSource, position: StorytellerPosition },
    /// Flush any pending positions (automatic).
    Flush,
    /// Manual sync: bypasses backoff and 401 pause, flushes pending and pulls
    /// the open book if provided.
    SyncNow { request_id: u64, open: Option<OpenBookSync> },
    /// Reader accepted (`taken = true`) or dismissed (`taken = false`) an offer.
    /// Taking it drops the push that waited for the answer; dismissing sends it.
    Settled { book_id: String, timestamp_ms: u64, taken: bool },
    /// Network connectivity returned: clears network-error backoff and flushes.
    Reconnected,
    /// Login, token, or enabled flag changed.
    CredentialsChanged,
    /// User signed out of Storyteller: clears all sync state and pauses.
    SignOut,
}

impl SyncJob {
    fn submitted(&self) -> Option<(&str, u64)> {
        match self {
            Self::Push { book_id, position, .. } => Some((book_id, position.timestamp)),
            Self::Settled { book_id, timestamp_ms, .. } => Some((book_id, *timestamp_ms)),
            Self::SyncNow { open: Some(open), .. } => Some((&open.book_id, open.local.as_ref()?.timestamp)),
            _ => None,
        }
    }
}

/// Events emitted by `verso-storyteller-sync` to the app bridge.
#[derive(Clone, Debug, PartialEq)]
pub enum SyncEvent {
    /// A newer remote position is available for the reader.
    Offer { book_id: String, book_uuid: String, generation: Option<u64>, position: Box<StorytellerPosition> },
    /// Answer to [`SyncJob::SyncNow`].
    SyncNowDone { request_id: u64, result: Result<(), PositionSyncError> },
    /// A 401 paused automatic sync until the user signs in again.
    AuthPaused,
}

/// Current status snapshot for UI/diagnostics.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncStatus {
    pub auth_paused: bool,
    pub pending_count: usize,
    pub last_error: Option<PositionSyncError>,
}

enum Message {
    Job(Box<SyncJob>),
    #[cfg(test)]
    Ping(mpsc::Sender<()>),
    Quit,
}

#[derive(Default)]
struct Shared {
    events: Vec<SyncEvent>,
    offers: BTreeMap<String, SyncOffer>,
    high_water: BTreeMap<String, u64>,
    // Worker snapshots can lag the bridge by a whole network request.
    submitted: BTreeMap<String, u64>,
    ready: bool,
    // Only real moves made while reading the state file need correction.
    // A manual sync of an unmoved open must never invent a newer timestamp.
    early_moves: BTreeMap<(String, u64), u64>,
    status: SyncStatus,
    dead: bool,
    pending_sync_now: Vec<u64>,
}

impl Shared {
    fn floor(&self, id: &str) -> u64 {
        self.high_water.get(id).max(self.submitted.get(id)).copied().unwrap_or(0)
    }
}

struct Hooks {
    credentials: Box<dyn Fn() -> Option<SyncCredentials> + Send>,
    network: Arc<dyn Network>,
    is_frozen: Box<dyn Fn() -> bool + Send>,
    clock: Box<dyn Fn() -> Instant + Send + Sync>,
    asleep: Box<dyn Fn() -> Duration + Send + Sync>,
    backoff: Vec<Duration>,
    waker: Waker,
}

/// Dedicated `verso-storyteller-sync` worker managing bidirectional position
/// sync, offline queueing, backoff, and 401 auto-sync pausing.
pub struct SyncService {
    tx: Mutex<Option<mpsc::Sender<Message>>>,
    handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    shared: Arc<Mutex<Shared>>,
}

impl SyncService {
    /// Spawns `verso-storyteller-sync` using `store.worker_clone()`.
    pub fn new(
        store: &Store,
        network: Arc<dyn Network>,
        waker: Waker,
        credentials: Box<dyn Fn() -> Option<SyncCredentials> + Send>,
    ) -> Arc<Self> {
        let worker_store = store.worker_clone();
        let path = SyncState::path(&worker_store.root());
        let hooks = Hooks {
            credentials,
            network,
            is_frozen: Box::new(move || worker_store.frozen()),
            clock: Box::new(Instant::now),
            asleep: Box::new(crate::sync::service::time_asleep),
            backoff: DEFAULT_BACKOFF.to_vec(),
            waker,
        };
        Arc::new(Self::spawn(path, hooks))
    }

    #[cfg(test)]
    fn with_hooks(
        path: PathBuf,
        network: Arc<dyn Network>,
        waker: Waker,
        credentials: Box<dyn Fn() -> Option<SyncCredentials> + Send>,
        clock: Box<dyn Fn() -> Instant + Send + Sync>,
        asleep: Box<dyn Fn() -> Duration + Send + Sync>,
        backoff: Vec<Duration>,
    ) -> Arc<Self> {
        let hooks = Hooks { credentials, network, is_frozen: Box::new(|| false), clock, asleep, backoff, waker };
        Arc::new(Self::spawn(path, hooks))
    }

    fn spawn(path: PathBuf, hooks: Hooks) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (tx, rx) = mpsc::channel();
        let worker_shared = shared.clone();
        let exit_waker = hooks.waker.clone();
        let spawned = std::thread::Builder::new().name("verso-storyteller-sync".into()).spawn(move || {
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut worker = Worker::new(path, hooks, worker_shared.clone(), rx);
                worker.run();
            }));
            let panicked = run.is_err();
            if panicked {
                log::error!("verso-storyteller-sync panicked");
            }
            let stranded = {
                let mut shared = worker_shared.lock_unpoisoned();
                shared.dead = true;
                let stranded = std::mem::take(&mut shared.pending_sync_now);
                let had_stranded = !stranded.is_empty();
                for request_id in stranded {
                    shared
                        .events
                        .push(SyncEvent::SyncNowDone { request_id, result: Err(PositionSyncError::WorkerGone) });
                }
                had_stranded
            };
            // Nothing else tells that the worker is gone.
            if stranded || panicked {
                exit_waker.wake();
            }
        });
        let (tx, handle) = match spawned {
            Ok(h) => (Some(tx), Some(h)),
            Err(e) => {
                log::error!("starting Storyteller position sync: {e}");
                shared.lock_unpoisoned().dead = true;
                (None, None)
            }
        };
        Self { tx: Mutex::new(tx), handle: Mutex::new(handle), shared }
    }

    /// Sends a job to the worker; returns false if the thread isn't running.
    pub fn send(&self, job: SyncJob) -> bool {
        let sync_now_id = match &job {
            SyncJob::SyncNow { request_id, .. } => Some(*request_id),
            _ => None,
        };
        let submitted = job.submitted().map(|(id, ts)| (id.to_owned(), ts));
        // The channel is unbounded. Keep the lock across enqueue so the worker
        // cannot publish the outcome before we record the submission.
        let mut shared = self.shared.lock_unpoisoned();
        if shared.dead
            || !self.tx.lock_unpoisoned().as_ref().is_some_and(|tx| tx.send(Message::Job(Box::new(job))).is_ok())
        {
            return false;
        }
        if let Some((id, timestamp)) = submitted {
            let entry = shared.submitted.entry(id).or_default();
            *entry = (*entry).max(timestamp);
            prune_by_timestamp(&mut shared.submitted, MAX_TRACKED_BOOKS, |&ts| ts);
        }
        if let Some(id) = sync_now_id {
            shared.pending_sync_now.push(id);
        }
        true
    }

    /// Drains pending events emitted by the worker.
    pub fn take_events(&self) -> Vec<SyncEvent> {
        std::mem::take(&mut self.shared.lock_unpoisoned().events)
    }

    /// Current sync status snapshot.
    pub fn status(&self) -> SyncStatus {
        self.shared.lock_unpoisoned().status.clone()
    }

    /// Latest submitted or published push, settled offer or queued position in UTC milliseconds.
    pub fn high_water(&self, book_id: &str) -> u64 {
        self.shared.lock_unpoisoned().floor(book_id)
    }

    /// Timestamps a local move even if the phone clock lags the server.
    pub fn moved_at(&self, book_id: &str, previous: u64, unix: u64) -> u64 {
        let mut shared = self.shared.lock_unpoisoned();
        let floor = previous.max(shared.floor(book_id));
        let timestamp = unix.saturating_mul(1000).max(floor.saturating_add(1));
        if !shared.ready && shared.early_moves.len() < MAX_TRACKED_BOOKS {
            shared.early_moves.insert((book_id.to_owned(), timestamp), timestamp);
        }
        timestamp
    }

    /// Remembered remote offers, for offline opens or badges.
    pub fn offers(&self) -> Vec<SyncOffer> {
        self.shared.lock_unpoisoned().offers.values().cloned().collect()
    }

    /// Waits until all jobs queued so far have finished.
    #[cfg(test)]
    pub fn drain(&self) {
        let (done_tx, done_rx) = mpsc::channel();
        if self.tx.lock_unpoisoned().as_ref().is_some_and(|tx| tx.send(Message::Ping(done_tx)).is_ok()) {
            let _ = done_rx.recv();
        }
    }

    /// Stops the worker cleanly and waits for it to exit.
    pub fn quit(&self) {
        if let Some(tx) = self.tx.lock_unpoisoned().take() {
            let _ = tx.send(Message::Quit);
        }
        if let Some(handle) = self.handle.lock_unpoisoned().take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SyncService {
    fn drop(&mut self) {
        self.quit();
    }
}

struct Worker {
    path: PathBuf,
    hooks: Hooks,
    shared: Arc<Mutex<Shared>>,
    rx: mpsc::Receiver<Message>,
    state: SyncState,
    /// Last seen login; changing it lifts a 401 pause.
    last_login: Option<Login>,
    /// True after a 401; pauses all automatic network traffic until login changes.
    auth_paused: bool,
    /// Current backoff step index into `hooks.backoff`.
    backoff_step: usize,
    /// Retry deadline and whether the failure was a network error.
    backoff_until: Option<(Instant, bool)>,
    last_error: Option<PositionSyncError>,
}

impl Worker {
    fn new(path: PathBuf, hooks: Hooks, shared: Arc<Mutex<Shared>>, rx: mpsc::Receiver<Message>) -> Self {
        let state = SyncState::load(&path);
        let worker = Self {
            path,
            hooks,
            shared,
            rx,
            state,
            last_login: None,
            auth_paused: false,
            backoff_step: 0,
            backoff_until: None,
            last_error: None,
        };
        worker.publish();
        worker
    }

    fn run(&mut self) {
        loop {
            let msg = match self.wait_duration() {
                Some(wait) => match self.rx.recv_timeout(wait) {
                    Ok(msg) => msg,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        self.handle_retry_timer();
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                },
                None => match self.rx.recv() {
                    Ok(msg) => msg,
                    Err(_) => break,
                },
            };
            match msg {
                Message::Job(job) => {
                    let submitted = job.submitted().map(|(id, timestamp)| (id.to_owned(), timestamp));
                    self.handle(*job);
                    if let Some((id, timestamp)) = submitted {
                        let mut shared = self.shared.lock_unpoisoned();
                        if shared.submitted.get(&id) == Some(&timestamp) {
                            shared.submitted.remove(&id);
                        }
                    }
                }
                #[cfg(test)]
                Message::Ping(reply) => {
                    let _ = reply.send(());
                }
                Message::Quit => {
                    self.save();
                    break;
                }
            }
        }
    }

    fn real_now(&self) -> Instant {
        (self.hooks.clock)() + (self.hooks.asleep)()
    }

    fn wait_duration(&self) -> Option<Duration> {
        if self.auth_paused || self.state.pending.is_empty() {
            return None;
        }
        let (until, _) = self.backoff_until?;
        Some(until.saturating_duration_since(self.real_now()))
    }

    fn in_backoff(&self) -> bool {
        let Some((until, _)) = self.backoff_until else {
            return false;
        };
        self.real_now() < until
    }

    fn save(&self) {
        self.state.save(&self.path, (self.hooks.is_frozen)());
    }

    fn publish(&self) {
        let status = SyncStatus {
            auth_paused: self.auth_paused,
            pending_count: self.state.pending.len(),
            last_error: self.last_error.clone(),
        };
        // The three source maps are bounded. Build outside the bridge lock and
        // swap even when an online push left the visible status unchanged.
        let mut high_water = self.state.pushed.clone();
        for (id, timestamp) in self
            .state
            .seen
            .iter()
            .map(|(id, &ts)| (id, ts))
            .chain(self.state.pending.iter().map(|(id, p)| (id, p.position.timestamp)))
        {
            let entry = high_water.entry(id.clone()).or_default();
            *entry = (*entry).max(timestamp);
        }
        let changed = {
            let mut shared = self.shared.lock_unpoisoned();
            // Replay provisional moves in order once against the saved floor.
            // An intervening pull must not erase the result before the push.
            let startup = !shared.ready;
            for ((id, _), timestamp) in &mut shared.early_moves {
                let floor = high_water.entry(id.clone()).or_default();
                if startup {
                    *timestamp = (*timestamp).max(floor.saturating_add(1));
                }
                *floor = (*floor).max(*timestamp);
            }
            shared.ready = true;
            std::mem::swap(&mut shared.high_water, &mut high_water);
            let changed = shared.offers != self.state.offers || shared.status != status;
            if changed {
                shared.offers = self.state.offers.clone();
                shared.status = status;
            }
            changed
        };
        if changed {
            self.hooks.waker.wake();
        }
    }

    fn emit(&self, event: SyncEvent) {
        let mut shared = self.shared.lock_unpoisoned();
        if let SyncEvent::SyncNowDone { request_id, .. } = &event {
            shared.pending_sync_now.retain(|&id| id != *request_id);
        } else if shared.events.len() >= MAX_EVENTS
            && let Some(pos) = shared.events.iter().position(|e| !matches!(e, SyncEvent::SyncNowDone { .. }))
        {
            shared.events.remove(pos);
        }
        shared.events.push(event);
        drop(shared);
        self.hooks.waker.wake();
    }

    /// Reads current credentials and reconciles login/server changes.
    fn sync_credentials(&mut self) -> Option<SyncCredentials> {
        let creds = (self.hooks.credentials)();
        match &creds {
            Some(c) => {
                if self.last_login.as_ref() != Some(&c.login) {
                    self.last_login = Some(c.login.clone());
                    if self.auth_paused {
                        self.auth_paused = false;
                        self.last_error = None;
                    }
                    self.backoff_step = 0;
                    self.backoff_until = None;
                }
                let scoped = !self.state.server_key.is_empty();
                if self.state.scope_to_server(&c.server_id, &c.server_key()) {
                    if scoped {
                        self.shared.lock_unpoisoned().early_moves.clear();
                    }
                    self.save();
                }
            }
            None => {
                self.last_login = None;
            }
        }
        creds
    }

    fn handle_retry_timer(&mut self) {
        self.backoff_until = None;
        let Some(creds) = self.sync_credentials() else { return };
        if !creds.enabled || self.auth_paused || self.state.pending.is_empty() {
            self.publish();
            return;
        }
        let _ = self.flush_pending(&creds, false, None);
        self.publish();
    }

    fn handle(&mut self, job: SyncJob) {
        match job {
            SyncJob::SignOut => {
                self.shared.lock_unpoisoned().early_moves.clear();
                self.state = SyncState::default();
                self.last_login = None;
                self.auth_paused = false;
                self.backoff_step = 0;
                self.backoff_until = None;
                self.last_error = None;
                self.save();
                self.publish();
            }
            SyncJob::Settled { book_id, timestamp_ms, taken } => {
                self.state.record_seen(book_id.clone(), timestamp_ms);
                if self.state.offers.get(&book_id).is_some_and(|o| o.position.timestamp <= timestamp_ms) {
                    self.state.offers.remove(&book_id);
                }
                let waited = if taken {
                    self.state.pending.remove(&book_id);
                    false
                } else {
                    self.state.pending.contains_key(&book_id)
                };
                self.save();
                if waited
                    && let Some(creds) = self.sync_credentials()
                    && creds.enabled
                    && !self.auth_paused
                    && !self.in_backoff()
                {
                    let _ = self.flush_pending(&creds, false, None);
                }
                self.publish();
            }
            SyncJob::CredentialsChanged => {
                if let Some(creds) = self.sync_credentials()
                    && creds.enabled
                    && !self.in_backoff()
                    && !self.auth_paused
                    && !self.state.pending.is_empty()
                {
                    let _ = self.flush_pending(&creds, false, None);
                }
                self.publish();
            }
            SyncJob::Reconnected => {
                if self.backoff_until.is_some_and(|(_, network)| network) {
                    self.backoff_until = None;
                    self.backoff_step = 0;
                }
                if let Some(creds) = self.sync_credentials()
                    && creds.enabled
                    && !self.auth_paused
                    && !self.in_backoff()
                    && !self.state.pending.is_empty()
                {
                    let _ = self.flush_pending(&creds, false, None);
                }
                self.publish();
            }
            SyncJob::Push { book_id, source, position } => {
                let creds = self.sync_credentials();
                if let Some(creds) = creds {
                    if !creds.enabled || source.server_id != creds.server_id || !is_uuid(&source.book_uuid) {
                        self.publish();
                        return;
                    }
                    self.queue_push(book_id, source, position);
                    if !self.auth_paused && !self.in_backoff() {
                        let _ = self.flush_pending(&creds, false, None);
                    }
                }
                self.publish();
            }
            SyncJob::Flush => {
                if let Some(creds) = self.sync_credentials()
                    && creds.enabled
                    && !self.auth_paused
                    && !self.in_backoff()
                    && !self.state.pending.is_empty()
                {
                    let _ = self.flush_pending(&creds, false, None);
                }
                self.publish();
            }
            SyncJob::Pull { book_id, source, local_timestamp_ms, generation } => {
                let Some(creds) = self.sync_credentials() else {
                    self.publish();
                    return;
                };
                if !creds.enabled || source.server_id != creds.server_id || !is_uuid(&source.book_uuid) {
                    self.publish();
                    return;
                }
                if self.auth_paused || self.in_backoff() {
                    self.serve_remembered_offer(&book_id, local_timestamp_ms, Some(generation));
                    self.publish();
                    return;
                }
                if self
                    .pull_book(&creds, &book_id, &source.book_uuid, local_timestamp_ms, Some(generation), false)
                    .is_err()
                {
                    self.serve_remembered_offer(&book_id, local_timestamp_ms, Some(generation));
                }
                self.publish();
            }
            SyncJob::SyncNow { request_id, open } => {
                let result = self.run_sync_now(open);
                self.publish();
                self.emit(SyncEvent::SyncNowDone { request_id, result });
            }
        }
    }

    fn queue_push(&mut self, book_id: String, source: StorytellerSource, mut position: StorytellerPosition) {
        {
            let shared = self.shared.lock_unpoisoned();
            if !shared.early_moves.is_empty()
                && let Some(&corrected) = shared.early_moves.get(&(book_id.clone(), position.timestamp))
            {
                position.timestamp = corrected;
            }
        }
        // Keep the newest local timestamp per book.
        if self.state.pending.get(&book_id).is_some_and(|existing| existing.position.timestamp > position.timestamp) {
            return;
        }
        self.state.record_pending(
            book_id.clone(),
            PendingPush { book_id, book_uuid: source.book_uuid, server_id: source.server_id, position },
        );
        self.save();
    }

    fn run_sync_now(&mut self, open: Option<OpenBookSync>) -> Result<(), PositionSyncError> {
        let Some(creds) = self.sync_credentials() else {
            return Err(PositionSyncError::SignedOut);
        };
        if !creds.enabled {
            return Err(PositionSyncError::Off);
        }
        let matching_open = open.filter(|o| o.source.server_id == creds.server_id && is_uuid(&o.source.book_uuid));
        if let Some(open) = &matching_open
            && let Some(local) = &open.local
        {
            self.queue_push(open.book_id.clone(), open.source.clone(), local.clone());
        }
        let open_gen = matching_open.as_ref().map(|o| (o.book_id.as_str(), o.generation));
        let (conflicted, flushed_any) = self.flush_pending(&creds, true, open_gen)?;
        let mut reached_server = flushed_any;
        if let Some(open) = matching_open
            && !conflicted.contains(&open.book_id)
        {
            let local_ts = open.local.as_ref().map(|p| p.timestamp);
            self.pull_book(&creds, &open.book_id, &open.source.book_uuid, local_ts, Some(open.generation), true)?;
            reached_server = true;
        }
        if !reached_server {
            self.check_connection(&creds, true)?;
        }
        Ok(())
    }

    fn flush_pending(
        &mut self,
        creds: &SyncCredentials,
        manual: bool,
        open_gen: Option<(&str, u64)>,
    ) -> Result<(HashSet<String>, bool), PositionSyncError> {
        let mut conflicted = HashSet::new();
        // A push whose offer still waits for an answer waits too.
        let ids: Vec<String> =
            self.state.pending.keys().filter(|id| manual || !self.offer_waits(id)).cloned().collect();
        if ids.is_empty() {
            return Ok((conflicted, false));
        }
        let _hold = match network::reach(&*self.hooks.network, "Storyteller sync", CONNECT_WAIT, &|| false) {
            Ok(hold) => hold,
            Err(unreached) => {
                let err = PositionSyncError::Network(format!("{unreached:?}"));
                self.record_error(&err, manual);
                return Err(err);
            }
        };
        let client = Client::new(&creds.login);
        let mut succeeded = false;
        let mut unreadable = None;
        for book_id in ids {
            let Some(item) = self.state.pending.get(&book_id).cloned() else {
                continue;
            };
            if item.server_id != creds.server_id {
                self.state.pending.remove(&book_id);
                self.save();
                continue;
            }
            let remote = match client.get_position(&item.book_uuid) {
                Ok(remote) => {
                    remote.filter(|remote| self.asks_about(&book_id, remote.timestamp, Some(item.position.timestamp)))
                }
                Err(e) => {
                    if self.push_failed(&book_id, &e, manual) {
                        return Err(e);
                    }
                    unreadable = Some(e).filter(unreadable_reply).or(unreadable);
                    continue;
                }
            };
            if let Some(remote) = remote {
                succeeded = true;
                self.record_success();
                conflicted.insert(book_id.clone());
                let generation = open_gen.and_then(|(id, g)| (id == book_id).then_some(g));
                self.apply_remote(&book_id, &item.book_uuid, remote, Some(item.position.timestamp), generation);
                continue;
            }
            let result = match client.post_position(&item.book_uuid, &item.position) {
                Ok(PushOutcome::Saved) => {
                    self.state.record_pushed(book_id.clone(), item.position.timestamp);
                    self.state.offers.remove(&book_id);
                    Ok(None)
                }
                Ok(PushOutcome::Conflict) => {
                    conflicted.insert(book_id.clone());
                    client.get_position(&item.book_uuid)
                }
                Err(e) => {
                    // It may have arrived with only the answer lost: the record
                    // it left must not look like another device's.
                    if matches!(e, PositionSyncError::Network(_)) {
                        self.state.record_seen(book_id.clone(), item.position.timestamp);
                        self.save();
                    }
                    Err(e)
                }
            };
            match result {
                Ok(remote) => {
                    succeeded = true;
                    self.record_success();
                    self.state.pending.remove(&book_id);
                    self.save();
                    if let Some(remote) = remote {
                        let generation = open_gen.and_then(|(id, g)| (id == book_id).then_some(g));
                        self.apply_remote(&book_id, &item.book_uuid, remote, Some(item.position.timestamp), generation);
                    }
                }
                Err(e) => {
                    if self.push_failed(&book_id, &e, manual) {
                        return Err(e);
                    }
                    unreadable = Some(e).filter(unreadable_reply).or(unreadable);
                }
            }
        }
        if !succeeded && let Some(e) = unreadable {
            // A manual flush can bypass an earlier retry deadline. Do not
            // let that timer retry an unreadable book in the background.
            self.backoff_until = None;
            self.record_error(&e, manual);
            return Err(e);
        }
        Ok((conflicted, succeeded))
    }

    /// Drops a push the server will never take. True when the failure stops
    /// the other books too.
    fn push_failed(&mut self, book_id: &str, error: &PositionSyncError, manual: bool) -> bool {
        match error {
            PositionSyncError::NotFound | PositionSyncError::BadBook | PositionSyncError::Status(400 | 413 | 422) => {
                self.state.pending.remove(book_id);
                self.save();
                false
            }
            e if unreadable_reply(e) => false,
            e => {
                self.record_error(e, manual);
                true
            }
        }
    }

    /// Whether a server record is later than any this device pushed or settled.
    fn unseen(&self, book_id: &str, timestamp_ms: u64) -> bool {
        let known = self.state.seen.get(book_id).max(self.state.pushed.get(book_id));
        timestamp_ms > known.copied().unwrap_or(0)
    }

    fn offer_waits(&self, book_id: &str) -> bool {
        self.state.offers.get(book_id).is_some_and(|offer| self.unseen(book_id, offer.position.timestamp))
    }

    /// Whether to ask about a server record: one this device hasn't seen, and
    /// later than the place here, in the way of a push, whose own timestamp
    /// says nothing about what it would go over, or following an offer still
    /// unanswered: opening the book again makes the place here later.
    fn asks_about(&self, book_id: &str, remote_ms: u64, local_ms: Option<u64>) -> bool {
        self.unseen(book_id, remote_ms)
            && (self.offer_waits(book_id)
                || self.state.pending.get(book_id).is_some_and(|p| p.position.timestamp != remote_ms)
                || resolve_conflict(local_ms.unwrap_or(0), remote_ms) == Resolution::TakeRemote)
    }

    fn check_connection(&mut self, creds: &SyncCredentials, manual: bool) -> Result<(), PositionSyncError> {
        let _hold = match network::reach(&*self.hooks.network, "Storyteller sync", CONNECT_WAIT, &|| false) {
            Ok(hold) => hold,
            Err(unreached) => {
                let err = PositionSyncError::Network(format!("{unreached:?}"));
                self.record_error(&err, manual);
                return Err(err);
            }
        };
        let client = Client::new(&creds.login);
        match client.check_connection() {
            Ok(()) => {
                self.record_success();
                Ok(())
            }
            Err(e) => {
                self.record_error(&e, manual);
                Err(e)
            }
        }
    }

    fn pull_book(
        &mut self,
        creds: &SyncCredentials,
        book_id: &str,
        book_uuid: &str,
        local_timestamp_ms: Option<u64>,
        generation: Option<u64>,
        manual: bool,
    ) -> Result<(), PositionSyncError> {
        let _hold = match network::reach(&*self.hooks.network, "Storyteller sync", CONNECT_WAIT, &|| false) {
            Ok(hold) => hold,
            Err(unreached) => {
                let err = PositionSyncError::Network(format!("{unreached:?}"));
                self.record_error(&err, manual);
                return Err(err);
            }
        };
        let client = Client::new(&creds.login);
        match client.get_position(book_uuid) {
            Ok(Some(remote)) => {
                self.record_success();
                self.apply_remote(book_id, book_uuid, remote, local_timestamp_ms, generation);
                Ok(())
            }
            Ok(None) => {
                self.record_success();
                if self.state.offers.remove(book_id).is_some() {
                    self.save();
                }
                Ok(())
            }
            Err(e) => {
                self.record_error(&e, manual);
                Err(e)
            }
        }
    }

    fn apply_remote(
        &mut self,
        book_id: &str,
        book_uuid: &str,
        remote: StorytellerPosition,
        local_timestamp_ms: Option<u64>,
        generation: Option<u64>,
    ) {
        if !self.asks_about(book_id, remote.timestamp, local_timestamp_ms) {
            // The place here is as late: from now on this record is known.
            if self.unseen(book_id, remote.timestamp) || self.state.offers.contains_key(book_id) {
                self.state.record_seen(book_id.to_owned(), remote.timestamp);
                self.state.offers.remove(book_id);
                self.save();
            }
            return;
        }
        // Drop any older pending push for this book.
        if self.state.pending.get(book_id).is_some_and(|p| p.position.timestamp < remote.timestamp) {
            self.state.pending.remove(book_id);
        }
        self.state.record_offer(SyncOffer {
            book_id: book_id.to_owned(),
            book_uuid: book_uuid.to_owned(),
            position: remote.clone(),
        });
        self.save();
        self.emit(SyncEvent::Offer {
            book_id: book_id.to_owned(),
            book_uuid: book_uuid.to_owned(),
            generation,
            position: Box::new(remote),
        });
    }

    fn serve_remembered_offer(&self, book_id: &str, local_timestamp_ms: Option<u64>, generation: Option<u64>) {
        let Some(offer) = self.state.offers.get(book_id) else {
            return;
        };
        if self.asks_about(book_id, offer.position.timestamp, local_timestamp_ms) {
            self.emit(SyncEvent::Offer {
                book_id: offer.book_id.clone(),
                book_uuid: offer.book_uuid.clone(),
                generation,
                position: Box::new(offer.position.clone()),
            });
        }
    }

    fn record_success(&mut self) {
        self.backoff_step = 0;
        self.backoff_until = None;
        self.last_error = None;
        if self.auth_paused {
            self.auth_paused = false;
        }
    }

    fn record_error(&mut self, err: &PositionSyncError, _manual: bool) {
        self.last_error = Some(err.clone());
        match err {
            PositionSyncError::Unauthorized => {
                let newly_paused = !self.auth_paused;
                self.auth_paused = true;
                self.backoff_until = None;
                self.backoff_step = 0;
                if newly_paused {
                    self.emit(SyncEvent::AuthPaused);
                }
            }
            PositionSyncError::TooManyRequests { retry_after } => {
                let step = self.next_backoff_delay();
                let delay = retry_after.map(Duration::from_secs).unwrap_or(step).clamp(step, MAX_RETRY_AFTER.max(step));
                self.backoff_until = Some((self.real_now() + delay, false));
            }
            e if e.is_retryable() => {
                let delay = self.next_backoff_delay();
                let network = matches!(e, PositionSyncError::Network(_));
                self.backoff_until = Some((self.real_now() + delay, network));
            }
            _ => {}
        }
    }

    fn next_backoff_delay(&mut self) -> Duration {
        let delay = self
            .hooks
            .backoff
            .get(self.backoff_step)
            .or_else(|| self.hooks.backoff.last())
            .copied()
            .unwrap_or(Duration::from_secs(60));
        if self.backoff_step + 1 < self.hooks.backoff.len() {
            self.backoff_step += 1;
        }
        delay
    }
}

#[cfg(test)]
pub(crate) mod tests;
