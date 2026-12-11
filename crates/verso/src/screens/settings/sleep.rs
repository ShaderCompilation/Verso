//! Settings → Display → Sleep screen: what the sleep screen shows, in what
//! order, how covers and pictures fit and what shows through pictures,
//! with the pictures ready and skipped.
use std::borrow::Cow;
use std::sync::Arc;

use crate::geom::Rect;
use crate::i18n::L10n;
use crate::library::sleep;
use crate::screens::{Action, EventCx, RelayoutState, Screen};
use crate::store::{Settings, SleepBackground, SleepFit, SleepOrder, SleepShow, Store};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{PAPER, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{List, ListEvent, Pager, PagerEvent, Row as ListRow, TopBar};

use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId, SettingsScreen, save};

fn sleep_shows(l10n: L10n) -> [(SleepShow, Cow<'static, str>); 3] {
    [
        (SleepShow::BookCover, l10n.t("sleep-show-book-cover")),
        (SleepShow::Pictures, l10n.t("sleep-show-pictures")),
        (SleepShow::CoverWhileReading, l10n.t("sleep-show-cover-while-reading")),
    ]
}
fn sleep_orders(l10n: L10n) -> [(SleepOrder, Cow<'static, str>); 3] {
    [
        (SleepOrder::Shuffle, l10n.t("sleep-order-shuffle")),
        (SleepOrder::InOrder, l10n.t("sleep-order-in-order")),
        (SleepOrder::Selected, l10n.t("sleep-order-selected")),
    ]
}
fn sleep_fits(l10n: L10n) -> [(SleepFit, Cow<'static, str>); 2] {
    [(SleepFit::Fill, l10n.t("sleep-fit-fill")), (SleepFit::Fit, l10n.t("sleep-fit-fit"))]
}
fn sleep_backgrounds(l10n: L10n) -> [(SleepBackground, Cow<'static, str>); 3] {
    [
        (SleepBackground::Transparent, l10n.t("sleep-bg-transparent")),
        (SleepBackground::White, l10n.t("sleep-bg-white")),
        (SleepBackground::Black, l10n.t("sleep-bg-black")),
    ]
}
fn sleep_cover_backgrounds(l10n: L10n) -> [(SleepBackground, Cow<'static, str>); 2] {
    [(SleepBackground::White, l10n.t("sleep-bg-white")), (SleepBackground::Black, l10n.t("sleep-bg-black"))]
}

/// Display's Sleep screen row: what Show is set to.
pub(super) fn sleep_summary(s: &Settings, l10n: L10n) -> Cow<'static, str> {
    sleep_shows(l10n)
        .into_iter()
        .find(|(show, _)| *show == s.sleep_show)
        .map_or_else(|| l10n.t("sleep-show-book-cover"), |(_, name)| name)
}

fn sleep_cover_note(l10n: L10n) -> Cow<'static, str> {
    l10n.t("sleep-cover-note")
}
fn sleep_folder_note(l10n: L10n) -> Cow<'static, str> {
    l10n.t("sleep-folder-note")
}

/// The Picture row's (and the picker page's) value: the chosen name, or
/// None. A stale name is kept as it is, as a hint of what to fix.
pub(super) fn sleep_picture_value(s: &Settings, l10n: L10n) -> Cow<'static, str> {
    match &s.sleep_picture {
        Some(name) => crate::gfx::isolate_bidi(name).into_owned().into(),
        None => l10n.t("sleep-none"),
    }
}

/// The Pictures row's value, on the Sleep screen page: the order, and
/// with a picture pinned, which; then how pictures fit and what shows
/// through them. "Shuffle · Fill · Transparent", or with Selected the
/// pinned name in the order's place.
pub(super) fn options_summary(s: &Settings, l10n: L10n) -> String {
    let order = sleep_orders(l10n)
        .iter()
        .find(|(order, _)| *order == s.sleep_order)
        .map_or_else(|| l10n.t("sleep-order-shuffle").into_owned(), |(_, name)| name.clone().into_owned());
    let fit = sleep_fits(l10n)
        .iter()
        .find(|(fit, _)| *fit == s.sleep_fit)
        .map_or_else(|| l10n.t("sleep-fit-fill").into_owned(), |(_, name)| name.clone().into_owned());
    let background = sleep_backgrounds(l10n)
        .iter()
        .find(|(background, _)| *background == s.sleep_background)
        .map_or_else(|| l10n.t("sleep-bg-transparent").into_owned(), |(_, name)| name.clone().into_owned());
    if s.sleep_order == SleepOrder::Selected {
        // The pinned name is a file name, not prose: `join` would capitalise
        // its first letter (cover.png -> Cover.png), so it stays verbatim,
        // isolated for bidi like the Picture row shows it.
        let name = sleep_picture_value(s, l10n).into_owned();
        format!("{name} · {fit} · {background}")
    } else {
        super::join(&[Some(order), Some(fit), Some(background)])
    }
}

/// What the sleep screen shows: Show, with a note on the book cover or on
/// the pictures ready and skipped and where to put them, and whether the
/// cover fills the screen and what colour shows around it; then the
/// Pictures page, with how the pictures themselves are shown. (Order, Fit
/// and Background were here once; with the Picture row they no longer fit
/// a 6" screen.)
pub(super) struct SleepPage {
    env: Env,
    /// The library worker's latest pass, for the note's counts.
    pub(super) pictures: Arc<sleep::Pictures>,
}

impl SleepPage {
    pub(super) fn new(env: Env) -> Self {
        let pictures = env.store.running_library_worker().map(|w| w.sleep_pictures()).unwrap_or_default();
        Self { env, pictures }
    }

    fn store(&self) -> &Store {
        &self.env.store
    }
}

impl Page for SleepPage {
    fn id(&self) -> PageId {
        PageId::SleepScreen
    }

    fn sections(&self) -> Vec<Section> {
        let s = self.store().settings();
        let l10n = self.store().l10n();
        let cover = s.sleep_show == SleepShow::BookCover;
        let pictures = sleep_note(self.pictures.ready.len(), self.pictures.skipped, l10n);
        let cover_note = sleep_cover_note(l10n).into_owned();
        let note = if cover { cover_note.clone() } else { pictures.clone() };
        let shows = sleep_shows(l10n);
        let show_selected = choice_index(&shows, s.sleep_show);
        let cover_backgrounds = sleep_cover_backgrounds(l10n);
        let cover_background_selected = choice_index(&cover_backgrounds, s.sleep_cover_background);
        vec![
            Section::new(vec![
                Row::choice("show", l10n.t("sleep-show"), names(shows), Some(show_selected))
                    .search(l10n.t("sleep-show-search"))
                    .keywords(l10n.keywords("sleep-kw-show"))
                    .note(note)
                    .variants([cover_note, pictures]),
                Row::switch("cover_fill", l10n.t("sleep-cover-fill"), s.sleep_cover_fit == SleepFit::Fill)
                    .search(l10n.t("sleep-cover-fill-search"))
                    .keywords(l10n.keywords("sleep-kw-cover-fill")),
                Row::choice(
                    "cover_background",
                    l10n.t("sleep-cover-background"),
                    names(cover_backgrounds),
                    Some(cover_background_selected),
                )
                .search(l10n.t("sleep-cover-background-search"))
                .keywords(l10n.keywords("sleep-kw-cover-background")),
            ]),
            Section::new(vec![
                Row::link("pictures", PageId::SleepOptions.title(l10n))
                    .value(PageId::SleepOptions.summary(self.store()))
                    .opens(PageId::SleepOptions),
            ]),
        ]
    }

    /// Saves the choice and asks the library worker to prepare its cover or
    /// pictures. The Pictures row opens its page.
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if (id, event) == ("pictures", RowEvent::Tap) {
            return Action::Push(PageId::SleepOptions.open(cx.theme, cx.screen, &self.env));
        }
        let shows = [SleepShow::BookCover, SleepShow::Pictures, SleepShow::CoverWhileReading];
        let cover_backgrounds = [SleepBackground::White, SleepBackground::Black];
        let change = |s: &mut Settings| match (id, event) {
            ("cover_fill", RowEvent::Switch(on)) => s.sleep_cover_fit = if on { SleepFit::Fill } else { SleepFit::Fit },
            ("cover_background", RowEvent::Choose(i)) => s.sleep_cover_background = cover_backgrounds[i],
            ("show", RowEvent::Choose(i)) => s.sleep_show = shows[i],
            _ => {}
        };
        if super::save(self.store(), cx, "settings-what-sleep-screen", change)
            && let Some(worker) = self.store().running_library_worker()
        {
            if id == "cover_fill" || id == "cover_background" {
                worker.prepare_last_sleep_cover();
            } else {
                worker.prepare_sleep_pictures();
            }
        }
        Action::None
    }

    /// A pass finished: the note's counts.
    fn on_background(&mut self, cx: &mut EventCx) {
        if let Some(worker) = self.store().running_library_worker() {
            let pictures = worker.sleep_pictures();
            if !Arc::ptr_eq(&pictures, &self.pictures) {
                self.pictures = pictures;
                cx.redraw();
            }
        }
    }
}

