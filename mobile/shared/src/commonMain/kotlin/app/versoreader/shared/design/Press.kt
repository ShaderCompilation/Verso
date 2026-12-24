package app.versoreader.shared.design

import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.material.ripple.RippleAlpha
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.IconButtonColors
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.RippleConfiguration
import androidx.compose.material3.RippleDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.contentColorFor
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.node.CompositionLocalConsumerModifierNode
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DelegatingNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.currentValueOf
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.versoreader.shared.LocalReducedMotion
import kotlinx.coroutines.flow.filterNot
import kotlinx.coroutines.launch
import androidx.compose.material3.Button as MaterialButton
import androidx.compose.material3.DropdownMenuItem as MaterialDropdownMenuItem
import androidx.compose.material3.FilledTonalButton as MaterialFilledTonalButton
import androidx.compose.material3.IconButton as MaterialIconButton
import androidx.compose.material3.OutlinedButton as MaterialOutlinedButton
import androidx.compose.material3.TextButton as MaterialTextButton

// How a press shows. With motion it is Material's ripple. Android draws that one itself, outside
// Compose's clock, so reduced motion takes it away and fills the pressed control instead. Material's
// buttons take no other indication than their ripple: use the ones here, which color their container.
// Focus stays Material's in both cases; it only fades, and that follows the clock.

private val pressedAlpha = RippleDefaults.RippleAlpha.pressedAlpha

/** What the app provides as Material's ripple settings: no press ripple when motion is reduced. */
internal fun rippleConfiguration(reducedMotion: Boolean): RippleConfiguration =
    if (reducedMotion) stillRipple else movingRipple

private val movingRipple = RippleConfiguration()
private val stillRipple = RippleConfiguration(
    rippleAlpha = with(RippleDefaults.RippleAlpha) {
        RippleAlpha(
            draggedAlpha = draggedAlpha, focusedAlpha = focusedAlpha,
            hoveredAlpha = hoveredAlpha, pressedAlpha = 0f,
        )
    },
)

/** The ripple, or a still fill of the same bounds when motion is reduced. The app's default indication. */
internal object PressIndication : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode =
        PressNode(interactionSource, interactionSource)
    override fun equals(other: Any?): Boolean = other === this
    override fun hashCode(): Int = -1
}

/**
 * [PressIndication] without the press ripple, for a control whose own motion answers the tap:
 * a ripple has the whole screen drawn again. Focus and the still fill stay.
 */
internal object QuietPressIndication : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode =
        PressNode(interactionSource.withoutPresses(), interactionSource)
    override fun equals(other: Any?): Boolean = other === this
    override fun hashCode(): Int = -2
}

/** This source as a ripple that must not answer presses sees it. */
internal fun InteractionSource.withoutPresses(): InteractionSource {
    val source = this
    return object : InteractionSource {
        override val interactions = source.interactions.filterNot { it is PressInteraction }
    }
}

private class PressNode(rippleSource: InteractionSource, source: InteractionSource) : DelegatingNode() {
    init {
        delegate(ripple().create(rippleSource))
        delegate(StillPressNode(source))
    }
}

private class StillPressNode(private val source: InteractionSource) :
    Modifier.Node(), DrawModifierNode, CompositionLocalConsumerModifierNode {
    private val presses = mutableListOf<PressInteraction.Press>()

    override fun onAttach() {
        coroutineScope.launch {
            source.interactions.collect { interaction ->
                when (interaction) {
                    is PressInteraction.Press -> presses += interaction
                    is PressInteraction.Release -> presses -= interaction.press
                    is PressInteraction.Cancel -> presses -= interaction.press
                    else -> return@collect
                }
                invalidateDraw()
            }
        }
    }

    override fun onDetach() = presses.clear()

    override fun ContentDrawScope.draw() {
        drawContent()
        if (presses.isNotEmpty() && currentValueOf(LocalReducedMotion)) {
            drawRect(currentValueOf(LocalContentColor), alpha = pressedAlpha)
        }
    }
}

