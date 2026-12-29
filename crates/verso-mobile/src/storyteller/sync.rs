//! Bridges `verso_core::storyteller::sync::SyncService` to `Storyteller`,
//! `ReaderSession`, and `AudioSession` without letting one consumer's `drain`
//! steal events meant for another.

use std::sync::{Arc, Mutex, OnceLock};

use verso_core::lock::MutexExt;
use verso_core::network::Network;
use verso_core::store::Store;
use verso_core::storyteller::client::Login;
use verso_core::storyteller::sync::{
    OpenBookSync, StorytellerPosition, SyncCredentials, SyncEvent as CoreSyncEvent, SyncJob as CoreSyncJob,
    SyncOffer as CoreSyncOffer, SyncService, SyncStatus as CoreSyncStatus,
};

use crate::app::PhoneNetwork;
use crate::bridge::{self, Waker, dirty};
use crate::credentials::SecretStore;
use crate::settings::SavedSettings;

const MAX_HUB_EVENTS: usize = 64;

#[derive(Default)]
struct HubState {
    storyteller_events: Vec<CoreSyncEvent>,
    reader_offers: Vec<CoreSyncEvent>,
    audio_offers: Vec<CoreSyncEvent>,
    open_reader: Option<OpenBookSync>,
    open_audio: Option<OpenBookSync>,
    sign_out_epoch: u64,
}

fn push_bounded(queue: &mut Vec<CoreSyncEvent>, event: CoreSyncEvent) {
    if queue.len() >= MAX_HUB_EVENTS {
        if let Some(pos) = queue.iter().position(|e| !matches!(e, CoreSyncEvent::SyncNowDone { .. })) {
            queue.remove(pos);
        } else if !matches!(event, CoreSyncEvent::SyncNowDone { .. }) {
            return;
        }
    }
    queue.push(event);
}

/// Shared handle to `verso-storyteller-sync` held by `App`, `Storyteller`,
/// `ReaderSession`, and `AudioSession`.
pub(crate) struct StorytellerSyncHub {
    service: Arc<SyncService>,
    state: Mutex<HubState>,
    waker: Arc<dyn Waker>,
}

impl StorytellerSyncHub {
    pub(crate) fn new(
        store: &Store,
        network: Arc<PhoneNetwork>,
        waker: Arc<dyn Waker>,
        settings: Arc<SavedSettings>,
        secrets: Arc<OnceLock<Arc<SecretStore>>>,
    ) -> Arc<Self> {
        let credentials = Box::new(move || {
            let secrets = secrets.get()?;
            if !secrets.is_known() {
                return None;
            }
            let saved_settings = settings.get();
            let saved = secrets.get().storyteller;
            if saved.token.is_empty() || saved.address != saved_settings.storyteller_address {
                return None;
            }
            Some(SyncCredentials {
                login: Login { address: saved.address, token: saved.token },
                server_id: saved.server_id,
                enabled: saved_settings.storyteller_sync,
            })
        });
        let net: Arc<dyn Network> = network;
        let service =
            SyncService::new(store, net, bridge::core_waker(waker.clone(), dirty::STORYTELLER_SYNC), credentials);
        Arc::new(Self { service, state: Mutex::default(), waker })
    }

    pub(crate) fn send(&self, job: CoreSyncJob) -> bool {
        self.service.send(job)
    }

    pub(crate) fn initial_timestamp(&self, book_id: &str, last_read: u64) -> u64 {
        last_read.saturating_mul(1000).max(self.service.high_water(book_id))
    }

    pub(crate) fn moved_at(&self, book_id: &str, previous: u64, unix: u64) -> u64 {
        self.service.moved_at(book_id, previous, unix)
    }

    pub(crate) fn status(&self) -> CoreSyncStatus {
        self.service.status()
    }

    pub(crate) fn offers(&self) -> Vec<CoreSyncOffer> {
        self.service.offers()
    }

