package app.versoreader.shared.imports

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.i18n.tr
sealed interface ImportStatus {
    /** Folders are being listed: the line shows a moving bar. */
    data object Listing : ImportStatus

    /** Contents of found books are being read. */
    data class Reading(val read: Int, val total: Int) : ImportStatus

    /** The scan is over: books are ready, or some couldn't be read yet. */
    data class Done(val ready: Int, val failed: Int) : ImportStatus
}

/** The status line's state for [scan], or null when it has nothing to show. */
fun LinkedScan.importStatus(): ImportStatus? {
    if (stopped) return null
    if (running) return ImportStatus.Listing
    if (unread > 0) {
        val total = maxOf(this.total, (read.toLong() + unread).coerceAtMost(Int.MAX_VALUE.toLong()).toInt())
        return ImportStatus.Reading(read = read.coerceIn(0, total), total = total)
    }
    if (error != null) return null
    if (folders.isEmpty() && total == 0 && failed == 0) return null
    return ImportStatus.Done(ready = total, failed = failed)
}

/** The last status drawn, so the line keeps its text while it slides away. */
private class LastStatus(var value: ImportStatus?)

/**
 * One status line for Home and Library. It takes no room without a [status], and slides in and out;
 * [modifier]'s padding comes and goes with it. Unreadable books can be opened or dismissed.
 */
@Composable
fun ImportStatusLine(
    status: ImportStatus?,
    onOpenUnreadable: () -> Unit,
    onDismissUnreadable: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val last = remember { LastStatus(status) }
    if (status != null) last.value = status
    val line = status ?: last.value
    val reduced = LocalReducedMotion.current
    AnimatedVisibility(
        visible = status != null,
        enter = if (reduced) EnterTransition.None else expandVertically(tween(STANDARD_MS)) + fadeIn(tween(STANDARD_MS)),
        exit = if (reduced) ExitTransition.None else shrinkVertically(tween(STANDARD_MS)) + fadeOut(tween(STANDARD_MS)),
    ) {
        Box(
            modifier = modifier.fillMaxWidth().heightIn(min = 32.dp),
            contentAlignment = Alignment.CenterStart,
        ) {
            when (line) {
                null -> Unit
                ImportStatus.Listing -> LinearProgressIndicator(
                    modifier = Modifier.fillMaxWidth().height(4.dp),
                )
                is ImportStatus.Reading -> StatusText(
                    tr(
                        "import-status-reading",
                        mapOf("read" to line.read.toString(), "total" to line.total.toString()),
                    ),
                )
                is ImportStatus.Done -> if (line.failed > 0) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(
                            modifier = Modifier.weight(1f).heightIn(min = Layout.touchTarget)
                                .clickable(role = Role.Button, onClick = onOpenUnreadable),
                            contentAlignment = Alignment.CenterStart,
                        ) {
                            StatusText(
                                tr("import-status-unreadable", line.failed.toLong()),
                                MaterialTheme.colorScheme.error,
                                maxLines = 2,
                            )
                        }
                        IconButton(onClick = onDismissUnreadable) {
                            Icon(VersoIcons.Close, contentDescription = tr("common-close"))
                        }
                    }
                } else {
                    StatusText(tr("import-status-ready", line.ready.toLong()))
                }
            }
        }
    }
}

@Composable
private fun StatusText(
    text: String,
    color: Color = MaterialTheme.colorScheme.onSurfaceVariant,
    maxLines: Int = 1,
) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = color,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )
}
