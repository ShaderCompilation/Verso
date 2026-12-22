//! The page stream viewer: a catalogue book's pages read over OPDS-PSE,
//! one picture per request, each fitted to the screen as a whole page.
//! Nothing is written to the library: pages live in a small memory cache
//! (the one showing and the next few), and the server keeps the reading
//! position, which it hands back as `pse:lastRead`.
//!
//! Fetches run on the catalogue's fetch threads (`worker::Service`), the
//! current page on one mailbox and the read-ahead on another, so a page
//! turn never waits behind a prefetch. A missing page (404) is the end of
//! the stream: servers that stream on across chapters give a large
//! `pse:count` and stop answering where the book runs out.
//!
//! Servers record the reading position from the pages requested (Kavita,
//! Komga, KOReader's progress), so the read-ahead runs the server's place
//! ahead of the reader's. Closing the viewer requests the page showing
//! once more, so the last page the server saw is the one being read.

use std::sync::Arc;

use super::sheet::StreamStart;
use super::worker::{Ask, FetchFail, Got, Service, Worker};
use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::library::covers::CoverImage;
use crate::opds::feed::Stream;
use crate::platform::wifi::Hold;
use crate::platform::{KeyAction, RefreshMode, Waker};
use crate::screens::{Action, EventCx, Screen};
use crate::ui::gesture::{Direction, Gesture};
use crate::ui::theme::{INK, INK2, PAPER, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind};

/// Pages fetched ahead of the one showing.
const AHEAD: u32 = 2;
/// Decoded pages kept: the one showing, one behind, and the read-ahead.
const CACHED: usize = 5;
/// Page turns between cleaning flashes: manga pages ghost quickly.
const FLASH_EVERY: u32 = 6;

pub(super) struct StreamViewer {
    screen: Rect,
    title: String,
    stream: Stream,
    current: Worker,
    ahead: Worker,
    /// The page showing, 0-based.
    page: u32,
    /// Decoded pages by number, oldest first.
    cache: Vec<(u32, Arc<CoverImage>)>,
    /// The current mailbox's request in flight: its id and page.
    pending: Option<(u64, u32)>,
    pending_ahead: Option<(u64, u32)>,
    /// The first page the server doesn't have, once a fetch has met it.
    end: Option<u32>,
    /// Why the showing page couldn't be fetched.
    error: Option<String>,
    menu: Option<Menu>,
    turns: u32,
    /// Wi-Fi held in Automatic mode while the viewer is open.
    hold: Option<Hold>,
    service: Arc<Service>,
    waker: Waker,
}

/// The overlay a tap in the middle opens: back, and a page to go to.
struct Menu {
    target: u32,
    back: Button,
    steps: [(Button, i64); 4],
    go: Button,
    top: Rect,
    bottom: Rect,
    value_rect: Rect,
}

impl StreamViewer {
    pub(super) fn new(
        t: &Theme,
        screen: Rect,
        title: String,
        stream: Stream,
        start: StreamStart,
        service: Arc<Service>,
        waker: Waker,
    ) -> Self {
        let page = match start {
            StreamStart::Resume => stream.last_read.unwrap_or(1).saturating_sub(1).min(stream.count - 1),
            StreamStart::First | StreamStart::Pick => 0,
        };
        let mut this = Self {
            screen,
            title,
            current: Worker::new(service.clone(), waker.clone()),
            ahead: Worker::new(service.clone(), waker.clone()),
            waker,
            page,
            cache: Vec::new(),
            pending: None,
            pending_ahead: None,
            end: None,
            error: None,
            menu: None,
            turns: 0,
            hold: service.hold_wifi(),
            service,
            stream,
        };
        if start == StreamStart::Pick {
            this.open_menu(t);
        }
        this.fetch();
        this
    }

    fn cached(&self, page: u32) -> Option<&Arc<CoverImage>> {
        self.cache.iter().find(|(n, _)| *n == page).map(|(_, p)| p)
    }

    fn keep(&mut self, page: u32, image: CoverImage) {
        self.cache.retain(|(n, _)| *n != page);
        self.cache.push((page, Arc::new(image)));
        // Drop the pages furthest from the one showing first.
        while self.cache.len() > CACHED {
            let showing = self.page;
            let far = (0..self.cache.len()).max_by_key(|&i| self.cache[i].0.abs_diff(showing)).unwrap_or(0);
            self.cache.remove(far);
        }
    }

    fn ask(&self, page: u32) -> Ask {
        Ask::Page {
            url: self.stream.page_url(page, self.screen.w as u32),
            width: self.screen.w as u32,
            height: self.screen.h as u32,
        }
    }

    fn exists(&self, page: u32) -> bool {
        page < self.stream.count && self.end.is_none_or(|end| page < end)
    }

