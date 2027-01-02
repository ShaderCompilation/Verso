package app.versoreader.shared.design

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.Layout as ComposeLayout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.constrainHeight
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.Theme
import kotlin.math.roundToInt

internal val controlTarget = Modifier.sizeIn(minWidth = Layout.touchTarget, minHeight = Layout.touchTarget)

@Composable
internal fun DirectionIcon(icon: ImageVector, label: String?, tint: Color = LocalContentColor.current) {
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    Icon(icon, label, Modifier.graphicsLayer { scaleX = if (rtl) -1f else 1f }, tint)
}

@Composable
fun VersoHeader(
    title: String, backLabel: String, onBack: () -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(horizontal = (Layout.gutter(maxWidth) - 10.dp).coerceAtLeast(0.dp)),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Layout.unit),
        ) {
            IconButton(onClick = onBack, modifier = controlTarget) { Icon(VersoIcons.Back, backLabel) }
            Text(title, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleLarge)
            actions()
        }
    }
}

@Composable
fun VersoSection(title: String) {
    Text(
        title, Modifier.padding(top = Layout.sectionSpace, bottom = 8.dp).semantics { heading() },
        color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleSmall,
    )
}

/** Both the visible action and a long press invoke the same callback. */
class RowAction(val label: String, val invoke: () -> Unit)

@Composable
fun VersoRow(
    title: String, hint: String? = null, icon: ImageVector? = null, enabled: Boolean = true,
    action: RowAction? = null, showArrow: Boolean = true, alert: Boolean = false, onClick: () -> Unit,
) = VersoRow(
    title = AnnotatedString(title), hint = hint, icon = icon, enabled = enabled,
    action = action, showArrow = showArrow, alert = alert, onClick = onClick,
)

@Composable
fun VersoRow(
    title: AnnotatedString, hint: String? = null, icon: ImageVector? = null, enabled: Boolean = true,
    action: RowAction? = null, modifier: Modifier = Modifier, minHeight: Dp = Layout.rowHeight(hint != null),
    showArrow: Boolean = true, alert: Boolean = false, onClick: () -> Unit,
) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        val click = if (action == null) Modifier.clickable(enabled, role = Role.Button, onClick = onClick)
        else Modifier.combinedClickable(
            enabled = enabled, role = Role.Button, onClick = onClick,
            onLongClickLabel = action.label, onLongClick = action.invoke,
        )
        RowContent(
            title, hint, icon, enabled, Modifier.weight(1f).heightIn(min = minHeight).then(click), minHeight,
            alert = alert,
        ) {
            if (action == null && showArrow) {
                DirectionIcon(VersoIcons.Next, null, MaterialTheme.colorScheme.primary)
            }
        }
        if (action != null) {
            IconButton(action.invoke, controlTarget, enabled = enabled) { Icon(VersoIcons.More, action.label) }
        }
    }
}

@Composable
fun VersoToggle(
    title: String, checked: Boolean, hint: String? = null, icon: ImageVector? = null,
    enabled: Boolean = true, onChange: (Boolean) -> Unit,
) = VersoToggle(
    title = AnnotatedString(title), checked = checked, hint = hint, icon = icon,
    enabled = enabled, onChange = onChange,
)

@Composable
fun VersoToggle(
    title: AnnotatedString, checked: Boolean, hint: String? = null, icon: ImageVector? = null,
    enabled: Boolean = true, modifier: Modifier = Modifier, onChange: (Boolean) -> Unit,
) {
    RowContent(
        title, hint, icon, enabled,
        modifier.fillMaxWidth().toggleable(checked, enabled, Role.Switch, onValueChange = onChange),
        Layout.toggleHeight,
    ) {
        VersoSwitch(checked, enabled)
    }
}

/** A switch that only shows its state: the row around it takes the touches. */
@Composable
internal fun VersoSwitch(checked: Boolean, enabled: Boolean = true) {
    val colors = MaterialTheme.colorScheme
    Switch(
        checked, onCheckedChange = null, enabled = enabled,
        colors = SwitchDefaults.colors(checkedThumbColor = colors.onAccentFill, checkedTrackColor = colors.accentFill),
    )
}

