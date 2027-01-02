/**
 * The Aa sheet: what a reader changes often, each one tap from the page, in less
 * than half the screen so the page above shows the change. The full pages stay
 * one button away.
 */
package app.versoreader.shared.reader

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.max
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.fontSizeText
import app.versoreader.shared.core.toFontSizeHalfPt
import app.versoreader.shared.core.Theme
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.PressSurface
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.VersoRange
import app.versoreader.shared.design.VersoStepper
import app.versoreader.shared.design.accentFill
import app.versoreader.shared.design.onAccentFill
import app.versoreader.shared.design.paperPreviewColors
import app.versoreader.shared.design.paperRows
import app.versoreader.shared.design.rememberBookFontFamily
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.settings.MARGIN_RANGE_MM
import app.versoreader.shared.settings.PUBLISHER_FONT
import app.versoreader.shared.settings.effectiveTypeface
import app.versoreader.shared.settings.nameKey
import app.versoreader.shared.settings.readingTheme
import app.versoreader.shared.settings.typefaceChoices
import app.versoreader.shared.settings.typefaceName
import kotlin.math.roundToInt

/** What the Aa sheet can change, and the full pages it leads to. */
internal class QuickSheetActions(
    val onThemeChange: (Theme) -> Unit,
    val onFontSizeStep: (Int) -> Unit,
    val onLineSpacingStep: (Int) -> Unit,
    val onSideMarginStep: (Int) -> Unit,
    val onFont: (String) -> Unit,
    val onBrightnessChange: (Int) -> Unit,
    /** A brightness drag step, shown live before the value is saved on release. */
    val onBrightnessPreview: (Int) -> Unit,
    val onAllSettings: () -> Unit,
    val onTypefaces: () -> Unit,
)

/**
 * The tallest a reader's quick sheet grows before it scrolls inside: half the
 * screen, but never so little that a short landscape screen shows one row.
 */
@Composable
internal fun quickSheetMaxHeight() = max(LocalWindowInfo.current.containerDpSize.height / 2 - 44.dp, 232.dp)

/** A short, wide screen puts a quick sheet's halves side by side, so the page stays in view. */
@Composable
internal fun quickSheetColumns(): Boolean =
    LocalWindowInfo.current.containerDpSize.let { it.width > it.height && it.height < 480.dp }

@Composable
internal fun QuickSheet(
    settings: PhoneSettings?,
    appDark: Boolean,
    fixed: Boolean,
    limits: TextSettingsLimits?,
    fonts: List<BookFont>,
    publisherFonts: Boolean,
    actions: QuickSheetActions,
) {
    val title = tr("settings-text")
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(max = quickSheetMaxHeight())
            .verticalScroll(rememberScrollState())
            .padding(horizontal = Space.l)
            .padding(bottom = Space.s)
            .semantics { paneTitle = title },
        verticalArrangement = Arrangement.spacedBy(Space.xs),
    ) {
        when {
            settings == null || limits == null -> {
                Text(
                    text = tr("reader-settings-loading"),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }
            // Fixed pages have their own sheet (View); this shows only before the layout says so.
            fixed -> QuickBrightness(settings, limits, actions.onBrightnessChange, actions.onBrightnessPreview)
            else -> {
                val text: @Composable () -> Unit = { TextRows(settings, limits, actions) }
                val look: @Composable () -> Unit = {
                    TypefaceRow(settings, fonts, publisherFonts, limits, actions.onFont, actions.onTypefaces)
                    ThemeRows(settings.readingTheme(appDark), actions)
                    QuickBrightness(settings, limits, actions.onBrightnessChange, actions.onBrightnessPreview)
                }
                if (quickSheetColumns()) {
                    Row(horizontalArrangement = Arrangement.spacedBy(Space.l)) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Space.xs)) { text() }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Space.xs)) { look() }
                    }
                } else {
                    text()
                    look()
                }
            }
        }
    }
}

@Composable
private fun TextRows(settings: PhoneSettings, limits: TextSettingsLimits, actions: QuickSheetActions) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        VersoStepper(
            label = tr("reader-settings-size"),
            value = settings.typography.sizePt.toFontSizeHalfPt(),
            range = limits.size.min..limits.size.max,
            valueText = { tr("reader-settings-size-value", mapOf("size" to it.fontSizeText())) },
            shownValue = { it.fontSizeText() },
            decreaseLabel = tr("reader-settings-smaller"),
            increaseLabel = tr("reader-settings-larger"),
            onStep = actions.onFontSizeStep,
            modifier = Modifier.weight(1f),
        )
        IconButton(onClick = actions.onAllSettings, modifier = Modifier.size(Layout.touchTarget)) {
            Icon(VersoIcons.Settings, contentDescription = tr("settings-all-reading"))
        }
    }
    val spacing: @Composable (Modifier) -> Unit = { modifier ->
        VersoStepper(
            label = tr("reader-settings-spacing"),
            value = settings.typography.lineSpacing,
            range = limits.lineSpacing.min..limits.lineSpacing.max,
            valueText = { tr("reader-settings-line-spacing-value", mapOf("percent" to it.toString())) },
            decreaseLabel = tr("reader-settings-spacing-less"),
            increaseLabel = tr("reader-settings-spacing-more"),
            onStep = actions.onLineSpacingStep,
            modifier = modifier,
            compact = true,
        )
    }
    val margin: @Composable (Modifier) -> Unit = { modifier ->
        VersoStepper(
            label = tr("reader-settings-margin"),
            value = settings.pageLayout.marginsSides,
            range = MARGIN_RANGE_MM,
            valueText = { tr("settings-layout-margin-value", mapOf("mm" to it.toString())) },
            decreaseLabel = tr("reader-settings-margin-less"),
            increaseLabel = tr("reader-settings-margin-more"),
            onStep = actions.onSideMarginStep,
            modifier = modifier,
            compact = true,
        )
    }
    // Large text doesn't fit two to a row.
    if (LocalDensity.current.fontScale >= 1.3f) {
        spacing(Modifier)
        margin(Modifier)
    } else {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.xs)) {
            spacing(Modifier.weight(1f))
            margin(Modifier.weight(1f))
        }
    }
}

