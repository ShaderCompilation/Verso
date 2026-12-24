//! The open book's language for dictionary sets and word forms
//! (`verso_core::reader::language`). The reader's side:
//! `detected_language`, `book_language`, `start_language_detection`,
//! `receive_language`.
use super::*;
use verso_core::library::language::DetectedLanguage;

impl Reader {
    /// The language saved in the book's state, if any.
    pub fn detected_language(&mut self, detected: Option<DetectedLanguage>) {
        self.language.detected = detected;
    }
    /// The book language for dictionary sets and word forms: a reliable
    /// detection, else the tag.
    pub(super) fn book_language(&self) -> String {
        self.language.resolve()
    }
    /// Detects the book's language on a background thread; the result
    /// arrives in `on_background` and is saved with the reading state.
    pub(super) fn start_language_detection(&mut self) {
        let Some(path) = self.book_path.clone() else { return };
        self.language.start(path, self.worker.waker());
    }
    /// The book's effective shaping (`Light` → `Full` for RTL/complex scripts).
    pub(super) fn effective_shaping(&self) -> verso_core::document::typography::TextShaping {
        self.language.shaping(self.settings.text_shaping)
    }
    /// Relayouts in `Full` once language detection promoted shaping, or
    /// with the new direction once detection flipped the two-page
    /// decision, once no layout is under way and no text settings are
    /// being tried. It goes through `relayout` like a settings change (a
    /// jump in flight becomes the pending position); the full
    /// `send_layout` clears the flag.
    pub(super) fn maybe_language_relayout(&mut self) {
        if self.language.pending_relayout && !self.trying_text() && !self.layout.busy() {
            self.relayout();
        }
    }
    pub(super) fn receive_language(&mut self) {
        let Some(detected) = self.language.receive() else { return };
        self.persistence.save_language(detected.clone());
        let before = self.book_language();
        let before_shaping = self.effective_shaping();
        let before_two_pages = self.two_pages_now();
        self.language.detected = Some(detected);
        self.sync_overlay_rtl();
        // The warm-up (or a lookup) already ran with the tag:
        // warm the detected language's word forms instead.
        if self.book_language() != before && self.dictionary_prepare_at.is_none() && self.dictionary.is_some() {
            let selection = self.dictionary_selection(&self.store.book(&self.id));
            self.dictionary_service().prepare(selection);
        }
        if self.pdf.is_none()
            && (self.effective_shaping() != before_shaping || self.two_pages_now() != before_two_pages)
        {
            self.language.pending_relayout = true;
            self.maybe_language_relayout();
        }
    }
}
