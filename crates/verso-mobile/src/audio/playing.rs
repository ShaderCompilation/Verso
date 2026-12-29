//! Saving while listening: places, the reading status, the time listened, the
//! speed, and flushes.
//!
//! Home and the library show a book's new place after its first one, a pause,
//! the end, `flush` and the close, not after each checkpoint or jump.

use std::time::Duration;

use verso_core::reader::status::Played;
use verso_core::stats::tracker::Moment;
use verso_core::store::audio::{AudioPlace, AudioPosition, ReadaloudMode, SPEEDS, near_start};
use verso_core::store::position::Status;

use super::bookmarks::Reply;
use super::open::{Note, named};
use super::{AudioEvent, Phase, SAVE_EARLY, SAVE_EVERY, Session};
use crate::library::AudioKind;
use crate::reader::FinishUndo;
use crate::turns::Notice;

/// How far from a track's end still counts as its end, in milliseconds.
const END_SLACK: u64 = 2_000;

/// A place as the player says it, brought within the book.
#[derive(Clone, Copy)]
struct Heard {
    track: usize,
    position_ms: u64,
    duration_ms: u64,
}

impl Session {
    /// None without tracks, and while the book isn't open.
    fn at(&self, track: u32, position_ms: u64, duration_ms: u64) -> Option<Heard> {
        let last = self.tracks.len().checked_sub(1).filter(|_| self.phase == Phase::Open)?;
        if track as usize > last {
            // As `AudioPlace::find` does with a track that is gone.
            return Some(Heard { track: last, position_ms: 0, duration_ms: 0 });
        }
        let end = if duration_ms == 0 { u64::MAX } else { duration_ms };
        Some(Heard { track: track as usize, position_ms: position_ms.min(end), duration_ms })
    }

    pub(super) fn place(&self, track: u32, position_ms: u64) -> Option<AudioPlace> {
        let Heard { track, position_ms, .. } = self.at(track, position_ms, 0)?;
        Some(AudioPlace { track_index: track as u32, track: self.tracks[track].name.clone(), position_ms })
    }

    /// The book is at this place, heard or not.
    fn arrive(&mut self, at: Heard) {
        self.here = (at.track, at.position_ms);
        if let Some(length) = self.lengths.get_mut(at.track).filter(|length| **length == 0) {
            *length = at.duration_ms;
        }
    }

    fn hear(&mut self, at: Heard, now: u64) {
        self.arrive(at);
        self.last_heard = (at.track, at.position_ms);
        self.heard = Some(AudioPosition::new(&named(&self.tracks), at.track, at.position_ms, at.duration_ms, now));
    }

    /// The speed it plays at.
    fn speed(&self) -> f32 {
        let speed = self.speed.unwrap_or_else(|| self.settings.get().playback_speed);
        speed.clamp(*SPEEDS.start(), *SPEEDS.end())
    }

    /// How long the audio from the last place heard to `to` takes at the
    /// speed it had, the slowest of several. None when it went back or a
    /// length between them is unknown. Before `hear(to)`.
    fn heard_since(&mut self, to: Heard) -> Option<Duration> {
        let speed = self.speed();
        let speed = std::mem::replace(&mut self.slowest, speed).min(speed);
        let (track, ms) = self.last_heard;
        let ms = if track == to.track {
            to.position_ms.checked_sub(ms)?
        } else {
            let between = self.lengths.get(track..to.track)?;
            if between.contains(&0) {
                return None;
            }
            // The files say the lengths, however wrong.
            let between = between.iter().fold(0u64, |sum, &length| sum.saturating_add(length));
            between.saturating_sub(ms).saturating_add(to.position_ms)
        };
        Some(Duration::from_millis((ms as f64 / f64::from(speed)) as u64))
    }

    pub(super) fn playing(&mut self, track: u32, position_ms: u64, duration_ms: u64, now: Moment) {
        let Some(heard) = self.at(track, position_ms, duration_ms) else { return };
        // Sent before the end, or with it, and only here now.
        if self.ended && self.at_end((heard.track, heard.position_ms), self.last_heard.1) {
            return;
        }
        self.ended = false;
        self.follow_record(now);
        if self.phase != Phase::Open {
            return;
        }
        if !self.playing {
            self.status.audio_started();
            if let Some(writer) = &self.writer {
                writer.narrating(true, now);
            }
        }
        let listened = self.heard_since(heard);
        let clock = now.with_sleep();
        self.stats.play(clock, listened);
        self.playing = true;
        self.hear(heard, now.unix);
        self.storyteller_moved(now);
        let due = self.last_save.is_none_or(|(when, track)| {
            track as usize != heard.track || clock.mono.saturating_duration_since(when) + SAVE_EARLY >= SAVE_EVERY
        });
        if due {
            self.save(now);
        }
        if std::mem::replace(&mut self.went_on, true) {
            let near = self.status.finished()
                && near_start(&named(&self.tracks), heard.track, heard.position_ms, heard.duration_ms);
            let how = if near { Played::NearStart } else { Played::On };
            let status = self.status.played(how, &self.book.id, now.unix);
            self.change_status(status);
        }
        if self.stats.checkpoint_due(clock.mono) {
            self.write_stats(now);
        }
    }

