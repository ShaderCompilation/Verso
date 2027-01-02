package app.versoreader.shared.core

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import uniffi.verso_mobile.NoHandle
import uniffi.verso_mobile.Stats as RustStats
import uniffi.verso_mobile.StatsEvent as Event
import uniffi.verso_mobile.StatsGoal as Goal
import uniffi.verso_mobile.StatsGoalKind as Kind
import uniffi.verso_mobile.StatsHome as Home
import uniffi.verso_mobile.StatsTotals as Totals

class AndroidStatsTest {
    private class Worker : RustStats(NoHandle) {
        private var next = 1uL
        var ready = emptyList<Event>()
        override fun books() = next++
        override fun home() = next++
        override fun reset(bookId: String?) = next++
        override fun drain() = ready.also { ready = emptyList() }
    }

    private val dispatcher = BridgeDispatcher {}
    private lateinit var worker: Worker
    private val stats = AndroidStats(dispatcher) { Worker().also { worker = it } }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    private fun <T> CoroutineScope.ask(call: suspend () -> T) = async(start = CoroutineStart.UNDISPATCHED) { call() }

    private suspend fun drain(vararg events: Event) {
        dispatcher.call {
            worker.ready = events.toList()
            stats.drain()
        }
    }

    private fun home(id: ULong, days: UInt): Event {
        val zero = Totals(0u, 0u, 0u, null, 0u, 0u)
        return Event.Home(id, Home(Goal(Kind.TIME, 30u, 0u), 0uL, false, 0u, zero, zero, days, List(7) { zero }, true, false))
    }

    @Test
    fun onlyTheLatestOfEachKindWaitsAndANewHandleCanReuseLowIds() = runBlocking {
        withTimeout(5000) {
            val stale = ask { stats.home() }
            val books = ask { stats.books() }
            val latest = ask { stats.home() }
            drain(home(1u, 1u), Event.Books(2u, emptyList()))
            assertNull(stale.await())
            assertEquals(emptyList(), books.await())
            assertFalse(latest.isCompleted)
            drain(home(3u, 3u))
            assertEquals(3, latest.await()?.daysRead)

            val lost = ask { stats.books() }
            val reset = ask { stats.reset(null) }
            drain(Event.WorkerGone, home(1u, 5u))
            assertNull(lost.await())
            assertEquals(StatsReset.Lost, reset.await())
            val fresh = ask { stats.home() }
            val freshBooks = ask { stats.books() }
            drain(home(1u, 2u), Event.Books(2u, emptyList()))
            assertEquals(2, fresh.await()?.daysRead)
            assertEquals(emptyList(), freshBooks.await())
        }
    }

    @Test
    fun resetsCompleteIndividuallyAndStillInvalidateAfterCancellation() = runBlocking {
        withTimeout(5000) {
            val all = ask { stats.reset(null) }
            val book = ask { stats.reset("a") }
            val abandoned = ask { stats.reset("b") }
            drain()
            abandoned.cancelAndJoin()
            drain(Event.Reset(2u, "a", "failed"), Event.Reset(2u, "a", null))
            assertEquals(StatsReset.Failed, book.await())
            assertFalse(all.isCompleted)
            drain(Event.Reset(1u, null, null), Event.Reset(3u, "b", null))
            assertEquals(StatsReset.Saved, all.await())
            assertEquals(StatsChanges(3, 3, "b"), stats.changes.value)
        }
    }
}
