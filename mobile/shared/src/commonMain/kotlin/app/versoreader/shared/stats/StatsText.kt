package app.versoreader.shared.stats

import app.versoreader.shared.core.StatsBar
import app.versoreader.shared.core.StatsBook
import app.versoreader.shared.core.StatsBookFilter
import app.versoreader.shared.core.StatsBookStatus
import app.versoreader.shared.core.StatsCalendar
import app.versoreader.shared.core.StatsCalendarDay
import app.versoreader.shared.core.StatsCalendarKind
import app.versoreader.shared.core.StatsDay
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.StatsOverview
import app.versoreader.shared.core.StatsRead
import app.versoreader.shared.core.StatsSpan
import app.versoreader.shared.core.StatsTotals
import app.versoreader.shared.core.Strings
import kotlin.math.abs
import kotlin.math.roundToInt

/** What the chart and its figure count: the goal's two kinds, or whole sessions. */
enum class StatsMetric { Time, Pages, Sessions }

/** The chip's text: Time, Pages or Sessions. */
internal val StatsMetric.labelId: String
    get() = when (this) {
        StatsMetric.Time -> "stats-goal-kind-time"
        StatsMetric.Pages -> "stats-goal-kind-pages"
        StatsMetric.Sessions -> "stats-sessions-label"
    }

/** Whether any time was read or listened. */
internal val StatsTotals.hasTime: Boolean get() = secs > 0 || listeningSecs > 0

/** Minutes read and listened together: rounded once, as the core does. */
internal val StatsTotals.countedMinutes: Long get() = (secs + listeningSecs + 30) / 60

/** The part of [countedMinutes] on top of the reading. */
internal val StatsTotals.countedListening: Long get() = countedMinutes - minutes

/** The chart figure of one total, in the metric's measure. Time is reading and listening together. */
internal fun StatsTotals.amount(metric: StatsMetric): Long = when (metric) {
    StatsMetric.Time -> countedMinutes
    StatsMetric.Pages -> pages
    StatsMetric.Sessions -> 0
}

/** A bar's height and the number over it, in the metric's measure. */
internal fun StatsBar.amount(metric: StatsMetric): Long = when (metric) {
    StatsMetric.Sessions -> sessions.toLong()
    else -> totals.amount(metric)
}

/**
 * The goal a line is drawn for: on a week charted in the goal's own measure. Under a time goal that
 * leaves listening out, only a bar's reading part counts toward it.
 */
internal fun StatsOverview.goalLine(metric: StatsMetric): Long? {
    val measured = (goal.kind == StatsGoalKind.Time && metric == StatsMetric.Time) ||
        (goal.kind == StatsGoalKind.Pages && metric == StatsMetric.Pages)
    return goal.target.toLong().takeIf { span == StatsSpan.Week && measured && it > 0 }
}

/** The part of a bar stacked as listening; 0 for someone who only listens, whose bars are nothing else. */
internal fun StatsOverview.barListening(bar: StatsBar, metric: StatsMetric): Long =
    if (metric == StatsMetric.Time && !listenOnly) bar.totals.countedListening else 0

/** The chart's full height: the tallest bar or the goal line, at least 1. */
internal fun StatsOverview.chartPeak(metric: StatsMetric): Long =
    maxOf(1L, goalLine(metric) ?: 0L, bars.maxOfOrNull { it.amount(metric) } ?: 0L)

/** What a bar says to a screen reader: its day and figure, taken apart where listening is stacked in it. */
internal fun Strings.barDescription(overview: StatsOverview, bar: StatsBar, metric: StatsMetric): String {
    val total = amountText(metric, bar.amount(metric))
    val listening = overview.barListening(bar, metric)
    val figure = if (listening == 0L) {
        total
    } else {
        fmt(
            "stats-bar-counted",
            mapOf("total" to total, "reading" to duration(bar.totals.minutes), "listening" to duration(listening)),
        )
    }
    return "${date(bar.firstDay)} · $figure"
}

