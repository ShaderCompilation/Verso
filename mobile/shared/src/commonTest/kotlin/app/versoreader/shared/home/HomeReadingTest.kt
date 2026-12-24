package app.versoreader.shared.home

import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.StatsHome
import app.versoreader.shared.core.StatsTotals
import app.versoreader.shared.core.Strings
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class HomeReadingTest {
    private val strings = TestStrings()

    @Test
    fun noReadingShowsStartReadingAndThisWeekEvenWithAGoal() {
        for (goal in listOf(StatsGoal(StatsGoalKind.Time, 0, 0), StatsGoal(StatsGoalKind.Time, 30, 0))) {
            val display = homeReadingDisplay(home(goal = goal))
            assertEquals(false, display.useTodayLabel)
            assertEquals("home-this-week", display.labelKey)
            assertEquals(HomeReadingTotal.StartReading, display.total)
            assertEquals(listOf(0L, 0L, 0L, 0L, 0L, 0L, 0L), display.dayAmounts)
            assertEquals(goal.target.toLong().coerceAtLeast(1L), display.maxAmount)
            assertEquals(HomeReadingLine("Start reading"), strings.homeReadingLine(display))
        }
    }

    @Test
    fun aGoalWithReadingTodayShowsTodayProgressInTheGoalsMeasure() {
        val timeDays = List(7) { index -> day(if (index == 0) 20 else if (index == 2) 12 else 0) }
        val timeGoal = StatsGoal(StatsGoalKind.Time, 30, 0)
        val time = homeReadingDisplay(
            home(
                goal = timeGoal,
                todayIndex = 2,
                today = day(12),
                week = day(32),
                daysRead = 2,
                days = timeDays,
                hasReading = true,
            ),
        )
        assertEquals(true, time.useTodayLabel)
        assertEquals("stats-today", time.labelKey)
        assertEquals(HomeReadingTotal.Goal(StatsGoalKind.Time, 12, 30, false), time.total)
        assertEquals(listOf(20L, 0L, 12L, 0L, 0L, 0L, 0L), time.dayAmounts)
        assertEquals(30L, time.maxAmount)
        assertEquals(HomeReadingLine("12 / 30 min"), strings.homeReadingLine(time))

        val met = homeReadingDisplay(
            home(
                goal = timeGoal,
                today = day(35),
                week = day(55),
                daysRead = 2,
                days = listOf(day(20), day(0), day(35), day(0), day(0), day(0), day(0)),
                hasReading = true,
            ),
        )
        assertEquals(HomeReadingTotal.Goal(StatsGoalKind.Time, 35, 30, true), met.total)
        assertEquals(HomeReadingLine("35 min", "✓ Goal met"), strings.homeReadingLine(met))

        val pagesGoal = StatsGoal(StatsGoalKind.Pages, 0, 50)
        val pages = homeReadingDisplay(
            home(
                goal = pagesGoal,
                todayIndex = 1,
                today = StatsTotals(secs = 0, minutes = 0, pages = 7, wordsPerMin = null),
                week = StatsTotals(secs = 0, minutes = 0, pages = 9, wordsPerMin = null),
                daysRead = 2,
                days = listOf(
                    StatsTotals(0, 0, 2, null),
                    StatsTotals(0, 0, 7, null),
                    StatsTotals(0, 0, 0, null),
                    StatsTotals(0, 0, 0, null),
                    StatsTotals(0, 0, 0, null),
                    StatsTotals(0, 0, 0, null),
                    StatsTotals(0, 0, 0, null),
                ),
                hasReading = true,
            ),
        )
        assertEquals("stats-today", pages.labelKey)
        assertEquals(HomeReadingTotal.Goal(StatsGoalKind.Pages, 7, 50, false), pages.total)
        assertEquals(listOf(2L, 7L, 0L, 0L, 0L, 0L, 0L), pages.dayAmounts)
        assertEquals(50L, pages.maxAmount)
        assertEquals(HomeReadingLine("7 / 50 pages"), strings.homeReadingLine(pages))
    }

    @Test
    fun noReadingTodayShowsTheWeekInMinutesAndDays() {
        val goal = StatsGoal(StatsGoalKind.Time, 30, 0)
        val withGoal = homeReadingDisplay(
            home(
                goal = goal,
                todayIndex = 3,
                today = day(0),
                week = day(35),
                daysRead = 2,
                days = listOf(day(20), day(15), day(0), day(0), day(0), day(0), day(0)),
                hasReading = true,
            ),
        )
        assertEquals(false, withGoal.useTodayLabel)
        assertEquals("home-this-week", withGoal.labelKey)
        assertEquals(HomeReadingTotal.Week(minutes = 35, days = 2), withGoal.total)
        assertEquals(30L, withGoal.maxAmount)
        assertEquals(30, withGoal.goalTarget)
        assertEquals(HomeReadingLine("35 min", "· 2 days"), strings.homeReadingLine(withGoal))

        val noGoal = homeReadingDisplay(
            home(
                daysRead = 2,
                hasReading = true,
                week = day(65),
                days = listOf(day(0), day(40), day(25), day(0), day(0), day(0), day(0)),
                todayIndex = 2,
                today = day(0),
            ),
        )
        assertEquals("home-this-week", noGoal.labelKey)
        assertEquals(0, noGoal.goalTarget)
        assertEquals(HomeReadingTotal.Week(minutes = 65, days = 2), noGoal.total)
        assertEquals(40L, noGoal.maxAmount)
        assertEquals(HomeReadingLine("1 h 5 min", "· 2 days"), strings.homeReadingLine(noGoal))

        val oneDay = homeReadingDisplay(home(hasReading = true, week = day(60), daysRead = 1))
        assertEquals(HomeReadingLine("1 h", "· 1 day"), strings.homeReadingLine(oneDay))
    }

    @Test
    fun todayIndexIsClampedAndMaxKeepsRoomForAYearOfGoalValues() {
        val display = homeReadingDisplay(
            home(
                goal = StatsGoal(StatsGoalKind.Pages, 0, 1),
                todayIndex = 99,
                days = List(7) { StatsTotals(0, 0, 0, null) },
                today = StatsTotals(0, 0, 1, null),
                hasReading = true,
            ),
        )
        assertEquals(6, display.todayIndex)
        assertEquals(HomeReadingDisplay(
            useTodayLabel = true,
            total = HomeReadingTotal.Goal(StatsGoalKind.Pages, 1, 1, true),
            dayAmounts = List(7) { 0L },
            todayIndex = 6,
            goalTarget = 1,
            maxAmount = 1,
        ), display)
        assertNull(display.dayAmounts.getOrNull(7))
    }

    private fun day(minutes: Long, pages: Long = 0) =
        StatsTotals(secs = minutes * 60, minutes = minutes, pages = pages, wordsPerMin = null)

    private fun home(
        goal: StatsGoal = StatsGoal(StatsGoalKind.Time, 0, 0),
        todayIndex: Int = 0,
        today: StatsTotals = StatsTotals(0, 0, 0, null),
        week: StatsTotals = StatsTotals(0, 0, 0, null),
        daysRead: Int = 0,
        days: List<StatsTotals> = List(7) { StatsTotals(0, 0, 0, null) },
        hasReading: Boolean = false,
    ) = StatsHome(
        goal = goal,
        todayIndex = todayIndex,
        today = today,
        week = week,
        daysRead = daysRead,
        days = days,
        hasReading = hasReading,
    )

    private class TestStrings : Strings {
        override val code = "en"
        override val name = "English"

        override fun t(id: String): String = when (id) {
            "home-start-reading" -> "Start reading"
            "home-this-week" -> "This week"
            "stats-today" -> "Today"
            "stats-goal-met" -> "Goal met"
            "stats-duration-hours" -> "{hours} h"
            "stats-duration-hours-min" -> "{hours} h {minutes} min"
            "stats-duration-min" -> "{minutes} min"
            "stats-days" -> "{count} days"
            else -> id
        }

        override fun fmt(id: String, args: Map<String, String>): String =
            args.entries.fold(t(id)) { text, (key, value) -> text.replace("{$key}", value) }

        override fun count(id: String, count: Long): String = when (id) {
            "stats-days" -> if (count == 1L) "1 day" else "$count days"
            "stats-pages" -> if (count == 1L) "1 page" else "$count pages"
            else -> t(id)
        }
    }
}
