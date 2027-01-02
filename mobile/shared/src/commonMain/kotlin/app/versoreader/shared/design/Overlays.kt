package app.versoreader.shared.design

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.compose.material3.AlertDialog as MaterialAlertDialog

/**
 * Leave the close button reachable while the body scrolls above the keyboard. A [footer] stays in
 * view below the body. Pass [scrolls] false when [content] holds its own lazy list.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VersoSheet(
    title: String, closeLabel: String, onDismiss: () -> Unit,
    scrolls: Boolean = true, footer: (@Composable ColumnScope.() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        sheetMaxWidth = 540.dp, containerColor = MaterialTheme.colorScheme.surface,
        scrimColor = MaterialTheme.colorScheme.scrim.copy(alpha = .3f),
        dragHandle = {
            Surface(
                Modifier.padding(top = 8.dp).size(36.dp, 4.dp), shape = Layout.itemShape,
                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = .45f),
            ) {}
        },
    ) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(horizontal = Layout.sheetGutter(maxWidth))) {
                Row(
                    Modifier.heightIn(min = 54.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    // A long book or folder name must leave room for the body. Screen readers get all of it.
                    Text(
                        title, Modifier.weight(1f).semantics { heading() },
                        style = MaterialTheme.typography.titleLarge, maxLines = 2, overflow = TextOverflow.Ellipsis,
                    )
                    IconButton(onClick = onDismiss) { Icon(VersoIcons.Close, closeLabel) }
                }
                Column(
                    Modifier.weight(1f, fill = false)
                        .then(if (scrolls) Modifier.verticalScroll(rememberScrollState()) else Modifier)
                        .padding(bottom = if (footer == null) 22.dp else Layout.gap),
                    verticalArrangement = Arrangement.spacedBy(Layout.gap), content = content,
                )
                if (footer != null) {
                    Column(
                        Modifier.padding(bottom = 22.dp),
                        verticalArrangement = Arrangement.spacedBy(Layout.gap), content = footer,
                    )
                }
            }
        }
    }
}

/**
 * Takes away the entry and exit that Android itself gives the dialog window around it when motion is
 * reduced. Call it inside the dialog; Material's sheets and menus have none.
 */
@Composable
internal expect fun DialogMotion()

/** Material's alert dialog with [DialogMotion]. */
@Composable
internal fun AlertDialog(
    onDismissRequest: () -> Unit,
    confirmButton: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    dismissButton: @Composable (() -> Unit)? = null,
    title: @Composable (() -> Unit)? = null,
    text: @Composable (() -> Unit)? = null,
    containerColor: Color = AlertDialogDefaults.containerColor,
    properties: DialogProperties = DialogProperties(),
) {
    MaterialAlertDialog(
        onDismissRequest = onDismissRequest,
        confirmButton = {
            DialogMotion()
            confirmButton()
        },
        modifier = modifier, dismissButton = dismissButton, title = title, text = text,
        containerColor = containerColor, properties = properties,
    )
}

@Composable
fun VersoConfirmation(
    title: String, message: String, confirmLabel: String, cancelLabel: String,
    onDismiss: () -> Unit, onConfirm: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss, containerColor = MaterialTheme.colorScheme.surface,
        title = { Text(title, style = MaterialTheme.typography.titleLarge) },
        text = { Text(message, Modifier.verticalScroll(rememberScrollState())) },
        confirmButton = { TextButton(onClick = onConfirm, shape = Layout.controlShape) { Text(confirmLabel) } },
        dismissButton = { TextButton(onClick = onDismiss, shape = Layout.controlShape) { Text(cancelLabel) } },
    )
}

/** Overlay the viewport. Let SnackbarHost handle announcements and accessibility timeouts. */
@Composable
fun VersoNoticeHost(state: SnackbarHostState, modifier: Modifier = Modifier) {
    SnackbarHost(state, modifier.widthIn(max = 540.dp)) { data ->
        Snackbar(
            data, shape = Layout.cardShape,
            actionColor = MaterialTheme.colorScheme.surface,
            actionOnNewLine = LocalDensity.current.fontScale > 1.3f,
        )
    }
}

suspend fun SnackbarHostState.showUndo(message: String, undoLabel: String): Boolean =
    showAction(message, undoLabel, SnackbarDuration.Short)

/** Shows [message] with one action button; true when it was tapped. */
suspend fun SnackbarHostState.showAction(
    message: String,
    actionLabel: String,
    duration: SnackbarDuration = SnackbarDuration.Long,
): Boolean {
    currentSnackbarData?.dismiss()
    return showSnackbar(message, actionLabel, duration = duration) == SnackbarResult.ActionPerformed
}
