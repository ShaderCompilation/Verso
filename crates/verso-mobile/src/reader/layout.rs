//! Layouts of the open book: the settings that shape it, and the relayouts a
//! changed setting, a new screen size or the detected language ask for.

use verso_core::document::thread::Command;
use verso_core::document::typography::{TextShaping, Typography};
use verso_core::document::{ThemeColors, book_is_rtl};
use verso_core::gfx::Color;
use verso_core::library::PageProgression;
use verso_core::library::format::BookFormat;
use verso_core::page_layout::{PageLayout, PageNumbers};

use super::pages::Pages;
use super::types::{ReaderEvent, ReaderLayout, ReaderScreen, ReadingDirection, argb, theme_colors};
use super::{Phase, Session};
use crate::settings::{FixedPageView, ProgressScope, SettingsFile, Theme};

/// Pages the cache has room for: the target and the ones beside it.
const CACHED_PAGES: usize = 3;

/// Minimum usable width in density-independent pixels (dp) for two facing pages.
const MIN_SPREAD_WIDTH_DP: u64 = 600;

/// The phone settings a layout depends on.
#[derive(Clone, PartialEq)]
pub(super) struct TextSettings {
    pub(super) typography: Typography,
    pub(super) page_layout: PageLayout,
    pub(super) theme: Theme,
    pub(super) progress_scope: ProgressScope,
    pub(super) page_numbers: PageNumbers,
    pub(super) page_chars: u32,
    pub(super) fixed_view: FixedPageView,
}

impl TextSettings {
    pub(super) fn of(settings: &SettingsFile, app_dark: bool) -> Self {
        Self {
            typography: settings.typography.clone(),
            page_layout: settings.page_layout.clone(),
            theme: settings.reading_theme(app_dark),
            progress_scope: settings.progress_scope,
            page_numbers: settings.page_numbers.into(),
            page_chars: settings.page_chars,
            fixed_view: settings.fixed_view,
        }
    }
}

impl Session {
    /// The book's direction, for the two-page decision.
    pub(super) fn book_rtl(&self) -> bool {
        book_is_rtl(self.book.metadata.page_progression, &self.language.resolve())
    }

    /// The book's own turning direction before this book's Reading direction
    /// choice: a comic's view or declared direction, or the book's.
    fn automatic_rtl(&self) -> bool {
        if BookFormat::from_path(&self.book.path) != Some(BookFormat::Comic) {
            return self.book_rtl();
        }
        let chosen = self.pdf.as_ref().and_then(|view| view.direction);
        let declared = self.metadata.page_progression.or(self.book.metadata.page_progression);
        chosen.or(declared) == Some(PageProgression::Rtl)
    }

    /// Whether pages turn right to left now: the book's Reading direction
    /// override, else its own direction.
    pub(super) fn turns_rtl(&self) -> bool {
        match self.reading_direction {
            Some(PageProgression::Ltr) => false,
            Some(PageProgression::Rtl) => true,
            None => self.automatic_rtl(),
        }
    }

    /// Chooses this book's reading direction and saves it through the
    /// position writer. The text layout keeps the book's own direction,
    /// except that an RTL override falls back from two facing pages to one.
    pub(super) fn set_reading_direction(&mut self, direction: ReadingDirection) -> bool {
        if self.phase != Phase::Open {
            return false;
        }
        let wanted = direction.progression();
        if self.reading_direction == wanted {
            return false;
        }
        let before_two_pages = self.two_pages();
        self.reading_direction = wanted;
        if let Some(writer) = &self.writer {
            writer.save_direction(wanted);
        }
        if !self.fixed && self.two_pages() != before_two_pages {
            self.relayout();
        } else {
            self.announce_layout();
            if self.fixed {
                self.announce_fixed_viewport();
            }
            self.page_text_sent = None;
            self.request_page_text();
        }
        true
    }

    /// Whether the current screen is wide enough in dp for facing pages.
    fn screen_wide_for_spread(&self) -> bool {
        u64::from(self.screen.width) * 160 >= MIN_SPREAD_WIDTH_DP * u64::from(self.screen.dpi.max(1))
    }

    /// Temporary modes (search, active selection) drop facing pages back to one.
    fn two_pages_suppressed(&self) -> bool {
        self.search.active() || self.selection.suppressed()
    }

