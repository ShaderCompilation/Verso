package app.versoreader.shared.settings

import app.versoreader.shared.core.AppLanguageState
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.i18n.stripAccents

/** One searchable setting, with every string already resolved in the app's language. */
data class SettingsSearchEntry(
    val target: SettingsTarget,
    val rowId: String = "",
    val name: String,
    val aliases: List<String> = emptyList(),
    val path: List<String> = emptyList(),
    val icon: SettingIcon? = null,
    val value: String = "",
    val toggle: Boolean = false,
    val checked: Boolean = false,
    /** False for a switch its own page shows greyed out. */
    val enabled: Boolean = true,
    val keywords: List<String> = emptyList(),
) {
    val pageId: String
        get() = when (val t = target) {
            is SettingsTarget.Page -> t.page.id
            SettingsTarget.Dictionaries -> "dictionaries"
        }

    val key: String get() = "$pageId|$rowId"

    val subtitle: String
        get() = listOf(path.filter { it.isNotBlank() }.joinToString(" › "), value)
            .filter { it.isNotBlank() }
            .joinToString(" · ")
}

/** A matched or unmatched piece of a setting's name, for highlighting. */
data class SearchTextPart(val text: String, val matched: Boolean)

// Letters Unicode doesn't decompose, so stripping accents leaves them.
private val wholeLetters = mapOf(
    'đ' to "d", 'ð' to "d", 'ø' to "o", 'ł' to "l", 'ħ' to "h", 'ŧ' to "t", 'ı' to "i",
    'æ' to "ae", 'œ' to "oe", 'þ' to "th", 'ß' to "ss",
)

/** Lower case without accents, so a query finds names written either way. */
internal fun searchFold(text: String): String {
    val lower = text.lowercase()
    if (lower.all { it.code < 128 }) return lower
    return buildString { stripAccents(lower).forEach { append(wholeLetters[it] ?: it) } }
}

private fun isWordChar(ch: Char): Boolean = ch.isLetterOrDigit()

private fun splitWords(text: String): List<String> {
    val out = mutableListOf<String>()
    val current = StringBuilder()
    fun flush() {
        if (current.isNotEmpty()) {
            out += current.toString()
            current.clear()
        }
    }
    for (ch in text) {
        if (isWordChar(ch)) current.append(ch) else flush()
    }
    flush()
    return out
}

/** Words a name or keyword text can start a query token with; hyphenated words are also kept whole. */
internal fun searchWords(text: String): List<String> {
    val folded = searchFold(text)
    val out = mutableListOf<String>()
    var start = 0
    for (index in folded.indices) {
        if (folded[index].isWhitespace()) {
            addWordPart(folded.substring(start, index), out)
            start = index + 1
        }
    }
    addWordPart(folded.substring(start), out)
    return out
}

private fun addWordPart(part: String, out: MutableList<String>) {
    if (part.isEmpty()) return
    val pieces = splitWords(part)
    if (pieces.size > 1) out += pieces.joinToString("")
    out += pieces
}

internal fun searchTokens(query: String): List<String> = splitWords(searchFold(query))

internal fun searchSettings(entries: List<SettingsSearchEntry>, query: String): List<SettingsSearchEntry> {
    val tokens = searchTokens(query)
    if (tokens.isEmpty()) return emptyList()
    return entries.withIndex().mapNotNull { (index, entry) ->
        val names = (listOf(entry.name) + entry.aliases).filter { it.isNotBlank() }.distinct()
        val nameSets = names.map(::searchWords).filter { it.isNotEmpty() }
            .ifEmpty { listOf(searchWords(entry.name)) }
        val keywordWords = entry.keywords.flatMap(::searchWords).distinct()
        fun startsName(token: String) = nameSets.any { set -> set.any { it.startsWith(token) } }
        fun startsKeyword(token: String) = keywordWords.any { it.startsWith(token) }
        val rank = when {
            tokens.all(::startsName) -> 0
            tokens.all { startsName(it) || startsKeyword(it) } -> 1
            else -> -1
        }
        if (rank < 0) null else index to (rank to entry)
    }.sortedWith(compareBy({ it.second.first }, { it.first })).map { it.second.second }
}

/** The prototype's popular choices, in its order; only entries that exist now appear. */
private val popularChoices = listOf(
    "text" to SettingIds.TextSize,
    "appearance" to "mode",
    "turns" to "tap-zones",
    "home-library" to "daily-goal",
    "sync" to "",
)

internal fun popularSettings(entries: List<SettingsSearchEntry>): List<SettingsSearchEntry> =
    popularChoices.mapNotNull { (pageId, rowId) ->
        entries.firstOrNull { it.pageId == pageId && it.rowId == rowId }
    }

/** Splits a name at letter and number runs and marks the longest matching token prefix in each. */
internal fun searchHighlight(name: String, tokens: List<String>): List<SearchTextPart> {
    if (name.isEmpty()) return emptyList()
    val parts = mutableListOf<String>()
    val current = StringBuilder()
    var word: Boolean? = null
    for (ch in name) {
        val isWord = isWordChar(ch)
        if (word != null && isWord != word) {
            parts += current.toString()
            current.clear()
        }
        word = isWord
        current.append(ch)
    }
    if (current.isNotEmpty()) parts += current.toString()
    val out = mutableListOf<SearchTextPart>()
    for (part in parts) {
        val folded = searchFold(part)
        val length = tokens.filter { it.isNotEmpty() && folded.startsWith(it) }
            .maxOfOrNull { it.length } ?: 0
        val matched = length.coerceAtMost(part.length)
        if (matched > 0) {
            out += SearchTextPart(part.substring(0, matched), true)
            if (matched < part.length) out += SearchTextPart(part.substring(matched), false)
        } else {
            out += SearchTextPart(part, false)
        }
    }
    return out
}

