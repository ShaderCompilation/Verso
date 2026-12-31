//! The card offering a newer position from elsewhere, made on open:
//! KOReader's sidecar (the I/O thread reads it) and progress sync's server
//! (`verso-sync` pulls it, `server_sync` filters it). The rules, one offer
//! at a time and when it is offered or recorded silently, are
//! `verso_core::reader::offer`. A position on another page gets a card over
//! the page the book opened at. *Stay here*, *Go there* and turning the page
//! answer it, and only an answer records it. A menu, sheet, selection or
//! search over the page hides it until the bare page is back; the Top Drawer
//! covers it like the rest of the page. Going to another page any other way,
//! or a new layout, passes it by unanswered (`offer_passed`: KOReader's
//! comes up again unless the reader read on, `Reader::read_on`), and close,
//! sleep and quit leave it as it is: *Sync now* mustn't overwrite a position
//! nobody answered.
//! The reader's side: `koreader_checked`, `offer_server`, `offer_locate`,
//! `offer_located`, `offer_place`, `offer_passed`, `card_visible`,
//! `offer_answer`.
use super::*;
use crate::gfx::{HAlign, TextRenderer, TextStyle, Weight};
use crate::i18n::L10n;
use crate::screens::format::ago;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK2, PAPER, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind};
use std::borrow::Cow;
use unicode_segmentation::UnicodeSegmentation;
use verso_core::clock::LocalDateTime;
use verso_core::document::Position;
use verso_core::document::thread::{LocateRequest, LocatedPage};
use verso_core::geom::Rect;
#[cfg(test)]
use verso_core::koreader::Progress;
pub(super) use verso_core::reader::offer::{Located, Source};
use verso_core::sync::Remote;

/// The offer for this open, with its card while it shows.
pub(super) type Check = verso_core::reader::offer::Check<Card>;

pub(super) fn lost(l10n: L10n) -> Cow<'static, str> {
    l10n.t("offer-lost")
}

/// The name a server record's device goes by on the card and the pill.
pub(super) fn device_name(remote: &Remote, l10n: L10n) -> Cow<'_, str> {
    if remote.device.is_empty() { l10n.t("offer-another-device") } else { Cow::Borrowed(&remote.device) }
}

/// The name the card shows for `source`.
fn device(source: &Source, l10n: L10n) -> Cow<'_, str> {
    match source {
        Source::Koreader(_) => Cow::Borrowed("KOReader"),
        Source::Server(r, _) => device_name(r, l10n),
    }
}

/// `line` around the device's `name`, the name cut short with an ellipsis
/// where the whole line is wider than `room`: the place after it always
/// shows. `line` gets the name isolated from the text around it.
pub(super) fn fit_device(
    text: &mut TextRenderer,
    style: TextStyle,
    room: i32,
    name: &str,
    line: impl Fn(&str) -> String,
) -> String {
    let with = |name: &str| line(&verso_core::gfx::isolate_bidi(name));
    let mut fits = |line: &str| text.width(line, style).ceil() as i32 <= room;
    let whole = with(name);
    if fits(&whole) {
        return whole;
    }
    let cut = |end: usize| with(&format!("{}…", name[..end].trim_end()));
    let ends: Vec<usize> = name.grapheme_indices(true).map(|(at, _)| at).collect();
    let fitting = ends.partition_point(|&end| fits(&cut(end)));
    cut(ends.get(fitting.saturating_sub(1)).copied().unwrap_or(0))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Stay,
    Go,
}

/// Where an offer leads, as the bars would show it there: its page number,
/// if it has one (`Reader::offer_place`), and percentage.
pub(super) type Place = (Option<String>, u32);

fn card_title(device: &str, (label, percent): &Place, l10n: L10n) -> String {
    let (device, percent) = (("device", device.into()), ("percent", (*percent).into()));
    match label {
        Some(label) => l10n.fmt("offer-card-title", &[device, ("page", label.as_str().into()), percent]),
        None => l10n.fmt("offer-card-title-no-page", &[device, percent]),
    }
}

