package app.versoreader.shared.core

import kotlinx.coroutines.flow.StateFlow

/** Queries return null on failure or supersession. Only the newest of each kind waits. */
interface Stats {
    val changes: StateFlow<StatsChanges>

    suspend fun overview(span: StatsSpan, periodsBack: Int): StatsOverview?
    suspend fun overviewOf(span: StatsSpan, day: String): StatsOverview?
    suspend fun books(): List<StatsBook>?
    suspend fun book(bookId: String): StatsBookResult?
    suspend fun calendar(kind: StatsCalendarKind, day: String, bookId: String?): StatsCalendar?
    suspend fun day(day: String, bookId: String?): StatsDay?
    suspend fun thisRead(bookId: String): StatsRead?
    suspend fun home(): StatsHome?
    suspend fun goal(): StatsGoal?
    suspend fun setGoal(goal: StatsGoal): StatsGoal?

    /** Null means refused. Every accepted reset completes independently. */
    suspend fun reset(bookId: String?): StatsReset?
}

/** A successful lookup can find no reading or finish for the book. */
data class StatsBookResult(val detail: StatsBookDetail?)

enum class StatsReset { Saved, Failed, Lost }

/** Invalidate even on a lost or failed reset, which may have changed some files. */
data class StatsChanges(val revision: Long = 0, val resets: Long = 0, val lastBook: String? = null) {
    fun afterReset(bookId: String?) = StatsChanges(revision + 1, resets + 1, bookId)
    fun afterGoal() = copy(revision = revision + 1)
}

/** How long an overview period runs. */
enum class StatsSpan { Week, Month, Year, AllTime }

/** What the daily goal counts. */
enum class StatsGoalKind { Time, Pages }

/** The Books tab's status chips; the whole list is loaded once and filtered in Kotlin. */
enum class StatsBookFilter { All, Reading, Finished, Rereading }

/** How a book is going, from its reading state; the row and page status line. */
enum class StatsBookStatus {
    /** Opened, not finished and not did-not-finish; or finished and read again. */
    Reading,
    Finished,
    Rereading,
    DidNotFinish,
}

/** The longest daily goal, as the core caps it: 8 hours, or 1000 pages. */
const val MAX_GOAL_MINUTES = 8 * 60
const val MAX_GOAL_PAGES = 1000

/** The daily goal: both values are kept, [kind] says which counts, and a counting value of 0 means no goal. */
data class StatsGoal(val kind: StatsGoalKind, val minutes: Int, val pages: Int) {
    /** The value of the kind that counts. */
    val target: Int get() = if (kind == StatsGoalKind.Time) minutes else pages
}

/** What was read and listened to, summed. */
data class StatsTotals(
    val secs: Long,
    /** The minutes every view shows: [secs] rounded to the nearest minute. */
    val minutes: Long,
    val pages: Long,
    /** Words a minute; null until there is enough to tell. */
    val wordsPerMin: Int?,
    /** Listening, apart from [secs]: the other fields are reading's. */
    val listeningSecs: Long = 0,
    /** [listeningSecs] rounded as [minutes] is. */
    val listeningMinutes: Long = 0,
)

/** One bar of the chart: a day, a calendar week, a month or a year. Days are `YYYY-MM-DD`. */
data class StatsBar(val firstDay: String, val lastDay: String, val totals: StatsTotals, val sessions: Int)

/** Reading habits over a period and the records of the whole history. */
data class StatsHabits(
    val sessions: Int,
    /** The average time of a session in the period; 0 with no sessions. */
    val averageSessionSecs: Long,
    val longestSessionSecs: Long,
    /**
     * Seconds by when the session started, on the clock it was read on:
     * morning (06:00–12:00), afternoon (12:00–18:00), evening (18:00–22:00)
     * and night (22:00–06:00).
     */
    val morningSecs: Long,
    val afternoonSecs: Long,
    val eveningSecs: Long,
    val nightSecs: Long,
    /** Monday to Sunday. */
    val weekdaySecs: List<Long>,
    /** The most-read day of the whole history, by time. */
    val bestDay: String?,
    val bestDaySecs: Long,
    /** The most-read month, as its first day. */
    val bestMonth: String?,
    val bestMonthSecs: Long,
    val bestYear: Int?,
    val bestYearSecs: Long,
)

/** A period's summary, its chart, the streaks and today. Days are `YYYY-MM-DD` local days. */
data class StatsOverview(
    val span: StatsSpan,
    val firstDay: String,
    val lastDay: String,
    val hasOlder: Boolean,
    val hasNewer: Boolean,
    val totals: StatsTotals,
    val daysRead: Int,
    val booksFinished: Int,
    /** The average time on a day read, not on every day of the period. */
    val secsPerReadingDay: Long,
    val bars: List<StatsBar>,
    /** The previous period's totals, clipped while the shown one is running to as many days as that has run. */
    val previous: StatsTotals,
    /** Sessions in the previous period, as clipped. */
    val previousSessions: Int,
    /** The previous period lies fully inside recorded history, so a comparison is like for like. */
    val previousCovered: Boolean,
    val habits: StatsHabits,
    val currentStreak: Int,
    val longestStreak: Int,
    /** The current week's totals, as Home's card shows them. */
    val week: StatsTotals,
    /** Days read in the current week. */
    val weekDaysRead: Int,
    val today: StatsTotals,
    /** Today as a local day; a period whose last day is after it is still running. */
    val todayDay: String,
    val goal: StatsGoal,
    /** Today's amount toward the goal, in its measure: a time goal counts listening too unless the setting says otherwise. */
    val goalDone: Long,
    val goalMetToday: Boolean,
    /** Nothing read, listened to or finished yet. */
    val empty: Boolean,
    /** Books read or listened to in the period, most time first, as Most read and See all show them. */
    val books: List<StatsBook>,
    /** Listening is all that was ever recorded: no reading session. */
    val listenOnly: Boolean = false,
)

