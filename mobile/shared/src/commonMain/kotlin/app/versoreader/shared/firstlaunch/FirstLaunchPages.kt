package app.versoreader.shared.firstlaunch

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.FirstLaunchStep
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.i18n.tr

/** A screen after the welcome one: Skip, its text, and the button that moves on. */
@Composable
fun FirstLaunchPage(step: FirstLaunchStep, onNext: () -> Unit, onSkip: () -> Unit) {
    val (title, body) = when (step) {
        // The welcome screen is [FirstLaunchScreen].
        FirstLaunchStep.Welcome -> return
        FirstLaunchStep.Look -> "first-launch-look-title" to "first-launch-look-body"
        FirstLaunchStep.Reading -> "first-launch-reading-title" to "first-launch-reading-body"
        FirstLaunchStep.Guide -> "first-launch-guide-title" to "first-launch-guide-body"
    }
    Column(
        Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)
            .statusBarsPadding().navigationBarsPadding(),
    ) {
        TextButton(
            onClick = onSkip,
            shape = Layout.controlShape,
            modifier = Modifier.align(Alignment.End).padding(horizontal = Space.m, vertical = Space.s),
        ) { Text(tr("first-launch-skip")) }
        // Each page scrolls from its own top.
        key(step) {
            Box(
                Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()),
                contentAlignment = Alignment.TopCenter,
            ) {
                Column(Modifier.widthIn(max = 480.dp).fillMaxWidth().padding(horizontal = Space.xl)) {
                    Text(
                        tr(title),
                        Modifier.semantics { heading() },
                        style = MaterialTheme.typography.headlineLarge,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                    Text(
                        tr(body),
                        Modifier.padding(top = Space.m, bottom = Space.xl),
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        Box(Modifier.fillMaxWidth().padding(Space.xl), contentAlignment = Alignment.Center) {
            Box(Modifier.widthIn(max = 480.dp)) {
                VersoButton(
                    label = tr(if (step == FirstLaunchStep.entries.last()) "common-done" else "first-launch-next"),
                    onClick = onNext,
                )
            }
        }
    }
}
