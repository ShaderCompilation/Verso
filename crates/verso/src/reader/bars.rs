//! What the reader's top and bottom bars show, and how three items share a
//! bar's width. Drawing lives in `screens::reader::bars`.
use super::TextMap;
use super::book_percent;
use super::hidden::{Hidden, PageNumber};
use super::reading_info::ReadingInfo;
use crate::home_card::HomeItem;
use crate::i18n::L10n;
use crate::screens::format;
use std::borrow::Cow;
use verso_core::clock::LocalTime;
use verso_core::device::Battery;
use verso_core::document::{GeneratedPages, PageMap, TocEntry};
use verso_core::page_layout::BarItem;
use verso_core::reader::chrome;

/// What the bar items are computed from: the displayed page, the book, and
/// the clock and battery as of the last reader redraw.
#[derive(Default)]
pub struct BarData<'a> {
    pub toc: &'a [TocEntry],
    pub title: &'a str,
    pub author: &'a str,
    /// Zero-based page number.
    pub page: usize,
    pub pages: usize,
    /// Share of the book's text before this page, in hundredths of a percent.
    pub progress: u32,
    /// Characters of text before this page, when known.
    pub offset: Option<u64>,
    /// The original reading position during and after a reflow, until navigation.
    pub label_anchor: Option<u64>,
    /// Chapter starts in the text; None until the book thread sends them.
    pub text: Option<&'a TextMap>,
    /// Active hidden ranges for main-text progress, ticks and time left,
    /// and hidden pages for main page numbers and counts.
    pub hidden: Option<&'a Hidden>,
    /// `chrome::chapter_starts` as the reader keeps it between draws; None
    /// works them out.
    pub ticks: Option<&'a [f32]>,
    /// Reading speed in characters per second; None hides time left.
    pub speed: Option<f32>,
    /// `speed` is a typical one, not yet the reader's: time left shows "~".
    pub speed_estimated: bool,
    /// A PDF or comic, which never gets a text map: time left goes by pages.
    pub fixed: bool,
    /// The publisher's page map, when the book has one.
    pub page_map: Option<&'a PageMap>,
    /// Generated pages for a book without a publisher page list: screen
    /// pages, the text map still to come, or generated pages.
    pub stable: GeneratedPages,
    pub clock: Option<LocalTime>,
    pub battery: Option<Battery>,
    /// The page is a preview of tried text settings: screen page numbers
    /// and counts are the old layout's, so the items built on them are
    /// hidden until the full layout lands. A generated *Book page* is
    /// layout-independent and still shows.
    pub pages_stale: bool,
    /// The interface language the values are worded in.
    pub l10n: L10n,
}

/// An item's text in two parts. `head` may end in "…" when space is short;
/// `tail` always shows in full. Short items have only a tail. The battery
/// item also has an icon before its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemText {
    pub head: String,
    pub tail: String,
    pub battery: Option<Battery>,
}
impl ItemText {
    pub fn short(text: String) -> Self {
        Self { tail: text, ..Self::default() }
    }
    fn title(text: &str) -> Self {
        Self { head: text.to_owned(), ..Self::default() }
    }
}

