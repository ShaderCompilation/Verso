//! The open book's highlights, notes and bookmarks as a reader edits them:
//! the collection, its saves through the annotations worker, the checks
//! that place each entry in the current layout (`Command::Resolve`), new
//! records from a selection or a page's opening words, edits (each a new
//! record in the same place: record files are immutable), the KOReader
//! import and the Markdown export. Replies from an older resolution, layout,
//! request or import are dropped. The app shows the entries and words the
//! typed errors and notices.

mod bookmarks;
mod edits;
mod import_export;
mod replies;
mod state;

use crate::annotations::mark::{Color, Mark, Style};
use crate::{
    annotations::{Annotation, Collection, Kind, export::Export, import::Preview, worker},
    document::{
        Opening, PageMap, Selection,
        thread::{Command, OpeningRequest, Reply, Resolved, Worker},
    },
};
use std::collections::HashMap;
use std::path::PathBuf;

/// One bookmark captured for Undo: its index in the collection's records, the
/// record, its place in `resolved`, and its resolved entry.
pub(super) type RemovedBookmark = (usize, Annotation, usize, Resolved);

/// The page bookmarks the last removal took, with the layout generation they
/// were removed in. A newer removal replaces it.
pub(super) type RemovedBookmarks = Option<(u64, Vec<RemovedBookmark>)>;

#[derive(Default)]
pub struct Annotations {
    pub service: Option<worker::Worker>,
    pub collection: Collection,
    pub revision: u64,
    /// The `Page::annotation_revision` of pages painted with the current
    /// records, from the last resolution (`Reply::Resolved::painted`).
    pub painted: u64,
    /// Highlight id currently hidden from painted pages (while adjusting).
    pub hidden: Option<String>,
    /// The page bookmarks the last removal took, for Undo.
    removal: RemovedBookmarks,
    pub resolved: Vec<Resolved>,
    /// Text offsets of saved annotations' starts, by start position, from
    /// the text map's batch: the fallback for entries whose resolution ran
    /// before the offsets were collected. Kept across relayouts.
    pub offsets: HashMap<String, u64>,
    /// Indices the last applied resolution removed (lost bulk-imported
    /// bookmarks), numbered before the removal; the reader takes them to
    /// remap what it shows of the list.
    pub removed: Vec<usize>,
    pub ready: bool,
    pub resolving: bool,
    pub paint_pending: bool,
    pub pending: bool,
    /// Loading the committed collection failed; nothing can be saved.
    pub load_error: Option<String>,
    /// The latest save failed and its snapshot is waiting for a retry.
    pub save_error: Option<String>,
    /// Saves whose reply wasn't read yet.
    pub unread_saves: usize,
    /// An edit sync wasn't told about, its reply unread or its save failed:
    /// close, sleep and quit tell it once their flush has saved it.
    pub changed: bool,
    /// A save's success was read: the reader tells sync (`Job::Annotated`).
    pub saved: bool,
    /// Reading, parsing or validating the chosen KOReader file failed, or its
    /// preview became stale. Shown only in Import, separate from save retries.
    pub import_error: Option<ImportError>,
    pub preview: Option<Preview>,
    pub preview_resolved: Vec<Resolved>,
    pub import_id: u64,
    pub importing: bool,
    pub exporting: bool,
    /// The latest export's destination, or why it failed. Separate from the
    /// other errors: exporting never changes annotations or their saving.
    pub export_result: Option<Result<PathBuf, String>>,
    /// A page bookmark waiting for its page's opening words, with the
    /// resolution revision it was asked under.
    pub bookmark_request: Option<(OpeningRequest, u64)>,
    /// The last opening-words request ID; IDs are never reused.
    bookmark_id: u64,
    /// The running save toggled a bookmark: its success shows no "Saved"
    /// (the mark or the ribbon is the confirmation). Failures still show.
    quiet: bool,
    /// The KOReader check's reply, for the reader to take.
    pub koreader: Option<Result<Option<(crate::koreader::OnOpen, crate::koreader::Progress)>, String>>,
}

/// What a KOReader import preview found (`Annotations::preview_counts`).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportCounts {
    /// New highlights, including unresolved ones (imported all the same).
    pub highlights: usize,
    pub unresolved_highlights: usize,
    /// New page bookmarks that resolved; only these are imported.
    pub bookmarks: usize,
    pub unresolved_bookmarks: usize,
    pub duplicates: usize,
    pub unsupported: usize,
}

