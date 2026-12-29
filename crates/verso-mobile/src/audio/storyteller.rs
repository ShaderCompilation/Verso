//! Storyteller v2 listening-position sync for an open `AudioSession`.
//!
//! Maps audiobook / Readaloud Listen-Only playback positions to and from
//! Readium locators (`totalProgression` + track `href` + `t=<seconds>`) and
//! talks to `verso-storyteller-sync` through [`StorytellerSyncHub`].

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use verso_core::audio::smil::{Cue, SmilTimeline};
use verso_core::stats::tracker::Moment;
use verso_core::storyteller::StorytellerSource;
use verso_core::storyteller::sync::{
    OpenBookSync, ReadiumLocations, ReadiumLocator, SpineMap, StorytellerPosition, SyncEvent as CoreSyncEvent,
    SyncJob as CoreSyncJob, css_id_selector,
};

use super::types::{AudioEvent, AudioPoint, AudioSyncOffer};
use super::{Phase, Session};

/// Offers within this many milliseconds of the current listening place are
/// treated as already there and settled without interrupting the listener.
const SAME_PLACE_MS: u64 = 5_000;

/// A pause this short, since the server was asked last, doesn't ask again.
const RECHECK_AFTER: Duration = Duration::from_secs(10);

static NEXT_AUDIO_GEN: AtomicU64 = AtomicU64::new(1);

/// A readaloud's clips and spine, between places in the audio and in the text.
pub(super) struct ReadaloudMap {
    timeline: SmilTimeline,
    spine: SpineMap,
    tracks: Vec<TrackCues>,
}

/// One track's clips, as the timeline lists them.
#[derive(Default)]
struct TrackCues {
    cues: Vec<usize>,
    /// Each ends before the next begins, so a place is found by halving.
    ordered: bool,
}

impl ReadaloudMap {
    pub(super) fn new(timeline: SmilTimeline, spine: SpineMap) -> Self {
        let tracks = by_track(&timeline);
        Self { timeline, spine, tracks }
    }
}

fn by_track(timeline: &SmilTimeline) -> Vec<TrackCues> {
    let mut tracks: Vec<TrackCues> = (0..timeline.tracks.len()).map(|_| TrackCues::default()).collect();
    for (index, cue) in timeline.cues.iter().enumerate() {
        if cue.track >= tracks.len() {
            tracks.resize_with(cue.track + 1, TrackCues::default);
        }
        tracks[cue.track].cues.push(index);
    }
    let cues = &timeline.cues;
    for track in &mut tracks {
        track.ordered = track.cues.windows(2).all(|w| cues[w[0]].end_ms.is_some_and(|end| end <= cues[w[1]].begin_ms));
    }
    tracks
}

/// The clip of `track` that `position_ms` belongs to: the first listed that plays
/// there, else the last listed that has begun, or the first one before any has.
fn cue_at<'a>(timeline: &'a SmilTimeline, track: &TrackCues, position_ms: u64) -> Option<&'a Cue> {
    let cue = |&index: &usize| &timeline.cues[index];
    if track.ordered {
        let begun = track.cues.partition_point(|index| cue(index).begin_ms <= position_ms);
        return track.cues.get(begun.saturating_sub(1)).map(cue);
    }
    let mut best = None;
    for cue in track.cues.iter().map(cue) {
        if cue.begin_ms <= position_ms {
            best = Some(cue);
            if cue.end_ms.is_none_or(|end| position_ms < end) {
                break;
            }
        } else if best.is_none() {
            return Some(cue);
        }
    }
    best
}

#[derive(Default)]
pub(super) struct StorytellerState {
    source: Option<StorytellerSource>,
    generation: u64,
    sign_out_epoch: u64,
    moved: bool,
    last_at_ms: u64,
    /// The time of the place before the moves not pushed yet.
    base_ms: u64,
    /// Not playing: another device may take over, so the next move asks the server.
    resting: bool,
    /// When the server was asked last, on a clock that runs during sleep.
    checked: Option<Instant>,
    offer: Option<AudioSyncOffer>,
    told: Option<AudioSyncOffer>,
    /// Target of an accepted Storyteller offer; the player's matching seek
    /// consumes this without marking `moved = true`.
    landing: Option<AudioPoint>,
}

