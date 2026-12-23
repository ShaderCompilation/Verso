package app.versoreader.shared.test

import app.versoreader.shared.core.Stats
import app.versoreader.shared.core.StatsBook
import app.versoreader.shared.core.StatsBookResult
import app.versoreader.shared.core.StatsCalendar
import app.versoreader.shared.core.StatsCalendarKind
import app.versoreader.shared.core.StatsChanges
import app.versoreader.shared.core.StatsDay
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.StatsHome
import app.versoreader.shared.core.StatsOverview
import app.versoreader.shared.core.StatsRead
import app.versoreader.shared.core.StatsReset
import app.versoreader.shared.core.StatsSpan
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow

class FakeStats : Stats {
    val overviewRequests = mutableListOf<Pair<StatsSpan, Int>>()
    val overviewOfRequests = mutableListOf<Pair<StatsSpan, String>>()
    /** How many times the whole books list was asked for. */
    var bookRequests = 0
    val bookDetailRequests = mutableListOf<String>()
    val calendarRequests = mutableListOf<Triple<StatsCalendarKind, String, String?>>()
    val dayRequests = mutableListOf<Pair<String, String?>>()
    val thisReadRequests = mutableListOf<String>()
    val resetRequests = mutableListOf<String?>()
    val savedGoals = mutableListOf<StatsGoal>()
    override val changes = MutableStateFlow(StatsChanges())

    val overviews = Replies<StatsOverview>()
    val calendars = Replies<StatsCalendar>()
    val days = Replies<StatsDay>()
    val details = Replies<StatsBookResult>()
    val reads = Replies<StatsRead>()
    val homes = Replies<StatsHome>()
    private val lists = Replies<List<StatsBook>>()
    private val resets = Replies<StatsReset>()

    class Replies<T> {
        val pending = mutableListOf<CompletableDeferred<T?>>()
        suspend fun ask() = CompletableDeferred<T?>().also { pending += it }.await()
        fun answer(value: T?, index: Int = pending.lastIndex) = pending[index].complete(value)
        fun lose() = pending.forEach { it.complete(null) }
    }

    fun lose() {
        listOf(overviews, calendars, days, details, reads, homes, lists).forEach { it.lose() }
        resets.pending.forEach { it.complete(StatsReset.Lost) }
    }

    override suspend fun overview(span: StatsSpan, periodsBack: Int): StatsOverview? {
        overviewRequests += span to periodsBack
        return overviews.ask()
    }

    override suspend fun overviewOf(span: StatsSpan, day: String): StatsOverview? {
        overviewOfRequests += span to day
        return overviews.ask()
    }

    override suspend fun books(): List<StatsBook>? {
        bookRequests++
        return lists.ask()
    }

    override suspend fun book(bookId: String): StatsBookResult? {
        bookDetailRequests += bookId
        return details.ask()
    }

    override suspend fun calendar(kind: StatsCalendarKind, day: String, bookId: String?): StatsCalendar? {
        calendarRequests += Triple(kind, day, bookId)
        return calendars.ask()
    }

    override suspend fun day(day: String, bookId: String?): StatsDay? {
        dayRequests += day to bookId
        return days.ask()
    }

    override suspend fun thisRead(bookId: String): StatsRead? {
        thisReadRequests += bookId
        return reads.ask()
    }

    override suspend fun home() = homes.ask()

    override suspend fun reset(bookId: String?): StatsReset? {
        resetRequests += bookId
        return resets.ask()
    }

    fun answerReset(result: StatsReset?) {
        if (resets.answer(result) && result != null) changed(resetRequests.last())
    }

    fun changed(bookId: String?) {
        changes.value = changes.value.afterReset(bookId)
    }

    /** The goal [goal] answers; [setGoal] replaces it. */
    var savedStatsGoal: StatsGoal? = null

    /** True makes [setGoal] fail, as a write the core refused. */
    var goalSaveFails = false

    override suspend fun goal(): StatsGoal? = savedStatsGoal

    override suspend fun setGoal(goal: StatsGoal): StatsGoal? {
        savedGoals += goal
        if (goalSaveFails) return null
        changes.value = changes.value.afterGoal()
        savedStatsGoal = goal
        return goal
    }
}
