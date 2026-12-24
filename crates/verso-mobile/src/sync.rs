//! Progress sync for the phone's settings and lifecycle: the server and login,
//! *Test connection* and *Sync now*, the checks of the books being read, and
//! the newer positions they found.
//!
//! The core's service (`verso_core::sync::service`) does the work on its own
//! thread and holds what it found; this object only asks it, and tells the UI
//! in `drain` what changed. The open book's own checks and sends belong to its
//! reader session, which talks to the same service.
//!
//! A login lives in the secrets file with the server it is for, so a changed
//! server or address leaves it unused instead of sending it elsewhere. Saving
//! one blocks (Keystore, disk), so every change is made on a thread, in order,
//! and answered with its request id. No password or key comes back out.
//!
//! Children: `types` (flat records and enums).

#[cfg(test)]
mod tests;
mod types;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use verso_core::lock::MutexExt;
use verso_core::sync::config::{AddressError, Config, Login, Preset, parse_address, password_key};
use verso_core::sync::service::{Ask, Asker, Job as CoreJob, Service, Trigger};

use crate::app::PhoneNetwork;
use crate::bridge::{self, Bridge, Waker};
use crate::credentials::{SecretStore, server_tag};
use crate::error::MobileError;
use crate::jobs::JobWorker;
use crate::reader::active_login;
use crate::settings::SavedSettings;

pub use types::{
    SyncChange, SyncEvent, SyncMatching, SyncOffer, SyncProblem, SyncResult, SyncServer, SyncSetup, SyncSignIn,
    SyncStatus,
};

/// The most taken of a typed address, username or password.
const MAX_TYPED_BYTES: usize = 2048;

/// A change to the setup. No `Debug`: it holds a password's key.
enum Change {
    On(bool),
    Server(Preset),
    Matching(SyncMatching),
    SendDetails(bool),
    SendHighlights(bool),
    /// `preset`: the server it was typed and checked for.
    Login {
        preset: Preset,
        address: Option<String>,
        username: String,
        key: String,
    },
    SignOut,
}

struct Job {
    request_id: u64,
    change: Change,
}

/// Makes the changes, on the worker thread.
struct Changer {
    settings: Arc<SavedSettings>,
    secrets: Arc<SecretStore>,
    service: Arc<Service>,
}

impl Changer {
    fn config(&self) -> Config {
        self.settings.config().get().progress_sync.clone()
    }

    fn edit(&self, edit: impl FnOnce(&mut Config)) -> anyhow::Result<()> {
        self.settings.update(|file| edit(&mut file.progress_sync)).map(|_| ())
    }

    /// Names the server of a login saved before logins had one.
    fn name_login_server(&self) -> anyhow::Result<()> {
        let sync = self.secrets.get().sync;
        if sync.key.is_empty() || !sync.server.is_empty() {
            return Ok(());
        }
        let tag = server_tag(&self.config());
        self.secrets.update(|secrets| secrets.sync.server = tag)
    }

    fn make(&self, change: Change) -> anyhow::Result<()> {
        match change {
            Change::On(on) => self
                .settings
                .update(|file| {
                    file.progress_sync.on = on;
                    file.sync_turned_off = !on;
                })
                .map(|_| ()),
            Change::Matching(matching) => self.edit(|config| config.matching = matching.into()),
            Change::SendDetails(on) => self.edit(|config| config.set_send_details(on)),
            Change::SendHighlights(on) => {
                self.edit(|config| config.set_send_highlights(on))?;
                if on {
                    self.service.send(CoreJob::HighlightsOn);
                }
                Ok(())
            }
            Change::Server(preset) => {
                self.name_login_server()?;
                self.edit(|config| config.preset = preset)
            }
            Change::Login { preset, address, username, key } => {
                // Its address was checked for that server, or left out.
                anyhow::ensure!(self.config().preset == preset, "the server was changed meanwhile");
                self.name_login_server()?;
                let before = self.config().address;
                if let Some(address) = &address {
                    self.edit(|config| config.address = address.clone())?;
                }
                let server = server_tag(&self.config());
                let saved = self.secrets.update(|secrets| {
                    secrets.sync.username = username;
                    secrets.sync.key = key;
                    secrets.sync.server = server;
                });
                // The old login goes on working with its own address.
                if saved.is_err()
                    && address.is_some()
                    && let Err(e) = self.edit(|config| config.address = before)
                {
                    log::error!("putting the sync address back: {e:#}");
                }
                saved
            }
            Change::SignOut => self.secrets.update(|secrets| {
                secrets.sync.username.clear();
                secrets.sync.key.clear();
                secrets.sync.server.clear();
            }),
        }
    }
}

