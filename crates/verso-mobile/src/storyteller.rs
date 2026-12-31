//! The Storyteller server for the phone's settings and its browser: signing in,
//! the catalogue, covers and downloads.
//!
//! The address is in the settings. The token is in the secrets file with the
//! address it is for, so an address that changed otherwise (a restored backup)
//! leaves it unused instead of sending it elsewhere. A password goes to the
//! server once and isn't kept, and no token comes back out. A browser sign-in
//! waits here, in memory only; the UI times its checks, so nothing runs for one
//! the user left.
//!
//! The core's client blocks, so requests run on a thread of their own, one
//! after another, and each is answered once with its request id; that takes the
//! place of the dictionary's `send_next`, as this queue drops no reply. Covers
//! have another thread: a page of them must not hold up a sign-in. The core
//! runs the downloads (`storyteller::downloads`), with ids of their own; they
//! outlive an object that closed.
//!
//! Children: `types` (flat records and enums).

pub(crate) mod sync;
#[cfg(test)]
mod tests;
mod types;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use verso_core::lock::MutexExt;
use verso_core::network::Network;
use verso_core::store::Store;
use verso_core::storyteller::StorytellerSource;
use verso_core::storyteller::client::{self, BrowserAnswer, BrowserSignIn, Client, Login, parse_address, parse_token};
use verso_core::storyteller::downloads::{Done, Download, Downloads, Refused};
use verso_core::storyteller::sync::{SyncEvent as CoreSyncEvent, SyncJob as CoreSyncJob};

use crate::app::PhoneNetwork;
use crate::bridge::{self, Bridge, Waker, dirty};
use crate::credentials::{SecretStore, StorytellerLogin};
use crate::error::MobileError;
use crate::jobs::JobWorker;
use crate::settings::SavedSettings;

pub(crate) use sync::StorytellerSyncHub;
pub use types::{
    StorytellerBook, StorytellerBrowserStep, StorytellerDownload, StorytellerEdition, StorytellerEvent,
    StorytellerFile, StorytellerProblem, StorytellerRequest, StorytellerSeries, StorytellerSetup, StorytellerStep,
    StorytellerSyncOffer, StorytellerSyncStatus,
};

/// The most taken of a typed address, username, password or token.
const MAX_TYPED_BYTES: usize = 4096;

/// No `Debug`: it holds a password or token.
enum Ask {
    SignIn { address: String, username: String, password: String },
    SignInWithToken { address: String, token: String },
    StartBrowserSignIn { address: String },
    CheckBrowserSignIn,
    SignOut,
    SetSyncEnabled(bool),
    Check,
    Catalog,
}

struct Job {
    request_id: u64,
    ask: Ask,
}

struct CoverJob {
    request_id: u64,
    book_uuid: String,
    audiobook: bool,
    size: u32,
}

/// The browser sign-in that waits.
struct Pending {
    sign_in: BrowserSignIn,
    /// Once approved. The server gives it only once, so it is kept until saved.
    login: Option<Login>,
}

/// What both threads ask with.
#[derive(Clone)]
struct Session {
    pending: Arc<Mutex<Option<Pending>>>,
    settings: Arc<SavedSettings>,
    secrets: Arc<SecretStore>,
    network: Arc<PhoneNetwork>,
    downloads: Arc<Downloads>,
    sync: Arc<StorytellerSyncHub>,
}

impl Session {
    /// The saved login, unless it is for another server than the settings'.
    fn saved(&self) -> Option<StorytellerLogin> {
        let saved = self.secrets.get().storyteller;
        (!saved.token.is_empty() && saved.address == self.settings.get().storyteller_address).then_some(saved)
    }

    fn login(&self) -> Result<Login, StorytellerProblem> {
        let StorytellerLogin { address, token, .. } = self.saved().ok_or(StorytellerProblem::SignedOut)?;
        Ok(Login { address, token })
    }

    fn server_problem(&self, error: client::Error) -> StorytellerProblem {
        log::info!("Storyteller: {}", error.kind());
        StorytellerProblem::of_server(&error, self.network.is_off())
    }

    fn check(&self, login: &Login) -> Result<String, StorytellerProblem> {
        Client::new(login).check().map_err(|e| self.server_problem(e))
    }

