package app.versoreader.shared.design

import androidx.compose.runtime.Composable

/** The day a saved entry was made, from the core's local "YYYY-MM-DD HH:MM" time. */
internal data class EntryDay(val year: Int, val month: Int, val day: Int)

private val entryDayPattern = Regex("""(\d{4})-(\d{2})-(\d{2})""")

/** [created] as its day, or null when the core didn't shape it as a date. */
internal fun entryDay(created: String): EntryDay? {
    val match = entryDayPattern.find(created) ?: return null
    val (year, month, day) = match.destructured
    return EntryDay(year.toInt(), month.toInt(), day.toInt())
}

/** Whether a short date needs its year: only for a day outside [currentYear]. */
internal fun shortDateNeedsYear(day: EntryDay, currentYear: Int): Boolean = day.year != currentYear

/**
 * A saved entry's local time as the interface locale's short date ("18 Dec"),
 * with the year only when the entry isn't from this year. Anything the core
 * didn't shape as a date is shown as it came.
 */
@Composable
internal expect fun shortDate(created: String): String

/** The current Unix time in seconds, for "5 min ago" lines. */
internal expect fun nowSeconds(): Long