/** The typefaces side by side, each in its own face, with the full page at the end. */
@Composable
internal fun TypefaceRow(
    settings: PhoneSettings,
    fonts: List<BookFont>,
    publisherFonts: Boolean,
    limits: TextSettingsLimits,
    onFont: (String) -> Unit,
    onTypefaces: (() -> Unit)? = null,
) {
    val saved = typefaceName(settings.typography.font)
    val active = effectiveTypeface(settings.typography.font, publisherFonts, limits.defaultFont)
    val choices = remember(fonts, saved, active, publisherFonts) {
        val listed = typefaceChoices(fonts.filter { it.name != PUBLISHER_FONT }, active)
        if (publisherFonts) listOf(BookFont(PUBLISHER_FONT)) + listed.filter { it.name != PUBLISHER_FONT } else listed
    }
    val state = rememberLazyListState()
    // Brings the face in use into view when the list arrives; a tap on another leaves the row still.
    LaunchedEffect(choices.size) {
        state.scrollToItem(choices.indexOfFirst { it.name == active }.coerceAtLeast(0))
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        LazyRow(
            state = state,
            modifier = Modifier.weight(1f).selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            items(choices, key = { it.name }) { font -> TypefaceChoice(font, font.name == active, onFont) }
        }
        if (onTypefaces != null) {
            IconButton(onClick = onTypefaces, modifier = Modifier.size(Layout.touchTarget)) {
                Icon(VersoIcons.Typeface, contentDescription = tr("reader-settings-typefaces"))
            }
        }
    }
}

@Composable
private fun TypefaceChoice(font: BookFont, selected: Boolean, onFont: (String) -> Unit) {
    val colors = MaterialTheme.colorScheme
    val publisher = font.name == PUBLISHER_FONT
    PressSurface(
        selected = selected,
        onClick = { onFont(font.name) },
        modifier = Modifier.heightIn(min = Layout.controlHeight).semantics { role = Role.RadioButton },
        shape = Layout.controlShape,
        color = if (selected) colors.accentFill else colors.primaryContainer,
        contentColor = if (selected) colors.onAccentFill else colors.onPrimaryContainer,
    ) {
        Box(Modifier.padding(horizontal = Space.l), contentAlignment = Alignment.Center) {
            Text(
                text = if (publisher) tr("reader-settings-publisher-font") else font.name,
                fontFamily = if (publisher) null else rememberBookFontFamily(font),
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 1,
            )
        }
    }
}

/** The papers as dots in their own colours: a row of light ones over a row of dark ones. */
@Composable
private fun ThemeRows(selected: Theme, actions: QuickSheetActions) {
    Column(Modifier.fillMaxWidth().selectableGroup()) {
        paperRows.forEach { themes ->
            Row(Modifier.fillMaxWidth()) {
                themes.forEach { theme -> ThemeDot(theme, theme == selected, actions, Modifier.weight(1f)) }
            }
        }
    }
}

@Composable
private fun ThemeDot(theme: Theme, chosen: Boolean, actions: QuickSheetActions, modifier: Modifier) {
    val paper = paperPreviewColors(theme)
    val name = tr(theme.nameKey())
    Box(
        modifier.height(Layout.touchTarget)
            .selectable(chosen, role = Role.RadioButton, onClick = { if (!chosen) actions.onThemeChange(theme) })
            .semantics { contentDescription = name },
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            modifier = Modifier.size(40.dp),
            shape = CircleShape,
            color = paper.background,
            contentColor = paper.text,
            border = BorderStroke(
                if (chosen) 3.dp else 1.dp,
                if (chosen) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant,
            ),
        ) {
            Box(contentAlignment = Alignment.Center) {
                // Sized in dp: the dot doesn't grow with the text, and large letters would be cut.
                Text(
                    "Aa",
                    Modifier.clearAndSetSemantics {},
                    style = MaterialTheme.typography.labelMedium,
                    fontSize = with(LocalDensity.current) { 14.dp.toSp() },
                )
            }
        }
    }
}

@Composable
internal fun QuickBrightness(
    settings: PhoneSettings,
    limits: TextSettingsLimits,
    onBrightnessChange: (Int) -> Unit,
    onBrightnessPreview: (Int) -> Unit,
) {
    VersoRange(
        label = tr("settings-brightness"),
        value = settings.brightness.toFloat(),
        valueRange = limits.brightness.min.toFloat()..limits.brightness.max.toFloat(),
        step = limits.brightness.step,
        valueText = { tr("settings-brightness-value", mapOf("percent" to it.roundToInt().toString())) },
        onChange = { onBrightnessChange(it.roundToInt()) },
        onDragging = { onBrightnessPreview(it.roundToInt()) },
        compact = true,
    )
}
