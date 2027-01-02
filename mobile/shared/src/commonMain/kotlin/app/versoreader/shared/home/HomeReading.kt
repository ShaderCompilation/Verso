package app.versoreader.shared.home

import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.StatsHome
import app.versoreader.shared.core.StatsTotals
import app.versoreader.shared.core.Strings
import app.versoreader.shared.stats.countedListening
import app.versoreader.shared.stats.countedMinutes
import app.versoreader.shared.stats.duration

/** What Home's weekly statistics card shows in each state. */
internal sealed interface HomeReadingTotal {
    data object StartReading : HomeReadingTotal
    data class Week(val minutes: Long, val days: Int) : HomeReadingTotal

    /** The week's listening, for someone who has read nothing. */
    data class Listened(val minutes: Long) : HomeReadingTotal
    data class Goal(val kind: StatsGoalKind, val done: Long, val target: Int, val met: Boolean) : HomeReadingTotal
}

internal data class HomeReadingDisplay(
    val useTodayLabel: Boolean,
    val total: HomeReadingTotal,
    /** Monday to Sunday in the goal's measure, or minutes when there is no goal. */
    val dayAmounts: List<Long>,
    /** The part of each day's amount that is listening, stacked on the reading; all 0 in pages. */
    val dayListening: List<Long>,
    val todayIndex: Int,
    val goalTarget: Int,
    /** The tallest bar or goal line, at least 1. */
    val maxAmount: Long,
) {
    val labelKey: String get() = if (useTodayLabel) "stats-today" else "home-this-week"
}

/**
 * Applies the card's rules to the core's weekly summary: with a goal and
 * anything counted toward it today it shows today's progress, as the core
 * counts it; otherwise the week's time, read and listened, and its days
 * (or "Start reading" before any session, and the week's
 * listening for someone who only listens). Measure is time with no goal.
 */
internal fun homeReadingDisplay(home: StatsHome): HomeReadingDisplay {
    val measureTime = home.goal.target == 0 || home.goal.kind == StatsGoalKind.Time
    // A listener's bars are nothing but listening, so nothing is stacked apart.
    val stacked = measureTime && !home.listenOnly
    val amount = { totals: StatsTotals -> if (measureTime) totals.countedMinutes else totals.pages }
    val goal = home.goal.target
    val useToday = goal > 0 && home.goalDone > 0
    val total = when {
        useToday -> HomeReadingTotal.Goal(home.goal.kind, home.goalDone, goal, home.goalMetToday)
        home.listenOnly -> HomeReadingTotal.Listened(home.week.listeningMinutes)
        home.hasReading -> HomeReadingTotal.Week(home.week.countedMinutes, home.daysRead)
        else -> HomeReadingTotal.StartReading
    }
    val days = List(DAYS_IN_WEEK) { index -> home.days.getOrNull(index)?.let(amount) ?: 0L }
    val listening = List(DAYS_IN_WEEK) { index ->
        home.days.getOrNull(index)?.takeIf { stacked }?.countedListening ?: 0L
    }
    val maxAmount = maxOf(1L, goal.toLong(), days.maxOrNull() ?: 0L)
    return HomeReadingDisplay(
        useTodayLabel = useToday,
        total = total,
        dayAmounts = days,
        dayListening = listening,
        todayIndex = home.todayIndex.coerceIn(0, DAYS_IN_WEEK - 1),
        goalTarget = goal,
        maxAmount = maxAmount,
    )
}

internal data class HomeReadingLine(val main: String, val detail: String? = null)

/** Formats the card's value for the interface language. */
internal fun Strings.homeReadingLine(display: HomeReadingDisplay): HomeReadingLine = when (val total = display.total) {
    HomeReadingTotal.StartReading -> HomeReadingLine(t("home-start-reading"))
    is HomeReadingTotal.Listened -> HomeReadingLine(duration(total.minutes), "· ${t("home-listened")}")
    is HomeReadingTotal.Week -> HomeReadingLine(duration(total.minutes), "· ${count("stats-days", total.days.toLong())}")
    is HomeReadingTotal.Goal -> if (total.met) {
        HomeReadingLine(readingUnit(total.kind, total.done), "✓ ${t("stats-goal-met")}")
    } else {
        HomeReadingLine("${total.done} / ${readingUnit(total.kind, total.target.toLong())}")
    }
}

private fun Strings.readingUnit(kind: StatsGoalKind, value: Long): String = when (kind) {
    StatsGoalKind.Time -> fmt("stats-duration-min", mapOf("minutes" to value.toString()))
    StatsGoalKind.Pages -> count("stats-pages", value)
}

internal const val DAYS_IN_WEEK = 7
