package app.versoreader.shared.design

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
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
 * Swaps one surface for another where the screen would jump: the new content
 * fades in (and, with a [direction], slides a little in from that side) while
 * the old fades out the other way, and the container height follows instead of
 * stepping. Built on one [AnimatedContent], so a new target interrupts the
 * last swap at once, the target staying the same never replays, and there are
 * no stacked transitions. Reduced motion swaps without motion.
 *
 * The leaving copy stops taking touches, focus and TalkBack the moment the
 * swap starts and is gone when it ends, so a tap on the new content is never
 * delayed and nothing stale stays live.
 *
 * [contentKey] is the content's identity: a new [target] with the same key is
 * recomposed in place (data that settles immediately), not swapped.
 */
@Composable
internal fun <T> VersoSwap(
    target: T,
    modifier: Modifier = Modifier,
    /** +1 comes from the end of the layout direction (the right in LTR), -1 from its start, 0 fades in place. */
    direction: Int = 0,
    durationMs: Int = STANDARD_MS,
    contentKey: (T) -> Any? = { it },
    content: @Composable (T) -> Unit,
) {
    val ms = motionMillis(LocalReducedMotion.current, durationMs)
    val step = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -direction else direction
    AnimatedContent(
        targetState = target,
        modifier = modifier,
        transitionSpec = {
            val enter = fadeIn(tween(ms)) + slideInHorizontally(tween(ms)) { width -> step * width / 8 }
            val exit = fadeOut(tween(ms)) + slideOutHorizontally(tween(ms)) { width -> -step * width / 8 }
            (enter togetherWith exit).using(SizeTransform(clip = true) { _, _ -> tween(ms) })
        },
        contentKey = contentKey,
        label = "VersoSwap",
    ) { value ->
        Box(Modifier.swapSurface(active = contentKey(value) == contentKey(target))) { content(value) }
    }
}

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