/// The card above the bottom bar: the device, its page and percentage in
/// Verso's layout, how long ago it was saved there, and the two answers.
pub(super) struct Card {
    pub source: Source,
    /// The source's page in layout `here.0`.
    pub found: LocatedPage,
    /// Where *Go there* jumps: the source's position, or None when it was
    /// located by its percentage (the page then).
    pub jump: Option<Position>,
    /// The page the card is shown over, as (generation, number).
    pub here: (u64, usize),
    pub detail: String,
    stay: Button,
    go: Button,
    rect: Rect,
    /// The current touch started on the card.
    touch: bool,
}
impl Card {
    /// `found` is the source's page; `now` the local time. The card is
    /// centred in `area`, at its bottom.
    pub fn new(
        source: Source,
        found: LocatedPage,
        here: (u64, usize),
        now: Option<LocalDateTime>,
        t: &Theme,
        area: Rect,
        l10n: L10n,
    ) -> Self {
        let age = now.zip(source.shown_at()).map(|(now, at)| ago(at, now, l10n));
        let ahead = found.page > here.1;
        let detail = match age {
            Some(age) => l10n.fmt(if ahead { "offer-ahead-at" } else { "offer-behind-at" }, &[("age", age.into())]),
            None => l10n.t(if ahead { "offer-ahead" } else { "offer-behind" }).into_owned(),
        };
        let w = (area.w - 2 * t.margin).min(t.mm(110.0));
        let pad = t.mm(4.0);
        // The title's line has room above its text: a smaller top padding.
        let h = t.mm(3.0) + t.mm(7.0) + t.mm(6.0) + t.mm(3.0) + t.button_h + pad;
        let rect = Rect::new(area.center().x - w / 2, area.bottom() - h, w, h);
        let button_w = ((w - 2 * pad - t.mm(3.0)) / 2).min(t.mm(36.0));
        let y = rect.bottom() - pad - t.button_h;
        let mut go = Button::new(l10n.t("offer-go-there"), ButtonKind::Primary);
        go.place(Rect::new(rect.right() - pad - button_w, y, button_w, t.button_h), t);
        let mut stay = Button::new(l10n.t("offer-stay-here"), ButtonKind::Secondary);
        stay.place(Rect::new(go.rect().x - t.mm(3.0) - button_w, y, button_w, t.button_h), t);
        let jump = if found.by_progress { None } else { source.position().cloned() };
        Self { source, found, jump, here, detail, stay, go, rect, touch: false }
    }
    /// The device and its `place`, as they fit a line `room` wide.
    fn title_in(&self, text: &mut TextRenderer, style: TextStyle, room: i32, place: &Place, l10n: L10n) -> String {
        fit_device(text, style, room, &device(&self.source, l10n), |name| card_title(name, place, l10n))
    }
    #[cfg(test)]
    pub fn rect(&self) -> Rect {
        self.rect
    }
    #[cfg(test)]
    pub fn buttons(&self) -> (Rect, Rect) {
        (self.stay.rect(), self.go.rect())
    }
    /// A touch that starts on the card belongs to it (true), and a tap on a
    /// button answers it. Touches elsewhere are the reader's.
    pub fn on_gesture(&mut self, g: &Gesture) -> (bool, Option<Answer>) {
        if let Gesture::Down(p) = *g {
            self.touch = self.rect.contains(p);
        }
        if !self.touch {
            return (false, None);
        }
        if g.ends_touch() {
            self.touch = false;
        }
        let answer = if self.go.on_gesture(g) {
            Some(Answer::Go)
        } else if self.stay.on_gesture(g) {
            Some(Answer::Stay)
        } else {
            None
        };
        (true, answer)
    }
    pub fn draw(&self, cx: &mut DrawCx, place: &Place) {
        let t = cx.theme;
        let (r, radius) = (self.rect, t.mm(2.2) as f32);
        cx.canvas.fill_rounded_rect(r.moved(t.mm(1.0), t.mm(1.0)), radius, cx.shadow_gray());
        cx.canvas.fill_rounded_rect(r, radius, PAPER);
        cx.canvas.stroke_rounded_rect(r, radius, t.border as f32, INK);
        let inner = Rect { y: r.y + t.mm(3.0), ..r.inset(t.mm(4.0)) };
        let style = t.body.weight(Weight::SemiBold);
        let title = self.title_in(cx.text, style, inner.w, place, cx.l10n);
        cx.line(&title, style, Rect::new(inner.x, inner.y, inner.w, t.mm(7.0)), HAlign::Left);
        cx.line(
            &self.detail,
            t.small.gray(INK2),
            Rect::new(inner.x, inner.y + t.mm(7.0), inner.w, t.mm(6.0)),
            HAlign::Left,
        );
        self.stay.draw(cx);
        self.go.draw(cx);
    }
}

