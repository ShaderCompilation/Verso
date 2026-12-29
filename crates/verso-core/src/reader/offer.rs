//! Offers of a newer position from elsewhere, made on open: KOReader's
//! sidecar (the I/O thread reads it) and progress sync's server. One offer
//! at a time: when both sources have one, the newer wins and the other isn't
//! recorded, so it can come up on the next open. The book thread finds the
//! page without moving the reader; a position that isn't in the book falls
//! back to its percentage. A position on another page is offered while the
//! reader is still on the page the book opened at; one on the same page (or
//! just behind it, from Readest: `sync::elsewhere`) is recorded silently.
//! `Check` is the state machine; each app shows the offer and records it.
use crate::clock::LocalDateTime;
use crate::document::Position;
use crate::document::thread::LocateRequest;
use crate::koreader::{OnOpen, Progress, Seen};
use crate::store::BookState;
use crate::sync::Remote;

/// Where an offered position comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Koreader(Progress),
    /// With our last push's timestamp (Unix seconds).
    Server(Remote, u64),
}
impl Source {
    /// When it was saved, Unix seconds: the sidecar's modified time, or the
    /// server's timestamp. An undated record's number is far below any time,
    /// so KOReader's position goes first and the server's comes up next open.
    pub fn at(&self) -> u64 {
        match self {
            Source::Koreader(p) => p.modified,
            Source::Server(r, _) => r.timestamp,
        }
    }
    /// [`Self::at`] as the card shows it: None for an undated record.
    pub fn shown_at(&self) -> Option<LocalDateTime> {
        match self {
            Source::Koreader(p) => LocalDateTime::at(p.modified),
            Source::Server(r, _) => r.time().and_then(LocalDateTime::at),
        }
    }
    pub fn position(&self) -> Option<&Position> {
        match self {
            Source::Koreader(p) => Some(&p.position).filter(|p| !p.0.is_empty()),
            Source::Server(r, _) => r.position.as_ref(),
        }
    }
    /// 0–1. KOReader's 0 means missing.
    fn percent(&self) -> Option<f64> {
        match self {
            Source::Koreader(p) => Some(p.percent).filter(|&p| p > 0.0),
            Source::Server(r, _) => r.percent,
        }
    }
    /// For the log, which never names the user's devices.
    pub fn kind(&self) -> &'static str {
        match self {
            Source::Koreader(_) => "KOReader",
            Source::Server(..) => "server",
        }
    }
}

/// The page `percent` (0–1) falls on, with its progress (0–10000).
pub fn page_by_progress(percent: f64, pages: usize) -> (usize, u32) {
    let percent = percent.clamp(0.0, 1.0);
    let page = ((percent * pages as f64) as usize).min(pages.saturating_sub(1));
    (page, (percent * 10000.0).round() as u32)
}

