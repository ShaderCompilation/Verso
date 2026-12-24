package app.versoreader.shared.reader

import app.versoreader.shared.core.ReaderFailure
import app.versoreader.shared.imports.MessageSpec

/** The message for a book that didn't open; the wording lives in en.ftl. */
internal fun readerFailureSpec(reason: ReaderFailure): MessageSpec = when (reason) {
    ReaderFailure.Drm -> MessageSpec("reader-error-drm")
    ReaderFailure.Password -> MessageSpec("reader-error-password")
    ReaderFailure.Missing -> MessageSpec("reader-error-missing")
    ReaderFailure.Damaged -> MessageSpec("reader-error-damaged")
    ReaderFailure.StateUnreadable -> MessageSpec("reader-error-state-unreadable")
    ReaderFailure.Engine -> MessageSpec("reader-error-engine")
    ReaderFailure.LinkedMissing -> MessageSpec("reader-error-linked-missing")
    ReaderFailure.LinkedAccess -> MessageSpec("reader-error-linked-access")
    ReaderFailure.LinkedChanged -> MessageSpec("reader-error-linked-changed")
    ReaderFailure.LinkedUnavailable -> MessageSpec("reader-error-linked-unavailable")
    ReaderFailure.LinkedNoSpace -> MessageSpec("reader-error-linked-no-space")
}

/** The message for a change to what counts toward progress that didn't take. */
internal fun readerExclusionSpec(error: ReaderExclusionError): MessageSpec = when (error) {
    ReaderExclusionError.RefusedLast -> MessageSpec("reader-contents-refused-last")
    ReaderExclusionError.Unavailable -> MessageSpec("reader-contents-unavailable")
}

/** A short reader notice for a failed page or layout, or a failed save. */
internal fun readerMessageSpec(message: ReaderMessage): MessageSpec = when (message) {
    ReaderMessage.PageFailed -> MessageSpec("reader-error-page-failed")
    ReaderMessage.Failed -> MessageSpec("reader-error-failed")
    ReaderMessage.SaveFailed -> MessageSpec("reader-error-save-failed")
    ReaderMessage.AnnotationsLoadFailed -> MessageSpec("reader-error-annotations-load-failed")
    ReaderMessage.AnnotationsSaveFailed -> MessageSpec("reader-error-annotations-save-failed")
    ReaderMessage.BookmarkFailed -> MessageSpec("reader-error-bookmark-failed")
    ReaderMessage.BookmarkAdded -> MessageSpec("reader-bookmark-added")
    ReaderMessage.BookmarkRemoved -> MessageSpec("reader-bookmark-removed")
    ReaderMessage.HighlightNotSaved -> MessageSpec("reader-error-highlight-not-saved")
    ReaderMessage.HighlightUpdated -> MessageSpec("reader-highlight-updated")
    ReaderMessage.HighlightNotAdjusted -> MessageSpec("reader-error-highlight-not-adjusted")
    ReaderMessage.NoteNotSaved -> MessageSpec("reader-error-note-not-saved")
    ReaderMessage.StyleNotSaved -> MessageSpec("reader-error-style-not-saved")
    ReaderMessage.ExportFailed -> MessageSpec("reader-error-export-failed")
    ReaderMessage.ImageFailed -> MessageSpec("reader-error-image-failed")
    ReaderMessage.ExternalLinkFailed -> MessageSpec("reader-error-external-link-failed")
    ReaderMessage.FixedViewStep -> MessageSpec("reader-fixed-view-step")
    ReaderMessage.Copied -> MessageSpec("reader-selection-copied")
    ReaderMessage.FinishUndone -> MessageSpec("reader-finish-undone")
}
