//! Links, footnotes and the way back: hit-testing a tapped page pixel,
//! classifying the book thread's answer, and feeding the session's return
//! history (`history`) with the places jumps leave and the pages presented.

use verso_core::document::thread::{Command, LinkRequest, LocateRequest, LocatedPage};
use verso_core::document::{Link, Position};
use verso_core::geom::{Point, Rect};

use super::history::{History, Leave, Place, Spot};
use super::types::{ReaderEvent, ReaderFootnote, ReaderJump, ReaderTap, ReturnHistory};
use super::{Phase, Session};

#[derive(Default)]
pub(super) struct LinkState {
    pending: Option<LinkRequest>,
    pub(super) next_id: u64,
    history: History,
    /// The place whose page in this layout was asked of the engine.
    locating: Option<(LocateRequest, Position)>,
}

impl Session {
    /// Decides what a tap on page pixel `(x, y)` does, in the reader's
    /// order: a highlight opens its menu first, then a link is followed,
    /// otherwise the tap belongs to the page's zones.
    pub(super) fn tap(&mut self, x: i32, y: i32) -> ReaderTap {
        if self.phase != Phase::Open || self.laying_out || self.selection.active() {
            return ReaderTap::None;
        }
        if let Some(id) = self.annotation_at(x, y) {
            return ReaderTap::Highlight { id };
        }
        if self.tap_link(x, y) { ReaderTap::Link } else { ReaderTap::None }
    }

    /// Follows the link under page pixel `(x, y)` on the displayed page: the
    /// nearest link within a 2 mm slop. False when there is none (the tap is
    /// the reader's to handle).
    pub(super) fn tap_link(&mut self, x: i32, y: i32) -> bool {
        if self.phase != Phase::Open || self.laying_out || self.selection.active() {
            return false;
        }
        let Some(page) = self.shown.as_ref().filter(|page| page.generation == self.cache.generation) else {
            return false;
        };
        let p = Point::new(x, y);
        let distance = |r: &Rect| {
            let dx = i64::from((r.x - p.x).max(p.x - (r.right() - 1)).max(0));
            let dy = i64::from((r.y - p.y).max(p.y - (r.bottom() - 1)).max(0));
            dx * dx + dy * dy
        };
        let slop = i64::from(((self.screen.dpi as f32 * 2.0 / 25.4).round() as i32).max(1));
        let Some(&link) =
            page.links.iter().filter(|l| distance(&l.rect) <= slop * slop).min_by_key(|l| distance(&l.rect))
        else {
            return false;
        };
        let (generation, number) = (page.generation, page.number);
        self.links.next_id += 1;
        let request = LinkRequest { generation, page: number, link: link.id, id: self.links.next_id };
        self.links.pending = Some(request);
        self.send(verso_core::document::thread::Command::Link(request));
        true
    }

    /// The book thread's answer to a link tap, dropped when another request
    /// superseded it or its page/layout is no longer shown.
    pub(super) fn receive_link(&mut self, request: LinkRequest, result: Result<Option<Link>, String>) {
        if self.links.pending.take_if(|pending| *pending == request).is_none() {
            return;
        }
        if self.phase != Phase::Open || self.laying_out {
            return;
        }
        let shown = self.shown.as_ref().is_some_and(|page| {
            page.generation == request.generation
                && page.number == request.page
                && page.generation == self.cache.generation
        });
        if !shown || self.selection.active() {
            return;
        }
        match result {
            Ok(Some(Link { target, note: Some(note), .. })) => {
                let paragraphs = verso_core::dictionary::html_blocks(&note.html)
                    .into_iter()
                    .filter(|block| !block.text.trim().is_empty())
                    .map(|block| block.text)
                    .collect();
                let footnote = ReaderFootnote { label: note.label, paragraphs, target_position: target.0 };
                self.events.push(ReaderEvent::Footnote { footnote });
            }
            Ok(Some(Link { external: Some(url), .. })) => match openable_url(&url) {
                Some(url) => self.events.push(ReaderEvent::ExternalLink { url: url.to_owned() }),
                None => log::info!("link: ignoring an external link with an unsupported scheme"),
            },
            Ok(Some(link)) => {
                let position = link.target.0.clone();
                self.jump_away(link.target);
                self.events.push(ReaderEvent::LinkJump { position });
            }
            Ok(None) => {}
            Err(message) => log::warn!("link: {message}"),
        }
    }

