//! Blocking requests to one Storyteller server.
//!
//! Everything is sent as `Authorization: Bearer <token>`, whether the token
//! was made on the server's page or came from a password or browser login: the
//! server takes Basic only while its OPDS feed is on. The password itself goes
//! out once, to `/api/v2/token`, and isn't kept.
//!
//! A browser login is the server's device flow ([`BrowserSignIn`]): the page is
//! opened at the address the user typed, never at one the server names.
//!
//! Redirects are followed by hand and only within the server's own origin
//! (covers use one). One that leads elsewhere is [`Error::Elsewhere`] and is
//! never asked, so neither the token nor the password can follow it. An
//! `https://` address never falls back to `http://`.
//!
//! Answers are bounded and read leniently: an entry this code can't use is
//! left out, not the whole catalogue. No error, `Debug` or log line carries an
//! address, a token or a server's text.

use std::fmt;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::de::{Deserializer as _, IgnoredAny, SeqAccess, Visitor};
use serde_json::Value;

use super::{Edition, is_uuid};
use crate::net::{Answer, Client as Http, FetchError, SaveError};
use crate::opds::client::{ClientError, Origin, is_plain_http};
use crate::opds::url::resolve;

pub const MAX_CATALOG_BYTES: u64 = 16 << 20;
pub const MAX_COVER_BYTES: u64 = 12 << 20;
/// Of a login's or the server details' answer.
const MAX_REPLY_BYTES: u64 = 64 << 10;
const MAX_REDIRECTS: usize = 5;
const MAX_TOKEN_BYTES: usize = 4096;
const CONNECT: Duration = Duration::from_secs(8);
/// A large catalogue takes the server a while to put together.
const TOTAL: Duration = Duration::from_secs(60);
/// Of a file, before its first byte too: only then has the server put an
/// audiobook's ZIP together and hashed the whole file, minutes for a long one.
const IDLE: Duration = Duration::from_secs(10 * 60);

const MAX_TITLE: usize = 512;
const MAX_NAME: usize = 256;
const MAX_NAMES: usize = 32;
const MAX_DESCRIPTION: usize = 8192;

/// Why a request failed.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// `Login`: the token or password was refused. `Forbidden`: the token may
    /// not do this, such as list books with one made for reading only.
    Request(ClientError),
    /// The server sent the request on to another address.
    Elsewhere,
    /// The answer isn't what Storyteller sends.
    Malformed,
}

impl From<FetchError> for Error {
    fn from(e: FetchError) -> Self {
        // `post_form_headers` tells a status, a redirect's too, as an error.
        match e {
            FetchError::Status(status) => refused(status),
            e => Self::Request(ClientError::Fetch(e)),
        }
    }
}

impl Error {
    /// For the log: no address, token or server's text.
    pub fn kind(&self) -> String {
        match self {
            Self::Request(e) => e.kind(),
            Self::Elsewhere => "redirected elsewhere".into(),
            Self::Malformed => "not Storyteller's answer".into(),
        }
    }
}

/// The error for a status other than success.
fn refused(status: u16) -> Error {
    match status {
        300..=399 => Error::Elsewhere,
        401 => Error::Request(ClientError::Login),
        403 => Error::Request(ClientError::Forbidden),
        404 => Error::Request(ClientError::NotFound),
        status => Error::Request(ClientError::Status(status)),
    }
}

/// Why a typed address was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressError {
    /// Nothing was typed.
    Empty,
    /// Spaces or control characters.
    Spaces,
    /// No `https://` or `http://`.
    Scheme,
    /// `https://user:password@host`: addresses are saved in the settings.
    Login,
    /// No host, or a query or fragment behind it.
    Invalid,
}