    /// Saves a login that works. The old one goes on working when that fails.
    fn save(&self, login: Login) -> Result<(), StorytellerProblem> {
        let server_id = self.check(&login)?;
        self.write(login, server_id)
    }

    /// Writes a login that was checked. Local files only.
    fn write(&self, login: Login, server_id: String) -> Result<(), StorytellerProblem> {
        let before = self.settings.get().storyteller_address;
        let set_address = |address: String| self.settings.update(|file| file.storyteller_address = address).map(|_| ());
        let Login { address, token } = login;
        let saved = set_address(address.clone()).and_then(|()| {
            self.secrets.update(|secrets| secrets.storyteller = StorytellerLogin { address, server_id, token })
        });
        saved.map_err(|e| {
            log::error!("saving the Storyteller login: {e:#}");
            if let Err(e) = set_address(before) {
                log::error!("putting the Storyteller address back: {e:#}");
            }
            StorytellerProblem::Storage
        })?;
        self.sync.send(CoreSyncJob::CredentialsChanged);
        Ok(())
    }

    fn start_browser_sign_in(&self, request_id: u64, address: &str) -> StorytellerEvent {
        match BrowserSignIn::start(address) {
            Ok(sign_in) => {
                let (link, code) = (sign_in.link(), sign_in.user_code.clone());
                let interval_ms = sign_in.interval.as_millis() as u64;
                *self.pending.lock_unpoisoned() = Some(Pending { sign_in, login: None });
                StorytellerEvent::BrowserSignInStarted { request_id, link, code, interval_ms }
            }
            Err(e) => {
                let problem = match self.server_problem(e) {
                    StorytellerProblem::NotStoryteller => StorytellerProblem::NoBrowserSignIn,
                    problem => problem,
                };
                StorytellerEvent::BrowserSignInFailed { request_id, problem }
            }
        }
    }

    /// Asks once. The pending sign-in stays while it may still work.
    fn check_browser_sign_in(&self) -> StorytellerBrowserStep {
        let failed = |problem| StorytellerBrowserStep::Failed { problem };
        let waiting = self.pending.lock_unpoisoned().as_ref().map(|p| (p.sign_in.clone(), p.login.clone()));
        let Some((sign_in, login)) = waiting else {
            return failed(StorytellerProblem::Cancelled);
        };
        // Never held over a request: cancelling takes it on the bridge thread.
        let still = |then: &mut dyn FnMut(&mut Option<Pending>)| {
            let mut pending = self.pending.lock_unpoisoned();
            let same = pending.as_ref().is_some_and(|p| p.sign_in.is_same(&sign_in));
            if same {
                then(&mut pending);
            }
            same
        };
        let result = match login {
            Some(login) => Ok(login),
            None => match sign_in.check() {
                Ok(BrowserAnswer::Approved(login)) => Ok(login),
                Ok(BrowserAnswer::Waiting) if sign_in.is_over() => Err(StorytellerProblem::SignInExpired),
                Ok(BrowserAnswer::Waiting) => return StorytellerBrowserStep::Waiting,
                Ok(BrowserAnswer::Denied) => Err(StorytellerProblem::SignInDenied),
                Ok(BrowserAnswer::Expired) => Err(StorytellerProblem::SignInExpired),
                Err(e) => Err(self.server_problem(e)),
            },
        };
        let result = result.and_then(|login| {
            // Cancelled meanwhile: the login must not be saved after all.
            if !still(&mut |pending| pending.as_mut().expect("the same").login = Some(login.clone())) {
                return Err(StorytellerProblem::Cancelled);
            }
            let server_id = self.check(&login)?;
            // Held over the write, so that a cancel lands before it or after
            // it, not between the last look and the write.
            let mut saved = Err(StorytellerProblem::Cancelled);
            still(&mut |_| saved = self.write(login.clone(), server_id.clone()));
            saved
        });
        match result {
            // The phone may be offline while the browser is in front.
            Err(problem) if problem.may_pass() && !sign_in.is_over() => StorytellerBrowserStep::Waiting,
            result => {
                still(&mut |pending| *pending = None);
                result.map_or_else(failed, |()| StorytellerBrowserStep::SignedIn)
            }
        }
    }

