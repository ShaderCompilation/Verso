package app.versoreader.shared.firstlaunch

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.BackHandler
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.Animations
import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.FirstLaunchStep
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.Theme
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.PaperPreviewChoices
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.design.VersoControlLabel
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.VersoStepper
import app.versoreader.shared.design.VersoToggle
import app.versoreader.shared.design.drawTapZone
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.reader.TypefaceRow
import app.versoreader.shared.settings.TextPreview
import app.versoreader.shared.settings.nameKey
import app.versoreader.shared.settings.noteKey
import app.versoreader.shared.settings.readingTheme
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/** What the pages change; each choice is saved at once. */
class FirstLaunchChoices(
    val onMode: (AppearanceMode) -> Unit,
    val onTheme: (Theme) -> Unit,
    val onFont: (String) -> Unit,
    val onFontSizeStep: (Int) -> Unit,
    val onVolumeButtons: (Boolean) -> Unit,
    val onAnimations: (Animations) -> Unit,
)

/** A screen after the welcome one: Skip, its choices, the books found and the button that moves on. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun FirstLaunchPage(
    step: FirstLaunchStep,
    settings: PhoneSettings?,
    appDark: Boolean,
    fonts: List<BookFont>,
    limits: TextSettingsLimits?,
    booksFound: Int?,
    choices: FirstLaunchChoices,
    onBack: () -> Unit,
    onNext: () -> Unit,
    onSkip: () -> Unit,
) {
    // The welcome screen is [FirstLaunchScreen].
    if (step == FirstLaunchStep.Welcome) return
    BackHandler(enabled = step != FirstLaunchStep.Look, onBack = onBack)
    val short = LocalWindowInfo.current.containerDpSize.height < 480.dp
    Column(
        Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)
            .safeDrawingPadding(),
    ) {
        TextButton(
            onClick = onSkip,
            shape = Layout.controlShape,
            modifier = Modifier.align(Alignment.End).padding(horizontal = Space.m),
        ) { Text(tr("first-launch-skip")) }
        // Each page scrolls from its own top.
        key(step) {
            Box(
                Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()),
                contentAlignment = Alignment.TopCenter,
            ) {
                Column(
                    Modifier.widthIn(max = PAGE_WIDTH).fillMaxWidth().padding(horizontal = Space.xl)
                        .padding(bottom = Space.s),
                    verticalArrangement = Arrangement.spacedBy(Space.s),
                ) {
                    when (step) {
                        FirstLaunchStep.Look -> Look(settings, appDark, choices)
                        FirstLaunchStep.Reading -> Reading(settings, appDark, fonts, limits, choices)
                        else -> Guide(settings)
                    }
                }
            }
        }
        val bottom = Modifier.align(Alignment.CenterHorizontally).widthIn(max = PAGE_WIDTH).fillMaxWidth()
        val next: @Composable () -> Unit = {
            VersoButton(
                label = tr(if (step == FirstLaunchStep.entries.last()) "common-done" else "first-launch-next"),
                onClick = onNext,
            )
        }
        // A short screen puts the count beside the button, to leave the page more height.
        if (short) {
            Row(
                bottom.padding(horizontal = Space.xl, vertical = Space.xs),
                horizontalArrangement = Arrangement.spacedBy(Space.m),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (booksFound != null) Box(Modifier.weight(1f)) { BooksFound(booksFound) }
                Box(Modifier.weight(1f)) { next() }
            }
        } else {
            Column(
                bottom.padding(horizontal = Space.xl, vertical = Space.m),
                verticalArrangement = Arrangement.spacedBy(Space.xs),
            ) {
                if (booksFound != null) BooksFound(booksFound)
                next()
            }
        }
    }
}

private val PAGE_WIDTH = 480.dp

/** The count follows the scan; a screen reader hears it once it stops changing. */
@Composable
private fun BooksFound(count: Int) {
    val text = tr("first-launch-books", count.toLong())
    var announced by remember { mutableStateOf(text) }
    LaunchedEffect(text) {
        delay(2_000)
        announced = text
    }
    Text(
        text,
        Modifier.fillMaxWidth().clearAndSetSemantics {
            contentDescription = announced
            liveRegion = LiveRegionMode.Polite
        },
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
    )
}