/** The period's figure in the metric's measure; sessions come from its habit count. */
internal fun StatsOverview.amount(metric: StatsMetric): Long = when (metric) {
    StatsMetric.Sessions -> habits.sessions.toLong()
    else -> totals.amount(metric)
}

/** A measure's amount as its figure text: a duration, pages or sessions. */
internal fun Strings.amountText(metric: StatsMetric, amount: Long): String = when (metric) {
    StatsMetric.Time -> duration(amount)
    StatsMetric.Pages -> count("stats-pages", amount)
    StatsMetric.Sessions -> count("stats-sessions", amount)
}

/** A local day, parsed from the `YYYY-MM-DD` text that crosses the bridge. */
internal data class CivilDay(val year: Int, val month: Int, val day: Int) {
    /** Days since 1970-01-01, for stepping a day at a time. */
    val epochDay: Long
        get() {
            val y = if (month <= 2) year - 1 else year
            val era = y.floorDiv(400)
            val yoe = y - era * 400
            val mp = (month + 9) % 12
            val doy = (153 * mp + 2) / 5 + day - 1
            val doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
            return era * 146097L + doe - 719468L
        }

    /** 1 for Monday to 7 for Sunday. */
    val weekday: Int
        get() = (epochDay + 3).mod(7) + 1

    fun plusDays(days: Long): CivilDay = fromEpochDay(epochDay + days)

    override fun toString(): String = "${year.toString().padStart(4, '0')}-${month.toString().padStart(2, '0')}-${day.toString().padStart(2, '0')}"

    companion object {
        fun parse(text: String): CivilDay? {
            val parts = text.split('-')
            if (parts.size != 3) return null
            val year = parts[0].toIntOrNull() ?: return null
            val month = parts[1].toIntOrNull()?.takeIf { it in 1..12 } ?: return null
            val day = parts[2].toIntOrNull()?.takeIf { it in 1..31 } ?: return null
            return CivilDay(year, month, day)
        }

        fun fromEpochDay(days: Long): CivilDay {
            val z = days + 719468
            val era = z.floorDiv(146097)
            val doe = z - era * 146097
            val yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365
            val y = yoe + era * 400
            val doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
            val mp = (5 * doy + 2) / 153
            val d = doy - (153 * mp + 2) / 5 + 1
            val m = if (mp < 10) mp + 3 else mp - 9
            return CivilDay((if (m <= 2) y + 1 else y).toInt(), m.toInt(), d.toInt())
        }
    }
}

/** Minutes as "25 min", "2 h" or "2 h 5 min". */
internal fun Strings.duration(minutes: Long): String {
    val hours = minutes / 60
    val rest = minutes % 60
    return when {
        hours == 0L -> fmt("stats-duration-min", mapOf("minutes" to rest.toString()))
        rest == 0L -> fmt("stats-duration-hours", mapOf("hours" to hours.toString()))
        else -> fmt("stats-duration-hours-min", mapOf("hours" to hours.toString(), "minutes" to rest.toString()))
    }
}

/** A day as "12 Mar 2026"; the text itself when it can't be read. */
internal fun Strings.date(text: String): String {
    val day = CivilDay.parse(text) ?: return text
    return fmt(
        "stats-date",
        mapOf("day" to day.day.toString(), "month" to t("stats-month-short-${day.month}"), "year" to day.year.toString()),
    )
}

/** A day as "12 Mar", without the year, for a range that already states it once. */
internal fun Strings.shortDate(text: String): String {
    val day = CivilDay.parse(text) ?: return text
    return fmt(
        "stats-date-short",
        mapOf("day" to day.day.toString(), "month" to t("stats-month-short-${day.month}")),
    )
}

/** The period's title: a week's days, a month, a year or the years of all time. */
internal fun Strings.periodTitle(overview: StatsOverview): String =
    periodTitle(overview.span, overview.firstDay, overview.lastDay)

