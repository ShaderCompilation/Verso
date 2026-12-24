package app.versoreader.shared.design

import android.text.format.DateFormat
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalConfiguration
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.GregorianCalendar
import java.util.Locale

internal actual fun nowSeconds(): Long = System.currentTimeMillis() / 1000

@Composable
internal actual fun shortDate(created: String): String {
    val locale = LocalConfiguration.current.locales[0]
    return remember(created, locale) { formatShortDate(created, locale) }
}

/** The platform's day-and-month pattern, ordered for [locale] ("18 Dec", "18 dic"). */
private fun formatShortDate(created: String, locale: Locale): String {
    val day = entryDay(created) ?: return created
    val skeleton = if (shortDateNeedsYear(day, Calendar.getInstance().get(Calendar.YEAR))) {
        "dMMMyyyy"
    } else {
        "dMMM"
    }
    val pattern = DateFormat.getBestDateTimePattern(locale, skeleton)
    // Noon keeps a day on the same date through a timezone's midnight shift.
    val date = GregorianCalendar(day.year, day.month - 1, day.day, 12, 0).time
    return SimpleDateFormat(pattern, locale).format(date)
}