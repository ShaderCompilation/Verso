package app.versoreader.shared.stats

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.MAX_GOAL_MINUTES
import app.versoreader.shared.core.MAX_GOAL_PAGES
import app.versoreader.shared.core.StatsBar
import app.versoreader.shared.core.StatsBook
import app.versoreader.shared.core.StatsBookFilter
import app.versoreader.shared.core.StatsBookStatus
import app.versoreader.shared.core.StatsCalendar
import app.versoreader.shared.core.StatsCalendarKind
import app.versoreader.shared.core.StatsDay
import app.versoreader.shared.core.StatsReset
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.StatsOverview
import app.versoreader.shared.core.StatsRead
import app.versoreader.shared.core.StatsSpan
import app.versoreader.shared.core.StatsTotals
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.library.MergedRefresh
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The screen's tabs, in their order. */
enum class StatsTab(val labelId: String) {
    Overview("stats-tab-overview"),
    Calendar("stats-tab-calendar"),
    Books("stats-tab-books"),
}

/** The options sheet, one at a time; the years one belongs to the calendar. */
enum class StatsSheet { Menu, Info, Years, Sort }

/** The goal editor's three chips, as the prototype has them. */
enum class StatsGoalChoice(val labelId: String) {
    Off("stats-goal-off"),
    Time("stats-goal-kind-time"),
    Pages("stats-goal-kind-pages"),
}

/** The goal being edited: the choice, the kind the picker shows, and both values. */
data class GoalDraft(
    val choice: StatsGoalChoice,
    /** The kind the picker shows; kept while Off, so switching back finds its value again. */
    val kind: StatsGoalKind,
    val minutes: Int,
    val pages: Int,
) {
    val value: Int get() = if (kind == StatsGoalKind.Time) minutes else pages
    val max: Int get() = if (kind == StatsGoalKind.Time) MAX_GOAL_MINUTES else MAX_GOAL_PAGES

    /**
     * The goal this draft saves. Off keeps the shown kind's value by zeroing
     * the other one, which nothing counts; a goal is off exactly when the
     * counting kind is 0, so one of the two has to give.
     */
    fun toGoal(): StatsGoal = when (choice) {
        StatsGoalChoice.Time, StatsGoalChoice.Pages -> StatsGoal(kind, minutes, pages)
        StatsGoalChoice.Off ->
            if (kind == StatsGoalKind.Time) StatsGoal(StatsGoalKind.Pages, minutes, 0)
            else StatsGoal(StatsGoalKind.Time, 0, pages)
    }

    companion object {
        /** The editor's draft of [goal]; a value of 0 shows the stepper's first value. */
        fun of(goal: StatsGoal): GoalDraft {
            val choice = when {
                goal.target == 0 -> StatsGoalChoice.Off
                goal.kind == StatsGoalKind.Time -> StatsGoalChoice.Time
                else -> StatsGoalChoice.Pages
            }
            // While off, the kind that kept a value is the one to show again.
            val kind = when {
                goal.target > 0 -> goal.kind
                goal.minutes > 0 -> StatsGoalKind.Time
                goal.pages > 0 -> StatsGoalKind.Pages
                else -> StatsGoalKind.Time
            }
            return GoalDraft(
                choice = choice,
                kind = kind,
                minutes = goal.minutes.takeIf { it > 0 } ?: DEFAULT_GOAL_MINUTES,
                pages = goal.pages.takeIf { it > 0 } ?: DEFAULT_GOAL_PAGES,
            )
        }

        const val DEFAULT_GOAL_MINUTES = 30
        const val DEFAULT_GOAL_PAGES = 50
    }
}

/** The stepper's first values, as the prototype's range starts. */
internal const val MIN_GOAL_MINUTES = 15
internal const val MIN_GOAL_PAGES = 5

/**
 * The goal value one step up or down, on the grid the stepper follows: 15
 * minutes, and pages 5 up to 50, 10 up to 200, then 50. A value saved off
 * the grid steps to the grid's next one that way, as on the Kindle.
 */
internal fun steppedGoal(kind: StatsGoalKind, value: Int, up: Boolean): Int {
    val max = if (kind == StatsGoalKind.Time) MAX_GOAL_MINUTES else MAX_GOAL_PAGES
    val current = value.coerceIn(0, max)
    if (kind == StatsGoalKind.Time) {
        return if (up) (current / 15 * 15 + 15).coerceAtMost(max)
        else ((current - 1).coerceAtLeast(0) / 15 * 15).coerceAtLeast(MIN_GOAL_MINUTES)
    }
    val stepAt = { at: Int -> if (at <= 50) 5 else if (at <= 200) 10 else 50 }
    return if (up) {
        val grid = intArrayOf(50, 200, max)
        val from = grid.indexOfFirst { current < it }.let { if (it < 0) grid.lastIndex else it }
        val step = intArrayOf(5, 10, 50)[from.coerceAtMost(2)]
        (current / step * step + step).coerceAtMost(max)
    } else {
        val below = (current - 1).coerceAtLeast(0)
        val step = stepAt(below)
        (below / step * step).coerceAtLeast(MIN_GOAL_PAGES)
    }
}

