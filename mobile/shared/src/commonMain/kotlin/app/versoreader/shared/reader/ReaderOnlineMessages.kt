package app.versoreader.shared.reader

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.OnlineError
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.design.FilledTonalButton
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.i18n.tr

/* What the two online tabs share. */

@Composable
internal fun OnlineProgress(text: String) {
    Row(
        Modifier.padding(vertical = 16.dp).semantics { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
        Text(text)
    }
}

@Composable
internal fun OnlineMessage(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodyLarge,
        modifier = Modifier.padding(vertical = 12.dp).semantics { liveRegion = LiveRegionMode.Polite },
    )
}

@Composable
internal fun OnlineProblem(text: String, onRetry: (() -> Unit)?) {
    Column {
        OnlineMessage(text)
        if (onRetry != null) FilledTonalButton(shape = Sizes.controlShape, onClick = onRetry) { Text(tr("online-retry")) }
    }
}

/** Nothing was sent: the reader picks the shortened text or selects less. */
@Composable
internal fun OnlineTooLong(
    message: String,
    shortened: String?,
    useLabel: String,
    onUseShortened: () -> Unit,
    onAdjustSelection: (() -> Unit)?,
) {
    Column {
        OnlineMessage(message)
        if (shortened != null) {
            Text(
                shortened,
                style = MaterialTheme.typography.bodyMedium.copy(textDirection = TextDirection.Content),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                // The whole of a long one would push the button far down.
                maxLines = 6,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
            )
            FilledTonalButton(shape = Sizes.controlShape, onClick = onUseShortened) { Text(useLabel) }
        }
        if (onAdjustSelection != null) {
            TextButton(shape = Sizes.controlShape, onClick = onAdjustSelection) { Text(tr("online-adjust")) }
        }
    }
}

/** The plain words for trouble with the connection; null for the service's own. */
@Composable
internal fun connectionError(error: OnlineError): String? = when (error) {
    OnlineError.Offline -> tr("online-error-offline")
    OnlineError.Connecting -> tr("online-error-connecting")
    OnlineError.Tls -> tr("online-error-secure")
    else -> null
}
