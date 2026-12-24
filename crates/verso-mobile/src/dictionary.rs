//! The phone dictionary object: lookups over the core's dictionary worker
//! and packs over the core's downloads thread. One is created lazily per
//! [`App`](crate::App) so an app that never looks up a word starts no
//! dictionary work.
//!
//! Bridge calls only enqueue work; the core threads call the phone waker and
//! `drain` turns replies and status revisions into events. A newer lookup
//! replaces the older one in the core worker's latest-reply mailbox, so an
//! old reply never reaches `drain`. Pack progress and cancellation stay in
//! core's `Downloads`; its revision changes are paced by the core's pacer.
//!
//! That mailbox is also why edits go to the core one at a time (`send_next`):
//! a second request would drop the first one's reply. Each edit is answered
//! once, with its own outcome. Catalog requests share the worker, and wait for
//! the edits.
//!
//! Children: `types` (flat records and enums), `lookup` (lookup replies),
//! `packs` (catalog, installed packs, download errors and dictionaries).

mod lookup;
mod packs;
#[cfg(test)]
pub(crate) mod tests;
mod types;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use verso_core::device::Waker as CoreWaker;
use verso_core::dictionary::ContextWindow;
use verso_core::dictionary::downloads::Source;
use verso_core::dictionary::languages::{all_languages, native_name};
use verso_core::dictionary::sets::{DEFAULT, Edit, Selection};
use verso_core::dictionary::worker::{Reply, Service, Worker};
use verso_core::lock::MutexExt;
use verso_core::store::Store;
use verso_update::Version;

use crate::bridge::{self, Waker};
use crate::error::MobileError;
use crate::reader::ReaderSession;

pub use types::{
    BatteryReading, DictionaryEvent, DictionaryLanguage, DictionaryManageError, DictionarySet, DictionaryWarning,
    InstalledDictionary, LookupBaseForms, LookupBlock, LookupBlockKind, LookupDictionary, LookupEntry, LookupError,
    LookupGroup, LookupMatch, LookupPreparing, LookupResult, LookupSet, LookupSpan, LookupState, PackCatalog,
    PackCategory, PackError, PackFailure, PackInfo, PackKind, PackStep, PackVariant, PackWorking, PacksSnapshot,
    SetDictionary,
};

/// The app's lazy dictionary slot, shared with the reader session so
/// `presented` can prepare dictionaries once the object exists.
pub(crate) type DictionarySlot = Arc<Mutex<Option<Arc<Dictionary>>>>;

struct ActiveLookup {
    request_id: u64,
    core_id: u64,
    query: String,
    selection: Selection,
    context: Option<ContextWindow>,
    /// The core worker's revision when it ran; another one means its session
    /// can no longer open a match, and a search still running is dropped.
    revision: u64,
    /// The last reply said that the search is over.
    complete: bool,
    /// A miss shown before the saved catalog was read, with the reply that
    /// found nothing, to show again with the hint.
    miss: Option<(LookupResult, Reply)>,
}

/// What the manage worker was asked and hasn't answered.
enum Managing {
    Catalog,
    /// Its request id and the set it is about.
    Edit(u64, String),
}

struct State {
    /// Counts lookups and edits.
    next_request: u64,
    latest_request: u64,
    active_lookup: Option<ActiveLookup>,
    /// A lookup refused before it reached the core worker.
    pending_lookup: Option<LookupResult>,
    /// The open book's set and language, read from the last presented page.
    prepared_book_set: Option<String>,
    prepared_language: Option<String>,
    dictionaries: Vec<InstalledDictionary>,
    sets: Vec<DictionarySet>,
    warnings: Vec<DictionaryWarning>,
    packs: PacksSnapshot,
    packs_revision: u64,
    last_downloads_revision: Option<u64>,
    /// [`Status::discarded`](verso_core::dictionary::downloads::Status) when
    /// the lists were last asked for.
    packs_discarded: u64,
    installed_signature: Vec<(String, String)>,
    managing: Option<Managing>,
    /// Edits waiting for their turn, by request id.
    edits: VecDeque<(u64, Edit)>,
    catalog_wanted: bool,
    /// The lists' last save failed, and that was reported.
    save_failed: bool,
    dictionaries_dirty: bool,
    /// The saved catalog and records had been read at the last snapshot.
    downloads_loaded: bool,
    /// `refresh` was called: the management page follows the snapshots.
    page_asked: bool,
}