impl Reader {
    /// The I/O thread's KOReader check arrived.
    pub(super) fn koreader_checked(
        &mut self,
        result: Result<Option<(verso_core::koreader::OnOpen, verso_core::koreader::Progress)>, String>,
        cx: &mut EventCx,
    ) {
        let had_card = self.offer.card().is_some();
        if let Some(seen) = self.offer.checked(result) {
            self.persistence.save_seen(seen);
        }
        self.offer_changed(had_card, cx);
    }
    /// A new position from the server (rules 1–3 hold): offered while the
    /// reader is still on the page it opened at, and not after a wake;
    /// otherwise it waits for the pill.
    pub(super) fn offer_server(&mut self, remote: Remote, pushed: u64, cx: &mut EventCx) {
        // The check after a wake finds the one the card still offers.
        if self.offer.card().is_some_and(|card| matches!(&card.source, Source::Server(r, _) if *r == remote)) {
            return;
        }
        let here = self.shown.as_ref().map(|p| (p.generation, p.number));
        if self.sync.woke || !self.offer.on_opened_page(here) {
            self.sync_later(remote, pushed);
            self.pill_locate();
            return;
        }
        let had_card = self.offer.card().is_some();
        if self.offer.offer(offer::Source::Server(remote, pushed)) {
            self.offer_changed(had_card, cx);
        }
    }
    /// A newer offer may have replaced the card; locate it.
    fn offer_changed(&mut self, had_card: bool, cx: &mut EventCx) {
        if had_card && self.offer.card().is_none() {
            cx.redraw();
        }
        self.offer_locate();
    }
    /// Asks the book thread for a found offer's page, once the book is open.
    /// Only in the layout it opened with: after a relayout the offer
    /// is dropped (KOReader's comes up on the next open, the server's waits).
    pub(super) fn offer_locate(&mut self) {
        if self.cache.generation != self.bars.opened {
            let dropped = self.offer.abandon();
            self.offer_dropped(dropped);
        } else if self.pages > 0
            && let Some((request, position, percent)) = self.offer.locate(self.cache.generation)
        {
            self.worker.send(Command::Locate { request, position, percent });
        }
    }
    pub(super) fn offer_located(&mut self, request: LocateRequest, found: Option<LocatedPage>, cx: &mut EventCx) {
        // The page on screen, unless a turn is under way.
        let here = (self.shown.as_ref())
            .filter(|p| self.is_target(p) && !self.pending_turn && !self.turn_pending)
            .map(|p| (p.generation, p.number));
        match self.offer.located(request, found, here, self.cache.generation) {
            offer::Located::Ignore => {}
            offer::Located::Late(source) => {
                self.offer_dropped(Some(source));
                self.pill_locate();
            }
            offer::Located::Record(source) => self.offer_record(source),
            offer::Located::Offer { source, found, here } => {
                let t = cx.theme;
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .and_then(|d| verso_core::clock::LocalDateTime::at(d.as_secs()));
                let geometry = self.page_geometry(t.dpi);
                // Above the bottom bar, or over the bottom margin.
                let bottom = geometry.bottom_bar.map_or(self.screen.bottom() - t.mm(3.0), |b| b.y - t.mm(1.5));
                let area = Rect { h: bottom - self.screen.y, ..self.screen };
                log::info!("{} position offered: p. {} of {}", source.kind(), found.page + 1, self.pages);
                let card = offer::Card::new(source, found, here, now, t, area, cx.l10n);
                self.offer.show(card);
                cx.redraw();
            }
        }
    }
    /// Main progress and the page number for `found`, as the bars would show
    /// there. Asked at each draw: the text map can come after the offer and
    /// give it its number, and the settings can change under the card.
    pub(super) fn offer_place(&self, found: &LocatedPage) -> Place {
        let label = self.page_numbering().point_label(found.page, found.offset);
        let main = self.bars.main_progress(found.progress, found.offset);
        (label, reader::book_percent(found.page, self.bars.hidden.last_main_page(self.pages), main))
    }
    /// The card's title, the device's name whole.
    #[cfg(test)]
    pub(super) fn card_title(&self) -> Option<String> {
        let card = self.offer.card()?;
        Some(card_title(&device(&card.source, self.store.l10n()), &self.offer_place(&card.found), self.store.l10n()))
    }
    /// An offer the reader moved on from: the server's waits for the pill.
    pub(super) fn offer_dropped(&mut self, source: Option<offer::Source>) {
        if let Some(offer::Source::Server(remote, pushed)) = source {
            self.sync_later(remote, pushed);
        }
    }
    /// The reader went on to another page or layout without answering the
    /// card, by Contents or a new font, say: not recorded, so the server's
    /// waits for the pill and KOReader's comes up on the next open.
    pub(super) fn offer_passed(&mut self) {
        let source = self.offer.take_card().map(|card| card.source);
        self.offer_dropped(source);
    }
    /// Records an offer as dealt with, through the position writer.
    fn offer_record(&mut self, source: offer::Source) {
        match source {
            offer::Source::Koreader(progress) => self.persistence.save_seen(progress.seen()),
            offer::Source::Server(remote, _) => self.record_sync_seen(&remote, false),
        }
    }
    /// The card shows over the page it was offered on, with nothing else
    /// over it and no jump to another page under way.
    pub(super) fn card_visible(&self) -> bool {
        let Some(card) = self.offer.card() else { return false };
        matches!(self.overlay, Overlay::None)
            && self.selection.selected.is_none()
            && !self.selection.extending
            && self.search_bar.is_none()
            && !self.layout.busy()
            && self.jump == 0
            && self.shown.as_ref().is_some_and(|p| (p.generation, p.number) == card.here && self.is_target(p))
    }
    /// Closes the card: *Go there* jumps, with the way back offered;
    /// `Stay` is *Stay here* or a page turn. Either way the position is recorded as
    /// dealt with, a server's gone to only once its page is on screen
    /// (`sync_landed`).
    pub(super) fn offer_answer(&mut self, answer: offer::Answer, cx: Option<&mut EventCx>) {
        let Some(card) = self.offer.take_card() else { return };
        let offer::Card { source, found, jump, here, .. } = *card;
        let page = (here.0 == self.cache.generation).then_some(found.page);
        // A page found by its percentage is only known in its own layout.
        let taken = cx.is_some() && answer == offer::Answer::Go && (jump.is_some() || page.is_some());
        let server = match source {
            // Recorded once its page is on screen.
            offer::Source::Server(remote, _) if taken => Some(remote),
            source => {
                self.offer_record(source);
                None
            }
        };
        let Some(cx) = cx else { return };
        if taken {
            self.jump_to_offer(page, jump, server, cx);
        }
        cx.redraw();
    }
}

