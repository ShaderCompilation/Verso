//! The reader session: one open book over the book thread, on the rules every
//! Verso reader shares (`verso_core::reader`). Kotlin's calls and `drain` all
//! come from its one bridge dispatcher; nothing here waits for the disk or
//! the engine.
//!
//! - **Pages.** The session holds the target page. `turn` and the `go_to`
//!   calls move it, and a `Page` event says it is drawn; `neighbour` names the
//!   page a turn would land on once it is (`NeighbourReady`), and `pixels`
//!   lends one to copy. Page numbers belong to a layout generation, and a page's
//!   `revision` grows whenever its pixels are drawn again.
//! - **Positions.** Only `presented` gives a page to the position writer, and
//!   only one of the current generation. The rest of the Kindle's
//!   `after_present` runs there too: status, statistics, language detection.
//! - **Layouts.** A settings or theme change and a new screen size are
//!   relayouts at the same place, under a new generation; a contrast-only
//!   change redraws pages in the same generation. A page jump whose page
//!   wasn't drawn yet keeps its share of the book across the layout.
//! - **Ends.** `background` and `close_book` flush, and the event saying so comes
//!   after the write. `Closed` comes once, however the session ended.
//!
//! Children: `types` (what crosses the bridge), `open` (the book thread, one
//! book at a time, opening), `layout`, `replies` (the book thread's),
//! `turns` (target, jumps, prefetch), `presented` (saving, statistics,
//! background, close), `finish` (the end of the book and Undo),
//! `annotations` (highlights, notes, bookmarks, export), `selection`
//! (temporary selection with handles and highlight hit-test), `search`,
//! `links` (links, footnotes and the way back), `history` (the return
//! history), `sync` (progress sync's part), `images`, and `lent` (a picture
//! Kotlin copies from Rust's memory).

#[cfg(test)]
mod accessibility_tests;
mod annotations;
#[cfg(test)]
mod annotations_tests;
mod chrome;
#[cfg(test)]
mod chrome_tests;
mod continuous;
#[cfg(test)]
mod extras_tests;
#[cfg(test)]
mod facing_tests;
mod finish;
mod fixed;
#[cfg(test)]
mod fixed_tests;
mod history;
#[cfg(test)]
mod history_tests;
mod images;
mod layout;
mod lent;
#[cfg(test)]
mod linked_tests;
mod links;
mod online;
mod open;
mod presented;
mod preview;
#[cfg(test)]
mod preview_tests;
mod progress;
#[cfg(test)]
mod progress_tests;
mod replies;
mod search;
mod selection;
#[cfg(test)]
mod selection_tests;
mod sync;
#[cfg(test)]
mod sync_tests;
#[cfg(test)]
mod tests;
mod turns;
mod types;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use verso_core::document::thread::{Command, Page};
use verso_core::document::{Metadata, PageMap, Position, TocEntry, pdf::PdfView};
use verso_core::library::{Book, PageProgression};
use verso_core::lock::MutexExt;
use verso_core::reader::annotations::Annotations;
use verso_core::reader::hidden::Hidden;
use verso_core::reader::language::BookLanguage;
use verso_core::reader::speed::{ReadingSpeed, Sampler, Turn};
use verso_core::reader::status::ReadStatus;
use verso_core::reader::{PageCache, TextMap};
use verso_core::stats::tracker::{Moment, ReadingTracker};
use verso_core::store::position::Writer;
use verso_core::store::{HiddenSection, Store};

use crate::bridge::{self, Bridge};
use crate::dictionary::DictionarySlot;
use crate::error::MobileError;
use crate::jobs::JobWorker;
use crate::settings::{SavedSettings, TypographySettings};
pub(crate) use annotations::created_minute;
use layout::TextSettings;
pub use lent::LentPixels;
pub use online::ReaderOnlineLanguages;
pub(crate) use open::{BookThread, OpenBook};
use open::{Job, Note};
pub(crate) use sync::active_login;
pub use types::{
    AnnotationItem, AnnotationKind, AnnotationsSnapshot, BookmarkToggle, ContentsEntry, ExclusionChange, FinishUndo,
    FixedArea, FixedAreaPage, FixedViewport, HighlightColor, HighlightStyle, PagePixels, ReaderChrome, ReaderContents,
    ReaderEvent, ReaderFailure, ReaderFootnote, ReaderImage, ReaderJump, ReaderLayout, ReaderPage, ReaderPageText,
    ReaderPageWords, ReaderScreen, ReaderSelection, ReaderSyncOffer, ReaderTap, ReadingDirection, ReturnHistory,
    SearchHitMark, SearchMatch, SearchSnapshot, SelectionAdjust, SelectionHandle, SelectionHandleGeometry,
    SelectionRect, SyncOfferForm,
};

