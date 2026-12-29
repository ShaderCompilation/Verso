//! The book thread's replies. One of an older generation is dropped, so what
//! reaches Kotlin always belongs to the layout announced last.

use std::sync::Arc;

use verso_core::document::PageText;
use verso_core::document::Refused;
use verso_core::document::thread::{Page, PageTextRequest, Reply};
use verso_core::document::typography::Typography;
use verso_core::reader::shows;

use super::types::{ReaderEvent, ReaderFailure, ReaderPageText};
use super::{Phase, Session};

impl Session {
    /// Takes what the book thread and the language detection have ready.
    pub(super) fn receive(&mut self) {
        for reply in self.thread.drain(self.lease) {
            // The engine's own failure (generation 0) can come while loading.
            let engine = matches!(reply, Reply::Error { generation: 0, .. });
            if self.phase == Phase::Open || self.phase == Phase::Loading && engine {
                self.reply(reply);
            }
        }
        if self.phase == Phase::Open {
            self.receive_annotations();
            self.receive_language();
            self.receive_sync();
            self.receive_storyteller();
        }
        if self.thread.is_gone() {
            self.lost();
        }
    }

    pub(super) fn reply(&mut self, reply: Reply) {
        let current = self.cache.generation;
        match reply {
            // A preview that had to lay out in full: the book can't lay out
            // in part. It must not move the reader: swallow it (its page is
            // stale by then) and lay the applied settings out again.
            Reply::Opened { generation, .. } if self.preview.awaits(generation) => {
                self.preview_fell_back();
            }
            Reply::Opened {
                generation,
                metadata,
                toc,
                page_map,
                pages,
                columns,
                current: page,
                part,
                lost,
                pdf,
                contents_pending,
                flows,
                starts,
                ..
            } if generation == current => {
                if lost {
                    log::warn!("the saved place isn't in {}: it opens at the start", self.book.id);
                }
                self.metadata = metadata;
                self.set_toc(toc);
                self.page_map = page_map;
                self.contents_pending = contents_pending;
                self.pages = pages.max(1);
                self.columns = columns;
                self.flows = flows;
                self.starts = starts;
                self.pdf = pdf;
                self.latch_stable_screen();
                // The crop computed on the first open, or a corrected view.
                // Uncustomized fixed books only cache auto-crop boxes so shared
                // defaults still apply on later opens.
                if let (Some(view), Some(writer)) = (&self.pdf, &self.writer) {
                    if self.pdf_customized {
                        if self.saved_pdf.as_ref() != Some(view) {
                            self.saved_pdf = Some(view.clone());
                            writer.save_pdf_view(view.clone());
                        }
                    } else if view.boxes != self.saved_pdf.as_ref().and_then(|s| s.boxes) {
                        let cached = verso_core::document::pdf::PdfView {
                            boxes: view.boxes,
                            panels: view.panels,
                            direction: view.direction,
                            customized: false,
                            ..Default::default()
                        };
                        self.saved_pdf = Some(cached.clone());
                        writer.save_pdf_view(cached);
                    }
                }
                self.rebuild_hidden();
                self.resolve_annotations();
                self.target = (page.min(self.pages - 1), part);
                self.announce_layout();
                self.announce_contents();
                self.locate_return();
                if self.is_fixed_continuous() {
                    // Drawn as an area, so no page of its own follows.
                    let page = self.continuous_shown_page(generation, self.target.0);
                    self.announce(&page);
                }
            }
            reply @ Reply::Resolved { generation, .. } if generation == current => {
                self.receive_resolved(reply);
            }
            Reply::Selection { request, result } => {
                if request.id & super::search::HIT_ID != 0 {
                    self.receive_search_hit(request, result);
                } else {
                    self.receive_selection(request, result);
                }
            }
            Reply::Opening { request, result } => {
                self.receive_opening(request, result);
            }
            Reply::Narration { generation, request_id, cue, page } if generation == current => {
                self.events.push(ReaderEvent::CueLocated {
                    generation,
                    request_id,
                    cue: cue.map(|i| i as u32),
                    page: page.map(|i| i as u32),
                });
            }
            Reply::PageCues { generation, number, cue_rects } if generation == current => {
                let cue_rects = super::narration::shapes(&cue_rects, self.edge_tolerance());
                self.events.push(ReaderEvent::PageCues { generation, page: number as u32, cue_rects });
            }
            Reply::StorytellerResolved { generation, request_id, resolved } if generation == current => {
                self.receive_storyteller_resolved(generation, request_id, resolved);
            }
            Reply::PageText { request, result } => {
                self.receive_page_text(request, result);
            }
            Reply::PageWords { request, result } => {
                self.receive_page_words(request, result);
            }
            Reply::Link { request, result } => self.receive_link(request, result),
            Reply::Located { request, found } => self.receive_located(request, found),
            Reply::Image { request, result } => self.receive_image(request, result),
            Reply::Search { request, result } => self.receive_search(request, result),
            Reply::Contents { generation, toc } if generation == current => {
                self.set_toc(toc);
                self.contents_pending = false;
                self.announce_contents();
                self.recount();
                if !self.laying_out {
                    self.emit_chrome();
                }
            }
            Reply::TextMap { generation, map } if generation >= self.opened => {
                self.annotations.offsets = map.annotations.clone();
                let available_before = self.hide_notes_available();
                let stable_before = self.stable_pages();
                self.text = Some(map);
                self.latch_stable_screen();
                let numbering_changed = self.stable_pages() != stable_before;
                self.recount_from(available_before);
                if numbering_changed {
                    self.announce_numbering();
                } else if !self.laying_out {
                    // Ticks and time left come from the text map.
                    self.emit_chrome();
                }
            }
            Reply::Preview(page) if self.preview.awaits(page.generation) => {
                self.receive_preview(&page);
            }
            Reply::Page(page) if page.generation == current => {
                if !self.page_current(&page) {
                    // Drawn before the latest contrast, annotation paint or fit:
                    // only the wanted page is asked for again.
                    self.cache.dropped(page.number, page.part);
                    if shows(&page, self.target.0, self.target.1) {
                        self.request_target();
                    }
                    return;
                }
                if !self.neighbours && !shows(&page, self.target.0, self.target.1) {
                    // Asked for before the app went out of sight.
                    return self.cache.dropped(page.number, page.part);
                }
                let page = self.cache_page(page);
                if shows(&page, self.target.0, self.target.1) {
                    self.announce(&page);
                } else if self.cache.get(page.number, page.part).is_some() {
                    let page = self.describe(&page);
                    self.events.push(ReaderEvent::NeighbourReady { page });
                }
            }
            Reply::FixedRegion { generation, request_id, page, frame, pixels } => {
                self.receive_fixed_region(generation, request_id, page, frame, pixels);
                self.fixed_view_synced(generation, request_id);
            }
            Reply::FixedContinuous { generation, request_id, continuous, pixels } => {
                self.receive_fixed_continuous(generation, request_id, continuous, pixels);
            }
            Reply::ContinuousFailed { generation, request_id, page, message } if generation == current => {
                self.continuous_failed(request_id, page, message);
            }
            Reply::Jumped { jump, page } if page.generation == current => {
                // Presented already, so only this reaches its places.
                let stayed = jump == self.jump
                    && self.shown.as_ref().is_some_and(|shown| {
                        (shown.generation, shown.number, shown.part) == (page.generation, page.number, page.part)
                    });
                if stayed {
                    self.settle_history();
                }
                if jump == self.jump {
                    self.jump = 0;
                    self.jump_destination = None;
                    self.target = (page.number, page.part);
                }
                if !self.page_current(&page) {
                    self.cache.dropped(page.number, page.part);
                    if shows(&page, self.target.0, self.target.1) {
                        self.request_target();
                    }
                    return;
                }
                let page = self.cache_page(page);
                if shows(&page, self.target.0, self.target.1) {
                    self.announce(&page);
                }
            }
            // Dropped for a newer turn or a jump: asked for again if it is
            // wanted now; otherwise the next prefetch does.
            Reply::PrefetchDropped { generation, number, part } if generation == current => {
                self.cache.dropped(number, part);
                if number == self.target.0 {
                    self.request_target();
                } else {
                    self.prefetch_settled();
                }
            }
            Reply::PageFailed { generation, number, part, message } if generation == current => {
                self.cache.dropped(number, part);
                // The region that changes the fit may be what failed.
                self.fixed_state.end_resync();
                log::error!("page {}: {message}", number + 1);
                // A failed prefetch must not abandon a turn under way.
                if number == self.target.0
                    && self.cache.resolve(number, part) == self.cache.resolve(number, self.target.1)
                {
                    if self.announced.is_none() {
                        return self.open_failed(ReaderFailure::Damaged, message);
                    }
                    self.target_announced();
                    if self.jump == 0 {
                        self.sync_landing_lost();
                    }
                    self.events.push(ReaderEvent::PageFailed { page: number as u32, detail: message });
                }
            }
            // The preview's layout failed: back to the applied settings.
            Reply::Error { generation, message, jump: None, .. } if self.preview.awaits(generation) => {
                log::error!("text preview: {message}");
                self.preview_fell_back();
            }
            Reply::Error { generation, message, refused, jump } if generation == 0 || generation == current => {
                log::error!("{message}");
                if self.announced.is_some() && !self.reopening && generation != 0 {
                    return self.failed(message, jump);
                }
                // A jump asked for before the first page went nowhere: the
                // page it replaced (cached, never announced) opens the book,
                // as a failed jump after the first page leaves reading there.
                if generation != 0
                    && jump.is_some_and(|jump| jump != 0 && jump == self.jump)
                    && let Some(page) = self.target_page()
                {
                    self.jump = 0;
                    self.jump_destination = None;
                    self.announce(&page);
                    self.events.push(ReaderEvent::Failed { detail: message });
                    return;
                }
                let reason = match refused {
                    Some(Refused::Drm) => ReaderFailure::Drm,
                    Some(Refused::Password) => ReaderFailure::Password,
                    Some(Refused::Changed) => ReaderFailure::LinkedChanged,
                    None if generation == 0 => ReaderFailure::Engine,
                    None => ReaderFailure::Damaged,
                };
                self.open_failed(reason, message);
            }
            _ => {}
        }
    }