/// The Pictures page, under Sleep screen: Order and the Picture it pins,
/// then how pictures fit and what shows through them — disabled for Book
/// cover (the Picture row only for Selected). Two sections, so a
/// landscape page balances its columns between them.
pub(super) struct SleepOptionsPage {
    env: Env,
}

impl SleepOptionsPage {
    pub(super) fn new(env: Env) -> Self {
        Self { env }
    }

    fn store(&self) -> &Store {
        &self.env.store
    }
}

impl Page for SleepOptionsPage {
    fn id(&self) -> PageId {
        PageId::SleepOptions
    }

    fn sections(&self) -> Vec<Section> {
        let s = self.store().settings();
        let l10n = self.store().l10n();
        let cover = s.sleep_show == SleepShow::BookCover;
        let orders = sleep_orders(l10n);
        let fits = sleep_fits(l10n);
        let backgrounds = sleep_backgrounds(l10n);
        let order_selected = choice_index(&orders, s.sleep_order);
        let fit_selected = choice_index(&fits, s.sleep_fit);
        let bg_selected = choice_index(&backgrounds, s.sleep_background);
        vec![
            Section::new(vec![
                Row::choice("order", l10n.t("sleep-order"), names(orders), Some(order_selected))
                    .search(l10n.t("sleep-order-search"))
                    .keywords(l10n.keywords("sleep-kw-order"))
                    .enabled(!cover),
                Row::link("picture", l10n.t("sleep-picture"))
                    .value(sleep_picture_value(&s, l10n))
                    .enabled(!cover && s.sleep_order == SleepOrder::Selected)
                    .opens(PageId::SleepPicture),
            ]),
            Section::new(vec![
                Row::choice("fit", l10n.t("sleep-fit"), names(fits), Some(fit_selected))
                    .search(l10n.t("sleep-fit-search"))
                    .keywords(l10n.keywords("sleep-kw-fit"))
                    .enabled(!cover),
                Row::choice("background", l10n.t("sleep-background"), names(backgrounds), Some(bg_selected))
                    .search(l10n.t("sleep-background-search"))
                    .keywords(l10n.keywords("sleep-kw-background"))
                    .note(l10n.t("sleep-background-note"))
                    .enabled(!cover),
            ]),
        ]
    }