impl Session {
    fn settle_storyteller(&mut self, timestamp_ms: u64, taken: bool) {
        self.storyteller.last_at_ms = self.storyteller.last_at_ms.max(timestamp_ms);
        self.storyteller.base_ms = self.storyteller.base_ms.max(timestamp_ms);
        self.storyteller_sync.send(CoreSyncJob::Settled { book_id: self.book.id.clone(), timestamp_ms, taken });
    }

    /// When a `ReaderSession` is open for the same book (Readaloud), the reader
    /// is the single Storyteller sync owner so audio never pushes conflicting
    /// locators or fights over offers.
    fn suppressed_by_reader(&self) -> bool {
        self.storyteller_sync.reader_owns(&self.book.id)
    }

    pub(super) fn start_storyteller(&mut self) {
        let Some(source) = self.book.storyteller.clone() else { return };
        let generation = NEXT_AUDIO_GEN.fetch_add(1, Ordering::Relaxed);
        let epoch = self.storyteller_sync.sign_out_epoch();
        let last_at_ms = self.storyteller_sync.initial_timestamp(&self.book.id, self.last_used);
        self.storyteller = StorytellerState {
            source: Some(source.clone()),
            generation,
            sign_out_epoch: epoch,
            moved: false,
            last_at_ms,
            base_ms: last_at_ms,
            resting: true,
            checked: None,
            offer: None,
            told: None,
            landing: None,
        };
        let local = self.started.then(|| self.build_storyteller_position(last_at_ms)).flatten();
        self.storyteller_sync.set_open_audio(Some(OpenBookSync {
            book_id: self.book.id.clone(),
            source: source.clone(),
            generation,
            local,
        }));
        if !self.suppressed_by_reader() {
            self.check_storyteller(Moment::now());
        }
    }

    /// Asks the server for a newer place than the one before the unpushed
    /// moves. Playing never waits for the answer: a push that comes first is
    /// held back by the sync worker until an offer is answered.
    fn check_storyteller(&mut self, now: Moment) {
        let Some(source) = self.storyteller.source.clone() else { return };
        let now = now.with_sleep().mono;
        if self.storyteller.checked.is_some_and(|at| now.saturating_duration_since(at) < RECHECK_AFTER) {
            return;
        }
        self.storyteller.checked = Some(now);
        self.storyteller_sync.send(CoreSyncJob::Pull {
            book_id: self.book.id.clone(),
            source,
            local_timestamp_ms: (self.storyteller.base_ms > 0).then_some(self.storyteller.base_ms),
            generation: self.storyteller.generation,
        });
    }

    fn total_duration_ms(&self) -> u64 {
        let sum: u64 = self.lengths.iter().copied().sum();
        if sum > 0 { sum } else { self.tracks.iter().map(|t| t.duration_ms).sum() }
    }

    fn elapsed_ms_at(&self, track: usize, position_ms: u64) -> u64 {
        let before: u64 = self
            .lengths
            .iter()
            .take(track)
            .enumerate()
            .map(|(i, &len)| if len > 0 { len } else { self.tracks.get(i).map_or(0, |t| t.duration_ms) })
            .sum();
        before.saturating_add(position_ms)
    }

