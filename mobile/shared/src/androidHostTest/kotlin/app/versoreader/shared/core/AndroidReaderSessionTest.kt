package app.versoreader.shared.core

import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import uniffi.verso_mobile.HandoffMatch as RustHandoffMatch
import uniffi.verso_mobile.LentPixels as RustLentPixels
import uniffi.verso_mobile.NoHandle
import uniffi.verso_mobile.ReaderEvent as RustReaderEvent
import uniffi.verso_mobile.ReaderHandoff as RustReaderHandoff
import uniffi.verso_mobile.ReaderLayout as RustReaderLayout
import uniffi.verso_mobile.ReaderSession as RustReaderSession
import uniffi.verso_mobile.ReadingDirection as RustReadingDirection

class AndroidReaderSessionTest {
    private class FakeSession : RustReaderSession(NoHandle) {
        var next: () -> List<RustReaderEvent> = { emptyList() }
        override fun background(): ULong = 1u
        private var handoffs: ULong = 1u
        override fun requestHandoff(switching: Boolean): ULong = ++handoffs
        var closing: () -> Unit = {}
        override fun closeBook() = closing()
        var presenting: () -> Unit = {}
        override fun presented(generation: ULong, page: UInt, part: UInt): Boolean {
            presenting()
            return true
        }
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
            // For a page, null says that it is drawn again.
            if (what == "a page") assertFailsWith<IllegalStateException> { ask() } else assertNull(ask(), what)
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
            // The bridge waits until the ask has suspended: answered before that, it would just return.
            val suspended = CountDownLatch(1)
            dispatcher.post { suspended.await() }
            val waiting = launch(start = CoroutineStart.UNDISPATCHED) { error("it went on with ${ask()}") }
            suspended.countDown()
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
    fun theNextReaderOpensOnceTheOneNobodyTookIsClosed() = runBlocking {
        withTimeout(10_000) {
            for (during in listOf(true, false)) {
                val steps = Collections.synchronizedList(mutableListOf<String>())
                lateinit var openings: ReaderOpenings
                val left = FakeSession()
                val leftSession = AndroidReaderSession("left", left, dispatcher, {}) { openings.ended(it) }
                openings = ReaderOpenings(dispatcher) { steps += "abandoned ${it.bookId}" }
                val closeAsked = CompletableDeferred<Unit>()
                left.closing = { closeAsked.complete(Unit) }

                val asked = CountDownLatch(1)
                val answer = CountDownLatch(1)
                val leaving = launch(start = CoroutineStart.UNDISPATCHED) {
                    openings.open {
                        asked.countDown()
                        answer.await()
                        OpenReaderResult.Opened(leftSession)
                    }
                    error("it went on")
                }
                while (asked.count > 0) yield()
                if (!during) {
                    // The answer is on its way, but this thread hasn't taken it yet.
                    answer.countDown()
                    bridgeRan()
                }
                leaving.cancel()
                val next = async(start = CoroutineStart.UNDISPATCHED) {
                    openings.open {
                        steps += "opened"
                        OpenReaderResult.Opened(session)
                    }
                }
                answer.countDown()
                closeAsked.await()
                repeat(20) { delay(1) }
                dispatcher.post {
                    steps += "closed"
                    left.next = { listOf(RustReaderEvent.Closed(true)) }
                    leftSession.drain()
                }
                assertEquals(OpenReaderResult.Opened(session), next.await())
                assertEquals(listOf("abandoned left", "closed", "opened"), steps, "cancelled during the opening: $during")
            }
        }
    }

    @Test
    fun aTextBooksFirstPresentedPageStartsTheDictionariesBeforeItCounts() {
        val page = ReaderPage(
            generation = 1, revision = 1, page = 0, part = 0, parts = 1, progress = 0, percent = 0, label = "1",
            excluded = false, atEnd = false,
        )
        fun steps(fixed: Boolean, act: (AndroidReaderSession) -> Unit): List<String> {
            val steps = Collections.synchronizedList(mutableListOf<String>())
            val rust = FakeSession()
            rust.presenting = { steps += "presented" }
            val start = {
                steps += "dictionaries"
                error("a page counts also when they don't start")
            }
            val session = AndroidReaderSession("book", rust, dispatcher, {}, start) {}
            dispatcher.post {
                rust.next = { listOf(RustReaderEvent.Layout(layout(fixed))) }
                session.drain()
            }
            act(session)
            bridgeRan()
            return steps
        }
        val twice = { session: AndroidReaderSession -> repeat(2) { session.presented(page) } }
        assertEquals(listOf("dictionaries", "presented", "presented"), steps(fixed = false, twice))
        assertEquals(listOf("presented", "presented"), steps(fixed = true, twice), "a comic has no words")
        val ended = steps(fixed = false) { session ->
            dispatcher.post { session.end(saved = true) }
            session.presented(page)
        }
        assertEquals(emptyList(), ended, "a page of a closed book")
    }

    private fun layout(fixed: Boolean) = RustReaderLayout(
        generation = 1u, title = "Book", authors = "", pages = 1u, mainPages = 1u, numberedPages = 1u, columns = 1u,
        fixed = fixed, fixedView = null, fixedCustomized = false, rtl = false, direction = RustReadingDirection.AUTOMATIC,
        autoRtl = false, language = "", publisherFonts = false, textColor = 0u, backgroundColor = 0u,
    )

    @Test
    fun aHandoffGetsItsOwnAnswerAndNoneOnceTheBookClosed() = runBlocking {
        withTimeout(5_000) {
            val answered = async(start = CoroutineStart.UNDISPATCHED) { session.handoff(switching = true) }
            val left = async(start = CoroutineStart.UNDISPATCHED) { session.handoff(switching = false) }
            dispatcher.post {
                val offer = RustReaderHandoff("audio", RustHandoffMatch.CHAPTER, "Two", 2_500u, "12", "9")
                rust.next = { listOf(RustReaderEvent.Handoff(2u, offer), RustReaderEvent.Closed(true)) }
                session.drain()
            }
            assertEquals(ReaderHandoff("audio", HandoffMatch.Chapter, "Two", 2_500, "12", "9"), answered.await())
            assertNull(left.await())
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