@Composable
private fun RowContent(
    title: AnnotatedString, hint: String?, icon: ImageVector?, enabled: Boolean, modifier: Modifier,
    minHeight: Dp, alert: Boolean = false, trailing: @Composable () -> Unit,
) {
    Row(
        modifier.heightIn(min = minHeight).padding(vertical = 7.dp).alpha(if (enabled) 1f else .5f),
        horizontalArrangement = Arrangement.spacedBy(Layout.gap), verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(icon, null, tint = MaterialTheme.colorScheme.primary)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            if (hint != null) {
                Text(
                    hint,
                    color = if (alert) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        trailing()
    }
}

/**
 * A control's fill, [Layout.controlHeight] high in a touch area [Layout.controlInset] taller on each
 * side. For controls that draw their own fill; put it on the node that takes the touches.
 */
fun Modifier.versoControlFill(color: Color, shape: Shape = Layout.controlShape): Modifier = drawBehind {
    val inset = Layout.controlInset.toPx()
    val fill = Size(size.width, size.height - 2 * inset)
    translate(top = inset) { drawOutline(shape.createOutline(fill, layoutDirection, this), color) }
}

/**
 * For a control that draws its own fill, or none, and isn't a [VersoChip]: clips the fill and the
 * press to [shape], [Layout.controlInset] inside the touch area. Put it after the click,
 * which takes [source] with no indication of its own, on a control at least [Layout.touchTarget] high.
 * Without [ripple] a press shows only when motion is reduced.
 */
fun Modifier.versoControlBounds(
    source: InteractionSource, shape: Shape = Layout.controlShape, ripple: Boolean = true,
): Modifier = padding(vertical = Layout.controlInset).clip(shape)
    .indication(source, if (ripple) PressIndication else QuietPressIndication)

@Composable
fun VersoButton(
    label: String, enabled: Boolean = true, secondary: Boolean = false,
    icon: ImageVector? = null, onClick: () -> Unit,
) {
    Button(
        onClick, Modifier.fillMaxWidth(), enabled, shape = Layout.controlShape,
        colors = if (secondary) ButtonDefaults.filledTonalButtonColors() else accentButtonColors(),
        contentPadding = PaddingValues(16.dp, 8.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            if (icon != null) Icon(icon, null)
            Text(label)
        }
    }
}

@Composable
fun VersoChip(
    label: String, selected: Boolean, modifier: Modifier = Modifier,
    enabled: Boolean = true, onClick: () -> Unit,
) = Chip(label, selected, modifier, enabled, Layout.controlShape, Layout.controlInset, onClick)

/** [VersoChip], or one segment of [VersoChoices], whose fill sits inside the group's. */
@Composable
private fun Chip(
    label: String, selected: Boolean, modifier: Modifier, enabled: Boolean,
    shape: Shape, inset: Dp, onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    InsetSelectable(
        selected, onClick, modifier, enabled, shape, inset,
        color = if (selected) colors.surface else colors.primaryContainer,
        contentColor = if (selected) colors.primary else colors.onSurfaceVariant,
        shadowElevation = if (selected) 1.dp else 0.dp,
    ) {
        Box(
            Modifier.padding(horizontal = 8.dp, vertical = 6.dp).alpha(if (enabled) 1f else .5f),
            contentAlignment = Alignment.Center,
        ) {
            Text(label, style = MaterialTheme.typography.titleSmall, textAlign = TextAlign.Center)
        }
    }
}

/**
 * A selectable surface drawn [inset] inside its touch area, so the fill and the ripple stay
 * low while a finger still hits 48 dp.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun InsetSelectable(
    selected: Boolean, onClick: () -> Unit, modifier: Modifier, enabled: Boolean, shape: Shape, inset: Dp,
    color: Color, contentColor: Color, shadowElevation: Dp = 0.dp, content: @Composable () -> Unit,
) {
    // The padding below keeps the room that Material's own minimum size would.
    CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides 0.dp) {
        PressSurface(
            selected = selected,
            onClick = onClick,
            modifier = modifier.then(controlTarget).padding(vertical = inset).semantics { role = Role.RadioButton },
            enabled = enabled,
            shape = shape,
            color = color,
            contentColor = contentColor,
            shadowElevation = shadowElevation,
            content = content,
        )
    }
}


/**
 * A chip that does something when tapped: add, or remove with [filled] for what is already
 * chosen. [description] replaces [label] for a screen reader.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VersoActionChip(
    label: String,
    icon: ImageVector,
    modifier: Modifier = Modifier,
    filled: Boolean = false,
    trailingIcon: Boolean = filled,
    description: String? = null,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides 0.dp) {
        PressSurface(
            onClick = onClick,
            modifier = modifier.then(controlTarget).padding(vertical = Layout.controlInset).semantics {
                role = Role.Button
                if (description != null) contentDescription = description
            },
            shape = Layout.controlShape,
            color = if (filled) colors.accentFill else colors.primaryContainer,
            contentColor = if (filled) colors.onAccentFill else colors.onSurfaceVariant,
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 14.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                // A chosen one ends in its cross; the others start with their plus.
                if (!trailingIcon) Icon(icon, contentDescription = null, Modifier.size(16.dp))
                Text(label, style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight(650)))
                if (trailingIcon) Icon(icon, contentDescription = null, Modifier.size(16.dp))
            }
        }
    }
}

/**
 * A filter chip: tonal and borderless, filled with the accent once chosen.
 * [swatch] shows a colour dot before the label (a colour filter). The row of
 * them scrolls sideways; the chosen one is the only bold surface.
 */
@Composable
fun VersoFilterChip(
    label: String,
    selected: Boolean,
    modifier: Modifier = Modifier,
    swatch: Color? = null,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    InsetSelectable(
        selected, onClick, modifier, enabled = true, Layout.controlShape, Layout.controlInset,
        color = if (selected) colors.accentFill else colors.primaryContainer,
        contentColor = if (selected) colors.onAccentFill else colors.onSurfaceVariant,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            if (swatch != null) {
                Box(Modifier.size(14.dp).clip(CircleShape).background(swatch))
            }
            Text(label, style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight(650)), maxLines = 1)
        }
    }
}