    fn build_storyteller_position(&self, timestamp_ms: u64) -> Option<StorytellerPosition> {
        let (track_idx, position_ms) = self.here;
        let track = self.tracks.get(track_idx)?;
        let track_len = self.lengths.get(track_idx).copied().filter(|&l| l > 0).unwrap_or(track.duration_ms);
        let total = self.total_duration_ms();
        let elapsed = self.elapsed_ms_at(track_idx, position_ms);
        let total_progression = if total > 0 { Some((elapsed as f64 / total as f64).clamp(0.0, 1.0)) } else { None };
        // For Readalouds in Listen-Only mode, map `(track, position_ms)` through
        // the SMIL timeline + spine map so Storyteller receives a real XHTML locator.
        if let Some(readaloud_map) = self.readaloud_map.as_deref()
            && let Some(locator) = smil_locator_at(readaloud_map, track_idx, position_ms, total_progression)
        {
            return Some(StorytellerPosition { locator, timestamp: timestamp_ms });
        }
        let progression =
            if track_len > 0 { Some((position_ms as f64 / track_len as f64).clamp(0.0, 1.0)) } else { None };
        let href = if !track.name.is_empty() {
            track.name.clone()
        } else {
            self.book.path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned()
        };
        let media_type = audio_media_type(&href).to_owned();
        let secs = position_ms as f64 / 1000.0;
        let locator = ReadiumLocator {
            href,
            media_type,
            title: (!track.title.is_empty()).then(|| track.title.clone()),
            locations: Some(ReadiumLocations {
                fragments: Some(vec![format!("t={secs:.3}")]),
                progression,
                total_progression,
                position: None,
                css_selector: None,
            }),
        };
        Some(StorytellerPosition { locator, timestamp: timestamp_ms })
    }

    pub(super) fn storyteller_moved(&mut self, now: Moment) {
        if self.storyteller.source.is_none() {
            return;
        }
        if self.suppressed_by_reader() {
            // Asks once the reader is closed.
            self.storyteller.resting = true;
            self.storyteller.checked = None;
            return;
        }
        // A jump while paused leaves it resting.
        if std::mem::replace(&mut self.storyteller.resting, !self.playing) {
            self.check_storyteller(now);
        }
        self.storyteller.landing = None;
        self.storyteller.moved = true;
        self.storyteller.last_at_ms =
            self.storyteller_sync.moved_at(&self.book.id, self.storyteller.last_at_ms, now.unix);
        if let Some(pos) = self.build_storyteller_position(self.storyteller.last_at_ms) {
            self.storyteller_sync.update_audio_position(&self.book.id, pos);
        }
    }

    pub(super) fn storyteller_seeked(&mut self, track: usize, position_ms: u64, now: Moment) {
        if let Some(landing) = self.storyteller.landing.take() {
            let same_track =
                landing.track as usize == track && landing.position_ms.abs_diff(position_ms) <= SAME_PLACE_MS;
            let same_elapsed = self
                .elapsed_ms_at(track, position_ms)
                .abs_diff(self.elapsed_ms_at(landing.track as usize, landing.position_ms))
                <= SAME_PLACE_MS;
            if same_track || same_elapsed {
                return;
            }
        }
        self.storyteller_moved(now);
    }

    pub(super) fn storyteller_push_or_flush(&mut self, closing: bool, now: Moment) {
        let Some(source) = self.storyteller.source.clone() else { return };
        self.storyteller.resting = !self.playing;
        if !self.suppressed_by_reader() {
            if self.storyteller.moved {
                // Flush the timestamp of the move, even if the clock ticked since.
                let ts = self.storyteller.last_at_ms;
                if let Some(position) = self.build_storyteller_position(ts) {
                    self.storyteller.moved = false;
                    self.storyteller.base_ms = ts;
                    // A push asks first too.
                    self.storyteller.checked = Some(now.with_sleep().mono);
                    self.storyteller_sync.send(CoreSyncJob::Push { book_id: self.book.id.clone(), source, position });
                }
            } else {
                self.storyteller_sync.send(CoreSyncJob::Flush);
            }
        } else {
            self.storyteller.moved = false;
        }
        if closing {
            self.storyteller_sync.set_open_audio(None);
            self.storyteller = StorytellerState::default();
        }
    }

    pub(super) fn storyteller_reconnected(&mut self) {
        if self.phase != Phase::Open || self.suppressed_by_reader() {
            return;
        }
        let Some(source) = self.storyteller.source.clone() else { return };
        self.check_storyteller_sign_out();
        if self.storyteller.moved
            && let Some(position) = self.build_storyteller_position(self.storyteller.last_at_ms)
        {
            self.storyteller.moved = false;
            self.storyteller.base_ms = self.storyteller.last_at_ms;
            self.storyteller_sync.send(CoreSyncJob::Push {
                book_id: self.book.id.clone(),
                source: source.clone(),
                position,
            });
        }
        self.storyteller_sync.send(CoreSyncJob::Pull {
            book_id: self.book.id.clone(),
            source,
            local_timestamp_ms: (self.storyteller.last_at_ms > 0).then_some(self.storyteller.last_at_ms),
            generation: self.storyteller.generation,
        });
    }