    pub(super) fn paused(&mut self, request_id: u64, track: u32, position_ms: u64, duration_ms: u64, now: Moment) {
        let mut listened = None;
        if let Some(heard) = self.at(track, position_ms, duration_ms)
            && self.playing
        {
            listened = self.heard_since(heard);
            self.hear(heard, now.unix);
        }
        self.stopped(now, listened);
        self.storyteller_push_or_flush(false, now);
        self.flush(request_id, true);
    }

    pub(super) fn seeked(&mut self, request_id: u64, track: u32, position_ms: u64, duration_ms: u64, now: Moment) {
        self.went_on = false;
        self.ended = false;
        if let Some(at) = self.at(track, position_ms, duration_ms) {
            if self.playing {
                // Where it jumped from isn't told, only where to.
                self.stats.play(now.with_sleep(), None);
            }
            self.arrive(at);
            if self.started {
                self.hear(at, now.unix);
                self.storyteller_seeked(at.track, at.position_ms, now);
                self.save(now);
            }
        }
        self.flush(request_id, false);
    }

    /// Whether a place is the end of the last track, `length` long (0 when unknown).
    fn at_end(&self, (track, ms): (usize, u64), length: u64) -> bool {
        track + 1 == self.tracks.len() && length > 0 && ms > 0 && ms.saturating_add(END_SLACK) >= length
    }

    pub(super) fn ended(&mut self, request_id: u64, duration_ms: u64, now: Moment) {
        let last = self.tracks.len().saturating_sub(1);
        let known = self.tracks.get(last).map_or(0, |track| track.duration_ms);
        let length = if duration_ms > 0 { duration_ms } else { known };
        // The player may report the stop, or the jump, before the end.
        let stopped_there = self.started && !self.ended && self.at_end(self.last_heard, length);
        if self.phase == Phase::Open && (self.playing || stopped_there) {
            let position_ms = match self.last_heard {
                _ if length > 0 => length,
                (track, ms) if track == last => ms,
                _ => 0,
            };
            let end = Heard { track: last, position_ms, duration_ms: length };
            let listened = if length > 0 { self.heard_since(end) } else { None };
            self.hear(end, now.unix);
            if let Some(heard) = &mut self.heard {
                heard.progress = 10_000;
            }
            self.stopped(now, listened);
            self.ended = true;
            let status = self.status.played(Played::Out, &self.book.id, now.unix);
            self.change_status(status);
        }
        self.storyteller_push_or_flush(false, now);
        self.flush(request_id, true);
    }

    pub(super) fn flush_now(&mut self, request_id: u64, now: Moment) {
        if self.playing {
            self.stats.play(now.with_sleep(), None);
        }
        self.save(now);
        self.write_stats(now);
        self.storyteller_push_or_flush(false, now);
        self.flush(request_id, true);
    }

    /// Everything still owed goes to the writer, at the end.
    pub(super) fn settle(&mut self, now: Moment) {
        self.stats.stop(now.with_sleep());
        self.stopped(now, None);
    }

    /// `listened` as `heard_since` says for the place it stopped at.
    fn stopped(&mut self, now: Moment, listened: Option<Duration>) {
        if std::mem::take(&mut self.playing)
            && let Some(writer) = &self.writer
        {
            writer.narrating(false, now);
        }
        self.went_on = false;
        self.stats.pause(now.with_sleep(), listened);
        self.save(now);
        self.write_stats(now);
    }

    /// Queues the place heard last, when it isn't yet.
    fn save(&mut self, now: Moment) {
        let (Some(heard), Some(writer)) = (self.heard.take(), &self.writer) else { return };
        let first = self.last_save.is_none();
        if first {
            // Again, as other books may have opened since this one did.
            self.store.select_home_book(&self.book);
        }
        if self.kind == AudioKind::Readaloud {
            writer.mode(ReadaloudMode::Listen);
        }
        self.started = true;
        self.last_save = Some((now.with_sleep().mono, heard.place.track_index));
        if writer.save_audio(heard).is_err() {
            return self.lost();
        }
        if first && self.phase == Phase::Open {
            self.reselect_home();
        }
    }