/// The dictionary object for one [`App`](crate::App).
#[derive(uniffi::Object)]
pub struct Dictionary {
    waker: Arc<dyn Waker>,
    core_waker: CoreWaker,
    lookup: Worker,
    manage: Worker,
    downloads: Arc<verso_core::dictionary::downloads::Downloads>,
    state: Mutex<State>,
    closed: AtomicBool,
}

impl Dictionary {
    pub(crate) fn open(
        store: Store,
        app: Version,
        source: Source,
        waker: Arc<dyn Waker>,
    ) -> Result<Arc<Self>, MobileError> {
        // The object before this one may have ended with the thread.
        Service::shared(&store)
            .revive(&store)
            .map_err(|e| MobileError::Io { message: format!("starting the dictionary thread: {e}") })?;
        let downloads = store.dictionary_downloads(app, source);
        let core_waker = bridge::core_waker(waker.clone());
        let lookup = Worker::new(store.clone(), core_waker.clone());
        let manage = Worker::new(store.clone(), core_waker.clone());
        let status = downloads.status();
        let packs = packs::build_snapshot(&status, &[], &[], &[], 0);
        let state = State {
            next_request: 0,
            latest_request: 0,
            active_lookup: None,
            pending_lookup: None,
            prepared_book_set: None,
            prepared_language: None,
            dictionaries: Vec::new(),
            sets: Vec::new(),
            warnings: Vec::new(),
            packs,
            packs_revision: 0,
            last_downloads_revision: Some(status.revision),
            packs_discarded: status.discarded,
            installed_signature: packs::installed_signature(&status.installed),
            managing: None,
            edits: VecDeque::new(),
            catalog_wanted: false,
            save_failed: false,
            dictionaries_dirty: false,
            downloads_loaded: status.loaded,
            page_asked: false,
        };
        // The missing-dictionary hint needs the saved catalog.
        downloads.load_saved(&core_waker);
        Ok(Arc::new(Self {
            waker,
            core_waker,
            lookup,
            manage,
            downloads,
            state: Mutex::new(state),
            closed: AtomicBool::new(false),
        }))
    }

    /// Goes on from `closed`, the object this one replaces: its lists stay
    /// shown until the core has read them again, lookups keep the open book's
    /// set and language, and request ids go on, so that a late reply to an old
    /// request never matches a new one.
    pub(crate) fn take_over(&self, closed: &Self) {
        let old = closed.state.lock_unpoisoned();
        let mut state = self.state.lock_unpoisoned();
        state.next_request = old.next_request;
        state.prepared_book_set = old.prepared_book_set.clone();
        state.prepared_language = old.prepared_language.clone();
        state.dictionaries = old.dictionaries.clone();
        state.sets = old.sets.clone();
        state.warnings = old.warnings.clone();
        state.packs_revision = old.packs_revision + 1;
        state.packs = packs::build_snapshot(
            &self.downloads.status(),
            &state.dictionaries,
            &state.sets,
            &state.warnings,
            state.packs_revision,
        );
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Warms the indexes and word forms for the open book, called from the
    /// reader's `presented` on the dispatcher.
    pub(crate) fn prepare(&self, book_set: Option<String>, language: String) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        {
            let mut state = self.state.lock_unpoisoned();
            state.prepared_book_set = book_set.clone();
            state.prepared_language = Some(language.clone());
        }
        self.lookup.prepare(Selection { book_set, language, second_try: true });
    }

    #[cfg(test)]
    pub(crate) fn close_for_test(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }

    #[cfg(test)]
    pub(crate) fn prepared_language_for_test(&self) -> Option<String> {
        self.state.lock_unpoisoned().prepared_language.clone()
    }

    /// Queues an edit of the lists and returns its request id. `drain` hands
    /// out its outcome (`Edited` or `EditRefused`) and the lists after it.
    fn edit(&self, what: &str, edit: Edit) -> Result<u64, MobileError> {
        self.guarded(what, || {
            let mut state = self.state.lock_unpoisoned();
            state.next_request += 1;
            let request_id = state.next_request;
            state.edits.push_back((request_id, edit));
            self.send_next(&mut state);
            Ok(request_id)
        })
    }