/// The card over a full screen, for `screens/fit_tests.rs`.
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect, l10n: L10n) -> Vec<crate::ui::fit::Parts> {
    let progress = Progress {
        position: Position("/k".into()),
        percent: 0.62,
        status: verso_core::koreader::Status::Reading,
        modified: 100,
        status_day: None,
    };
    let found = LocatedPage { page: 213, progress: 6200, offset: None, by_progress: false };
    let card = Card::new(Source::Koreader(progress), found, (1, 4), None, t, screen, l10n);
    let (stay, go) = card.buttons();
    vec![crate::ui::fit::Parts::new("Card", card.rect(), [stay, go])]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn koreader(position: &str) -> Source {
        Source::Koreader(Progress {
            position: Position(position.into()),
            percent: 0.6,
            status: verso_core::koreader::Status::Reading,
            modified: 100,
            status_day: None,
        })
    }

    fn found(page: usize, by_progress: bool) -> LocatedPage {
        LocatedPage { page, progress: 6200, offset: None, by_progress }
    }

    #[test]
    fn the_card_says_where_and_when() {
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let at = |day| LocalDateTime::at(100).map(|d| LocalDateTime { day, ..d });
        let now = at(LocalDateTime::at(100).unwrap().day + 3);
        let area = Rect { h: 1600, ..screen };
        let l10n = L10n::default();
        let mut text = TextRenderer::new();
        let mut title = |card: &Card, label: Option<&str>| {
            card.title_in(&mut text, t.body, 2000, &(label.map(str::to_owned), 62), l10n)
        };
        let card = Card::new(koreader("/k"), found(213, false), (1, 4), now, &t, area, l10n);
        assert_eq!(title(&card, Some("214")), "KOReader: p. 214 · 62%");
        assert_eq!(title(&card, None), "KOReader: 62%");
        assert_eq!(card.detail, "3 days ago · ahead of this page");
        assert_eq!(card.rect().bottom(), 1600);
        let (stay, go) = card.buttons();
        assert!(card.rect().contains(stay.center()) && card.rect().contains(go.center()) && stay.right() < go.x);
        let card = Card::new(koreader("/k"), found(2, false), (1, 4), None, &t, area, l10n);
        assert_eq!(card.detail, "Behind this page");
        // A server's record names its device, or says it has none.
        let mut remote = Remote {
            position: None,
            percent: Some(0.62),
            device: "Phone".into(),
            device_id: "P".into(),
            timestamp: 100,
            ..Default::default()
        };
        let card = Card::new(Source::Server(remote.clone(), 0), found(213, true), (1, 4), None, &t, area, l10n);
        assert_eq!((title(&card, Some("214")).as_str(), card.jump.as_ref()), ("Phone: p. 214 · 62%", None));
        remote.device.clear();
        let card = Card::new(Source::Server(remote.clone(), 0), found(213, true), (1, 4), now, &t, area, l10n);
        assert_eq!(title(&card, Some("214")), "Another device: p. 214 · 62%");
        assert_eq!(card.detail, "3 days ago · ahead of this page");
        // Komga's record has no time to show.
        remote.undated = true;
        let card = Card::new(Source::Server(remote, 0), found(213, true), (1, 4), now, &t, area, l10n);
        assert_eq!(card.detail, "Ahead of this page");
    }

    #[test]
    fn a_long_device_name_leaves_the_place_whole() {
        let t = Theme::for_dpi(167);
        let mut text = TextRenderer::new();
        let style = t.body.weight(Weight::SemiBold);
        let place = (Some("214".to_owned()), 62);
        for (name, cut) in [
            ("Phone", false),
            ("The living room tablet with KOReader and a very long name", true),
            ("הטאבלט הגדול של המשפחה בסלון עם שם ארוך מאוד מאוד מאוד", true),
            ("Tablet👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧👩‍👩‍👧", true),
        ] {
            for &l10n in crate::i18n::locales() {
                let remote = Remote { device: name.into(), percent: Some(0.62), timestamp: 100, ..Default::default() };
                let area = Rect::new(0, 0, 600, 750);
                let card = Card::new(Source::Server(remote, 0), found(213, true), (1, 4), None, &t, area, l10n);
                let room = card.rect().w - 2 * t.mm(4.0);
                let title = card.title_in(&mut text, style, room, &place, l10n);
                assert!(text.width(&title, style).ceil() as i32 <= room, "{title}");
                // All but the name is as in any other title.
                let rest = card_title("\n", &place, l10n);
                let (before, after) = rest.split_once('\n').unwrap();
                let shown = title.strip_prefix(before).and_then(|s| s.strip_suffix(after)).expect(&title);
                let shown = shown.trim_start_matches('\u{2068}').trim_end_matches('\u{2069}');
                assert_eq!(shown.ends_with('…'), cut, "{title}");
                assert!(name.starts_with(shown.trim_end_matches('…')) && shown.chars().count() > 4, "{title}");
            }
        }
    }
}
