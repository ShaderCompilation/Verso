//! The reader's highlights, notes and bookmarks. `State` is
//! `verso_core::reader::annotations`'s `Annotations`: the book's annotation
//! collection, its saves, imports and page resolutions. `View` is the Notes
//! overlay (the list, an entry's details and the note editor); `ExtendBar` is
//! the Previous/Next/Done/Cancel bar while a selection is extended across
//! pages. The functions here word the core's errors and notices.

mod draw;
mod extend_bar;
mod input;
mod view;

use view::{bookmark_label, format_page_status};

use crate::{
    gfx::{HAlign, Icon},
    i18n::L10n,
    platform::TextInput,
    screens::{dictionary::style_icon, format::color_name},
    ui::{
        gesture::Gesture,
        theme::{INK2, PAPER, Theme},
        widget::DrawCx,
        widgets::{
            Button, ButtonKind, IconButton, Keyboard, KeyboardLayout, List, ListEvent, Pager, Row, Segment, Segmented,
            TextArea, TextField, TopBar,
        },
    },
};
use std::borrow::Cow;
use std::path::PathBuf;
use verso_core::annotations::mark::{Color, Style};
use verso_core::geom::Rect;
use verso_core::page_layout::PageNumbers;
pub(super) use verso_core::reader::annotations::{Annotations as State, Toggle};
use verso_core::reader::annotations::{EditError, ImportCounts, ImportError, Notice};
use verso_core::{
    annotations::{Annotation, Kind, NOTE_LIMIT},
    document::PageNumbering,
};
/// Why a highlight or note can't be saved right now.
pub(super) fn not_ready(l10n: L10n) -> Cow<'static, str> {
    l10n.t("notes-not-ready")
}
/// Why an entry couldn't be added or changed.
pub(super) fn edit_error(error: EditError, l10n: L10n) -> Cow<'static, str> {
    match error {
        EditError::NotReady => not_ready(l10n),
        EditError::Missing => l10n.t("notes-highlight-missing"),
    }
}
/// A notice from the annotations, to show briefly.
pub(super) fn notice(notice: &Notice, l10n: L10n) -> String {
    match notice {
        Notice::LoadFailed(e) => l10n.fmt("notes-load-error", &[("error", e.as_str().into())]),
        Notice::Saved => l10n.t("notes-saved").into_owned(),
        Notice::SavedAfterRetry => l10n.t("notes-saved-after-retry").into_owned(),
        Notice::SaveFailed(e) => l10n.fmt("notes-save-error", &[("error", e.as_str().into())]),
        Notice::BookmarkFailed(e) => l10n.fmt("notes-bookmark-error", &[("error", e.as_str().into())]),
        Notice::Edit(e) => edit_error(*e, l10n).into_owned(),
    }
}
/// Why the import has no preview, as the Import view says it.
fn import_error(error: &ImportError, l10n: L10n) -> String {
    let error = match error {
        ImportError::Failed(e) => Cow::Borrowed(e.as_str()),
        ImportError::HighlightsChanged => l10n.t("notes-import-highlights-changed"),
        ImportError::TextChanged => l10n.t("notes-import-text-changed"),
    };
    l10n.fmt("notes-import-error", &[("error", error.as_ref().into())])
}
/// The import preview's status: what is new by kind, what was found
/// before, and what won't show on a page or isn't imported.
fn import_summary(c: &ImportCounts, l10n: L10n) -> String {
    let mut text = l10n.fmt(
        "notes-import-summary",
        &[
            ("highlights", c.highlights.into()),
            ("bookmarks", c.bookmarks.into()),
            ("duplicates", c.duplicates.into()),
            ("unresolved", (c.unresolved_highlights + c.unresolved_bookmarks).into()),
            ("unsupported", c.unsupported.into()),
        ],
    );
    // One paragraph after the counts, so the text stays clear of the
    // Confirm button on 6" screens in landscape.
    text.push_str("\n\n");
    let mut notes = Vec::new();
    if c.unresolved_highlights > 0 {
        notes.push(l10n.t("notes-import-unresolved-highlights"));
    }
    if c.unresolved_bookmarks > 0 {
        notes.push(l10n.t("notes-import-unresolved-bookmarks"));
    }
    notes.push(l10n.t("notes-import-one-way"));
    for (i, part) in notes.iter().enumerate() {
        if i > 0 {
            text.push(' ');
        }
        text.push_str(part);
    }
    text
}
pub(super) enum Event {
    Close,
    Jump(usize),
    Remove(usize),
    Preview(PathBuf),
    Confirm,
    CancelImport,
    Retry,
    /// Save the editor's note (raw text; blank means no note).
    SaveNote(NoteTarget, String),
    DeleteNote(usize),
    /// Restyle highlight `.0`: what the details sheet now shows picked.
    Style(usize, Style, Color),
    /// Adjust highlight `.0`'s range in the reader.
    Adjust(usize),
    Export,
}
/// What the note editor writes to.
#[derive(Clone)]
pub(super) enum NoteTarget {
    /// A selection that isn't saved yet; saving the note saves it too.
    New(Box<Annotation>),
    /// A saved entry, by index.
    Existing(usize),
}
enum Mode {
    List,
    Detail(usize),
    Import,
    Note(NoteTarget),
}
/// The Notes list's filter segments, in order.
fn filters(l10n: L10n) -> [Cow<'static, str>; 3] {
    [l10n.t("notes-filter-all"), l10n.t("notes-filter-highlights"), l10n.t("notes-filter-bookmarks")]
}
pub(super) struct View {
    l10n: L10n,
    top: TopBar,
    close: IconButton,
    list: List,
    pager: Pager,
    /// All · Highlights · Bookmarks; hidden for a tapped overlap subset.
    filter: Segmented,
    /// Colour screens: one chip per colour below the filter, hidden with it.
    chips: Option<Segmented>,
    /// The picked chip: only highlights of this colour are listed.
    chip: Option<Color>,
    /// A highlight's details: its style, and (colour screens) its colour.
    styles: Segmented,
    colors: Option<Segmented>,
    ids: Vec<usize>,
    /// True when opened for a tapped overlap subset rather than the full list.
    subset: bool,
    mode: Mode,
    import: Button,
    export: Button,
    primary: Button,
    remove: Button,
    retry: Button,
    edit_note: Button,
    delete_note: Button,
    adjust: Button,
    save_note: Button,
    cancel_note: Button,
    field: TextField,
    note: TextArea,
    keyboard: Keyboard,
    screen: Rect,
    body: Rect,
    /// The list's rows: below the filter, down to the export status line.
    list_rect: Rect,
    row_h: i32,
    /// The page shown when the list opened: the list starts near it.
    here: Option<usize>,
    /// No entry had a page yet when `show_here` last ran.
    unplaced: bool,
    /// A bookmark's details text; a highlight's ends above its style rows.
    detail_body: Rect,
    highlight_body: Rect,
    detail_pages: Vec<String>,
    preview_path: Option<PathBuf>,
}
pub(super) struct ExtendBar {
    buttons: Vec<Button>,
    rect: Rect,
    /// The current touch started on the bar (and not on a selection handle).
    owns: bool,
}

#[cfg(test)]
mod tests;