/// An open book. Dropping it without `close_book` still saves, but waits for it.
#[derive(uniffi::Object)]
pub struct ReaderSession {
    book_id: String,
    bridge: Arc<Bridge<Note>>,
    state: Mutex<Session>,
    next_request: AtomicU64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The saved state is being read.
    Loading,
    /// The book thread has the book, or is opening it.
    Open,
    /// Closed or failed: nothing more is shown or saved.
    Ended,
}

struct Session {
    book: Book,
    /// A PDF or comic: pages of their own, so text settings and theme
    /// colours don't apply.
    fixed: bool,
    store: Store,
    settings: Arc<SavedSettings>,
    thread: Arc<BookThread>,
    /// This session's number on the book thread.
    lease: u64,
    bridge: Arc<Bridge<Note>>,
    jobs: JobWorker<Job>,
    /// Releases the one-book-at-a-time slot when the book is closed.
    hold: Option<OpenBook>,
    /// Set at the end: a slow provider isn't waited for.
    stop: Arc<AtomicBool>,
    /// The app's lazy dictionary slot, if the app created a dictionary.
    dictionary: DictionarySlot,
    dictionary_set: Option<String>,
    /// The Wikipedia chosen for this book.
    wikipedia_language: Option<String>,
    /// What the dictionary was last prepared for: the book's set and language,
    /// and which `Dictionary` (a weak handle keeps its address unique, so one
    /// reopened after a panic is prepared again).
    prepared_dictionary: Option<(Option<String>, String, std::sync::Weak<crate::dictionary::Dictionary>)>,
    phase: Phase,
    events: Vec<ReaderEvent>,
    writer: Option<Writer>,

    screen: ReaderScreen,
    /// Whether the app is in dark or black mode; selects `theme_dark` vs `theme`.
    app_dark: bool,
    applied: TextSettings,
    /// The generation the book opened with; its text map carries it or a later one.
    opened: u64,
    /// A layout's first page is awaited.
    laying_out: bool,
    /// That layout opens the book again (a new screen size).
    reopening: bool,
    metadata: Metadata,
    toc: Arc<[TocEntry]>,
    page_map: PageMap,
    contents_pending: bool,
    annotations: Annotations,
    /// The saved highlight whose range is being adjusted, if any.
    adjusting: Option<annotations::Adjusting>,
    selection: selection::SelectionState,
    search: search::SearchState,
    links: links::LinkState,
    sync: sync::SyncState,
    images: images::ImageState,
    pages: usize,
    columns: u32,
    /// The `two_pages` flag sent to the current or in-flight layout.
    layout_two_pages: bool,
    flows: Vec<u16>,
    starts: Vec<u16>,
    text: Option<Arc<TextMap>>,
    pdf: Option<PdfView>,
    /// The PDF view in `books/<id>.json`, or queued for it.
    saved_pdf: Option<PdfView>,
    /// Whether this fixed-page book uses its own saved view override instead
    /// of the phone's shared PDF and comic defaults.
    pdf_customized: bool,
    /// Ephemeral zoom, pan and viewport-region state for fixed-page books.
    fixed_state: fixed::FixedState,
    /// The drawn area, the place in it and what the screen showed of it, for
    /// fixed-page books in Continuous mode.
    continuous: continuous::ContinuousState,
    /// This book's reading direction override in `books/<id>.json`; None is Automatic.
    reading_direction: Option<PageProgression>,
    /// The book's own leave-notes-out-of-progress switch; `None` follows the phone default.
    hide_notes: Option<bool>,
    /// The phone's default for books without their own switch.
    hide_notes_default: bool,
    /// Phone setting: page turns jump over sections left out of progress.
    skip_hidden: bool,
    hidden_sections: Vec<HiddenSection>,
    sections_pruned: bool,
    hidden: Hidden,
    /// Latched picture-book decision for generated pages: true means screen pages.
    stable_screen: Option<bool>,
    /// Numbering or labels changed while a layout was under way; announce after its page.
    numbering_pending: bool,
    language: BookLanguage,

