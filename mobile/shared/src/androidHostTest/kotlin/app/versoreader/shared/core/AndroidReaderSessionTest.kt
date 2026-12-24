package app.versoreader.shared.core

import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import uniffi.verso_mobile.LentPixels as RustLentPixels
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

        var lend: () -> RustLentPixels? = { null }
        override fun pixels(generation: ULong, page: UInt, part: UInt) = lend()
        override fun areaPixels(area: ULong) = lend()
    }

    private class FakePixels(private val readable: Boolean = true) : RustLentPixels(NoHandle) {
        val closes = AtomicInteger()
        override fun width() = if (readable) 2u else throw IllegalStateException("its size can't be read")
        override fun height() = 3u
        override fun close() {
            closes.incrementAndGet()
        }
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

    /** Blocks until the bridge has run what it was given, so nothing on this thread goes on meanwhile. */
    private fun bridgeRan() {
        val ran = CountDownLatch(1)
        dispatcher.post { ran.countDown() }
        assertTrue(ran.await(5, TimeUnit.SECONDS))
    }

    @Test
    fun lentPixelsNobodyTakesAreClosedOnce() = runBlocking {
        val page = ReaderPage(
            generation = 1, revision = 1, page = 0, part = 0, parts = 1, progress = 0, percent = 0, label = "1",
            excluded = false, atEnd = false,
        )
        val ways = listOf<Pair<String, suspend () -> LentPixels?>>(
            "a page" to { session.pixels(page) },
            "an area" to { session.areaPixels(1) },
        )
        for ((what, ask) in ways) {
            val taken = FakePixels()
            rust.lend = { taken }
            val mine = assertNotNull(ask(), what)
            assertEquals(Triple(2, 3, 0), Triple(mine.width, mine.height, taken.closes.get()), what)
            mine.close()
            assertEquals(1, taken.closes.get(), what)

            val unreadable = FakePixels(readable = false)
            rust.lend = { unreadable }
            assertNull(ask(), what)
            assertEquals(1, unreadable.closes.get(), "$what whose size can't be read")

            val during = FakePixels()
            val asked = CountDownLatch(1)
            val answer = CountDownLatch(1)
            rust.lend = {
                asked.countDown()
                answer.await()
                during
            }
            val leaving = launch(start = CoroutineStart.UNDISPATCHED) { error("it went on with ${ask()}") }
            assertTrue(asked.await(5, TimeUnit.SECONDS))
            leaving.cancel()
            answer.countDown()
            leaving.join()
            bridgeRan()
            assertEquals(1, during.closes.get(), "$what, cancelled while Rust answered")

            val late = FakePixels()
            rust.lend = { late }
            val waiting = launch(start = CoroutineStart.UNDISPATCHED) { error("it went on with ${ask()}") }
            bridgeRan()
            assertEquals(0, late.closes.get(), what)
            waiting.cancel()
            waiting.join()
            assertEquals(1, late.closes.get(), "$what, cancelled with the answer on its way")
        }

        rust.lend = { error("asked after the session ended") }
        dispatcher.post { session.end(saved = true) }
        for ((what, ask) in ways) assertNull(ask(), what)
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
