//! Saving as the reader goes and when it stops, as the Kindle's
//! `Reader::after_present` and its sleep and close do. A page enters the
//! position writer only through `presented`, or `presented_place` in
//! Continuous; a save owed again for the page
//! it took last (`save_pending`) goes out with the next flush.
//!
//! Dictionary preparation and progress sync's presented hook (`sync`) join
//! here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use verso_core::annotations::worker::Command as AnnotationCommand;
use verso_core::reader::speed::Turn;
use verso_core::reader::step_between;
use verso_core::stats::tracker::{Moment, PageMark};

use super::open::{Job, Note, bridge_waker};
use super::types::ReaderEvent;
use super::{Phase, Session};
use crate::bridge::{self, Bridge, dirty};
use crate::turns::Notice;
use verso_core::document::thread::{Command, Page, PageTextRequest};
use verso_core::lock::MutexExt;
use verso_core::store::audio::ReadaloudMode;
use verso_core::sync::service::Trigger;

/// Answers a background flush when every pending writer has dropped its handle,
/// so that it is answered even when a worker thread died before finishing.
pub(super) struct FlushAck {
    bridge: Arc<Bridge<Note>>,
    request_id: u64,
    position_saved: AtomicBool,
    annotations_saved: AtomicBool,
}

impl FlushAck {
    fn new(bridge: Arc<Bridge<Note>>, request_id: u64, needs_position: bool, needs_annotations: bool) -> Arc<Self> {
        Arc::new(Self {
            bridge,
            request_id,
            position_saved: AtomicBool::new(!needs_position),
            annotations_saved: AtomicBool::new(!needs_annotations),
        })
    }

    fn position_written(&self) {
        self.position_saved.store(true, Ordering::SeqCst);
    }

    pub(super) fn annotations_written(&self) {
        self.annotations_saved.store(true, Ordering::SeqCst);
    }
}

impl Drop for FlushAck {
    fn drop(&mut self) {
        let saved = self.position_saved.load(Ordering::SeqCst) && self.annotations_saved.load(Ordering::SeqCst);
        self.bridge.post_always(Note::Flushed { request_id: self.request_id, saved });
    }
}

impl Session {
    /// The page reached the screen. In Continuous only a place counts
    /// (`presented_place`).
    pub(super) fn presented(&mut self, generation: u64, number: usize, part: usize, at: Moment) -> bool {
        !self.is_fixed_continuous() && self.page_presented(generation, number, part, true, at)
    }

