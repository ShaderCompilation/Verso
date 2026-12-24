package app.versoreader.shared.design

import app.versoreader.shared.core.Animations
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class MotionTest {
    @Test
    fun reducedMotionTurnsOffTheSharedSwap() {
        assertTrue(motionMillis(reducedMotion = false) > 0)
        assertEquals(0, motionMillis(reducedMotion = true))
    }

    @Test
    fun animationsOffWinsOverThePhoneAndThePageTurnSetting() {
        for (phone in listOf(false, true)) {
            assertTrue(reducedMotion(Animations.Off, phone))
            assertEquals(phone, reducedMotion(Animations.FollowPhone, phone), "the phone's own choice still counts")
        }
        assertFalse(turnsSlide(reducedMotion(Animations.Off, phone = false), pageAnimation = true))
        assertTrue(turnsSlide(reducedMotion(Animations.FollowPhone, phone = false), pageAnimation = true))
        assertFalse(turnsSlide(reducedMotion(Animations.FollowPhone, phone = false), pageAnimation = false))
    }
}