/**
 * A tab screen's header: its title, an optional back arrow and trailing
 * actions, at the height the Home, Library and Notes tabs share. A pushed page
 * passes `headlineSmall` as [titleStyle], like Library's nested pages.
 */
@Composable
fun VersoScreenHeader(
    title: String,
    backLabel: String? = null,
    onBack: (() -> Unit)? = null,
    titleStyle: TextStyle = MaterialTheme.typography.displaySmall,
    /** A page whose name matters in full wraps and grows instead of cutting it. */
    titleLines: Int = 1,
    /** A page that needs the room passes a fixed height instead of the shared one. */
    minHeight: Dp? = null,
    actions: @Composable RowScope.() -> Unit = {},
) {
    val screenHeight = LocalWindowInfo.current.containerDpSize.height
    val height = minHeight ?: (screenHeight * 0.09f).coerceIn(60.dp, 80.dp)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.fillMaxWidth().heightIn(min = height)
                .padding(horizontal = (Layout.gutter(maxWidth) - 10.dp).coerceAtLeast(0.dp)),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (onBack != null) {
                IconButton(onClick = onBack) { Icon(VersoIcons.Back, backLabel) }
            }
            Text(
                text = title,
                modifier = Modifier.weight(1f)
                    .padding(start = if (onBack == null) 10.dp else 0.dp)
                    .semantics { heading() },
                style = titleStyle,
                maxLines = titleLines,
                overflow = TextOverflow.Ellipsis,
            )
            actions()
        }
    }
}
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun <T> VersoChoices(
    options: List<T>, selected: T?, label: (T) -> String, onSelect: (T) -> Unit, enabled: Boolean = true,
) {
    val fontScale = LocalDensity.current.fontScale
    // The group is one control; its segments sit 2 dp inside its fill.
    val inset = Layout.controlInset + 2.dp
    val group = Modifier.fillMaxWidth().selectableGroup()
        .versoControlFill(MaterialTheme.colorScheme.primaryContainer).padding(horizontal = 2.dp)
    val segment: @Composable (T, Modifier) -> Unit = { option, modifier ->
        Chip(label(option), option == selected, modifier, enabled, Layout.itemShape, inset) { onSelect(option) }
    }
    if (fontScale > 1.15f) {
        // Let large labels keep their whole words; chips wrap to a new line
        // instead of squeezing a single word mid-way.
        FlowRow(group, horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally)) {
            options.forEach { option -> segment(option, Modifier.widthIn(min = 72.dp)) }
        }
    } else {
        EqualSegments(group, minWidth = 72.dp * fontScale) {
            options.forEach { option -> segment(option, Modifier) }
        }
    }
}