    /// Sends the next edit once the one before it is answered, else the
    /// catalog request that waits. An edit doesn't wait for a catalog request:
    /// it takes its place, and its reply has the catalog as well.
    fn send_next(&self, state: &mut State) {
        if matches!(state.managing, Some(Managing::Edit(..))) {
            return;
        }
        if let Some((request_id, edit)) = state.edits.pop_front() {
            state.managing = Some(Managing::Edit(request_id, edit.set().to_owned()));
            self.manage.edit(edit);
        } else if state.managing.is_none() && state.catalog_wanted {
            state.catalog_wanted = false;
            state.managing = Some(Managing::Catalog);
            self.manage.catalog_in(DEFAULT, false);
        }
    }

    /// The events for a reply of the manage worker. The reply's `save_error`
    /// stays until a save works, so it is only told to the edit that ran into
    /// it, or once when no edit did.
    fn push_outcome(state: &mut State, reply: &Reply, events: &mut Vec<DictionaryEvent>) {
        let save_error = reply.save_error.as_ref().map(packs::manage_error_from_prefs);
        let mut told = std::mem::replace(&mut state.save_failed, save_error.is_some());
        if let Some(Managing::Edit(request_id, set)) = state.managing.take() {
            events.push(match &reply.change_error {
                Some(error) => {
                    DictionaryEvent::EditRefused { request_id, error: packs::manage_error_from_change(error) }
                }
                None => {
                    told = true;
                    DictionaryEvent::Edited { request_id, set, save_error: save_error.clone() }
                }
            });
        }
        if let Some(error) = save_error.filter(|_| !told) {
            events.push(DictionaryEvent::SaveFailed { error });
        }
    }

    /// Runs a lookup again in the core, keeping its request id: what changed
    /// the dictionaries since has ended it there.
    fn look_up_again(&self, active: &mut ActiveLookup) {
        let context = active.context.clone();
        active.core_id = self.lookup.lookup_context(active.query.clone(), false, active.selection.clone(), context);
        active.revision = self.lookup.revision();
        active.complete = false;
    }

    fn start_lookup(&self, text: &str, language: Option<String>, context: Option<ContextWindow>) -> u64 {
        let query = lookup::clean_query(text);
        let mut state = self.state.lock_unpoisoned();
        state.next_request += 1;
        let request_id = state.next_request;
        state.latest_request = request_id;
        state.pending_lookup = None;
        let refused = if query.is_empty() {
            Some((LookupState::NotFound, None))
        } else if query.chars().count() > lookup::MAX_QUERY_CHARS {
            Some((LookupState::Error, Some(LookupError::QueryTooLong { max_chars: lookup::MAX_QUERY_CHARS as u32 })))
        } else {
            None
        };
        if let Some((reason, error)) = refused {
            state.active_lookup = None;
            self.lookup.cancel();
            state.pending_lookup = Some(lookup::refused(request_id, &query, reason, error));
            drop(state);
            self.waker.wake();
            return request_id;
        }
        let selection = Selection {
            book_set: state.prepared_book_set.clone(),
            language: language.unwrap_or_else(|| state.prepared_language.clone().unwrap_or_default()),
            second_try: true,
        };
        let core_id = self.lookup.lookup_context(query.clone(), false, selection.clone(), context.clone());
        let revision = self.lookup.revision();
        state.active_lookup = Some(ActiveLookup {
            request_id,
            core_id,
            query,
            selection,
            context,
            revision,
            complete: false,
            miss: None,
        });
        request_id
    }

    fn guarded<T>(&self, what: &str, f: impl FnOnce() -> Result<T, MobileError>) -> Result<T, MobileError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(MobileError::Closed);
        }
        let result = bridge::call(what, f);
        if matches!(result, Err(MobileError::Panicked { .. })) {
            self.closed.store(true, Ordering::SeqCst);
        }
        result
    }
}

/// Every language a dictionary group can be for, by English name.
#[uniffi::export]
pub fn dictionary_languages() -> Vec<DictionaryLanguage> {
    all_languages()
        .map(|(code, name)| DictionaryLanguage {
            code: code.into(),
            name: name.into(),
            native_name: native_name(code).map(str::to_owned),
        })
        .collect()
}