impl BarData<'_> {
    /// What Home keeps of this page.
    pub fn reading_info(&self) -> ReadingInfo {
        let chapter = self.chapter();
        let capped = |s: String| s.chars().take(ReadingInfo::MAX_CHARS).collect();
        ReadingInfo {
            chapter_head: capped(chapter.head),
            chapter_tail: capped(chapter.tail),
            left: self.chapter_pages_left(),
            chapter_page: self.text(BarItem::PageInChapter).map(|t| t.tail).unwrap_or_default(),
            page_total: self.hidden().label(self.page, self.pages),
            book_page: self.text(BarItem::BookPage).map(|t| t.tail),
            chapter_minutes: self.minutes_left(true),
            book_minutes: self.minutes_left(false),
            estimated: self.speed_estimated || self.time_by_pages(),
        }
    }

    /// The text for `item` on Home, where the bars have only the interface
    /// language to work with: everything about the book comes from `info`,
    /// saved with its last presented position. Series and Synopsis have no
    /// bar wording, so Home words them in the screens layer
    /// (`screens::books::continue_card`).
    pub fn home_text(&self, item: HomeItem, info: Option<&ReadingInfo>) -> Option<ItemText> {
        Some(match item.bar_item()? {
            BarItem::ChapterTitle => {
                ItemText { head: info?.chapter_head.clone(), tail: info?.chapter_tail.clone(), battery: None }
            }
            BarItem::ChapterPagesLeft => ItemText {
                head: info?.chapter_head.clone(),
                tail: format!(
                    "{} · {}",
                    info?.chapter_tail,
                    self.l10n.count("reader-bar-chapter-pages-left", info?.left)
                ),
                battery: None,
            },
            BarItem::PagesLeft => ItemText::short(self.l10n.count("reader-bar-pages-left", info?.left)),
            BarItem::PageInChapter => ItemText::short(info?.chapter_page.clone()),
            BarItem::PageTotal => ItemText::short(info?.page_total.clone()),
            BarItem::BookPage => ItemText::short(info?.book_page.clone()?),
            BarItem::TimeLeftChapter | BarItem::TimeLeftBook => {
                let info = info?;
                let (minutes, key) = if item == HomeItem::TimeLeftChapter {
                    (info.chapter_minutes?, "reader-bar-time-left-chapter")
                } else {
                    (info.book_minutes?, "reader-bar-time-left-book")
                };
                let time = self.duration(minutes, info.estimated);
                ItemText::short(self.l10n.fmt(key, &[("time", time.into())]))
            }
            // The other bar items (titles, percent, clocks, battery) are not
            // offered on Home, and `bar_item` above never maps to them.
            _ => return None,
        })
        .filter(|t| !t.head.is_empty() || !t.tail.is_empty())
    }

    /// The name of the chapter around the page. Before the first chapter it
    /// is the book's. A part leading the name is the head, so it gives way
    /// first; the chapter's own title stays in the tail.
    fn chapter(&self) -> ItemText {
        let Some(i) = super::chapter(self.toc, self.page) else { return ItemText::title(&self.book_title()) };
        let name = super::chapter_name(self.toc, i);
        match name.parent {
            Some(parent) => ItemText {
                head: parent.into_owned(),
                tail: if name.title.is_empty() {
                    String::new()
                } else {
                    format!("{}{}", super::ChapterName::SEPARATOR, name.title)
                },
                battery: None,
            },
            None => ItemText::title(name.title),
        }
    }
    fn book_title(&self) -> Cow<'_, str> {
        if self.title.trim().is_empty() { self.l10n.t("reader-book-fallback") } else { Cow::Borrowed(self.title) }
    }
    /// Generated pages, when there's no publisher page list to win. A
    /// publisher list wins, so the book reads screen pages here.
    fn generated(&self) -> GeneratedPages {
        if self.page_map.is_some_and(|m| !m.is_empty()) { GeneratedPages::Screen } else { self.stable }
    }
    /// The hidden pages and ranges; none when the reader gave none.
    pub fn hidden(&self) -> &Hidden {
        self.hidden.unwrap_or(Hidden::none())
    }
    /// The last main page: the one that reads 100% and fills the line.
    fn last_main(&self) -> usize {
        self.hidden().last_main_page(self.pages)
    }
    fn chapter_pages_left(&self) -> usize {
        let (_, end) = chrome::chapter_range(self.toc, self.page, self.pages);
        chrome::main_pages_left(self.hidden(), self.page, end)
    }
    /// The book percentage; the last main page always reads 100%.
    pub fn percent(&self) -> u32 {
        book_percent(self.page, self.last_main(), self.progress)
    }

    /// The book progress as a fraction, for the progress line.
    pub fn fraction(&self) -> f32 {
        if self.page >= self.last_main() { 1.0 } else { self.progress.min(10_000) as f32 / 10_000.0 }
    }

    /// The text for `item`, or None for items that show nothing yet.
    pub fn text(&self, item: BarItem) -> Option<ItemText> {
        if self.pages_stale {
            match item {
                BarItem::Page | BarItem::PageTotal | BarItem::PagesLeft | BarItem::PageInChapter => return None,
                BarItem::BookPage if !matches!(self.generated(), GeneratedPages::Generated(_)) => return None,
                BarItem::ChapterPagesLeft => return Some(self.chapter()),
                _ => {}
            }
        }
        Some(match item {
            BarItem::ChapterTitle => self.chapter(),
            BarItem::ChapterPagesLeft => {
                let mut text = self.chapter();
                let left = self.l10n.count("reader-bar-chapter-pages-left", self.chapter_pages_left());
                text.tail = format!("{} · {left}", text.tail);
                text
            }
            BarItem::BookTitle => ItemText::title(&self.book_title()),
            BarItem::Author => ItemText::title(self.author.trim()),
            BarItem::PagesLeft => ItemText::short(self.l10n.count("reader-bar-pages-left", self.chapter_pages_left())),
            BarItem::PageInChapter => {
                let place = chrome::chapter_page(self.toc, self.hidden(), self.page, self.pages);
                let text = format!("{} / {}", place.number, place.count);
                ItemText::short(if place.hidden { format!("[{text}]") } else { text })
            }
            BarItem::Percent => ItemText::short(format!("{}%", self.percent())),
            BarItem::Page => match self.hidden().page_number(self.page) {
                PageNumber::Main(n) => ItemText::short(n.to_string()),
                PageNumber::Hidden { index, .. } => ItemText::short(format!("[{index}]")),
            },
            BarItem::PageTotal => ItemText::short(self.hidden().label(self.page, self.pages)),
            BarItem::BookPage => match self.page_map.filter(|m| !m.is_empty()) {
                Some(map) => ItemText::short(map.format_bar(self.page)?),
                None => match self.generated() {
                    // Generated pages: blank while the offset is unknown,
                    // never the screen pages. The book's last page reads the
                    // total, as elsewhere; not in a preview, whose page and
                    // count are the old layout's.
                    GeneratedPages::Generated(stable) => ItemText::short(stable.position_label(
                        self.label_anchor.or(self.offset)?,
                        !self.pages_stale && self.pages > 0 && self.page + 1 >= self.pages,
                    )),
                    // The text map is outstanding: blank until it arrives,
                    // instead of showing screen pages and then flipping.
                    GeneratedPages::Waiting => return None,
                    GeneratedPages::Screen => return self.text(BarItem::PageTotal),
                },
            },
            BarItem::TimeLeftChapter => ItemText::short(
                self.l10n.fmt("reader-bar-time-left-chapter", &[("time", self.time_left(true)?.into())]),
            ),
            BarItem::TimeLeftBook => {
                ItemText::short(self.l10n.fmt("reader-bar-time-left-book", &[("time", self.time_left(false)?.into())]))
            }
            BarItem::Clock24 => ItemText::short(self.clock?.h24()),
            BarItem::Clock12 => ItemText::short(crate::screens::format::clock_h12(self.clock?, self.l10n)),
            BarItem::Battery => {
                let battery = self.battery?;
                ItemText { battery: Some(battery), ..ItemText::short(format!("{}%", battery.percent)) }
            }
        })
        .filter(|t| !t.head.is_empty() || !t.tail.is_empty())
    }

    /// Characters of text from this page's start to the end of its chapter
    /// (`chapter`) or of the book. The chapter is the one the bar names.
    pub fn chars_left(&self, chapter: bool) -> Option<u64> {
        let hidden = self.hidden();
        let main_len = hidden.main_length(self.text?.length);
        let here = match self.offset {
            Some(raw) => hidden.main_offset(raw),
            // `self.progress` is already main progress.
            None => (u128::from(main_len) * u128::from(self.progress.min(10_000)) / 10_000) as u64,
        };
        chrome::chars_left(self.toc, self.text, hidden, self.page, here, chapter)
    }
    /// The book has no text to time, not just no text map yet.
    fn time_by_pages(&self) -> bool {
        self.fixed || self.text.is_some_and(|t| t.length == 0)
    }
    fn minutes_left(&self, chapter: bool) -> Option<u64> {
        if self.time_by_pages() {
            let end = if chapter { chrome::chapter_range(self.toc, self.page, self.pages).1 } else { self.pages };
            let left = chrome::main_pages_left(self.hidden(), self.page, end);
            return (!self.pages_stale).then(|| chrome::fallback_minutes(left).into());
        }
        let speed = self.speed.filter(|s| *s > 0.0)?;
        let seconds = self.chars_left(chapter)? as f32 / speed;
        Some((seconds / 60.0).round() as u64)
    }
    fn time_left(&self, chapter: bool) -> Option<String> {
        Some(self.duration(self.minutes_left(chapter)?, self.speed_estimated || self.time_by_pages()))
    }
    fn duration(&self, minutes: u64, estimated: bool) -> String {
        let left = format::duration(minutes as f32 * 60.0, self.l10n);
        if estimated && minutes > 0 { format!("~{left}") } else { left }
    }
}