/** Reading for Home's weekly card: the current Monday-first week and today. */
data class StatsHome(
    val goal: StatsGoal,
    /** Today's amount toward the goal, as [StatsOverview.goalDone]. */
    val goalDone: Long,
    val goalMetToday: Boolean,
    /** 0 for Monday through 6 for Sunday. */
    val todayIndex: Int,
    val today: StatsTotals,
    /** The current Monday-to-Sunday week's totals. */
    val week: StatsTotals,
    val daysRead: Int,
    /** Monday through Sunday, one total for each day. */
    val days: List<StatsTotals>,
    /** Any reading session has been recorded. */
    val hasReading: Boolean,
    /** As [StatsOverview.listenOnly]. */
    val listenOnly: Boolean = false,
)

/** One book's reading. */
data class StatsBook(
    val bookId: String,
    /** Empty when no record names the book. */
    val title: String,
    val authors: String,
    val totals: StatsTotals,
    val sessions: Int,
    val daysRead: Int,
    val firstReadDay: String?,
    val lastReadDay: String?,
    /** Oldest first; empty when it was finished on a day nobody knows. */
    val finishedDays: List<String>,
    val finished: Boolean,
    /** The reading state's status, or the finish record's when the state is gone. */
    val status: StatsBookStatus,
    /** No reading state on disk: the book was deleted from the library, its figures stay. */
    val removed: Boolean,
)

/** One reading of a book: its sessions between finishes, or after the last one. */
data class StatsRead(
    /** 1-based, oldest first. */
    val index: Int,
    /** The first and last day read or listened to in it; null without any. */
    val firstDay: String?,
    val lastDay: String?,
    /** The day it was finished; null while it hasn't ended, or when it ended on a day nobody recorded. */
    val finishDay: String?,
    /** A finish ended this read. */
    val ended: Boolean,
    val totals: StatsTotals,
    val sessions: Int,
    val daysRead: Int,
    /** The longest single session in it; 0 with no sessions. */
    val longestSessionSecs: Long,
)

/** One book's line and its reads, oldest first; the last read is the current one while it has sessions. */
data class StatsBookDetail(val book: StatsBook, val reads: List<StatsRead>)

/** A calendar period: a month or a whole year. */
enum class StatsCalendarKind { Month, Year }

/** One day of a calendar with what it read. */
data class StatsCalendarDay(
    /** `YYYY-MM-DD` local day. */
    val day: String,
    /** 0 for Monday through 6 for Sunday. */
    val weekday: Int,
    val totals: StatsTotals,
    /** 0 (not read) to 3, by the daily goal. */
    val shade: Int,
    /** The day met the goal in its measure; false with no goal. */
    val goalMet: Boolean,
)

/** A month or a year of reading, ready to draw. */
data class StatsCalendar(
    val kind: StatsCalendarKind,
    val firstDay: String,
    val lastDay: String,
    val hasOlder: Boolean,
    val hasNewer: Boolean,
    /** Empty cells before the period's first day, for a month grid; a year's days carry their own weekday. */
    val lead: Int,
    val days: List<StatsCalendarDay>,
    /** Books read in the period, most time first. */
    val books: List<StatsBook>,
    /** The book this is a timeline of, when it is one. */
    val bookId: String?,
)

/** One session on a day, with the clock where it was read. */
data class StatsSession(
    val bookId: String,
    /** Empty when no record names the book. */
    val title: String,
    /** `09:05`, in the offset it was read in. */
    val start: String,
    val end: String,
    val totals: StatsTotals,
)

/** A book's reading on one day, summed across its sessions. */
data class StatsDayBook(
    val bookId: String,
    /** Empty when no record names the book. */
    val title: String,
    val totals: StatsTotals,
    val sessions: Int,
    /** The single session's times when [sessions] is 1. */
    val start: String?,
    val end: String?,
)

/** What one book was listened to on one day; [totals] hold listening only. */
data class StatsListened(val bookId: String, val title: String, val totals: StatsTotals)

/** What one day read and listened to. */
data class StatsDay(
    val day: String,
    val totals: StatsTotals,
    /** Newest first. */
    val sessions: List<StatsSession>,
    /** The same sessions summed by book, most time first. */
    val books: List<StatsDayBook>,
    /** The book this day is shown for, when it is one. */
    val bookId: String?,
    /** Most first; their sum is in [totals]. */
    val listened: List<StatsListened> = emptyList(),
)
