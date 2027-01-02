package app.versoreader.shared.core

import uniffi.verso_mobile.StatsBar as RustStatsBar
import uniffi.verso_mobile.StatsBook as RustStatsBook
import uniffi.verso_mobile.StatsBookDetail as RustStatsBookDetail
import uniffi.verso_mobile.StatsBookStatus as RustStatsBookStatus
import uniffi.verso_mobile.StatsCalendar as RustStatsCalendar
import uniffi.verso_mobile.StatsCalendarDay as RustStatsCalendarDay
import uniffi.verso_mobile.StatsCalendarKind as RustStatsCalendarKind
import uniffi.verso_mobile.StatsDay as RustStatsDay
import uniffi.verso_mobile.StatsDayBook as RustStatsDayBook
import uniffi.verso_mobile.StatsGoal as RustStatsGoal
import uniffi.verso_mobile.StatsGoalKind as RustStatsGoalKind
import uniffi.verso_mobile.StatsHabits as RustStatsHabits
import uniffi.verso_mobile.StatsHome as RustStatsHome
import uniffi.verso_mobile.StatsOverview as RustStatsOverview
import uniffi.verso_mobile.StatsRead as RustStatsRead
import uniffi.verso_mobile.StatsSession as RustStatsSession
import uniffi.verso_mobile.StatsSpan as RustStatsSpan
import uniffi.verso_mobile.StatsTotals as RustStatsTotals

internal fun StatsSpan.toRust() = when (this) {
    StatsSpan.Week -> RustStatsSpan.WEEK
    StatsSpan.Month -> RustStatsSpan.MONTH
    StatsSpan.Year -> RustStatsSpan.YEAR
    StatsSpan.AllTime -> RustStatsSpan.ALL_TIME
}

private fun RustStatsSpan.toModel() = when (this) {
    RustStatsSpan.WEEK -> StatsSpan.Week
    RustStatsSpan.MONTH -> StatsSpan.Month
    RustStatsSpan.YEAR -> StatsSpan.Year
    RustStatsSpan.ALL_TIME -> StatsSpan.AllTime
}

private fun RustStatsBookStatus.toModel() = when (this) {
    RustStatsBookStatus.READING -> StatsBookStatus.Reading
    RustStatsBookStatus.FINISHED -> StatsBookStatus.Finished
    RustStatsBookStatus.REREADING -> StatsBookStatus.Rereading
    RustStatsBookStatus.DID_NOT_FINISH -> StatsBookStatus.DidNotFinish
}

private fun StatsGoalKind.toRust() = when (this) {
    StatsGoalKind.Time -> RustStatsGoalKind.TIME
    StatsGoalKind.Pages -> RustStatsGoalKind.PAGES
}

private fun RustStatsGoalKind.toModel() = when (this) {
    RustStatsGoalKind.TIME -> StatsGoalKind.Time
    RustStatsGoalKind.PAGES -> StatsGoalKind.Pages
}

internal fun StatsGoal.toRust() = RustStatsGoal(
    kind = kind.toRust(),
    minutes = minutes.coerceAtLeast(0).toUInt(),
    pages = pages.coerceAtLeast(0).toUInt(),
)

internal fun RustStatsGoal.toModel() = StatsGoal(kind.toModel(), minutes.toInt(), pages.toInt())

private fun RustStatsTotals.toModel() = StatsTotals(
    secs = secs.toLong(),
    minutes = minutes.toLong(),
    pages = pages.toLong(),
    wordsPerMin = wordsPerMin?.toInt(),
    listeningSecs = listeningSecs.toLong(),
    listeningMinutes = listeningMinutes.toLong(),
)

private fun RustStatsBar.toModel() = StatsBar(firstDay, lastDay, totals.toModel(), sessions.toInt())

internal fun RustStatsOverview.toModel() = StatsOverview(
    span = span.toModel(),
    firstDay = firstDay,
    lastDay = lastDay,
    hasOlder = hasOlder,
    hasNewer = hasNewer,
    totals = totals.toModel(),
    daysRead = daysRead.toInt(),
    booksFinished = booksFinished.toInt(),
    secsPerReadingDay = secsPerReadingDay.toLong(),
    bars = bars.map { it.toModel() },
    previous = previous.toModel(),
    previousSessions = previousSessions.toInt(),
    previousCovered = previousCovered,
    habits = habits.toModel(),
    currentStreak = currentStreak.toInt(),
    longestStreak = longestStreak.toInt(),
    week = week.toModel(),
    weekDaysRead = weekDaysRead.toInt(),
    today = today.toModel(),
    todayDay = todayDay,
    goal = goal.toModel(),
    goalDone = goalDone.toLong(),
    goalMetToday = goalMetToday,
    empty = empty,
    books = books.map { it.toModel() },
    listenOnly = listenOnly,
)