/// A typed server address as it is saved: without the slashes or API path at
/// its end.
pub fn parse_address(typed: &str) -> Result<String, AddressError> {
    use crate::sync::config::{AddressError as Typed, parse_address};
    let address = parse_address(typed).map_err(|e| match e {
        Typed::Spaces => AddressError::Spaces,
        Typed::Scheme => AddressError::Scheme,
    })?;
    let (scheme, rest) = address.split_once("://").ok_or(AddressError::Empty)?;
    if rest.split(['/', '\\', '?', '#']).next().is_some_and(|host| host.contains('@')) {
        return Err(AddressError::Login);
    }
    if rest.contains(['\\', '?', '#']) {
        return Err(AddressError::Invalid);
    }
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix("/api/v2").unwrap_or(rest).trim_end_matches('/');
    let address = format!("{}://{rest}", scheme.to_ascii_lowercase());
    Origin::parse(&address).map(|_| address).ok_or(AddressError::Invalid)
}

/// A token made on the server's page or given by it, trimmed. None for what
/// can't be one, such as a pasted line break inside it.
pub fn parse_token(typed: &str) -> Option<String> {
    let token = typed.trim();
    let fits = !token.is_empty() && token.len() <= MAX_TOKEN_BYTES && token.bytes().all(|b| b.is_ascii_graphic());
    fits.then(|| token.to_owned())
}

/// A server and the token for it. No `Debug`, so it can't reach a log.
#[derive(Clone, PartialEq)]
pub struct Login {
    /// As [`parse_address`] gave it.
    pub address: String,
    pub token: String,
}

/// Signs in to the server at `address` with a username (or email) and
/// password. The token it returns lasts until the server ends the session.
pub fn sign_in(address: &str, username: &str, password: &str) -> Result<Login, Error> {
    let http = Http::new(CONNECT, Duration::from_secs(20), !is_plain_http(address));
    // With a header of its own, a redirect of the form is an error.
    let answer = http.post_form_headers(
        &format!("{address}/api/v2/token"),
        &[("Accept", "application/json")],
        &[("usernameOrEmail", username), ("password", password)],
        MAX_REPLY_BYTES,
    )?;
    let answer: Value = serde_json::from_slice(&answer).map_err(|_| Error::Malformed)?;
    let token = answer["access_token"].as_str().and_then(parse_token).ok_or(Error::Malformed)?;
    Ok(Login { address: address.to_owned(), token })
}

/// A sign-in that the user approves on the server's page in a browser. No
/// `Debug`: whoever has the device code gets the login.
#[derive(Clone)]
pub struct BrowserSignIn {
    address: String,
    device_code: String,
    /// What the page shows, so the user can tell the request is theirs.
    pub user_code: String,
    /// How long to wait between two checks: the server refuses faster ones.
    pub interval: Duration,
    expires: Instant,
}

/// What the server says of a [`BrowserSignIn`].
pub enum BrowserAnswer {
    Waiting,
    /// Given once: the server forgets the sign-in then.
    Approved(Login),
    Denied,
    Expired,
}

impl BrowserSignIn {
    /// Asks the server at `address` for one. `NotFound` from a server too old
    /// to have it.
    pub fn start(address: &str) -> Result<Self, Error> {
        let answer = post_device(address, "start", b"{}")?;
        if !(200..300).contains(&answer.status) {
            return Err(refused(answer.status));
        }
        let answer: Value = serde_json::from_slice(&answer.body).map_err(|_| Error::Malformed)?;
        let device_code = answer["device_code"].as_str().and_then(parse_token).ok_or(Error::Malformed)?;
        // It goes into the page's address as it is.
        let plain = |code: &&str| {
            (1..=32).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        };
        let user_code = answer["user_code"].as_str().filter(plain).ok_or(Error::Malformed)?.to_owned();
        let seconds = |name: &str, default: u64| answer[name].as_u64().unwrap_or(default);
        Ok(Self {
            address: address.to_owned(),
            device_code,
            user_code,
            interval: Duration::from_secs(seconds("interval", 5).clamp(1, 60)),
            expires: Instant::now() + Duration::from_secs(seconds("expires_in", 900).clamp(60, 3600)),
        })
    }

    /// The page to approve it on, which asks for a login first when needed.
    pub fn link(&self) -> String {
        format!("{}/device?user_code={}", self.address, self.user_code)
    }

    /// Whether its time is over. The server says so itself when it answers.
    pub fn is_over(&self) -> bool {
        Instant::now() >= self.expires
    }