    cache: PageCache,
    /// Paint revisions of the pages in `cache`, and the last one handed out.
    revisions: HashMap<(u64, usize, usize), u64>,
    next_revision: u64,
    /// The page and part wanted on screen.
    target: (usize, usize),
    /// The unsaved-text-settings preview, if one was asked for.
    preview: preview::Preview,
    /// The page a relayout or a new size landed on. While it is the target,
    /// `anchor` stays the place the reader came to it from: taking each
    /// layout's own page top would drift back a little with every setting
    /// tried or rotation.
    anchor_held: Option<(u64, usize, usize)>,
    /// Counts preview requests, so their events carry the caller's id.
    next_preview: u64,
    /// Where `target` is in the book (basis points of its main pages), so a
    /// page jump whose page isn't drawn yet survives a layout.
    target_share: u32,
    /// The target page a layout under way promised to land on, applied once
    /// its first page is drawn.
    pending_page: Option<u32>,
    /// The generation, page and part of the last `Page` event.
    announced: Option<(u64, usize, usize)>,
    /// Where layouts keep the place (the page announced last), and the raw
    /// progress there.
    anchor: Position,
    anchor_progress: u32,
    /// The target moved by a turn, not a jump.
    stepping: bool,
    /// It was a forward turn, and its page hasn't been presented yet. Not for
    /// fixed pages, which have `FixedState::advance`.
    forward: bool,
    /// Read again: the book opens (or goes) to its beginning, and the page
    /// presented after that starts the re-read.
    reread_start: bool,
    /// A `Command::Position` whose reply decides the target; 0 = none.
    jump: u64,
    next_jump: u64,
    jump_destination: Option<Position>,
    /// A jump that waits for the layout under way.
    pending_jump: Option<Position>,

    /// The page that reached the screen last.
    shown: Option<Arc<Page>>,
    /// Latest accessible page-text request ID and its `(generation, page, part)`.
    page_text_request: u64,
    page_text_sent: Option<(u64, usize, usize)>,
    save_pending: bool,
    status: ReadStatus,
    speed: ReadingSpeed,
    global_speed: ReadingSpeed,
    unsaved_seed: bool,
    sampler: Sampler,
    stats: ReadingTracker,
    /// How the page shown last came, for the statistics.
    stats_turn: Turn,
    /// Something covers the page, or the app is in the background.
    covered: bool,
    background: bool,

    /// The last saves couldn't be handed to the writer: the end panicked.
    unsettled: bool,
    /// `Closed` was sent.
    closed: bool,
    /// Background flushes asked for while the close writes.
    flushes_at_close: Vec<u64>,
}

impl ReaderSession {
    /// The words around the held word, for a lookup that prefers the longest
    /// dictionary match; None for a dragged or adjusted selection.
    pub(crate) fn lookup_context(&self) -> Result<Option<verso_core::dictionary::ContextWindow>, MobileError> {
        self.with("ReaderSession::lookup_context", |s| {
            s.selection.selected().and_then(|selection| selection.context.as_ref()).map(Into::into)
        })
    }

    /// The phone has a network again: the open book is checked, with what was
    /// read here queued before.
    pub(crate) fn reconnected(&self) -> Result<(), MobileError> {
        self.with("ReaderSession::reconnected", |s| s.sync_reconnected())
    }

    /// Runs `f` on the session, waking the dispatcher for events it left.
    /// A panic ends the session: what was presented is still saved, and the
    /// next drains bring `WorkerGone` and `Closed`. After the end, calls do
    /// nothing.
    fn with<T>(&self, what: &str, f: impl FnOnce(&mut Session) -> T) -> Result<T, MobileError> {
        let mut state = self.state.lock_unpoisoned();
        let result = bridge::call(what, || Ok(f(&mut state)));
        if result.is_err() {
            let _ = bridge::call("ending the reader session", || {
                state.lost();
                Ok(())
            });
        }
        if !state.events.is_empty() {
            self.bridge.wake();
        }
        result
    }
}

/// How many characters a note keeps; the note editor caps its input at this.
#[uniffi::export]
pub fn note_limit() -> u32 {
    verso_core::annotations::NOTE_LIMIT as u32
}

#[uniffi::export]
impl ReaderSession {
    pub fn book_id(&self) -> String {
        self.book_id.clone()
    }

    /// Takes every ready reply and returns the events they make.
    pub fn drain(&self) -> Result<Vec<ReaderEvent>, MobileError> {
        self.with("ReaderSession::drain", |s| {
            for note in self.bridge.drain() {
                s.note(note);
            }
            s.receive();
            std::mem::take(&mut s.events)
        })
    }

    /// Turns one page, or one part of a PDF page. False at either end of the
    /// book and while it is laid out; forward from the end brings `EndReached`.
    pub fn turn(&self, forward: bool) -> Result<bool, MobileError> {
        self.with("ReaderSession::turn", |s| s.turn(forward, Moment::now().unix))
    }

    /// Reads on into the pages after the last counted one, from the finish
    /// screen. False when there are none (`EndReached::notes_follow`).
    pub fn continue_to_notes(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::continue_to_notes", |s| s.continue_to_notes())
    }

    /// Takes back the book's latest finish and its date; earlier reads, the
    /// pin, sessions and the place stay, and a re-read goes on as one. False
    /// when the book isn't finished or is closed (`Library::undo_finish`).
    pub fn undo_finish(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::undo_finish", |s| s.undo_finish(Moment::now().unix))
    }