    /// Whether the page was drawn with the settings, annotation paint and
    /// fixed-page fit applied now.
    fn page_current(&self, page: &Page) -> bool {
        let contrast_ok = self.fixed || page.contrast == Typography::CONTRAST.clamp(self.applied.typography.contrast);
        let paint_ok = self.annotations.service.is_none()
            || self.annotations.resolving
            || page.annotation_revision == self.annotations.painted;
        contrast_ok && paint_ok && !self.fixed_state.resyncing()
    }

    /// Keeps a page drawn now, with a fresh paint revision, and returns it
    /// without its pixels.
    fn cache_page(&mut self, page: Arc<Page>) -> Arc<Page> {
        self.next_revision += 1;
        self.revisions.insert((page.generation, page.number, page.part), self.next_revision);
        let page = self.cache.insert(page, self.target);
        self.request_cues(&page);
        self.offer_drawn(&page);
        page
    }

    /// A layout or jump failed with a page already shown: reading goes on
    /// there, in whatever layout the engine has. A failed older jump leaves a
    /// newer jump, turn or layout alone.
    fn failed(&mut self, detail: String, jump: Option<u64>) {
        if let Some(jump) = jump {
            if jump != self.jump {
                self.events.push(ReaderEvent::Failed { detail });
                return;
            }
            self.jump = 0;
            self.jump_destination = None;
        } else {
            self.jump = 0;
            self.jump_destination = None;
            self.pending_jump = None;
            self.pending_page = None;
        }
        if std::mem::take(&mut self.laying_out) {
            // Its page numbers come with the new generation.
            self.announce_layout();
        }
        self.target_announced();
        self.sync_landing_lost();
        // A jump that went nowhere leaves no way back to the page still shown.
        self.settle_history();
        self.events.push(ReaderEvent::Failed { detail });
        if self.cache.get(self.target.0, self.target.1).is_none() {
            self.request_target();
        }
    }

    /// Accepts accessible page text only when it matches the latest request,
    /// active layout generation, and currently shown `(page, part)`.
    pub(super) fn receive_page_text(&mut self, request: PageTextRequest, result: Result<PageText, String>) {
        if request.id != self.page_text_request || request.generation != self.cache.generation {
            return;
        }
        let Some(shown) = &self.shown else { return };
        if (shown.generation, shown.number, shown.part) != (request.generation, request.page, request.part) {
            return;
        }
        match result {
            Ok(page_text) => {
                self.events.push(ReaderEvent::PageTextReady {
                    text: ReaderPageText {
                        generation: request.generation,
                        page: request.page as u32,
                        part: request.part as u32,
                        rtl: self.turns_rtl(),
                        text: page_text.text,
                        has_images: page_text.has_images || shown.images,
                        fixed: self.fixed,
                        truncated: page_text.truncated,
                    },
                });
            }
            Err(detail) => {
                log::warn!("page text {}: {detail}", request.page + 1);
            }
        }
    }
}