    /// Requests the showing page if it isn't here or on its way, then the
    /// next ones on the read-ahead mailbox.
    fn fetch(&mut self) {
        let page = self.page;
        let on_way = self.pending.is_some_and(|(_, p)| p == page) || self.pending_ahead.is_some_and(|(_, p)| p == page);
        if self.cached(page).is_none() && !on_way {
            let id = self.current.request(self.ask(page));
            self.pending = Some((id, page));
        }
        self.fetch_ahead();
    }

    fn fetch_ahead(&mut self) {
        if self.pending_ahead.is_some() {
            return;
        }
        let next = (self.page + 1..=self.page + AHEAD)
            .find(|&n| self.exists(n) && self.cached(n).is_none() && self.pending.is_none_or(|(_, p)| p != n));
        if let Some(n) = next {
            let id = self.ahead.request(self.ask(n));
            self.pending_ahead = Some((id, n));
        }
    }

    fn go_to(&mut self, page: u32, cx: &mut EventCx) {
        if page == self.page {
            return;
        }
        self.page = page;
        self.error = None;
        self.turns += 1;
        self.fetch();
        self.present(cx);
    }

    fn turn(&mut self, forward: bool, cx: &mut EventCx) {
        if forward {
            if !self.exists(self.page + 1) {
                cx.toast(cx.l10n.t("stream-end"), None);
                return;
            }
            self.go_to(self.page + 1, cx);
        } else if self.page > 0 {
            self.go_to(self.page - 1, cx);
        }
    }

    /// Redraws for a new page: a picture page flashes clean every few
    /// turns, else turns like a book's page.
    fn present(&mut self, cx: &mut EventCx) {
        if self.cached(self.page).is_some() && self.turns.is_multiple_of(FLASH_EVERY) {
            cx.refresh(self.screen, RefreshMode::Clean);
        } else {
            cx.refresh(self.screen, RefreshMode::Page);
        }
    }

    fn open_menu(&mut self, t: &Theme) {
        let s = self.screen;
        let gap = t.mm(3.0);
        let top = Rect::new(s.x, s.y, s.w, t.top_bar);
        let mut back = Button::new("", ButtonKind::Secondary);
        back.place(Rect::new(s.x + t.margin, top.y + (top.h - t.button_h) / 2, t.button_h * 2, t.button_h), t);
        let bottom_h = gap + t.button_h + gap + t.button_h + gap;
        let bottom = Rect::new(s.x, s.bottom() - bottom_h, s.w, bottom_h);
        let inner = s.w - 2 * t.margin;
        let step_w = (inner - 4 * gap) / 6;
        let row = bottom.y + gap;
        let mut x = s.x + t.margin;
        let place = |label: &str, delta: i64, x: &mut i32| {
            let mut b = Button::new(label, ButtonKind::Secondary);
            b.place(Rect::new(*x, row, step_w, t.button_h), t);
            *x += step_w + gap;
            (b, delta)
        };
        let minus10 = place("−10", -10, &mut x);
        let minus1 = place("−1", -1, &mut x);
        let value_rect = Rect::new(x, row, step_w * 2, t.button_h);
        x += step_w * 2 + gap;
        let plus1 = place("+1", 1, &mut x);
        let plus10 = place("+10", 10, &mut x);
        let mut go = Button::new("", ButtonKind::Primary);
        go.place(Rect::new(s.x + t.margin, row + t.button_h + gap, inner, t.button_h), t);
        self.menu = Some(Menu {
            target: self.page,
            back,
            steps: [minus10, minus1, plus1, plus10],
            go,
            top,
            bottom,
            value_rect,
        });
    }

    fn last_page(&self) -> u32 {
        self.end.unwrap_or(self.stream.count).min(self.stream.count).saturating_sub(1)
    }

    /// A gesture while the menu is open.
    fn menu_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        let last = self.last_page();
        let Some(menu) = &mut self.menu else { return Action::None };
        cx.redraw();
        if menu.back.on_gesture(g) {
            return Action::Pop;
        }
        for (button, delta) in &mut menu.steps {
            if button.on_gesture(g) {
                menu.target = (menu.target as i64 + *delta).clamp(0, last as i64) as u32;
                return Action::None;
            }
        }
        if menu.go.on_gesture(g) {
            let target = menu.target;
            self.menu = None;
            cx.refresh(self.screen, RefreshMode::Ui);
            self.go_to(target, cx);
            return Action::None;
        }
        // A tap on the page itself closes the menu.
        if let Gesture::Tap(p) = g
            && !menu.top.contains(*p)
            && !menu.bottom.contains(*p)
        {
            self.menu = None;
            cx.refresh(self.screen, RefreshMode::Ui);
        }
        Action::None
    }

    fn receive(&mut self, cx: &mut EventCx) {
        if let Some((id, result)) = self.current.receive()
            && self.pending.is_some_and(|(p, _)| p == id)
        {
            let (_, page) = self.pending.take().expect("checked");
            self.settle(page, result, cx);
        }
        if let Some((id, result)) = self.ahead.receive()
            && self.pending_ahead.is_some_and(|(p, _)| p == id)
        {
            let (_, page) = self.pending_ahead.take().expect("checked");
            self.settle(page, result, cx);
        }
        self.fetch_ahead();
    }

    fn settle(&mut self, page: u32, result: Result<Got, FetchFail>, cx: &mut EventCx) {
        let showing = page == self.page;
        match result {
            Ok(Got::Page(image)) => {
                self.keep(page, *image);
                if showing {
                    self.error = None;
                    self.present(cx);
                }
            }
            Ok(_) => {}
            Err(FetchFail::NotFound) => {
                self.end = Some(self.end.map_or(page, |e| e.min(page)));
                if showing {
                    if page > 0 {
                        // Ran off the end: back to the last page there is.
                        self.page = page - 1;
                        cx.toast(cx.l10n.t("stream-end"), None);
                        self.fetch();
                        self.present(cx);
                    } else {
                        self.error = Some(FetchFail::NotFound.message(cx.l10n));
                        cx.redraw();
                    }
                }
            }
            Err(e) => {
                if showing {
                    self.error = Some(e.message(cx.l10n));
                    cx.redraw();
                }
            }
        }
    }
}