/**
 * Equal segments sharing the width. Where a word is wider than its share, they share only the room left
 * over, and move to more rows when that isn't enough. A row is as high as its tallest label at that width.
 * Not a weighted FlowRow: it guesses a row's height at each label's longest word, so "Dim the rest" on
 * one line still got room for two.
 */
@Composable
private fun EqualSegments(modifier: Modifier, minWidth: Dp, content: @Composable () -> Unit) {
    ComposeLayout(content, modifier) { segments, constraints ->
        val needs = segments.map { maxOf(it.minIntrinsicWidth(Constraints.Infinity), minWidth.roundToPx()) }
        val width = if (constraints.hasBoundedWidth) constraints.maxWidth else needs.sum()
        val spare = width - needs.sum()
        val uneven = spare >= 0 && segments.isNotEmpty() && width / segments.size < needs.max()
        var start = 0
        var y = 0
        val placed = buildList {
            while (start < segments.size) {
                var count = if (uneven) segments.size else 1
                var widest = needs[start]
                while (start + count < segments.size) {
                    widest = maxOf(widest, needs[start + count])
                    if (width / (count + 1) < widest) break
                    count++
                }
                val row = segments.subList(start, start + count)
                // Cumulative edges, so the pixels left over don't leave a gap at the end.
                val edges = IntArray(count + 1) {
                    if (uneven) needs.take(it).sum() + spare * it / count else width * it / count
                }
                val height = row.indices.maxOf { row[it].maxIntrinsicHeight(edges[it + 1] - edges[it]) }
                row.forEachIndexed { i, segment ->
                    val fixed = Constraints.fixed(edges[i + 1] - edges[i], height)
                    add(segment.measure(fixed) to IntOffset(edges[i], y))
                }
                y += height
                start += count
            }
        }
        layout(width, constraints.constrainHeight(y)) {
            placed.forEach { (segment, at) -> segment.placeRelative(at) }
        }
    }
}

@Composable
fun VersoControlLabel(text: String, modifier: Modifier = Modifier) {
    Text(text = text, modifier = modifier, style = MaterialTheme.typography.bodyMedium)
}