internal fun RustStatsHome.toModel() = StatsHome(
    goal = goal.toModel(),
    goalDone = goalDone.toLong(),
    goalMetToday = goalMetToday,
    todayIndex = todayIndex.toInt(),
    today = today.toModel(),
    week = week.toModel(),
    daysRead = daysRead.toInt(),
    days = days.map { it.toModel() },
    hasReading = hasReading,
    listenOnly = listenOnly,
)

internal fun RustStatsBook.toModel() = StatsBook(
    bookId = bookId,
    title = title,
    authors = authors,
    totals = totals.toModel(),
    sessions = sessions.toInt(),
    daysRead = daysRead.toInt(),
    firstReadDay = firstReadDay,
    lastReadDay = lastReadDay,
    finishedDays = finishedDays,
    finished = finished,
    status = status.toModel(),
    removed = removed,
)

private fun RustStatsHabits.toModel() = StatsHabits(
    sessions = sessions.toInt(),
    averageSessionSecs = averageSessionSecs.toLong(),
    longestSessionSecs = longestSessionSecs.toLong(),
    morningSecs = morningSecs.toLong(),
    afternoonSecs = afternoonSecs.toLong(),
    eveningSecs = eveningSecs.toLong(),
    nightSecs = nightSecs.toLong(),
    weekdaySecs = weekdaySecs.map { it.toLong() },
    bestDay = bestDay,
    bestDaySecs = bestDaySecs.toLong(),
    bestMonth = bestMonth,
    bestMonthSecs = bestMonthSecs.toLong(),
    bestYear = bestYear,
    bestYearSecs = bestYearSecs.toLong(),
)

internal fun RustStatsRead.toModel() = StatsRead(
    index = index.toInt(),
    firstDay = firstDay,
    lastDay = lastDay,
    finishDay = finishDay,
    ended = ended,
    totals = totals.toModel(),
    sessions = sessions.toInt(),
    daysRead = daysRead.toInt(),
    longestSessionSecs = longestSessionSecs.toLong(),
)

internal fun RustStatsBookDetail.toModel() = StatsBookDetail(book = book.toModel(), reads = reads.map { it.toModel() })

internal fun StatsCalendarKind.toRust() = when (this) {
    StatsCalendarKind.Month -> RustStatsCalendarKind.MONTH
    StatsCalendarKind.Year -> RustStatsCalendarKind.YEAR
}

private fun RustStatsCalendarKind.toModel() = when (this) {
    RustStatsCalendarKind.MONTH -> StatsCalendarKind.Month
    RustStatsCalendarKind.YEAR -> StatsCalendarKind.Year
}

private fun RustStatsCalendarDay.toModel() = StatsCalendarDay(
    day = day,
    weekday = weekday.toInt(),
    totals = totals.toModel(),
    shade = shade.toInt(),
    goalMet = goalMet,
)

internal fun RustStatsCalendar.toModel() = StatsCalendar(
    kind = kind.toModel(),
    firstDay = firstDay,
    lastDay = lastDay,
    hasOlder = hasOlder,
    hasNewer = hasNewer,
    lead = lead.toInt(),
    days = days.map { it.toModel() },
    books = books.map { it.toModel() },
    bookId = bookId,
)

private fun RustStatsSession.toModel() = StatsSession(
    bookId = bookId,
    title = title,
    start = start,
    end = end,
    totals = totals.toModel(),
)

private fun RustStatsDayBook.toModel() = StatsDayBook(
    bookId = bookId,
    title = title,
    totals = totals.toModel(),
    sessions = sessions.toInt(),
    start = start,
    end = end,
)

internal fun RustStatsDay.toModel() = StatsDay(
    day = day,
    totals = totals.toModel(),
    sessions = sessions.map { it.toModel() },
    books = books.map { it.toModel() },
    bookId = bookId,
    listened = listened.map { StatsListened(it.bookId, it.title, it.totals.toModel()) },
)
