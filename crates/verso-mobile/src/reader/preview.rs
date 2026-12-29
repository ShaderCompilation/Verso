//! Text previews: the current passage laid out with unsaved text settings,
//! over the book thread's partial-layout protocol (`Command::Layout` with
//! `preview`, `Reply::Preview`). A preview is never presented, saved or
//! cached, and changes nothing of the reader: the target, the announced
//! layout and the return history stay. The newest request wins; a real
//! layout, a close or a flush drops older replies.
//!
//! Each preview has a generation of its own, never the announced layout's. A
//! prefetch or a page-text request still queued for that layout is then stale
//! on the book thread, which skips it; with the same generation it would end
//! the preview with a full layout in the unsaved settings.
//!
//! A book that can't lay out in part replies with a full layout instead
//! (one with a single section or no cache file). That full layout is
//! swallowed, the applied settings are laid out again and the book is not
//! previewed again in this session. Settings that would change between one
//! and two pages also need a full layout, so they are not previewed.

use std::sync::Arc;

use verso_core::document::thread::{Command, Page};
use verso_core::document::typography::{TextShaping, Typography};

use super::types::{PagePixels, ReaderEvent, theme_colors};
use super::{Phase, Session};
use crate::settings::TypographySettings;

/// What a session's preview is doing: the request on the book thread, the
/// newest one waiting behind it, and what the engine holds.
#[derive(Default)]
pub(super) struct Preview {
    /// A preview layout is on the book thread; its reply is awaited.
    sent: Option<Sent>,
    /// The newest request waiting for `sent`'s reply; older ones are dropped.
    waiting: Option<(u64, Typography)>,
    /// The engine holds this typography in partial layout.
    active: bool,
    /// The book can't lay out in part: no more previews this session.
    unsupported: bool,
}

/// A preview layout on the book thread.
struct Sent {
    /// The request id its `Preview` event carries.
    id: u64,
    /// The generation its reply carries.
    generation: u64,
}

impl Preview {
    /// Whether a reply of `generation` answers the sent request.
    pub(super) fn awaits(&self, generation: u64) -> bool {
        self.sent.as_ref().is_some_and(|sent| sent.generation == generation)
    }

    /// Drops whatever a preview left. A real layout uses this; `unsupported`
    /// stays, since it is a fact about the book.
    pub(super) fn clear(&mut self) {
        self.sent = None;
        self.waiting = None;
        self.active = false;
    }
}

impl Session {
    /// A preview is laid out, or on its way: page commands must wait, since
    /// the book thread skips those of the announced layout until the layout
    /// after the preview.
    pub(super) fn previewing(&self) -> bool {
        self.preview.sent.is_some() || self.preview.active
    }

    /// Lays the current passage out with unsaved typography and returns the
    /// request id its `Preview` event carries. None on fixed pages, before
    /// the first page, or when the settings can't be laid out in part.
    pub(super) fn preview_typography(&mut self, typography: TypographySettings) -> Option<u64> {
        if self.phase != Phase::Open || self.fixed || self.preview.unsupported || !self.laid_out() {
            return None;
        }
        let typography = typography.to_core();
        if self.two_pages_with(&typography) != self.two_pages() {
            return None;
        }
        self.next_preview += 1;
        let id = self.next_preview;
        if self.preview.sent.is_none() {
            self.send_preview(id, typography);
        } else {
            // The newest request replaces an older one still waiting.
            self.preview.waiting = Some((id, typography));
        }
        Some(id)
    }

    /// Ends a preview without saving, putting the reader back on the page and
    /// layout it had. Saving the settings instead relayouts at the anchor.
    pub(super) fn end_preview(&mut self) {
        if self.phase != Phase::Open || self.fixed {
            return;
        }
        let sent = self.preview.sent.take().is_some();
        self.preview.waiting = None;
        let active = std::mem::take(&mut self.preview.active);
        if (sent || active) && self.laid_out() {
            self.relayout();
        }
    }

    /// The preview layout for tried text settings: the current page layout,
    /// theme and place, with only the typography unsaved.
    fn send_preview(&mut self, id: u64, typography: Typography) {
        let generation = self.thread.next_generation();
        self.preview.sent = Some(Sent { id, generation });
        self.send(Command::Layout {
            generation,
            typography,
            page: self.effective_page_layout(),
            colors: theme_colors(self.applied.theme),
            position: self.anchor.clone(),
            position_layout: None,
            pdf: None,
            preview: true,
            shaping: Some(self.language.shaping(TextShaping::default())),
            language: Some(self.language.resolve()),
            rtl: Some(self.book_rtl()),
        });
    }

    /// The book thread's answer to the sent request. It is shown even when a
    /// newer one waits, so a steady drag keeps updating; nothing of it enters
    /// the cache or moves the target.
    pub(super) fn receive_preview(&mut self, page: &Arc<Page>) {
        let Some(Sent { id, .. }) = self.preview.sent.take() else { return };
        self.preview.active = true;
        self.events.push(ReaderEvent::Preview {
            request_id: id,
            pixels: PagePixels { width: self.screen.width, height: self.screen.height, rgba: page.pixels.to_vec() },
        });
        if let Some((next, typography)) = self.preview.waiting.take() {
            self.send_preview(next, typography);
        }
    }

    /// A preview came back as a full layout: the book can't lay out in part.
    pub(super) fn preview_fell_back(&mut self) {
        self.preview.unsupported = true;
        self.relayout();
    }
}