@Composable
fun VersoStepper(
    label: String,
    value: Int,
    range: IntRange,
    valueText: @Composable (Int) -> String,
    decreaseLabel: String,
    increaseLabel: String,
    onStep: (Int) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    /** Two short lines, the label over the value, for a stepper that shares its row. */
    compact: Boolean = false,
    /** What the centre shows instead of the raw [value]; for units the value isn't shown in (font size in half points). */
    shownValue: (Int) -> String = { it.toString() },
) {
    val colors = MaterialTheme.colorScheme
    val spoken = valueText(value)
    CompositionLocalProvider(LocalContentColor provides colors.onPrimaryContainer) {
        Row(
            modifier = modifier.fillMaxWidth().alpha(if (enabled) 1f else .5f)
                .versoControlFill(colors.primaryContainer).heightIn(min = Layout.touchTarget),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(
                onClick = { onStep(-1) },
                modifier = Modifier.size(Layout.touchTarget),
                enabled = enabled && value > range.first,
            ) {
                Icon(VersoIcons.Minus, decreaseLabel)
            }
            if (compact) {
                Column(
                    Modifier.weight(1f).padding(vertical = Layout.controlInset)
                        .semantics(mergeDescendants = true) { stateDescription = spoken },
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(label, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(spoken, style = MaterialTheme.typography.titleSmall, maxLines = 1)
                }
            } else {
                Text(
                    text = "$label · ${shownValue(value)}",
                    modifier = Modifier.weight(1f).padding(horizontal = 4.dp, vertical = Layout.controlInset).semantics {
                        stateDescription = spoken
                    },
                    style = MaterialTheme.typography.titleSmall,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            IconButton(
                onClick = { onStep(1) },
                modifier = Modifier.size(Layout.touchTarget),
                enabled = enabled && value < range.last,
            ) {
                Icon(VersoIcons.Plus, increaseLabel)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VersoRange(
    label: String,
    value: Float,
    valueRange: ClosedFloatingPointRange<Float>,
    step: Int,
    valueText: @Composable (Float) -> String,
    onChange: (Float) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    hint: String? = null,
    /** Called on every drag step, before the finger lifts; [onChange] saves on release. */
    onDragging: (Float) -> Unit = {},
    /** The slider left the screen mid-drag, so [onChange] won't come. */
    onDropped: () -> Unit = {},
    /** Label, slider and value on one line, where height is short; no [hint]. */
    compact: Boolean = false,
) {
    fun snap(raw: Float): Float {
        val clamped = raw.coerceIn(valueRange.start, valueRange.endInclusive)
        if (step <= 0) return clamped
        return (valueRange.start + ((clamped - valueRange.start) / step).roundToInt() * step)
            .coerceIn(valueRange.start, valueRange.endInclusive)
    }
    var current by remember(value) { mutableFloatStateOf(snap(value)) }
    var dragging by remember { mutableStateOf(false) }
    val dropped by rememberUpdatedState(onDropped)
    DisposableEffect(Unit) { onDispose { if (dragging) dropped() } }
    val currentText = valueText(current)
    val touches = remember { MutableInteractionSource() }
    val slider: @Composable (Modifier) -> Unit = { sliderModifier ->
        Slider(
            value = current,
            onValueChange = {
                val snapped = snap(it)
                if (snapped != current) {
                    current = snapped
                    dragging = true
                    onDragging(snapped)
                }
            },
            onValueChangeFinished = {
                dragging = false
                onChange(current)
            },
            valueRange = valueRange,
            steps = 0,
            enabled = enabled,
            interactionSource = touches,
            thumb = {
                SliderDefaults.Thumb(touches, enabled = enabled, thumbSize = DpSize(4.dp, Layout.controlHeight))
            },
            // At either end the handle sits in the edge-swipe area.
            modifier = sliderModifier.height(Layout.touchTarget).excludeSystemGestures().semantics {
                contentDescription = label
                stateDescription = currentText
            },
            track = { state ->
                SliderDefaults.Track(
                    sliderState = state,
                    drawStopIndicator = { _ -> },
                    drawTick = { _, _ -> },
                )
            },
        )
    }
    if (compact) {
        Row(
            modifier = modifier.fillMaxWidth().alpha(if (enabled) 1f else .5f),
            horizontalArrangement = Arrangement.spacedBy(Layout.gap),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(label, style = MaterialTheme.typography.bodyMedium, maxLines = 1)
            slider(Modifier.weight(1f))
            Text(currentText, style = MaterialTheme.typography.bodyMedium, maxLines = 1)
        }
        return
    }
    Column(modifier.alpha(if (enabled) 1f else .5f)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(Layout.gap),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // The label wraps before it can squeeze the value off the line.
            Text(text = label, modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
            Text(
                text = currentText,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        if (hint != null) {
            Text(hint, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
        }
        slider(Modifier.fillMaxWidth())
    }
}

@Composable
fun VersoField(
    label: String, value: String, modifier: Modifier = Modifier, enabled: Boolean = true,
    error: String? = null, onChange: (String) -> Unit,
) {
    OutlinedTextField(
        value, onChange, modifier.fillMaxWidth().then(controlTarget), enabled = enabled, singleLine = true,
        label = { Text(label) }, shape = Layout.controlShape, isError = error != null,
        supportingText = error?.let { { Text(it) } },
    )
}

/** The real page background and text colors matching `crates/verso-mobile/src/reader/types.rs`. */
data class PaperPreviewColors(val background: Color, val text: Color, val link: Color? = null)

fun paperPreviewColors(theme: Theme): PaperPreviewColors = when (theme) {
    Theme.Light -> PaperPreviewColors(background = Color(0xFFFFFFFF), text = Color(0xFF000000))
    Theme.Sepia -> PaperPreviewColors(background = Color(0xFFF6ECD9), text = Color(0xFF4A3828))
    Theme.Dark -> PaperPreviewColors(background = Color(0xFF141926), text = Color(0xFFD1D5DE), link = Color(0xFF8AB4F8))
    Theme.Black -> PaperPreviewColors(background = Color(0xFF000000), text = Color(0xFFC4C4C4), link = Color(0xFF7CA6E8))
    Theme.NordLight -> PaperPreviewColors(background = Color(0xFFECEFF4), text = Color(0xFF2E3440), link = Color(0xFF4D6686))
    Theme.Nord -> PaperPreviewColors(background = Color(0xFF2E3440), text = Color(0xFFD8DEE9), link = Color(0xFF88C0D0))
    Theme.DraculaAlucard -> PaperPreviewColors(background = Color(0xFFFFFBEB), text = Color(0xFF1F1F1F), link = Color(0xFF644AC9))
    Theme.Dracula -> PaperPreviewColors(background = Color(0xFF282A36), text = Color(0xFFF8F8F2), link = Color(0xFFBD93F9))
    Theme.GitHubLight -> PaperPreviewColors(background = Color(0xFFFFFFFF), text = Color(0xFF1F2328), link = Color(0xFF0969DA))
    Theme.GitHubDark -> PaperPreviewColors(background = Color(0xFF0D1117), text = Color(0xFFF0F6FC), link = Color(0xFF4493F8))
    Theme.TokyoNightLight -> PaperPreviewColors(background = Color(0xFFE6E7ED), text = Color(0xFF343B59), link = Color(0xFF2959AA))
    Theme.TokyoNight -> PaperPreviewColors(background = Color(0xFF1A1B26), text = Color(0xFFA9B1D6), link = Color(0xFF6184BC))
}

/** The four tap-zone layouts drawn as small pages, with the back zone shaded. */
@Composable
fun TapZonePreviewChoices(
    selected: TapZone,
    label: (TapZone) -> String,
    onSelect: (TapZone) -> Unit,
    modifier: Modifier = Modifier,
) {
    val accents = MaterialTheme.colorScheme.primary
    val base = MaterialTheme.colorScheme.surface
    val ink = MaterialTheme.colorScheme.onSurface
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val minWidth = 96.dp * LocalDensity.current.fontScale.coerceIn(1f, 2f)
        val columns = when {
            maxWidth > 560.dp && maxWidth >= minWidth * 4 + 36.dp -> 4
            maxWidth >= minWidth * 2 + 12.dp -> 2
            else -> 1
        }
        Column(
            modifier = Modifier.fillMaxWidth().selectableGroup(),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            TapZone.entries.chunked(columns).forEach { rowZones ->
                Row(
                    modifier = Modifier.fillMaxWidth().height(IntrinsicSize.Max),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    rowZones.forEach { zone ->
                        val isSelected = zone == selected
                        val shape = Layout.cardShape
                        Column(
                            modifier = Modifier
                                .weight(1f)
                                .fillMaxHeight()
                                .heightIn(min = 112.dp)
                                .clip(shape)
                                .background(
                                    if (isSelected) MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f)
                                    else Color.Transparent,
                                    shape,
                                )
                                .border(
                                    width = if (isSelected) 2.dp else 1.dp,
                                    color = if (isSelected) accents else MaterialTheme.colorScheme.outlineVariant,
                                    shape = shape,
                                )
                                .selectable(
                                    selected = isSelected,
                                    role = Role.RadioButton,
                                    onClick = { onSelect(zone) },
                                )
                                .padding(horizontal = 6.dp, vertical = 10.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(7.dp),
                        ) {
                            Canvas(Modifier.size(width = 50.dp, height = 64.dp)) {
                                drawTapZone(zone, base, ink, accents)
                            }
                            Text(
                                text = label(zone),
                                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                                color = if (isSelected) accents else MaterialTheme.colorScheme.onSurfaceVariant,
                                textAlign = TextAlign.Center,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    repeat(columns - rowZones.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

internal fun DrawScope.drawTapZone(zone: TapZone, base: Color, ink: Color, accent: Color) {
    val sx = size.width / 60f
    val sy = size.height / 76f
    val stroke = Stroke(width = 1.8f * sx)
    fun at(x: Float, y: Float) = Offset(x * sx, y * sy)
    val page = Rect(at(2f, 2f), Size(56f * sx, 72f * sy))
    val corner = CornerRadius(8f * sx, 8f * sy)
    drawRoundRect(base, page.topLeft, page.size, corner)
    if (zone != TapZone.SwipeOnly) {
        val inner = Rect(at(3f, 3f), Size(54f * sx, 70f * sy))
        clipPath(Path().apply { addRoundRect(RoundRect(inner, CornerRadius(7f * sx, 7f * sy))) }) {
            drawRect(accent.copy(alpha = 0.12f), at(3f, 3f), Size(54f * sx, 70f * sy))
            val backLeft = zone != TapZone.Mirrored
            val width = (if (zone == TapZone.Halves) 27f else 17f) * sx
            val left = (if (backLeft) 3f else 40f) * sx
            drawRect(accent.copy(alpha = 0.28f), Offset(left, 3f * sy), Size(width, 70f * sy))
        }
        val menu = Rect(at(21f, 24f), Size(18f * sx, 28f * sy))
        val menuCorner = CornerRadius(4f * sx, 4f * sy)
        drawRoundRect(base, menu.topLeft, menu.size, menuCorner)
        drawRoundRect(accent.copy(alpha = 0.55f), menu.topLeft, menu.size, menuCorner, style = Stroke(width = 1.2f * sx))
        val backX = if (zone != TapZone.Mirrored) 11.5f else 48.5f
        val forwardX = 60f - backX
        drawPath(
            Path().apply {
                moveTo((backX + 2f) * sx, 35f * sy)
                lineTo((backX - 2f) * sx, 40f * sy)
                lineTo((backX + 2f) * sx, 45f * sy)
            },
            accent,
            style = stroke,
        )
        drawPath(
            Path().apply {
                moveTo((forwardX - 2f) * sx, 35f * sy)
                lineTo((forwardX + 2f) * sx, 40f * sy)
                lineTo((forwardX - 2f) * sx, 45f * sy)
            },
            accent,
            style = stroke,
        )
    } else {
        drawPath(
            Path().apply {
                moveTo(18f * sx, 35f * sy)
                lineTo(13f * sx, 40f * sy)
                lineTo(18f * sx, 45f * sy)
            },
            accent,
            style = stroke,
        )
        drawPath(
            Path().apply {
                moveTo(42f * sx, 35f * sy)
                lineTo(47f * sx, 40f * sy)
                lineTo(42f * sx, 45f * sy)
            },
            accent,
            style = stroke,
        )
    }
    drawRoundRect(ink.copy(alpha = 0.28f), page.topLeft, page.size, corner, style = Stroke(width = 1.5f * sx))
}

/** The reading themes as the pickers lay them out: the light ones, then the dark ones. */
internal val paperRows: List<List<Theme>> = listOf(
    listOf(Theme.Light, Theme.Sepia, Theme.NordLight, Theme.DraculaAlucard, Theme.GitHubLight, Theme.TokyoNightLight),
    listOf(Theme.Dark, Theme.Black, Theme.Nord, Theme.Dracula, Theme.GitHubDark, Theme.TokyoNight),
)

/** One paper in [PaperPreviewChoices] and [PaperPreviewRow]. */
@Composable
private fun PaperPreviewCard(
    theme: Theme,
    selected: Theme,
    label: (Theme) -> String,
    onSelect: (Theme) -> Unit,
    modifier: Modifier = Modifier,
) {
    val isSelected = theme == selected
    val colors = paperPreviewColors(theme)
    val cardShape = Layout.cardShape
    Column(
        modifier = modifier
            .sizeIn(minHeight = Layout.touchTarget)
            .clip(cardShape)
            .background(
                if (isSelected) MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f)
                else Color.Transparent,
                cardShape,
            )
            .border(
                width = if (isSelected) 2.dp else 1.dp,
                color = if (isSelected) MaterialTheme.colorScheme.primary
                else MaterialTheme.colorScheme.outlineVariant,
                shape = cardShape,
            )
            .selectable(
                selected = isSelected,
                role = Role.RadioButton,
                onClick = { onSelect(theme) },
            )
            .padding(horizontal = 6.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .height(50.dp)
                .clip(Layout.controlShape)
                .background(colors.background)
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, Layout.controlShape)
                .padding(horizontal = 7.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "Aa",
                modifier = Modifier.clearAndSetSemantics {},
                color = colors.text,
                fontSize = 14.sp,
                lineHeight = 16.sp,
                fontWeight = FontWeight.Medium,
            )
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Box(
                    Modifier.fillMaxWidth().height(2.dp)
                        .clip(RoundedCornerShape(1.dp))
                        .background(colors.text.copy(alpha = 0.45f)),
                )
                Box(
                    Modifier.fillMaxWidth(0.72f).height(2.dp)
                        .clip(RoundedCornerShape(1.dp))
                        .background(colors.text.copy(alpha = 0.35f)),
                )
            }
        }
        Text(
            text = label(theme),
            style = MaterialTheme.typography.labelMedium,
            color = if (isSelected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * Each reading theme's small page preview drawn in its real paper and text
 * colors, in a grid that keeps the light and the dark ones apart.
 */
@Composable
fun PaperPreviewChoices(
    selected: Theme,
    label: (Theme) -> String,
    onSelect: (Theme) -> Unit,
    modifier: Modifier = Modifier,
) {
    BoxWithConstraints(modifier.fillMaxWidth()) {
        // Wider with large type, so a paper's name isn't cut inside a word.
        val width = 92.dp * LocalDensity.current.fontScale.coerceIn(1f, 2f)
        val gap = Space.s
        val columns = listOf(6, 3).firstOrNull { (maxWidth - gap * (it - 1)) / it >= width } ?: 2
        Column(Modifier.fillMaxWidth().selectableGroup(), verticalArrangement = Arrangement.spacedBy(gap)) {
            paperRows.flatMap { it.chunked(columns) }.forEach { themes ->
                Row(Modifier.fillMaxWidth().height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(gap)) {
                    themes.forEach { theme ->
                        PaperPreviewCard(theme, selected, label, onSelect, Modifier.weight(1f).fillMaxHeight())
                    }
                }
            }
        }
    }
}

/**
 * The reading themes in one row that scrolls sideways, the dark or the light
 * ones first. It opens with the chosen paper in view and then stays where the
 * reader leaves it. The row reaches [gutter] past its parent on both sides, so
 * a cut-off card at the edge shows there is more.
 */
@Composable
internal fun PaperPreviewRow(
    selected: Theme,
    darkFirst: Boolean,
    label: (Theme) -> String,
    onSelect: (Theme) -> Unit,
    gutter: Dp,
    modifier: Modifier = Modifier,
) {
    val themes = (if (darkFirst) paperRows.reversed() else paperRows).flatten()
    BoxWithConstraints(
        modifier.layout { measurable, constraints ->
            val side = gutter.roundToPx()
            val placeable = measurable.measure(Constraints.fixedWidth(constraints.maxWidth + side * 2))
            layout(constraints.maxWidth, placeable.height) { placeable.place(-side, 0) }
        },
    ) {
        // Wider with large type, so a paper's name isn't cut.
        val width = 96.dp * LocalDensity.current.fontScale.coerceIn(1f, 2f)
        val gap = Space.s
        val centered = gutter + (width + gap) * themes.indexOf(selected) + width / 2 - maxWidth / 2
        val scroll = rememberScrollState(with(LocalDensity.current) { centered.coerceAtLeast(0.dp).roundToPx() })
        // Not a LazyRow: its height would change as cards with longer names scroll in.
        Row(
            Modifier.fillMaxWidth().horizontalScroll(scroll).selectableGroup()
                .padding(horizontal = gutter).height(IntrinsicSize.Max),
            horizontalArrangement = Arrangement.spacedBy(gap),
        ) {
            themes.forEach { theme ->
                PaperPreviewCard(theme, selected, label, onSelect, Modifier.width(width).fillMaxHeight())
            }
        }
    }
}

/** How dark the layer over the page is at a reading brightness, in percent. */
fun dimAlpha(brightness: Int): Float = (100 - brightness).coerceIn(0, 75) / 120f
