//! Progress sync's configuration: the server, its login and what is sent
//! when. Each app saves it in its settings (the Kindle as `progress_sync`), so
//! the serialized names and defaults stay as they are.
use crate::library::format::BookFormat;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

/// CrossPoint Sync's hosted server, kosync at its root.
pub const CROSSPOINT_SERVER: &str = "https://sync.crosspointreader.com";

/// How one direction of progress sync runs: checking the server, or
/// sending our position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// On its own, at the moments the settings name.
    #[default]
    Automatic,
    /// Only with *Sync now*.
    Manual,
}

/// When opening, waking and closing may turn Wi-Fi on to sync (with
/// Automatic Wi-Fi only). `BatteryN`: while charging, at N% or more, or
/// when the level is unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WifiRule {
    #[serde(rename = "never")]
    Never,
    #[serde(rename = "battery_10")]
    Battery10,
    #[default]
    #[serde(rename = "battery_20")]
    Battery20,
    #[serde(rename = "battery_30")]
    Battery30,
    #[serde(rename = "always")]
    Always,
}

/// The reading send intervals, in minutes; 0 sends only at close and sleep.
pub const SEND_EVERY: [u32; 4] = [0, 1, 5, 15];

/// Which kind of server the address points at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// kosync under `/api/v1/koreader` of the address.
    #[default]
    BookOrbit,
    /// KOReader's public server.
    Koreader,
    /// CrossPoint Sync's hosted server.
    #[serde(rename = "crosspoint")]
    CrossPoint,
    /// Readest's CrossPoint Server, kosync under a fixed address.
    Readest,
    /// Another kosync server, at the address as given.
    Other,
}
impl Preset {
    /// The server's address is built in: the typed one isn't used.
    pub fn fixed_address(self) -> bool {
        matches!(self, Self::Koreader | Self::CrossPoint | Self::Readest)
    }

    /// Every record carries the time it reached the server, by the server's
    /// own clock, so a later time is a later position. Only then may an app
    /// go to one without asking. As their sources have it (2026-12):
    /// - KOReader's server stamps each `PUT` itself.
    /// - BookOrbit does too. Its own KOReader plugin may send the time it
    ///   read, which is held to the time it arrived.
    /// - CrossPoint Sync doesn't always: a record from a service connected
    ///   there has that service's time, and it keeps a position further in
    ///   the book over a newer one.
    /// - Readest's apps stamp records with their device's clock, and again
    ///   when only a view setting changed.
    /// - Another server may do anything.
    pub fn stamps_arrivals(self) -> bool {
        matches!(self, Self::BookOrbit | Self::Koreader)
    }

    /// The server and its apps only move a book forward, so a record earlier
    /// in the book than the page being sent doesn't stop the send. It is
    /// often our own last position, saved again with a later time. As their
    /// sources have it (2026-12):
    /// - CrossPoint Sync drops a position behind the book's newest one.
    /// - Readest's apps take a synced position only when it is further on.
    pub fn forward_only(self) -> bool {
        matches!(self, Self::CrossPoint | Self::Readest)
    }
}

/// How books are named on the server, as KOReader's *Document matching
/// method*. Every device reading a book must use the same one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Matching {
    /// KOReader's partial MD5 of the file: only byte-identical copies match.
    #[default]
    Contents,
    /// The MD5 of the file's name: copies with the same name match, whatever
    /// their bytes (Calibre sends each device its own conversion).
    Filename,
}

/// The kosync key for a password: its MD5 in lowercase hex. The password
/// itself is never stored.
pub fn password_key(password: &str) -> String {
    use md5::{Digest, Md5};
    Md5::digest(password.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Why [`parse_address`] refused an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressError {
    /// Spaces or control characters.
    Spaces,
    /// No `https://` or `http://` (or nothing after it).
    Scheme,
}

/// A typed or pasted server address, trimmed; an empty one clears it. It
/// needs its scheme, and holds no spaces or control characters.
pub fn parse_address(typed: &str) -> Result<String, AddressError> {
    let address = typed.trim();
    if address.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AddressError::Spaces);
    }
    let scheme = ["https://", "http://"]
        .into_iter()
        .find(|s| address.get(..s.len()).is_some_and(|start| start.eq_ignore_ascii_case(s)));
    match scheme {
        _ if address.is_empty() => Ok(String::new()),
        Some(s) if address.len() > s.len() => Ok(address.to_owned()),
        _ => Err(AddressError::Scheme),
    }
}

