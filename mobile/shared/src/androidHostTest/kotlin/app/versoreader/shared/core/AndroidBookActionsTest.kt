package app.versoreader.shared.core

import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicInteger
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import uniffi.verso_mobile.App
import uniffi.verso_mobile.BookAction as RustBookAction
import uniffi.verso_mobile.BookActionError as RustBookActionError
import uniffi.verso_mobile.LibraryEvent as RustLibraryEvent
import uniffi.verso_mobile.LibraryHandle
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.NoHandle
import uniffi.verso_mobile.Online
import uniffi.verso_mobile.OnlineEvent as RustOnlineEvent

class AndroidBookActionsTest {
    private class FakeLibrary : LibraryHandle(NoHandle) {
        var requests = 0uL
        /** Runs inside a call, before its id is known. */
        var during: (request: ULong) -> Unit = {}

        override fun applyBookAction(action: RustBookAction, ids: List<String>): ULong =
            (++requests).also { during(it) }
    }

    private val library = FakeLibrary()
    private var onWake: () -> Unit = {}
    private val dispatcher = BridgeDispatcher { onWake() }
    private val broadcasts = AtomicInteger()
    private var onEnded: () -> Unit = {}
    private val actions = AndroidBookActions(dispatcher, { library }) {
        broadcasts.incrementAndGet()
        onEnded()
    }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    private fun saved(request: Int, vararg changed: String, error: RustBookActionError? = null) =
        RustLibraryEvent.BookAction(request.toULong(), RustBookAction.PIN, changed.toList(), error)

    private fun test(block: suspend CoroutineScope.() -> Unit) = runBlocking { withTimeout(5_000) { block() } }

    /** Runs [block] on the dispatcher, after what was queued before it. */
    private fun onDispatcher(block: () -> Unit) {
        val done = CountDownLatch(1)
        dispatcher.post { block().also { done.countDown() } }
        done.await()
    }

    /** Pins [book]; the request is out when this returns. */
    private fun CoroutineScope.pin(book: String): Deferred<BookActionResult?> =
        async(start = CoroutineStart.UNDISPATCHED) { actions.applyBookAction(BookAction.Pin, listOf(book)) }
            .also { onDispatcher {} }

    @Test
    fun anAnswerBeforeTheCallReturnsKeepsWhatWasSavedAndItsUndo() = test {
        library.during = { actions.answer(saved(1, "a", error = RustBookActionError.PinLimit)) }
        val expected = BookActionResult(listOf("a"), BookActionError.PinLimit, undo = 1)
        assertEquals(expected, actions.applyBookAction(BookAction.Pin, listOf("a", "b")))
    }

    @Test
    fun aRepeatedAnswerIsNotTakenForTheNextRequest() = test {
        val first = pin("a")
        onDispatcher { actions.answer(saved(1, "a")) }
        assertEquals(BookActionResult(listOf("a"), undo = 1), first.await())
        val second = pin("b")
        onDispatcher {
            actions.answer(saved(1, "a"))
            actions.answer(saved(2, "b"))
        }
        assertEquals(BookActionResult(listOf("b"), undo = 2), second.await())
    }

    @Test
    fun aRefusedCallEndsAloneAndALostOneFailsAndRefreshesTheScreens() = test {
        val waiting = pin("a")
        library.during = { throw MobileException.Panicked("test") }
        assertNull(actions.applyBookAction(BookAction.Pin, listOf("b")), "refused")
        assertEquals(0, broadcasts.get())

        onDispatcher { actions.lose() }
        val lost = waiting.await()!!
        assertTrue(lost.error is BookActionError.Failed)
        assertNull(lost.undo)
        assertEquals(1, broadcasts.get(), "the book may be saved")
        onDispatcher { actions.lose() }
        assertEquals(1, broadcasts.get(), "nothing was waiting")
    }

    @Test
    fun aCallerThatLeftStillHasTheScreensRefreshed() = test {
        pin("a").cancelAndJoin()
        val other = pin("b")
        onDispatcher { actions.answer(saved(1, "a")) }
        assertEquals(1, broadcasts.get())
        onDispatcher { actions.answer(saved(2, "b")) }
        assertEquals(listOf("b"), other.await()?.changed)
    }

    @Test
    fun aStuckBroadcastDoesNotHoldBackTheAnswer() = test {
        val stuck = CountDownLatch(1)
        onEnded = { stuck.await() }
        try {
            val waiting = pin("a")
            dispatcher.post { actions.answer(saved(1, "a")) }
            assertEquals(listOf("a"), waiting.await()?.changed)
        } finally {
            stuck.countDown()
        }
    }

    @Test
    fun anotherFeaturesPanicInTheSameDrainLeavesTheAnswer() = test {
        val broken = object : Online(NoHandle) {
            override fun wikipedia(query: String, edition: String): ULong = 1uL
            override fun drain(): List<RustOnlineEvent> = throw MobileException.Panicked("test")
        }
        val app = object : App(NoHandle) {
            override fun online(): Online = broken
        }
        val online = AndroidOnline(dispatcher) { app }
        online.wikipedia("fox", "en")
        val waiting = pin("a")
        onWake = {
            online.drain()
            actions.answer(saved(1, "a"))
        }
        dispatcher.wake()
        assertEquals(listOf("a"), waiting.await()?.changed)
    }
}