    /// Saves the choice and asks the library worker to prepare its pictures.
    /// The Picture row opens the picker.
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if (id, event) == ("picture", RowEvent::Tap) {
            return Action::Push(PageId::SleepPicture.open(cx.theme, cx.screen, &self.env));
        }
        let orders = [SleepOrder::Shuffle, SleepOrder::InOrder, SleepOrder::Selected];
        let fits = [SleepFit::Fill, SleepFit::Fit];
        let backgrounds = [SleepBackground::Transparent, SleepBackground::White, SleepBackground::Black];
        let change = |s: &mut Settings| {
            if let (_, RowEvent::Choose(i)) = (id, event) {
                match id {
                    "order" => s.sleep_order = orders[i],
                    "fit" => s.sleep_fit = fits[i],
                    "background" => s.sleep_background = backgrounds[i],
                    _ => {}
                }
            }
        };
        if super::save(self.store(), cx, "settings-what-sleep-screen", change)
            && let Some(worker) = self.store().running_library_worker()
        {
            worker.prepare_sleep_pictures();
        }
        Action::None
    }
}

/// The picker the Picture row opens: the ready pictures, in the order the
/// worker published them, with a check on the saved one. A plain screen
/// like Language, not a page: it edits no setting but the one it saves, and
/// reads only the worker's latest published list — no folder listing,
/// statting, decoding or worker start on the UI thread.
pub(super) struct SleepPictureScreen {
    env: Env,
    screen: Rect,
    top: TopBar,
    list: List,
    pager: Pager,
    /// The worker's latest published pass.
    pub(super) pictures: Arc<sleep::Pictures>,
}

impl SleepPictureScreen {
    pub(super) fn new(t: &Theme, screen: Rect, env: Env) -> Self {
        let pictures = env.store.running_library_worker().map(|w| w.sleep_pictures()).unwrap_or_default();
        let mut top = TopBar::new(PageId::SleepPicture.title(env.store.l10n()), true);
        top.show_battery = true;
        top.place(screen, t);
        let mut this = Self { env, screen, top, list: List::new(Vec::new()), pager: Pager::new(1), pictures };
        this.reload(t);
        this
    }

    /// The list as the store and the latest published pass have it now:
    /// the ready names, a check on the saved one (a check traced by its
    /// name, at most one). With none ready, one note row nothing happens to.
    fn reload(&mut self, t: &Theme) {
        let l10n = self.env.store.l10n();
        let chosen = self.env.store.settings().sleep_picture;
        let rows: Vec<ListRow> = if self.pictures.ready.is_empty() {
            let folder = sleep_folder_note(l10n);
            let note = l10n.fmt("sleep-picture-empty", &[("folder", folder.as_ref().into())]);
            vec![ListRow::new(note).inert()]
        } else {
            let mut checked = false;
            self.pictures
                .ready
                .iter()
                .map(|ready| {
                    let row = ListRow::new(crate::gfx::isolate_bidi(&ready.name).into_owned());
                    if !checked && chosen.as_deref() == Some(ready.name.as_str()) {
                        checked = true;
                        row.check()
                    } else {
                        row
                    }
                })
                .collect()
        };
        let page = self.list.page;
        self.list = List::new(rows);
        self.list.page = page;
        let below = self.screen.split_top(t.top_bar).1;
        let pager_h = t.button_h + t.margin;
        let (list_rect, pager_rect) = (
            Rect { h: below.h - pager_h, ..below },
            Rect::new(below.x + t.margin, below.bottom() - pager_h, below.w - 2 * t.margin, t.button_h),
        );
        self.list.place(list_rect, t.row, t.margin);
        self.pager.place(pager_rect, t);
        self.pager.set(self.list.page, self.list.paging().pages());
    }

