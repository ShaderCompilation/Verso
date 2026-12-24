//! Tests for the reader's annotations: resolutions, saves, edits, bookmarks
//! and the KOReader import.

use super::testing::{entry, ready, with_bookmarks};
use super::*;

#[test]
fn obsolete_resolutions_and_cancelled_imports_never_change_saved_entries() {
    let mut state = Annotations { revision: 7, resolving: true, import_id: 9, importing: true, ..Default::default() };
    let reply = |revision, preview| Reply::Resolved {
        generation: 1,
        revision,
        entries: vec![Resolved { index: 0, page: Some(3), last: 3, offset: None }],
        openings: vec![],
        preview,
        painted: 0,
    };
    assert!(!state.receive(reply(6, false)));
    assert!(state.resolved.is_empty());
    assert!(!state.receive(reply(8, true)));
    assert!(state.preview_resolved.is_empty());
    state.cancel_import();
    assert!(!state.receive(reply(9, true)));
    assert!(state.collection.records.is_empty());
    assert!(state.receive(reply(7, false)));
    assert!(!state.resolving);
    assert_eq!(state.resolved[0].page, Some(3));
}
#[test]
fn committed_resolution_invalidates_queued_running_and_completed_import_previews() {
    for stage in 0..3 {
        let mut state = ready(&["saved"]);
        let mut sent = Vec::new();
        state.start_import("/metadata.epub.lua".into());
        let old = state.import_id;
        let preview = Preview { records: vec![entry("imported", None)], ..Default::default() };
        let resolved = |revision, preview| Reply::Resolved {
            generation: 1,
            revision,
            entries: vec![Resolved { index: 0, page: Some(3), last: 3, offset: None }],
            openings: vec![],
            preview,
            painted: 0,
        };
        if stage >= 1 {
            state.apply(worker::Reply::Preview(old, Ok(preview.clone())), 1, &mut |c| sent.push(c));
            assert!(matches!(sent.pop(), Some(Command::Resolve { preview: true, .. })));
        }
        if stage == 2 {
            assert!(state.receive(resolved(old, true)));
            assert!(!state.importing && state.preview.is_some());
        }

        state.resolve_with(1, &mut |c| sent.push(c));
        assert!(matches!(sent.pop(), Some(Command::Resolve { preview: false, .. })));
        assert!(!state.importing && state.preview.is_none());
        assert!(state.preview_resolved.is_empty());
        assert_eq!(state.import_error, Some(ImportError::HighlightsChanged));
        assert_ne!(state.import_id, old);
        // Either worker may finish obsolete work after cancellation.
        state.apply(worker::Reply::Preview(old, Ok(preview.clone())), 1, &mut |c| sent.push(c));
        assert!(sent.is_empty(), "stale I/O cannot restart preview resolution");
        assert!(!state.receive(resolved(old, true)));
        assert!(state.preview.is_none(), "an invalidated preview cannot be confirmed");
        assert_eq!(state.collection.records.len(), 1, "saved highlights stay untouched");

        assert!(state.receive(resolved(state.revision, false)));
        state.start_import("/metadata.epub.lua".into());
        let retried = state.import_id;
        assert!(state.importing && state.import_error.is_none());
        state.apply(worker::Reply::Preview(retried, Ok(preview)), 1, &mut |c| sent.push(c));
        assert!(matches!(sent.pop(), Some(Command::Resolve { preview: true, .. })));
        assert!(state.receive(resolved(retried, true)));
        assert!(!state.importing && state.preview.is_some(), "retry reaches a confirmable preview");
    }
}