#[uniffi::export]
impl Dictionary {
    /// Starts a lookup; its result arrives in `drain` with the returned id.
    /// A newer lookup replaces any earlier one.
    pub fn lookup(&self, text: String, book_language: Option<String>) -> Result<u64, MobileError> {
        self.guarded("Dictionary::lookup", || Ok(self.start_lookup(&text, book_language, None)))
    }

    /// Like `lookup` for the word held in `reader`, preferring a longer
    /// phrase the dictionary has around it on the page ("gave up" for "gave").
    pub fn lookup_selection(&self, text: String, reader: Arc<ReaderSession>) -> Result<u64, MobileError> {
        // A session that ended only loses the phrase, not the lookup.
        let context = reader.lookup_context().unwrap_or_default();
        self.guarded("Dictionary::lookup_selection", || Ok(self.start_lookup(&text, None, context)))
    }

    /// Shows another dictionary's definition for the latest lookup. The
    /// answer arrives in `drain` as a lookup result with the same request id.
    /// False without a lookup, as in the object after a lost one: the word must
    /// be looked up again. Does nothing for a dictionary that didn't match it.
    /// When a dictionary was toggled or a pack installed since the lookup, its
    /// session is gone: the same query runs again (keeping the request id) and
    /// the dictionary opens in the new session.
    pub fn show(&self, dictionary_id: String) -> Result<bool, MobileError> {
        self.guarded("Dictionary::show", || {
            let mut state = self.state.lock_unpoisoned();
            let revision = self.lookup.revision();
            let Some(active) = state.active_lookup.as_mut() else { return Ok(false) };
            if active.revision != revision {
                self.look_up_again(active);
            }
            self.lookup.open(&dictionary_id);
            Ok(true)
        })
    }

    /// The lookup card closed: forgets the lookup and releases its memory.
    pub fn cancel_lookup(&self) -> Result<(), MobileError> {
        self.guarded("Dictionary::cancel_lookup", || {
            let mut state = self.state.lock_unpoisoned();
            state.active_lookup = None;
            state.pending_lookup = None;
            self.lookup.cancel();
            Ok(())
        })
    }

    /// The reader session ended: cancels the lookup and frees the Hunspell
    /// dictionary, as the Kindle does when its reader closes. A later lookup
    /// loads it again.
    pub fn reader_closed(&self) -> Result<(), MobileError> {
        self.guarded("Dictionary::reader_closed", || {
            let mut state = self.state.lock_unpoisoned();
            state.active_lookup = None;
            state.pending_lookup = None;
            self.lookup.unload();
            Ok(())
        })
    }