/// What toggling the bookmark on a page did or needs.
#[derive(Debug, PartialEq, Eq)]
pub enum Toggle {
    /// Every bookmark on the page was removed.
    Removed,
    /// A bookmark on the page has a note: ask before removing it.
    Confirm,
    /// The page's opening words were asked for; the bookmark is added when
    /// they arrive (`Annotations::receive_opening`).
    Requested,
}

/// Why an entry can't be added or changed now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditError {
    /// Still loading or checking, or a save is running.
    NotReady,
    /// The entry is gone, or isn't a highlight.
    Missing,
}

/// Something to tell the reader briefly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    LoadFailed(String),
    Saved,
    /// A save that had failed went through (a retry, or a flush).
    SavedAfterRetry,
    SaveFailed(String),
    /// The page's opening words couldn't be read for a new bookmark.
    BookmarkFailed(String),
    Edit(EditError),
}

/// Why the import has no preview to confirm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// Reading, parsing or validating the file failed.
    Failed(String),
    /// The saved entries changed, or were checked again, under the preview.
    HighlightsChanged,
    /// The text settings changed under the preview (a relayout).
    TextChanged,
}

impl Annotations {
    /// A new highlight for `selection` (not yet added or saved), in the
    /// `mark`'s style and colour; `chapter` is its start's. None before the
    /// book's annotations opened.
    pub fn draft(&self, selection: &Selection, mark: Mark, chapter: String) -> Option<Annotation> {
        self.service.as_ref()?;
        let range = selection.range.clone();
        Some(self.record(Kind::Highlight, mark, range, selection.text.clone(), chapter, ""))
    }

    /// A new record of the open book; `salt` goes into its id before the
    /// start position.
    fn record(
        &self,
        kind: Kind,
        mark: Mark,
        range: crate::document::TextRange,
        quotation: String,
        chapter: String,
        salt: &str,
    ) -> Annotation {
        let book = self.service.as_ref().map(|w| w.book.annotation_id.clone()).unwrap_or_default();
        let created = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let id = crate::annotations::digest(format!("{book}:{created}:{salt}{}", range.start.0).as_bytes());
        Annotation {
            version: 1,
            kind,
            style: mark.style,
            color: mark.color,
            id,
            book,
            fingerprint: self.fingerprint(),
            range,
            quotation,
            created: crate::annotations::created_now(),
            chapter,
            note: None,
            provenance: None,
        }
    }
}

/// Entries for tests: highlights in saved order, loaded and ready.
#[cfg(any(test, feature = "test-support"))]
pub mod testing {
    use super::*;

    /// A highlight `id` quoting "Quote {id}", with `note`.
    pub fn entry(id: &str, note: Option<&str>) -> Annotation {
        Annotation {
            version: 1,
            kind: Kind::Highlight,
            style: Default::default(),
            color: Default::default(),
            id: id.into(),
            book: "book".into(),
            fingerprint: "content".into(),
            range: crate::document::TextRange {
                start: crate::document::Position("/a".into()),
                end: crate::document::Position("/b".into()),
            },
            quotation: format!("Quote {id}"),
            created: "2026-11-15".into(),
            chapter: "Chapter".into(),
            note: note.map(Into::into),
            provenance: Some(crate::annotations::Provenance { source: "s".into(), entry: id.into() }),
        }
    }

    /// Loaded annotations holding a highlight for each of `ids`.
    pub fn ready(ids: &[&str]) -> Annotations {
        let mut state = Annotations { ready: true, ..Default::default() };
        for id in ids {
            state.collection.add(entry(id, None));
        }
        state
    }

    /// A loaded, resolved state: highlights "h0", "h1" on pages 2 and 6, and
    /// bookmarks "b0" (p. 4) and "b1", "b2" (both p. 6 after a size change).
    pub fn with_bookmarks() -> Annotations {
        let mut state = ready(&["h0", "b0", "h1", "b1", "b2"]);
        for i in [1, 3, 4] {
            state.collection.records[i].kind = Kind::Bookmark;
        }
        state.resolved = [(0, 2), (1, 4), (3, 6), (4, 6), (2, 6)]
            .into_iter()
            .map(|(index, page)| Resolved { index, page: Some(page), last: page, offset: None })
            .collect();
        state
    }
}

#[cfg(test)]
mod tests;