    /// `settled`: the page stays there, rather than passing by in a scroll.
    pub(super) fn page_presented(
        &mut self,
        generation: u64,
        number: usize,
        part: usize,
        settled: bool,
        at: Moment,
    ) -> bool {
        if self.phase != Phase::Open || generation != self.cache.generation {
            return false;
        }
        let continuous = self.is_fixed_continuous();
        let last = self.hidden.last_main_page(self.pages);
        let mut moved_on = false;
        // Whether a turn led to the page.
        let mut turned = false;
        // Read again, once the beginning is on the screen.
        let reread = self.reread_start && number <= self.hidden.main_page(0, self.pages);
        let place = |p: &Page| (p.number, p.part) == (number, part);
        let relaid = self.fixed && self.shown.as_ref().is_some_and(|p| p.generation != generation && place(p));
        let again = self.shown.as_ref().is_some_and(|p| (p.generation, p.number, p.part) == (generation, number, part));
        if !again {
            // Gone from the cache: newer turns have already passed it. A
            // Continuous page is drawn in an area, not kept there.
            let Some(page) = (if continuous {
                Some(self.continuous_shown_page(generation, number))
            } else {
                self.cache.get(number, part)
            }) else {
                return false;
            };
            if !self.selection.has_pending_restore() && !self.selection.has_pending_turn() {
                self.clear_selection_state();
            }
            // Quick turns can skip presenting a page, which `step_between` reads
            // as a jump; for the return history they are still turns. A
            // Continuous scroll or step sets `stepping`; a jump's landing
            // doesn't, and is no turn.
            turned = self.stepping;
            let stepped = self.stepping && self.shown.as_ref().is_some_and(|from| from.generation == generation);
            let turn = match self.shown.as_deref() {
                Some(from) if stepped => step_between(from, &page),
                _ => Turn::Jump,
            };
            if self.target == (page.number, page.part) {
                self.stepping = false;
            }
            self.stats_turn = turn;
            // A page the target has left by now isn't the one turned to.
            let forward = self.target == (page.number, page.part) && std::mem::take(&mut self.forward);
            if !reread {
                // Past the last counted page only a jump leads: turns there read
                // the notes, and don't finish the book or start a re-read.
                self.status.turned(forward && !self.fixed && page.number <= last);
            }
            moved_on = self.shown.as_ref().is_some_and(|from| from.number < page.number);
            // Narration sets its own pace.
            if let Some(sample) = self.sampler.shown(at.mono, page.offset, turn).filter(|_| !self.narrating) {
                self.speed.add(sample);
                self.global_speed.add(sample);
                self.unsaved_seed = true;
            }
            if self.shown.is_none() && self.language.needs_detection() {
                self.language.start(self.book.path.clone(), bridge_waker(&self.bridge));
            }
            // The same place in a new layout isn't read yet either.
            if self.shown.is_some() && self.anchor_held != Some((generation, number, part)) {
                self.narration.awaiting_heard = false;
            }
            self.shown = Some(page);
            self.save_pending = true;
            self.history_presented(stepped);
        } else if continuous {
            self.save_pending |= self.fixed_state.offset_dirty(self.continuous.presented_offset());
        } else if let Some(page) = self.cache.get(number, part) {
            // The same page drawn again (contrast or annotations): keep the
            // latest pixels while still counting it as the same reading page.
            self.shown = Some(page);
        }
        if reread {
            self.reread_start = false;
            self.status.reread();
        }
        // The page shown before it counts too once the reader turned back to it.
        if !again || self.target.0 == number {
            self.drop_missed_adjustment(number);
        }
        self.apply_search_hit_mark();
        self.restore_pending_selection();
        self.seed_pending_adjustment();
        self.finish_pending_selection_turn();
        self.save(at);
        // A fixed page normally decides its status by its own steps; the page
        // shown after Read again starts the re-read like any other.
        let status = if self.fixed && !reread {
            self.fixed_presented(moved_on, last, at.unix)
        } else {
            self.status.presented(self.shown.as_deref(), last, &self.book.id, at.unix)
        };
        self.change_status(status);
        self.track(at);
        self.prepare_dictionary();
        if settled {
            self.request_page_text();
        }
        self.sync_presented(!again, turned, relaid, at);
        true
    }

    /// Asks `verso-book` for the displayed page's extractable text in logical
    /// reading order whenever `(generation, page, part)` changes.
    pub(super) fn request_page_text(&mut self) {
        let Some(shown) = &self.shown else { return };
        if shown.generation != self.cache.generation {
            return;
        }
        let key = (shown.generation, shown.number, shown.part);
        if self.page_text_sent == Some(key) {
            return;
        }
        self.page_text_request += 1;
        self.page_text_sent = Some(key);
        let request = PageTextRequest {
            id: self.page_text_request,
            generation: shown.generation,
            page: shown.number,
            part: shown.part,
        };
        self.thread.send(Command::PageText(request));
    }

    /// Chooses this book's dictionary group, or None to let its language
    /// decide, saves it through the position FIFO and prepares it for the
    /// next lookup; false when the book is closed or the choice is already
    /// the one.
    pub(super) fn set_dictionary_set(&mut self, set: Option<String>) -> bool {
        if self.phase != Phase::Open || self.dictionary_set == set {
            return false;
        }
        self.dictionary_set = set.clone();
        if let Some(writer) = &self.writer {
            writer.save_choice_queued(verso_core::store::position::Choice::DictionarySet(set));
        }
        self.prepare_dictionary();
        true
    }

    /// This book's dictionary group; None follows the book's language.
    pub(super) fn dictionary_set(&self) -> Option<String> {
        self.dictionary_set.clone()
    }

