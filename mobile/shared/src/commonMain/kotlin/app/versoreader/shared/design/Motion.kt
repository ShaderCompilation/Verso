package app.versoreader.shared.design

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterExitState
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.core.Animations
import app.versoreader.shared.pagerPageActive

/** Whether movement is off: the app's own setting can only take it away, never bring back what [phone] turned off. */
internal fun reducedMotion(animations: Animations?, phone: Boolean): Boolean = phone || animations == Animations.Off

/** Whether a page turn slides: it needs motion as such and its own switch. */
internal fun turnsSlide(reducedMotion: Boolean, pageAnimation: Boolean?): Boolean = !reducedMotion && pageAnimation != false

/** Flings follow the finger, so they go on where a scale of 0 would put them at their end at once. */
internal object FlingMotion : MotionDurationScale {
    override val scaleFactor: Float get() = 1f
}

/**
 * A transition's duration in milliseconds; reduced motion makes it land at
 * once. The short/standard/long timings themselves live in Navigation.kt.
 */
internal fun motionMillis(reducedMotion: Boolean, baseMs: Int = STANDARD_MS): Int =
    if (reducedMotion) 0 else baseMs

/**
 * Swaps one surface for another where the screen would jump: the old content
 * fades out, then the new one fades in (and, with a [direction], both slide a
 * little away from that side), while the container height follows instead of
 * stepping. Built on one [AnimatedContent], so a new target interrupts the
 * last swap at once, the target staying the same never replays, and there are
 * no stacked transitions. Reduced motion swaps without motion.
 *
 * What is behind it must be the theme's plain `surface` color: see [fadeOver].
 *
 * The leaving copy stops taking touches, focus and TalkBack the moment the
 * swap starts and is gone when it ends, so a tap on the new content is never
 * delayed and nothing stale stays live.
 *
 * [contentKey] is the content's identity: a new [target] with the same key is
 * recomposed in place (data that settles immediately), not swapped.
 */
@Composable
fun <T> VersoSwap(
    target: T,
    modifier: Modifier = Modifier,
    /** +1 comes from the end of the layout direction (the right in LTR), -1 from its start, 0 fades in place. */
    direction: Int = 0,
    durationMs: Int = STANDARD_MS,
    contentKey: (T) -> Any? = { it },
    content: @Composable (T) -> Unit,
) {
    val ms = motionMillis(LocalReducedMotion.current, durationMs)
    // Not `background`: in the reader that is the book's paper, while its sheets stand on the app's color.
    val behind = MaterialTheme.colorScheme.surface
    val step = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -direction else direction
    AnimatedContent(
        targetState = target,
        modifier = modifier,
        transitionSpec = {
            val enter = slideInHorizontally(tween(ms)) { width -> step * width / 8 }
            val exit = slideOutHorizontally(tween(ms)) { width -> -step * width / 8 }
            (enter togetherWith exit).using(SizeTransform(clip = true) { _, _ -> tween(ms) })
        },
        contentKey = contentKey,
        label = "VersoSwap",
    ) { value ->
        // On the content's own transition, which keeps the leaving copy until the fade ends.
        val fade = transition.animateFloat({ tween(ms) }, label = "VersoSwap") { if (it == EnterExitState.Visible) 1f else 0f }
        Box(
            Modifier.fadeOver(behind) { inTurn(fade.value) }.swapSurface(active = contentKey(value) == contentKey(target)),
        ) { content(value) }
    }
}

/**
 * Shows the content at [shown], from 0 to 1, by drawing the plain color [behind] it over it. An alpha
 * between 0 and 1 would draw the page into an offscreen layer first, which holds up a frame, and an
 * alpha given to each drawing (ModulateAlpha) leaves shadows at full strength and shows covered things.
 *
 * [shown] is read only while drawing. The layer inside keeps the content's drawing from being recorded
 * again on each frame, the one outside that of everything around it.
 */
internal fun Modifier.fadeOver(behind: Color, shown: () -> Float): Modifier =
    graphicsLayer().drawWithContent {
        drawContent()
        val part = shown()
        if (part > 0f && part < 1f) drawRect(behind, alpha = 1f - part)
    }.graphicsLayer {
        // Hidden, it is still drawn: left out of one frame, parts of it stayed missing in the next ones.
        alpha = if (shown() > 0f) 1f else 0f
    }

/**
 * How much of a surface to show at [fade] of its way in, when it swaps places with another: the first
 * half belongs to the leaving one, as the color drawn over one would hide the other too.
 */
internal fun inTurn(fade: Float): Float = (2f * fade - 1f).coerceAtLeast(0f)

/** When the leaving surface of a swap of [durationMs] is gone: `tween`'s easing is halfway at 35% of its time. */
internal fun firstTurnMillis(durationMs: Int): Int = durationMs * 35 / 100

/**
 * A surface the swap is leaving stops taking input, focus and TalkBack at
 * once, like a pager page that is no longer the one in view.
 */
internal fun Modifier.swapSurface(active: Boolean): Modifier =
    if (active) {
        this
    } else {
        pagerPageActive(false).pointerInput(Unit) {
            awaitPointerEventScope {
                while (true) {
                    awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
                }
            }
        }
    }
