package app.versoreader

import android.content.pm.ActivityInfo
import android.os.SystemClock
import android.view.KeyEvent
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.compose.runtime.mutableStateOf
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.reader.AndroidReaderDisplay
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith

/** Exercises the Android screen and button seam on a real activity window. */
@RunWith(AndroidJUnit4::class)
class ReaderSystemEffectsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    private class EffectsState {
        val active = mutableStateOf(false)
        val rotation = mutableStateOf(Rotation.FollowPhone)
        val keepScreenOn = mutableStateOf(true)
        val volumeButtons = mutableStateOf(false)
        val turns = mutableListOf<Boolean>()
    }

    private fun hasKeepOn(activity: GalleryActivity): Boolean =
        (activity.window.attributes.flags and WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) != 0

    private fun key(action: Int, code: Int, repeat: Int = 0): KeyEvent =
        KeyEvent(0L, 0L, action, code, repeat)

    private fun waitFor(
        scenario: ActivityScenario<GalleryActivity>,
        label: String,
        condition: (GalleryActivity) -> Boolean,
    ) {
        val deadline = SystemClock.uptimeMillis() + 5000
        var ok = false
        while (SystemClock.uptimeMillis() < deadline) {
            instrumentation.waitForIdleSync()
            scenario.onActivity { activity -> ok = condition(activity) }
            if (ok) return
            SystemClock.sleep(50)
        }
        fail("timed out waiting for $label")
    }

    private fun mount(
        scenario: ActivityScenario<GalleryActivity>,
        state: EffectsState,
    ): AndroidReaderDisplay {
        var display: AndroidReaderDisplay? = null
        scenario.onActivity { activity ->
            val d = AndroidReaderDisplay(activity)
            display = d
            activity.setContent {
                d.readingEffects(
                    active = state.active.value,
                    rotation = state.rotation.value,
                    keepScreenOn = state.keepScreenOn.value,
                    volumeButtons = state.volumeButtons.value,
                    onTurn = { forward -> state.turns += forward },
                )
            }
        }
        return requireNotNull(display)
    }

    @Test
    fun effectsFollowReaderAndVolumeKeysTurnOncePerPress() {
        val state = EffectsState()
        ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
            val display = mount(scenario, state)
            scenario.onActivity {
                state.active.value = true
                state.rotation.value = Rotation.Portrait
                state.keepScreenOn.value = true
                state.volumeButtons.value = true
            }
            waitFor(scenario, "portrait and awake") {
                it.requestedOrientation == ActivityInfo.SCREEN_ORIENTATION_USER_PORTRAIT && hasKeepOn(it)
            }

            scenario.onActivity {
                assertTrue(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_DOWN)))
                assertEquals(listOf(true), state.turns)
                assertTrue(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_DOWN, 1)))
                assertTrue(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_DOWN, 2)))
                assertTrue(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_VOLUME_DOWN)))
                assertEquals("holding the key turns only once", listOf(true), state.turns)

                assertTrue(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_UP)))
                assertTrue(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_VOLUME_UP)))
                assertEquals(listOf(true, false), state.turns)
            }

            scenario.onActivity { state.rotation.value = Rotation.FollowPhone }
            waitFor(scenario, "follow phone while reading") {
                it.requestedOrientation == ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED && hasKeepOn(it)
            }

            scenario.onActivity {
                state.rotation.value = Rotation.Landscape
                state.keepScreenOn.value = false
            }
            waitFor(scenario, "landscape without awake") {
                it.requestedOrientation == ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE && !hasKeepOn(it)
            }

            scenario.onActivity { state.active.value = false }
            waitFor(scenario, "system behaviour outside reading") {
                it.requestedOrientation == ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED && !hasKeepOn(it)
            }
            scenario.onActivity {
                assertFalse(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_DOWN)))
                assertFalse(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_VOLUME_DOWN)))
                assertEquals(listOf(true, false), state.turns)
            }
        }
    }

    @Test
    fun backgroundingRestoresSystemBehaviourAndReturningRestoresReading() {
        val state = EffectsState()
        ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
            val display = mount(scenario, state)
            scenario.onActivity {
                state.active.value = true
                state.rotation.value = Rotation.Landscape
                state.keepScreenOn.value = true
                state.volumeButtons.value = true
            }
            waitFor(scenario, "reader effects while foreground") {
                it.requestedOrientation == ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE && hasKeepOn(it)
            }

            scenario.onActivity { display.setAppForeground(false) }
            waitFor(scenario, "restored while backgrounded") {
                it.requestedOrientation == ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED && !hasKeepOn(it)
            }
            scenario.onActivity {
                assertFalse(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_DOWN)))
                assertTrue(state.turns.isEmpty())
            }

            scenario.onActivity { display.setAppForeground(true) }
            waitFor(scenario, "reading effects restored on return") {
                it.requestedOrientation == ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE && hasKeepOn(it)
            }
            scenario.onActivity {
                assertTrue(display.handleVolumeKeyEvent(key(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_VOLUME_UP)))
                assertEquals(listOf(false), state.turns)
            }
        }
    }
}