    /// Reads this finished book again from its beginning: the book opens, or
    /// goes back, to its first page, and the re-read is recorded once that
    /// page reaches the screen. False when the session has ended.
    pub fn start_reread(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::start_reread", |s| s.start_reread())
    }

    /// The page a turn from the target would land on, once it is drawn.
    pub fn neighbour(&self, forward: bool) -> Result<Option<ReaderPage>, MobileError> {
        self.with("ReaderSession::neighbour", |s| s.neighbour(forward))
    }

    /// Lends a drawn page's pixels: free the object as soon as they are copied.
    /// `None` when the page isn't kept any more.
    pub fn pixels(&self, generation: u64, page: u32, part: u32) -> Result<Option<Arc<LentPixels>>, MobileError> {
        self.with("ReaderSession::pixels", |s| s.pixels(generation, page as usize, part as usize))
    }

    /// Jumps to a page of the current layout, as a manual seek in the return
    /// history. False while there is none.
    pub fn go_to_page(&self, page: u32) -> Result<bool, MobileError> {
        self.with("ReaderSession::go_to_page", |s| s.seek(|s| s.go_to(page as usize, 0, false)))
    }

    /// Jumps to `page` (1-based) in the phone's selected page numbering
    /// (screen pages, publisher pages or stable generated pages), as a manual
    /// seek. False when it is outside the numbering or the layout isn't ready.
    pub fn go_to_numbered_page(&self, page: u32) -> Result<bool, MobileError> {
        self.with("ReaderSession::go_to_numbered_page", |s| s.go_to_numbered_page(page))
    }

    /// Jumps to a share of the book, in basis points (`0..=10_000`) of its
    /// main pages, as a manual seek in the return history.
    pub fn go_to_progress(&self, progress: u32) -> Result<bool, MobileError> {
        self.with("ReaderSession::go_to_progress", |s| s.seek(|s| s.go_to_progress(progress)))
    }

    /// Jumps to a position, such as a Contents entry's or a search hit's. During
    /// a layout the jump waits for it; the departure place stays for `go_back`
    /// as a link's does.
    pub fn go_to_position(&self, position: String) -> Result<(), MobileError> {
        self.with("ReaderSession::go_to_position", |s| s.jump_away(Position(position)))
    }

    /// Jumps to a position for `why`, which decides whether the place left is
    /// a new step of the return history or joins the seek before it.
    pub fn jump_to_position(&self, position: String, why: ReaderJump) -> Result<(), MobileError> {
        self.with("ReaderSession::jump_to_position", |s| s.jump_for(Position(position), why))
    }

    /// The return history: how many places, the newest one's page, its label,
    /// and the turns since the last jump.
    pub fn return_history(&self) -> Result<ReturnHistory, MobileError> {
        self.with("ReaderSession::return_history", |s| s.return_history())
    }

    /// Clears the return history. False when there were no places to clear.
    pub fn clear_return_history(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::clear_return_history", |s| s.clear_return_history())
    }

    /// Starts a new in-book search, replacing any running one. Snapshots arrive
    /// as `Search` events. False when the book is closed or the query is blank
    /// (which clears the search).
    pub fn search(&self, query: String) -> Result<bool, MobileError> {
        self.with("ReaderSession::search", |s| s.search(query))
    }

    /// Stops any running search and clears its matches and state.
    pub fn clear_search(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::clear_search", |s| s.clear_search())
    }

    /// Jumps to match `index` of search `search_id`; true when it moved.
    pub fn go_to_search_hit(&self, search_id: u64, index: u32) -> Result<bool, MobileError> {
        self.with("ReaderSession::go_to_search_hit", |s| s.go_to_search_hit(search_id, index))
    }

    /// The page reached the screen and settled there: the one way a place is
    /// saved. False, with nothing written, for a page of an old layout.
    /// Calling it again for the same page is harmless.
    pub fn presented(&self, generation: u64, page: u32, part: u32) -> Result<bool, MobileError> {
        self.with("ReaderSession::presented", |s| s.presented(generation, page as usize, part as usize, Moment::now()))
    }

    /// The screen showed this place of Continuous area `area` (`FixedArea::id`):
    /// `page` leading, at `pan_x` of its horizontal travel and `pan_y` of its
    /// slot. It is `presented` for Continuous pages; `settled` when they are at
    /// rest there. False, with nothing written, when part of what it shows isn't
    /// drawn.
    pub fn presented_place(
        &self,
        area: u64,
        page: u32,
        pan_x: f32,
        pan_y: f32,
        settled: bool,
    ) -> Result<bool, MobileError> {
        self.with("ReaderSession::presented_place", |s| {
            s.presented_place(area, page as usize, (pan_x, pan_y), settled, Moment::now())
        })
    }