    pub fn is_same(&self, other: &Self) -> bool {
        self.device_code == other.device_code
    }

    pub fn check(&self) -> Result<BrowserAnswer, Error> {
        let body = serde_json::json!({ "device_code": self.device_code }).to_string();
        let answer = post_device(&self.address, "token", body.as_bytes())?;
        let told: Value = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
        match (answer.status, told["error"].as_str()) {
            (200..=299, _) => {
                let token = told["access_token"].as_str().and_then(parse_token).ok_or(Error::Malformed)?;
                Ok(BrowserAnswer::Approved(Login { address: self.address.clone(), token }))
            }
            (400, Some("authorization_pending" | "slow_down")) => Ok(BrowserAnswer::Waiting),
            (400, Some("access_denied")) => Ok(BrowserAnswer::Denied),
            (400, Some("expired_token" | "invalid_grant")) => Ok(BrowserAnswer::Expired),
            (status, _) => Err(refused(status)),
        }
    }
}

fn post_device(address: &str, step: &str, body: &[u8]) -> Result<Answer, Error> {
    let http = Http::new(CONNECT, Duration::from_secs(20), !is_plain_http(address));
    let url = format!("{address}/api/v2/device/{step}");
    Ok(http.post_json(&url, &[("Accept", "application/json")], body, MAX_REPLY_BYTES)?)
}

