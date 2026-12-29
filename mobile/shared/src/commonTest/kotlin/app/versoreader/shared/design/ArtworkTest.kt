package app.versoreader.shared.design

import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class ArtworkTest {
    @Test
    fun sunStaysCircularAcrossAspectRatios() {
        val cases = listOf(
            Triple(360f, 270f, null),
            Triple(740f, 260f, null),
            Triple(200f, 400f, null),
            Triple(740f, 260f, 56f),
        )
        for ((width, height, fixedRadius) in cases) {
            val (rx, ry) = sunRadii(width, height, fixedRadius)
            val screenRx = rx * (width / 360f)
            val screenRy = ry * (height / 270f)
            assertTrue(abs(screenRx - screenRy) < 0.001f, "sun stretched at ${width}x$height: rx=$screenRx ry=$screenRy")
            if (fixedRadius != null) {
                assertEquals(fixedRadius, screenRx, 0.001f)
            }
        }
        val (rx43, ry43) = sunRadii(360f, 270f, null)
        assertEquals(48f, rx43, 0.001f)
        assertEquals(48f, ry43, 0.001f)
    }
}