    /// Home picks its books again once everything queued is written: a new
    /// book or status can bring in others.
    fn reselect_home(&self) {
        let Some(writer) = &self.writer else { return };
        let library = self.library.clone();
        let _ = writer.flush_then(move |_| {
            if let Some(library) = library.upgrade() {
                let _ = library.reload_home();
            }
        });
    }

    fn write_stats(&mut self, now: Moment) {
        let sittings = self.stats.take(now.with_sleep().mono);
        if let Some(writer) = &self.writer
            && !sittings.is_empty()
        {
            writer.stats(sittings);
        }
    }

    /// Answers `request_id` once everything queued is written; `home` shows it
    /// there too.
    fn flush(&mut self, request_id: u64, home: bool) {
        let Some(writer) = &self.writer else {
            match (self.phase, self.closed) {
                // The close is still writing: its result answers this too.
                (Phase::Ended, None) => self.flushes_at_close.push(request_id),
                // Nothing was heard yet, or the close has said.
                (_, saved) => {
                    self.events.push(AudioEvent::Flushed { request_id, saved: saved.unwrap_or(true) });
                }
            }
            return;
        };
        let answer = move |saved| Note::Event(AudioEvent::Flushed { request_id, saved });
        let reply = Reply::new(&self.bridge, answer(false));
        let library = home.then(|| self.library.clone());
        let removal = self.removal.clone();
        let queued = writer.flush_then(move |result| {
            // The writer drops what comes for a deleted book.
            let saved = result.is_ok() && !removal.happened();
            if let Err(e) = &result {
                log::error!("saving the audio place: {e:#}");
            } else if let Some(library) = library.and_then(|library| library.upgrade()) {
                library.show_home();
            }
            reply.answer(answer(saved));
        });
        if queued.is_err() {
            self.lost();
        }
    }

    /// Failed and recovered saves, and the reader's status changes, since the
    /// last call.
    pub(super) fn receive_notices(&mut self) {
        let Some(writer) = &self.writer else { return };
        for notice in writer.drain() {
            match notice {
                Notice::Save(Ok(())) => self.events.push(AudioEvent::SaveRecovered),
                Notice::Save(Err(detail)) => self.events.push(AudioEvent::SaveFailed { detail }),
                Notice::Status(status) => {
                    self.status.follow(status);
                    self.status_changes += 1;
                }
                // Only a player says that.
                Notice::Narrating(..) => {}
            }
        }
    }

    pub(super) fn set_speed(&mut self, speed: Option<f32>) -> bool {
        let usable = speed.is_none_or(|speed| speed.is_finite() && speed > 0.0);
        let Some(writer) = self.writer.as_ref().filter(|_| usable) else { return false };
        writer.save_audio_speed(speed);
        self.speed = speed;
        self.slowest = self.slowest.min(self.speed());
        true
    }

    /// Unlike in the reader, the library stays in reach while audio plays:
    /// when books were saved elsewhere, asks for this one's status after the
    /// session's own changes. Ends the session when it was deleted.
    fn follow_record(&mut self, now: Moment) {
        let saves = self.store.book_saves();
        self.end_if_removed(now);
        let Some(writer) = self.writer.as_ref().filter(|_| saves != self.book_saves) else { return };
        self.book_saves = saves;
        self.asked_at_start |= !self.playing;
        let (store, id, bridge) = (self.store.worker_clone(), self.book.id.clone(), self.bridge.clone());
        let status_changes = self.status_changes;
        let _ = writer.flush_then(move |_| {
            if let Ok(Some(saved)) = store.book_state_to_edit(&id) {
                bridge.post_always(Note::Record { saved: Box::new(saved), status_changes });
            }
        });
    }

    pub(super) fn end_if_removed(&mut self, now: Moment) {
        if self.phase == Phase::Open && self.removal.happened() {
            log::info!("{} was deleted while it was open for listening", self.book.id);
            self.end(now);
        }
    }

    /// Hands a status change to the writer, and tells Kotlin of a finish.
    fn change_status(&mut self, status: Option<Status>) {
        let (Some(status), Some(writer)) = (status, &self.writer) else { return };
        writer.status(status);
        self.status_changes += 1;
        if matches!(status, Status::Finished(_))
            && let Some(finish) = self.status.finish()
        {
            let undo = FinishUndo {
                book_id: self.book.id.clone(),
                finished_at: finish.finished_at,
                reread_since: finish.reread_since,
            };
            self.events.push(AudioEvent::Finished { undo });
        }
        self.reselect_home();
    }

    pub(super) fn undo_finish(&mut self, now: u64) -> bool {
        if self.writer.is_none() {
            return false;
        }
        let status = self.status.take_back(now);
        self.change_status(status);
        status.is_some()
    }
}
