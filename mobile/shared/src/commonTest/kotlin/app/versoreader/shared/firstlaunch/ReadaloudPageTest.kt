package app.versoreader.shared.firstlaunch

import androidx.compose.runtime.AbstractApplier
import androidx.compose.runtime.Composition
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.MonotonicFrameClock
import androidx.compose.runtime.Recomposer
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.text.LinkAnnotation
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.compose.LocalLifecycleOwner
import app.versoreader.shared.core.DemoAudioState
import app.versoreader.shared.core.FirstLaunchStep
import app.versoreader.shared.core.ReadaloudHighlight
import app.versoreader.shared.settings.SettingsViewModel
import app.versoreader.shared.test.FakeDemoAudioPlayer
import app.versoreader.shared.test.FakeVersoCore
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain

@OptIn(ExperimentalCoroutinesApi::class)
class ReadaloudPageTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private class EmptyApplier : AbstractApplier<Unit>(Unit) {
        override fun insertTopDown(index: Int, instance: Unit) {}
        override fun insertBottomUp(index: Int, instance: Unit) {}
        override fun remove(index: Int, count: Int) {}
        override fun move(from: Int, to: Int, count: Int) {}
        override fun onClear() {}
    }

    private object ImmediateFrameClock : MonotonicFrameClock {
        private var frameNanos = 0L
        override suspend fun <R> withFrameNanos(onFrame: (frameTimeNanos: Long) -> R): R {
            frameNanos += 16_000_000L
            return onFrame(frameNanos)
        }
    }

    @Test
    fun activeCueTracksPlaybackPositionAndClipEndResetsToZero() {
        val player = FakeDemoAudioPlayer(ReadaloudDemo.DURATION_MS)
        assertFalse(player.state.value.playing)
        assertEquals(0, activeCueIndex(player.state.value.positionMs))

        player.play()
        player.advanceTo(4_479)
        assertEquals(0, activeCueIndex(player.state.value.positionMs))

        player.advanceTo(4_480)
        assertEquals(1, activeCueIndex(player.state.value.positionMs))

        player.advanceTo(ReadaloudDemo.DURATION_MS)
        assertEquals(DemoAudioState(playing = false, positionMs = 0), player.state.value)
        assertEquals(0, activeCueIndex(player.state.value.positionMs))
    }

    @Test
    fun tappingSentenceSeeksAndStartsPlayback() {
        val player = FakeDemoAudioPlayer(ReadaloudDemo.DURATION_MS)
        val passage = readaloudDemoPassage(
            cues = ReadaloudDemo.cues,
            onCueTap = { index -> player.seekAndPlay(ReadaloudDemo.cues[index].startMs) },
        )
        val links = passage.text.getLinkAnnotations(0, passage.text.length)
        assertEquals(ReadaloudDemo.cues.size, links.size)
        assertEquals(ReadaloudDemo.cues.map { it.text }, links.map { passage.text.text.substring(it.start, it.end) })
        val paragraphs = passage.text.text.split('\n')
        assertEquals(5, paragraphs.size)
        assertEquals(ReadaloudDemo.cues.takeLast(2).joinToString(" ") { it.text }, paragraphs.last())

        val second = links[1].item as LinkAnnotation.Clickable
        second.linkInteractionListener!!.onClick(second)
        assertEquals(listOf(4_480), player.seeks)
        assertEquals(DemoAudioState(playing = true, positionMs = 4_480), player.state.value)
    }

    @Test
    fun highlightStyleChipUpdatesSettingsImmediately() = runTest {
        val core = FakeVersoCore()
        val vm = SettingsViewModel(core)
        advanceUntilIdle()

        for (style in listOf(
            ReadaloudHighlight.Text,
            ReadaloudHighlight.Underline,
            ReadaloudHighlight.Dim,
            ReadaloudHighlight.Tint,
        )) {
            vm.setReadaloudHighlight(style)
            advanceUntilIdle()
            assertEquals(style, vm.settings.value?.readaloudHighlight)
            assertEquals(style, core.settings.current.value?.readaloudHighlight)
        }
    }

    @Test
    fun lifecycleNeverAutoPlaysAndReleasesOnStopStepLeaveAndDispose() = runTest(dispatcher) {
        val player = FakeDemoAudioPlayer(ReadaloudDemo.DURATION_MS)
        val owner = object : LifecycleOwner {
            val registry = LifecycleRegistry.createUnsafe(this)
            override val lifecycle: Lifecycle get() = registry
        }
        owner.registry.currentState = Lifecycle.State.RESUMED
        var step by mutableStateOf(FirstLaunchStep.Readaloud)

        val recomposer = Recomposer(coroutineContext + ImmediateFrameClock)
        val job = launch(ImmediateFrameClock) { recomposer.runRecomposeAndApplyChanges() }
        val composition = Composition(EmptyApplier(), recomposer)
        try {
            composition.setContent {
                CompositionLocalProvider(LocalLifecycleOwner provides owner) {
                    if (step == FirstLaunchStep.Readaloud) {
                        DemoAudioLifecycle(player)
                    }
                }
            }
            Snapshot.sendApplyNotifications()
            advanceUntilIdle()

            assertEquals(0, player.playCount)
            assertFalse(player.state.value.playing)

            player.play()
            assertTrue(player.state.value.playing)

            owner.registry.handleLifecycleEvent(Lifecycle.Event.ON_STOP)
            Snapshot.sendApplyNotifications()
            advanceUntilIdle()
            assertFalse(player.state.value.playing)
            assertEquals(1, player.releaseCount)

            owner.registry.handleLifecycleEvent(Lifecycle.Event.ON_START)
            owner.registry.handleLifecycleEvent(Lifecycle.Event.ON_RESUME)
            player.play()
            assertTrue(player.state.value.playing)

            // Leaving the Readaloud step disposes the effect and releases audio.
            step = FirstLaunchStep.Guide
            Snapshot.sendApplyNotifications()
            advanceUntilIdle()
            assertFalse(player.state.value.playing)
            assertEquals(2, player.releaseCount)

            // Re-entering and disposing the whole composition also releases audio.
            step = FirstLaunchStep.Readaloud
            Snapshot.sendApplyNotifications()
            advanceUntilIdle()
            player.play()
            assertTrue(player.state.value.playing)
        } finally {
            composition.dispose()
            recomposer.cancel()
            job.cancel()
        }

        assertFalse(player.state.value.playing)
        assertEquals(3, player.releaseCount)
    }
}