/** The same title for a span and its days, as the Books tab's scope chip shows it. */
internal fun Strings.periodTitle(span: StatsSpan, firstDay: String, lastDay: String): String {
    val first = CivilDay.parse(firstDay) ?: return firstDay
    val last = CivilDay.parse(lastDay) ?: return lastDay
    return when (span) {
        StatsSpan.Week -> fmt(
            "stats-period-week",
            mapOf(
                "d1" to first.day.toString(),
                "m1" to t("stats-month-short-${first.month}"),
                "d2" to last.day.toString(),
                "m2" to t("stats-month-short-${last.month}"),
                "year" to last.year.toString(),
            ),
        )
        StatsSpan.Month -> fmt(
            "stats-period-month",
            mapOf("month" to t("stats-month-long-${first.month}"), "year" to first.year.toString()),
        )
        StatsSpan.Year -> first.year.toString()
        StatsSpan.AllTime ->
            if (first.year == last.year) first.year.toString()
            else fmt("stats-period-range", mapOf("y1" to first.year.toString(), "y2" to last.year.toString()))
    }
}

/** The label under a chart bar: a weekday's letter, a week's dates, a month or a year. */
internal fun Strings.barLabel(span: StatsSpan, firstDay: String, lastDay: String): String {
    val first = CivilDay.parse(firstDay) ?: return ""
    val last = CivilDay.parse(lastDay) ?: return ""
    return when (span) {
        StatsSpan.Week -> t("stats-weekday-narrow-${first.weekday}")
        StatsSpan.Month -> fmt("stats-bar-range", mapOf("d1" to first.day.toString(), "d2" to last.day.toString()))
        StatsSpan.Year -> t("stats-month-short-${first.month}")
        StatsSpan.AllTime -> first.year.toString()
    }
}

/**
 * The line under the card's figure: the change against the previous period,
 * or the days read when there is nothing like for like to compare with.
 * A previous amount of zero never becomes a percentage, so nothing is
 * compared with nothing.
 */
internal fun Strings.comparison(overview: StatsOverview, metric: StatsMetric): String {
    val daysRead = count("stats-reading-days", overview.daysRead.toLong())
    if (overview.span == StatsSpan.AllTime || !overview.previousCovered) return daysRead
    val previous = when (metric) {
        StatsMetric.Sessions -> overview.previousSessions.toLong()
        else -> overview.previous.amount(metric)
    }
    if (previous <= 0) return daysRead
    val amount = overview.amount(metric)
    val percent = ((amount - previous) * 100.0 / previous).roundToInt()
    val running = overview.lastDay > overview.todayDay
    val period = t(comparePeriodId(overview.span, running))
    val id = when {
        percent > 0 -> "stats-compare-up"
        percent < 0 -> "stats-compare-down"
        else -> "stats-compare-same"
    }
    return fmt(id, mapOf("percent" to abs(percent).toString(), "period" to period))
}

/** "last week" for a finished period, "same point last week" while one is running. */
private fun comparePeriodId(span: StatsSpan, running: Boolean): String = when (span) {
    StatsSpan.Week -> if (running) "stats-compare-point-week" else "stats-compare-last-week"
    StatsSpan.Month -> if (running) "stats-compare-point-month" else "stats-compare-last-month"
    StatsSpan.Year -> if (running) "stats-compare-point-year" else "stats-compare-last-year"
    StatsSpan.AllTime -> "stats-compare-last-week"
}

/** What the calendar counts, as the prototype's Min/Pages chips. */
enum class StatsCalendarUnit(val labelId: String) {
    Time("stats-calendar-unit-min"),
    Pages("stats-goal-kind-pages"),
}

/** The calendar's Month/Year chip, as the overview's span chips say them. */
internal val StatsCalendarKind.labelId: String
    get() = when (this) {
        StatsCalendarKind.Month -> "stats-span-month"
        StatsCalendarKind.Year -> "stats-span-year"
    }