    fn pump_locked(&self, state: &mut HubState) {
        for event in self.service.take_events() {
            match event {
                CoreSyncEvent::Offer { ref book_id, .. } => {
                    let reader_owns_book = state.open_reader.as_ref().is_some_and(|r| r.book_id == *book_id);
                    if state.open_reader.is_some() {
                        push_bounded(&mut state.reader_offers, event.clone());
                    }
                    if state.open_audio.is_some() && !reader_owns_book {
                        push_bounded(&mut state.audio_offers, event);
                    }
                }
                CoreSyncEvent::SyncNowDone { .. } | CoreSyncEvent::AuthPaused => {
                    push_bounded(&mut state.storyteller_events, event);
                }
            }
        }
    }

    pub(crate) fn take_storyteller_events(&self) -> Vec<CoreSyncEvent> {
        let mut state = self.state.lock_unpoisoned();
        self.pump_locked(&mut state);
        std::mem::take(&mut state.storyteller_events)
    }

    pub(crate) fn take_reader_offers(&self) -> Vec<CoreSyncEvent> {
        let mut state = self.state.lock_unpoisoned();
        self.pump_locked(&mut state);
        std::mem::take(&mut state.reader_offers)
    }

    pub(crate) fn take_audio_offers(&self) -> Vec<CoreSyncEvent> {
        let mut state = self.state.lock_unpoisoned();
        self.pump_locked(&mut state);
        std::mem::take(&mut state.audio_offers)
    }

    pub(crate) fn sign_out(&self) {
        {
            let mut state = self.state.lock_unpoisoned();
            state.sign_out_epoch = state.sign_out_epoch.wrapping_add(1);
            state.reader_offers.clear();
            state.audio_offers.clear();
        }
        let _ = self.service.send(CoreSyncJob::SignOut);
        // The sessions compare the epoch in their drains.
        self.waker.wake(dirty::STORYTELLER_SYNC);
    }

    pub(crate) fn sign_out_epoch(&self) -> u64 {
        self.state.lock_unpoisoned().sign_out_epoch
    }

    pub(crate) fn set_open_reader(&self, open: Option<OpenBookSync>) {
        let mut state = self.state.lock_unpoisoned();
        if let Some(ref open) = open {
            if state.open_audio.as_ref().is_some_and(|a| a.book_id == open.book_id) {
                state
                    .audio_offers
                    .retain(|e| !matches!(e, CoreSyncEvent::Offer { book_id, .. } if book_id == &open.book_id));
            }
        } else {
            state.reader_offers.clear();
        }
        state.open_reader = open;
        drop(state);
        // The player gives up or takes back offers of the reader's book.
        self.waker.wake(dirty::AUDIO);
    }

    pub(crate) fn reader_owns(&self, book_id: &str) -> bool {
        self.state.lock_unpoisoned().open_reader.as_ref().is_some_and(|r| r.book_id == book_id)
    }

    pub(crate) fn update_reader_position(&self, book_id: &str, position: StorytellerPosition) {
        let mut state = self.state.lock_unpoisoned();
        if let Some(open) = &mut state.open_reader
            && open.book_id == book_id
        {
            open.local = Some(position);
        }
    }

    pub(crate) fn set_open_audio(&self, open: Option<OpenBookSync>) {
        let mut state = self.state.lock_unpoisoned();
        if open.is_none() {
            state.audio_offers.clear();
        }
        state.open_audio = open;
    }

    pub(crate) fn update_audio_position(&self, book_id: &str, position: StorytellerPosition) {
        let mut state = self.state.lock_unpoisoned();
        if let Some(open) = &mut state.open_audio
            && open.book_id == book_id
        {
            open.local = Some(position);
        }
    }

    pub(crate) fn forget_audio_position(&self, book_id: &str) {
        let mut state = self.state.lock_unpoisoned();
        if let Some(open) = &mut state.open_audio
            && open.book_id == book_id
        {
            open.local = None;
        }
    }

    pub(crate) fn open_book(&self) -> Option<OpenBookSync> {
        let state = self.state.lock_unpoisoned();
        state.open_reader.clone().or_else(|| state.open_audio.clone())
    }
}
