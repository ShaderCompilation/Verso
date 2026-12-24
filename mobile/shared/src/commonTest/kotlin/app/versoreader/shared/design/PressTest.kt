package app.versoreader.shared.design

import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.Interaction
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.ui.geometry.Offset
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest

@OptIn(ExperimentalCoroutinesApi::class)
class PressTest {
    @Test
    fun aQuietRippleSeesFocusButNoPress() = runTest {
        val source = MutableInteractionSource()
        val seen = mutableListOf<Interaction>()
        backgroundScope.launch { source.withoutPresses().interactions.toList(seen) }
        runCurrent()
        val focus = FocusInteraction.Focus()
        val press = PressInteraction.Press(Offset.Zero)
        for (interaction in listOf(press, focus, PressInteraction.Release(press), PressInteraction.Cancel(press))) {
            source.emit(interaction)
            runCurrent()
        }
        assertEquals(listOf<Interaction>(focus), seen)
    }
}