    /// Takes the pixels of the area `FixedArea` announced, once: free the
    /// object as soon as they are copied, as the next area is drawn into the
    /// same memory. None when a newer area is on its way instead.
    pub fn area_pixels(&self, area: u64) -> Result<Option<Arc<LentPixels>>, MobileError> {
        self.with("ReaderSession::area_pixels", |s| s.area_pixels(area))
    }

    /// Android asks for memory back: frees what no page needs right now.
    pub fn trim_memory(&self) -> Result<(), MobileError> {
        self.with("ReaderSession::trim_memory", |s| s.send(Command::TrimAreas))
    }

    /// Bars, a sheet or a dialog cover the page: reading time stops.
    pub fn set_covered(&self, covered: bool) -> Result<(), MobileError> {
        self.with("ReaderSession::set_covered", |s| s.set_covered(covered, Moment::now()))
    }

    /// The app left the screen: ends the reading time and saves everything.
    /// `Flushed` with the returned id comes once it is written.
    pub fn background(&self) -> Result<u64, MobileError> {
        let request_id = self.next_request.fetch_add(1, Ordering::Relaxed) + 1;
        self.with("ReaderSession::background", |s| s.leave(request_id, Moment::now()))?;
        Ok(request_id)
    }

    /// The page on screen is being read again after `background`. `returned`:
    /// the app came back to the front, so the server is checked again.
    pub fn foreground(&self, returned: bool) -> Result<(), MobileError> {
        self.with("ReaderSession::foreground", |s| s.resume(returned, Moment::now()))
    }

    /// The reader touched the screen, whatever for: a newer position arriving
    /// after this only shows as a pill, and never moves them.
    pub fn touched(&self) -> Result<(), MobileError> {
        self.with("ReaderSession::touched", |s| s.sync_touched())
    }

    /// Goes to the position offered (`SyncOffer`), keeping the way back.
    /// False when it isn't offered any more.
    pub fn accept_sync_offer(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::accept_sync_offer", |s| s.accept_sync_offer())
    }

    /// Stays here: the offer goes and isn't made again. Closes the notice of
    /// a move too. False when neither was there.
    pub fn dismiss_sync_offer(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::dismiss_sync_offer", |s| s.dismiss_sync_offer())
    }

    /// The phone settings changed: redraws the page for a contrast-only
    /// change, or lays the book out again when they move its text or colour
    /// it. True when they do either.
    pub fn settings_changed(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::settings_changed", Session::settings_changed)
    }

    /// Lays the current passage out with unsaved text settings, for the Text
    /// page's preview: `Preview` with the pixels and the returned request id
    /// follows. None on fixed pages, before the first page, or when the book
    /// can't lay out in part. Nothing of it is presented, cached or saved.
    pub fn preview_typography(&self, typography: TypographySettings) -> Result<Option<u64>, MobileError> {
        self.with("ReaderSession::preview_typography", |s| s.preview_typography(typography))
    }

    /// Ends a preview without saving, leaving the reader on the page and
    /// layout it had. Saving the settings instead relayouts at the same anchor.
    pub fn end_preview(&self) -> Result<(), MobileError> {
        self.with("ReaderSession::end_preview", Session::end_preview)
    }

    /// Chooses this book's reading direction (Automatic follows the book) and
    /// saves it. True when it changed; a layout event follows when open.
    pub fn set_reading_direction(&self, direction: ReadingDirection) -> Result<bool, MobileError> {
        self.with("ReaderSession::set_reading_direction", |s| s.set_reading_direction(direction))
    }

    /// Chooses this book's dictionary group, or None to let its language
    /// decide, and saves it; lookups use it from the next one. True when it
    /// changed.
    pub fn set_dictionary_set(&self, set: Option<String>) -> Result<bool, MobileError> {
        self.with("ReaderSession::set_dictionary_set", |s| s.set_dictionary_set(set))
    }

    /// This book's dictionary group, or None while its language decides.
    pub fn dictionary_set(&self) -> Result<Option<String>, MobileError> {
        self.with("ReaderSession::dictionary_set", |s| s.dictionary_set())
    }

    /// Saves a per-book view override for this PDF or comic and lays it out
    /// again. True when it changed.
    pub fn set_fixed_view(&self, view: crate::settings::FixedPageView) -> Result<bool, MobileError> {
        self.with("ReaderSession::set_fixed_view", |s| s.set_fixed_view(view))
    }

    /// Removes this PDF or comic's per-book view override so it follows the
    /// shared PDF and comic defaults again (keeping cached auto-crop boxes).
    pub fn reset_fixed_view(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::reset_fixed_view", |s| s.reset_fixed_view())
    }

    /// Current viewport geometry and fractional pan for the open fixed-page
    /// book, or `None` for reflowable books or before the first geometry reply.
    pub fn fixed_viewport(&self) -> Result<Option<FixedViewport>, MobileError> {
        self.with("ReaderSession::fixed_viewport", |s| s.fixed_viewport())
    }

