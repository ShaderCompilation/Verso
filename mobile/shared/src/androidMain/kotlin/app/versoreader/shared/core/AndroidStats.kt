package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.Stats as RustStats
import uniffi.verso_mobile.StatsEvent as RustStatsEvent

/** Match ids inside one handle's lifetime. A replacement can start again at 1. */
internal class AndroidStats(
    private val dispatcher: BridgeDispatcher,
    open: () -> RustStats?,
) : Stats {
    private val handle = BridgeObject("stats", open) { settle() }
    private val updates = MutableStateFlow(StatsChanges())
    override val changes = updates.asStateFlow()

    private val resets = Operations<RustStats, StatsReset>(dispatcher, { handle.use(it) }, StatsReset.Lost)
    private val overview = Slots<Unit, StatsOverview>(dispatcher)
    private val books = Slots<Unit, List<StatsBook>>(dispatcher)
    private val book = Slots<Unit, StatsBookResult>(dispatcher)
    private val calendar = Slots<Unit, StatsCalendar>(dispatcher)
    private val day = Slots<Unit, StatsDay>(dispatcher)
    private val home = Slots<Unit, StatsHome>(dispatcher)
    private val read = Slots<Unit, RustStatsEvent.ThisRead>(dispatcher)

    override suspend fun overview(span: StatsSpan, periodsBack: Int) = overview.latest(Unit, "stats overview") {
        handle.use { it.overview(span.toRust(), periodsBack.coerceAtLeast(0).toUInt()) }
    }

    override suspend fun overviewOf(span: StatsSpan, day: String) = overview.latest(Unit, "stats overview_of") {
        handle.use { it.overviewOf(span.toRust(), day) }
    }

    override suspend fun books() = books.latest(Unit, "stats books") { handle.use { it.books() } }

    override suspend fun book(bookId: String) = book.latest(Unit, "stats book") { handle.use { it.book(bookId) } }

    override suspend fun calendar(kind: StatsCalendarKind, day: String, bookId: String?) =
        calendar.latest(Unit, "stats calendar") { handle.use { it.calendar(kind.toRust(), day, bookId) } }

    override suspend fun day(day: String, bookId: String?) =
        this.day.latest(Unit, "stats day") { handle.use { it.day(day, bookId) } }

    override suspend fun home() = home.latest(Unit, "stats home") { handle.use { it.home() } }

    override suspend fun thisRead(bookId: String) =
        read.latest(Unit, "stats this_read") { handle.use { it.thisRead(bookId) } }?.read?.toModel()

    override suspend fun goal() = dispatcher.call { handle.use { it.goal().toModel() } }

    override suspend fun setGoal(goal: StatsGoal) = dispatcher.call {
        handle.use { it.setGoal(goal.toRust()).toModel() }?.also { updates.value = updates.value.afterGoal() }
    }

    override suspend fun reset(bookId: String?): StatsReset? = suspendCancellableCoroutine { caller ->
        val posted = dispatcher.post {
            if (caller.isActive) {
                resets.send("stats reset", { it.reset(bookId) }) { result ->
                    if (caller.isActive) caller.resume(result)
                    if (result != null) updates.value = updates.value.afterReset(bookId)
                }
            }
        }
        if (!posted && caller.isActive) caller.resume(null)
    }

    fun drain() = handle.drain({ it.drain() }) { event ->
        when (event) {
            is RustStatsEvent.Overview -> overview.answer(event.requestId.toLong(), event.overview.toModel())
            is RustStatsEvent.Books -> books.answer(event.requestId.toLong(), event.books.map { it.toModel() })
            is RustStatsEvent.Book -> book.answer(event.requestId.toLong(), StatsBookResult(event.book?.toModel()))
            is RustStatsEvent.Calendar -> calendar.answer(event.requestId.toLong(), event.calendar.toModel())
            is RustStatsEvent.Day -> day.answer(event.requestId.toLong(), event.day.toModel())
            is RustStatsEvent.ThisRead -> read.answer(event.requestId.toLong(), event)
            is RustStatsEvent.Home -> home.answer(event.requestId.toLong(), event.home.toModel())
            is RustStatsEvent.Reset -> resets.answer(
                event.requestId.toLong(),
                if (event.error == null) StatsReset.Saved else StatsReset.Failed,
            )
            is RustStatsEvent.WorkerGone -> handle.lose()
        }
    }

    fun close() {
        handle.close()
        settle()
    }

    private fun settle() {
        overview.settle()
        books.settle()
        book.settle()
        calendar.settle()
        day.settle()
        read.settle()
        home.settle()
        resets.lose()
    }
}