    fn check_storyteller_sign_out(&mut self) {
        let epoch = self.storyteller_sync.sign_out_epoch();
        if epoch != self.storyteller.sign_out_epoch {
            self.storyteller.sign_out_epoch = epoch;
            self.storyteller.landing = None;
            if self.storyteller.offer.take().is_some() {
                self.tell_storyteller_offer();
            }
        }
    }

    pub(super) fn receive_storyteller(&mut self) {
        if self.phase != Phase::Open || self.storyteller.source.is_none() {
            return;
        }
        self.check_storyteller_sign_out();
        if self.suppressed_by_reader() {
            let _ = self.storyteller_sync.take_audio_offers();
            if self.storyteller.offer.take().is_some() {
                self.tell_storyteller_offer();
            }
            return;
        }
        for event in self.storyteller_sync.take_audio_offers() {
            let CoreSyncEvent::Offer { book_id, generation, position, .. } = event else { continue };
            if book_id != self.book.id || generation.is_some_and(|g| g != self.storyteller.generation) {
                continue;
            }
            let Some((at, progress)) = self.resolve_audio_locator(&position.locator) else {
                self.settle_storyteller(position.timestamp, false);
                continue;
            };
            let current_ms = self.elapsed_ms_at(self.here.0, self.here.1);
            let target_ms = self.elapsed_ms_at(at.track as usize, at.position_ms);
            if current_ms.abs_diff(target_ms) <= SAME_PLACE_MS {
                self.settle_storyteller(position.timestamp, false);
                continue;
            }
            let chapter = self.chapter_at(at.track as usize, at.position_ms);
            self.storyteller.offer = Some(AudioSyncOffer { timestamp_ms: position.timestamp, chapter, progress, at });
            self.tell_storyteller_offer();
        }
    }

    fn resolve_audio_locator(&self, locator: &ReadiumLocator) -> Option<(AudioPoint, u32)> {
        if self.tracks.is_empty() {
            return None;
        }
        let total = self.total_duration_ms();
        // 0. For Readalouds in Listen-Only mode, resolve XHTML (spine_href, #element_id)
        //    through the SMIL timeline so incoming reader locators land on the exact sentence.
        if let Some(readaloud_map) = self.readaloud_map.as_deref()
            && let Some((track_idx, position_ms)) = resolve_smil_locator(readaloud_map, locator)
            && track_idx < self.tracks.len()
        {
            let track_len =
                self.lengths.get(track_idx).copied().filter(|&l| l > 0).unwrap_or(self.tracks[track_idx].duration_ms);
            let clamped_ms = if track_len > 0 { position_ms.min(track_len) } else { position_ms };
            let elapsed = self.elapsed_ms_at(track_idx, clamped_ms);
            let progress = if total > 0 {
                ((elapsed as f64 / total as f64).clamp(0.0, 1.0) * 10_000.0).round() as u32
            } else {
                locator.total_progression().map_or(0, |p| (p * 10_000.0).round() as u32)
            };
            return Some((AudioPoint { track: track_idx as u32, position_ms: clamped_ms }, progress));
        }
        // 1. Prefer track href + t=<seconds> fragment when present and matching a track.
        let clean = locator.clean_href();
        if !clean.is_empty()
            && let Some(secs) = extract_time_fragment(locator)
            && let Some(track_idx) = self.tracks.iter().position(|t| {
                t.name == clean || t.name.ends_with(&format!("/{clean}")) || clean.ends_with(&format!("/{}", t.name))
            })
        {
            let ms = (secs * 1000.0).round().max(0.0) as u64;
            let track_len =
                self.lengths.get(track_idx).copied().filter(|&l| l > 0).unwrap_or(self.tracks[track_idx].duration_ms);
            let clamped_ms = if track_len > 0 { ms.min(track_len) } else { ms };
            let elapsed = self.elapsed_ms_at(track_idx, clamped_ms);
            let progress = if total > 0 {
                ((elapsed as f64 / total as f64).clamp(0.0, 1.0) * 10_000.0).round() as u32
            } else {
                locator.total_progression().map_or(0, |p| (p * 10_000.0).round() as u32)
            };
            return Some((AudioPoint { track: track_idx as u32, position_ms: clamped_ms }, progress));
        }
        // 2. Fallback to totalProgression across the book's total duration.
        let p = locator.total_progression()?;
        let progress = (p * 10_000.0).round() as u32;
        if total == 0 {
            return Some((AudioPoint { track: 0, position_ms: 0 }, progress));
        }
        let target_ms = (p * total as f64).round() as u64;
        let mut remaining = target_ms;
        for (idx, track) in self.tracks.iter().enumerate() {
            let len = self.lengths.get(idx).copied().filter(|&l| l > 0).unwrap_or(track.duration_ms);
            if remaining <= len || idx + 1 == self.tracks.len() {
                let clamped = if len > 0 { remaining.min(len) } else { remaining };
                return Some((AudioPoint { track: idx as u32, position_ms: clamped }, progress));
            }
            remaining = remaining.saturating_sub(len);
        }
        None
    }

