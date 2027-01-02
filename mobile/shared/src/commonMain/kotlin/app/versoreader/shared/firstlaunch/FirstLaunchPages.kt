package app.versoreader.shared.firstlaunch

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.Animations
import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.FirstLaunchStep
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.fontSizeText
import app.versoreader.shared.core.toFontSizeHalfPt
import app.versoreader.shared.core.Theme
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.PaperPreviewChoices
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TapZonePreviewChoices
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.design.VersoControlLabel
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.VersoStepper
import app.versoreader.shared.design.VersoToggle
import app.versoreader.shared.design.accentFill
import app.versoreader.shared.design.sceneColors
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.reader.TypefaceRow
import app.versoreader.shared.settings.TextPreview
import app.versoreader.shared.settings.nameKey
import app.versoreader.shared.settings.readingTheme
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/** Whether the bottom book counter should show during Steps 2–6. */
internal fun shouldShowBooksFound(hasLinkedFolder: Boolean, scanRunning: Boolean, booksCount: Int): Boolean =
    hasLinkedFolder || scanRunning || booksCount > 0

/** What the pages change; each choice is saved at once. */
class FirstLaunchChoices(
    val onMode: (AppearanceMode) -> Unit,
    val onPalette: (AppearancePalette) -> Unit,
    val onTheme: (Theme) -> Unit,
    val onFont: (String) -> Unit,
    val onFontSizeStep: (Int) -> Unit,
    val onVolumeButtons: (Boolean) -> Unit,
    val onAnimations: (Animations) -> Unit,
    val onTapZones: (TapZone) -> Unit,
)

/** Step progress dots shown at the top of every onboarding screen. */
@Composable
internal fun FirstLaunchStepDots(
    step: FirstLaunchStep,
    modifier: Modifier = Modifier,
    activeColor: Color = MaterialTheme.colorScheme.accentFill,
    inactiveColor: Color = MaterialTheme.colorScheme.outlineVariant,
) {
    val label = tr(
        "first-launch-step-progress",
        mapOf("step" to (step.ordinal + 1).toString(), "total" to FirstLaunchStep.entries.size.toString()),
    )
    Row(
        modifier.clearAndSetSemantics { contentDescription = label },
        horizontalArrangement = Arrangement.spacedBy(Space.xs),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        FirstLaunchStep.entries.forEach { entry ->
            val active = entry == step
            Box(
                Modifier
                    .size(width = if (active) 18.dp else 6.dp, height = 6.dp)
                    .clip(CircleShape)
                    .background(if (active) activeColor else inactiveColor),
            )
        }
    }
}

/** A screen after the welcome one: step dots, its choices, the books found and the button that moves on. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun FirstLaunchPage(
    lookup: @Composable () -> Unit,
    readaloud: @Composable () -> Unit,
    step: FirstLaunchStep,
    hasLinkedFolder: Boolean,
    settings: PhoneSettings?,
    appDark: Boolean,
    fonts: List<BookFont>,
    limits: TextSettingsLimits?,
    booksFound: Int?,
    scanning: Boolean,
    choices: FirstLaunchChoices,
    onBack: () -> Unit,
    onNext: () -> Unit,
) {
    // The welcome screen is [FirstLaunchScreen].
    if (step == FirstLaunchStep.Welcome) return
    BackHandler(enabled = step > FirstLaunchStep.Look || !hasLinkedFolder, onBack = onBack)
    val short = LocalWindowInfo.current.containerDpSize.height < 480.dp
    Column(
        Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)
            .safeDrawingPadding(),
    ) {
        Box(
            Modifier.fillMaxWidth().padding(vertical = Space.m),
            contentAlignment = Alignment.Center,
        ) {
            FirstLaunchStepDots(step)
        }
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
                        FirstLaunchStep.Lookup -> {
                            PageTitle("first-launch-lookup-title", "first-launch-lookup-try")
                            lookup()
                        }
                        FirstLaunchStep.Readaloud -> {
                            PageTitle("first-launch-readaloud-title", "first-launch-readaloud-note")
                            readaloud()
                        }
                        else -> Guide(settings, choices)
                    }
                }
            }
        }
        val bottom = Modifier.align(Alignment.CenterHorizontally).widthIn(max = PAGE_WIDTH).fillMaxWidth()
        val next: @Composable () -> Unit = {
            VersoButton(
                label = tr(if (step == FirstLaunchStep.Guide) "first-launch-start-reading" else "first-launch-next"),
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
                if (booksFound != null) Box(Modifier.weight(1f)) { BooksFound(booksFound, scanning) }
                Box(Modifier.weight(1f)) { next() }
            }
        } else {
            Column(
                bottom.padding(horizontal = Space.xl, vertical = Space.m),
                verticalArrangement = Arrangement.spacedBy(Space.xs),
            ) {
                if (booksFound != null) BooksFound(booksFound, scanning)
                next()
            }
        }
    }
}

private val PAGE_WIDTH = 480.dp

/**
 * The count follows the scan; a screen reader hears it once it stops changing.
 * A folder is linked just before its scan starts, and the last books may arrive
 * just after it ends, so the count is final only once the scan has been idle a while.
 */