/** How the day sheet groups its rows. */
enum class StatsDayGroup { Sessions, Books }

/** A day's figure in the calendar's measure. */
internal fun StatsTotals.calendarAmount(unit: StatsCalendarUnit): Long =
    if (unit == StatsCalendarUnit.Time) countedMinutes else pages

/** The calendar's title: a month and its year, or a whole year. */
internal fun Strings.calendarTitle(calendar: StatsCalendar): String {
    val first = CivilDay.parse(calendar.firstDay) ?: return calendar.firstDay
    return when (calendar.kind) {
        StatsCalendarKind.Month -> fmt(
            "stats-period-month",
            mapOf("month" to t("stats-month-long-${first.month}"), "year" to first.year.toString()),
        )
        StatsCalendarKind.Year -> first.year.toString()
    }
}

/** The days' minutes, rounded once as the overview does: rounding each day first drifts from it. */
internal fun List<StatsCalendarDay>.minutes(): Long = (sumOf { it.totals.secs + it.totals.listeningSecs } + 30) / 60

/**
 * The shown month or year: "3 h 20 min · 12 days", read and listened together.
 * Time, as the prototype's line is, whatever measure the cells show.
 */
internal fun Strings.calendarTotal(days: List<StatsCalendarDay>): String {
    val read = days.count { it.totals.hasTime }
    return fmt(
        "stats-calendar-total",
        mapOf("time" to duration(days.minutes()), "days" to count("stats-days", read.toLong())),
    )
}

/** How much of the period's total was listening; null with none. */
internal fun Strings.calendarListened(days: List<StatsCalendarDay>): String? {
    val secs = days.sumOf { it.totals.listeningSecs }
    return if (secs == 0L) null else fmt("stats-calendar-listened", mapOf("time" to duration((secs + 30) / 60)))
}

/** One calendar day for a screen reader: its date, its figure, and a met goal. */
internal fun Strings.calendarDayLabel(day: StatsCalendarDay, unit: StatsCalendarUnit): String {
    val amount = day.totals.calendarAmount(unit)
    val figure = if (unit == StatsCalendarUnit.Time) duration(amount) else count("stats-pages", amount)
    val goal = if (day.goalMet) ", ${t("stats-goal-met")}" else ""
    return "${date(day.day)} · $figure$goal"
}

/** A day sheet's totals: "45 min · 32 pages · 2 sessions". */
internal fun Strings.daySummary(day: StatsDay): String = fmt(
    "stats-day-summary",
    mapOf(
        "duration" to duration(day.totals.minutes),
        "pages" to count("stats-pages", day.totals.pages),
        "sessions" to count("stats-sessions", day.sessions.size.toLong()),
    ),
)

/** A session's clock range: "09:05 – 09:35". */
internal fun Strings.sessionTimes(start: String, end: String): String =
    fmt("stats-session-times", mapOf("start" to start, "end" to end))

/** The first day of this day's month. */
internal fun CivilDay.firstOfMonth(): CivilDay = CivilDay(year, month, 1)

/**
 * The first day of the month or year before the one holding this day. A step
 * across a year boundary lands on the previous December or January.
 */
internal fun CivilDay.previousPeriod(kind: StatsCalendarKind): CivilDay = when (kind) {
    StatsCalendarKind.Month -> firstOfMonth().plusDays(-1).firstOfMonth()
    StatsCalendarKind.Year -> CivilDay(year - 1, 1, 1)
}

/** The first day of the month or year after the one holding this day. */
internal fun CivilDay.nextPeriod(kind: StatsCalendarKind): CivilDay = when (kind) {
    StatsCalendarKind.Month -> if (month == 12) CivilDay(year + 1, 1, 1) else CivilDay(year, month + 1, 1)
    StatsCalendarKind.Year -> CivilDay(year + 1, 1, 1)
}