    fn chapter_at(&self, track: usize, position_ms: u64) -> String {
        let mut best = String::new();
        for c in self.chapters.list.iter() {
            if c.track < track || (c.track == track && c.start_ms <= position_ms) {
                best = c.title.clone();
            } else {
                break;
            }
        }
        best
    }

    pub(super) fn accept_sync_offer(&mut self) -> Option<AudioPoint> {
        let offer = self.storyteller.offer.take()?;
        self.storyteller.moved = false;
        self.storyteller.landing = Some(offer.at);
        // A manual sync before the next move must not send the place left behind.
        self.storyteller_sync.forget_audio_position(&self.book.id);
        self.settle_storyteller(offer.timestamp_ms, true);
        self.tell_storyteller_offer();
        Some(offer.at)
    }

    pub(super) fn dismiss_sync_offer(&mut self) -> bool {
        let Some(offer) = self.storyteller.offer.take() else { return false };
        self.settle_storyteller(offer.timestamp_ms, false);
        self.tell_storyteller_offer();
        true
    }

    fn tell_storyteller_offer(&mut self) {
        if self.storyteller.offer != self.storyteller.told {
            self.storyteller.told.clone_from(&self.storyteller.offer);
            self.events.push(AudioEvent::SyncOffer { offer: self.storyteller.offer.clone() });
        }
    }
}

fn smil_locator_at(
    map: &ReadaloudMap,
    track_idx: usize,
    position_ms: u64,
    total_progression: Option<f64>,
) -> Option<ReadiumLocator> {
    let cue = cue_at(&map.timeline, map.tracks.get(track_idx)?, position_ms)?;
    let spine = &map.spine;
    let href = spine.href_for_spine(cue.spine)?;
    if href.is_empty() {
        return None;
    }
    let has_id = !cue.id.is_empty();
    Some(ReadiumLocator {
        href: href.to_owned(),
        media_type: "application/xhtml+xml".to_owned(),
        title: None,
        locations: Some(ReadiumLocations {
            fragments: has_id.then(|| vec![cue.id.clone()]),
            css_selector: css_id_selector(&cue.id),
            total_progression,
            progression: None,
            position: None,
        }),
    })
}

fn resolve_smil_locator(map: &ReadaloudMap, locator: &ReadiumLocator) -> Option<(usize, u64)> {
    let ReadaloudMap { timeline, spine, .. } = map;
    let spine_idx = spine.spine_for_href(locator.clean_href())?;
    if let Some(id) = locator.element_id()
        && let Some(&cue_idx) = timeline.indices(spine_idx, &id).first()
        && let Some(cue) = timeline.cues.get(cue_idx)
    {
        return Some((cue.track, cue.begin_ms));
    }
    if locator.total_progression().is_none()
        && let Some(cue) = timeline.cues.iter().find(|c| c.spine == spine_idx)
    {
        return Some((cue.track, cue.begin_ms));
    }
    None
}