    /// Whether the row for `i` is a tappable picture: the note row of an
    /// empty list isn't one.
    fn pickable(&self, i: usize) -> bool {
        i < self.pictures.ready.len()
    }

    /// Whether `name` is the saved one now, as this screen's check should
    /// show it.
    fn is_checked(&self, name: &str) -> bool {
        self.env.store.settings().sleep_picture.as_deref() == Some(name)
    }
}

impl Screen for SleepPictureScreen {
    fn name(&self) -> &'static str {
        PageId::SleepPicture.log_name()
    }

    fn relayout_state(&self, state: &mut RelayoutState) {
        state.settings.push(SettingsScreen::Page(PageId::SleepPicture));
    }

    fn can_auto_turn(&self) -> bool {
        true
    }

    fn draw(&mut self, cx: &mut DrawCx) {
        cx.fill(self.screen, PAPER);
        self.top.draw(cx);
        self.list.draw(cx);
        if self.list.paging().pages() > 1 {
            self.pager.draw(cx);
        }
    }

    fn on_key(&mut self, _key: crate::platform::KeyAction, _cx: &mut EventCx) -> Action {
        Action::None
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        if self.top.on_gesture(&g) {
            return Action::Pop;
        }
        if self.list.paging().pages() > 1
            && let Some(PagerEvent::Changed(p)) = self.pager.on_gesture(&g)
        {
            self.list.page = p;
            self.pager.set(p, self.list.paging().pages());
            cx.redraw();
            return Action::None;
        }
        let before = self.list.visual_state();
        let event = self.list.on_gesture(&g);
        if event.is_some() || self.list.visual_state() != before {
            cx.redraw();
        }
        if let Some(ListEvent::Tapped(i)) = event
            && self.pickable(i)
        {
            let name = self.pictures.ready[i].name.as_str();
            if self.is_checked(name) {
                return Action::Pop;
            }
            let name = name.to_owned();
            if save(&self.env.store, cx, "settings-what-sleep-screen", |s| s.sleep_picture = Some(name)) {
                return Action::Pop;
            }
            // The save failed: the toast has been shown, and the check
            // redraws from what is stored.
            self.reload(cx.theme);
        }
        Action::None
    }

    /// A pass published new pictures (a pass finishing, files added over
    /// Wi-Fi while this is open): the rows follow, keeping the page.
    fn on_background(&mut self, cx: &mut EventCx) {
        if let Some(worker) = self.env.store.running_library_worker() {
            let pictures = worker.sleep_pictures();
            if !Arc::ptr_eq(&pictures, &self.pictures) {
                self.pictures = pictures;
                self.reload(cx.theme);
                cx.redraw();
            }
        }
    }
}