    fn sign_out(&self) -> Result<(), StorytellerProblem> {
        self.secrets.update(|secrets| secrets.storyteller = StorytellerLogin::default()).map_err(|e| {
            log::error!("forgetting the Storyteller login: {e:#}");
            StorytellerProblem::Storage
        })?;
        *self.pending.lock_unpoisoned() = None;
        self.downloads.cancel_all();
        self.sync.sign_out();
        Ok(())
    }

    fn set_sync_enabled(&self, enabled: bool) -> Result<(), StorytellerProblem> {
        self.settings.update(|file| file.storyteller_sync = enabled).map_err(|e| {
            log::error!("saving Storyteller sync setting: {e:#}");
            StorytellerProblem::Storage
        })?;
        self.sync.send(CoreSyncJob::CredentialsChanged);
        Ok(())
    }

    fn answer(&self, Job { request_id, ask }: Job) -> StorytellerEvent {
        let done = match ask {
            Ask::SignIn { address, username, password } => client::sign_in(&address, &username, &password)
                .map_err(|e| self.server_problem(e))
                .and_then(|login| self.save(login)),
            Ask::SignInWithToken { address, token } => self.save(Login { address, token }),
            Ask::StartBrowserSignIn { address } => return self.start_browser_sign_in(request_id, &address),
            Ask::CheckBrowserSignIn => {
                let step = self.check_browser_sign_in();
                return StorytellerEvent::BrowserSignInChecked { request_id, step };
            }
            Ask::SignOut => self.sign_out(),
            Ask::SetSyncEnabled(enabled) => self.set_sync_enabled(enabled),
            Ask::Check => self.login().and_then(|login| self.check(&login)).map(|_| ()),
            Ask::Catalog => {
                let books =
                    self.login().and_then(|login| Client::new(&login).books().map_err(|e| self.server_problem(e)));
                return match books {
                    Ok(books) => {
                        StorytellerEvent::Catalog { request_id, books: books.into_iter().map(Into::into).collect() }
                    }
                    Err(problem) => StorytellerEvent::CatalogFailed { request_id, problem },
                };
            }
        };
        StorytellerEvent::Answered { request_id, problem: done.err() }
    }
}

/// Fetches covers, on their thread.
struct Covers {
    session: Session,
    /// The last cover asked for.
    asked: Arc<AtomicU64>,
    /// Kept for its open connection.
    client: Option<(Login, Client)>,
    /// The covers up to this one were asked for before the server failed to
    /// answer: each would wait as long again.
    down: (u64, StorytellerProblem),
}

impl Covers {
    fn fetch(&mut self, job: &CoverJob) -> Result<Vec<u8>, StorytellerProblem> {
        let (until, problem) = self.down;
        if job.request_id <= until {
            return Err(problem);
        }
        let login = self.session.login()?;
        if self.client.as_ref().is_none_or(|(old, _)| *old != login) {
            let client = Client::new(&login);
            self.client = Some((login, client));
        }
        let (_, client) = self.client.as_ref().expect("made above");
        client.cover(&job.book_uuid, job.audiobook, job.size).map_err(|e| {
            let problem = StorytellerProblem::of(&e, self.session.network.is_off());
            if matches!(problem, StorytellerProblem::Offline | StorytellerProblem::Unreachable) {
                self.down = (self.asked.load(Ordering::SeqCst), problem);
            }
            problem
        })
    }
}

/// The Storyteller server, as the settings and its browser use it.
#[derive(uniffi::Object)]
pub struct Storyteller {
    session: Session,
    bridge: Arc<Bridge<StorytellerEvent>>,
    jobs: JobWorker<Job>,
    covers: JobWorker<CoverJob>,
    covers_asked: Arc<AtomicU64>,
    next_request: AtomicU64,
    /// The downloads' revision the UI was told last.
    told: Mutex<u64>,
    /// The sync status and offers the UI was told last.
    told_sync: Mutex<Option<(StorytellerSyncStatus, Vec<StorytellerSyncOffer>)>>,
    closed: AtomicBool,
}