fn extract_time_fragment(locator: &ReadiumLocator) -> Option<f64> {
    if let Some(fragments) = locator.locations.as_ref().and_then(|l| l.fragments.as_ref()) {
        for raw in fragments {
            if let Some(rest) = raw.trim().strip_prefix("t=")
                && let Ok(secs) = rest.split(',').next().unwrap_or("").parse::<f64>()
                && secs.is_finite()
                && secs >= 0.0
            {
                return Some(secs);
            }
        }
    }
    if let Some((_, frag)) = locator.href.split_once("#t=")
        && let Ok(secs) = frag.split([',', '&']).next().unwrap_or("").parse::<f64>()
        && secs.is_finite()
        && secs >= 0.0
    {
        return Some(secs);
    }
    None
}

fn audio_media_type(href: &str) -> &'static str {
    let ext = href.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "m4b" | "m4a" | "mp4" | "aac" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        _ => "audio/mpeg",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clip_of_a_place_is_the_one_a_scan_of_the_list_finds() {
        let scan = |cues: &[Cue], track: usize, at: u64| {
            let mut best = None;
            for (index, cue) in cues.iter().enumerate().filter(|(_, c)| c.track == track) {
                if cue.begin_ms <= at && cue.end_ms.is_none_or(|end| at < end) {
                    return Some(index);
                }
                if cue.begin_ms <= at {
                    best = Some(index);
                } else if best.is_none() {
                    return Some(index);
                }
            }
            best
        };
        // Clips of two tracks: in order with a gap and an open end, then out of
        // order, overlapping, equal and open in the middle.
        for clips in [
            &[(0, 10, Some(20)), (0, 20, Some(30)), (1, 0, Some(5)), (0, 45, Some(50)), (0, 60, None)][..],
            &[(0, 40, Some(50)), (0, 10, Some(20)), (1, 0, None), (0, 30, Some(35))],
            &[(0, 10, Some(40)), (0, 20, Some(30)), (0, 25, Some(60))],
            &[(0, 10, Some(20)), (0, 10, Some(30)), (0, 5, None), (0, 50, Some(60))],
        ] {
            let mut timeline = SmilTimeline::default();
            timeline.cues = clips
                .iter()
                .map(|&(track, begin_ms, end_ms)| Cue { spine: 0, id: String::new(), track, begin_ms, end_ms })
                .collect();
            let tracks = by_track(&timeline);
            for (track, at) in (0..2).flat_map(|track| (0..70).map(move |at| (track, at))) {
                let found = tracks
                    .get(track)
                    .and_then(|cues| cue_at(&timeline, cues, at))
                    .map(|cue| timeline.cues.iter().position(|c| std::ptr::eq(c, cue)).unwrap());
                assert_eq!(found, scan(&timeline.cues, track, at), "{clips:?} track {track} at {at}");
            }
        }
    }

    #[test]
    fn smil_locator_escapes_element_ids_and_round_trips() {
        for (id, expected_selector) in [
            ("p1", "#p1"),
            ("123", r"#\31 23"),
            ("ch1.p2", r"#ch1\.p2"),
            ("p:1", r"#p\:1"),
            ("-1", r"#-\31 "),
            ("-", r"#\-"),
        ] {
            let mut timeline = SmilTimeline::default();
            timeline.cues = vec![Cue { spine: 0, id: id.into(), track: 0, begin_ms: 12_000, end_ms: Some(20_000) }];
            let map = ReadaloudMap::new(timeline, SpineMap::new(vec!["one.xhtml".into()]));
            let mut locator = smil_locator_at(&map, 0, 15_000, Some(0.5)).unwrap();
            let locations = locator.locations.as_mut().unwrap();
            assert_eq!(locations.css_selector.as_deref(), Some(expected_selector), "id={id}");
            // Parse purely via cssSelector (without fragments) to prove escaping round-trips.
            locations.fragments = None;
            assert_eq!(locator.element_id().as_deref(), Some(id), "id={id}");
        }
    }
}