/** One level of the drill: the view it left, where it was scrolled to, and what it showed. */
data class StatsDrillLevel(
    val span: StatsSpan,
    val anchor: String,
    val scrollIndex: Int,
    val scrollOffset: Int,
    val overview: StatsOverview?,
)

/** Where to put the overview list back after Back, with a token so each spot applies once. */
data class ScrollSpot(val index: Int, val offset: Int, val token: Long)

/** A period whose books the Books tab shows, from Most read's See all. */
data class StatsScope(val span: StatsSpan, val firstDay: String, val lastDay: String)

private fun StatsOverview.scope() = StatsScope(span, firstDay, lastDay)

/**
 * The open book's statistics page. [book] is the model's line, or a
 * name-only one from the row that opened the page while the answer is on
 * its way; [reads] is null until it arrives, and empty when the book has no
 * reading and no finish on record.
 */
data class StatsBookPage(
    val book: StatsBook,
    val reads: List<StatsRead>? = null,
    /** The chosen read's index; null is All reads. */
    val read: Int? = null,
    /** The line came from the model; false for a name-only page. */
    val loaded: Boolean = false,
) {
    /** The same book after its reading is gone: its name and status only. */
    fun withoutReading(): StatsBookPage = copy(
        book = book.copy(
            totals = StatsTotals(0, 0, 0, null),
            sessions = 0,
            daysRead = 0,
            firstReadDay = null,
            lastReadDay = null,
            finishedDays = emptyList(),
            finished = false,
        ),
        reads = emptyList(),
        read = null,
        loaded = true,
    )
}

/**
 * Whether a book's page offers Read again: it is finished (not being read
 * again, which the status tells apart) and still in the library, as the
 * prototype offers it.
 */
internal fun StatsBook.canReadAgain(): Boolean = status == StatsBookStatus.Finished && !removed

/** A line with just the name, for a page opened before the model answers. */
internal fun namedBook(bookId: String, title: String, authors: String) = StatsBook(
    bookId = bookId,
    title = title,
    authors = authors,
    totals = StatsTotals(0, 0, 0, null),
    sessions = 0,
    daysRead = 0,
    firstReadDay = null,
    lastReadDay = null,
    finishedDays = emptyList(),
    finished = false,
    status = StatsBookStatus.Reading,
    removed = false,
)

/** A message shown once, over whatever screen is up; the App hosts it. */
data class StatsNotice(val id: Long, val messageId: String)

data class StatsUiState(
    val visible: Boolean = false,
    val tab: StatsTab = StatsTab.Overview,
    val span: StatsSpan = StatsSpan.Week,
    /** The shown period's first day; null while the current period is shown. */
    val anchor: String? = null,
    /** The drilled-from views, oldest first; Back leaves the newest. */
    val drill: List<StatsDrillLevel> = emptyList(),
    val overview: StatsOverview? = null,
    val metric: StatsMetric = StatsMetric.Time,
    /** The Calendar tab: its period choice, its measure, and the day it is asked around. */
    val calendarKind: StatsCalendarKind = StatsCalendarKind.Month,
    val calendarUnit: StatsCalendarUnit = StatsCalendarUnit.Time,
    /** The day the newest calendar request was made around; null until the model's today is known. */
    val calendarDay: String? = null,
    /** The newest calendar answer; the previous one stays while a new period loads. */
    val calendar: StatsCalendar? = null,
    /** The last period change's direction for its slide: +1 newer, -1 older, 0 settled. */
    val calendarStep: Int = 0,
    /** The open day sheet's day and its answer; the answer waits for the day it names. */
    val daySheet: String? = null,
    val day: StatsDay? = null,
    val dayGroup: StatsDayGroup = StatsDayGroup.Sessions,
    /** The years the jump sheet offers, newest first; null until its answer arrives. */
    val years: List<Int>? = null,
    val sheet: StatsSheet? = null,
    val bookFilter: StatsBookFilter = StatsBookFilter.All,
    val books: List<StatsBook>? = null,
    /** The Books tab's search text and sort order. */
    val bookQuery: String = "",
    val bookSort: StatsBookSort = StatsBookSort.TotalTime,
    /** The period whose books the Books tab shows, from Most read's See all; null: every book. */
    val bookScope: StatsScope? = null,
    /** Scrolls the Books tab to the top: See all, or leaving the scope. */
    val bookScrollToken: Long = 0,
    /** The open book's statistics page; null when the Books list or anything else is up. */
    val bookPage: StatsBookPage? = null,
    /** The book page's reading timeline and the day sheet it opens. */
    val bookCalendarKind: StatsCalendarKind = StatsCalendarKind.Month,
    val bookCalendarDay: String? = null,
    val bookCalendar: StatsCalendar? = null,
    val bookCalendarStep: Int = 0,
    val bookDaySheet: String? = null,
    val bookDay: StatsDay? = null,
    /** The book reset's confirmation and its wait. */
    val confirmBookReset: Boolean = false,
    val resettingBook: Boolean = false,
    /** The Read again confirmation; the App opens the reader when it is confirmed. */
    val confirmBookReread: Boolean = false,
    /** The saved goal, as the settings row and the editor's seed. */
    val goal: StatsGoal? = null,
    /** Whether listening counts toward a time goal; the goal editor's switch. */
    val countListening: Boolean = true,
    val goalDraft: GoalDraft? = null,
    val confirmReset: Boolean = false,
    /** A reset is in flight; the menu's row waits for it. */
    val resetting: Boolean = false,
    /** The overview or the list couldn't be loaded; asking again clears it. */
    val loadFailed: Boolean = false,
    /** Scroll the overview to the top: a new period or a drill. */
    val scrollToken: Long = 0,
    /** Where to put the overview list back after Back. */
    val restoreScroll: ScrollSpot? = null,
    val notice: StatsNotice? = null,
)