@Composable
private fun BooksFound(count: Int, scanning: Boolean) {
    var done by remember { mutableStateOf(false) }
    LaunchedEffect(scanning) {
        done = false
        if (!scanning) {
            delay(1_000)
            done = true
        }
    }
    val text = tr(if (done) "first-launch-books-done" else "first-launch-books", count.toLong())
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
    VersoControlLabel(tr("settings-theme"), Modifier.padding(top = Space.s))
    PaletteSwatches(settings.appPalette, choices.onPalette)
    VersoControlLabel(tr("settings-reading-theme"), Modifier.padding(top = Space.s))
    val themes = Theme.entries.associateWith { tr(it.nameKey()) }
    PaperPreviewChoices(settings.readingTheme(appDark), themes::getValue, choices.onTheme)
    VersoToggle(
        title = tr("first-launch-animations-off"),
        checked = settings.animations == Animations.Off,
        hint = tr("first-launch-animations-off-hint"),
        onChange = { off -> choices.onAnimations(if (off) Animations.Off else Animations.FollowPhone) },
    )
}

/** Compact grid of interface palette swatches for onboarding. */
@Composable
private fun PaletteSwatches(
    selected: AppearancePalette,
    onSelect: (AppearancePalette) -> Unit,
) {
    val gap = Space.s
    val columns = 2
    Column(Modifier.fillMaxWidth().selectableGroup(), verticalArrangement = Arrangement.spacedBy(gap)) {
        AppearancePalette.entries.chunked(columns).forEach { rowPalettes ->
            Row(
                Modifier.fillMaxWidth().height(IntrinsicSize.Max),
                horizontalArrangement = Arrangement.spacedBy(gap),
            ) {
                rowPalettes.forEach { palette ->
                    val isSelected = palette == selected
                    val colors = sceneColors(palette)
                    val shape = Layout.itemShape
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .heightIn(min = Layout.touchTarget)
                            .clip(shape)
                            .background(
                                if (isSelected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
                                shape,
                            )
                            .border(
                                width = if (isSelected) 2.dp else 1.dp,
                                color = if (isSelected) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    MaterialTheme.colorScheme.outlineVariant
                                },
                                shape = shape,
                            )
                            .selectable(isSelected, role = Role.RadioButton, onClick = { onSelect(palette) })
                            .padding(horizontal = Space.m, vertical = Space.s),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(Space.s),
                    ) {
                        Row(
                            Modifier.size(width = 18.dp, height = 18.dp).clip(CircleShape),
                        ) {
                            Box(Modifier.width(6.dp).fillMaxHeight().background(colors.sky))
                            Box(Modifier.width(6.dp).fillMaxHeight().background(colors.mid))
                            Box(Modifier.width(6.dp).fillMaxHeight().background(colors.deep))
                        }
                        Text(
                            tr(palette.nameKey()),
                            style = MaterialTheme.typography.labelLarge,
                            color = if (isSelected) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            },
                        )
                    }
                }
                repeat(columns - rowPalettes.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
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
        value = settings.typography.sizePt.toFontSizeHalfPt(),
        range = limits.size.min..limits.size.max,
        valueText = { tr("reader-settings-size-value", mapOf("size" to it.fontSizeText())) },
        shownValue = { it.fontSizeText() },
        decreaseLabel = tr("reader-settings-smaller"),
        increaseLabel = tr("reader-settings-larger"),
        onStep = choices.onFontSizeStep,
    )
    VersoControlLabel(tr("reader-settings-font"))
    TypefaceRow(settings, fonts, publisherFonts = false, limits, choices.onFont)
    VersoToggle(tr("settings-volume-buttons"), settings.volumeButtons, onChange = choices.onVolumeButtons)
}

@Composable
private fun Guide(settings: PhoneSettings?, choices: FirstLaunchChoices) {
    PageTitle("first-launch-guide-title")
    if (settings == null) return
    VersoControlLabel(tr("settings-tap-zones"))
    val labels = TapZone.entries.associateWith { tr(it.nameKey()) }
    TapZonePreviewChoices(settings.tapZones, labels::getValue, choices.onTapZones)
    Spacer(Modifier.height(Space.xs))
    Tip(VersoIcons.List, tr("first-launch-guide-controls"))
    Tip(VersoIcons.Undo, tr("first-launch-guide-return"))
    Tip(VersoIcons.Bookmark, tr("first-launch-guide-bookmark"))
    Text(
        tr("first-launch-guide-sync"),
        Modifier.padding(top = Space.s),
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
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