    /// Updates fractional pan (`0..=1`) on the open fixed-page book without
    /// changing fit/zoom or triggering a full relayout.
    pub fn set_fixed_pan(&self, pan_x: f32, pan_y: f32) -> Result<bool, MobileError> {
        self.with("ReaderSession::set_fixed_pan", |s| s.set_fixed_pan(pan_x, pan_y))
    }

    /// Changes fit/zoom and fractional pan together without tearing down the
    /// layout generation.
    pub fn set_fixed_zoom_pan(
        &self,
        fit: crate::settings::FixedFit,
        zoom: u32,
        pan_x: f32,
        pan_y: f32,
    ) -> Result<bool, MobileError> {
        self.with("ReaderSession::set_fixed_zoom_pan", |s| s.set_fixed_zoom_pan(fit, zoom, pan_x, pan_y))
    }

    /// Applies the double-tap zoom/fit toggle at viewport point `(tap_x, tap_y)`.
    pub fn double_tap_fixed(&self, tap_x: f32, tap_y: f32) -> Result<bool, MobileError> {
        self.with("ReaderSession::double_tap_fixed", |s| s.double_tap_fixed(tap_x, tap_y))
    }

    /// Commits a pinch gesture keeping `(from_x, from_y)` anchored at
    /// `(to_x, to_y)` while scaling by `factor`, entering `Zoom` fit.
    pub fn commit_fixed_pinch(
        &self,
        from_x: f32,
        from_y: f32,
        to_x: f32,
        to_y: f32,
        factor: f32,
    ) -> Result<bool, MobileError> {
        self.with("ReaderSession::commit_fixed_pinch", |s| s.commit_fixed_pinch(from_x, from_y, to_x, to_y, factor))
    }

    /// The screen moved the Continuous place it has as `place_id`
    /// (`FixedViewport::place_id`) to page `page` at `(pan_x, pan_y)`, by
    /// `(delta_x, delta_y)` pixels since the last time, positive down and
    /// forward. Draws ahead of it. False once another place was set.
    pub fn move_fixed_place(
        &self,
        place_id: u64,
        page: u32,
        pan_x: f32,
        pan_y: f32,
        delta_x: f32,
        delta_y: f32,
    ) -> Result<bool, MobileError> {
        self.with("ReaderSession::move_fixed_place", |s| {
            s.move_fixed_place(place_id, page as usize, (pan_x, pan_y), (delta_x, delta_y))
        })
    }

    /// A pull past the end of a Continuous book, which opens Finish when it
    /// was made from rest there. False otherwise.
    pub fn pull_past_end(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::pull_past_end", |s| s.pull_past_end(Moment::now()))
    }

    /// Sets this book's leave-notes-out-of-progress switch, saving it with the
    /// book. Refused when it would leave no page counting toward progress;
    /// fixed pages and books with no marked notes are unavailable.
    pub fn set_hide_notes(&self, on: bool) -> Result<ExclusionChange, MobileError> {
        self.with("ReaderSession::set_hide_notes", |s| s.set_hide_notes(on))
    }

    /// Leaves a Contents entry out of progress (`left_out`), or counts it in
    /// again, saving the book's list. Refused when leaving it out would leave
    /// no page counting toward progress; fixed pages and unresolved entries are
    /// unavailable.
    pub fn set_section_left_out(
        &self,
        position: String,
        level: u32,
        left_out: bool,
    ) -> Result<ExclusionChange, MobileError> {
        self.with("ReaderSession::set_section_left_out", |s| s.set_section_left_out(position, level, left_out))
    }

    /// The app switched between light and dark (including black) mode. Uses
    /// the saved reading theme for that mode without saving settings, and lays
    /// the book out once when that theme differs. True when it starts a layout.
    pub fn set_app_dark(&self, dark: bool) -> Result<bool, MobileError> {
        self.with("ReaderSession::set_app_dark", |s| s.set_app_dark(dark))
    }

    /// The page area has a new size (rotation, split screen), or the header
    /// moved onto or off the page.
    pub fn resize(&self, screen: ReaderScreen) -> Result<(), MobileError> {
        screen.check()?;
        self.with("ReaderSession::resize", |s| s.resize(screen))
    }

    /// The open book's highlights and bookmarks in reading order, without blocking.
    pub fn annotations(&self) -> Result<AnnotationsSnapshot, MobileError> {
        self.with("ReaderSession::annotations", |s| s.annotations_snapshot())
    }

    /// Creates a highlight from a resolved range and quotation with `style`,
    /// `color` and an optional `note`. Returns the new record's id, or `None`
    /// while annotations aren't ready to save.
    #[allow(clippy::too_many_arguments)]
    pub fn add_highlight(
        &self,
        start_position: String,
        end_position: String,
        quotation: String,
        start_page: u32,
        style: HighlightStyle,
        color: HighlightColor,
        note: Option<String>,
    ) -> Result<Option<String>, MobileError> {
        self.with("ReaderSession::add_highlight", |s| {
            s.add_highlight(start_position, end_position, quotation, start_page, style, color, note)
        })
    }