    /// Drops a link request in flight when the page or layout changes.
    pub(super) fn cancel_pending_link(&mut self) {
        self.links.pending = None;
    }

    /// Where the displayed page is, for a jump's way back.
    fn here(&self) -> Option<Place> {
        self.shown.as_ref().map(|page| Place::new(page.position.clone(), page.offset, page.generation, page.number))
    }

    /// Remembers the displayed page as the way back from leaving it `how`.
    pub(super) fn remember(&mut self, how: Leave) {
        if self.phase != Phase::Open {
            return;
        }
        if let Some(here) = self.here()
            && self.links.history.remember(here, how)
        {
            self.history_changed();
        }
    }

    /// Jumps to `position` for `why`, keeping the way back.
    pub(super) fn jump_for(&mut self, position: Position, why: ReaderJump) {
        self.reader_moves(why != ReaderJump::Seek);
        self.remember(if why == ReaderJump::Seek { Leave::Seek } else { Leave::Jump });
        self.jump_to(position);
    }

    /// Jumps to `position` as a link does, keeping the way back.
    pub(super) fn jump_away(&mut self, position: Position) {
        self.jump_for(position, ReaderJump::Link);
    }

    /// A manual seek by page or share (`go`), keeping the way back. Landing
    /// on the page already shown reaches its places at once.
    pub(super) fn seek(&mut self, go: impl FnOnce(&mut Session) -> bool) -> bool {
        let here = self.here();
        self.reader_moves(false);
        if !go(self) {
            return false;
        }
        if let Some(here) = here
            && self.links.history.remember(here, Leave::Seek)
        {
            self.history_changed();
        }
        if self
            .shown
            .as_ref()
            .is_some_and(|page| page.generation == self.cache.generation && (page.number, page.part) == self.target)
        {
            self.settle_history();
        }
        true
    }

    /// A newly presented page: counts a turn, then drops the places it reaches.
    pub(super) fn history_presented(&mut self, turned: bool) {
        if turned {
            self.links.history.turned();
        }
        self.settle_history();
    }

    /// The search trip is over; its place now behaves like any other, and
    /// closing on a remembered page drops it right away.
    pub(super) fn end_search_trip(&mut self) {
        self.links.history.end_search();
        self.settle_history();
    }

    /// Clears the return history. False when there was none.
    pub(super) fn clear_return_history(&mut self) -> bool {
        if self.phase != Phase::Open || !self.links.history.clear() {
            return false;
        }
        self.history_changed();
        true
    }

    /// Drops the places the displayed page reaches: it, and every later one.
    pub(super) fn settle_history(&mut self) {
        let Some(page) = self.shown.clone() else { return };
        let end = if page.generation != self.cache.generation {
            None
        } else if page.number + 1 >= self.pages {
            Some(u64::MAX)
        } else {
            self.cache.get(page.number + 1, 0).and_then(|next| next.offset)
        };
        let spot =
            Spot { generation: page.generation, page: page.number, position: &page.position, offset: page.offset, end };
        if self.links.history.reached(&spot) {
            self.history_changed();
        }
    }

    /// The Return button's place or label changed.
    pub(super) fn history_changed(&mut self) {
        // The engine has no pages during a layout; `Reply::Opened` asks then.
        if !self.laying_out {
            self.locate_return();
        }
        let can_go_back = !self.links.history.is_empty();
        self.events.push(ReaderEvent::Back { can_go_back });
    }