/// The offer for one open. `C` is the app's card, held while it shows.
pub struct Check<C> {
    /// What this open loaded: Verso's position and the KOReader position
    /// last dealt with.
    saved: Position,
    seen: Option<Position>,
    /// The I/O thread is checking the sidecar.
    reading: bool,
    stage: Stage<C>,
    /// The newest offer taken this open, of each source: one older than
    /// either is dropped unrecorded.
    koreader_newest: u64,
    server_newest: u64,
    /// The first page shown for this open, as (generation, number).
    opened: Option<(u64, usize)>,
    next_id: u64,
}
impl<C> Default for Check<C> {
    fn default() -> Self {
        Self {
            saved: Position::default(),
            seen: None,
            reading: false,
            stage: Stage::Idle,
            koreader_newest: 0,
            server_newest: 0,
            opened: None,
            next_id: 0,
        }
    }
}
#[derive(Default)]
enum Stage<C> {
    /// Nothing to offer: nothing was found, or it's dealt with.
    #[default]
    Idle,
    /// A new position, to locate once the book is open.
    Found(Source),
    /// The book thread is finding the position's page.
    Locating(LocateRequest, Source),
    /// The offer is shown.
    Card(Box<C>),
}
/// What the book thread's answer means (`Check::located`).
#[derive(Debug, PartialEq)]
pub enum Located {
    /// A stale reply.
    Ignore,
    /// The reader moved on: nothing shown or recorded, so KOReader's
    /// position is offered again on the next open and the server's waits.
    Late(Source),
    /// The same page, or neither the position nor a percentage found one.
    Record(Source),
    /// On another page: show the card. `by_progress`: found by percentage.
    Offer { source: Source, page: usize, page_progress: u32, by_progress: bool, here: (u64, usize) },
}
impl<C> Check<C> {
    /// `checking`: the KOReader setting is on and the check was sent to the
    /// I/O thread.
    pub fn new(saved: &BookState, checking: bool) -> Self {
        Self {
            saved: saved.position.clone(),
            seen: saved.koreader_seen.as_ref().map(|s| s.position.clone()),
            reading: checking,
            ..Self::default()
        }
    }
    /// Waiting for the I/O or the book thread.
    pub fn busy(&self) -> bool {
        self.reading || matches!(self.stage, Stage::Found(_) | Stage::Locating(..))
    }
    /// The saved position is the KOReader position Verso last dealt with
    /// (imported, or taken from the card).
    pub fn saved_from_koreader(&self) -> bool {
        !self.saved.0.is_empty() && self.seen.as_ref() == Some(&self.saved)
    }
    /// The I/O thread's reply. Returns a position to record at once: one
    /// exactly where Verso opened needs no page lookup.
    pub fn checked(&mut self, result: Result<Option<(OnOpen, Progress)>, String>) -> Option<Seen> {
        if !std::mem::take(&mut self.reading) {
            return None;
        }
        match result {
            Err(e) => log::warn!("KOReader progress: {e}"),
            Ok(Some((OnOpen::Offer, progress))) => {
                self.offer(Source::Koreader(progress));
            }
            Ok(Some((OnOpen::Record, progress))) => {
                // Where Verso is: an older offer from the server is stale.
                self.koreader_newest = self.koreader_newest.max(progress.modified);
                return Some(progress.seen());
            }
            Ok(Some((OnOpen::Nothing, _)) | None) => {}
        }
        None
    }
    /// A new position to offer. Taken (true) when it is newer than any this
    /// open had; it then replaces the one waiting or shown, unrecorded.
    pub fn offer(&mut self, source: Source) -> bool {
        let at = source.at();
        if at <= self.koreader_newest.max(self.server_newest) {
            return false;
        }
        match &source {
            Source::Koreader(_) => self.koreader_newest = at,
            Source::Server(..) => self.server_newest = at,
        }
        self.stage = Stage::Found(source);
        true
    }
    /// Sync went off or to another login: the server's offer goes unrecorded,
    /// waiting or shown, and its time no longer holds back another server's.
    /// KOReader's stays. `is_server_card` tells whose card is shown.
    pub fn drop_server(&mut self, is_server_card: impl FnOnce(&C) -> bool) {
        self.server_newest = 0;
        let servers = match &self.stage {
            Stage::Idle => false,
            Stage::Found(source) | Stage::Locating(_, source) => matches!(source, Source::Server(..)),
            Stage::Card(card) => is_server_card(card),
        };
        if servers {
            self.stage = Stage::Idle;
        }
    }
    /// The offer waiting for its page.
    #[cfg(any(test, feature = "test-support"))]
    pub fn waiting(&self) -> Option<&Source> {
        match &self.stage {
            Stage::Found(source) | Stage::Locating(_, source) => Some(source),
            _ => None,
        }
    }
    /// The first page shown for this open.
    pub fn shown(&mut self, generation: u64, page: usize) {
        self.opened.get_or_insert((generation, page));
    }
    /// Whether `here`, the page on screen, is still the one the book opened
    /// at (or none was shown yet): only then may a card come up.
    pub fn on_opened_page(&self, here: Option<(u64, usize)>) -> bool {
        self.opened.is_none() || here == self.opened
    }
    /// The book-thread query for a found position, once. A source with only
    /// a percentage has no position to look up.
    pub fn locate(&mut self, generation: u64) -> Option<(LocateRequest, Option<Position>)> {
        if !matches!(self.stage, Stage::Found(_)) {
            return None;
        }
        let Stage::Found(source) = std::mem::take(&mut self.stage) else { unreachable!() };
        let request = self.request(generation);
        let position = source.position().cloned();
        self.stage = Stage::Locating(request, source);
        Some((request, position))
    }
    /// A new book-thread query id, for the card's lookups and the pill's.
    pub fn request(&mut self, generation: u64) -> LocateRequest {
        self.next_id += 1;
        LocateRequest { generation, id: self.next_id }
    }
    /// The layout changed or the open failed before the card: a pending
    /// lookup is dropped (the book thread drops it too) and nothing is
    /// recorded. Returns its source.
    pub fn abandon(&mut self) -> Option<Source> {
        match std::mem::take(&mut self.stage) {
            Stage::Found(source) | Stage::Locating(_, source) => Some(source),
            other => {
                self.stage = other;
                None
            }
        }
    }
    /// The book thread's answer (`found` None: not in the book). `here`
    /// is the page on screen with no turn under way, `generation` the
    /// current layout's and `pages` its page count.
    pub fn located(
        &mut self,
        request: LocateRequest,
        found: Option<(usize, u32)>,
        here: Option<(u64, usize)>,
        generation: u64,
        pages: usize,
    ) -> Located {
        let Stage::Locating(pending, _) = &self.stage else { return Located::Ignore };
        if *pending != request {
            return Located::Ignore;
        }
        let Stage::Locating(_, source) = std::mem::take(&mut self.stage) else { unreachable!() };
        // Still on the page the book opened at, in its layout.
        let Some(here) = here.filter(|&h| request.generation == generation && Some(h) == self.opened) else {
            return Located::Late(source);
        };
        let remote = match &source {
            Source::Server(remote, _) => Some(remote),
            Source::Koreader(_) => None,
        };
        let by_progress = found.is_none();
        match found.or_else(|| source.percent().map(|p| page_by_progress(p, pages))) {
            Some((page, page_progress)) if crate::sync::elsewhere(remote, page, here.1) => {
                Located::Offer { source, page, page_progress, by_progress, here }
            }
            _ => Located::Record(source),
        }
    }
    pub fn show(&mut self, card: C) {
        self.stage = Stage::Card(Box::new(card));
    }
    pub fn card(&self) -> Option<&C> {
        if let Stage::Card(card) = &self.stage { Some(card) } else { None }
    }
    pub fn card_mut(&mut self) -> Option<&mut C> {
        if let Stage::Card(card) = &mut self.stage { Some(card) } else { None }
    }
    /// Closes the card, answered either way.
    pub fn take_card(&mut self) -> Option<Box<C>> {
        match std::mem::take(&mut self.stage) {
            Stage::Card(card) => Some(card),
            other => {
                self.stage = other;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::koreader::Status;

    fn progress(position: &str) -> Progress {
        Progress {
            position: Position(position.into()),
            percent: 0.6,
            status: Status::Reading,
            modified: 100,
            status_day: None,
        }
    }
    fn koreader(position: &str) -> Source {
        Source::Koreader(progress(position))
    }
    fn server(device_id: &str) -> Source {
        Source::Server(
            Remote {
                position: Some(Position("/s".into())),
                percent: Some(0.6),
                device: if device_id == "readest" { "Readest" } else { "Phone" }.into(),
                device_id: device_id.into(),
                timestamp: 100,
                ..Default::default()
            },
            0,
        )
    }

    #[test]
    fn a_found_position_is_located_once_and_answered_by_page() {
        let mut check = Check::<()>::new(&BookState::default(), true);
        assert!(check.busy());
        assert_eq!(check.checked(Ok(Some((OnOpen::Offer, progress("/k"))))), None);
        assert!(check.busy(), "waiting for the book to open");
        check.shown(1, 0);
        check.shown(1, 1);
        let (request, position) = check.locate(1).unwrap();
        assert_eq!(position.unwrap().0, "/k");
        assert!(check.locate(1).is_none(), "asked once");
        // Another request's reply is ignored; this one's offers the card.
        let other = LocateRequest { id: request.id + 1, ..request };
        assert_eq!(check.located(other, Some((9, 6000)), Some((1, 0)), 1, 20), Located::Ignore);
        assert!(matches!(
            check.located(request, Some((9, 6000)), Some((1, 0)), 1, 20),
            Located::Offer { page: 9, page_progress: 6000, by_progress: false, here: (1, 0), .. }
        ));
        assert!(!check.busy());
        // The same page, by position or by percentage: recorded. Not in the
        // book: by percentage. Moved, or relaid out: late.
        let mut no_percent = progress("/k");
        no_percent.percent = 0.0;
        for (source, found, here, generation, expected) in [
            (koreader("/k"), Some((0, 0)), Some((1, 0)), 1, Located::Record(koreader("/k"))),
            (koreader("/k"), None, Some((1, 12)), 1, Located::Record(koreader("/k"))),
            (
                Source::Koreader(no_percent.clone()),
                None,
                Some((1, 0)),
                1,
                Located::Record(Source::Koreader(no_percent)),
            ),
            (
                koreader("/k"),
                None,
                Some((1, 0)),
                1,
                Located::Offer {
                    source: koreader("/k"),
                    page: 12,
                    page_progress: 6000,
                    by_progress: true,
                    here: (1, 0),
                },
            ),
            (koreader("/k"), Some((9, 0)), Some((1, 1)), 1, Located::Late(koreader("/k"))),
            (koreader("/k"), Some((9, 0)), None, 1, Located::Late(koreader("/k"))),
            (koreader("/k"), Some((9, 0)), Some((1, 0)), 2, Located::Late(koreader("/k"))),
            // Readest's page a little behind is recorded; further behind,
            // ahead, and other devices are offered.
            (server("readest"), Some((9, 4500)), Some((1, 12)), 1, Located::Record(server("readest"))),
            (
                server("readest"),
                Some((8, 4500)),
                Some((1, 12)),
                1,
                Located::Offer {
                    source: server("readest"),
                    page: 8,
                    page_progress: 4500,
                    by_progress: false,
                    here: (1, 12),
                },
            ),
            (
                server("readest"),
                Some((13, 4500)),
                Some((1, 12)),
                1,
                Located::Offer {
                    source: server("readest"),
                    page: 13,
                    page_progress: 4500,
                    by_progress: false,
                    here: (1, 12),
                },
            ),
            (
                server("PHONE"),
                Some((9, 4500)),
                Some((1, 12)),
                1,
                Located::Offer {
                    source: server("PHONE"),
                    page: 9,
                    page_progress: 4500,
                    by_progress: false,
                    here: (1, 12),
                },
            ),
        ] {
            let mut check = Check::<()>::default();
            assert!(check.offer(source));
            let opened = here.filter(|h| h.1 == 12).unwrap_or((1, 0));
            check.shown(opened.0, opened.1);
            let (request, _) = check.locate(1).unwrap();
            assert_eq!(check.located(request, found, here, generation, 20), expected);
            assert!(!check.busy());
        }
    }

    #[test]
    fn replies_that_need_no_card() {
        // Exactly where Verso opened: recorded without a lookup.
        let mut check = Check::<()>::new(&BookState::default(), true);
        assert_eq!(check.checked(Ok(Some((OnOpen::Record, progress("/v"))))), Some(progress("/v").seen()));
        assert!(!check.busy() && check.locate(1).is_none());
        // Nothing, or an unreadable sidecar.
        for result in [Ok(None), Err("bad".to_string())] {
            let mut check = Check::<()>::new(&BookState::default(), true);
            assert_eq!(check.checked(result), None);
            assert!(!check.busy());
        }
        // Off: nothing is waited for, and a stray reply changes nothing.
        let mut check = Check::<()>::new(&BookState::default(), false);
        assert!(!check.busy());
        assert_eq!(check.checked(Ok(Some((OnOpen::Record, progress("/v"))))), None);
        // A relayout before the lookup drops it.
        let mut check = Check::<()>::new(&BookState::default(), true);
        check.checked(Ok(Some((OnOpen::Offer, progress("/k")))));
        assert_eq!(check.abandon(), Some(koreader("/k")));
        assert!(!check.busy() && check.locate(1).is_none());
    }

    #[test]
    fn dropping_the_servers_offer_keeps_koreaders() {
        type Advance = fn(&mut Check<Source>, Source);
        let stages: [(&str, Advance); 3] = [
            ("found", |_, _| ()),
            ("locating", |check, _| drop(check.locate(1))),
            ("card", |check, source| check.show(source)),
        ];
        // An undated record's number is the lowest there is.
        let komga = || Source::Server(Remote { timestamp: 1, undated: true, ..Remote::default() }, 0);
        for (stage, advance) in stages {
            for (source, kept) in [(server("PHONE"), false), (koreader("/k"), true)] {
                let mut check = Check::<Source>::default();
                assert!(check.offer(source.clone()));
                advance(&mut check, source.clone());
                check.drop_server(|card| matches!(card, Source::Server(..)));
                assert_eq!(check.waiting().or(check.card()), kept.then_some(&source), "{stage}");
                assert_eq!(check.offer(komga()), !kept, "{stage}: only KOReader's time still counts");
            }
        }
        // A server's offer that replaced KOReader's leaves its time behind.
        let mut check = Check::<Source>::default();
        assert!(check.offer(koreader("/k")));
        let Source::Server(remote, _) = server("PHONE") else { unreachable!() };
        assert!(check.offer(Source::Server(Remote { timestamp: 200, ..remote.clone() }, 0)));
        check.drop_server(|_| true);
        assert!(!check.offer(Source::Server(remote.clone(), 0)), "as old as KOReader's");
        assert!(check.offer(Source::Server(Remote { timestamp: 101, ..remote }, 0)));
    }

    #[test]
    fn the_saved_position_is_from_koreader_when_it_was_the_one_seen() {
        let mut state = BookState { position: Position("/k".into()), ..Default::default() };
        assert!(!Check::<()>::new(&state, false).saved_from_koreader());
        state.koreader_seen = Some(progress("/k").seen());
        assert!(Check::<()>::new(&state, false).saved_from_koreader());
        state.position = Position("/v".into());
        assert!(!Check::<()>::new(&state, false).saved_from_koreader());
        assert!(!Check::<()>::new(&BookState::default(), false).saved_from_koreader());
    }
}
