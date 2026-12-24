package app.versoreader.shared.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNull
import uniffi.verso_mobile.MobileException

class BridgeObjectTest {
    private class Fake(val number: Int) : AutoCloseable {
        var closed = false
        override fun close() {
            closed = true
        }
    }

    private val made = mutableListOf<Fake>()
    private var now = 0L
    private var losses = 0
    private val feature = BridgeObject("test", { Fake(made.size + 1).also { made += it } }, { now }) { losses++ }

    private fun panic() = assertFailsWith<MobileException.Panicked> {
        feature.use { throw MobileException.Panicked("test") }
    }

    @Test
    fun aPanicInACallSettlesOnceAndTheNextUseMakesAnother() {
        assertEquals(1, feature.use { it.number })
        panic()
        feature.lose()
        assertEquals(1, losses)
        assertEquals(true, made.single().closed)
        assertNull(feature.ifOpen { it.number }, "only a use makes one")
        assertEquals(2, feature.use { it.number })
    }

    @Test
    fun aDeadWorkerFoundByACallLeavesItsLastAnswersToTheDrain() {
        assertFailsWith<MobileException.WorkerGone> { feature.use { throw MobileException.WorkerGone() } }
        assertEquals(0, losses)
        val delivered = mutableListOf<String>()
        feature.drain({ listOf("answer", "gone") }) { if (it == "gone") feature.lose() else delivered += it }
        assertEquals(listOf("answer"), delivered)
        assertEquals(1, losses)
    }

    @Test
    fun onLostMayMakeAnotherWhichGetsNoneOfTheOldAnswers() {
        lateinit var eager: BridgeObject<Fake>
        eager = BridgeObject("eager", { Fake(made.size + 1).also { made += it } }, { now }) { eager.use {} }
        eager.use {}
        val delivered = mutableListOf<String>()
        eager.drain({ listOf("gone", "late") }) { if (it == "gone") eager.lose() else delivered += it }
        assertEquals(emptyList(), delivered)
        assertEquals(2, eager.ifOpen { it.number })
    }

    @Test
    fun anyFailureOfADrainSettles() {
        feature.use {}
        feature.drain<Unit>({ throw IllegalStateException("an answer that can't be read") }) {}
        assertEquals(1, losses)
        feature.use {}
        feature.drain({ listOf(Unit) }) { throw IllegalStateException("one that can't be shown") }
        assertEquals(2, losses)
    }

    @Test
    fun oneThatKeepsFailingIsMadeAgainOnlyAfterARest() {
        feature.use {}
        panic()
        panic()
        assertNull(feature.use { it.number })
        now += BridgeObject.REST_NANOS
        assertEquals(3, feature.use { it.number })
        assertEquals(2, losses)
    }
}