    pub(super) fn two_pages(&self) -> bool {
        self.two_pages_for(&self.applied.page_layout, &self.applied.typography)
    }

    /// Whether the book would show two pages side by side with `typography`.
    pub(super) fn two_pages_with(&self, typography: &Typography) -> bool {
        self.two_pages_for(&self.applied.page_layout, typography)
    }

    fn two_pages_for(&self, page_layout: &PageLayout, typography: &Typography) -> bool {
        let font_px = typography.font_px(self.thread.dpi() as f32);
        let (width, height) = (self.screen.width as i32, self.screen.height as i32);
        let rtl = self.book_rtl() || self.turns_rtl();
        !self.fixed
            && !self.two_pages_suppressed()
            && self.screen_wide_for_spread()
            && page_layout.effective_two_pages(width, height, font_px, rtl)
    }

    /// `page_layout` as it takes room on the page: without a header that is
    /// drawn beside the camera.
    fn on_page(&self, page_layout: &PageLayout) -> PageLayout {
        let mut page = page_layout.clone();
        page.top.on &= !self.screen.header_outside;
        page
    }

    /// The page layout handed to the engine, without a header outside the page,
    /// and with `two_pages` cleared whenever mobile's narrower-width,
    /// RTL-override, search or selection fallback applies.
    pub(super) fn effective_page_layout(&self) -> PageLayout {
        let mut page = self.on_page(&self.applied.page_layout);
        if !self.two_pages() {
            page.two_pages = false;
        }
        page
    }

    /// Saves a per-book view override for this fixed-page book and relayouts.
    pub(super) fn set_fixed_view(&mut self, view: FixedPageView) -> bool {
        if self.phase != Phase::Open || !self.fixed {
            return false;
        }
        let next = view.to_pdf_view(self.pdf.as_ref(), true);
        if self.pdf_customized && self.pdf.as_ref() == Some(&next) {
            return false;
        }
        let reset_offset =
            self.pdf.as_ref().is_some_and(|old| old.view != next.view || old.continuous != next.continuous);
        if reset_offset {
            self.anchor = verso_core::document::pdf::position(self.target.0, 0);
            self.fixed_state.clear_for_layout(false);
        } else {
            self.fixed_state.clear_for_layout(true);
        }
        self.pdf_customized = true;
        self.pdf = Some(next.clone());
        self.saved_pdf = Some(next.clone());
        if let Some(writer) = &self.writer {
            writer.save_pdf_view(next);
        }
        self.relayout();
        true
    }

    /// Clears this book's view override so it follows the shared defaults again.
    pub(super) fn reset_fixed_view(&mut self) -> bool {
        if self.phase != Phase::Open || !self.fixed || !self.pdf_customized {
            return false;
        }
        let cached = verso_core::document::pdf::PdfView {
            boxes: self.pdf.as_ref().and_then(|p| p.boxes),
            panels: self.pdf.as_ref().is_some_and(|p| p.panels),
            direction: self.pdf.as_ref().and_then(|p| p.direction),
            customized: false,
            ..Default::default()
        };
        let next = self.applied.fixed_view.to_pdf_view(Some(&cached), false);
        self.anchor = verso_core::document::pdf::position(self.target.0, 0);
        self.fixed_state.clear_for_layout(false);
        self.pdf_customized = false;
        self.pdf = Some(next);
        self.saved_pdf = Some(cached.clone());
        if let Some(writer) = &self.writer {
            writer.save_pdf_view(cached);
        }
        self.relayout();
        true
    }

    pub(super) fn announce_layout(&mut self) {
        let title = self.metadata.title.trim();
        let black_on_white =
            ThemeColors { text: Color::gray(0), background: Color::gray(255), link: None, override_book: false };
        let white_on_black =
            ThemeColors { text: Color::gray(255), background: Color::gray(0), link: None, override_book: false };
        let colors = if self.fixed {
            if self.pdf.as_ref().is_some_and(|v| v.invert) { white_on_black } else { black_on_white }
        } else {
            theme_colors(self.applied.theme).unwrap_or(black_on_white)
        };
        let fixed_view =
            self.fixed.then(|| self.pdf.as_ref().map_or(self.applied.fixed_view, FixedPageView::from_pdf_view));
        let layout = ReaderLayout {
            generation: self.cache.generation,
            title: if title.is_empty() { self.book.title() } else { title.to_owned() },
            authors: self.metadata.authors.clone(),
            pages: self.pages as u32,
            main_pages: self.hidden.main_total(self.pages) as u32,
            numbered_pages: self.numbered_pages(),
            columns: self.columns,
            fixed: self.fixed,
            fixed_view,
            fixed_customized: self.fixed && self.pdf_customized,
            rtl: self.turns_rtl(),
            direction: ReadingDirection::of(self.reading_direction),
            auto_rtl: self.automatic_rtl(),
            language: self.language.resolve(),
            publisher_fonts: self.metadata.publisher_fonts,
            text_color: argb(colors.text),
            background_color: argb(colors.background),
        };
        self.events.push(ReaderEvent::Layout { layout });
    }