    /// Takes every ready lookup result, edit outcome and pack/dictionary
    /// snapshot change.
    pub fn drain(&self) -> Result<Vec<DictionaryEvent>, MobileError> {
        self.guarded("Dictionary::drain", || {
            // Asked first, so that a dead thread's last replies are all in.
            let stopped = self.manage.is_stopped();
            let mut events = Vec::new();
            let mut state = self.state.lock_unpoisoned();
            if let Some(result) = state.pending_lookup.take()
                && result.request_id == state.latest_request
            {
                events.push(DictionaryEvent::Lookup { result });
            }
            if let Some(reply) = self.manage.receive() {
                let (dictionaries, sets, warnings) = packs::manage_reply_parts(&reply);
                state.dictionaries = dictionaries;
                state.sets = sets;
                state.warnings = warnings;
                state.dictionaries_dirty = true;
                Self::push_outcome(&mut state, &reply, &mut events);
            }
            if let Some(reply) = self.lookup.receive() {
                let matching = state
                    .active_lookup
                    .as_ref()
                    .filter(|active| active.core_id == reply.id)
                    .map(|active| (active.request_id, active.query.clone(), active.selection.language.clone()));
                if let Some((request_id, query, language)) = matching {
                    let mut miss = None;
                    // The lookup stays active after it completes: `show` opens
                    // another match in the same core session and answers with the
                    // same core id.
                    let reply_complete = reply.complete;
                    let mut result = lookup::result_from_reply(request_id, query, &language, &reply);
                    let missed = matches!(
                        result.state,
                        LookupState::NotFound | LookupState::NoDictionaries | LookupState::Disabled
                    );
                    if missed && result.complete {
                        let status = self.downloads.status();
                        if status.loaded {
                            result.missing_language =
                                packs::missing_language(&reply, &language, &result.query, &status);
                        } else {
                            miss = Some((result.clone(), reply));
                        }
                    }
                    if let Some(active) = state.active_lookup.as_mut() {
                        active.miss = miss;
                        active.complete = reply_complete;
                    }
                    events.push(DictionaryEvent::Lookup { result });
                }
            }
            if let Some(active) = state.active_lookup.as_mut()
                && active.miss.is_some()
            {
                let status = self.downloads.status();
                if status.loaded
                    && let Some((mut result, reply)) = active.miss.take()
                {
                    let language = &active.selection.language;
                    result.missing_language = packs::missing_language(&reply, language, &result.query, &status);
                    if result.missing_language.is_some() {
                        events.push(DictionaryEvent::Lookup { result });
                    }
                }
            }
            // Every change to the status (installed packs included) moves its
            // revision, so a quiet wake clones and rebuilds nothing.
            if state.last_downloads_revision != Some(self.downloads.revision()) || state.dictionaries_dirty {
                let status = self.downloads.status();
                let signature = packs::installed_signature(&status.installed);
                if signature != state.installed_signature {
                    state.installed_signature = signature;
                    // Reading the saved records the first time is no change.
                    state.catalog_wanted |= state.downloads_loaded;
                }
                if status.discarded != state.packs_discarded {
                    state.packs_discarded = status.discarded;
                    // Its dictionaries left every set, and nothing else changed.
                    state.catalog_wanted = true;
                }
                // Nothing to tell when the saved files were read for a lookup.
                let only_loaded = !state.downloads_loaded
                    && !state.page_asked
                    && !state.dictionaries_dirty
                    && !status.fetching
                    && status.working.is_none()
                    && status.queued.is_empty()
                    && status.failed.is_empty();
                state.downloads_loaded = status.loaded;
                state.last_downloads_revision = Some(status.revision);
                state.dictionaries_dirty = false;
                state.packs_revision += 1;
                let snapshot = packs::build_snapshot(
                    &status,
                    &state.dictionaries,
                    &state.sets,
                    &state.warnings,
                    state.packs_revision,
                );
                state.packs = snapshot.clone();
                if !only_loaded {
                    events.push(DictionaryEvent::Packs { packs: snapshot });
                }
            }
            if stopped {
                // The app opens another object, which starts the thread again.
                self.closed.store(true, Ordering::SeqCst);
                events.push(DictionaryEvent::WorkerGone);
                return Ok(events);
            }
            self.send_next(&mut state);
            let revision = self.lookup.revision();
            if let Some(active) = state.active_lookup.as_mut().filter(|a| !a.complete && a.revision != revision) {
                self.look_up_again(active);
            }
            Ok(events)
        })
    }

    /// Fetches the pack catalog (the saved one shows first, then the fresh
    /// one) and reloads installed dictionaries.
    pub fn refresh(&self) -> Result<(), MobileError> {
        self.guarded("Dictionary::refresh", || {
            self.downloads.fetch_catalog(&self.core_waker);
            let mut state = self.state.lock_unpoisoned();
            state.page_asked = true;
            state.catalog_wanted = true;
            self.send_next(&mut state);
            drop(state);
            self.waker.wake();
            Ok(())
        })
    }

    /// The latest pack and installed-dictionary snapshot without waiting.
    pub fn packs(&self) -> Result<PacksSnapshot, MobileError> {
        self.guarded("Dictionary::packs", || Ok(self.state.lock_unpoisoned().packs.clone()))
    }

    /// Installs or updates pack `id` with the phone's battery reading.
    pub fn install_pack(&self, id: String, battery: BatteryReading) -> Result<(), MobileError> {
        self.guarded("Dictionary::install_pack", || {
            self.downloads.install(&id, Some(packs::battery(battery)), &self.core_waker);
            self.waker.wake();
            Ok(())
        })
    }

    /// Stops pack `id`'s queued or running job.
    pub fn cancel_pack(&self, id: String) -> Result<(), MobileError> {
        self.guarded("Dictionary::cancel_pack", || {
            self.downloads.cancel(&id);
            self.waker.wake();
            Ok(())
        })
    }