    /// Sets or removes (`None` / blank) the note on annotation `id`. Returns
    /// the replacement record's id (or `id` if unchanged), or `None` when not
    /// ready or `id` is missing.
    pub fn set_annotation_note(&self, id: String, note: Option<String>) -> Result<Option<String>, MobileError> {
        self.with("ReaderSession::set_annotation_note", |s| s.set_annotation_note(&id, note))
    }

    /// Sets the style and colour on highlight `id`, repainting its pages.
    /// Returns the replacement record's id (or `id` if unchanged), or `None`
    /// when not ready or `id` is missing / not a highlight.
    pub fn set_highlight_style(
        &self,
        id: String,
        style: HighlightStyle,
        color: HighlightColor,
    ) -> Result<Option<String>, MobileError> {
        self.with("ReaderSession::set_highlight_style", |s| s.set_highlight_style(&id, style, color))
    }

    /// Deletes annotation `id` (highlight or bookmark).
    pub fn delete_annotation(&self, id: String) -> Result<bool, MobileError> {
        self.with("ReaderSession::delete_annotation", |s| s.delete_annotation(&id))
    }

    /// Starts adjusting saved highlight `id`'s range: hides its paint and
    /// seeds a selection with it (jumping to its start page first when
    /// needed). `HighlightAdjust` follows; false when it can't start now.
    pub fn begin_highlight_adjust(&self, id: String) -> Result<bool, MobileError> {
        self.with("ReaderSession::begin_highlight_adjust", |s| s.begin_highlight_adjust(&id))
    }

    /// Saves the adjusted range as a new record (the note, style, colour,
    /// creation date and provenance stay). False when there is no selection
    /// or saving can't start; the edit stays open so the selection isn't lost.
    pub fn save_highlight_adjust(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::save_highlight_adjust", Session::save_highlight_adjust)
    }

    /// Ends the range adjustment without saving, showing the paint again.
    pub fn cancel_highlight_adjust(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::cancel_highlight_adjust", Session::cancel_highlight_adjust)
    }

    /// Puts back the bookmarks the last plain removal took, at their saved
    /// places. False when there is nothing to restore.
    pub fn restore_removed_bookmark(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::restore_removed_bookmark", Session::restore_removed_bookmark)
    }

    /// Toggles the page bookmark on `page` (or the current page when `None`).
    /// If a bookmark on the page has a note, returns `ConfirmNote` until
    /// called again with `confirmed = true`.
    pub fn toggle_bookmark(&self, page: Option<u32>, confirmed: bool) -> Result<BookmarkToggle, MobileError> {
        self.with("ReaderSession::toggle_bookmark", |s| s.toggle_bookmark(page, confirmed))
    }

    /// Exports the open book's annotations to a Markdown file on the
    /// annotations I/O thread; `AnnotationsExported` or `AnnotationsExportFailed`
    /// follows. False when there is nothing to export or annotations are busy.
    pub fn export_annotations(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::export_annotations", Session::export_annotations)
    }

    /// The footer's page label for each saved passage in `positions` (its
    /// start position), when the open book's numbering can name it (screen
    /// pages, publisher pages or generated book pages); None for a position
    /// that isn't a saved entry here or hasn't resolved yet. A pure read: no
    /// engine work and no events.
    pub fn page_labels(&self, positions: Vec<String>) -> Result<Vec<Option<String>>, MobileError> {
        self.with("ReaderSession::page_labels", |s| {
            positions.iter().map(|position| s.passage_label(position)).collect()
        })
    }

    /// Retries a failed annotation save.
    pub fn retry_annotation_save(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::retry_annotation_save", Session::retry_annotation_save)
    }

    /// The active temporary selection, if any, from memory.
    pub fn selection(&self) -> Result<Option<ReaderSelection>, MobileError> {
        self.with("ReaderSession::selection", |s| s.selection_snapshot())
    }

    /// Starts a word selection at page pixel `(x, y)` on the displayed page.
    /// The `Selection` event carries the word and its handles. False on fixed
    /// layouts, during a layout, or before a page is shown.
    pub fn start_selection(&self, x: i32, y: i32) -> Result<bool, MobileError> {
        self.with("ReaderSession::start_selection", |s| s.start_selection(x, y))
    }

    /// Starts dragging `handle` of the active selection.
    pub fn begin_handle_drag(&self, handle: SelectionHandle) -> Result<bool, MobileError> {
        self.with("ReaderSession::begin_handle_drag", |s| s.begin_handle_drag(handle))
    }

