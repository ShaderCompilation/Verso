//! Phone reading furniture over the core reader rules: stable book pages,
//! page numbering across labels, both progress fractions, ticks and time left.
//! The values are structured; Kotlin words, formats and lays them out.

use verso_core::document::thread::Page;
use verso_core::document::{GeneratedPages, PageNumbering, StablePages};
use verso_core::page_layout::PageNumbers;
use verso_core::reader::chrome::{
    chapter_page, chapter_progress, chapter_range, chapter_tick_points, chars_left, main_pages_left, time_left,
};
use verso_core::reader::{book_percent, chapter_title, main_progress};

use super::types::{ReaderChrome, ReaderEvent};
use super::{Phase, Session};

impl Session {
    /// The book's title as bars show it: metadata, else the file's title.
    pub(super) fn show_title(&self) -> String {
        let title = self.metadata.title.trim();
        if title.is_empty() { self.book.title() } else { title.to_owned() }
    }

    /// Latches this open's picture-book decision once the text map and page
    /// count are known: true means screen pages (no text or under 100 chars a
    /// screen page). A relayout keeps the decision.
    pub(super) fn latch_stable_screen(&mut self) {
        if self.stable_screen.is_some() || self.fixed {
            return;
        }
        let Some(text) = self.text.as_deref() else { return };
        if self.pages == 0 {
            return;
        }
        let pages = self.pages as u64 * u64::from(self.columns.max(1));
        self.stable_screen = Some(text.length == 0 || text.length / pages < 100);
    }

    /// Generated page mode inputs for this book: publisher list wins, then a
    /// PDF or a latched picture book uses screen pages; waiting until known.
    pub(super) fn stable_pages(&self) -> GeneratedPages {
        if self.fixed || !self.page_map.is_empty() {
            return GeneratedPages::Screen;
        }
        let Some(text) = self.text.as_deref() else { return GeneratedPages::Waiting };
        match self.stable_screen {
            None => GeneratedPages::Waiting,
            Some(true) => GeneratedPages::Screen,
            Some(false) => {
                GeneratedPages::Generated(StablePages { length: text.length, chars: self.applied.page_chars })
            }
        }
    }