// ---- The Books tab ----

/** The Books tab's sort orders, as the prototype's list; each sorts largest first. */
enum class StatsBookSort(val labelId: String) {
    TotalTime("stats-sort-total-time"),
    LastRead("stats-last-read"),
    FirstRead("stats-first-read"),
    DateFinished("stats-sort-date-finished"),
    Pace("stats-pace"),
}

/** The Books tab's chips, in the prototype's order. */
internal val bookFilters = listOf(
    StatsBookFilter.All,
    StatsBookFilter.Reading,
    StatsBookFilter.Finished,
    StatsBookFilter.Rereading,
)

/** A chip's label: it picks a status, so it says the status. */
internal fun StatsBookFilter.labelId(): String = when (this) {
    StatsBookFilter.All -> "stats-filter-all"
    StatsBookFilter.Reading -> "book-status-reading"
    StatsBookFilter.Finished -> "book-status-finished"
    StatsBookFilter.Rereading -> "stats-status-rereading"
}

/** A book's status text, in its rows and on its page. */
internal val StatsBookStatus.labelId: String
    get() = when (this) {
        StatsBookStatus.Reading -> "book-status-reading"
        StatsBookStatus.Finished -> "book-status-finished"
        StatsBookStatus.Rereading -> "stats-status-rereading"
        StatsBookStatus.DidNotFinish -> "book-status-did-not-finish"
    }

/** Whether a book shows under [filter]. */
internal fun StatsBook.matches(filter: StatsBookFilter): Boolean = when (filter) {
    StatsBookFilter.All -> true
    StatsBookFilter.Reading -> status == StatsBookStatus.Reading
    StatsBookFilter.Finished -> status == StatsBookStatus.Finished
    StatsBookFilter.Rereading -> status == StatsBookStatus.Rereading
}

/** The books [query] matches by title or author; a blank query keeps them all. */
internal fun List<StatsBook>.matching(query: String): List<StatsBook> {
    val text = query.trim()
    if (text.isEmpty()) return this
    return filter { (it.title + " " + it.authors).contains(text, ignoreCase = true) }
}

/**
 * An empty Books list's message. With nothing scoped and nothing read at all,
 * it says so; otherwise the chip or the search found no match.
 */
internal fun Strings.booksEmpty(scoped: Boolean, allEmpty: Boolean): String =
    t(if (scoped || !allEmpty) "stats-books-no-match" else "stats-books-none")

/** A row's time, read and listened together; null for a book with none recorded. */
internal val StatsBook.rowMinutes: Long? get() = totals.countedMinutes.takeIf { totals.hasTime }

/** What a period's book row is made of: "3 sessions · 2 h listened", or either alone. */
internal fun Strings.bookTimeParts(book: StatsBook): String = listOfNotNull(
    count("stats-sessions", book.sessions.toLong()).takeIf { book.sessions > 0 },
    book.totals.listeningMinutes.takeIf { book.totals.listeningSecs > 0 }
        ?.let { fmt("stats-calendar-listened", mapOf("time" to duration(it))) },
).joinToString(" · ")

/** The books in [sort]'s order, largest first; ties keep the model's order. */
internal fun List<StatsBook>.sorted(sort: StatsBookSort): List<StatsBook> = sortedWith(
    when (sort) {
        StatsBookSort.TotalTime -> compareByDescending<StatsBook> { it.totals.secs + it.totals.listeningSecs }
        StatsBookSort.LastRead -> compareByDescending<StatsBook> { it.lastReadDay ?: "" }
        StatsBookSort.FirstRead -> compareByDescending<StatsBook> { it.firstReadDay ?: "" }
        StatsBookSort.DateFinished -> compareByDescending<StatsBook> { it.finishedDays.lastOrNull() ?: "" }
        StatsBookSort.Pace -> compareByDescending<StatsBook> { it.totals.wordsPerMin ?: 0 }
    },
)

