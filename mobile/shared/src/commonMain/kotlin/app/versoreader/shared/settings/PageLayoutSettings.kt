package app.versoreader.shared.settings

import app.versoreader.shared.core.BarItem
import app.versoreader.shared.core.BarSettings
import app.versoreader.shared.core.PageNumberSource
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ProgressLineMode
import app.versoreader.shared.core.ProgressScope
import app.versoreader.shared.core.ReaderChrome
import app.versoreader.shared.core.Strings
import app.versoreader.shared.stats.duration

/** The header and footer items the phone offers, in the prototype's order. */
enum class ReaderBarField(val settingValue: String, val nameKey: String) {
    Nothing("nothing", "settings-layout-field-nothing"),
    Title("title", "settings-layout-field-title"),
    Author("author", "settings-layout-field-author"),
    Chapter("chapter", "settings-layout-field-chapter"),
    Page("page", "settings-layout-field-page"),
    PageAndTotal("page_total", "settings-layout-field-page-total"),
    PagesLeftInChapter("pages_left", "settings-layout-field-pages-left"),
    ChapterTime("chapter_time", "settings-layout-field-chapter-time"),
    BookTime("book_time", "settings-layout-field-book-time"),
    Percentage("percent", "settings-layout-field-percentage"),
    Clock("clock", "settings-layout-field-clock"),
    Battery("battery", "settings-layout-field-battery");

    /**
     * The canonical core item stored for this field. Clock uses Clock24h but
     * the phone always formats it in the device's 12/24-hour choice.
     */
    val coreItem: BarItem?
        get() = when (this) {
            Nothing -> null
            Title -> BarItem.BookTitle
            Author -> BarItem.Author
            Chapter -> BarItem.ChapterTitle
            Page -> BarItem.Page
            PageAndTotal -> BarItem.PageTotal
            PagesLeftInChapter -> BarItem.PagesLeft
            ChapterTime -> BarItem.TimeLeftChapter
            BookTime -> BarItem.TimeLeftBook
            Percentage -> BarItem.Percent
            Clock -> BarItem.Clock24h
            Battery -> BarItem.Battery
        }
}

/** How an older or other-app stored slot maps to the phone's fields. */
internal fun BarItem?.toReaderBarField(): ReaderBarField = when (this) {
    null -> ReaderBarField.Nothing
    BarItem.BookTitle -> ReaderBarField.Title
    BarItem.Author -> ReaderBarField.Author
    BarItem.ChapterTitle -> ReaderBarField.Chapter
    BarItem.Page -> ReaderBarField.Page
    BarItem.PageTotal, BarItem.BookPage, BarItem.PageInChapter -> ReaderBarField.PageAndTotal
    BarItem.PagesLeft, BarItem.ChapterPagesLeft -> ReaderBarField.PagesLeftInChapter
    BarItem.TimeLeftChapter -> ReaderBarField.ChapterTime
    BarItem.TimeLeftBook -> ReaderBarField.BookTime
    BarItem.Percent -> ReaderBarField.Percentage
    BarItem.Clock24h, BarItem.Clock12h -> ReaderBarField.Clock
    BarItem.Battery -> ReaderBarField.Battery
}

internal fun readerBarFieldFromSettingValue(value: String): ReaderBarField? =
    ReaderBarField.entries.firstOrNull { it.settingValue == value }

/** Progress bar choices as the phone shows them. */
enum class ProgressBarStyle(val settingValue: String, val nameKey: String) {
    Off("off", "settings-layout-progress-off"),
    Continuous("continuous", "settings-layout-progress-continuous"),
    Chapters("chapters", "settings-layout-progress-chapters"),
}

internal fun progressBarStyleFromSettingValue(value: String): ProgressBarStyle? =
    ProgressBarStyle.entries.firstOrNull { it.settingValue == value }

/** The margins a side can have, in millimetres (core `page_layout`). */
internal val MARGIN_RANGE_MM = 0..20

/** The footer fields tapped to cycle, in the prototype's order. */
internal val footerCycle = listOf(
    ReaderBarField.ChapterTime,
    ReaderBarField.PagesLeftInChapter,
    ReaderBarField.PageAndTotal,
    ReaderBarField.Percentage,
    ReaderBarField.BookTime,
    ReaderBarField.Chapter,
)

/**
 * The next field after [this] in the footer cycle. A field outside the cycle
 * enters at Chapter time; Nothing disables the tap and stays put.
 */
internal fun ReaderBarField.cycledForFooter(): ReaderBarField {
    if (this == ReaderBarField.Nothing) return ReaderBarField.Nothing
    val index = footerCycle.indexOf(this)
    return footerCycle[(index + 1) % footerCycle.size]
}

internal val PhoneSettings.headerField: ReaderBarField
    get() = if (!pageLayout.top.on) {
        ReaderBarField.Nothing
    } else {
        // Legacy phone files may hold items in the other slots; the phone has
        // one header field, centred, so read the first stored item.
        (pageLayout.top.center ?: pageLayout.top.left ?: pageLayout.top.right).toReaderBarField()
    }

internal val PhoneSettings.footerLeftField: ReaderBarField
    get() = if (pageLayout.bottom.on) pageLayout.bottom.left.toReaderBarField() else ReaderBarField.Nothing

internal val PhoneSettings.footerRightField: ReaderBarField
    get() = if (pageLayout.bottom.on) pageLayout.bottom.right.toReaderBarField() else ReaderBarField.Nothing