/// One book of the catalogue. An edition the server has no file for is None.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogBook {
    pub uuid: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub authors: Vec<String>,
    pub narrators: Vec<String>,
    pub series: Vec<CatalogSeries>,
    pub ebook: Option<CatalogEdition>,
    pub audiobook: Option<CatalogEdition>,
    pub readaloud: Option<CatalogEdition>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CatalogSeries {
    pub name: String,
    pub position: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEdition {
    /// In bytes, as the server measured it: it may be off.
    pub size: Option<u64>,
    /// Of an audiobook or readaloud.
    pub duration_ms: Option<u64>,
    /// The SHA-256 of its cover, which changes with the picture. None without
    /// a cover, or from a server too old to say.
    pub cover: Option<String>,
}

/// Makes one request: its address and headers go in, the answer comes out.
type Send<'a> = dyn FnMut(&str, &[(&str, &str)]) -> Result<Answer, Error> + 'a;

/// One server, asked under one login.
pub struct Client {
    address: String,
    origin: Origin,
    authorization: String,
    http: Http,
}

impl Client {
    /// For everything but files.
    pub fn new(login: &Login) -> Self {
        Self::with(login, Http::new(CONNECT, TOTAL, !is_plain_http(&login.address)))
    }

    /// For files: no limit on the whole time, only on a silence.
    pub fn for_downloads(login: &Login) -> Self {
        Self::with(login, Http::for_downloads(CONNECT, IDLE, !is_plain_http(&login.address)))
    }

    fn with(login: &Login, http: Http) -> Self {
        Self {
            address: login.address.clone(),
            // An address without an origin matches no redirect, and fails to connect.
            origin: Origin::parse(&login.address).unwrap_or_default(),
            authorization: format!("Bearer {}", login.token),
            http,
        }
    }

    /// Whether the login works and may list the books, and the server's id: a
    /// token for reading alone passes the server's own check, but gets no list.
    pub fn check(&self) -> Result<String, Error> {
        let books = self.get("/api/v2/books?limit=1", MAX_CATALOG_BYTES)?.body;
        // The one book may be one that `books` leaves out: any list will do.
        serde_json::from_slice::<Vec<IgnoredAny>>(&books).map_err(|_| Error::Malformed)?;
        self.server_id()
    }

    /// The server's own id, or its origin when it has none. A server that
    /// fails for now may have one, and its books are marked with it.
    fn server_id(&self) -> Result<String, Error> {
        let answer = match self.get("/api/v2/server/public", MAX_REPLY_BYTES) {
            Ok(answer) => serde_json::from_slice(&answer.body).unwrap_or(Value::Null),
            Err(e @ Error::Request(ClientError::Fetch(_) | ClientError::Status(_))) => return Err(e),
            Err(_) => Value::Null,
        };
        let id = answer["id"].as_str().filter(|id| parse_token(id).is_some_and(|p| p == **id) && id.len() <= MAX_NAME);
        Ok(id.map_or_else(|| self.origin.to_string(), str::to_owned))
    }

    /// Every book the account may see.
    pub fn books(&self) -> Result<Vec<CatalogBook>, Error> {
        parse_catalog(&self.get("/api/v2/books", MAX_CATALOG_BYTES)?.body)
    }

    /// The cover of book `uuid`, or of its audiobook, at most about `size`
    /// pixels on its longer side when the server can scale it.
    pub fn cover(&self, uuid: &str, audiobook: bool, size: u32) -> Result<Vec<u8>, Error> {
        if !is_uuid(uuid) {
            return Err(Error::Malformed);
        }
        let audio = if audiobook { "&audio=true" } else { "" };
        let path = format!("/api/v2/books/{uuid}/cover?w={size}&h={size}{audio}");
        let cover = self.get(&path, MAX_COVER_BYTES)?.body;
        image::guess_format(&cover).map(|_| cover).map_err(|_| Error::Malformed)
    }

    /// Saves the file of book `uuid`'s `edition` to `path`; `chunk` and
    /// `progress` as in [`Http::save_chunked`]. An audiobook of several files
    /// comes as a ZIP.
    pub fn save(
        &self,
        uuid: &str,
        edition: Edition,
        path: &Path,
        cap: u64,
        chunk: &mut dyn FnMut(&[u8], u64) -> bool,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<Answer, Error> {
        if !is_uuid(uuid) {
            return Err(Error::Malformed);
        }
        let from = format!("/api/v2/books/{uuid}/files?format={}", edition.as_str());
        self.run(&from, &mut |url, headers| {
            self.http.save_chunked(url, headers, path, cap, chunk, progress).map_err(|e| match e {
                SaveError::Fetch(e) => e.into(),
                e => Error::Request(ClientError::Save(e)),
            })
        })
    }

    fn get(&self, path: &str, limit: u64) -> Result<Answer, Error> {
        let answer = self.run(path, &mut |url, headers| Ok(self.http.get_no_redirect(url, headers, limit)?))?;
        if answer.body.len() as u64 > limit { Err(FetchError::TooLarge(limit).into()) } else { Ok(answer) }
    }

    /// GETs `path`, following redirects only within the server's origin, and
    /// returns the raw [`Answer`] (status, headers, bounded body) so callers
    /// can handle 404/429/`Retry-After` directly.
    pub(super) fn get_answer(&self, path: &str, limit: u64) -> Result<Answer, Error> {
        let mut url = format!("{}{path}", self.address);
        for _ in 0..=MAX_REDIRECTS {
            let answer = self.http.get_no_redirect(&url, &[("Authorization", &self.authorization)], limit)?;
            match answer.status {
                301 | 302 | 303 | 307 | 308 => {
                    let next = answer.location.as_deref().and_then(|to| resolve(&url, to)).ok_or(Error::Malformed)?;
                    if Origin::parse(&next).as_ref() != Some(&self.origin) {
                        return Err(Error::Elsewhere);
                    }
                    url = next;
                }
                _ => {
                    if answer.body.len() as u64 > limit {
                        return Err(FetchError::TooLarge(limit).into());
                    }
                    return Ok(answer);
                }
            }
        }
        Err(FetchError::Other("too many redirects".into()).into())
    }

    /// POSTs JSON `body` to `path` with no redirects (`max_redirects(0)`).
    pub(super) fn post_json(&self, path: &str, body: &[u8], limit: u64) -> Result<Answer, Error> {
        let url = format!("{}{path}", self.address);
        let answer = self.http.post_json(&url, &[("Authorization", &self.authorization)], body, limit)?;
        if (300..=399).contains(&answer.status) {
            return Err(Error::Elsewhere);
        }
        Ok(answer)
    }

    /// Asks for `path` on the server, following redirects within its origin.
    fn run(&self, path: &str, send: &mut Send<'_>) -> Result<Answer, Error> {
        let mut url = format!("{}{path}", self.address);
        for _ in 0..=MAX_REDIRECTS {
            let answer = send(&url, &[("Authorization", &self.authorization)])?;
            match answer.status {
                200 => return Ok(answer),
                301 | 302 | 303 | 307 | 308 => {
                    let next = answer.location.as_deref().and_then(|to| resolve(&url, to)).ok_or(Error::Malformed)?;
                    if Origin::parse(&next).as_ref() != Some(&self.origin) {
                        return Err(Error::Elsewhere);
                    }
                    url = next;
                }
                status => return Err(refused(status)),
            }
        }
        Err(FetchError::Other("too many redirects".into()).into())
    }
}

/// Reads the catalogue's array one entry at a time, so what it takes stays
/// near the size of the answer.
fn parse_catalog(body: &[u8]) -> Result<Vec<CatalogBook>, Error> {
    struct Books;
    impl<'de> Visitor<'de> for Books {
        type Value = (Vec<CatalogBook>, usize);
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a list of books")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
            let (mut books, mut left_out) = (Vec::new(), 0);
            while let Some(entry) = entries.next_element::<Value>()? {
                match catalog_book(&entry) {
                    Some(book) => books.push(book),
                    None => left_out += 1,
                }
            }
            Ok((books, left_out))
        }
    }
    let mut json = serde_json::Deserializer::from_slice(body);
    let (books, left_out) = json.deserialize_seq(Books).map_err(|_| Error::Malformed)?;
    json.end().map_err(|_| Error::Malformed)?;
    if left_out > 0 {
        log::warn!("Storyteller: left out {left_out} unreadable books of {}", books.len() + left_out);
        if books.is_empty() {
            return Err(Error::Malformed);
        }
    }
    Ok(books)
}

fn catalog_book(entry: &Value) -> Option<CatalogBook> {
    let uuid = entry["uuid"].as_str().filter(|uuid| is_uuid(uuid))?.to_owned();
    let edition = |edition: Edition| catalog_edition(&entry[edition.as_str()], edition);
    Some(CatalogBook {
        uuid,
        title: text(&entry["title"], MAX_TITLE)?,
        subtitle: text(&entry["subtitle"], MAX_TITLE),
        description: text(&entry["description"], MAX_DESCRIPTION),
        language: text(&entry["language"], 32),
        authors: names(&entry["authors"]),
        narrators: names(&entry["narrators"]),
        series: list(&entry["series"])
            .filter_map(|s| Some(CatalogSeries { name: text(&s["name"], MAX_NAME)?, position: s["position"].as_f64() }))
            .collect(),
        ebook: edition(Edition::Ebook),
        audiobook: edition(Edition::Audiobook),
        readaloud: edition(Edition::Readaloud),
    })
}

/// None for an edition without a file: gone from the server's folder, or a
/// readaloud that isn't made yet.
fn catalog_edition(value: &Value, edition: Edition) -> Option<CatalogEdition> {
    // Older servers send SQLite's 0 and 1.
    let missing = value["missing"].as_bool().unwrap_or(value["missing"].as_i64() == Some(1));
    let unmade = edition == Edition::Readaloud && value["filepath"].as_str().is_none_or(str::is_empty);
    if !value.is_object() || missing || unmade {
        return None;
    }
    let duration = value["duration"].as_f64().filter(|seconds| *seconds > 0.0);
    let cover = value["cover"]["sha256"].as_str();
    Some(CatalogEdition {
        size: value["fileSize"].as_u64().filter(|size| *size > 0),
        duration_ms: duration.map(|seconds| (seconds * 1000.0) as u64),
        cover: cover.filter(|sha| sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_owned),
    })
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten().take(MAX_NAMES)
}

fn names(value: &Value) -> Vec<String> {
    list(value).filter_map(|person| text(&person["name"], MAX_NAME)).collect()
}

/// A text of at most `max` characters, None when it is empty.
fn text(value: &Value, max: usize) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.chars().take(max).collect())
}
