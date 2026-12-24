//! Settings → Display → Full refresh: how often the whole screen flashes to
//! clear ghosting, counted in book pages (`page_flash`, the reader's own
//! cadence) and in screen changes outside the reader (`screen_flash`, the
//! app's: a screen opened or closed, a page of a list).
use std::borrow::Cow;

use crate::app_store::{Settings, Store};
use crate::i18n::L10n;
use crate::screens::{Action, EventCx};

use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{PageId, join, save};

/// Full-flash intervals offered for both counts (0 = never).
const FLASH_CHOICES: [u32; 5] = [1, 3, 6, 12, 0];

/// The offered choice closest to `every`, for hand-edited settings.
pub(super) fn flash_choice(every: u32) -> usize {
    if every == 0 {
        return FLASH_CHOICES.len() - 1;
    }
    (0..FLASH_CHOICES.len() - 1).min_by_key(|&i| FLASH_CHOICES[i].abs_diff(every)).unwrap_or(2)
}

/// "full refresh every 6 pages", for Display's summary and this page's row.
pub(super) fn pages_summary(s: &Settings, l10n: L10n) -> String {
    match FLASH_CHOICES[flash_choice(s.page_flash)] {
        0 => l10n.t("display-summary-no-refresh").into_owned(),
        1 => l10n.t("display-summary-refresh-every-page").into_owned(),
        n => l10n.count("display-summary-refresh-every-pages", n as usize),
    }
}

/// The page's row value: the book pages, then the screens when they flash.
pub(super) fn summary(s: &Settings, l10n: L10n) -> String {
    let screens = match FLASH_CHOICES[flash_choice(s.screen_flash)] {
        0 => None,
        n => Some(l10n.count("refresh-summary-screens", n as usize)),
    };
    join(&[Some(pages_summary(s, l10n)), screens])
}

/// The options of a choice row, the first named for what is counted.
fn options(first: Cow<'static, str>, l10n: L10n) -> [Cow<'static, str>; 5] {
    [
        first,
        l10n.t("refresh-every-3"),
        l10n.t("dark-refresh-every-6"),
        l10n.t("dark-refresh-every-12"),
        l10n.t("dark-refresh-never"),
    ]
}

pub(super) struct RefreshPage {
    store: Store,
}

impl RefreshPage {
    pub(super) fn new(store: Store) -> Self {
        Self { store }
    }
}

impl Page for RefreshPage {
    fn id(&self) -> PageId {
        PageId::Refresh
    }

    fn sections(&self) -> Vec<Section> {
        let s = self.store.settings();
        let l10n = self.store.l10n();
        vec![
            Section::new(vec![
                Row::choice(
                    "pages",
                    l10n.t("refresh-pages"),
                    options(l10n.t("display-refresh-every-page"), l10n),
                    Some(flash_choice(s.page_flash)),
                )
                .proportional()
                .search(l10n.t("refresh-pages-search"))
                .note(l10n.t("display-full-refresh-note"))
                .keywords(l10n.keywords("display-kw-flash")),
            ]),
            Section::new(vec![
                Row::choice(
                    "screens",
                    l10n.t("refresh-screens"),
                    options(l10n.t("refresh-every-screen"), l10n),
                    Some(flash_choice(s.screen_flash)),
                )
                .proportional()
                .search(l10n.t("refresh-screens-search"))
                .note(l10n.t("refresh-screens-note"))
                .keywords(l10n.keywords("display-kw-flash")),
            ]),
        ]
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        match (id, event) {
            ("pages", RowEvent::Choose(i)) => {
                save(&self.store, cx, "settings-what-page-refresh", |s| s.page_flash = FLASH_CHOICES[i]);
            }
            ("screens", RowEvent::Choose(i)) => {
                save(&self.store, cx, "settings-what-screen-refresh", |s| s.screen_flash = FLASH_CHOICES[i]);
            }
            _ => {}
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::SettingsPage;
    use super::super::screen::tests::{draw, tap};
    use super::*;
    use crate::ui::theme::Theme;
    use verso_core::geom::Rect;

    #[test]
    fn rows_save_both_counts_and_the_value_names_them() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        let mut page = SettingsPage::new(&t, screen, store.clone(), RefreshPage::new(store.clone()));
        draw(&mut page, &t, screen);
        assert_eq!(PageId::Refresh.summary(&store), "No full refresh");
        let every_3 = page.control("pages").columns(FLASH_CHOICES.len(), 0)[1];
        tap(&mut page, &t, screen, every_3);
        let every = page.control("screens").columns(FLASH_CHOICES.len(), 0)[0];
        tap(&mut page, &t, screen, every);
        let s = store.settings();
        assert_eq!((s.page_flash, s.screen_flash), (3, 1));
        assert_eq!(PageId::Refresh.summary(&store), "Full refresh every 3 pages · menus every screen");
        // A hand-edited value shows as the nearest offered.
        store.update_settings(|s| s.screen_flash = 5).unwrap();
        assert_eq!(PageId::Refresh.summary(&store), "Full refresh every 3 pages · menus every 6 screens");
    }
}
