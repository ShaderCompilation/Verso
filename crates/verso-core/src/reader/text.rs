//! The book's text offsets, shared by the reader and the engine.

/// The book's text offsets: total length, where chapters start, where the
/// hidden ranges and saved annotations start, and where the book opened.
/// Text offsets don't depend on the layout, so they survive relayouts.
/// One arrives per open (after the first page, in slices) — also for a
/// book with no text (length 0), so generated-page labels can wait blank
/// instead of flashing screen pages. `length` and `starts` drive time
/// left, the progress line's ticks and generated page labels (see
/// `document::StablePages`); `opened` and `annotations` key their offsets
/// by position string, so a reply under a relayout's generation still lands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextMap {
    /// Characters of text in the book.
    pub length: u64,
    /// Text offset of each chapter start, by position.
    pub starts: std::collections::HashMap<String, u64>,
    /// Merged, sorted `[start, end)` character-offset ranges of marked
    /// non-linear blocks (footnotes, endnotes, `linear="no"` spine items).
    pub marked_hidden: Vec<(u64, u64)>,
    /// Whether the engine recorded any non-linear flows for this book.
    pub has_non_linear_flows: bool,
    /// Text offset of the position the book opened at, by position string:
    /// the saved page is shown without counting, so its own page has no
    /// offset until it is counted. Keyed by position, not page, so a reply
    /// under a relayout's generation still lands.
    pub opened: std::collections::HashMap<String, u64>,
    /// Text offset of each saved annotation's start, by its start position:
    /// the Notes list's generated page labels. Filled by the same batch as
    /// `starts`, from the painted records the last full check accepted; a
    /// new annotation's reply carries its own instead.
    pub annotations: std::collections::HashMap<String, u64>,
}
