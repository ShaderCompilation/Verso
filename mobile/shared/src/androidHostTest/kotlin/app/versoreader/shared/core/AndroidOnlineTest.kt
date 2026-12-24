package app.versoreader.shared.core

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import uniffi.verso_mobile.App
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.NoHandle
import uniffi.verso_mobile.Online
import uniffi.verso_mobile.OnlineEvent as RustOnlineEvent

class AndroidOnlineTest {
    /** Panics once `panics` is set, and is closed from then on, as Rust's is. */
    private class FakeOnline(private val id: ULong) : Online(NoHandle) {
        var panics = false
        private var closed = false

        private fun <T> call(value: T): T {
            if (closed) throw MobileException.Closed()
            if (panics) {
                closed = true
                throw MobileException.Panicked("test")
            }
            return value
        }

        override fun wikipedia(query: String, edition: String): ULong = call(id)
        override fun drain(): List<RustOnlineEvent> = call(emptyList())
    }

    private val opened = mutableListOf<FakeOnline>()
    private val app = object : App(NoHandle) {
        override fun online(): Online = FakeOnline((opened.size + 1).toULong()).also { opened += it }
    }
    private val dispatcher = BridgeDispatcher {}
    private val online = AndroidOnline(dispatcher) { app }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    private fun check(panic: suspend () -> Unit) = runBlocking {
        withTimeout(5_000) {
            assertEquals(1, online.wikipedia("fox", "en"))
            val event = async(start = CoroutineStart.UNDISPATCHED) { online.events.first() }
            opened.single().panics = true
            panic()
            val failed = WikipediaResult.Failed(OnlineError.Unreadable, retryable = true)
            assertEquals(OnlineEvent.Wikipedia(1, failed), event.await(), "the waiting request fails")
            assertEquals(2, online.wikipedia("fox", "en"), "a fresh object answers")
        }
    }

    @Test
    fun aPanicInACallFailsTheWaitingRequestAndTheNextCallWorks() =
        check { assertNull(online.wikipedia("wolf", "en")) }

    @Test
    fun aPanicWhileDrainingDoesToo() = check { dispatcher.post { online.drain() } }
}