@Composable
private fun PageTitle(title: String, note: String? = null) {
    Text(
        tr(title),
        Modifier.semantics { heading() },
        style = MaterialTheme.typography.headlineLarge,
        color = MaterialTheme.colorScheme.onSurface,
    )
    if (note != null) {
        Text(
            tr(note),
            Modifier.padding(bottom = Space.s),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun ColumnScope.Look(settings: PhoneSettings?, appDark: Boolean, choices: FirstLaunchChoices) {
    PageTitle("first-launch-look-title", "first-launch-look-note")
    if (settings == null) return
    VersoControlLabel(tr("settings-mode"))
    val modes = AppearanceMode.entries.associateWith { tr(it.nameKey()) }
    VersoChoices(AppearanceMode.entries, settings.appMode, modes::getValue, choices.onMode)
    VersoControlLabel(tr("settings-reading-theme"), Modifier.padding(top = Space.s))
    val themes = Theme.entries.associateWith { tr(it.nameKey()) }
    PaperPreviewChoices(settings.readingTheme(appDark), themes::getValue, choices.onTheme)
    VersoControlLabel(tr("settings-animations"), Modifier.padding(top = Space.s))
    val animations = Animations.entries.associateWith { tr(it.nameKey()) }
    VersoChoices(Animations.entries, settings.animations, animations::getValue, choices.onAnimations)
}

@Composable
private fun ColumnScope.Reading(
    settings: PhoneSettings?,
    appDark: Boolean,
    fonts: List<BookFont>,
    limits: TextSettingsLimits?,
    choices: FirstLaunchChoices,
) {
    PageTitle("first-launch-reading-title", "first-launch-reading-note")
    if (settings == null || limits == null) return
    TextPreview(settings, draft = null, preview = null, fonts = fonts, appDark = appDark)
    VersoStepper(
        label = tr("reader-settings-size"),
        value = settings.typography.sizePt.roundToInt(),
        range = limits.size.min..limits.size.max,
        valueText = { tr("reader-settings-size-value", mapOf("size" to it.toString())) },
        decreaseLabel = tr("reader-settings-smaller"),
        increaseLabel = tr("reader-settings-larger"),
        onStep = choices.onFontSizeStep,
    )
    VersoControlLabel(tr("reader-settings-font"))
    TypefaceRow(settings, fonts, publisherFonts = false, limits, choices.onFont)
    VersoToggle(tr("settings-volume-buttons"), settings.volumeButtons, onChange = choices.onVolumeButtons)
}

/** Taps as the saved zones have them, the controls and holding a word. */
@Composable
private fun ColumnScope.Guide(settings: PhoneSettings?) {
    PageTitle("first-launch-guide-title")
    if (settings == null) return
    val zone = settings.tapZones
    val base = MaterialTheme.colorScheme.surface
    val ink = MaterialTheme.colorScheme.onSurface
    val accent = MaterialTheme.colorScheme.primary
    Canvas(Modifier.align(Alignment.CenterHorizontally).padding(vertical = Space.s).size(120.dp, 152.dp)) {
        drawTapZone(zone, base, ink, accent)
    }
    Tip(VersoIcons.BookOpen, tr(zone.noteKey()))
    Tip(VersoIcons.List, tr("first-launch-guide-menu"))
    Tip(VersoIcons.BookA, tr("first-launch-guide-hold"))
}

@Composable
private fun Tip(icon: ImageVector, text: String) {
    Row(
        Modifier.fillMaxWidth().padding(vertical = Space.xs).semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.spacedBy(Layout.gap),
    ) {
        Icon(icon, null, tint = MaterialTheme.colorScheme.primary)
        Text(text, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurface)
    }
}