/// Separate preferences keep switching servers from carrying permission to
/// share titles across presets. CrossPoint and Readest default on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BookDetails {
    pub crosspoint: bool,
    pub readest: bool,
    pub other: bool,
}

impl Default for BookDetails {
    fn default() -> Self {
        Self { crosspoint: true, readest: true, other: false }
    }
}

/// Whether highlights go to the server, per preset. Its own type because
/// they all start off, unlike [`BookDetails`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SendHighlights {
    pub crosspoint: bool,
    pub readest: bool,
    pub other: bool,
}

/// What a Readest login's account is called when the token reply names no
/// account.
pub const READEST_FALLBACK_USERNAME: &str = "Readest";

/// The Readest account and session key: `settings.json`
/// `progress_sync.readest`. The key is stored only as its MD5; the key id is
/// what sign-out removes.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadestLogin {
    /// The account label from the token reply: control characters stripped,
    /// at most 256 bytes, [`READEST_FALLBACK_USERNAME`] when empty.
    pub username: String,
    /// The MD5 of the key, in hex.
    pub key: String,
    /// The key's id (a UUID), for signing out.
    pub key_id: String,
}

/// Stands in for a secret in `Debug` output, which ends up in logs and test
/// failures: only whether one is set.
struct Hidden<'a>(&'a str);

impl fmt::Debug for Hidden<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_empty() { "none" } else { "hidden" })
    }
}

impl fmt::Debug for ReadestLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadestLogin")
            .field("username", &self.username)
            .field("key", &Hidden(&self.key))
            .field("key_id", &Hidden(&self.key_id))
            .finish()
    }
}

/// `settings.json` `progress_sync`. Passwords are never stored: kosync
/// takes their MD5 as the key, and so does Readest. Problem reports redact the
/// address, usernames, keys and Readest's key id (`report.sh`).
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Config {
    pub on: bool,
    /// Kept while sync is Off, for turning it On again.
    pub check: Direction,
    pub send: Direction,
    /// While checking is Automatic.
    pub check_on_open: bool,
    pub check_on_wake: bool,
    /// Minutes between sends while reading, one of [`SEND_EVERY`].
    pub send_every: u32,
    pub wifi: WifiRule,
    pub preset: Preset,
    pub address: String,
    pub username: String,
    /// The MD5 of the password, in hex.
    pub key: String,
    pub matching: Matching,
    /// Sends each book's [`Details`] with its position.
    pub send_details: BookDetails,
    /// Sends highlights to the server.
    pub send_highlights: SendHighlights,
    /// Readest's separate login, used only while the preset is Readest.
    pub readest: ReadestLogin,
}
impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("on", &self.on)
            .field("check", &self.check)
            .field("send", &self.send)
            .field("check_on_open", &self.check_on_open)
            .field("check_on_wake", &self.check_on_wake)
            .field("send_every", &self.send_every)
            .field("wifi", &self.wifi)
            .field("preset", &self.preset)
            .field("address", &self.address)
            .field("username", &self.username)
            .field("key", &Hidden(&self.key))
            .field("matching", &self.matching)
            .field("send_details", &self.send_details)
            .field("send_highlights", &self.send_highlights)
            .field("readest", &self.readest)
            .finish()
    }
}
impl Default for Config {
    fn default() -> Self {
        Self {
            on: false,
            check: Direction::Automatic,
            send: Direction::Automatic,
            check_on_open: true,
            check_on_wake: true,
            send_every: 5,
            wifi: WifiRule::default(),
            preset: Preset::default(),
            address: String::new(),
            username: String::new(),
            key: String::new(),
            matching: Matching::default(),
            send_details: BookDetails::default(),
            send_highlights: SendHighlights::default(),
            readest: ReadestLogin::default(),
        }
    }
}
impl Config {
    pub fn send_details(&self) -> bool {
        match self.preset {
            Preset::BookOrbit | Preset::Koreader => false,
            Preset::CrossPoint => self.send_details.crosspoint,
            Preset::Readest => self.send_details.readest,
            Preset::Other => self.send_details.other,
        }
    }