    /// Asks which page of this layout holds the newest place, when it was left
    /// in an earlier one.
    pub(super) fn locate_return(&mut self) {
        let generation = self.cache.generation;
        let Some(place) = self.links.history.last().filter(|place| place.generation != generation) else { return };
        let position = place.position.clone();
        let asked = |(request, at): &(LocateRequest, Position)| request.generation == generation && *at == position;
        if self.links.locating.as_ref().is_some_and(asked) {
            return;
        }
        self.links.next_id += 1;
        let request = LocateRequest { generation, id: self.links.next_id };
        self.links.locating = Some((request, position.clone()));
        self.send(Command::Locate { request, position: Some(position), percent: None });
    }

    /// The engine answered `locate_return`.
    pub(super) fn receive_located(&mut self, request: LocateRequest, found: Option<LocatedPage>) {
        if self.receive_offer_located(request, found.map(|found| found.page)) {
            return;
        }
        let Some((_, position)) = self.links.locating.as_ref().filter(|(asked, _)| *asked == request) else { return };
        let Some(LocatedPage { page, .. }) = found else {
            return log::warn!("the return place isn't in this layout");
        };
        self.links.history.located(position, request.generation, page);
        self.links.locating = None;
        self.history_changed();
        self.settle_history();
    }

    pub(super) fn can_go_back_state(&self) -> bool {
        self.phase == Phase::Open && !self.links.history.is_empty()
    }

    /// The return history, for the Return button.
    pub(super) fn return_history(&self) -> ReturnHistory {
        let history = &self.links.history;
        let open = self.phase == Phase::Open;
        let last = history.last().filter(|_| open);
        let page = last.filter(|place| place.generation == self.cache.generation).map(|place| place.page as u32);
        let label = last.and_then(|place| {
            let numbering = self.page_numbering();
            if place.generation == self.cache.generation {
                // Like the page's own label: a page the numbering can't name
                // (front matter, or book pages still being counted) shows its
                // screen page.
                let offset = place.offset.or_else(|| self.text.as_deref()?.opened.get(&place.position.0).copied());
                numbering.point_label(place.page, offset).or_else(|| Some(self.hidden.point_label(place.page)))
            } else if numbering.uses_generated()
                && let verso_core::document::GeneratedPages::Generated(stable) = self.stable_pages()
            {
                place.offset.map(|offset| stable.point_label(offset))
            } else {
                None
            }
        });
        ReturnHistory { places: if open { history.len() as u32 } else { 0 }, page, label, turns: history.turns() }
    }

    /// Returns to the newest remembered place. False when there is none.
    pub(super) fn go_back(&mut self) -> bool {
        if self.phase != Phase::Open {
            return false;
        }
        let Some(place) = self.links.history.pop() else {
            return false;
        };
        self.reader_moves(false);
        self.history_changed();
        self.jump_to(place.position);
        true
    }
}

/// The longest external URL the phone is asked to open.
const MAX_URL_BYTES: usize = 2048;

/// Unicode general category Cf (format characters): bidi overrides and
/// isolates, zero-width marks and the like, which can disguise where a link
/// goes. Std has no category lookup, so the ranges are listed.
fn is_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{AD}'
            | '\u{600}'..='\u{605}'
            | '\u{61C}'
            | '\u{6DD}'
            | '\u{70F}'
            | '\u{890}'..='\u{891}'
            | '\u{8E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

/// The URL to open for a link that leaves the book, or None when its scheme
/// isn't one the phone opens. A book is untrusted input and a platform
/// intent can launch any app that claims a scheme, so only web and mail
/// links leave Verso.
pub(super) fn openable_url(url: &str) -> Option<&str> {
    let url = url.trim();
    if url.len() > MAX_URL_BYTES || url.chars().any(|c| c.is_control() || is_format_char(c)) {
        return None;
    }
    let (scheme, rest) = url.split_once(':')?;
    if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
        (rest.starts_with("//") && rest.len() > 2 && !rest.chars().any(char::is_whitespace)).then_some(url)
    } else if scheme.eq_ignore_ascii_case("mailto") {
        (!rest.is_empty() && !rest.chars().any(char::is_whitespace)).then_some(url)
    } else {
        None
    }
}
