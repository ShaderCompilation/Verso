package app.versoreader.shared.imports

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import app.versoreader.shared.core.AudioLimit
import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.SizeLimit
import app.versoreader.shared.design.AlertDialog
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.safeDisplayName
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.design.Space

/** A Fluent message id and its arguments. */
internal data class MessageSpec(
    val id: String,
    val args: Map<String, String> = emptyMap(),
)

/** The English message wording lives in en.ftl; one message per import reason. */
internal fun importFailureSpec(failure: ImportFailure): MessageSpec = when (failure) {
    ImportFailure.Unreadable -> MessageSpec("import-error-unreadable")
    is ImportFailure.Refused -> importErrorSpec(failure.error)
}

internal fun importErrorSpec(error: ImportError): MessageSpec = when (error) {
    ImportError.InvalidName -> MessageSpec("import-error-invalid-name")
    ImportError.UnsupportedFormat -> MessageSpec("import-error-unsupported-format")
    ImportError.NameTooLong -> MessageSpec("import-error-name-too-long")
    is ImportError.InvalidBook -> MessageSpec("import-error-invalid-book")
    is ImportError.TooLarge -> MessageSpec(
        "import-error-too-large",
        mapOf(
            "limit" to when (error.limit) {
                SizeLimit.Markdown -> "markdown"
                SizeLimit.Fb2OrText -> "fb2-or-text"
                SizeLimit.EpubOrAudio -> "epub-or-audio"
                SizeLimit.Comic -> "comic"
                SizeLimit.Book -> "book"
            },
        ),
    )
    ImportError.HiddenText -> MessageSpec("import-error-hidden-text")
    ImportError.Drm -> MessageSpec("import-error-drm")
    ImportError.Video -> MessageSpec("import-error-video")
    is ImportError.AudioLeftOut -> MessageSpec(
        "import-error-audio-left-out",
        mapOf(
            "limit" to when (error.limit) {
                AudioLimit.Files -> "files"
                AudioLimit.Names -> "names"
            },
        ),
    )
    is ImportError.Duplicate -> MessageSpec("import-error-duplicate")
    ImportError.NoSpace -> MessageSpec("import-error-no-space")
    is ImportError.Io -> MessageSpec("import-error-io")
    ImportError.WorkerGone -> MessageSpec("import-error-worker-gone")
}

@Composable
fun ImportDialogs(
    state: ImportUiState,
    onDismissSummary: () -> Unit,
    onCancelProgress: () -> Unit,
    onNoticeShown: () -> Unit,
    onReconnect: () -> Unit,
    onCancelReconnect: () -> Unit,
) {
    val progress = state.progress
    val summary = state.summary
    val notice = state.notice
    val reconnect = state.reconnect
    if (reconnect != null) {
        val label = reconnect.folder?.let { safeDisplayName(it.label) }.orEmpty()
        val name = label.ifBlank { tr("discovery-folder-unnamed") }
        AlertDialog(
            onDismissRequest = onCancelReconnect,
            title = { Text(tr("import-reconnect-title")) },
            text = { Text(tr("import-reconnect-body", mapOf("name" to isolateBidi(name)))) },
            confirmButton = {
                TextButton(shape = Layout.controlShape, onClick = onReconnect, enabled = !state.reconnecting) {
                    Text(tr("discovery-folder-reconnect"))
                }
            },
            dismissButton = {
                TextButton(shape = Layout.controlShape, onClick = onCancelReconnect) {
                    Text(tr("common-cancel"))
                }
            },
        )
    } else if (progress != null) {
        AlertDialog(
            onDismissRequest = onCancelProgress,
            properties = DialogProperties(dismissOnClickOutside = false),
            title = { Text(tr("import-progress-title")) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(Space.s)) {
                    Text(
                        tr(
                            "import-progress-count",
                            mapOf(
                                "done" to progress.done.toString(),
                                "total" to progress.total.toString(),
                            ),
                        ),
                    )
                    LinearProgressIndicator(
                        progress = {
                            if (progress.total > 0) progress.done.toFloat() / progress.total else 0f
                        },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Text(
                        text = tr("import-progress-current", mapOf("name" to isolateBidi(progress.currentFile))),
                        style = MaterialTheme.typography.bodyMedium,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            },
            confirmButton = {
                TextButton(
                    shape = Layout.controlShape,
                    onClick = onCancelProgress,
                    enabled = !progress.cancelling,
                ) {
                    Text(tr("common-cancel"))
                }
            },
        )
    } else if (summary != null) {
        AlertDialog(
            onDismissRequest = onDismissSummary,
            title = { Text(tr("import-summary-title")) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(Space.s)) {
                    if (summary.imported > 0) {
                        Text(tr("import-summary-imported", summary.imported.toLong()))
                    }
                    if (summary.copiedFromTemporary) {
                        Text(tr("import-summary-copy"))
                    }
                    if (summary.skipped > 0) {
                        Text(tr("import-summary-skipped", summary.skipped.toLong()))
                    }
                    if (summary.failures.isNotEmpty()) {
                        Text(tr("import-summary-failed", summary.failures.size.toLong()))
                        Column(
                            modifier = Modifier
                                .heightIn(max = 240.dp)
                                .verticalScroll(rememberScrollState()),
                            verticalArrangement = Arrangement.spacedBy(Space.xs),
                        ) {
                            summary.failures.forEach { failure ->
                                val reason = importFailureText(failure.reason)
                                Text(
                                    text = tr(
                                        "import-failure-line",
                                        mapOf("name" to isolateBidi(failure.fileName), "reason" to reason),
                                    ),
                                    style = MaterialTheme.typography.bodyMedium,
                                )
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(shape = Layout.controlShape, onClick = onDismissSummary) { Text(tr("common-done")) }
            },
        )
    } else if (notice != null) {
        val message = when (notice) {
            ImportNotice.NothingShared -> tr("import-nothing-shared")
        }
        AlertDialog(
            onDismissRequest = onNoticeShown,
            text = { Text(message) },
            confirmButton = {
                TextButton(shape = Layout.controlShape, onClick = onNoticeShown) { Text(tr("common-done")) }
            },
        )
    }
}

@Composable
private fun importFailureText(failure: ImportFailure): String {
    val spec = importFailureSpec(failure)
    return if (spec.args.isEmpty()) tr(spec.id) else tr(spec.id, spec.args)
}