    /// Removes installed pack `id`, keeping its files for an Undo until
    /// the next removal or a restart; the dictionaries keep their places in
    /// the sets. Undo with `undo_remove_pack`.
    pub fn remove_pack(&self, id: String) -> Result<(), MobileError> {
        self.guarded("Dictionary::remove_pack", || {
            self.downloads.set_aside(&id, &self.core_waker);
            self.waker.wake();
            Ok(())
        })
    }

    /// Puts a removed pack `id` back, files, record and place in the order
    /// included. Nothing to do once the Undo window has passed.
    pub fn undo_remove_pack(&self, id: String) -> Result<(), MobileError> {
        self.guarded("Dictionary::undo_remove_pack", || {
            self.downloads.restore(&id, &self.core_waker);
            self.waker.wake();
            Ok(())
        })
    }

    /// Deletes a removed pack's kept files in the background, after the pack's
    /// other jobs: its Undo offer went away, so the set-aside copy and its
    /// dictionaries can go. The lists follow in `drain`.
    pub fn discard_removed_pack(&self, id: String) -> Result<(), MobileError> {
        self.guarded("Dictionary::discard_removed_pack", || {
            self.downloads.discard(&id, &self.core_waker);
            Ok(())
        })
    }

    /// Turns one installed dictionary on or off in the default set. Like every
    /// edit below, it returns a request id, and `Edited` or `EditRefused`
    /// follows in `drain`.
    pub fn set_dictionary_enabled(&self, dictionary_id: String, enabled: bool) -> Result<u64, MobileError> {
        let edit = Edit::Disabled { set: DEFAULT.into(), dictionary: dictionary_id, disabled: !enabled };
        self.edit("Dictionary::set_dictionary_enabled", edit)
    }

    /// Moves one installed dictionary to `position` in the default set.
    pub fn move_dictionary(&self, dictionary_id: String, position: u32) -> Result<u64, MobileError> {
        let position = usize::try_from(position).unwrap_or(usize::MAX);
        let edit = Edit::MoveDictionary { set: DEFAULT.into(), dictionary: dictionary_id, position };
        self.edit("Dictionary::move_dictionary", edit)
    }

    /// Creates a group named `name`; `Edited` has its id. The group follows
    /// the main list's order until one of its dictionaries is moved.
    pub fn create_dictionary_set(&self, name: String) -> Result<u64, MobileError> {
        let id = format!(
            "set-{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
        );
        self.edit("Dictionary::create_dictionary_set", Edit::CreateFollowing { id, name })
    }

    /// Renames group `id`.
    pub fn rename_dictionary_set(&self, id: String, name: String) -> Result<u64, MobileError> {
        self.edit("Dictionary::rename_dictionary_set", Edit::Rename { set: id, name })
    }

    /// Deletes group `id`; the main list can't be deleted.
    pub fn delete_dictionary_set(&self, id: String) -> Result<u64, MobileError> {
        self.edit("Dictionary::delete_dictionary_set", Edit::Delete { set: id })
    }

    /// Adds or removes one of the languages group `id` is for. Adding takes it
    /// from any group that had it.
    pub fn set_dictionary_set_language(&self, id: String, language: String, chosen: bool) -> Result<u64, MobileError> {
        self.edit("Dictionary::set_dictionary_set_language", Edit::Language { set: id, language, chosen })
    }

    /// Includes or excludes one dictionary in a group; excluding keeps its
    /// place in the group's order.
    pub fn set_group_dictionary_enabled(
        &self,
        set: String,
        dictionary_id: String,
        enabled: bool,
    ) -> Result<u64, MobileError> {
        let edit = Edit::Disabled { set, dictionary: dictionary_id, disabled: !enabled };
        self.edit("Dictionary::set_group_dictionary_enabled", edit)
    }

    /// Moves one dictionary inside a group; the group keeps its own order
    /// from then on instead of following the main list.
    pub fn move_group_dictionary(&self, set: String, dictionary_id: String, position: u32) -> Result<u64, MobileError> {
        let position = usize::try_from(position).unwrap_or(usize::MAX);
        self.edit(
            "Dictionary::move_group_dictionary",
            Edit::MoveDictionary { set, dictionary: dictionary_id, position },
        )
    }

    /// The group follows the main list's order again.
    pub fn reset_dictionary_set_order(&self, set: String) -> Result<u64, MobileError> {
        self.edit("Dictionary::reset_dictionary_set_order", Edit::InheritOrder { set })
    }
}