    /// Starts a generation: nothing of the layout before it counts any more.
    /// A jump under way is made again once the new pages are known.
    pub(super) fn begin_layout(&mut self) {
        self.begin_layout_with(false, false);
    }

    fn begin_layout_with(&mut self, keep_search: bool, keep_selection: bool) {
        if !keep_search {
            self.reset_search_for_layout();
        }
        self.cancel_pending_link();
        self.cancel_pending_image();
        if !keep_selection {
            // A relayout ends an adjustment: its seeded selection no longer
            // belongs to the layout (a two-page fallback keeps it instead).
            self.end_highlight_adjust(false);
            self.clear_selection_state();
        }
        if self.jump != 0 {
            self.pending_jump = self.jump_destination.take();
            self.jump = 0;
            self.pending_page = None;
        } else if self.pending_page.is_none()
            && self.pages > 0
            && self.announced.as_ref().is_some_and(|(generation, page, part)| {
                *generation == self.cache.generation && (*page, *part) != self.target
            })
        {
            // A page jump whose page wasn't drawn yet: keep where it is as a
            // share of the book and land there after the new layout.
            self.pending_page = Some(self.target_share);
        }
        self.stepping = false;
        self.not_forward();
        self.laying_out = true;
        self.fixed_state.clear_for_layout(true);
        self.continuous.clear_for_layout();
        // A real layout drops previews: their replies belong to the old one.
        self.preview.clear();
        self.cache = Pages::with_max_bytes(CACHED_PAGES * self.screen.page_bytes());
        self.cache.reset(self.thread.next_generation());
        self.revisions.clear();
    }

    pub(super) fn relayout(&mut self) {
        self.relayout_with(false, false);
    }

    pub(super) fn relayout_with(&mut self, keep_search: bool, keep_selection: bool) {
        self.language.pending_relayout = false;
        if self.reopening || self.announced.is_none() {
            // The book is still opening: it opens again with these settings
            // instead. A layout says nothing when that open fails, and the
            // open's own error would be of an older generation.
            return self.send_open();
        }
        self.begin_layout_with(keep_search, keep_selection);
        let page = self.effective_page_layout();
        self.layout_two_pages = page.two_pages;
        self.send(Command::Layout {
            generation: self.cache.generation,
            typography: self.applied.typography.clone(),
            page,
            colors: theme_colors(self.applied.theme),
            position: self.anchor.clone(),
            position_layout: None,
            pdf: self.pdf.clone(),
            preview: false,
            shaping: Some(self.language.shaping(TextShaping::default())),
            language: Some(self.language.resolve()),
            rtl: Some(self.book_rtl()),
        });
    }

    pub(super) fn set_app_dark(&mut self, dark: bool) -> bool {
        if self.app_dark == dark {
            return false;
        }
        self.app_dark = dark;
        self.settings_changed()
    }