    /// Prepares the indexes and word forms for the open book once the app's
    /// dictionary object exists; a new language or book prepares again.
    pub(super) fn prepare_dictionary(&mut self) {
        if self.fixed {
            return;
        }
        let Some(dictionary) = self.dictionary.lock_unpoisoned().clone() else { return };
        let language = self.language.resolve();
        if let Some((set, prepared, owner)) = &self.prepared_dictionary
            && *set == self.dictionary_set
            && *prepared == language
            && std::ptr::eq(owner.as_ptr(), Arc::as_ptr(&dictionary))
        {
            return;
        }
        let owner = Arc::downgrade(&dictionary);
        dictionary.prepare(self.dictionary_set.clone(), language.clone());
        self.prepared_dictionary = Some((self.dictionary_set.clone(), language, owner));
    }

    /// Queues the page shown last, when a save of it is owed.
    fn save(&mut self, at: Moment) {
        let (Some(page), Some(writer)) = (&self.shown, &self.writer) else { return };
        // Its progress can only be worked out in its own layout.
        if !self.save_pending || self.narration.awaiting_heard || page.generation != self.cache.generation {
            return;
        }
        let pruned = self.sections_pruned.then(|| self.hidden_sections.clone());
        let text = self.text.as_deref();
        let mut place = verso_core::reader::presented(page, &self.hidden, text, pruned, self.speed, at.unix);
        let saved_offset = self.is_fixed_continuous().then(|| self.continuous.presented_offset()).flatten();
        place.fixed_offset = saved_offset;
        // Right before the page, whose save then takes the progress back.
        if self.narration.available {
            writer.mode(ReadaloudMode::Read);
        }
        match writer.save(place) {
            Ok(()) => {
                self.save_pending = false;
                self.sections_pruned = false;
                self.fixed_state.mark_offset_saved(saved_offset);
            }
            Err(e) => self.events.push(ReaderEvent::SaveFailed { detail: format!("{e:#}") }),
        }
    }

    /// Times the page for the statistics: the bare page reads on, anything
    /// over it pauses, as does narration. Writes a checkpoint when one is due.
    fn track(&mut self, at: Moment) {
        self.time_page(at);
        if self.stats.checkpoint_due(at.mono)
            && let Some(writer) = &self.writer
        {
            writer.stats(self.stats.take(at.mono));
        }
    }

    fn time_page(&mut self, at: Moment) {
        match &self.shown {
            Some(page) if !self.covered && !self.background && !self.narrating => {
                let mark = PageMark {
                    generation: page.generation,
                    number: page.number,
                    part: page.part,
                    offset: page.offset,
                    pages: u64::from(self.columns),
                };
                self.stats.show(at, mark, self.stats_turn);
            }
            _ => self.stats.pause(at),
        }
    }

    pub(super) fn set_covered(&mut self, covered: bool, at: Moment) {
        if covered && !self.covered && self.sync.since.is_some() {
            self.sync_touched();
        }
        self.covered = covered;
        // The page's time is no longer one whole reading of it.
        self.sampler.reset();
        self.track(at);
    }

    /// Everything still owed goes to the writer: background and close.
    fn settle(&mut self, at: Moment) {
        self.sampler.reset();
        self.stats.stop(at);
        let sittings = self.stats.take(at.mono);
        self.save(at);
        let Some(writer) = &self.writer else { return };
        if !sittings.is_empty() {
            writer.stats(sittings);
        }
        if self.unsaved_seed && self.global_speed.value().is_some() {
            writer.seed(self.global_speed);
            self.unsaved_seed = false;
        }
    }

    pub(super) fn leave(&mut self, request_id: u64, at: Moment) {
        // Tried text settings are laid out in full before the app leaves, as
        // at sleep on the Kindle: a preview is no place to save from.
        self.end_preview();
        self.background = true;
        self.settle(at);
        self.sync_leaves(Trigger::Sleep);
        let has_writer = self.writer.is_some();
        let has_annotations = self.annotations.service.is_some();
        if !has_writer && !has_annotations {
            if self.phase == Phase::Ended && !self.closed {
                // The close is still writing: its result answers this too.
                self.flushes_at_close.push(request_id);
            } else {
                // Nothing is open, so nothing waits to be saved.
                self.events.push(ReaderEvent::Flushed { request_id, saved: true });
            }
            return;
        }
        let ack = FlushAck::new(self.bridge.clone(), request_id, has_writer, has_annotations);
        if let Some(writer) = &self.writer {
            let pos_ack = ack.clone();
            // A dead position thread drops the acknowledgement, which then says
            // that nothing was saved.
            let _ = writer.flush_then(move |result| match result {
                Ok(()) => pos_ack.position_written(),
                Err(e) => log::error!("saving in the background: {e:#}"),
            });
        }
        if let Some(annotations) = &self.annotations.service {
            let (tx, rx) = mpsc::channel();
            annotations.send(AnnotationCommand::Flush(tx));
            let changed = self.annotations.changed || self.annotations.saved;
            let _ = self.jobs.send(Job::FlushAnnotations { rx, ack: ack.clone(), changed });
        }
    }