internal val PhoneSettings.progressBarStyle: ProgressBarStyle
    get() = when {
        pageLayout.progress == ProgressLineMode.Off -> ProgressBarStyle.Off
        pageLayout.chapterMarks -> ProgressBarStyle.Chapters
        else -> ProgressBarStyle.Continuous
    }

internal fun PhoneSettings.withHeaderField(field: ReaderBarField): PhoneSettings = copy(
    pageLayout = pageLayout.copy(
        top = BarSettings(on = field != ReaderBarField.Nothing, left = null, center = field.coreItem, right = null),
    ),
)

/** Sets one footer side, mapping both sides to canonical phone items and deriving the bar's on state. */
internal fun PhoneSettings.withFooterField(left: Boolean, field: ReaderBarField): PhoneSettings {
    val leftField = if (left) field else footerLeftField
    val rightField = if (left) footerRightField else field
    val leftItem = leftField.coreItem
    val rightItem = rightField.coreItem
    return copy(
        pageLayout = pageLayout.copy(
            bottom = BarSettings(
                on = leftItem != null || rightItem != null,
                left = leftItem,
                center = null,
                right = rightItem,
            ),
        ),
    )
}

internal fun PhoneSettings.withCycledFooter(left: Boolean): PhoneSettings {
    val current = if (left) footerLeftField else footerRightField
    val next = current.cycledForFooter()
    if (next == current) return this
    return withFooterField(left, next)
}

internal fun PhoneSettings.withProgressStyle(style: ProgressBarStyle): PhoneSettings = copy(
    pageLayout = pageLayout.copy(
        progress = if (style == ProgressBarStyle.Off) ProgressLineMode.Off else ProgressLineMode.Bottom,
        chapterMarks = style == ProgressBarStyle.Chapters,
    ),
)

internal fun PhoneSettings.withProgressScope(scope: ProgressScope): PhoneSettings = copy(progressScope = scope)

internal fun PhoneSettings.withPageNumbers(source: PageNumberSource): PhoneSettings = copy(pageNumbers = source)

internal fun PhoneSettings.withTwoPages(enabled: Boolean): PhoneSettings = copy(
    pageLayout = pageLayout.copy(twoPages = enabled),
)

/** Sets the margin the row [rowId] stands for; any other row changes nothing. */
internal fun PhoneSettings.withMargin(rowId: String, value: Int): PhoneSettings {
    val mm = value.coerceIn(MARGIN_RANGE_MM)
    return when (rowId) {
        SettingIds.MarginSides -> copy(pageLayout = pageLayout.copy(marginsSides = mm))
        SettingIds.MarginTop -> copy(pageLayout = pageLayout.copy(marginsTop = mm))
        SettingIds.MarginBottom -> copy(pageLayout = pageLayout.copy(marginsBottom = mm))
        else -> this
    }
}

/** Whole-book and chapter fallback fractions for a sample with no open book. */
internal const val PREVIEW_BOOK_PROGRESS = 4_200
internal const val PREVIEW_CHAPTER_PROGRESS = 3_300
internal val PREVIEW_TICKS = listOf(2_200, 5_100, 7_800)

/**
 * Words one header, footer or preview item. With no open book ([placeholder])
 * it shows the localized field name; otherwise the open book's value.
 */
internal fun readerBarText(
    field: ReaderBarField,
    chrome: ReaderChrome?,
    strings: Strings,
    clockText: String = "",
    batteryPercent: Int? = null,
    placeholder: Boolean = false,
): String {
    if (field == ReaderBarField.Nothing) return ""
    if (placeholder || chrome == null) return strings.t(field.nameKey)
    return when (field) {
        ReaderBarField.Nothing -> ""
        ReaderBarField.Title -> chrome.title.ifBlank { strings.t("reader-book-fallback") }
        ReaderBarField.Author -> chrome.authors.trim()
        ReaderBarField.Chapter -> chrome.chapter.ifBlank { chrome.title.ifBlank { strings.t("reader-book-fallback") } }
        ReaderBarField.Page -> if (chrome.pageLabel.isBlank()) "" else
            strings.fmt("reader-bar-page", mapOf("page" to chrome.pageLabel))
        ReaderBarField.PageAndTotal -> chrome.pageTotalLabel
        ReaderBarField.PagesLeftInChapter -> strings.count("reader-bar-pages-left", chrome.pagesLeftChapter.toLong())
        ReaderBarField.ChapterTime -> timeLeftText(chrome.chapterMinutes, strings)
        ReaderBarField.BookTime -> timeLeftText(chrome.bookMinutes, strings)
        ReaderBarField.Percentage -> strings.fmt("reading-progress", mapOf("percent" to chrome.percent.toString()))
        ReaderBarField.Clock -> clockText
        ReaderBarField.Battery -> batteryPercent?.let {
            strings.fmt("reader-bar-battery", mapOf("percent" to it.toString()))
        }.orEmpty()
    }
}

private fun timeLeftText(minutes: Int, strings: Strings): String =
    strings.fmt("reader-bar-time-left", mapOf("time" to strings.duration(minutes.toLong())))

/** Short footer summary for the Reading row. */
internal fun PhoneSettings.footerSummaryKeys(): List<String> =
    listOf(footerLeftField, footerRightField)
        .filter { it != ReaderBarField.Nothing }
        .map { it.nameKey }