#[test]
fn import_errors_stay_separate_and_a_flushed_retry_clears_only_the_save_error() {
    let mut state = Annotations { ready: true, ..Default::default() };
    let mut sent = vec![];
    let mut send = |c: Command| sent.push(c);
    state.pending = true;
    assert!(state.apply(worker::Reply::Saved(Err("disk full".into())), 1, &mut send).is_some());
    assert_eq!(state.save_error.as_deref(), Some("disk full"));
    assert!(!state.pending);
    state.start_import("/missing/metadata.epub.lua".into());
    let id = state.import_id;
    assert!(state.apply(worker::Reply::Preview(id, Err("not found".into())), 1, &mut send).is_none());
    assert_eq!(state.import_error, Some(ImportError::Failed("not found".into())));
    assert_eq!(state.save_error.as_deref(), Some("disk full"), "import errors never replace save errors");
    // A stale preview reply after a newer request changes nothing.
    state.start_import("/other.lua".into());
    assert!(state.import_error.is_none());
    state.apply(worker::Reply::Preview(id, Err("old".into())), 1, &mut send);
    assert!(state.import_error.is_none() && state.importing);
    // The ordered worker reports a retry that a flush completed.
    let message = state.apply(worker::Reply::Saved(Ok(())), 1, &mut send);
    assert_eq!(message, Some(Notice::SavedAfterRetry));
    assert!(state.save_error.is_none());
    assert!(state.importing, "queued import state survives the save acknowledgement");
    assert!(sent.is_empty());
}
#[test]
fn a_failed_save_does_not_mark_sync_but_a_saved_one_does() {
    let mut state = Annotations { ready: true, ..Default::default() };
    let mut sent = vec![];
    let mut send = |c: Command| sent.push(c);
    state.save();
    state.apply(worker::Reply::Saved(Err("disk full".into())), 1, &mut send);
    assert!(!state.saved && state.changed, "a failed save tells sync nothing until a flush saves it");
    // Two saves in a row: the second's reply counts too.
    state.save();
    state.save();
    for unread in [true, false] {
        state.apply(worker::Reply::Saved(Ok(())), 1, &mut send);
        assert!(std::mem::take(&mut state.saved), "a saved edit tells sync");
        assert_eq!(state.changed, unread, "close tells it again only for an unread reply");
    }
}
fn opening(start: &str) -> Opening {
    Opening {
        range: crate::document::TextRange {
            start: crate::document::Position(start.into()),
            end: crate::document::Position(format!("{start}/text().20")),
        },
        text: "It was a bright cold".into(),
        offset: None,
    }
}
#[test]
fn a_new_bookmark_keeps_its_opening_offset_in_its_resolved_entry() {
    let mut state = with_bookmarks();
    let mut sent = vec![];
    // Page 3 has no bookmark: toggling asks for its opening words, whose
    // reply carries the start's text offset.
    assert_eq!(state.toggle_with(1, 3, false, &mut |c| sent.push(c)), Ok(Toggle::Requested));
    let Some(Command::Opening(request)) = sent.pop() else { panic!("asks for the opening words") };
    let mut opening = opening("/p[3]");
    opening.offset = Some(7_200);
    assert!(state.receive_opening(request, Ok(opening), 1, "Chapter".into()).is_none());
    let entry = state.resolved.iter().find(|e| e.page == Some(3)).expect("the bookmark resolved");
    assert_eq!(entry.offset, Some(7_200), "the new bookmark keeps its start offset");
}
#[test]
fn toggling_adds_one_bookmark_and_removes_every_bookmark_on_the_page() {
    let mut state = with_bookmarks();
    let mut sent = vec![];
    assert_eq!(state.bookmarks_on(6), vec![3, 4]);
    assert!(state.bookmarked(4) && !state.bookmarked(2), "a highlight is not a bookmark");
    assert_eq!((state.highlight(0), state.highlight(1), state.highlight(2)), (Some(0), Some(2), None));

    // One bookmark: removed at once; the highlight numbers cached pages
    // hold still name the same highlights.
    assert_eq!(state.toggle_with(1, 4, false, &mut |c| sent.push(c)), Ok(Toggle::Removed));
    assert!(sent.is_empty() && state.pending, "removing needs no engine call, just a save");
    assert_eq!(state.collection.manifest.records, ["h0", "h1", "b1", "b2"]);
    assert!(!state.bookmarked(4));
    assert_eq!(state.ordered(), vec![0, 2, 3, 1], "reading order kept, indices shifted");
    assert_eq!((state.highlight(0), state.highlight(1)), (Some(0), Some(1)));
    assert_eq!(state.toggle_with(1, 6, false, &mut |c| sent.push(c)), Err(EditError::NotReady), "while saving");
    state.pending = false;

    // Several bookmarks on one page: all go, after asking when one has a note.
    state.collection.records[3].note = Some("typed".into());
    assert_eq!(state.toggle_with(1, 6, false, &mut |c| sent.push(c)), Ok(Toggle::Confirm));
    assert_eq!(state.collection.records.len(), 4, "nothing removed before confirming");
    assert_eq!(state.toggle_with(1, 6, true, &mut |c| sent.push(c)), Ok(Toggle::Removed));
    assert_eq!(state.collection.manifest.records, ["h0", "h1"]);
    assert_eq!(state.ordered(), vec![0, 1]);
    state.pending = false;

    // No bookmark: the page's opening words are asked for, then added.
    assert_eq!(state.toggle_with(1, 6, false, &mut |c| sent.push(c)), Ok(Toggle::Requested));
    let Some(Command::Opening(request)) = sent.pop() else { panic!("asks for the opening words") };
    assert_eq!((request.generation, request.page), (1, 6));
    assert!(!state.can_toggle(), "one request at a time");
    assert!(state.receive_opening(request, Ok(opening("/p[9]")), 1, "Chapter 2".into()).is_none());
    let added = state.collection.records.last().unwrap();
    assert_eq!(added.kind, Kind::Bookmark);
    assert_eq!((added.quotation.as_str(), added.chapter.as_str()), ("It was a bright cold", "Chapter 2"));
    assert_eq!(added.range.start.0, "/p[9]");
    assert!(state.pending && state.bookmarked(6));
    assert_eq!(state.ordered(), vec![0, 2, 1], "the page start comes before a highlight on that page");
    // Bookmark saves are quiet: the mark is the confirmation. A failure
    // still says so, and a highlight's save still says "Saved".
    assert_eq!(state.apply(worker::Reply::Saved(Ok(())), 1, &mut |c| sent.push(c)), None);
    assert_eq!(state.toggle_with(1, 6, false, &mut |c| sent.push(c)), Ok(Toggle::Removed));
    let failed = state.apply(worker::Reply::Saved(Err("disk full".into())), 1, &mut |c| sent.push(c));
    assert_eq!(failed, Some(Notice::SaveFailed("disk full".into())));
    state.save();
    assert_eq!(state.apply(worker::Reply::Saved(Ok(())), 1, &mut |c| sent.push(c)), Some(Notice::SavedAfterRetry));
    state.save();
    assert_eq!(state.apply(worker::Reply::Saved(Ok(())), 1, &mut |c| sent.push(c)), Some(Notice::Saved));
    assert_eq!(state.highlight(1), Some(1));
}
#[test]
fn stale_or_failed_opening_replies_add_nothing() {
    let mut state = with_bookmarks();
    let mut sent = vec![];
    let ask = |state: &mut Annotations, page| {
        let mut sent = vec![];
        assert_eq!(state.toggle_with(1, page, false, &mut |c| sent.push(c)), Ok(Toggle::Requested));
        match sent.pop() {
            Some(Command::Opening(r)) => r,
            _ => panic!("asks for the opening words"),
        }
    };
    let count = state.collection.records.len();
    // A newer layout.
    let request = ask(&mut state, 3);
    assert!(state.receive_opening(request, Ok(opening("/p")), 2, String::new()).is_none());
    // A different request.
    let request = ask(&mut state, 3);
    let other = OpeningRequest { id: request.id + 1, ..request };
    assert!(state.receive_opening(other, Ok(opening("/p")), 1, String::new()).is_none());
    assert!(state.bookmark_request.is_some(), "still waiting for its own reply");
    // A resolution started meanwhile (a relayout or another change).
    state.resolve_with(1, &mut |c| sent.push(c));
    assert!(matches!(sent.pop(), Some(Command::Resolve { fingerprint, .. }) if fingerprint.is_empty()));
    assert!(state.bookmark_request.is_none() && state.bookmarks_on(6).is_empty());
    assert!(state.receive_opening(request, Ok(opening("/p")), 1, String::new()).is_none());
    state.receive(Reply::Resolved {
        generation: 1,
        revision: state.revision,
        entries: (0..count).map(|index| Resolved { index, page: Some(1), last: 1, offset: None }).collect(),
        openings: vec![],
        preview: false,
        painted: 0,
    });
    // The engine couldn't read the page.
    let request = ask(&mut state, 3);
    let message = state.receive_opening(request, Err("no page".into()), 1, String::new());
    assert_eq!(message, Some(Notice::BookmarkFailed("no page".into())));
    assert_eq!(state.collection.records.len(), count);
    assert!(!state.pending && state.can_toggle());
    // Not ready: before loading, and while resolving.
    let nr = EditError::NotReady;
    assert_eq!(Annotations::default().toggle_with(1, 3, false, &mut |c| sent.push(c)), Err(nr));
    state.resolving = true;
    assert_eq!(state.toggle_with(1, 3, false, &mut |c| sent.push(c)), Err(nr));
    assert!(sent.is_empty());
}
#[test]
fn imported_bookmarks_take_their_opening_words_and_unresolved_ones_are_left_out() {
    let mut state = ready(&["saved"]);
    let mut sent = vec![];
    state.start_import("/metadata.epub.lua".into());
    let id = state.import_id;
    let mut records = vec![entry("highlight", None), entry("bookmark", None), entry("lost", None)];
    for a in &mut records[1..] {
        a.kind = Kind::Bookmark;
        a.range.end = crate::document::Position(String::new());
        a.quotation.clear();
    }
    let preview = Preview { records, duplicates: 4, unsupported: 1, ..Default::default() };
    state.apply(worker::Reply::Preview(id, Ok(preview)), 1, &mut |c| sent.push(c));
    assert!(matches!(sent.pop(), Some(Command::Resolve { preview: true, .. })));
    let found = [(0, None), (1, Some(7)), (2, None)];
    assert!(
        state.receive(Reply::Resolved {
            generation: 1,
            revision: id,
            entries: found
                .into_iter()
                .map(|(index, page)| Resolved { index, page, last: page.unwrap_or(0), offset: None })
                .collect(),
            openings: vec![(1, opening("/body/p[3]"))],
            preview: true,
            painted: 0,
        })
    );
    let counts = state.preview_counts();
    let expected = ImportCounts {
        highlights: 1,
        unresolved_highlights: 1,
        bookmarks: 1,
        unresolved_bookmarks: 1,
        duplicates: 4,
        unsupported: 1,
    };
    assert_eq!(counts, expected);
    state.confirm_with(1, &mut |c| sent.push(c));
    let ids: Vec<_> = state.collection.records.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["saved", "highlight", "bookmark"], "the unresolved highlight stays; the bookmark doesn't");
    let b = &state.collection.records[2];
    assert_eq!(b.quotation, "It was a bright cold");
    assert_eq!(b.range, opening("/body/p[3]").range);
    assert!(!state.collection.manifest.sources.contains("lost"), "a later import can try it again");
    assert!(state.pending);
    assert!(matches!(sent.pop(), Some(Command::Resolve { preview: false, .. })));
}
#[test]
fn bulk_imported_bookmarks_are_placed_on_open_and_lost_ones_removed() {
    let mut state = ready(&["h", "placed", "lost", "own"]);
    for (i, a) in state.collection.records.iter_mut().enumerate().skip(1) {
        a.kind = Kind::Bookmark;
        a.range.end = crate::document::Position(String::new());
        a.quotation.clear();
        if i < 3 {
            a.fingerprint.clear();
        }
    }
    let mut sent = vec![];
    state.resolve_with(1, &mut |c| sent.push(c));
    let found = [(0, Some(2)), (1, Some(5)), (2, None), (3, None)];
    assert!(
        state.receive(Reply::Resolved {
            generation: 1,
            revision: state.revision,
            entries: found
                .into_iter()
                .map(|(index, page)| Resolved { index, page, last: page.unwrap_or(0), offset: None })
                .collect(),
            openings: vec![(1, opening("/body/p[3]"))],
            preview: false,
            painted: 0,
        })
    );
    let records = &state.collection.records;
    assert_eq!(records.len(), 3, "the lost import is removed; Verso's own unresolved bookmark stays");
    let placed = &records[1];
    assert_ne!(placed.id, "placed", "a new record");
    assert_eq!(
        (placed.range.clone(), placed.quotation.as_str()),
        (opening("/body/p[3]").range, "It was a bright cold")
    );
    assert_eq!(records[2].id, "own");
    assert!(state.collection.manifest.sources.contains("lost"), "not imported again");
    assert_eq!(state.pages(), [Some(2), Some(5), None]);
    assert!(state.pending && state.quiet, "saved without a message");
    assert_eq!(state.removed, [2], "for the open Notes view to remap");
}
#[test]
fn a_new_note_saves_with_its_highlight_and_waits_while_a_save_runs() {
    let mut state = ready(&[]);
    let mut a = entry("new", None);
    a.note = crate::annotations::clean_note("  a thought ");
    assert!(state.add(a.clone()).is_ok());
    assert!(state.pending, "one save carries the highlight and its note");
    assert_eq!(state.collection.records[0].note.as_deref(), Some("a thought"));
    let nr = EditError::NotReady;
    assert_eq!(state.add(entry("other", None)), Err(nr), "nothing is added while saving");
    assert_eq!(state.set_note(0, Some("x".into())), Err(nr));
    assert_eq!(state.collection.records.len(), 1);
    let mut send = |_: Command| {};
    assert_eq!(state.apply(worker::Reply::Saved(Ok(())), 1, &mut send), Some(Notice::Saved));
    let mut loading = Annotations::default();
    assert_eq!(loading.add(entry("early", None)), Err(nr));
    assert!(loading.collection.records.is_empty());
}
#[test]
fn editing_a_note_replaces_the_record_in_place_and_deleting_keeps_the_highlight() {
    let mut state = ready(&["first", "second", "third"]);
    assert_eq!(state.set_note(1, Some("Fresh".into())), Ok(true));
    assert!(state.pending);
    let edited = state.collection.records[1].clone();
    assert_ne!(edited.id, "second", "record files are immutable: an edit is a new record");
    assert_eq!(edited.note.as_deref(), Some("Fresh"));
    assert_eq!((edited.quotation.as_str(), edited.created.as_str()), ("Quote second", "2026-11-15"));
    assert_eq!(state.collection.manifest.records, ["first", edited.id.as_str(), "third"]);
    assert!(state.collection.manifest.sources.contains("second"), "imports stay suppressed");
    state.pending = false;
    assert_eq!(state.set_note(1, Some("Fresh".into())), Ok(false), "unchanged text saves nothing");
    assert!(!state.pending);
    assert_eq!(state.set_note(1, None), Ok(true));
    assert!(state.collection.records[1].note.is_none());
    assert_eq!(state.collection.records.len(), 3, "deleting a note keeps the highlight");
    state.pending = false;
    assert!(state.set_note(9, None).is_err());
}
#[test]
fn a_failed_save_keeps_the_note_in_memory_and_exports_never_touch_save_errors() {
    let mut state = ready(&["first"]);
    let mut send = |_: Command| {};
    state.set_note(0, Some("Kept".into())).unwrap();
    let message = state.apply(worker::Reply::Saved(Err("disk full".into())), 1, &mut send);
    assert_eq!(message, Some(Notice::SaveFailed("disk full".into())));
    assert_eq!(state.collection.records[0].note.as_deref(), Some("Kept"), "visible until a retry");
    assert!(
        state.export("Title".into(), "Author".into(), 412, &PageMap::default()),
        "the in-memory collection exports"
    );
    assert!(state.exporting && !state.can_export());
    assert!(!state.export("Title".into(), "Author".into(), 412, &PageMap::default()), "one export at a time");
    let message = state.apply(worker::Reply::Exported(Err("read-only".into())), 1, &mut send);
    assert!(message.is_none(), "the status line reports exports");
    assert!(matches!(&state.export_result, Some(Err(e)) if e == "read-only"));
    assert!(!state.exporting);
    assert_eq!(state.save_error.as_deref(), Some("disk full"), "an export never clears a save error");
    state.export("Title".into(), "Author".into(), 412, &PageMap::default());
    let path = PathBuf::from("/mnt/us/verso/data/exports/Title (book).md");
    let message = state.apply(worker::Reply::Exported(Ok(path.clone())), 1, &mut send);
    assert!(message.is_none());
    assert!(matches!(&state.export_result, Some(Ok(p)) if *p == path));
    assert_eq!(state.save_error.as_deref(), Some("disk full"));
    assert!(!ready(&[]).can_export(), "nothing to export");
    assert!(!Annotations::default().can_export(), "not loaded yet");
}
#[test]
fn restyling_a_highlight_swaps_its_record_quietly_and_resolves_again() {
    let mut state = ready(&["first", "second"]);
    let mut sent = vec![];
    assert_eq!(state.set_style_with(1, Style::Underline, Color::Blue, 1, &mut |c| sent.push(c)), Ok(true));
    let restyled = state.collection.records[1].clone();
    assert_ne!(restyled.id, "second", "record files are immutable");
    assert_eq!(
        (restyled.style, restyled.color, restyled.quotation.as_str()),
        (Style::Underline, Color::Blue, "Quote second")
    );
    assert_eq!(state.collection.manifest.records, ["first", restyled.id.as_str()]);
    assert!(state.pending && state.quiet, "saved without a message");
    assert!(matches!(sent.pop(), Some(Command::Resolve { preview: false, .. })), "pages paint it again");
    assert_eq!(
        state.set_style_with(0, Style::Strikethrough, Color::Yellow, 1, &mut |c| sent.push(c)),
        Err(EditError::NotReady)
    );
    state.pending = false;
    assert_eq!(state.set_style_with(1, Style::Underline, Color::Blue, 1, &mut |c| sent.push(c)), Ok(false));
    state.collection.records[0].kind = Kind::Bookmark;
    assert!(state.set_style_with(0, Style::Underline, Color::Blue, 1, &mut |c| sent.push(c)).is_err());
    assert!(sent.is_empty() && !state.pending);
}
#[test]
fn editing_a_highlight_range_keeps_metadata_and_skips_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::store::Store::at(dir.path().to_path_buf());
    let mut book = crate::library::selection_tests::book(1);
    book.fingerprint = "book-fp".into();
    let mut state = ready(&["first", "second"]);
    state.service = Some(worker::Worker::new(store.clone(), book, crate::device::Waker::new(|| {}), None));
    let before = Annotation {
        style: Style::Underline,
        color: Color::Blue,
        note: Some("keep me".into()),
        created: "2026-11-15 10:00:00 UTC".into(),
        ..state.collection.records[1].clone()
    };
    state.collection.records[1] = before.clone();

    let mut sent = vec![];
    let unchanged = before.range.clone();
    assert_eq!(
        state.set_range_with(1, unchanged, "ignored".into(), "Ch 2".into(), 1, &mut |c| sent.push(c)),
        Ok(false)
    );
    assert!(sent.is_empty() && !state.pending);
    assert_eq!(state.collection.records[1].id, before.id);

    let grown = crate::document::TextRange {
        start: crate::document::Position("/a".into()),
        end: crate::document::Position("/c".into()),
    };
    assert_eq!(
        state.set_range_with(1, grown.clone(), "Longer quote".into(), "Chapter 2".into(), 1, &mut |c| sent.push(c)),
        Ok(true)
    );
    let edited = &state.collection.records[1];
    assert_ne!(edited.id, before.id, "record files are immutable");
    assert_eq!(edited.range, grown);
    assert_eq!(edited.quotation, "Longer quote");
    assert_eq!(edited.chapter, "Chapter 2");
    assert_eq!(edited.fingerprint, "book-fp");
    assert_eq!(edited.note, before.note);
    assert_eq!((edited.style, edited.color), (before.style, before.color));
    assert_eq!(edited.created, before.created);
    assert_eq!(
        edited.provenance.as_ref().map(|p| (&p.source, &p.entry)),
        before.provenance.as_ref().map(|p| (&p.source, &p.entry))
    );
    assert_eq!(state.collection.manifest.records, ["first", edited.id.as_str()]);
    assert!(state.pending && !state.quiet);
    assert!(matches!(sent.pop(), Some(Command::Resolve { preview: false, .. })));
    assert_eq!(
        state.set_range_with(1, grown.clone(), "q".into(), "c".into(), 1, &mut |c| sent.push(c)),
        Ok(false),
        "an unchanged range ends quietly while a save is in flight"
    );
    assert_eq!(
        state.set_range_with(0, grown.clone(), "q".into(), "c".into(), 1, &mut |c| sent.push(c)),
        Err(EditError::NotReady)
    );
    state.pending = false;
    state.collection.records[0].kind = Kind::Bookmark;
    assert!(state.set_range_with(0, grown, "q".into(), "c".into(), 1, &mut |c| sent.push(c)).is_err());
    assert!(sent.is_empty() && !state.pending);
}
#[test]
fn removing_a_bookmark_from_the_list_keeps_the_resolution_and_a_highlight_starts_one() {
    let mut state = with_bookmarks();
    let mut sent = vec![];
    let revision = state.revision;
    assert!(state.remove_with(1, 1, &mut |c| sent.push(c)));
    assert!(sent.is_empty() && state.pending && state.revision == revision, "no new resolution");
    assert_eq!(state.collection.manifest.records, ["h0", "h1", "b1", "b2"]);
    assert_eq!(state.ordered(), vec![0, 2, 3, 1]);
    assert_eq!(state.pages(), vec![Some(2), Some(6), Some(6), Some(6)]);
    state.pending = false;
    assert!(state.remove_with(0, 1, &mut |c| sent.push(c)));
    assert!(matches!(sent.pop(), Some(Command::Resolve { .. })), "a highlight is painted: resolve again");
    assert!(state.pages().iter().all(Option::is_none), "pages are unknown while locating");
    assert!(!state.can_export(), "an export would lose them");
    // While locating, a bookmark's removal resolves again too: the
    // running batch's indices no longer match.
    state.pending = false;
    assert!(state.remove_with(1, 1, &mut |c| sent.push(c)));
    assert!(matches!(sent.pop(), Some(Command::Resolve { .. })));
    assert!(!state.remove_with(9, 1, &mut |c| sent.push(c)));
}
#[test]
fn undoing_a_plain_removal_puts_the_exact_bookmarks_back_and_keeps_a_newer_one() {
    let mut state = with_bookmarks();
    let mut sent = vec![];
    let page = 6;
    // The ribbon on the page removes b1 and b2 (both plain): one tap, undoable.
    assert_eq!(state.toggle_with(7, page, false, &mut |c| sent.push(c)), Ok(Toggle::Removed));
    assert!(state.pending && sent.is_empty(), "no new resolution for a bookmark");
    assert_eq!(state.collection.manifest.records, ["h0", "b0", "h1"]);
    assert_eq!(state.pages(), vec![Some(2), Some(4), Some(6)]);

    // A newer bookmark joins before Undo is taken: the restore must not touch it.
    let newer = {
        let mut a = testing::entry("newer", None);
        a.kind = Kind::Bookmark;
        a
    };
    state.pending = false;
    state.add(newer.clone()).unwrap();
    // Its opening words arrived, as a ribbon tap's do: the resolution is in step.
    let at = state.collection.records.len() - 1;
    state.resolved.insert(0, Resolved { index: at, page: Some(1), last: 1, offset: None });
    state.pending = false;

    assert!(state.restore_removed_with(7, &mut |c| sent.push(c)));
    assert!(sent.is_empty(), "the layout is unchanged: the stored resolution is spliced back");
    assert_eq!(state.collection.manifest.records, ["h0", "b0", "h1", "b1", "b2", "newer"]);
    assert_eq!(state.ordered(), vec![5, 0, 1, 3, 4, 2], "the restored pair keeps its place in reading order");
    assert_eq!(state.pages(), vec![Some(2), Some(4), Some(6), Some(6), Some(6), Some(1)]);
    assert!(state.bookmarked(6) && state.bookmarks_on(6) == vec![3, 4]);
    assert_eq!(state.collection.records[5].id, newer.id, "the newer bookmark is untouched");
    // Nothing left to restore.
    assert!(!state.restore_removed_with(7, &mut |c| sent.push(c)));

    // A layout change since the removal places them with a fresh resolution.
    state.pending = false;
    assert_eq!(state.toggle_with(8, 4, false, &mut |c| sent.push(c)), Ok(Toggle::Removed));
    state.pending = false;
    assert!(state.restore_removed_with(9, &mut |c| sent.push(c)));
    assert!(matches!(sent.pop(), Some(Command::Resolve { .. })));
    assert_eq!(state.collection.manifest.records, ["h0", "b0", "h1", "b1", "b2", "newer"]);
}