    pub(super) fn settings_changed(&mut self) -> bool {
        // While loading, the open reads them itself.
        if self.phase != Phase::Open {
            return false;
        }
        let file = self.settings.get();
        let before = std::mem::replace(&mut self.applied, TextSettings::of(&file, self.app_dark));
        let now = &self.applied;
        let (page_before, page_now) = (self.on_page(&before.page_layout), self.on_page(&now.page_layout));
        let contrast_changed = !self.fixed && now.typography.contrast != before.typography.contrast;
        let moves = if self.fixed {
            let fixed_changed = !self.pdf_customized && now.fixed_view != before.fixed_view;
            if fixed_changed {
                let next = now.fixed_view.to_pdf_view(self.pdf.as_ref(), false);
                if self.pdf.as_ref().is_some_and(|old| old.view != next.view || old.continuous != next.continuous) {
                    self.anchor = verso_core::document::pdf::position(self.target.0, 0);
                    self.fixed_state.clear_for_layout(false);
                }
                self.pdf = Some(next);
            }
            fixed_changed || page_now.moves_fixed(&page_before)
        } else {
            let rest = Typography { contrast: before.typography.contrast, ..now.typography.clone() };
            let before_two = self.two_pages_for(&before.page_layout, &before.typography);
            let now_two = self.two_pages();
            rest != before.typography
                || now.theme != before.theme
                || page_now.text_margins() != page_before.text_margins()
                || page_now.moves_fixed(&page_before)
                || now_two != before_two
        };
        let numbering_changed = before.page_numbers != now.page_numbers || before.page_chars != now.page_chars;
        let chrome_changed = before.page_layout.top.slots != now.page_layout.top.slots
            || before.page_layout.bottom.slots != now.page_layout.bottom.slots
            || before.progress_scope != now.progress_scope;
        let default_changed = std::mem::replace(&mut self.hide_notes_default, file.hide_notes) != file.hide_notes;
        let skip_changed = std::mem::replace(&mut self.skip_hidden, file.skip_hidden) != file.skip_hidden;
        if moves {
            self.relayout();
            return true;
        }
        if numbering_changed {
            self.announce_numbering();
        } else if chrome_changed {
            self.emit_chrome();
        }
        if self.hide_notes.is_none() && default_changed {
            let main_before = self.hidden.main_total(self.pages);
            let changed = self.rebuild_hidden();
            self.exclusion_changed(changed, main_before);
        }
        if skip_changed {
            self.prefetch_settled();
        }
        if contrast_changed {
            self.contrast_changed();
            true
        } else {
            false
        }
    }

    /// Contrast only changes how pages draw: pages are redrawn in the same
    /// layout and generation.
    fn contrast_changed(&mut self) {
        self.send(Command::Contrast(Typography::CONTRAST.clamp(self.applied.typography.contrast)));
        // Pages drawn at the old contrast must leave the cache; the target is
        // asked for again once no layout is under way.
        self.cache.reset(self.cache.generation);
        self.revisions.clear();
        if !self.laying_out && self.pages > 0 {
            self.request_target();
        }
    }

    pub(super) fn resize(&mut self, screen: ReaderScreen) {
        if screen.dpi != self.thread.dpi() {
            log::warn!("the engine keeps {} dpi, not {}", self.thread.dpi(), screen.dpi);
        }
        if (screen.width, screen.height) == (self.screen.width, self.screen.height) {
            // The size stays, but the header may move onto or off the page.
            let before = self.effective_page_layout();
            self.screen.header_outside = screen.header_outside;
            if self.phase == Phase::Open && self.effective_page_layout() != before {
                self.relayout();
            }
            return;
        }
        self.screen = screen;
        self.thread.configure(screen);
        if self.phase == Phase::Open {
            // The engine takes a page size only with an open, as the Kindle's
            // rotation does; crengine's cache makes it quick.
            self.reopening = true;
            self.send_open();
        }
    }

    /// The language detected from the text, saved and applied.
    pub(super) fn receive_language(&mut self) {
        let Some(detected) = self.language.receive() else { return };
        let Some(writer) = &self.writer else { return };
        writer.save_language(detected.clone());
        let look = |s: &Self| (s.language.shaping(TextShaping::default()), s.two_pages());
        let (before, before_rtl, before_auto_rtl, before_language) =
            (look(self), self.turns_rtl(), self.automatic_rtl(), self.language.resolve());
        self.language.detected = Some(detected);
        if !self.fixed && look(self) != before {
            self.language.pending_relayout = true;
            self.relayout_for_language();
        } else if (self.turns_rtl() != before_rtl
            || self.automatic_rtl() != before_auto_rtl
            || self.language.resolve() != before_language)
            && !self.laying_out
        {
            self.announce_layout();
        }
        self.prepare_dictionary();
    }

    /// Lays out for the detected language once no layout is under way.
    pub(super) fn relayout_for_language(&mut self) {
        if self.language.pending_relayout && !self.laying_out {
            self.relayout();
        }
    }
}