    /// Moves the dragged handle to page pixel `(x, y)`; updates are coalesced
    /// while a selection request is in flight.
    pub fn drag_selection(&self, x: i32, y: i32) -> Result<bool, MobileError> {
        self.with("ReaderSession::drag_selection", |s| s.drag_selection(x, y))
    }

    /// Ends the handle drag and lets the final quotation arrive.
    pub fn end_handle_drag(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::end_handle_drag", |s| s.end_handle_drag())
    }

    /// Cancels an active selection drag (e.g. `pointercancel`), restoring the
    /// pre-drag page and selection or clearing cleanly without stuck fallback.
    pub fn cancel_selection_drag(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::cancel_selection_drag", Session::cancel_selection_drag)
    }

    /// Turns one page forward or backward while keeping the selection anchor.
    pub fn continue_selection_page(&self, forward: bool) -> Result<bool, MobileError> {
        self.with("ReaderSession::continue_selection_page", |s| s.continue_selection_page(forward))
    }

    /// Applies a precise adjustment (`ExtendWord`, `ShortenWord`, `SelectSentence`,
    /// `ShowStart`, `ShowEnd`, `ContinueNextPage`) to the active selection,
    /// after the ones still on their way.
    pub fn adjust_selection(&self, action: SelectionAdjust) -> Result<bool, MobileError> {
        self.with("ReaderSession::adjust_selection", |s| s.adjust_selection(action))
    }

    /// Requests selectable words on the displayed page (for More → Select text).
    pub fn request_page_words(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::request_page_words", Session::request_page_words)
    }

    /// Selects the `index`-th word on the displayed page (matching `PageWordsReady`).
    pub fn select_page_word(&self, index: u32) -> Result<bool, MobileError> {
        self.with("ReaderSession::select_page_word", |s| s.select_page_word(index))
    }

    /// Clears the active selection; `Selection { selection: None }` follows
    /// when one was active.
    pub fn clear_selection(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::clear_selection", Session::clear_selection)
    }

    /// Saves the active selection as a highlight, clears it on success, and
    /// returns the new annotation's id. None when there is no selection or
    /// annotations can't save now.
    pub fn highlight_selection(
        &self,
        style: HighlightStyle,
        color: HighlightColor,
        note: Option<String>,
    ) -> Result<Option<String>, MobileError> {
        self.with("ReaderSession::highlight_selection", |s| s.highlight_selection(style, color, note))
    }

    /// The id of the painted highlight under page pixel `(x, y)` on the
    /// displayed page, if any.
    pub fn annotation_at(&self, x: i32, y: i32) -> Result<Option<String>, MobileError> {
        self.with("ReaderSession::annotation_at", |s| s.annotation_at(x, y))
    }

    /// Decides one tap on page pixel `(x, y)` of the displayed page: a
    /// highlight opens its menu, a link is followed (its event follows), or
    /// the tap belongs to the page's zones. All from memory, without waiting
    /// for the engine.
    pub fn tap(&self, x: i32, y: i32) -> Result<ReaderTap, MobileError> {
        self.with("ReaderSession::tap", |s| s.tap(x, y))
    }

    /// Follows the link under page pixel `(x, y)` on the displayed page: a
    /// footnote, a web link or a jump inside the book arrives as an event.
    /// False when there is no link there.
    pub fn tap_link(&self, x: i32, y: i32) -> Result<bool, MobileError> {
        self.with("ReaderSession::tap_link", |s| s.tap_link(x, y))
    }

    /// Whether `go_back()` has a remembered place to return to.
    pub fn can_go_back(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::can_go_back", |s| s.can_go_back_state())
    }

    /// Returns to the newest place of the return history, and forgets it;
    /// false when there is nowhere to go.
    pub fn go_back(&self) -> Result<bool, MobileError> {
        self.with("ReaderSession::go_back", |s| s.go_back())
    }

    /// Asks the book thread for the image under page pixel `(x, y)` on the
    /// displayed page; `Image` or `ImageFailed` follows. False when there is
    /// no picture there.
    pub fn inspect_image_at(&self, x: i32, y: i32) -> Result<bool, MobileError> {
        self.with("ReaderSession::inspect_image_at", |s| s.inspect_image_at(x, y))
    }

    /// Saves and closes the book; `Closed` comes once it is written.
    pub fn close_book(&self) -> Result<(), MobileError> {
        self.with("ReaderSession::close_book", |s| s.end(Moment::now()))
    }
}

impl Session {
    fn send(&self, command: Command) {
        self.thread.send(command);
    }

    /// Something the session needs died: says so once, and ends.
    fn lost(&mut self) {
        if self.phase != Phase::Ended {
            self.events.push(ReaderEvent::WorkerGone);
            self.end(Moment::now());
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.end(Moment::now());
    }
}