class StatsViewModel(
    private val core: VersoCore,
    /** [AudioPlayer.saves][app.versoreader.shared.core.AudioPlayer.saves]. */
    listened: Flow<String> = emptyFlow(),
    /** Null leaves what counts toward the goal as it is saved. */
    private val settings: SettingsStore? = null,
) : ViewModel() {
    private val _state = MutableStateFlow(StatsUiState())
    val state: StateFlow<StatsUiState> = _state.asStateFlow()

    // Cancel delivery to the old screen state even if its reply already left the bridge.
    private var overviewJob: Job? = null
    private var booksJob: Job? = null
    private var bookJob: Job? = null
    private var calendarJob: Job? = null
    private var dayJob: Job? = null
    private var nextNotice = 0L
    private var nextScroll = 0L

    /** The goal of the newest save still on its way; the next change compares with it, not with the saved one. */
    private var savingGoal: StatsGoal? = null

    init {
        // A change of what counts toward the goal changes every figure judged by it.
        settings?.let { store ->
            viewModelScope.launch {
                var seen: Boolean? = null
                store.goalCounting.collect { counting ->
                    _state.update { it.copy(countListening = counting) }
                    if (seen != null) returned()
                    seen = counting
                }
            }
        }
        // The settings row and the goal editor read the saved goal.
        viewModelScope.launch {
            core.stats.goal()?.let { goal -> _state.update { it.copy(goal = goal) } }
        }
        // A book opened over the screen (Open with) flushes its reading when it closes.
        viewModelScope.launch {
            var open = core.reader.value != null
            core.reader.collect { session ->
                val closed = open && session == null
                open = session != null
                if (closed && _state.value.visible) refresh()
            }
        }
        // Listening is saved at every pause and jump, and a close may tell of it twice.
        val saved = MergedRefresh(viewModelScope, ::returned)
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) { listened.collect { saved.request() } }
        val initial = core.stats.changes.value
        viewModelScope.launch {
            var seen = initial
            core.stats.changes.collect { change ->
                if (change == seen) return@collect
                if (change.resets != seen.resets) {
                    // Even a partial reset invalidates figures kept for reopening or Back.
                    overviewJob?.cancel()
                    booksJob?.cancel()
                    _state.update { state ->
                        state.copy(
                            overview = null,
                            books = null,
                            years = null,
                            drill = state.drill.map { it.copy(overview = null) },
                        )
                    }
                }
                seen = change
                returned()
            }
        }
    }

    /** Shows this week's Overview with fresh numbers: reading reaches the files only when the reader flushes. */
    fun open() {
        _state.update {
            it.copy(
                visible = true,
                tab = StatsTab.Overview,
                span = StatsSpan.Week,
                anchor = null,
                // The last visit's period would flash under this week's title.
                overview = it.overview.takeIf { _ -> it.span == StatsSpan.Week && it.anchor == null },
                scrollToken = it.scrollToken + 1,
                // The calendar starts at this month, whatever was shown last time.
                calendar = null,
                calendarDay = null,
                calendarKind = StatsCalendarKind.Month,
                calendarStep = 0,
                daySheet = null,
                day = null,
                dayGroup = StatsDayGroup.Sessions,
                years = null,
                // The Books tab starts unscoped and no book page stays open.
                bookScope = null,
                bookPage = null,
                bookCalendar = null,
                bookCalendarDay = null,
                bookCalendarStep = 0,
                bookDaySheet = null,
                bookDay = null,
                confirmBookReset = false,
                confirmBookReread = false,
            )
        }
        refresh()
    }

    fun close() {
        overviewJob?.cancel()
        booksJob?.cancel()
        bookJob?.cancel()
        calendarJob?.cancel()
        dayJob?.cancel()
        _state.update {
            it.copy(
                visible = false,
                bookPage = null,
                bookScope = null,
                bookCalendar = null,
                bookCalendarDay = null,
                bookCalendarStep = 0,
                bookDaySheet = null,
                bookDay = null,
                confirmBookReset = false,
                confirmBookReread = false,
                goalDraft = null,
                sheet = null,
                confirmReset = false,
                drill = emptyList(),
                restoreScroll = null,
                calendar = null,
                calendarDay = null,
                daySheet = null,
                day = null,
                years = null,
            )
        }
    }

    /** System Back and the header's arrow: leaves the book page, then one drill level, then the screen. */
    fun back() {
        if (_state.value.bookPage != null) return dismissBook()
        val level = _state.value.drill.lastOrNull() ?: return close()
        _state.update {
            it.copy(
                span = level.span,
                anchor = level.anchor,
                drill = it.drill.dropLast(1),
                overview = level.overview,
                restoreScroll = ScrollSpot(level.scrollIndex, level.scrollOffset, nextScroll++),
            )
        }
        requestOverview(level.span, level.anchor)
    }

    /** The app is in front again: today may be another day, and what is shown stays where it was. */
    fun returned() {
        val state = _state.value
        if (state.visible || state.bookPage != null) refresh()
    }

    /** Asks again for the shown figures: a saved goal or a reset changes them all. */
    fun refresh() {
        val state = _state.value
        requestOverview(state.span, state.anchor)
        requestBooks()
        // A missing list on the open sheet loads after the overview on the same lane.
        _state.update { if (it.sheet == StatsSheet.Years) it else it.copy(years = null) }
        // Only what has been shown is asked again; nothing is fetched for a closed tab.
        // The tab's calendar and day sheet share a lane with the book page's in the
        // worker, where a newer request supersedes an older one, so only one side is
        // asked: the page's while it is open, the tab's otherwise.
        if (state.bookPage != null) {
            state.bookCalendarDay?.let { requestBookCalendar(state.bookCalendarKind, it) }
            state.bookDaySheet?.let { requestBookDay(it) }
        } else {
            state.calendarDay?.let { requestCalendar(state.calendarKind, it) }
            state.daySheet?.let { requestDay(it) }
        }
        // The open book page refreshes with everything else.
        state.bookPage?.let { requestBookDetail(it.book.bookId) }
    }

    fun setTab(tab: StatsTab) {
        if (tab == _state.value.tab) return
        // A drill belongs to the tab it was made on; Back on Books leaves the screen.
        // A scope belongs to the period it was taken from, so a tab change drops it.
        _state.update { it.copy(tab = tab, drill = emptyList(), bookScope = null) }
        ensureCalendar()
    }

    fun setSpan(span: StatsSpan) {
        if (span == _state.value.span && _state.value.anchor == null) return
        _state.update { it.copy(span = span, anchor = null, drill = emptyList(), scrollToken = it.scrollToken + 1) }
        requestOverview(span, null)
    }

    fun older() {
        val state = _state.value
        val overview = state.overview ?: return
        if (!overview.hasOlder) return
        val anchor = CivilDay.parse(overview.firstDay)?.plusDays(-1)?.toString() ?: return
        _state.update { it.copy(anchor = anchor, scrollToken = it.scrollToken + 1) }
        requestOverview(state.span, anchor)
    }

    fun newer() {
        val state = _state.value
        val overview = state.overview ?: return
        if (!overview.hasNewer) return
        val anchor = CivilDay.parse(overview.lastDay)?.plusDays(1)?.toString() ?: return
        _state.update { it.copy(anchor = anchor, scrollToken = it.scrollToken + 1) }
        requestOverview(state.span, anchor)
    }

    /**
     * A chart bar: a week's bar opens its day's sheet, a longer period drills
     * one span in (a year into its month, a month into its week).
     */
    fun drill(bar: StatsBar, scrollIndex: Int, scrollOffset: Int) {
        val state = _state.value
        val overview = state.overview ?: return
        if (state.span == StatsSpan.Week) {
            openDay(bar.firstDay)
            return
        }
        val next = when (state.span) {
            StatsSpan.AllTime -> StatsSpan.Year
            StatsSpan.Year -> StatsSpan.Month
            StatsSpan.Month -> StatsSpan.Week
            StatsSpan.Week -> return
        }
        val level = StatsDrillLevel(
            span = state.span,
            anchor = state.anchor ?: overview.firstDay,
            scrollIndex = scrollIndex,
            scrollOffset = scrollOffset,
            overview = overview,
        )
        _state.update {
            it.copy(span = next, anchor = bar.firstDay, drill = it.drill + level, scrollToken = it.scrollToken + 1)
        }
        requestOverview(next, bar.firstDay)
    }

    fun setMetric(metric: StatsMetric) {
        _state.update { it.copy(metric = metric) }
    }

    // ---- The Calendar tab ----

    /** Picks the month or year view; the shown period stays, redrawn as the other kind. */
    fun setCalendarKind(kind: StatsCalendarKind) {
        val state = _state.value
        if (kind == state.calendarKind) return
        _state.update { it.copy(calendarKind = kind, calendarStep = 0) }
        state.calendarDay?.let { requestCalendar(kind, it) }
    }

    /** Picks minutes or pages; the figures are already in the answer. */
    fun setCalendarUnit(unit: StatsCalendarUnit) {
        _state.update { it.copy(calendarUnit = unit) }
    }

    /**
     * Steps the calendar one month or year; [forward] is newer. The answer's
     * own edges stop it, and the requested day moves on each step so a quick
     * run of swipes keeps stepping while older answers are dropped.
     */
    fun stepCalendar(forward: Boolean) {
        val state = _state.value
        val day = state.calendarDay?.let(CivilDay::parse) ?: return
        if (forward && state.calendar?.hasNewer == false) return
        if (!forward && state.calendar?.hasOlder == false) return
        val target = (if (forward) day.nextPeriod(state.calendarKind) else day.previousPeriod(state.calendarKind)).toString()
        // The shown answer lags behind a quick run, so its edge alone can't stop one at today.
        if (forward && state.overview?.todayDay?.let { target > it } == true) return
        _state.update { it.copy(calendarDay = target, calendarStep = if (forward) 1 else -1) }
        requestCalendar(state.calendarKind, target)
    }

    /** Opens a month from the year heatmap, as tapping one does in the prototype. */
    fun openMonth(day: String) {
        if (CivilDay.parse(day) == null) return
        _state.update { it.copy(calendarKind = StatsCalendarKind.Month, calendarDay = day, calendarStep = 0) }
        requestCalendar(StatsCalendarKind.Month, day)
    }

    /** Opens the jump-to-year sheet; its years come from the one AllTime overview answer. */
    fun openYears() {
        _state.update { it.copy(sheet = StatsSheet.Years) }
        // An in-flight overview will also load the years. Replacing it could leave the tab empty.
        if (_state.value.years == null && overviewJob?.isActive != true) {
            requestOverview(StatsSpan.AllTime, null)
        }
    }

    private fun showYears(overview: StatsOverview) {
        val first = CivilDay.parse(overview.firstDay)?.year
        val last = CivilDay.parse(overview.todayDay)?.year
        if (first != null && last != null && last >= first) {
            _state.update { it.copy(years = (last downTo first).toList()) }
        }
    }

    /** Jumps to a year keeping the shown month, as the prototype's year rows do. */
    fun jumpToYear(year: Int) {
        val state = _state.value
        // The open book page's timeline has its own shown period.
        if (state.bookPage != null) {
            val day = state.bookCalendarDay?.let(CivilDay::parse) ?: return
            val target = CivilDay(year, day.month, 1).toString().let { minOf(it, state.overview?.todayDay ?: it) }
            val step = year.compareTo(day.year).coerceIn(-1, 1)
            _state.update { it.copy(sheet = null, bookCalendarDay = target, bookCalendarStep = step) }
            requestBookCalendar(state.bookCalendarKind, target)
            return
        }
        val day = state.calendarDay?.let(CivilDay::parse) ?: return
        // This year may not have reached the shown month yet.
        val target = CivilDay(year, day.month, 1).toString().let { minOf(it, state.overview?.todayDay ?: it) }
        val step = year.compareTo(day.year).coerceIn(-1, 1)
        _state.update { it.copy(sheet = null, calendarDay = target, calendarStep = step) }
        requestCalendar(state.calendarKind, target)
    }

    /** The calendar's first request waits for the model's today, which the overview answer carries. */
    private fun ensureCalendar() {
        val state = _state.value
        if (state.tab != StatsTab.Calendar || state.calendar != null || state.calendarDay != null) return
        val today = state.overview?.todayDay ?: return
        _state.update { it.copy(calendarDay = today) }
        requestCalendar(state.calendarKind, today)
    }

    private fun requestCalendar(kind: StatsCalendarKind, day: String, bookId: String? = null) {
        calendarJob?.cancel()
        calendarJob = viewModelScope.launch {
            val result = core.stats.calendar(kind, day, bookId) ?: return@launch loadFailed()
            _state.update { state ->
                when (bookId) {
                    null -> state.copy(calendar = result, loadFailed = false)
                    state.bookPage?.book?.bookId -> state.copy(bookCalendar = result, loadFailed = false)
                    else -> state
                }
            }
        }
    }

    // ---- A day's sheet ----

    /** Opens a day's sheet; its answer is asked for afresh, the same day's kept meanwhile. */
    fun openDay(day: String) {
        if (CivilDay.parse(day) == null) return
        _state.update { it.copy(daySheet = day, day = it.day?.takeIf { shown -> shown.day == day }) }
        requestDay(day)
    }

    fun dismissDay() {
        _state.update { it.copy(daySheet = null) }
    }

    /** Opens a day of the open book's timeline; the sheet shows that book's sessions. */
    fun openBookDay(day: String) {
        if (CivilDay.parse(day) == null) return
        _state.update { it.copy(bookDaySheet = day, bookDay = it.bookDay?.takeIf { shown -> shown.day == day }) }
        requestBookDay(day)
    }

    fun dismissBookDay() {
        _state.update { it.copy(bookDaySheet = null) }
    }

    fun setDayGroup(group: StatsDayGroup) {
        _state.update { it.copy(dayGroup = group) }
    }

    private fun requestDay(day: String, bookId: String? = null) {
        dayJob?.cancel()
        dayJob = viewModelScope.launch {
            val result = core.stats.day(day, bookId) ?: return@launch loadFailed()
            _state.update { state ->
                when (bookId) {
                    null -> state.copy(day = result, loadFailed = false)
                    state.bookPage?.book?.bookId -> state.copy(bookDay = result, loadFailed = false)
                    else -> state
                }
            }
        }
    }

    private fun requestBookDay(day: String) {
        val bookId = _state.value.bookPage?.book?.bookId ?: return
        requestDay(day, bookId)
    }

    fun openMenu() = _state.update { it.copy(sheet = StatsSheet.Menu) }

    fun openInfo() = _state.update { it.copy(sheet = StatsSheet.Info) }

    /** The Books tab's sort choices, in their sheet. */
    fun openSort() = _state.update { it.copy(sheet = StatsSheet.Sort) }

    fun dismissSheet() = _state.update { it.copy(sheet = null) }

    // ---- The Books tab ----

    fun setBookFilter(filter: StatsBookFilter) {
        if (filter == _state.value.bookFilter) return
        // The chip filters the loaded list; the model is not asked again.
        _state.update { it.copy(bookFilter = filter) }
    }

    fun setBookQuery(text: String) {
        _state.update { it.copy(bookQuery = text) }
    }

    fun setBookSort(sort: StatsBookSort) {
        _state.update { it.copy(bookSort = sort, sheet = null) }
    }

    /** Most read's See all: the shown period's books, on the Books tab. */
    fun seeAllBooks() {
        val overview = _state.value.overview ?: return
        _state.update {
            it.copy(
                tab = StatsTab.Books,
                drill = emptyList(),
                bookScope = overview.scope(),
                // A search or a chip left from before would hide some of them.
                bookQuery = "",
                bookFilter = StatsBookFilter.All,
                bookScrollToken = it.bookScrollToken + 1,
            )
        }
    }

    /** Leaves the period scope; the whole history's books show again. */
    fun clearBookScope() {
        if (_state.value.bookScope == null) return
        _state.update { it.copy(bookScope = null, bookScrollToken = it.bookScrollToken + 1) }
    }

    // ---- A book's statistics page ----

    /**
     * Opens a book's statistics page from a row. The row's line names the
     * book at once; the figures wait for the model's own line, which covers
     * every read (a row's may cover only the shown period).
     */
    fun showBook(book: StatsBook) {
        if (_state.value.bookPage?.book?.bookId == book.bookId) return
        openBookPage(book)
    }

    /**
     * The same page for a row that knows only the book's id (a day's
     * sessions or its by-book list); [title] names it while the line loads.
     */
    fun showBookById(bookId: String, title: String = "", authors: String = "") {
        if (bookId.isEmpty()) return
        if (_state.value.bookPage?.book?.bookId == bookId) return
        openBookPage(namedBook(bookId, title, authors))
    }

    private fun openBookPage(book: StatsBook) {
        _state.update {
            it.copy(
                bookPage = StatsBookPage(book = book),
                // The timeline starts over at this book's last reading.
                bookCalendar = null,
                bookCalendarDay = null,
                bookCalendarKind = StatsCalendarKind.Month,
                bookCalendarStep = 0,
                bookDaySheet = null,
                bookDay = null,
                confirmBookReset = false,
                confirmBookReread = false,
                loadFailed = false,
            )
        }
        // The timeline needs the model's today for its outline and future days,
        // and the years sheet to clamp a jump. An overview kept from an earlier
        // visit may be from another day.
        requestOverview(_state.value.span, _state.value.anchor)
        requestBookDetail(book.bookId)
        ensureBookCalendar()
    }

    /**
     * Back from the page: the screen it came from is shown again, its
     * calendar and day sheet asked for afresh. The page's own requests
     * superseded theirs on the shared lanes, and its reset changed them.
     */
    fun dismissBook() {
        bookJob?.cancel()
        val shown = _state.value
        _state.update {
            it.copy(
                bookPage = null,
                bookCalendar = null,
                bookCalendarDay = null,
                bookCalendarStep = 0,
                bookDaySheet = null,
                bookDay = null,
                confirmBookReset = false,
                confirmBookReread = false,
            )
        }
        shown.calendarDay?.let { requestCalendar(shown.calendarKind, it) }
        shown.daySheet?.let { requestDay(it) }
    }

    /** Picks All reads (null) or one of the reads; the figures follow it. */
    fun setBookRead(index: Int?) {
        val page = _state.value.bookPage ?: return
        if (page.read == index) return
        _state.update { it.copy(bookPage = page.copy(read = index)) }
    }

    private fun requestBookDetail(bookId: String) {
        bookJob?.cancel()
        bookJob = viewModelScope.launch {
            val result = core.stats.book(bookId)
            if (result == null) {
                loadFailed()
                notice("stats-load-failed")
                return@launch
            }
            val detail = result.detail
            _state.update { state ->
                val page = state.bookPage?.takeIf { it.book.bookId == bookId } ?: return@update state
                val updated = if (detail == null) page.withoutReading() else page.copy(
                    book = detail.book,
                    reads = detail.reads,
                    read = page.read?.takeIf { index -> detail.reads.any { it.index == index } },
                    loaded = true,
                )
                state.copy(bookPage = updated)
            }
            ensureBookCalendar()
        }
    }

    /** The book's timeline's first request waits for the model's line to name a day. */
    private fun ensureBookCalendar() {
        val state = _state.value
        val page = state.bookPage ?: return
        if (!page.loaded || state.bookCalendar != null || state.bookCalendarDay != null) return
        val day = page.book.lastReadDay ?: page.book.finishedDays.lastOrNull() ?: return
        _state.update { it.copy(bookCalendarDay = day) }
        requestBookCalendar(state.bookCalendarKind, day)
    }

    private fun requestBookCalendar(kind: StatsCalendarKind, day: String) {
        val bookId = _state.value.bookPage?.book?.bookId ?: return
        requestCalendar(kind, day, bookId)
    }

    /** The book timeline's Month/Year choice, redrawn around the same day. */
    fun setBookCalendarKind(kind: StatsCalendarKind) {
        val state = _state.value
        if (kind == state.bookCalendarKind) return
        _state.update { it.copy(bookCalendarKind = kind, bookCalendarStep = 0) }
        state.bookCalendarDay?.let { requestBookCalendar(kind, it) }
    }

    /**
     * Steps the book timeline one month or year; [forward] is newer. The
     * answer's own edges stop it, as on the Calendar tab.
     */
    fun stepBookCalendar(forward: Boolean) {
        val state = _state.value
        val day = state.bookCalendarDay?.let(CivilDay::parse) ?: return
        if (forward && state.bookCalendar?.hasNewer == false) return
        if (!forward && state.bookCalendar?.hasOlder == false) return
        val target =
            (if (forward) day.nextPeriod(state.bookCalendarKind) else day.previousPeriod(state.bookCalendarKind))
                .toString()
        if (forward && state.overview?.todayDay?.let { target > it } == true) return
        _state.update { it.copy(bookCalendarDay = target, bookCalendarStep = if (forward) 1 else -1) }
        requestBookCalendar(state.bookCalendarKind, target)
    }

    /** Opens a month of the book timeline's year heatmap. */
    fun openBookMonth(day: String) {
        if (CivilDay.parse(day) == null) return
        _state.update { it.copy(bookCalendarKind = StatsCalendarKind.Month, bookCalendarDay = day, bookCalendarStep = 0) }
        requestBookCalendar(StatsCalendarKind.Month, day)
    }

    // ---- A book's reset ----

    fun askBookReset() {
        if (_state.value.resettingBook) return
        _state.update { it.copy(confirmBookReset = true) }
    }

    fun dismissBookReset() = _state.update { it.copy(confirmBookReset = false) }

    /** Read again: the confirmation; confirming opens the reader, which only the App can do. */
    fun askBookReread() {
        if (_state.value.confirmBookReread) return
        _state.update { it.copy(confirmBookReread = true) }
    }

    fun dismissBookReread() = _state.update { it.copy(confirmBookReread = false) }

    /** Resets the open book's reading; finished dates and the goal stay. */
    fun confirmBookReset() {
        val page = _state.value.bookPage ?: return
        if (_state.value.resettingBook) return
        _state.update { it.copy(confirmBookReset = false, resettingBook = true) }
        reset(page.book.bookId)
    }

    /** Opens the shared goal editor, seeded from the saved goal. */
    fun editGoal() {
        val state = _state.value
        val known = state.goal ?: state.overview?.goal
        if (known != null) {
            _state.update { it.copy(sheet = null, goalDraft = GoalDraft.of(known)) }
            return
        }
        viewModelScope.launch {
            val loaded = core.stats.goal() ?: return@launch
            _state.update { it.copy(goal = loaded, sheet = null, goalDraft = GoalDraft.of(loaded)) }
        }
    }

    /** Picks a kind; every change saves at once, as the prototype and the Kindle do. */
    fun setGoalChoice(choice: StatsGoalChoice) {
        val draft = _state.value.goalDraft ?: return
        val next = when (choice) {
            StatsGoalChoice.Off -> draft.copy(choice = choice)
            StatsGoalChoice.Time -> draft.copy(choice = choice, kind = StatsGoalKind.Time)
            StatsGoalChoice.Pages -> draft.copy(choice = choice, kind = StatsGoalKind.Pages)
        }
        if (next == draft) return
        _state.update { it.copy(goalDraft = next) }
        saveGoal(next)
    }

    fun stepGoal(up: Boolean) {
        val draft = _state.value.goalDraft ?: return
        if (draft.choice == StatsGoalChoice.Off) return
        val min = if (draft.kind == StatsGoalKind.Time) MIN_GOAL_MINUTES else MIN_GOAL_PAGES
        val value = steppedGoal(draft.kind, draft.value, up).coerceIn(min, draft.max)
        val next = if (draft.kind == StatsGoalKind.Time) draft.copy(minutes = value) else draft.copy(pages = value)
        if (next == draft) return
        _state.update { it.copy(goalDraft = next) }
        saveGoal(next)
    }

    fun setCountListening(value: Boolean) {
        val store = settings ?: return
        viewModelScope.launch { store.edit { it.copy(countListeningInGoal = value) } }
    }

    fun dismissGoal() {
        _state.update { it.copy(goalDraft = null) }
    }

    fun askReset() {
        if (_state.value.resetting) return
        _state.update { it.copy(sheet = null, confirmReset = true) }
    }

    fun dismissReset() = _state.update { it.copy(confirmReset = false) }

    /**
     * Resets every book's reading. A live reader flushes first: the reset
     * reads the files, and an open session reaches them only at a flush.
     */
    fun confirmReset() {
        if (_state.value.resetting) return
        _state.update { it.copy(confirmReset = false, resetting = true) }
        reset(null)
    }

    private fun reset(bookId: String?) {
        viewModelScope.launch {
            val reader = core.reader.value
            val failed = reader != null && !reader.background() && core.reader.value === reader
            val saved = !failed && core.stats.reset(bookId) == StatsReset.Saved
            _state.update {
                if (bookId == null) it.copy(resetting = false) else it.copy(resettingBook = false)
            }
            notice(if (saved) "stats-reset-done" else "stats-reset-error")
        }
    }

    fun noticeShown(id: Long) {
        _state.update { if (it.notice?.id == id) it.copy(notice = null) else it }
    }

    private fun saveGoal(draft: GoalDraft) {
        val goal = draft.toGoal()
        if (goal == (savingGoal ?: _state.value.goal)) return
        savingGoal = goal
        viewModelScope.launch {
            val saved = core.stats.setGoal(goal)
            val newest = savingGoal === goal
            if (newest) savingGoal = null
            if (saved == null) {
                // Tell, and put the editor back on what is actually saved.
                if (newest) {
                    _state.update { state ->
                        state.copy(goalDraft = state.goalDraft?.let { state.goal?.let { GoalDraft.of(it) } })
                    }
                }
                notice("stats-goal-save-error")
            } else {
                _state.update { it.copy(goal = saved) }
            }
        }
    }

    private fun loadFailed() = _state.update { it.copy(loadFailed = true) }

    private fun notice(messageId: String) {
        _state.update { it.copy(notice = StatsNotice(nextNotice++, messageId)) }
    }

    private fun requestOverview(span: StatsSpan, anchor: String?) {
        overviewJob?.cancel()
        overviewJob = viewModelScope.launch {
            val overview = if (anchor == null) core.stats.overview(span, 0) else core.stats.overviewOf(span, anchor)
            if (overview == null) loadFailed() else if (overview.span == _state.value.span) showOverview(overview)
            val state = _state.value
            if (state.sheet == StatsSheet.Years && state.years == null) {
                val history = if (span == StatsSpan.AllTime) overview else core.stats.overview(StatsSpan.AllTime, 0)
                if (history == null) loadFailed() else showYears(history)
            }
        }
    }

    private fun showOverview(overview: StatsOverview) {
        _state.update {
            it.copy(
                overview = overview,
                bookScope = it.bookScope?.let { _ -> overview.scope() },
                loadFailed = false,
            )
        }
        ensureCalendar()
    }

    private fun requestBooks() {
        booksJob?.cancel()
        booksJob = viewModelScope.launch {
            val books = core.stats.books() ?: return@launch loadFailed()
            _state.update { it.copy(books = books, loadFailed = false) }
        }
    }
}
