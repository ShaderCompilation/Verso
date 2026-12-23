package app.versoreader.shared.core

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import uniffi.verso_mobile.NoHandle
import uniffi.verso_mobile.ReaderEvent as RustReaderEvent
import uniffi.verso_mobile.ReaderSession as RustReaderSession

class AndroidReaderSessionTest {
    private class FakeSession : RustReaderSession(NoHandle) {
        var next: () -> List<RustReaderEvent> = { emptyList() }
        override fun background(): ULong = 1u
        override fun closeBook() = Unit
        override fun drain(): List<RustReaderEvent> = next().also { next = { emptyList() } }
        override fun close() = throw IllegalStateException("letting it go panicked too")
    }

    private val rust = FakeSession()
    private var ends = 0
    private val dispatcher = BridgeDispatcher {}
    private val session = AndroidReaderSession("book", rust, dispatcher, {}) { ends++ }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    /** A flush and a close that wait, then what the session does next. */
    private fun waiting(next: () -> Unit) = runBlocking {
        withTimeout(5_000) {
            val flush = async(start = CoroutineStart.UNDISPATCHED) { session.background() }
            val close = async(start = CoroutineStart.UNDISPATCHED) { session.close() }
            dispatcher.post(next)
            (flush.await() to close.await()).also { assertEquals(1, ends) }
        }
    }

    @Test
    fun aFailedDrainAnswersTheFlushAndTheClose() {
        val answers = waiting {
            rust.next = { throw IllegalStateException("an event that can't be read") }
            session.drain()
            session.drain()
        }
        assertEquals(false to false, answers)
    }

    @Test
    fun closingTheAppAnswersAFlushOnItsWay() {
        assertEquals(false to true, waiting { session.end(saved = true) })
    }

    @Test
    fun aFlushAnsweredTwiceIsAnsweredOnce() {
        val flushed = RustReaderEvent.Flushed(1u, true)
        val answers = waiting {
            rust.next = { listOf(flushed, flushed, RustReaderEvent.Closed(true)) }
            session.drain()
        }
        assertEquals(true to true, answers)
    }
}