/// A row's choices.
fn names<T, const N: usize>(list: [(T, Cow<'static, str>); N]) -> Vec<Cow<'static, str>> {
    list.into_iter().map(|(_, name)| name).collect()
}

/// Where `value` is in a row's choices.
fn choice_index<T: PartialEq>(list: &[(T, Cow<'static, str>)], value: T) -> usize {
    list.iter().position(|(v, _)| *v == value).unwrap_or(0)
}

/// The note under Show for pictures: how many are ready and skipped, and where they go.
fn sleep_note(ready: usize, skipped: usize, l10n: L10n) -> String {
    let folder = sleep_folder_note(l10n);
    if skipped == 0 {
        l10n.fmt("sleep-pictures-note", &[("ready", ready.into()), ("folder", folder.as_ref().into())])
    } else {
        l10n.fmt(
            "sleep-pictures-note-skipped",
            &[("ready", ready.into()), ("skipped", skipped.into()), ("folder", folder.as_ref().into())],
        )
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::model::{Kind, Row};
    use super::super::screen::SettingsPage;
    use super::super::screen::tests::{back, draw, env, tap, with_cx};
    use super::*;
    use crate::geom::Rect;
    use crate::platform::Waker;
    use crate::ui::fit::SCREENS;
    use crate::ui::theme::Theme;
    use crate::ui::widgets::list::Accessory;

    /// Show's choice and its note, on the Sleep screen page.
    fn state(page: &SleepPage) -> (Option<usize>, String) {
        let sections = page.sections();
        let show = &sections[0].rows[0];
        let Kind::Choice { selected, .. } = show.kind else { panic!("Show is a choice") };
        (selected, show.note.clone().unwrap())
    }

    /// Whether Order, Fit and Background, on the Pictures page, are all
    /// enabled (or all not).
    fn options_enabled(page: &SleepOptionsPage) -> bool {
        let sections = page.sections();
        let rows: Vec<&Row> = sections.iter().flat_map(|s| &s.rows).filter(|r| r.id != "picture").collect();
        assert!(rows.windows(2).all(|w| w[0].enabled == w[1].enabled), "Order, Fit and Background alike");
        rows[0].enabled
    }

    /// The Picture row's value and whether it is enabled.
    fn picture_row(page: &SleepOptionsPage) -> (Option<String>, bool) {
        let sections = page.sections();
        let row = sections.iter().flat_map(|s| &s.rows).find(|r| r.id == "picture").expect("the Picture row");
        let Kind::Link { value, .. } = &row.kind else { panic!("Picture is a link") };
        (value.clone(), row.enabled)
    }

    fn ready(names: &[&str]) -> Arc<sleep::Pictures> {
        Arc::new(sleep::Pictures {
            ready: names
                .iter()
                .map(|name| sleep::Ready { name: (*name).to_owned(), path: PathBuf::new(), thumb: PathBuf::new() })
                .collect(),
            skipped: 0,
        })
    }

    #[test]
    fn sleep_page_saves_and_disables_order_and_fit_for_book_cover() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(167), Rect::new(0, 0, 600, 800));
        let en = L10n::default();
        assert_eq!(PageId::SleepScreen.summary(&store), "Book cover");
        let mut page = SettingsPage::new(&t, screen, store.clone(), SleepPage::new(env(&store)));
        draw(&mut page, &t, screen);
        assert_eq!(state(&page.page), (Some(0), sleep_cover_note(en).into_owned()));
        let mut options = SettingsPage::new(&t, screen, store.clone(), SleepOptionsPage::new(env(&store)));
        draw(&mut options, &t, screen);
        assert!(!options_enabled(&options.page), "Order, Fit and Background are off for Book cover");
        // Filling works for Book cover.
        let cover_fill = page.control("cover_fill");
        tap(&mut page, &t, screen, cover_fill);
        assert_eq!(store.settings().sleep_cover_fit, SleepFit::Fill);
        // Disabled rows ignore taps.
        let fit = options.control("fit").columns(2, 0)[1];
        tap(&mut options, &t, screen, fit);
        assert_eq!(store.settings().sleep_fit, SleepFit::Fill);
        // Pictures enables them and the summary shows it.
        let pictures = page.control("show").columns(3, 0)[1];
        tap(&mut page, &t, screen, pictures);
        assert_eq!(store.settings().sleep_show, SleepShow::Pictures);
        assert_eq!(state(&page.page), (Some(1), sleep_note(0, 0, en)));
        assert!(options_enabled(&options.page));
        assert_eq!(PageId::SleepScreen.summary(&store), "Pictures");
        draw(&mut options, &t, screen);
        tap(&mut options, &t, screen, fit);
        let order = options.control("order").columns(3, 0)[1];
        tap(&mut options, &t, screen, order);
        assert_eq!((store.settings().sleep_fit, store.settings().sleep_order), (SleepFit::Fit, SleepOrder::InOrder));
        let black = options.control("background").columns(3, 0)[2];
        tap(&mut options, &t, screen, black);
        assert_eq!(store.settings().sleep_background, SleepBackground::Black);
        assert_eq!(sleep_note(1, 2, en), format!("1 picture ready, 2 skipped. {}", sleep_folder_note(en)));
    }

    /// Selected enables the Picture row, Shuffle and Book cover disable it:
    /// a disabled row's tap is ignored and its search value is None.
    #[test]
    fn selected_enables_the_picture_row_and_shuffle_and_book_cover_disable_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        let en = L10n::default();
        let mut page = SettingsPage::new(&t, screen, store.clone(), SleepOptionsPage::new(env(&store)));
        draw(&mut page, &t, screen);
        // Book cover, Shuffle: Picture is off, with no name chosen yet.
        assert_eq!(picture_row(&page.page), (Some("None".into()), false));
        let picture = page.control("picture");
        assert!(matches!(tap(&mut page, &t, screen, picture).0, Action::None), "a disabled row is ignored");
        let sections = page.page.sections();
        let row = sections.iter().flat_map(|s| &s.rows).find(|r| r.id == "picture").unwrap();
        assert_eq!(row.current(en), None, "no search value while disabled");
        assert_eq!(row.opens, Some(PageId::SleepPicture), "…but still indexed as the picker page");

        // Pictures with Selected: on.
        store.update_settings(|s| (s.sleep_show, s.sleep_order) = (SleepShow::Pictures, SleepOrder::Selected)).unwrap();
        draw(&mut page, &t, screen);
        assert_eq!(picture_row(&page.page), (Some("None".into()), true));
        // join capitalizes the line, as every summary does: Selected with
        // nothing pinned reads "None".
        assert_eq!(PageId::SleepOptions.summary(&store), "None · Fill · Transparent");
        let sections = page.page.sections();
        let row = sections.iter().flat_map(|s| &s.rows).find(|r| r.id == "picture").unwrap();
        assert_eq!(row.current(en), Some("None".into()));

        // Back to Shuffle: off again, and the Pictures page's summary falls
        // back to naming the order.
        store.update_settings(|s| s.sleep_order = SleepOrder::Shuffle).unwrap();
        draw(&mut page, &t, screen);
        assert_eq!(picture_row(&page.page), (Some("None".into()), false));
        assert_eq!(PageId::SleepOptions.summary(&store), "Shuffle · Fill · Transparent");

        // Cover while reading with Selected: on (Show isn't Book cover).
        store
            .update_settings(|s| (s.sleep_show, s.sleep_order) = (SleepShow::CoverWhileReading, SleepOrder::Selected))
            .unwrap();
        draw(&mut page, &t, screen);
        assert!(picture_row(&page.page).1);
    }

    /// Cover background is White/Black only, always enabled like cover
    /// fill: choosing one saves it and asks for the last-read cover to be
    /// prepared again, never a picture pass.
    #[test]
    fn cover_background_saves_and_asks_for_a_cover_prepare() {
        use crate::library::worker::Worker;

        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let worker = Worker::stub();
        store.install_library_worker(&worker);
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        let mut page = SettingsPage::new(&t, screen, store.clone(), SleepPage::new(env(&store)));
        draw(&mut page, &t, screen);
        let background = page.control("cover_background");
        // Always enabled, like cover fill: Book cover (checked here) and
        // Pictures alike, so it can be tapped either way.
        let sections = page.page.sections();
        let row = sections.iter().flat_map(|s| &s.rows).find(|r| r.id == "cover_background").expect("Cover background");
        assert!(row.enabled);
        let white = background.columns(2, 0)[0];
        tap(&mut page, &t, screen, white);
        assert_eq!(store.settings().sleep_cover_background, SleepBackground::White);
        assert!(worker.sleep_cover_pending(), "prepares the last-read cover again");
        assert!(!worker.sleep_pictures_pending(), "no picture pass");

        // Pictures shows the row enabled too.
        store.update_settings(|s| s.sleep_show = SleepShow::Pictures).unwrap();
        draw(&mut page, &t, screen);
        let sections = page.page.sections();
        let row = sections.iter().flat_map(|s| &s.rows).find(|r| r.id == "cover_background").expect("Cover background");
        assert!(row.enabled);
        let black = page.control("cover_background").columns(2, 0)[1];
        tap(&mut page, &t, screen, black);
        assert_eq!(store.settings().sleep_cover_background, SleepBackground::Black);
        assert!(worker.sleep_cover_pending(), "still prepares the cover");
        assert!(!worker.sleep_pictures_pending(), "still no picture pass");
    }

    /// Choosing Selected keeps any saved name.
    #[test]
    fn choosing_selected_keeps_the_saved_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        store
            .update_settings(|s| {
                (s.sleep_show, s.sleep_order, s.sleep_picture) =
                    (SleepShow::Pictures, SleepOrder::InOrder, Some("cat.png".into()));
            })
            .unwrap();
        let mut page = SettingsPage::new(&t, screen, store.clone(), SleepOptionsPage::new(env(&store)));
        draw(&mut page, &t, screen);
        assert_eq!(picture_row(&page.page), (Some("cat.png".into()), false), "kept while off");
        let selected = page.control("order").columns(3, 0)[2];
        tap(&mut page, &t, screen, selected);
        assert_eq!(store.settings().sleep_order, SleepOrder::Selected);
        assert_eq!(store.settings().sleep_picture.as_deref(), Some("cat.png"), "kept");
        assert_eq!(picture_row(&page.page), (Some("cat.png".into()), true));
        assert_eq!(PageId::SleepPicture.summary(&store), "cat.png");
    }

    /// A tap on an unchecked picker row saves the name and pops; the
    /// Pictures page then shows it as the row value, Order staying Selected.
    #[test]
    fn tapping_an_unchecked_picture_saves_it_and_pops() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        store.update_settings(|s| (s.sleep_show, s.sleep_order) = (SleepShow::Pictures, SleepOrder::Selected)).unwrap();
        let mut page = SettingsPage::new(&t, screen, store.clone(), SleepOptionsPage::new(env(&store)));
        draw(&mut page, &t, screen);
        let picture_rect = page.control("picture");
        let (Action::Push(picker), _) = tap(&mut page, &t, screen, picture_rect) else {
            panic!("Picture opens the picker")
        };
        assert_eq!(picker.name(), "Sleep picture");
        // Seed the pushed picker as a finished pass would leave it, and
        // tap "dog.png".
        let mut picker = SleepPictureScreen::new(&t, screen, env(&store));
        picker.pictures = ready(&["cat.png", "dog.png"]);
        picker.reload(&t);
        draw(&mut picker, &t, screen);
        let dog = picker.list.row_rect(1);
        assert!(matches!(tap(&mut picker, &t, screen, dog).0, Action::Pop), "saving pops");
        assert_eq!(store.settings().sleep_picture.as_deref(), Some("dog.png"));
        assert_eq!(store.settings().sleep_order, SleepOrder::Selected);
        assert_eq!(picture_row(&page.page), (Some("dog.png".into()), true), "shown on the Pictures page");
        assert_eq!(PageId::SleepOptions.summary(&store), "dog.png · Fill · Transparent");
    }

    /// Tapping the checked row pops without saving.
    #[test]
    fn tapping_the_checked_picture_pops_without_saving() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        store
            .update_settings(|s| {
                s.sleep_show = SleepShow::Pictures;
                s.sleep_order = SleepOrder::Selected;
                s.sleep_picture = Some("cat.png".into());
            })
            .unwrap();
        let mut picker = SleepPictureScreen::new(&t, screen, env(&store));
        picker.pictures = ready(&["cat.png", "dog.png"]);
        picker.reload(&t);
        assert_eq!(picker.list.rows[0].accessory, Accessory::Check);
        assert_eq!(picker.list.rows[1].accessory, Accessory::None);
        draw(&mut picker, &t, screen);
        let cat = picker.list.row_rect(0);
        assert!(matches!(tap(&mut picker, &t, screen, cat).0, Action::Pop));
        assert_eq!(store.settings().sleep_picture.as_deref(), Some("cat.png"), "unchanged");
    }

    /// A failed save keeps the picker open, the check redrawn from the
    /// stored settings, and the toast shown.
    #[test]
    fn a_failed_save_keeps_the_picker_open_with_the_stored_check() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let store = Store::at(data.clone());
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        store
            .update_settings(|s| {
                s.sleep_show = SleepShow::Pictures;
                s.sleep_order = SleepOrder::Selected;
                s.sleep_picture = Some("cat.png".into());
            })
            .unwrap();
        // A directory where the temporary file goes makes every save fail.
        std::fs::create_dir_all(data.join("settings.json.tmp")).unwrap();
        let mut picker = SleepPictureScreen::new(&t, screen, env(&store));
        picker.pictures = ready(&["cat.png", "dog.png"]);
        picker.reload(&t);
        draw(&mut picker, &t, screen);
        let dog = picker.list.row_rect(1);
        let (action, toast) = tap(&mut picker, &t, screen, dog);
        assert!(matches!(action, Action::None), "the picker stays open");
        assert_eq!(toast.as_deref(), Some("Couldn't save sleep screen"));
        assert_eq!(store.settings().sleep_picture.as_deref(), Some("cat.png"), "stored unchanged");
        assert_eq!(picker.list.rows[0].accessory, Accessory::Check, "the check follows what is stored");
        assert_eq!(picker.list.rows[1].accessory, Accessory::None);
    }

    /// No running worker: the picker opens empty, without panicking, and
    /// its one note row does nothing.
    #[test]
    fn no_running_worker_opens_an_empty_picker() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        assert!(store.running_library_worker().is_none());
        let mut picker = SleepPictureScreen::new(&t, screen, env(&store));
        assert!(picker.pictures.ready.is_empty());
        assert!(picker.list.rows.iter().all(|r| r.inert), "one note row, nothing tappable");
        let note = picker.list.rows[0].label.clone();
        assert!(note.starts_with("No pictures ready yet."), "{note}");
        assert!(note.contains(&sleep_folder_note(L10n::default()).into_owned()), "{note}");
        draw(&mut picker, &t, screen);
        let row = picker.list.row_rect(0);
        assert!(matches!(tap(&mut picker, &t, screen, row).0, Action::None), "the note does nothing");
        assert!(matches!(tap(&mut picker, &t, screen, back(&t)).0, Action::Pop), "Back still pops");
    }

    /// A background pass publishing a new picture refreshes the list;
    /// one dropping the checked name clears the check while the saved
    /// name is unchanged.
    #[test]
    fn a_background_pass_refreshes_the_picker() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        store
            .update_settings(|s| {
                s.sleep_show = SleepShow::Pictures;
                s.sleep_order = SleepOrder::Selected;
                s.sleep_picture = Some("cat.png".into());
            })
            .unwrap();
        let worker = store.library_worker(Waker::new(|| {}));
        worker.set_sleep_pictures((*ready(&["cat.png"])).clone());
        let mut picker = SleepPictureScreen::new(&t, screen, env(&store));
        assert_eq!(picker.list.rows.len(), 1);
        // A pass publishes a second picture: it joins the list.
        worker.set_sleep_pictures((*ready(&["cat.png", "dog.png"])).clone());
        let mut redraw = false;
        with_cx(&t, screen, &mut redraw, |cx| picker.on_background(cx));
        assert!(redraw, "the refresh redraws");
        assert_eq!(picker.pictures.ready.len(), 2);
        assert_eq!(picker.list.rows.len(), 2);
        assert_eq!(picker.list.rows[0].accessory, Accessory::Check);
        // A pass drops the checked name: the check goes, the name stays.
        worker.set_sleep_pictures((*ready(&["dog.png"])).clone());
        with_cx(&t, screen, &mut redraw, |cx| picker.on_background(cx));
        assert_eq!(picker.list.rows.len(), 1);
        assert_eq!(picker.list.rows[0].label, "dog.png");
        assert_eq!(picker.list.rows[0].accessory, Accessory::None, "no check on what is gone");
        assert_eq!(store.settings().sleep_picture.as_deref(), Some("cat.png"), "the saved name is unchanged");
        assert_eq!(PageId::SleepPicture.summary(&store), "cat.png", "…and still shown as a hint");
    }

    /// The picker drawn at each `SCREENS` size with a long checked name:
    /// its rows fit, nothing runs off the bottom or past the right edge.
    /// (The Pictures page's own fit sweep covers the page in
    /// `settings/tests.rs`; a link value is capped at draw there.)
    #[test]
    fn the_picker_fits_every_screen_with_a_long_checked_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let long = "صورة-كتاب-مدرسة-طويلة-جداً-مع-اسم-ملف-عربي-كبير-للاختبار.png";
        store
            .update_settings(|s| {
                s.sleep_show = SleepShow::Pictures;
                s.sleep_order = SleepOrder::Selected;
                s.sleep_picture = Some(long.into());
            })
            .unwrap();
        for (w, h, dpi) in SCREENS {
            let (t, screen) = (Theme::for_dpi(dpi), Rect::new(0, 0, w, h));
            let mut picker = SleepPictureScreen::new(&t, screen, env(&store));
            let many: Vec<String> = (0..40).map(|i| format!("picture-{i}.png")).collect();
            let names: Vec<&str> = many.iter().map(String::as_str).collect();
            let mut pictures = (*ready(&names)).clone();
            pictures.ready.insert(0, sleep::Ready { name: long.into(), path: PathBuf::new(), thumb: PathBuf::new() });
            picker.pictures = Arc::new(pictures);
            picker.reload(&t);
            draw(&mut picker, &t, screen);
            assert_eq!(picker.list.rows[0].label, crate::gfx::isolate_bidi(long).into_owned());
            assert_eq!(picker.list.rows[0].accessory, Accessory::Check, "{w}x{h}");
            let content = screen.split_top(t.top_bar).1;
            let pager_h = t.button_h + t.margin;
            let bottom = if picker.list.paging().pages() > 1 { content.bottom() - pager_h } else { content.bottom() };
            for (i, _) in picker.list.paging().range(picker.list.page).enumerate() {
                let row = picker.list.row_rect(i);
                assert!(row.x >= 0 && row.right() <= w, "{w}x{h} row {i} {row:?}");
                assert!(row.y >= content.y && row.bottom() <= bottom, "{w}x{h} row {i} {row:?}");
            }
            assert!(picker.pager.rect().bottom() <= content.bottom(), "{w}x{h}");
        }
    }

    /// A long RTL name in the Picture row's value fits the Pictures page
    /// like any other row: the sweep's bounds, at the 6" sizes.
    #[test]
    fn the_sleep_page_fits_with_a_long_rtl_picture_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let long = "صورة-ذات-اسم-عربي-طويل-جداً-للاختبار-في-صف-الصورة-المحددة.png";
        store
            .update_settings(|s| {
                s.sleep_show = SleepShow::Pictures;
                s.sleep_order = SleepOrder::Selected;
                s.sleep_picture = Some(long.into());
            })
            .unwrap();
        for (w, h, dpi) in [(600, 800, 167), (800, 600, 167), (1072, 1448, 300), (1448, 1072, 300)] {
            let (t, screen) = (Theme::for_dpi(dpi), Rect::new(0, 0, w, h));
            let page = SettingsPage::new(&t, screen, store.clone(), SleepOptionsPage::new(env(&store)));
            let errors = page.fit_errors(&t, screen);
            assert!(errors.is_empty(), "{w}x{h}: {}", errors.join("; "));
        }
    }
}