    pub(super) fn page_numbering(&self) -> PageNumbering<'_> {
        PageNumbering {
            map: &self.page_map,
            mode: self.applied.page_numbers,
            hidden: &self.hidden,
            stable: self.stable_pages(),
        }
    }

    /// Text offset for a drawn page's generated label: the engine's offset,
    /// else the open's saved offset by position.
    pub(super) fn page_offset(&self, page: &Page) -> Option<u64> {
        page.offset.or_else(|| self.text.as_deref().and_then(|text| text.opened.get(&page.position.0).copied()))
    }

    /// Total in the selected numbering for Go-to validation and its label.
    /// Zero while generated pages wait or a publisher map has no numeric total.
    pub(super) fn numbered_pages(&self) -> u32 {
        if self.pages == 0 {
            return 0;
        }
        let screen_total = |s: &Self| s.hidden.main_total(s.pages).min(u32::MAX as usize) as u32;
        if self.applied.page_numbers == PageNumbers::Screen {
            return screen_total(self);
        }
        if !self.page_map.is_empty() {
            return self.page_map.total_label().and_then(|label| label.parse::<u32>().ok()).unwrap_or(0);
        }
        match self.stable_pages() {
            GeneratedPages::Screen => screen_total(self),
            GeneratedPages::Waiting => 0,
            GeneratedPages::Generated(stable) => stable.total().min(u64::from(u32::MAX)) as u32,
        }
    }

    /// Moves the target to the user's 1-based number in the active numbering,
    /// recording a manual seek in the return history. Generated book pages
    /// ask the engine for the first screen page at or after that offset so
    /// books with many pictures land on the right page.
    pub(super) fn go_to_numbered_page(&mut self, number: u32) -> bool {
        if !self.laid_out() || number == 0 {
            return false;
        }
        let total = self.numbered_pages();
        if total == 0 || number > total {
            return false;
        }
        if self.applied.page_numbers == PageNumbers::Book
            && self.page_map.is_empty()
            && let GeneratedPages::Generated(stable) = self.stable_pages()
            && stable.length > 0
        {
            let offset = u64::from(number.saturating_sub(1)) * u64::from(stable.chars.max(1));
            self.remember(super::history::Leave::Seek);
            self.jump_to_offset(offset);
            return true;
        }
        let raw = self.raw_page_for_number(number);
        self.seek(|s| s.go_to(raw.min(s.pages.saturating_sub(1)), 0, false))
    }

    fn raw_page_for_number(&self, number: u32) -> usize {
        if self.applied.page_numbers == PageNumbers::Book
            && !self.page_map.is_empty()
            && let Some(page) = self.page_map.screen_page_for_number(number)
        {
            return page;
        }
        self.hidden.main_page((number - 1) as usize, self.pages)
    }

    /// Characters of main text left from `page` to the end of its chapter or
    /// the book; None until the page's offset is known and the text map has
    /// text.
    fn chars_left(&self, page: &Page, chapter_scope: bool) -> Option<u64> {
        let here = self.hidden.main_offset(self.page_offset(page)?);
        chars_left(&self.toc, self.text.as_deref(), &self.hidden, page.number, here, chapter_scope)
    }

    /// The values for one page's header, footer, progress bar and time left.
    pub(super) fn build_chrome(&self, page: &Page) -> ReaderChrome {
        let title = self.show_title();
        let chapter_name =
            chapter_title(&self.toc, page.number).map(|name| name.into_owned()).unwrap_or_else(|| title.clone());
        let progress = main_progress(&self.hidden, self.text.as_deref(), page.progress, page.offset);
        let last_main = self.hidden.last_main_page(self.pages);
        let percent = book_percent(page.number, last_main, progress);
        let book_progress = if page.number >= last_main { 10_000 } else { progress.min(10_000) };
        let chapter_progress = chapter_progress(&self.toc, &self.hidden, page.number, self.pages);
        let offset = self.page_offset(page);
        let (page_label, page_total_label) = {
            let numbering = self.page_numbering();
            let mut label = numbering.point_label(page.number, offset).unwrap_or_default();
            let total = numbering.position_label(page.number, offset, self.pages).unwrap_or_default();
            // On the book's last screen page the generated position label
            // reads its total before the last generated page starts; the
            // bare page number agrees with it.
            if numbering.uses_generated()
                && page.number + 1 >= self.pages
                && let GeneratedPages::Generated(stable) = self.stable_pages()
            {
                label = stable.total().to_string();
            }
            (label, total)
        };
        let (_, chapter_end) = chapter_range(&self.toc, page.number, self.pages);
        let pages_left_chapter = main_pages_left(&self.hidden, page.number, chapter_end) as u32;
        let pages_left_book = main_pages_left(&self.hidden, page.number, self.pages) as u32;
        let speed = self.speed.value();
        let chapter_minutes = time_left(self.chars_left(page, true), pages_left_chapter as usize, speed).minutes;
        let book_minutes = time_left(self.chars_left(page, false), pages_left_book as usize, speed).minutes;
        let place = chapter_page(&self.toc, &self.hidden, page.number, self.pages);
        let ticks = chapter_tick_points(&self.toc, self.text.as_deref(), &self.hidden, self.pages);
        ReaderChrome {
            generation: self.cache.generation,
            title,
            authors: self.metadata.authors.clone(),
            chapter: chapter_name,
            page: page.number as u32,
            pages: self.pages as u32,
            page_label,
            page_total_label,
            chapter_page: place.number as u32,
            chapter_pages: place.count as u32,
            pages_left_chapter,
            pages_left_book,
            chapter_minutes,
            book_minutes,
            percent,
            book_progress,
            chapter_progress,
            ticks,
        }
    }

    pub(super) fn emit_chrome_for(&mut self, page: &Page) {
        let chrome = self.build_chrome(page);
        self.events.push(ReaderEvent::Chrome { chrome });
    }

    /// Announces the current target page's furniture, when one is loaded.
    pub(super) fn emit_chrome(&mut self) {
        if self.phase != Phase::Open {
            return;
        }
        let page =
            self.target_page().or_else(|| self.shown.clone().filter(|page| page.generation == self.cache.generation));
        if let Some(page) = page {
            self.emit_chrome_for(&page);
        }
    }

    /// Page numbering or settings that label pages changed without moving
    /// text: announce new layout totals, Contents labels, page label, chrome
    /// and search labels. During a layout, wait for its first page.
    pub(super) fn announce_numbering(&mut self) {
        if self.phase != Phase::Open || self.laying_out || self.pages == 0 {
            if self.phase == Phase::Open && self.laying_out {
                self.numbering_pending = true;
            }
            return;
        }
        self.numbering_pending = false;
        self.announce_layout();
        self.announce_contents();
        if let Some(page) = self.target_page() {
            let described = self.describe(&page);
            self.events.push(ReaderEvent::Page { page: described });
            self.emit_chrome_for(&page);
        }
        self.refresh_search_labels();
        self.tell_offer();
        if self.can_go_back_state() {
            self.history_changed();
        }
    }
}