/** This container color, with the still press fill of [content] over it while [source] is pressed. */
@Composable
private fun Color.pressed(source: InteractionSource, content: Color): Color =
    if (LocalReducedMotion.current && source.collectIsPressedAsState().value) {
        content.copy(alpha = pressedAlpha).compositeOver(this)
    } else {
        this
    }

@Composable
private fun ButtonColors.pressed(source: InteractionSource): ButtonColors =
    copy(containerColor = containerColor.pressed(source, contentColor))

/** Material's icon button, whose press can stand still. */
@Composable
internal fun IconButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    colors: IconButtonColors = IconButtonDefaults.iconButtonColors(),
    content: @Composable () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    val pressed = colors.copy(containerColor = colors.containerColor.pressed(source, colors.contentColor))
    MaterialIconButton(onClick, modifier, enabled, pressed, source, content = content)
}

/** Material's text button, whose press can stand still. */
@Composable
internal fun TextButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = ButtonDefaults.textShape,
    colors: ButtonColors = ButtonDefaults.textButtonColors(),
    contentPadding: PaddingValues = ButtonDefaults.TextButtonContentPadding,
    content: @Composable RowScope.() -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    MaterialTextButton(
        onClick, modifier, enabled, shape, colors.pressed(source),
        contentPadding = contentPadding, interactionSource = source, content = content,
    )
}

/** Material's filled button, whose press can stand still. */
@Composable
internal fun Button(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = ButtonDefaults.shape,
    colors: ButtonColors = ButtonDefaults.buttonColors(),
    contentPadding: PaddingValues = ButtonDefaults.ContentPadding,
    content: @Composable RowScope.() -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    MaterialButton(
        onClick, modifier, enabled, shape, colors.pressed(source),
        contentPadding = contentPadding, interactionSource = source, content = content,
    )
}

/** Material's tonal button, whose press can stand still. */
@Composable
internal fun FilledTonalButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = ButtonDefaults.filledTonalShape,
    contentPadding: PaddingValues = ButtonDefaults.ContentPadding,
    content: @Composable RowScope.() -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    MaterialFilledTonalButton(
        onClick, modifier, enabled, shape, ButtonDefaults.filledTonalButtonColors().pressed(source),
        contentPadding = contentPadding, interactionSource = source, content = content,
    )
}

/** Material's outlined button, whose press can stand still. */
@Composable
internal fun OutlinedButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = ButtonDefaults.outlinedShape,
    content: @Composable RowScope.() -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    MaterialOutlinedButton(
        onClick, modifier, enabled, shape, ButtonDefaults.outlinedButtonColors().pressed(source),
        interactionSource = source, content = content,
    )
}

/** Material's menu item, whose press can stand still. */
@Composable
internal fun DropdownMenuItem(
    text: @Composable () -> Unit,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    leadingIcon: @Composable (() -> Unit)? = null,
    trailingIcon: @Composable (() -> Unit)? = null,
    enabled: Boolean = true,
) {
    val source = remember { MutableInteractionSource() }
    MaterialDropdownMenuItem(
        text, onClick, modifier.background(Color.Transparent.pressed(source, LocalContentColor.current)),
        leadingIcon, trailingIcon, enabled, interactionSource = source,
    )
}

/** Material's clickable surface, whose press can stand still. */
@Composable
internal fun PressSurface(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = RectangleShape,
    color: Color,
    contentColor: Color = contentColorFor(color),
    content: @Composable () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    Surface(
        onClick, modifier, enabled, shape, color.pressed(source, contentColor), contentColor,
        interactionSource = source, content = content,
    )
}

/** Material's selectable surface, whose press can stand still. */
@Composable
internal fun PressSurface(
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = RectangleShape,
    color: Color,
    contentColor: Color = contentColorFor(color),
    shadowElevation: Dp = 0.dp,
    content: @Composable () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    Surface(
        selected, onClick, modifier, enabled, shape, color.pressed(source, contentColor), contentColor,
        shadowElevation = shadowElevation, interactionSource = source, content = content,
    )
}