/// One slot's width needs: the least it can show (a short item in full, or
/// a title's tail) and its full width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    pub min: i32,
    pub full: i32,
}

/// Widths for the left, centre and right items of a bar `width` wide. Short
/// items always get their full width; titles take what's left. A centre item
/// is centred, so each side gets at most half of the rest, minus `gap`.
pub fn fit(slots: [Option<Need>; 3], width: i32, gap: i32) -> [i32; 3] {
    let [left, centre, right] = slots;
    let take = |s: Option<Need>, cap: i32| s.map_or(0, |n| n.full.min(cap.max(n.min)));
    match centre {
        Some(c) => {
            // A centre title lets side titles have a quarter each to begin with.
            let first_cap = if c.min < c.full { (width - 2 * gap) / 4 } else { (width - c.full) / 2 - gap };
            let side = take(left, first_cap).max(take(right, first_cap));
            let centre_w = c.full.min(c.min.max(width - 2 * (side + gap)));
            let cap = (width - centre_w) / 2 - gap;
            [take(left, cap), centre_w, take(right, cap)]
        }
        None => {
            let both = left.is_some() && right.is_some();
            let avail = width - if both { gap } else { 0 };
            // What the other side keeps for itself: a title at most half.
            let keeps = |s: Option<Need>| take(s, avail / 2);
            [take(left, avail - keeps(right)), 0, take(right, avail - keeps(left))]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use verso_core::document::{Position, StablePages};

    fn toc() -> Vec<TocEntry> {
        let entry = |title: &str, level, page| TocEntry {
            title: title.into(),
            level,
            page,
            position: Position("/p".into()),
            y: None,
        };
        vec![entry("One", 1, 2), entry("Detail", 3, 4), entry("Two", 2, 10), entry("Three", 1, 15)]
    }
    fn data(toc: &[TocEntry], page: usize) -> BarData<'_> {
        BarData { toc, title: "Dune", author: "Frank Herbert", page, pages: 20, progress: 3712, ..BarData::default() }
    }
    fn text(d: &BarData, item: BarItem) -> String {
        d.text(item).map(|t| t.head + &t.tail).unwrap_or_default()
    }

    #[test]
    fn items_describe_the_page() {
        let toc = toc();
        let d = data(&toc, 7);
        assert_eq!(text(&d, BarItem::ChapterTitle), "Detail");
        assert_eq!(
            d.text(BarItem::ChapterPagesLeft).unwrap(),
            ItemText { head: "Detail".into(), tail: " · 2 pages left".into(), battery: None }
        );
        assert_eq!(text(&d, BarItem::BookTitle), "Dune");
        assert_eq!(text(&d, BarItem::Author), "Frank Herbert");
        assert_eq!(text(&d, BarItem::PagesLeft), "2 pages left");
        // Deeper TOC levels (e.g. level 3 chapters in omnibuses) count: page 7 of 4..10 is 4 / 6.
        assert_eq!(text(&d, BarItem::PageInChapter), "4 / 6");
        assert_eq!(text(&d, BarItem::Percent), "37%");
        assert_eq!(text(&d, BarItem::PageTotal), "8 / 20");
        let d = data(&toc, 9);
        assert_eq!(text(&d, BarItem::PagesLeft), "0 pages left");
        assert_eq!(text(&d, BarItem::PageInChapter), "6 / 6");
        let d = data(&toc, 8);
        assert_eq!(text(&d, BarItem::PagesLeft), "1 page left");
        // The last chapter runs to the end; the last page reads 100%.
        let d = data(&toc, 19);
        assert_eq!(text(&d, BarItem::ChapterPagesLeft), "Three · 0 pages left");
        assert_eq!(text(&d, BarItem::Percent), "100%");
        assert_eq!(text(&d, BarItem::PageInChapter), "5 / 5");
    }

    #[test]
    fn hidden_pages_count_main_pages_and_show_their_place_in_brackets() {
        use crate::reader::hidden::Hidden;
        // Notes on pages 12–14 (the end of Two) and 18–19 (the book's end):
        // 15 main pages, the last one page 17.
        let toc = toc();
        let hidden = Hidden::default().with_pages(20, [12..15, 18..20]);
        let at = |page| BarData { hidden: Some(&hidden), ..data(&toc, page) };
        let items = |page| {
            let d = at(page);
            [BarItem::PageTotal, BarItem::BookPage, BarItem::PageInChapter, BarItem::PagesLeft, BarItem::Percent]
                .map(|item| text(&d, item))
        };
        // Main pages count main pages only.
        assert_eq!(items(7), ["8 / 15", "8 / 15", "4 / 6", "2 pages left", "37%"]);
        assert_eq!(items(11), ["12 / 15", "12 / 15", "2 / 2", "0 pages left", "37%"]);
        assert_eq!(items(16), ["14 / 15", "14 / 15", "2 / 3", "1 page left", "37%"]);
        assert_eq!(text(&at(11), BarItem::ChapterPagesLeft), "Two · 0 pages left");
        // A hidden page shows its place in its run and the main text's
        // percentage before it.
        assert_eq!(items(13), ["[2 / 3]", "[2 / 3]", "[2 / 3]", "0 pages left", "37%"]);
        assert_eq!(text(&at(13), BarItem::ChapterPagesLeft), "Two · 0 pages left");
        // The last main page and the notes after it read 100% and fill the line.
        assert_eq!(items(17), ["15 / 15", "15 / 15", "3 / 3", "0 pages left", "100%"]);
        assert_eq!(items(19), ["[2 / 2]", "[2 / 2]", "[2 / 2]", "0 pages left", "100%"]);
        assert_eq!((at(16).fraction(), at(17).fraction(), at(18).fraction()), (0.3712, 1.0, 1.0));
    }

    #[test]
    fn stale_pages_hide_page_numbers_and_counts_only() {
        use verso_core::document::PageMapEntry;
        let (toc, map) = (toc(), PageMap { entries: vec![PageMapEntry { label: "12".into(), page: 7 }] });
        let d = BarData {
            page_map: Some(&map),
            clock: Some(LocalTime { hour: 14, minute: 41 }),
            battery: Some(Battery { percent: 82, charging: false }),
            pages_stale: true,
            ..data(&toc, 7)
        };
        for item in [BarItem::PageTotal, BarItem::PagesLeft, BarItem::PageInChapter, BarItem::BookPage] {
            assert_eq!(d.text(item), None, "{item:?}");
        }
        // The chapter keeps its title without the pages left.
        assert_eq!(d.text(BarItem::ChapterPagesLeft), Some(ItemText::title("Detail")));
        let fresh = BarData { pages_stale: false, ..d };
        for item in [
            BarItem::ChapterTitle,
            BarItem::BookTitle,
            BarItem::Author,
            BarItem::Percent,
            BarItem::Clock24,
            BarItem::Clock12,
            BarItem::Battery,
        ] {
            assert_eq!(BarData { pages_stale: true, ..fresh }.text(item), fresh.text(item), "{item:?}");
        }
        // A generated Book page doesn't depend on the layout, so it shows
        // during the preview; without an offset it stays blank.
        let stable = StablePages { length: 20_000, chars: 1_800 };
        let d = BarData {
            stable: GeneratedPages::Generated(stable),
            offset: Some(7_000),
            pages_stale: true,
            ..data(&toc, 7)
        };
        assert_eq!(text(&d, BarItem::BookPage), "4 / 12");
        assert_eq!(text(&BarData { offset: None, ..d }, BarItem::BookPage), "", "no offset, no label");
        assert_eq!(text(&d, BarItem::PageTotal), "", "screen pages stay hidden");
    }

    #[test]
    fn book_page_formats_page_map_and_falls_back_to_page_total_when_empty() {
        use verso_core::document::PageMapEntry;
        let toc = toc();
        let map = PageMap {
            entries: vec![
                PageMapEntry { label: "iv".into(), page: 2 },
                PageMapEntry { label: "12".into(), page: 7 },
                PageMapEntry { label: "13".into(), page: 7 },
                PageMapEntry { label: "340".into(), page: 19 },
            ],
        };
        let at = |page| BarData { page_map: Some(&map), ..data(&toc, page) };
        assert_eq!(at(0).text(BarItem::BookPage), None, "clean slot before first marker");
        assert_eq!(text(&at(2), BarItem::BookPage), "iv");
        assert_eq!(text(&at(7), BarItem::BookPage), "12–13 / 340");
        assert_eq!(text(&at(8), BarItem::BookPage), "13 / 340");
        // Empty or absent page map without generated pages (e.g.
        // PDFs/comics) falls back to PageTotal.
        let empty = PageMap::default();
        assert_eq!(text(&BarData { page_map: Some(&empty), ..data(&toc, 7) }, BarItem::BookPage), "8 / 20");
        assert_eq!(text(&data(&toc, 7), BarItem::BookPage), "8 / 20");
        // With generated pages: the offset and length give the label, and
        // while either is unknown it stays blank instead of falling back.
        let stable = StablePages { length: 20_000, chars: 1_800 };
        let at = |page, offset| BarData { stable: GeneratedPages::Generated(stable), offset, ..data(&toc, page) };
        assert_eq!(text(&at(7, Some(0)), BarItem::BookPage), "1 / 12");
        assert_eq!(text(&at(7, Some(7_000)), BarItem::BookPage), "4 / 12");
        assert_eq!(text(&at(18, Some(17_000)), BarItem::BookPage), "10 / 12");
        assert_eq!(text(&at(19, Some(17_000)), BarItem::BookPage), "12 / 12", "the book's last page reads the total");
        assert_eq!(at(7, None).text(BarItem::BookPage), None, "unknown offset: blank, not screen pages");
        // While the text map is outstanding the bar waits blank; screen
        // pages show only where generated pages don't apply.
        let waiting = BarData { stable: GeneratedPages::Waiting, ..data(&toc, 7) };
        assert_eq!(waiting.text(BarItem::BookPage), None, "waiting for the text map: blank");
        assert_eq!(
            text(&BarData { stable: GeneratedPages::Waiting, pages_stale: true, ..data(&toc, 7) }, BarItem::BookPage),
            "",
            "waiting through a preview too"
        );
        // The publisher's pages win over generated ones.
        let both = BarData {
            page_map: Some(&map),
            stable: GeneratedPages::Generated(stable),
            offset: Some(7_000),
            ..data(&toc, 7)
        };
        assert_eq!(text(&both, BarItem::BookPage), "12–13 / 340");
    }

    #[test]
    fn a_numbered_chapter_keeps_its_number_and_lets_the_part_give_way() {
        let entry = |title: &str, level, page| TocEntry { title: title.into(), level, page, ..toc()[0].clone() };
        let toc = vec![entry("Дело о поющей девушке", 1, 0), entry("Глава 1", 2, 2), entry("Глава 2", 2, 6)];
        let d = data(&toc, 7);
        let head = "Дело о поющей девушке".to_owned();
        assert_eq!(
            d.text(BarItem::ChapterTitle),
            Some(ItemText { head: head.clone(), tail: " · Глава 2".into(), battery: None })
        );
        let tail = " · Глава 2 · 12 pages left".into();
        assert_eq!(d.text(BarItem::ChapterPagesLeft), Some(ItemText { head, tail, battery: None }));
    }

    #[test]
    fn before_the_first_chapter_the_book_stands_in() {
        let toc = toc();
        let d = data(&toc, 0);
        assert_eq!(text(&d, BarItem::ChapterTitle), "Dune");
        assert_eq!(text(&d, BarItem::ChapterPagesLeft), "Dune · 1 page left");
        assert_eq!(text(&d, BarItem::PageInChapter), "1 / 2");
        let untitled = BarData { title: " ", author: "", ..data(&[], 3) };
        assert_eq!(text(&untitled, BarItem::ChapterTitle), "Book");
        assert_eq!(text(&untitled, BarItem::PagesLeft), "16 pages left");
        assert_eq!(untitled.text(BarItem::Author), None, "an empty item shows nothing");
    }

    #[test]
    fn live_items_show_nothing_without_a_value() {
        let toc = toc();
        for item in
            [BarItem::TimeLeftChapter, BarItem::TimeLeftBook, BarItem::Clock24, BarItem::Clock12, BarItem::Battery]
        {
            assert_eq!(data(&toc, 5).text(item), None, "{item:?}");
        }
    }

    #[test]
    fn clocks_and_battery() {
        let toc = toc();
        let d = BarData {
            clock: Some(LocalTime { hour: 14, minute: 41 }),
            battery: Some(Battery { percent: 82, charging: true }),
            ..data(&toc, 5)
        };
        assert_eq!(text(&d, BarItem::Clock24), "14:41");
        assert_eq!(text(&d, BarItem::Clock12), "2:41 PM");
        let battery = d.text(BarItem::Battery).unwrap();
        assert_eq!(battery.tail, "82%");
        assert_eq!(battery.battery, Some(Battery { percent: 82, charging: true }), "drawn with its icon");
    }

    /// Chapters One (page 2), Detail (4), Two (10), Three (15) start at these
    /// offsets in a 20 000-character book.
    fn text_map() -> TextMap {
        let starts = [("one", 2_000), ("detail", 4_000), ("two", 10_000), ("three", 15_000)];
        TextMap {
            length: 20_000,
            starts: starts.into_iter().map(|(p, o)| (p.to_owned(), o)).collect(),
            ..TextMap::default()
        }
    }
    fn toc_with_positions() -> Vec<TocEntry> {
        let mut toc = toc();
        for (entry, position) in toc.iter_mut().zip(["one", "detail", "two", "three"]) {
            entry.position = Position(position.into());
        }
        toc
    }

    #[test]
    fn chars_left_start_at_the_page_offset_else_at_its_main_progress() {
        let (toc, map) = (toc_with_positions(), text_map());
        // 500 characters inside chapter One and all of Three are left out:
        // 14 500 are main, and raw 3 600 is main 3 100.
        let hidden = Hidden::new([(3_000, 3_500), (15_000, 20_000)]);
        let d = BarData {
            offset: Some(3_600),
            text: Some(&map),
            hidden: Some(&hidden),
            progress: hidden.main_progress(3_600, map.length),
            ..data(&toc, 3)
        };
        assert_eq!((d.chars_left(true), d.chars_left(false)), (Some(400), Some(11_400)));
        let estimated = BarData { offset: None, ..d };
        assert_eq!(estimated.chars_left(false), Some(11_402), "from 21.37%");
        assert_eq!(BarData { text: None, ..d }.chars_left(false), None, "nothing before the map arrives");
    }

    #[test]
    fn home_matches_the_reader_without_the_open_book() {
        let (mut toc, map) = (toc_with_positions(), text_map());
        // Numbered, so its part leads the name and gives way first.
        toc[1].title = "IV".into();
        let d =
            BarData { offset: Some(7000), text: Some(&map), speed: Some(20.0), speed_estimated: true, ..data(&toc, 7) };
        let info = d.reading_info();
        let home = BarData::default();
        for item in HomeItem::ALL {
            let reader = item.bar_item().and_then(|i| d.text(i));
            assert_eq!(home.home_text(item, Some(&info)), reader, "{item:?}");
        }
        assert_eq!(home.home_text(HomeItem::ChapterPagesLeft, None), None);
        // Home words Series and Synopsis itself; the bars have no text for them.
        assert_eq!(home.home_text(HomeItem::Series, Some(&info)), None);
        assert_eq!(home.home_text(HomeItem::Synopsis, Some(&info)), None);
        // An empty name takes no line.
        assert_eq!(home.home_text(HomeItem::ChapterTitle, Some(&ReadingInfo::default())), None);
        toc[1].title = "é".repeat(5_000);
        assert_eq!(data(&toc, 7).reading_info().chapter_head.chars().count(), ReadingInfo::MAX_CHARS);
    }

    #[test]
    fn time_left_needs_a_speed() {
        let (toc, map) = (toc_with_positions(), text_map());
        let d = BarData { offset: Some(7_000), text: Some(&map), speed: Some(20.0), ..data(&toc, 7) };
        // 3 000 characters at 20 per second: 2.5 minutes, shown rounded.
        assert_eq!(text(&d, BarItem::TimeLeftChapter), "3 min left in chapter");
        assert_eq!(text(&d, BarItem::TimeLeftBook), "11 min left in book");
        let slow = BarData { speed: Some(0.5), ..d };
        assert_eq!(text(&slow, BarItem::TimeLeftBook), "7 h 13 min left in book");
        let end = BarData { offset: Some(20_000), text: Some(&map), speed: Some(20.0), ..data(&toc, 19) };
        assert_eq!(text(&end, BarItem::TimeLeftBook), "< 1 min left in book");
        // A typical speed stands in until the reader's own is known.
        let typical = BarData { speed_estimated: true, ..d };
        assert_eq!(text(&typical, BarItem::TimeLeftChapter), "~3 min left in chapter");
        let typical_end = BarData { speed_estimated: true, ..end };
        assert_eq!(text(&typical_end, BarItem::TimeLeftBook), "< 1 min left in book");
        let russian = crate::i18n::locale("ru");
        assert_eq!(text(&BarData { l10n: russian, ..typical }, BarItem::TimeLeftChapter), "~3 мин до конца главы");
        assert_eq!(text(&BarData { l10n: russian, ..typical_end }, BarItem::TimeLeftBook), "< 1 мин до конца книги");
        let unknown = BarData { speed: None, ..BarData { offset: Some(7_000), text: Some(&map), ..data(&toc, 7) } };
        assert_eq!(unknown.text(BarItem::TimeLeftChapter), None);
    }

    #[test]
    fn a_book_with_no_text_estimates_time_left_by_pages() {
        let (toc, map) = (toc_with_positions(), TextMap::default());
        let at = || BarData { speed: Some(20.0), ..data(&toc, 7) };
        for d in [BarData { fixed: true, ..at() }, BarData { text: Some(&map), ..at() }] {
            assert_eq!(text(&d, BarItem::TimeLeftChapter), "~3 min left in chapter");
            assert_eq!(text(&d, BarItem::TimeLeftBook), "~18 min left in book");
            let info = d.reading_info();
            assert_eq!((info.book_minutes, info.estimated), (Some(18), true));
        }
    }

    #[test]
    fn short_items_show_in_full_and_titles_take_the_rest() {
        let short = |w| Some(Need { min: w, full: w });
        let title = |min, full| Some(Need { min, full });
        // Everything fits.
        assert_eq!(fit([title(0, 300), None, short(50)], 1000, 30), [300, 0, 50]);
        // A long title yields to a short item.
        assert_eq!(fit([title(200, 2000), None, short(50)], 1000, 30), [920, 0, 50]);
        // Two long titles split the width.
        assert_eq!(fit([title(0, 2000), None, title(0, 2000)], 1000, 30), [485, 0, 485]);
        // A short title keeps its width; the other title gets the rest.
        assert_eq!(fit([title(0, 200), None, title(0, 2000)], 1000, 30), [200, 0, 770]);
        // A title never shrinks below its tail.
        assert_eq!(fit([title(400, 2000), None, short(700)], 1000, 30), [400, 0, 700]);
        // A lone item may use the whole bar.
        assert_eq!(fit([None, None, title(0, 2000)], 1000, 30), [0, 0, 1000]);
    }

    #[test]
    fn a_centre_item_leaves_each_side_half_of_the_rest() {
        let short = |w| Some(Need { min: w, full: w });
        let title = |min, full| Some(Need { min, full });
        // Short centre: sides get (1000 - 100) / 2 - 30 = 420 at most.
        assert_eq!(fit([title(0, 2000), short(100), short(50)], 1000, 30), [420, 100, 50]);
        assert_eq!(fit([title(0, 300), short(100), None], 1000, 30), [300, 100, 0]);
        // Centre title with short sides: it gets what the wider side leaves.
        assert_eq!(fit([short(80), title(0, 2000), short(50)], 1000, 30), [80, 780, 50]);
        // Titles everywhere: the centre gets about half, the sides a quarter.
        assert_eq!(fit([title(0, 2000), title(0, 2000), title(0, 2000)], 1000, 30), [235, 470, 235]);
        // A short centre title leaves room for the sides.
        assert_eq!(fit([title(0, 2000), title(0, 200), None], 1000, 30), [370, 200, 0]);
    }
}
