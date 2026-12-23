package app.versoreader.shared.core

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import uniffi.verso_mobile.Credentials as RustCredentials
import uniffi.verso_mobile.CredentialsEvent as Event
import uniffi.verso_mobile.DeepLKeyException
import uniffi.verso_mobile.DeepLTier as RustTier
import uniffi.verso_mobile.NoHandle

class AndroidCredentialsTest {
    /** Refuses a key with [refusal] once it is set. */
    private class Worker : RustCredentials(NoHandle) {
        private var next = 1uL
        var refusal: DeepLKeyException? = null
        var ready = emptyList<Event>()
        override fun setDeeplKey(key: String): ULong = refusal?.let { throw it } ?: next++
        override fun removeDeeplKey() = next++
        override fun drain() = ready.also { ready = emptyList() }
    }

    private val dispatcher = BridgeDispatcher {}
    private val opened = mutableListOf<Worker>()
    private var loads = 0
    private var now = 0L
    private val credentials = AndroidCredentials(dispatcher, { Worker().also { opened += it } }, { now }) { loads++ }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    private suspend fun drain(vararg events: Event) {
        dispatcher.call {
            opened.last().ready = events.toList()
            credentials.drain()
        }
    }

    /** Sends a change and returns once it was handed over. */
    private suspend fun <T> CoroutineScope.ask(call: suspend () -> T) =
        async(start = CoroutineStart.UNDISPATCHED) { call() }.also { dispatcher.call {} }

    @Test
    fun loginsLostBeforeTheyWereReadAreOpenedAgainAndOnlyThenSyncStarts() = runBlocking {
        withTimeout(5_000) {
            dispatcher.call { credentials.start() }
            assertNull(credentials.deepLKey.value)
            drain(Event.WorkerGone)
            assertEquals(SavedDeepLKey(DeepLTier.Unknown), credentials.deepLKey.value)
            assertEquals(2 to 0, opened.size to loads)

            // A second loss right after it waits for the rest to end; closing ends the wait.
            drain(Event.WorkerGone)
            drain()
            assertEquals(2, opened.size)
            now += BridgeObject.REST_NANOS
            drain()
            assertEquals(3, opened.size)
            drain(Event.WorkerGone)
            dispatcher.call { credentials.close() }
            now += BridgeObject.REST_NANOS
            drain()
            assertEquals(3, opened.size)

            dispatcher.call { credentials.start() }
            drain(Event.Loaded(null))
            assertEquals(SavedDeepLKey(null), credentials.deepLKey.value)
            assertEquals(4 to 1, opened.size to loads)
        }
    }

    @Test
    fun aKeyChangeTellsWhyItWasRefusedOrWhetherItWasSaved() = runBlocking {
        withTimeout(5_000) {
            dispatcher.call { credentials.start() }
            drain(Event.Loaded(null))
            val saved = ask { credentials.setDeepLKey("test-key:fx") }
            drain(Event.DeepL(1u, true, RustTier.FREE))
            assertEquals(DeepLKeyResult.Saved, saved.await())
            val removed = ask { credentials.removeDeepLKey() }
            drain(Event.DeepL(2u, false, RustTier.FREE))
            assertFalse(removed.await())

            opened.last().refusal = DeepLKeyException.Invalid()
            assertEquals(DeepLKeyResult.Invalid, credentials.setDeepLKey("two words"))

            // A dead worker refuses the next key; the drain then fails the one still waiting too.
            val waiting = ask { credentials.removeDeepLKey() }
            opened.last().refusal = DeepLKeyException.Unavailable()
            opened.last().ready = listOf(Event.WorkerGone)
            assertEquals(DeepLKeyResult.Failed, credentials.setDeepLKey("test-key"))
            assertFalse(waiting.await())
            assertEquals(SavedDeepLKey(DeepLTier.Free), credentials.deepLKey.value, "the old key stays")
        }
    }
}