    pub fn set_send_details(&mut self, on: bool) {
        match self.preset {
            Preset::BookOrbit | Preset::Koreader => {}
            Preset::CrossPoint => self.send_details.crosspoint = on,
            Preset::Readest => self.send_details.readest = on,
            Preset::Other => self.send_details.other = on,
        }
    }

    pub fn send_highlights(&self) -> bool {
        match self.preset {
            Preset::BookOrbit | Preset::Koreader => false,
            Preset::CrossPoint => self.send_highlights.crosspoint,
            Preset::Readest => self.send_highlights.readest,
            Preset::Other => self.send_highlights.other,
        }
    }

    pub fn set_send_highlights(&mut self, on: bool) {
        match self.preset {
            Preset::BookOrbit | Preset::Koreader => {}
            Preset::CrossPoint => self.send_highlights.crosspoint = on,
            Preset::Readest => self.send_highlights.readest = on,
            Preset::Other => self.send_highlights.other = on,
        }
    }

    /// Whether the server takes the book at `path`: the syncable formats,
    /// except Readest takes EPUB only (its server takes XPointers).
    pub fn takes(&self, path: &Path) -> bool {
        match self.preset {
            Preset::Readest => BookFormat::from_path(path) == Some(BookFormat::Epub),
            _ => syncable(path),
        }
    }