#[derive(Default)]
struct State {
    /// *Sync now* and *Test connection* on their way: ours and the service's id.
    asked: Vec<(u64, u64)>,
    /// The last network failure's time, and what it was: the network may be
    /// back since, which says nothing about the server then.
    failed: Option<(u64, SyncProblem)>,
    /// What the UI was told last.
    told: Option<(SyncStatus, Vec<SyncOffer>)>,
    /// The login sync ran under at the last drain.
    login: Option<Login>,
}

/// Progress sync, as the settings and the app's lifecycle use it.
#[derive(uniffi::Object)]
pub struct ProgressSync {
    service: Arc<Service>,
    /// The data folder's book records: which of the offered books the
    /// library still has.
    store: verso_core::store::Store,
    settings: Arc<SavedSettings>,
    network: Arc<PhoneNetwork>,
    bridge: Arc<Bridge<SyncEvent>>,
    jobs: JobWorker<Job>,
    state: Mutex<State>,
    next_request: AtomicU64,
    closed: AtomicBool,
}

impl ProgressSync {
    pub(crate) fn open(
        service: Arc<Service>,
        store: verso_core::store::Store,
        settings: Arc<SavedSettings>,
        secrets: Arc<SecretStore>,
        network: Arc<PhoneNetwork>,
        waker: Arc<dyn Waker>,
    ) -> Result<Arc<Self>, MobileError> {
        service.set_waker(bridge::core_waker(waker.clone()));
        let bridge = Arc::new(Bridge::new(waker));
        let events = bridge.clone();
        let changer = Changer { settings: settings.clone(), secrets, service: service.clone() };
        let jobs = JobWorker::spawn("verso-mobile-sync", bridge.clone(), SyncEvent::WorkerGone, move |job: Job| {
            let made = changer.make(job.change);
            if let Err(e) = &made {
                log::error!("changing progress sync: {e:#}");
            }
            let result = if made.is_ok() { SyncChange::Saved } else { SyncChange::NotSaved };
            events.post_always(SyncEvent::Changed { request_id: job.request_id, result });
        })
        .map_err(|e| MobileError::Io { message: format!("starting the sync settings thread: {e}") })?;
        let sync = Arc::new(Self {
            service,
            store,
            settings,
            network,
            bridge,
            jobs,
            state: Mutex::default(),
            next_request: AtomicU64::new(0),
            closed: AtomicBool::new(false),
        });
        sync.follow_login(&mut sync.state.lock_unpoisoned());
        Ok(sync)
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn guarded<T>(&self, what: &str, f: impl FnOnce() -> Result<T, MobileError>) -> Result<T, MobileError> {
        if self.is_closed() {
            return Err(MobileError::Closed);
        }
        let result = bridge::call(what, f);
        if matches!(result, Err(MobileError::Panicked { .. } | MobileError::WorkerGone)) {
            self.closed.store(true, Ordering::SeqCst);
        }
        result
    }

    fn config(&self) -> Config {
        self.settings.config().get().progress_sync.clone()
    }

    /// Sync came on, or another login did: what waits goes, and the books
    /// being read are checked, as at every start of the app.
    fn follow_login(&self, state: &mut State) {
        let login = active_login(&self.config());
        if login == state.login {
            return;
        }
        state.login = login;
        if state.login.is_some() {
            let trigger = Trigger::Wake;
            self.service.send(CoreJob::CheckBooks { trigger, battery: None });
            self.service.send(CoreJob::Flush { trigger, battery: None });
        }
    }

    fn request(&self) -> u64 {
        self.next_request.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn change(&self, what: &str, change: Change) -> Result<u64, MobileError> {
        self.guarded(what, || {
            let request_id = self.request();
            self.jobs.send(Job { request_id, change })?;
            Ok(request_id)
        })
    }

    fn ask(&self, what: &str, ask: Ask) -> Result<u64, MobileError> {
        self.guarded(what, || {
            let request_id = self.request();
            let mut state = self.state.lock_unpoisoned();
            state.asked.push((request_id, self.service.ask(Asker::Settings, ask)));
            Ok(request_id)
        })
    }

    fn sent(&self, what: &str, send: impl FnOnce(&Service) -> bool) -> Result<(), MobileError> {
        self.guarded(what, || {
            if send(&self.service) { Ok(()) } else { Err(MobileError::Io { message: "sync isn't running".into() }) }
        })
    }

    fn read_status(&self, state: &mut State) -> SyncStatus {
        let mut status = types::status(&self.config(), &self.service, self.network.is_off());
        if let Some(SyncResult { at, problem: Some(problem) }) = &mut status.last
            && matches!(problem, SyncProblem::Offline | SyncProblem::Unreachable)
        {
            match state.failed {
                Some((failed, first)) if failed == *at => *problem = first,
                _ => state.failed = Some((*at, *problem)),
            }
        }
        status
    }

    fn read_offers(&self) -> Vec<SyncOffer> {
        let offers = self.service.offers(&self.config());
        // Every drain comes here: no listing for nothing.
        if offers.is_empty() {
            return Vec::new();
        }
        // A deleted book has no reading state, whatever its record on the
        // server: it is neither counted nor listed. A listing that failed
        // keeps every offer, as before.
        let saved = self.store.saved_book_ids();
        offers
            .into_iter()
            .filter(|(book_id, _)| saved.contains(book_id))
            .map(|(book_id, remote)| SyncOffer::of(book_id, &remote))
            .collect()
    }
}

/// Checks a typed login. Ok: the address, for a server that has one.
fn check_login(preset: Preset, address: &str, username: &str, password: &str) -> Result<Option<String>, SyncChange> {
    let too_long = [address, username, password].iter().any(|typed| typed.len() > MAX_TYPED_BYTES);
    if preset == Preset::Readest || too_long || username.chars().any(char::is_control) {
        return Err(SyncChange::BadLogin);
    }
    let address = if preset.fixed_address() {
        None
    } else {
        let address = parse_address(address).map_err(|e| match e {
            AddressError::Spaces => SyncChange::AddressSpaces,
            AddressError::Scheme => SyncChange::AddressScheme,
        })?;
        if address.is_empty() {
            return Err(SyncChange::NoAddress);
        }
        // `https://user:password@host`: the settings are backed up.
        let host = address.split_once("://").map_or("", |(_, rest)| rest);
        if host.split(['/', '\\', '?', '#']).next().is_some_and(|host| host.contains('@')) {
            return Err(SyncChange::AddressHasLogin);
        }
        Some(address)
    };
    if username.is_empty() || password.is_empty() { Err(SyncChange::NoLogin) } else { Ok(address) }
}

#[uniffi::export]
impl ProgressSync {
    /// The setup as saved. `Changed` says when to read it again.
    pub fn setup(&self) -> Result<SyncSetup, MobileError> {
        self.guarded("ProgressSync::setup", || Ok(SyncSetup::of(&self.config(), self.settings.get().sync_turned_off)))
    }

    pub fn status(&self) -> Result<SyncStatus, MobileError> {
        self.guarded("ProgressSync::status", || Ok(self.read_status(&mut self.state.lock_unpoisoned())))
    }

    /// The newer positions of other devices the reader hasn't answered, as
    /// kept for this server and account. They stay when offline.
    pub fn offers(&self) -> Result<Vec<SyncOffer>, MobileError> {
        self.guarded("ProgressSync::offers", || Ok(self.read_offers()))
    }

    /// The one switch. Like every change here, `Changed` follows with the
    /// returned id.
    pub fn set_on(&self, on: bool) -> Result<u64, MobileError> {
        self.change("ProgressSync::set_on", Change::On(on))
    }

    /// Another server is signed out until a login is saved for it; going back
    /// finds the old login, unless another was saved.
    pub fn set_server(&self, server: SyncServer) -> Result<u64, MobileError> {
        self.change("ProgressSync::set_server", Change::Server(server.into()))
    }

    pub fn set_matching(&self, matching: SyncMatching) -> Result<u64, MobileError> {
        self.change("ProgressSync::set_matching", Change::Matching(matching))
    }

    /// For the current server; one that takes no details ignores it.
    pub fn set_send_details(&self, on: bool) -> Result<u64, MobileError> {
        self.change("ProgressSync::set_send_details", Change::SendDetails(on))
    }

    /// For the current server; one that takes no highlights ignores it.
    pub fn set_send_highlights(&self, on: bool) -> Result<u64, MobileError> {
        self.change("ProgressSync::set_send_highlights", Change::SendHighlights(on))
    }

    /// Saves a typed login for the current server in place of the old one, and
    /// the address with it for a server that has one (else it is ignored).
    /// Only the password's key is kept. Readest signs in with
    /// `sign_in_readest`.
    pub fn save_login(&self, address: String, username: String, password: String) -> Result<u64, MobileError> {
        let username = username.trim();
        let preset = self.config().preset;
        match check_login(preset, &address, username, &password) {
            Ok(address) => {
                let change = Change::Login { preset, address, username: username.into(), key: password_key(&password) };
                self.change("ProgressSync::save_login", change)
            }
            Err(result) => self.guarded("ProgressSync::save_login", || {
                let request_id = self.request();
                self.bridge.post_always(SyncEvent::Changed { request_id, result });
                Ok(request_id)
            }),
        }
    }

    /// Removes the typed login. Readest signs out with `sign_out_readest`.
    pub fn sign_out(&self) -> Result<u64, MobileError> {
        self.change("ProgressSync::sign_out", Change::SignOut)
    }

    /// Checks the saved address and login, also with sync off. `Answered`
    /// follows with the returned id.
    pub fn test_connection(&self) -> Result<u64, MobileError> {
        self.ask("ProgressSync::test_connection", Ask::Check)
    }

    /// Sends what is waiting and checks the books being read, whatever the
    /// back-off. `Answered` follows with the returned id.
    pub fn sync_now(&self) -> Result<u64, MobileError> {
        self.ask("ProgressSync::sync_now", Ask::SyncNow)
    }

    /// Asks Readest for a code to confirm in a browser; `SyncStatus::readest`
    /// has the steps.
    pub fn sign_in_readest(&self) -> Result<(), MobileError> {
        self.sent("ProgressSync::sign_in_readest", Service::sign_in)
    }

    pub fn cancel_readest_sign_in(&self) -> Result<(), MobileError> {
        self.sent("ProgressSync::cancel_readest_sign_in", Service::cancel_sign_in)
    }

    /// Revokes the key at Readest, then forgets it. It stays when that fails.
    pub fn sign_out_readest(&self) -> Result<(), MobileError> {
        let key_id = self.config().readest.key_id;
        self.sent("ProgressSync::sign_out_readest", |service| service.sign_out(key_id))
    }

    /// Forgets the Readest login without asking Readest.
    pub fn forget_readest(&self) -> Result<(), MobileError> {
        self.sent("ProgressSync::forget_readest", Service::forget_readest)
    }

    /// The app came to the front: checks the books being read, at most once a
    /// minute, and sends what waits. `Updated` follows when something changed.
    /// The open book is its reader's to check, before this. A start, a new
    /// login and a reconnect (`App::set_network_link`) do the same unasked.
    pub fn returned(&self) -> Result<(), MobileError> {
        let trigger = Trigger::Wake;
        self.sent("ProgressSync::returned", |service| {
            service.send(CoreJob::CheckBooks { trigger, battery: None })
                && service.send(CoreJob::Flush { trigger, battery: None })
        })
    }

    /// Takes the ready events.
    pub fn drain(&self) -> Result<Vec<SyncEvent>, MobileError> {
        self.guarded("ProgressSync::drain", || {
            let mut events = self.bridge.drain();
            if events.contains(&SyncEvent::WorkerGone) {
                self.closed.store(true, Ordering::SeqCst);
            }
            let offline = self.network.is_off();
            let mut state = self.state.lock_unpoisoned();
            self.follow_login(&mut state);
            state.asked.retain(|&(request_id, id)| {
                let Some(result) = self.service.answer(id) else { return true };
                let problem = result.err().map(|e| SyncProblem::of(&e, offline));
                events.push(SyncEvent::Answered { request_id, problem });
                false
            });
            let now = (self.read_status(&mut state), self.read_offers());
            if state.told.as_ref() != Some(&now) {
                let (status, offers) = now.clone();
                state.told = Some(now);
                events.push(SyncEvent::Updated { status, offers });
            }
            Ok(events)
        })
    }
}
