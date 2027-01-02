package app.versoreader.shared.stats

import app.versoreader.shared.core.StatsBar
import app.versoreader.shared.core.StatsBook
import app.versoreader.shared.core.StatsBookFilter
import app.versoreader.shared.core.StatsBookStatus
import app.versoreader.shared.core.StatsCalendar
import app.versoreader.shared.core.StatsCalendarDay
import app.versoreader.shared.core.StatsCalendarKind
import app.versoreader.shared.core.StatsDay
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.StatsHabits
import app.versoreader.shared.core.StatsOverview
import app.versoreader.shared.core.StatsSession
import app.versoreader.shared.core.StatsSpan
import app.versoreader.shared.core.StatsTotals
import app.versoreader.shared.core.Strings
import app.versoreader.shared.i18n.IsolatedStrings
import app.versoreader.shared.i18n.isolateBidi
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class StatsTextTest {
    private val strings = TestStrings()

    @Test
    fun theComparisonCountsTheChangeAgainstThePreviousPeriod() {
        val week = overview(
            span = StatsSpan.Week,
            total = totals(minutes = 150),
            previous = totals(minutes = 100),
            previousCovered = true,
        )
        assertEquals("↑ 50% vs. last week", strings.comparison(week, StatsMetric.Time))

        // A period still running compares the same point of the one before.
        assertEquals(
            "↑ 50% vs. same point last week",
            strings.comparison(week.copy(todayDay = "2026-12-16"), StatsMetric.Time),
        )

        val down = overview(
            span = StatsSpan.Month,
            total = totals(pages = 50),
            previous = totals(pages = 100),
            previousCovered = true,
        )
        assertEquals("↓ 50% vs. last month", strings.comparison(down, StatsMetric.Pages))

        val same = overview(
            span = StatsSpan.Year,
            total = totals(minutes = 100),
            previous = totals(minutes = 100),
            previousCovered = true,
        )
        assertEquals("Unchanged vs. last year", strings.comparison(same, StatsMetric.Time))
    }

    @Test
    fun nothingLikeForLikeShowsDaysReadInsteadOfAPercentage() {
        // The previous period isn't covered by history.
        val uncovered = overview(
            span = StatsSpan.Week,
            total = totals(minutes = 150),
            previous = totals(minutes = 100),
            previousCovered = false,
            daysRead = 3,
        )
        assertEquals("3 reading days", strings.comparison(uncovered, StatsMetric.Time))

        // Nothing was read in the previous period: 0 never becomes a percentage.
        val nothingBefore = uncovered.copy(previous = totals(), previousCovered = true)
        assertEquals("3 reading days", strings.comparison(nothingBefore, StatsMetric.Time))

        // All time has no period before it.
        val allTime = uncovered.copy(span = StatsSpan.AllTime, previousCovered = true)
        assertEquals("3 reading days", strings.comparison(allTime, StatsMetric.Time))

        val none = uncovered.copy(daysRead = 0)
        assertEquals("0 reading days", strings.comparison(none, StatsMetric.Time))
    }

    @Test
    fun theSessionsMetricComparesSessionCounts() {
        val week = overview(
            span = StatsSpan.Week,
            previousSessions = 4,
            previousCovered = true,
            sessions = 6,
        )
        assertEquals("↑ 50% vs. last week", strings.comparison(week, StatsMetric.Sessions))
    }

    @Test
    fun timeHoldsTheListeningStackedOnTheReadingInEverySpan() {
        // 10:30 read and 24:40 listened: 35 together, rounded once, as the core judges the goal.
        val both = totals(secs = 630, minutes = 11, pages = 7).copy(listeningSecs = 1480, listeningMinutes = 25)
        val bar = StatsBar("2026-12-14", "2026-12-14", both, 1)
        for (span in StatsSpan.entries) {
            val shown = overview(span, total = both).copy(bars = listOf(bar))
            assertEquals(35L, shown.amount(StatsMetric.Time), "the figure over the bars")
            assertEquals(35L, bar.amount(StatsMetric.Time))
            assertEquals(24L, shown.barListening(bar, StatsMetric.Time))
            assertEquals(35L, shown.chartPeak(StatsMetric.Time))
            assertEquals(7L, bar.amount(StatsMetric.Pages))
            assertEquals(0L, shown.barListening(bar, StatsMetric.Pages))
            // Bars that are nothing but listening have no part to tell apart.
            assertEquals(0L, shown.copy(listenOnly = true).barListening(bar, StatsMetric.Time))
        }
    }

    @Test
    fun theGoalStepperFollowsItsGrid() {
        assertEquals(30, steppedGoal(StatsGoalKind.Time, 15, up = true))
        assertEquals(15, steppedGoal(StatsGoalKind.Time, 25, up = false))
        assertEquals(30, steppedGoal(StatsGoalKind.Time, 25, up = true))
        assertEquals(480, steppedGoal(StatsGoalKind.Time, 480, up = true))
        assertEquals(5, steppedGoal(StatsGoalKind.Pages, 5, up = false))
        assertEquals(10, steppedGoal(StatsGoalKind.Pages, 5, up = true))
        // The page grid is 5 up to 50, 10 up to 200, then 50.
        assertEquals(45, steppedGoal(StatsGoalKind.Pages, 50, up = false))
        assertEquals(60, steppedGoal(StatsGoalKind.Pages, 50, up = true))
        assertEquals(50, steppedGoal(StatsGoalKind.Pages, 55, up = false))
        assertEquals(250, steppedGoal(StatsGoalKind.Pages, 200, up = true))
        assertEquals(1000, steppedGoal(StatsGoalKind.Pages, 1000, up = true))
    }

    @Test
    fun aDraftSavesOffWithTheShownValueStillKept() {
        // Time 60 active, switched off: the time value survives for the next switch back.
        val off = GoalDraft(StatsGoalChoice.Off, StatsGoalKind.Time, minutes = 60, pages = 50).toGoal()
        assertEquals(StatsGoal(StatsGoalKind.Pages, 60, 0), off)
        assertEquals(0, off.target)

        // Opening that off goal again shows Off with 60 minutes still there.
        val draft = GoalDraft.of(off)
        assertEquals(StatsGoalChoice.Off, draft.choice)
        assertEquals(StatsGoalKind.Time, draft.kind)
        assertEquals(60, draft.minutes)
        assertEquals(StatsGoal(StatsGoalKind.Time, 60, 50), draft.copy(choice = StatsGoalChoice.Time).toGoal())
    }

    @Test
    fun aLocalDayStepsADayAtATime() {
        assertEquals("2026-03-01", CivilDay.parse("2026-02-28")!!.plusDays(1).toString())
        assertEquals("2025-12-31", CivilDay.parse("2026-01-01")!!.plusDays(-1).toString())
        assertEquals("2028-02-29", CivilDay.parse("2028-02-28")!!.plusDays(1).toString())
        assertEquals(1, CivilDay.parse("2026-12-14")!!.weekday, "a Monday")
        assertEquals(7, CivilDay.parse("2026-12-20")!!.weekday, "a Sunday")
        for (text in listOf("2026-12-14", "2025-01-01", "2026-06-30", "2027-02-28")) {
            assertEquals(text, CivilDay.fromEpochDay(CivilDay.parse(text)!!.epochDay).toString())
        }
    }

    @Test
    fun chartLabelsFollowTheSpan() {
        assertEquals("M", strings.barLabel(StatsSpan.Week, "2026-12-14", "2026-12-20"))
        assertEquals("1–7", strings.barLabel(StatsSpan.Month, "2026-12-01", "2026-12-07"))
        assertEquals("Jan", strings.barLabel(StatsSpan.Year, "2026-01-01", "2026-01-31"))
        assertEquals("2026", strings.barLabel(StatsSpan.AllTime, "2026-01-01", "2026-12-31"))
    }

    @Test
    fun aCalendarPeriodStepsToItsNeighboursAcrossYearBoundaries() {
        val january = CivilDay.parse("2026-01-15")!!
        assertEquals("2025-12-01", january.previousPeriod(StatsCalendarKind.Month).toString())
        assertEquals("2026-02-01", january.nextPeriod(StatsCalendarKind.Month).toString())
        assertEquals("2025-01-01", january.previousPeriod(StatsCalendarKind.Year).toString())
        assertEquals("2027-01-01", january.nextPeriod(StatsCalendarKind.Year).toString())

        // A 31-day month and a 28-day one still step by whole months.
        val march = CivilDay.parse("2026-03-31")!!
        assertEquals("2026-02-01", march.previousPeriod(StatsCalendarKind.Month).toString())
        assertEquals("2026-04-01", march.nextPeriod(StatsCalendarKind.Month).toString())
        val december = CivilDay.parse("2026-12-05")!!
        assertEquals("2026-11-01", december.previousPeriod(StatsCalendarKind.Month).toString())
        assertEquals("2027-01-01", december.nextPeriod(StatsCalendarKind.Month).toString())
    }

    @Test
    fun theCalendarNamesItsPeriodAndCountsItsDaysAndFigures() {
        val calendar = StatsCalendar(
            kind = StatsCalendarKind.Month,
            firstDay = "2026-12-01",
            lastDay = "2026-12-31",
            hasOlder = true,
            hasNewer = false,
            lead = 1,
            days = listOf(
                day("2026-12-01", secs = 2700, minutes = 45, pages = 30, met = true),
                day("2026-12-02", secs = 20),
                day("2026-12-03", secs = 20),
            ),
            books = emptyList(),
            bookId = null,
        )
        assertEquals("December 2026", strings.calendarTitle(calendar))
        assertEquals("46 min · 3 days", strings.calendarTotal(calendar.days), "rounded once, over the period")
        assertNull(strings.calendarListened(calendar.days))
        val heard = day("2026-12-04").let { it.copy(totals = it.totals.copy(listeningSecs = 3600, listeningMinutes = 60)) }
        assertEquals("1 h 46 min · 4 days", strings.calendarTotal(calendar.days + heard), "a day listened counts")
        assertEquals("1 h listened", strings.calendarListened(calendar.days + heard))
        assertEquals("4 Dec 2026 · 1 h", strings.calendarDayLabel(heard, StatsCalendarUnit.Time))

        assertEquals("1 Dec 2026 · 45 min, Goal met", strings.calendarDayLabel(calendar.days[0], StatsCalendarUnit.Time))
        assertEquals("1 Dec 2026 · 30 pages, Goal met", strings.calendarDayLabel(calendar.days[0], StatsCalendarUnit.Pages))
        assertEquals("2 Dec 2026 · 0 min", strings.calendarDayLabel(calendar.days[1], StatsCalendarUnit.Time))

        val summary = StatsDay(
            day = "2026-12-01",
            totals = totals(minutes = 45, pages = 32),
            sessions = listOf(
                StatsSession("a", "Dune", "09:05", "09:35", totals(minutes = 30, pages = 20)),
            ),
            books = emptyList(),
            bookId = null,
        )
        assertEquals("45 min · 32 pages · 1 session", strings.daySummary(summary))
        assertEquals("09:05 – 09:35", strings.sessionTimes("09:05", "09:35"))
    }

    private fun day(text: String, secs: Long = 0, minutes: Long = 0, pages: Long = 0, met: Boolean = false) =
        StatsCalendarDay(
            day = text,
            weekday = 0,
            totals = totals(secs = secs, minutes = minutes, pages = pages),
            shade = if (secs > 0 || minutes > 0 || pages > 0) 1 else 0,
            goalMet = met,
        )

    @Test
    fun englishTextKeepsItsOrderInARightToLeftLayout() {
        fun ltr(text: String) = "\u2066$text\u2069"
        assertEquals(ltr("10 h 15 min"), IsolatedStrings(strings).duration(615))
        val arabic = object : Strings by strings {
            override fun t(id: String) = if (id == "translated") "\u0633\u0627\u0639\u0629 10" else "Read "
            override fun fmt(id: String, args: Map<String, String>) = t(id) + args.values.joinToString("")
        }
        val isolated = IsolatedStrings(arabic)
        assertEquals(arabic.t("translated"), isolated.t("translated"), "a translated message is left alone")
        val name = isolateBidi("\u0643\u062A\u0627\u0628")
        assertEquals(ltr("Read $name"), isolated.fmt("fallback", mapOf("title" to name)), "an Arabic title in it is not its language")
    }

    @Test
    fun booksFilterByStatusAndMatchTitleOrAuthor() {
        val books = listOf(
            book("a", title = "The Waves", authors = "Virginia Woolf", status = StatsBookStatus.Reading),
            book("b", title = "Dune", authors = "Frank Herbert", status = StatsBookStatus.Finished),
            book("c", title = "Dune Messiah", authors = "Frank Herbert", status = StatsBookStatus.Rereading),
            book("d", title = "", authors = "Anonymous", status = StatsBookStatus.DidNotFinish),
        )
        assertEquals(listOf("a", "b", "c", "d"), books.filter { it.matches(StatsBookFilter.All) }.map { it.bookId })
        assertEquals(listOf("a"), books.filter { it.matches(StatsBookFilter.Reading) }.map { it.bookId })
        assertEquals(listOf("b"), books.filter { it.matches(StatsBookFilter.Finished) }.map { it.bookId })
        assertEquals(listOf("c"), books.filter { it.matches(StatsBookFilter.Rereading) }.map { it.bookId })
        assertEquals(listOf("b", "c"), books.matching("dune").map { it.bookId })
        assertEquals(listOf("a"), books.matching("woolf").map { it.bookId })
        assertTrue(books.matching("nothing here").isEmpty())
        assertEquals(4, books.matching("  ").size, "a blank search keeps every book")
    }

    @Test
    fun booksSortByTheChosenKeyLargestFirst() {
        val books = listOf(
            book("a", minutes = 30, last = "2026-12-01", first = "2026-11-01", finished = listOf("2026-12-01"), pace = 200),
            book("b", minutes = 10, last = "2026-12-05", first = "2026-10-01", finished = listOf("2026-12-09"), pace = 260),
            book("c", minutes = 50, last = "2026-11-20", first = "2026-12-02", finished = emptyList(), pace = null),
        )
        assertEquals(listOf("c", "a", "b"), books.sorted(StatsBookSort.TotalTime).map { it.bookId })
        val heard = books.map { if (it.bookId == "b") it.copy(totals = it.totals.copy(listeningSecs = 7200)) else it }
        assertEquals(listOf("b", "c", "a"), heard.sorted(StatsBookSort.TotalTime).map { it.bookId })
        assertEquals(listOf("b", "a", "c"), books.sorted(StatsBookSort.LastRead).map { it.bookId })
        assertEquals(listOf("c", "a", "b"), books.sorted(StatsBookSort.FirstRead).map { it.bookId })
        assertEquals(listOf("b", "a", "c"), books.sorted(StatsBookSort.DateFinished).map { it.bookId })
        assertEquals(listOf("b", "a", "c"), books.sorted(StatsBookSort.Pace).map { it.bookId })
    }

    @Test
    fun aRowSaysItsStatusTheSortsDetailAndRemoved() {
        val strings = TestStrings()
        val finished = book(
            "a",
            status = StatsBookStatus.Finished,
            daysRead = 3,
            finished = listOf("2026-12-09"),
            removed = true,
        )
        assertEquals("Finished · 3 days · Removed", strings.bookSub(finished, StatsBookSort.TotalTime))
        assertEquals("Finished · 1 Dec · Removed", strings.bookSub(finished, StatsBookSort.LastRead))
        assertEquals("Finished · 1 Nov · Removed", strings.bookSub(finished, StatsBookSort.FirstRead))
        assertEquals("Finished · 9 Dec · Removed", strings.bookSub(finished, StatsBookSort.DateFinished))
        assertEquals("Finished · 240 wpm · Removed", strings.bookSub(finished, StatsBookSort.Pace))
        val noTime = book("b", status = StatsBookStatus.DidNotFinish, sessions = 0, minutes = 0)
        assertEquals("Did not finish · No time logged", strings.bookSub(noTime, StatsBookSort.TotalTime))
        assertNull(noTime.rowMinutes)
        val heard = noTime.copy(totals = noTime.totals.copy(listeningSecs = 7200, listeningMinutes = 120))
        assertEquals("Did not finish · 1 day", strings.bookSub(heard, StatsBookSort.TotalTime))
        assertEquals(120L, heard.rowMinutes)
        assertEquals("2 h listened", strings.bookTimeParts(heard))
        assertEquals("2 sessions · 2 h listened", strings.bookTimeParts(heard.copy(sessions = 2)))
    }

    @Test
    fun theBookPagesFiguresFollowTheReadAndLeaveOutWhatIsNotKnown() {
        val strings = TestStrings()
        val figures = BookFigures(
            totals = StatsTotals(secs = 3600, minutes = 60, pages = 12, wordsPerMin = 240),
            sessions = 3,
            daysRead = 2,
            firstDay = "2026-12-01",
            lastDay = "2026-12-03",
        )
        val cells = strings.bookFigureCells(figures, longestSessionSecs = 1800).toMap()
        assertEquals("1 h", cells["Time read"])
        assertEquals("12", cells["Pages read"])
        assertEquals("2", cells["Days read"])
        assertEquals("3", cells["Sessions"])
        assertEquals("1 Dec 2026", cells["First read"])
        assertEquals("3 Dec 2026", cells["Last read"])
        assertEquals("240 wpm", cells["Reading pace"])
        assertEquals("20 min", cells["Average session"])
        assertEquals("30 min", cells["Longest session"])
        // A read's longest session isn't known until its reads load: left out.
        assertNull(strings.bookFigureCells(figures, longestSessionSecs = null).toMap()["Longest session"])
        // A read with no sessions shows no average rather than a zero.
        val empty = figures.copy(totals = StatsTotals(0, 0, 0, null), sessions = 0)
        assertEquals("—", strings.bookFigureCells(empty, null).toMap()["Average session"])
        // Listening stands beside the reading, and alone has none of its cells.
        val both = figures.copy(totals = figures.totals.copy(listeningSecs = 7200, listeningMinutes = 120))
        assertEquals("2 h", strings.bookFigureCells(both, null).toMap()["Time listened"])
        assertEquals("1 h", strings.bookFigureCells(both, null).toMap()["Time read"])
        val listened = both.copy(totals = empty.totals.copy(listeningSecs = 7200, listeningMinutes = 120), sessions = 0)
        assertEquals(
            listOf("Time listened", "Days read", "First read", "Last read"),
            strings.bookFigureCells(listened, null).map { it.first },
        )
    }

    @Test
    fun finishedDatesListEveryFinishInOneLine() {
        val strings = TestStrings()
        assertEquals("Finished · 1 Dec 2026 · 3 Dec 2026", strings.finishedDates(listOf("2026-12-01", "2026-12-03")))
    }

    @Test
    fun anEmptyBooksListSaysNothingReadYetOnlyWhenNothingIsScoped() {
        val strings = TestStrings()
        assertEquals("No books read yet.", strings.booksEmpty(scoped = false, allEmpty = true))
        assertEquals("No matching books.", strings.booksEmpty(scoped = false, allEmpty = false))
        assertEquals("No matching books.", strings.booksEmpty(scoped = true, allEmpty = true))
    }

    @Test
    fun aFinishedBooksDatesLineReplacesItsStatusLine() {
        val strings = TestStrings()
        assertNull(
            strings.bookStatusLine(book("a", status = StatsBookStatus.Finished, finished = listOf("2026-12-09"))),
        )
        assertEquals("Finished", strings.bookStatusLine(book("a", status = StatsBookStatus.Finished)))
        assertEquals(
            "Removed from library",
            strings.bookStatusLine(
                book("a", status = StatsBookStatus.Finished, finished = listOf("2026-12-09"), removed = true),
            ),
        )
    }

    private fun book(
        id: String,
        title: String = "Dune",
        authors: String = "Frank Herbert",
        status: StatsBookStatus = StatsBookStatus.Reading,
        sessions: Int = 1,
        minutes: Long = 30,
        daysRead: Int = 1,
        first: String = "2026-11-01",
        last: String = "2026-12-01",
        finished: List<String> = emptyList(),
        pace: Int? = 240,
        removed: Boolean = false,
    ) = StatsBook(
        bookId = id,
        title = title,
        authors = authors,
        totals = StatsTotals(secs = minutes * 60, minutes = minutes, pages = minutes, wordsPerMin = pace),
        sessions = sessions,
        daysRead = daysRead,
        firstReadDay = first,
        lastReadDay = last,
        finishedDays = finished,
        finished = finished.isNotEmpty(),
        status = status,
        removed = removed,
    )
    private fun totals(minutes: Long = 0, pages: Long = 0, secs: Long = minutes * 60) =
        StatsTotals(secs, minutes, pages, null)

    private fun overview(
        span: StatsSpan,
        total: StatsTotals = totals(),
        previous: StatsTotals = totals(),
        previousSessions: Int = 0,
        previousCovered: Boolean = false,
        daysRead: Int = 0,
        sessions: Int = 0,
    ) = StatsOverview(
        span = span,
        firstDay = "2026-12-14",
        lastDay = "2026-12-20",
        hasOlder = false,
        hasNewer = false,
        totals = total,
        daysRead = daysRead,
        booksFinished = 0,
        secsPerReadingDay = 0,
        bars = emptyList(),
        previous = previous,
        previousSessions = previousSessions,
        previousCovered = previousCovered,
        habits = StatsHabits(
            sessions = sessions,
            averageSessionSecs = 0,
            longestSessionSecs = 0,
            morningSecs = 0,
            afternoonSecs = 0,
            eveningSecs = 0,
            nightSecs = 0,
            weekdaySecs = emptyList(),
            bestDay = null,
            bestDaySecs = 0,
            bestMonth = null,
            bestMonthSecs = 0,
            bestYear = null,
            bestYearSecs = 0,
        ),
        currentStreak = 0,
        longestStreak = 0,
        week = totals(),
        weekDaysRead = 0,
        today = totals(),
        // The shown week is over unless a test moves the day into it.
        todayDay = "2026-12-20",
        goal = StatsGoal(StatsGoalKind.Time, 30, 0),
        goalDone = 0,
        goalMetToday = false,
        empty = false,
        books = emptyList(),
    )

    private class TestStrings : Strings {
        override val code = "en"
        override val name = "English"

        override fun t(id: String): String = when (id) {
            "stats-compare-up" -> "↑ {percent}% vs. {period}"
            "stats-compare-down" -> "↓ {percent}% vs. {period}"
            "stats-compare-same" -> "Unchanged vs. {period}"
            "stats-compare-last-week" -> "last week"
            "stats-compare-last-month" -> "last month"
            "stats-compare-last-year" -> "last year"
            "stats-compare-point-week" -> "same point last week"
            "stats-compare-point-month" -> "same point last month"
            "stats-compare-point-year" -> "same point last year"
            "stats-bar-range" -> "{d1}–{d2}"
            "stats-month-short-1" -> "Jan"
            "stats-month-short-12" -> "Dec"
            "stats-month-long-12" -> "December"
            "stats-weekday-narrow-1" -> "M"
            "stats-period-month" -> "{month} {year}"
            "stats-date" -> "{day} {month} {year}"
            "stats-date-short" -> "{day} {month}"
            "stats-calendar-total" -> "{time} · {days}"
            "stats-day-summary" -> "{duration} · {pages} · {sessions}"
            "stats-session-times" -> "{start} – {end}"
            "stats-duration-min" -> "{minutes} min"
            "stats-duration-hours" -> "{hours} h"
            "stats-duration-hours-min" -> "{hours} h {minutes} min"
            "stats-goal-met" -> "Goal met"
            "stats-month-short-11" -> "Nov"
            "book-status-reading" -> "Reading"
            "book-status-finished" -> "Finished"
            "book-status-did-not-finish" -> "Did not finish"
            "stats-status-rereading" -> "Rereading"
            "stats-removed" -> "Removed"
            "stats-removed-from-library" -> "Removed from library"
            "stats-books-none" -> "No books read yet."
            "stats-books-no-match" -> "No matching books."
            "stats-book-no-time" -> "No time logged"
            "stats-time-read" -> "Time read"
            "stats-time-listened" -> "Time listened"
            "stats-calendar-listened" -> "{time} listened"
            "stats-pages-read" -> "Pages read"
            "stats-days-read" -> "Days read"
            "stats-sessions-label" -> "Sessions"
            "stats-first-read" -> "First read"
            "stats-last-read" -> "Last read"
            "stats-pace" -> "Reading pace"
            "stats-pace-wpm" -> "{wpm} wpm"
            "finish-average-session" -> "Average session"
            "stats-longest-session" -> "Longest session"
            "stats-book-finished" -> "Finished · {dates}"
            else -> id
        }

        override fun fmt(id: String, args: Map<String, String>): String =
            args.entries.fold(t(id)) { text, (key, value) -> text.replace("{$key}", value) }

        override fun count(id: String, count: Long): String = when (id) {
            "stats-reading-days" -> if (count == 1L) "1 reading day" else "$count reading days"
            "stats-days" -> if (count == 1L) "1 day" else "$count days"
            "stats-pages" -> if (count == 1L) "1 page" else "$count pages"
            "stats-sessions" -> if (count == 1L) "1 session" else "$count sessions"
            else -> t(id)
        }
    }
}