    /// Sync is On and checks the server on its own.
    pub fn checks_automatically(&self) -> bool {
        self.on && self.check == Direction::Automatic
    }
    /// Sync is On and sends positions on its own.
    pub fn sends_automatically(&self) -> bool {
        self.on && self.send == Direction::Automatic
    }
    /// The server, account and book naming, without the directions and
    /// options. Readest uses its own username and key, and no address: the
    /// web app can edit the shared one, which mustn't lift Readest's 401 stop.
    pub fn login(&self) -> Login {
        let (address, username, key) = match self.preset {
            Preset::Readest => (String::new(), self.readest.username.clone(), self.readest.key.clone()),
            _ => (self.address.clone(), self.username.clone(), self.key.clone()),
        };
        Login { preset: self.preset, address, username, key, matching: self.matching }
    }
    /// The Readest login has a username, key hash and key id.
    pub fn readest_signed_in(&self) -> bool {
        !self.readest.username.is_empty() && !self.readest.key.is_empty() && !self.readest.key_id.is_empty()
    }
    /// The address (a built-in server has its own) and login are all set, so
    /// a request can be tried.
    pub fn has_login(&self) -> bool {
        match self.preset {
            Preset::Readest => self.readest_signed_in(),
            _ => {
                (self.preset.fixed_address() || !self.address.is_empty())
                    && !self.username.is_empty()
                    && !self.key.is_empty()
            }
        }
    }
}
/// The server, account and book naming of a [`Config`]: what a 401 stop,
/// the last result and the remembered refusals belong to. Changing a
/// direction or an option keeps them; changing the naming points every
/// book at another server record, so it doesn't.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    pub preset: Preset,
    pub address: String,
    pub username: String,
    pub key: String,
    pub matching: Matching,
}
impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Login")
            .field("preset", &self.preset)
            .field("address", &self.address)
            .field("username", &self.username)
            .field("key", &Hidden(&self.key))
            .field("matching", &self.matching)
            .finish()
    }
}
impl Login {
    /// A hash of the login, for `sync-state.json`, which keeps no address,
    /// username or key. Readest's is the account (preset, username and
    /// matching), not its key, so signing in again or a revoked key keeps our
    /// records ours; only the `"Readest"` fallback name uses the key too.
    pub fn fingerprint(&self) -> String {
        use md5::{Digest, Md5};
        let mut hash = Md5::new();
        let mut feed = |part: &str| {
            hash.update(part.as_bytes());
            hash.update([0]);
        };
        feed(&format!("{:?}", self.preset));
        if self.preset == Preset::Readest {
            feed(&self.username);
            if self.username == READEST_FALLBACK_USERNAME {
                feed(&self.key);
            }
        } else {
            for part in [self.address.as_str(), &self.username, &self.key] {
                feed(part);
            }
        }
        // Only the non-default naming: fingerprints saved before it existed
        // stay valid.
        if self.matching != Matching::Contents {
            hash.update(format!("{:?}", self.matching).as_bytes());
        }
        hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The fingerprint without the password, for `sync-clippings.json`: a
    /// mistyped or changed password is still the same account, whose sent
    /// and removed highlights must not be forgotten. Readest's fingerprint
    /// already follows the account, so it is the same.
    pub fn account(&self) -> String {
        if self.preset == Preset::Readest {
            return self.fingerprint();
        }
        Self { key: String::new(), ..self.clone() }.fingerprint()
    }

    /// The login for the log, which never holds the address or username:
    /// the preset, short hashes of the address (trimmed, lowercase, without a
    /// trailing slash) and the username, and the start of the fingerprint,
    /// which also changes with the password (not with Readest's key). The hashes are salted with
    /// this device's id (`salt`, itself never logged), so a shared log
    /// can't be searched offline for a guessed password or username. Two
    /// log lines with the same label talked to the same account. A typed
    /// address adds its shape ([`address_shape`]).
    pub fn log_label(&self, salt: &str) -> String {
        use md5::{Digest, Md5};
        let short = |s: &str| {
            Md5::digest(format!("{salt}{s}").as_bytes())[..3].iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        let address = if self.preset.fixed_address() {
            String::new()
        } else {
            self.address.trim().trim_end_matches('/').to_lowercase()
        };
        let fingerprint = self.fingerprint();
        let login = Md5::digest(format!("{salt}{fingerprint}").as_bytes());
        let label = format!(
            "{:?} server {} user {} login {}",
            self.preset,
            short(&address),
            short(self.username.trim()),
            login[..4].iter().map(|b| format!("{b:02x}")).collect::<String>()
        );
        if self.preset.fixed_address() { label } else { format!("{label} address {}", address_shape(&self.address)) }
    }
}

/// Path parts the log may show: what kosync servers document. Any other part
/// shows as `*`, since some servers put an API key in the path.
const KNOWN_PATH_PARTS: &[&str] =
    &["api", "v1", "v2", "koreader", "kosync", "sync", "syncs", "progress", "users", "auth", "opds"];

/// An address's shape for the log, without its host or unknown path parts:
/// the scheme, the kind of host, any port and the path, as in
/// `https domain:8443/api/koreader/*`. Enough to see a missing scheme, a
/// LAN address over HTTPS or an endpoint pasted in place of the root.
pub fn address_shape(address: &str) -> String {
    let address = address.trim();
    let (scheme, rest) = match address.split_once("://") {
        Some((scheme, rest)) => (scheme.to_lowercase(), rest),
        None => ("no-scheme".to_owned(), address),
    };
    let (authority, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
    let (path, query) = path.split_once(['?', '#']).map_or((path, false), |(p, _)| (p, true));
    let (userinfo, host_port) = authority.rsplit_once('@').map_or((false, authority), |(_, h)| (true, h));
    let (host, port) = match host_port.strip_prefix('[') {
        Some(v6) => v6.split_once(']').map_or((v6, ""), |(h, rest)| (h, rest.trim_start_matches(':'))),
        None => host_port.rsplit_once(':').map_or((host_port, ""), |(h, p)| (h, p)),
    };
    let host = host.to_lowercase();
    let kind = match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) if ip.is_private() || ip.is_loopback() || ip.is_link_local() => "lan-ip",
        Ok(std::net::IpAddr::V6(ip)) if ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 => "lan-ip",
        Ok(_) => "public-ip",
        Err(_) if host.is_empty() => "no-host",
        Err(_) if host.ends_with(".local") => "mdns-name",
        Err(_) if !host.contains('.') => "bare-name",
        Err(_) => "domain",
    };
    let mut shape = format!("{scheme} {kind}");
    if !port.is_empty() {
        let port = if port.bytes().all(|b| b.is_ascii_digit()) { port } else { "bad-port" };
        shape += &format!(":{port}");
    }
    for part in path.split('/').filter(|p| !p.is_empty()) {
        let known = KNOWN_PATH_PARTS.iter().find(|k| k.eq_ignore_ascii_case(part));
        shape += &format!("/{}", known.unwrap_or(&"*"));
    }
    if path.ends_with('/') {
        shape += "/";
    }
    if userinfo {
        shape += " with-userinfo";
    }
    if query {
        shape += " with-query";
    }
    shape
}

/// The hosted CrossPoint server's address, with any letter case, scheme or
/// trailing slash.
fn is_crosspoint_server(address: &str) -> bool {
    let host = CROSSPOINT_SERVER.trim_start_matches("https://");
    let address = address.trim().trim_end_matches('/');
    ["https://", "http://"].iter().any(|scheme| address.eq_ignore_ascii_case(&format!("{scheme}{host}")))
}

/// Field by field: one invalid value (a newer build's direction, after a
/// rollback) resets only itself, and anything but an object is the default.
/// A `mode` from before the two directions is ignored: sync reads as Off.
impl<'de> Deserialize<'de> for Config {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        fn field<T: serde::de::DeserializeOwned>(fields: &serde_json::Value, name: &str) -> Option<T> {
            fields.get(name).and_then(|v| T::deserialize(v).ok())
        }
        let v = serde_json::Value::deserialize(d)?;
        let d = Self::default();
        let details = &v["send_details"];
        let highlights = &v["send_highlights"];
        let readest = &v["readest"];
        let mut config = Self {
            on: field(&v, "on").unwrap_or(d.on),
            check: field(&v, "check").unwrap_or(d.check),
            send: field(&v, "send").unwrap_or(d.send),
            check_on_open: field(&v, "check_on_open").unwrap_or(d.check_on_open),
            check_on_wake: field(&v, "check_on_wake").unwrap_or(d.check_on_wake),
            send_every: field(&v, "send_every").filter(|m| SEND_EVERY.contains(m)).unwrap_or(d.send_every),
            wifi: field(&v, "wifi").unwrap_or(d.wifi),
            preset: field(&v, "preset").unwrap_or(d.preset),
            address: field(&v, "address").unwrap_or(d.address),
            username: field(&v, "username").unwrap_or(d.username),
            key: field(&v, "key").unwrap_or(d.key),
            matching: field(&v, "matching").unwrap_or(d.matching),
            send_details: BookDetails {
                crosspoint: field(details, "crosspoint").unwrap_or(d.send_details.crosspoint),
                readest: field(details, "readest").unwrap_or(d.send_details.readest),
                other: field(details, "other").unwrap_or(d.send_details.other),
            },
            send_highlights: SendHighlights {
                crosspoint: field(highlights, "crosspoint").unwrap_or(d.send_highlights.crosspoint),
                readest: field(highlights, "readest").unwrap_or(d.send_highlights.readest),
                other: field(highlights, "other").unwrap_or(d.send_highlights.other),
            },
            // Signed in only when every field is there; a missing field is
            // signed out.
            readest: match (
                field::<String>(readest, "username"),
                field::<String>(readest, "key"),
                field::<String>(readest, "key_id"),
            ) {
                (Some(username), Some(key), Some(key_id)) => ReadestLogin { username, key, key_id },
                _ => ReadestLogin::default(),
            },
        };
        // The old single switch only tells us the choice for the saved preset.
        if let Some(on) = details.as_bool() {
            config.set_send_details(on);
        }
        // Before the CrossPoint preset, its server was set up as Other. Only a
        // config without `send_details` (saved before it) moves, so choosing
        // Other with that address later stays Other.
        if config.preset == Preset::Other && details.is_null() && is_crosspoint_server(&config.address) {
            config.preset = Preset::CrossPoint;
        }
        Ok(config)
    }
}

/// Formats a position syncs for: EPUB's XPointers, and the page of a PDF
/// or comic (CBZ, CBT). Leaving out Markdown also keeps the user guide
/// (`crate::guide`) from syncing. Goes by `BookFormat`, so a store book
/// (an extensionless EPUB) syncs too.
pub fn syncable(path: &Path) -> bool {
    matches!(BookFormat::from_path(path), Some(BookFormat::Epub | BookFormat::Pdf | BookFormat::Comic))
}