impl Storyteller {
    /// `closed`: the object this one replaces.
    pub(crate) fn open(
        store: &Store,
        settings: Arc<SavedSettings>,
        secrets: Arc<SecretStore>,
        network: Arc<PhoneNetwork>,
        sync: Arc<StorytellerSyncHub>,
        waker: Arc<dyn Waker>,
        closed: Option<&Self>,
    ) -> Result<Arc<Self>, MobileError> {
        let downloads = match closed {
            Some(closed) => closed.session.downloads.clone(),
            None => {
                let network: Arc<dyn Network> = network.clone();
                Downloads::new(store, network, bridge::core_waker(waker.clone(), dirty::STORYTELLER))
            }
        };
        let pending = Arc::default();
        let session = Session { pending, settings, secrets, network, downloads, sync };
        let bridge = Arc::new(Bridge::new(waker, dirty::STORYTELLER));
        let started = |e| MobileError::Io { message: format!("starting a Storyteller thread: {e}") };
        let gone = StorytellerEvent::WorkerGone;

        let (events, asked) = (bridge.clone(), session.clone());
        let jobs = JobWorker::spawn("verso-mobile-storyteller", bridge.clone(), gone.clone(), move |job| {
            events.post_always(asked.answer(job));
        })
        .map_err(started)?;

        let covers_asked = Arc::new(AtomicU64::new(0));
        let events = bridge.clone();
        let down = (0, StorytellerProblem::Unreachable);
        let mut fetcher = Covers { session: session.clone(), asked: covers_asked.clone(), client: None, down };
        let covers = JobWorker::spawn("verso-mobile-storyteller-covers", bridge.clone(), gone, move |job: CoverJob| {
            let request_id = job.request_id;
            events.post_always(match fetcher.fetch(&job) {
                Ok(image) => StorytellerEvent::Cover { request_id, image },
                Err(problem) => StorytellerEvent::CoverFailed { request_id, problem },
            });
        })
        .map_err(started)?;

        let told = Mutex::new(0);
        let told_sync = Mutex::new(None);
        let (next_request, closed) = (AtomicU64::new(0), AtomicBool::new(false));
        let storyteller =
            Arc::new(Self { session, bridge, jobs, covers, covers_asked, next_request, told, told_sync, closed });
        storyteller.session.sync.send(CoreSyncJob::CredentialsChanged);
        Ok(storyteller)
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

    fn request(&self) -> u64 {
        self.next_request.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn ask(&self, what: &str, ask: Result<Ask, StorytellerProblem>) -> Result<u64, MobileError> {
        self.guarded(what, || {
            let request_id = self.request();
            match ask {
                Ok(ask) => self.jobs.send(Job { request_id, ask })?,
                Err(problem) => {
                    self.bridge.post_always(StorytellerEvent::Answered { request_id, problem: Some(problem) });
                }
            }
            Ok(request_id)
        })
    }
}

/// A typed address and what was typed with it, checked.
fn typed(address: &str, others: &[&str]) -> Result<String, StorytellerProblem> {
    if address.len() > MAX_TYPED_BYTES {
        return Err(StorytellerProblem::AddressInvalid);
    }
    let address = parse_address(address)?;
    if others.iter().any(|typed| typed.is_empty() || typed.len() > MAX_TYPED_BYTES) {
        return Err(StorytellerProblem::BadLogin);
    }
    Ok(address)
}

#[uniffi::export]
impl Storyteller {
    /// The server as saved. `Answered` says when to read it again.
    pub fn setup(&self) -> Result<StorytellerSetup, MobileError> {
        self.guarded("Storyteller::setup", || {
            let settings = self.session.settings.get();
            let saved = self.session.saved();
            Ok(StorytellerSetup {
                address: settings.storyteller_address,
                signed_in: saved.is_some(),
                server_id: saved.map(|s| s.server_id).filter(|id| !id.is_empty()),
                sync_enabled: settings.storyteller_sync,
            })
        })
    }

    /// Enables or disables Storyteller position sync. `Answered` follows.
    pub fn set_sync_enabled(&self, enabled: bool) -> Result<u64, MobileError> {
        self.ask("Storyteller::set_sync_enabled", Ok(Ask::SetSyncEnabled(enabled)))
    }

    /// Current Storyteller position sync status snapshot.
    pub fn sync_status(&self) -> Result<StorytellerSyncStatus, MobileError> {
        self.guarded("Storyteller::sync_status", || {
            Ok(StorytellerSyncStatus::of(&self.session.sync.status(), self.session.network.is_off()))
        })
    }

    /// Remembered remote Storyteller offers, for offline opens or badges.
    pub fn sync_offers(&self) -> Result<Vec<StorytellerSyncOffer>, MobileError> {
        self.guarded("Storyteller::sync_offers", || {
            Ok(self.session.sync.offers().into_iter().map(Into::into).collect())
        })
    }

    /// Runs a manual Storyteller position sync (flushes pending pushes and pulls
    /// the open Storyteller book if any), bypassing backoff and 401 pause.
    /// `SyncNowDone` follows with the returned id.
    pub fn sync_now(&self) -> Result<u64, MobileError> {
        self.guarded("Storyteller::sync_now", || {
            let request_id = self.request();
            let open = self.session.sync.open_book();
            if !self.session.sync.send(CoreSyncJob::SyncNow { request_id, open }) {
                self.bridge.post_always(StorytellerEvent::SyncNowDone {
                    request_id,
                    problem: Some(StorytellerProblem::Storage),
                });
            }
            Ok(request_id)
        })
    }

    /// App returned to the foreground: flushes any pending Storyteller pushes.
    pub fn returned(&self) -> Result<(), MobileError> {
        self.guarded("Storyteller::returned", || {
            let _ = self.session.sync.send(CoreSyncJob::Flush);
            Ok(())
        })
    }

    /// Signs in with a username (or email) and password, and saves the login
    /// in place of the old one once it works. `Answered` follows with the
    /// returned id, as for the three below.
    pub fn sign_in(&self, address: String, username: String, password: String) -> Result<u64, MobileError> {
        let username = username.trim().to_owned();
        let ask = typed(&address, &[&username, &password]).map(|address| Ask::SignIn { address, username, password });
        self.ask("Storyteller::sign_in", ask)
    }

    /// Like `sign_in`, with an API token made on the server's page. It needs
    /// full access.
    pub fn sign_in_with_token(&self, address: String, token: String) -> Result<u64, MobileError> {
        let ask = typed(&address, &[&token]).and_then(|address| {
            let token = parse_token(&token).ok_or(StorytellerProblem::BadLogin)?;
            Ok(Ask::SignInWithToken { address, token })
        });
        self.ask("Storyteller::sign_in_with_token", ask)
    }

    /// Starts a sign-in on the server's own page, which takes any login the
    /// server does. `BrowserSignInStarted` or `BrowserSignInFailed` follows. It
    /// takes the place of one that waits.
    pub fn start_browser_sign_in(&self, address: String) -> Result<u64, MobileError> {
        self.guarded("Storyteller::start_browser_sign_in", || {
            let request_id = self.request();
            match typed(&address, &[]) {
                Ok(address) => self.jobs.send(Job { request_id, ask: Ask::StartBrowserSignIn { address } })?,
                Err(problem) => {
                    self.bridge.post_always(StorytellerEvent::BrowserSignInFailed { request_id, problem });
                }
            }
            Ok(request_id)
        })
    }

    /// Asks once whether the sign-in was approved, and saves the login then.
    /// `BrowserSignInChecked` follows.
    pub fn check_browser_sign_in(&self) -> Result<u64, MobileError> {
        self.ask("Storyteller::check_browser_sign_in", Ok(Ask::CheckBrowserSignIn))
    }

    /// Drops the browser sign-in that waits. A check that runs won't save it.
    pub fn cancel_browser_sign_in(&self) -> Result<(), MobileError> {
        self.guarded("Storyteller::cancel_browser_sign_in", || {
            *self.session.pending.lock_unpoisoned() = None;
            Ok(())
        })
    }

    /// Forgets the login and cancels the downloads. The address stays.
    pub fn sign_out(&self) -> Result<u64, MobileError> {
        self.ask("Storyteller::sign_out", Ok(Ask::SignOut))
    }

    /// Whether the saved login still works.
    pub fn test_connection(&self) -> Result<u64, MobileError> {
        self.ask("Storyteller::test_connection", Ok(Ask::Check))
    }

    /// Fetches the catalogue. `Catalog` or `CatalogFailed` follows.
    pub fn fetch_catalog(&self) -> Result<u64, MobileError> {
        self.ask("Storyteller::fetch_catalog", Ok(Ask::Catalog))
    }

    /// Fetches the cover of a catalogue book, or of its audiobook, about
    /// `size` pixels large. `Cover` or `CoverFailed` follows.
    pub fn fetch_cover(&self, book_uuid: String, audiobook: bool, size: u32) -> Result<u64, MobileError> {
        self.guarded("Storyteller::fetch_cover", || {
            let request_id = self.request();
            self.covers_asked.store(request_id, Ordering::SeqCst);
            self.covers.send(CoverJob { request_id, book_uuid, audiobook, size })?;
            Ok(request_id)
        })
    }

    /// Downloads one edition into the library. Returns a download id, whose
    /// end is told by `Downloaded` or `DownloadFailed`; None when that edition
    /// is being downloaded already. `InvalidInput` when signed out.
    pub fn download(&self, request: StorytellerRequest) -> Result<Option<u64>, MobileError> {
        self.guarded("Storyteller::download", || {
            let invalid = |message: &str| MobileError::InvalidInput { message: message.into() };
            let saved = self.session.saved().ok_or_else(|| invalid("signed out"))?;
            let StorytellerRequest { book_uuid, edition, title, author, size } = request;
            let source = StorytellerSource { server_id: saved.server_id, book_uuid, edition: edition.into() };
            let login = Login { address: saved.address, token: saved.token };
            match self.session.downloads.download(Download { source, title, author, size }, login) {
                Ok(id) => Ok(Some(id)),
                Err(Refused::AlreadyQueued) => Ok(None),
                Err(Refused::BadBook) => Err(invalid("not a book's UUID")),
            }
        })
    }

    /// Stops a download. `DownloadFailed` with `Cancelled` follows, unless it
    /// was just finishing.
    pub fn cancel_download(&self, download_id: u64) -> Result<(), MobileError> {
        self.guarded("Storyteller::cancel_download", || {
            self.session.downloads.cancel(download_id);
            Ok(())
        })
    }

    /// The downloads that wait or run, in order.
    pub fn downloads(&self) -> Result<Vec<StorytellerDownload>, MobileError> {
        self.guarded("Storyteller::downloads", || {
            Ok(self.session.downloads.running().into_iter().map(Into::into).collect())
        })
    }

    /// Takes the ready events.
    pub fn drain(&self) -> Result<Vec<StorytellerEvent>, MobileError> {
        self.guarded("Storyteller::drain", || {
            let mut events = self.bridge.drain();
            let downloads = &self.session.downloads;
            let mut told = self.told.lock_unpoisoned();
            let revision = downloads.revision();
            if *told != revision {
                *told = revision;
                let offline = self.session.network.is_off();
                events.extend(downloads.take_done().into_iter().map(
                    |Done { id: download_id, result, .. }| match result {
                        Ok(book_id) => StorytellerEvent::Downloaded { download_id, book_id },
                        Err(e) => {
                            let problem = StorytellerProblem::of_download(&e, offline);
                            StorytellerEvent::DownloadFailed { download_id, problem }
                        }
                    },
                ));
                let downloads = downloads.running().into_iter().map(Into::into).collect();
                events.push(StorytellerEvent::Downloads { downloads });
            }
            let offline = self.session.network.is_off();
            for event in self.session.sync.take_storyteller_events() {
                match event {
                    CoreSyncEvent::SyncNowDone { request_id, result } => {
                        let problem = result.err().map(|e| StorytellerProblem::of_sync(&e, offline));
                        events.push(StorytellerEvent::SyncNowDone { request_id, problem });
                    }
                    CoreSyncEvent::AuthPaused => {
                        events.push(StorytellerEvent::AuthPaused);
                    }
                    CoreSyncEvent::Offer { .. } => {}
                }
            }
            let sync_now = (
                StorytellerSyncStatus::of(&self.session.sync.status(), offline),
                self.session.sync.offers().into_iter().map(Into::into).collect::<Vec<_>>(),
            );
            let mut told_sync = self.told_sync.lock_unpoisoned();
            if told_sync.as_ref() != Some(&sync_now) {
                let (status, offers) = sync_now.clone();
                *told_sync = Some(sync_now);
                events.push(StorytellerEvent::SyncStatusChanged { status, offers });
            }
            if events.contains(&StorytellerEvent::WorkerGone) {
                self.closed.store(true, Ordering::SeqCst);
            }
            Ok(events)
        })
    }
}