/** What the chosen sort counts, shown after the status in a row. */
internal fun Strings.bookDetail(book: StatsBook, sort: StatsBookSort): String = when (sort) {
    StatsBookSort.TotalTime ->
        if (book.totals.hasTime) count("stats-days", book.daysRead.toLong()) else t("stats-book-no-time")
    StatsBookSort.LastRead -> book.lastReadDay?.let(::shortDate) ?: "—"
    StatsBookSort.FirstRead -> book.firstReadDay?.let(::shortDate) ?: "—"
    StatsBookSort.DateFinished -> book.finishedDays.lastOrNull()?.let(::shortDate) ?: "—"
    StatsBookSort.Pace -> book.totals.wordsPerMin?.let { fmt("stats-pace-wpm", mapOf("wpm" to it.toString())) } ?: "—"
}

/** A row's sub line: its status, the sort's detail, and Removed for a deleted book. */
internal fun Strings.bookSub(book: StatsBook, sort: StatsBookSort): String = buildList {
    add(t(book.status.labelId))
    add(bookDetail(book, sort))
    if (book.removed) add(t("stats-removed"))
}.joinToString(" · ")

/**
 * The title block's status line: the status, or the removal note. A finished
 * book's dates line below already says "Finished", so it is left out for it.
 */
internal fun Strings.bookStatusLine(book: StatsBook): String? = when {
    book.removed -> t("stats-removed-from-library")
    book.status == StatsBookStatus.Finished && book.finishedDays.isNotEmpty() -> null
    else -> t(book.status.labelId)
}

// ---- A book's statistics page ----

/**
 * One read's or a whole book's figures. The book line's figures cover every
 * read; a read's own cover it alone.
 */
internal data class BookFigures(
    val totals: StatsTotals,
    val sessions: Int,
    val daysRead: Int,
    val firstDay: String?,
    val lastDay: String?,
)

internal fun StatsBook.figures(): BookFigures = BookFigures(totals, sessions, daysRead, firstReadDay, lastReadDay)

internal fun StatsRead.figures(): BookFigures = BookFigures(totals, sessions, daysRead, firstDay, lastDay)

/** The page's figure cells, in the prototype's order, with what the model gives. Listening alone has no reading cells. */
internal fun Strings.bookFigureCells(figures: BookFigures, longestSessionSecs: Long?): List<Pair<String, String>> {
    val listened = figures.totals.listeningSecs > 0
    val read = figures.sessions > 0 || !listened
    val cells = mutableListOf<Pair<String, String>>()
    if (read) cells += t("stats-time-read") to duration(figures.totals.minutes)
    if (listened) cells += t("stats-time-listened") to duration(figures.totals.listeningMinutes)
    if (read) cells += t("stats-pages-read") to figures.totals.pages.toString()
    cells += t("stats-days-read") to figures.daysRead.toString()
    if (read) cells += t("stats-sessions-label") to figures.sessions.toString()
    figures.firstDay?.let { cells += t("stats-first-read") to date(it) }
    figures.lastDay?.let { cells += t("stats-last-read") to date(it) }
    if (!read) return cells
    cells += t("stats-pace") to
        (figures.totals.wordsPerMin?.let { fmt("stats-pace-wpm", mapOf("wpm" to it.toString())) } ?: "—")
    cells += t("finish-average-session") to
        if (figures.sessions > 0) duration((figures.totals.secs / figures.sessions + 30) / 60) else "—"
    longestSessionSecs?.takeIf { it > 0 }?.let { cells += t("stats-longest-session") to duration((it + 30) / 60) }
    return cells
}

/** A book page's finished line: "Finished · 3 Mar 2026 · 12 Apr 2026". */
internal fun Strings.finishedDates(days: List<String>): String =
    fmt("stats-book-finished", mapOf("dates" to days.joinToString(" · ") { date(it) }))
