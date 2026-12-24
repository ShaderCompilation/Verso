package app.versoreader.shared.core

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import uniffi.verso_mobile.App
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.NoHandle
import uniffi.verso_mobile.ProgressSync as RustProgressSync
import uniffi.verso_mobile.SyncChange as RustSyncChange
import uniffi.verso_mobile.SyncEvent as RustSyncEvent
import uniffi.verso_mobile.SyncMatching as RustSyncMatching
import uniffi.verso_mobile.SyncOffer as RustSyncOffer
import uniffi.verso_mobile.SyncProblem as RustSyncProblem
import uniffi.verso_mobile.SyncServer as RustSyncServer
import uniffi.verso_mobile.SyncSetup as RustSyncSetup
import uniffi.verso_mobile.SyncSignIn as RustSyncSignIn
import uniffi.verso_mobile.SyncStatus as RustSyncStatus

class AndroidProgressSyncTest {
    private class FakeSync : RustProgressSync(NoHandle) {
        var on = false
        var events = listOf<RustSyncEvent>()
        var fails = false

        override fun setup() = RustSyncSetup(
            on = on,
            turnedOff = false,
            server = RustSyncServer.KO_READER,
            address = null,
            username = "alice",
            matching = RustSyncMatching.CONTENTS,
            sendDetails = null,
            sendHighlights = null,
            canMove = true,
        )

        override fun status() = RustSyncStatus(null, false, false, RustSyncSignIn.SignedOut)
        override fun offers(): List<RustSyncOffer> = emptyList()
        override fun setOn(on: Boolean): ULong {
            this.on = on
            return 1u
        }

        override fun syncNow(): ULong = 2u
        override fun drain(): List<RustSyncEvent> {
            // Not only a panic: also a reply that can't be read.
            if (fails) throw IllegalStateException("test")
            return events.also { events = emptyList() }
        }
    }

    private val opened = mutableListOf<FakeSync>()
    private var ready = false
    private val app = object : App(NoHandle) {
        override fun sync(): RustProgressSync {
            if (!ready) throw MobileException.NotReady()
            return FakeSync().also { opened += it }
        }
    }
    private val dispatcher = BridgeDispatcher {}
    private val sync = AndroidProgressSync(dispatcher) { app }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    @Test
    fun requestsAreAnsweredByIdAndFailWithTheObject() = runBlocking {
        withTimeout(5_000) {
            assertEquals(SyncChange.NotSaved, sync.setOn(true), "the logins aren't read yet")
            assertEquals(null, sync.setup.value)

            ready = true
            val on = async(start = CoroutineStart.UNDISPATCHED) { sync.setOn(true) }
            val now = async(start = CoroutineStart.UNDISPATCHED) { sync.syncNow() }
            dispatcher.post {
                opened.single().events = listOf(
                    RustSyncEvent.Answered(2u, RustSyncProblem.Offline),
                    RustSyncEvent.Changed(1u, RustSyncChange.SAVED),
                )
                sync.drain()
            }
            assertEquals(SyncAnswer(SyncProblem.Offline), now.await())
            assertEquals(SyncChange.Saved, on.await())
            assertEquals(true, sync.setup.value?.on, "the change is there when its caller goes on")

            val lost = async(start = CoroutineStart.UNDISPATCHED) { sync.setOn(false) }
            dispatcher.post {
                opened.single().fails = true
                sync.drain()
            }
            assertEquals(SyncChange.NotSaved, lost.await())
            sync.returnsOnAFreshObject()
        }
    }

    private suspend fun ProgressSync.returnsOnAFreshObject() {
        returned()
        assertEquals(2, opened.size)
    }
}