    /// `returned`: the app itself came back to the front, rather than the page
    /// after a flush asked for in it.
    pub(super) fn resume(&mut self, returned: bool, at: Moment) {
        self.background = false;
        self.sync.away = false;
        // After a rotation the new layout's page is presented itself.
        if self.shown.as_ref().is_some_and(|page| page.generation == self.cache.generation) {
            self.track(at);
        }
        if returned && self.phase == Phase::Open {
            self.sync_returned(at);
        }
    }

    /// Failed and recovered saves, and what the book's player did, since the
    /// last call.
    pub(super) fn receive_notices(&mut self) {
        let Some(writer) = &self.writer else { return };
        for notice in writer.drain() {
            match notice {
                Notice::Save(Ok(())) => self.events.push(ReaderEvent::SaveRecovered),
                Notice::Save(Err(detail)) => self.events.push(ReaderEvent::SaveFailed { detail }),
                Notice::Status(status) => self.status.follow(status),
                Notice::Narrating(on, at) => {
                    self.narrating = on;
                    self.sampler.reset();
                    self.time_page(at);
                }
            }
        }
    }

    /// Closes the book, however the session ends; `Closed` follows from the
    /// session's thread once everything is written. Only the first call does
    /// anything.
    pub(super) fn end(&mut self, at: Moment) {
        if self.phase == Phase::Ended {
            return;
        }
        self.reset_search_for_close();
        self.cancel_pending_link();
        self.cancel_pending_image();
        self.clear_selection_state();
        let _ = bridge::call("the place at the end", || {
            if let Some(spot) = self.spot() {
                self.places.left_reading(&self.book.id, spot, at.unix);
            }
            Ok(())
        });
        // Whatever panics here (the last page again, after a panic brought the
        // session to its end), the book is let go and `Closed` comes.
        let settled = bridge::call("saving at the end", || {
            self.settle(at);
            self.sync_leaves(Trigger::Close);
            Ok(())
        });
        self.unsettled = settled.is_err();
        if self.phase == Phase::Open {
            self.send(Command::Close);
        } else if let Some(hold) = &self.hold {
            // Nothing was written, and `Job::Load` may still wait for its turn.
            hold.claim.cancel();
        }
        self.phase = Phase::Ended;
        // Notes' held edits and the book's player go on without the reader.
        self.bridge.wake_others(dirty::ALL);
        self.preview.clear();
        self.stop.store(true, Ordering::Relaxed);
        // Close can't wait behind the hash of a large book that isn't in the index.
        self.annotations.stop_loading();
        // The pages go before the book thread trims the heap.
        self.shown = None;
        self.cache.reset(self.cache.generation);
        self.fixed_state.clear_for_layout(true);
        self.continuous.clear_for_layout();
        let annotations_changed =
            std::mem::take(&mut self.annotations.changed) | std::mem::take(&mut self.annotations.saved);
        let job = Job::Close {
            writer: self.writer.take(),
            annotations: self.annotations.service.take().map(Box::new),
            annotations_changed,
            hold: self.hold.take(),
        };
        if self.jobs.send(job).is_err() {
            // The session's thread is gone: dropping the job saved and let go.
            self.closed(false);
        }
    }

    /// Everything is written, or failed: answers what waited for it, once.
    pub(super) fn closed(&mut self, saved: bool) {
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        let saved = saved && !self.unsettled;
        let waiting = std::mem::take(&mut self.flushes_at_close);
        self.events.extend(waiting.into_iter().map(|request_id| ReaderEvent::Flushed { request_id, saved }));
        self.events.push(ReaderEvent::Closed { saved });
    }
}