impl Screen for StreamViewer {
    fn fills_canvas(&self) -> bool {
        true
    }

    fn allows_top_drawer(&self) -> bool {
        self.menu.is_some()
    }

    fn draw(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let s = self.screen;
        cx.fill(s, PAPER);
        if let Some(image) = self.cached(self.page).cloned() {
            let (w, h) = image.dimensions();
            let rect = Rect::new(s.x + (s.w - w as i32) / 2, s.y + (s.h - h as i32) / 2, w as i32, h as i32);
            image.blit(cx.canvas, rect);
        } else {
            let line = match &self.error {
                Some(error) => format!("{error}\n\n{}", cx.l10n.t("stream-tap-retry")),
                None => cx.l10n.fmt("stream-loading", &[("page", (self.page + 1).into())]),
            };
            let rect = Rect::new(s.x + t.margin, s.y + s.h / 3, s.w - 2 * t.margin, s.h / 3);
            cx.paragraph(&line, t.body.gray(INK2), rect, HAlign::Center);
        }
        let Some(menu) = &mut self.menu else { return };
        cx.fill(menu.top, PAPER);
        cx.hline(menu.top.bottom() - t.border, menu.top.x, menu.top.right(), t.border, INK);
        menu.back.label = cx.l10n.t("common-close").into_owned();
        menu.back.draw(cx);
        let title_x = menu.back.rect().right() + t.margin;
        let title = Rect::new(title_x, menu.top.y, menu.top.right() - t.margin - title_x, menu.top.h);
        let heading = format!("{} · {}", self.title, cx.l10n.fmt("stream-page", &[("page", (self.page + 1).into())]));
        cx.line(&heading, t.heading, title, HAlign::Left);
        cx.fill(menu.bottom, PAPER);
        cx.hline(menu.bottom.y, menu.bottom.x, menu.bottom.right(), t.border, INK);
        for (button, _) in &menu.steps {
            button.draw(cx);
        }
        cx.line(&(menu.target + 1).to_string(), t.heading, menu.value_rect, HAlign::Center);
        menu.go.label = cx.l10n.fmt("stream-go", &[("page", (menu.target + 1).into())]);
        menu.go.draw(cx);
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        if self.menu.is_some() {
            return self.menu_gesture(&g, cx);
        }
        match g {
            Gesture::Swipe { dir: Direction::Left, .. } => self.turn(true, cx),
            Gesture::Swipe { dir: Direction::Right, .. } => self.turn(false, cx),
            Gesture::Tap(p) => {
                let third = self.screen.w / 3;
                if self.error.is_some() && self.cached(self.page).is_none() {
                    // Any tap tries the page again.
                    self.error = None;
                    self.pending = None;
                    self.fetch();
                    cx.redraw();
                } else if p.x < self.screen.x + third {
                    self.turn(false, cx);
                } else if p.x >= self.screen.right() - third {
                    self.turn(true, cx);
                } else {
                    self.open_menu(cx.theme);
                    cx.redraw();
                }
            }
            _ => {}
        }
        Action::None
    }

    fn on_key(&mut self, key: KeyAction, cx: &mut EventCx) -> Action {
        if self.menu.is_none() {
            self.turn(key == KeyAction::PageNext, cx);
        }
        Action::None
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        self.receive(cx);
    }

    fn busy(&self) -> bool {
        self.pending.is_some()
    }

    fn on_leave(&mut self) {
        self.ahead.cancel();
        self.current.cancel();
        if self.exists(self.page) {
            self.service.touch(self.stream.page_url(self.page, self.screen.w as u32), self.waker.clone());
        }
    }

    fn on_sleep(&mut self) {
        self.hold = None;
    }

    fn on_wake(&mut self, _now: std::time::Instant) {
        self.hold = self.service.hold_wifi();
    }
}

#[cfg(test)]
mod tests;