internal fun SettingRow.searchValue(strings: Strings): String = when (this) {
    is SettingPageRow -> value?.resolve(strings) ?: hint?.resolve(strings).orEmpty()
    is SettingChoice -> options.firstOrNull { it.value == selected }?.name?.resolve(strings)
        ?: unmatched?.resolve(strings) ?: selected
    is SettingSelect -> options.firstOrNull { it.value == selected }?.name?.resolve(strings) ?: selected
    is SettingRange -> strings.fmt(valueKey, mapOf(valueArg to value.toString()))
    is SettingStepper -> strings.fmt(valueKey, mapOf(valueArg to value.toString()))
    is SettingSwitch -> strings.t(if (checked) "settings-switch-on" else "settings-switch-off")
    is SettingInfo -> value.resolve(strings)
    is SettingLink -> hint?.resolve(strings) ?: url
    is SettingAction -> value?.resolve(strings) ?: hint?.resolve(strings).orEmpty()
    is SettingFolder -> hint?.resolve(strings).orEmpty()
    is SettingField -> value
    is SettingHeading, is SettingNote, is SettingParagraph, is SettingPreview -> ""
}

internal fun settingsSearchEntries(
    strings: Strings,
    settings: PhoneSettings?,
    fonts: List<BookFont> = emptyList(),
    origin: SettingsOrigin = SettingsOrigin(),
    language: AppLanguageState = AppLanguageState(),
    version: String = "",
    discovery: DiscoverySettings = DiscoverySettings(),
    limits: TextSettingsLimits? = null,
    goal: StatsGoal? = null,
    sync: SyncPageData = SyncPageData(),
    storyteller: StorytellerPageData = StorytellerPageData(),
): List<SettingsSearchEntry> {
    val entries = mutableListOf<SettingsSearchEntry>()
    val seen = mutableSetOf(SettingsPage.Root.id)

    fun resolveWords(id: String?): List<String> =
        id?.takeIf { it.isNotBlank() }?.let { listOf(strings.t(it)) }.orEmpty()

    fun pageEntry(
        target: SettingsTarget,
        title: SettingText,
        row: SettingPageRow,
        path: List<String>,
        groupIcon: SettingIcon?,
        extraKeywords: List<String> = emptyList(),
    ) {
        val name = title.resolve(strings)
        val rowName = row.name.resolve(strings)
        val aliases = if (rowName != name) listOf(rowName) else emptyList()
        entries += SettingsSearchEntry(
            target = target,
            name = name,
            aliases = aliases,
            path = path,
            icon = groupIcon,
            value = row.searchValue(strings),
            keywords = (resolveWords(row.words) + extraKeywords).distinct(),
        )
    }

    fun rowEntry(page: SettingsPage, row: SettingRow, path: List<String>, groupIcon: SettingIcon?) {
        val options = (row as? SettingChoice)?.options?.map { it.name.resolve(strings) }.orEmpty()
        entries += SettingsSearchEntry(
            target = SettingsTarget.Page(page),
            rowId = row.id,
            name = row.name.resolve(strings),
            path = path,
            icon = groupIcon,
            value = row.searchValue(strings),
            toggle = row is SettingSwitch,
            checked = (row as? SettingSwitch)?.checked == true,
            enabled = (row as? SettingSwitch)?.enabled != false,
            keywords = resolveWords(row.words) + options,
        )
    }

    fun addPage(page: SettingsPage, parentPath: List<String>, groupIcon: SettingIcon?, linkRow: SettingPageRow) {
        if (!seen.add(page.id)) return
        val data = settingsPage(page, settings, fonts, origin, language, version, discovery, limits, goal, sync, storyteller)
        val extraKeywords = if (page == SettingsPage.Typeface) {
            typefaceChoices(fonts, settings?.typography?.font.orEmpty()).map { it.name }
        } else {
            emptyList()
        }
        pageEntry(SettingsTarget.Page(page), data.title, linkRow, parentPath, groupIcon, extraKeywords)
        val childPath = parentPath + data.title.resolve(strings)
        for (row in data.rows) {
            when (row) {
                is SettingPageRow -> if (!row.shortcut) when (val target = row.target) {
                    is SettingsTarget.Page -> addPage(target.page, childPath, groupIcon, row)
                    SettingsTarget.Dictionaries -> pageEntry(target, row.name, row, childPath, groupIcon)
                }
                is SettingHeading, is SettingNote, is SettingParagraph, is SettingPreview -> Unit
                is SettingChoice, is SettingSelect, is SettingRange, is SettingStepper, is SettingSwitch, is SettingInfo,
                is SettingLink, is SettingAction, is SettingFolder, is SettingField,
                -> rowEntry(page, row, childPath, groupIcon)
            }
        }
    }

    val root = settingsPage(
        SettingsPage.Root, settings, fonts, origin, language, version, discovery, limits,
        sync = sync, storyteller = storyteller,
    )
    for (row in root.rows) {
        if (row !is SettingPageRow) continue
        when (val target = row.target) {
            is SettingsTarget.Page -> addPage(target.page, emptyList(), row.icon, row)
            SettingsTarget.Dictionaries -> pageEntry(target, row.name, row, emptyList(), row.icon)
        }
    }
    return entries
}
