package app.versoreader

import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.os.LocaleList
import java.io.File
import java.io.InputStream
import java.time.LocalDate
import java.util.Locale
import java.util.Properties

/**
 * Debug-only harness for deterministic scenarios and display overrides.
 *
 * All scenario state lives under `noBackupFilesDir/verso-debug/` so the user's
 * real `filesDir` and `cacheDir` are never modified or backed up. Release
 * builds compile against `src/release/.../DebugHarness.kt`, which ignores all
 * extras and contains no scenario definitions or fixture assets.
 */
internal object DebugHarness {
    const val EXTRA_SCENARIO = "verso.debug.scenario"
    const val EXTRA_RESET = "verso.debug.reset"
    const val EXTRA_LOCALE = "verso.debug.locale"
    const val EXTRA_THEME = "verso.debug.theme"
    const val EXTRA_REDUCED_MOTION = "verso.debug.reduced_motion"

    const val isScenarioControlAvailable: Boolean = true

    private const val DEBUG_DIR = "verso-debug"
    private const val ACTIVE_FILE = "active.properties"
    private const val SCENARIOS_DIR = "scenarios"
    private const val FIXTURE_ASSET_DIR = "debug-fixtures"

    private const val KEY_SCENARIO = "scenario"
    private const val KEY_LOCALE = "locale"
    private const val KEY_THEME = "theme"
    private const val KEY_REDUCED_MOTION = "reduced_motion"

    fun resolveStorage(context: Context): StorageDirs {
        val state = readState(debugRoot(context))
        val scenario = state.scenario?.let(::parseScenario)
        if (scenario == null) {
            return StorageDirs(context.filesDir, context.cacheDir, context.noBackupFilesDir, isolated = false)
        }
        val dir = scenarioDir(debugRoot(context), scenario.canonicalName)
        return StorageDirs(File(dir, "files"), File(dir, "cache"), File(dir, "no_backup"), isolated = true)
    }

    fun displayOverrides(context: Context): DisplayOverrides {
        val state = readState(debugRoot(context))
        return DisplayOverrides(
            localeTag = state.localeTag,
            theme = state.theme,
            reducedMotion = state.reducedMotion,
        )
    }

    fun onLaunchIntent(context: Context, intent: Intent?): LaunchResult {
        if (intent == null) return LaunchResult()
        val hasScenario = intent.hasExtra(EXTRA_SCENARIO)
        val hasLocale = intent.hasExtra(EXTRA_LOCALE)
        val hasTheme = intent.hasExtra(EXTRA_THEME)
        val hasReducedMotion = intent.hasExtra(EXTRA_REDUCED_MOTION)
        if (!hasScenario && !hasLocale && !hasTheme && !hasReducedMotion) {
            return LaunchResult()
        }

        val root = debugRoot(context)
        val previous = readState(root)
        var nextScenario = previous.scenario
        var nextLocale = previous.localeTag
        var nextTheme = previous.theme
        var nextReducedMotion = previous.reducedMotion
        var storageChanged = false

        if (hasScenario) {
            val raw = intent.getStringExtra(EXTRA_SCENARIO)?.trim()?.lowercase(Locale.ROOT).orEmpty()
            if (raw.isEmpty() || raw == "normal" || raw == "none" || raw == "off") {
                storageChanged = previous.scenario != null
                nextScenario = null
                if (!hasLocale) nextLocale = null
                if (!hasTheme) nextTheme = null
                if (!hasReducedMotion) nextReducedMotion = null
            } else {
                val parsed = parseScenario(raw)
                if (parsed != null) {
                    val reset = intent.getBooleanExtra(EXTRA_RESET, true)
                    val target = scenarioDir(root, parsed.canonicalName)
                    if (reset || !File(target, "files").isDirectory) {
                        DebugScenarioSeeder(
                            assetOpener = { asset -> context.assets.open("$FIXTURE_ASSET_DIR/$asset") },
                            scenarioRoot = target,
                        ).seed(parsed)
                        storageChanged = true
                    } else if (previous.scenario != parsed.canonicalName) {
                        storageChanged = true
                    }
                    nextScenario = parsed.canonicalName
                }
            }
        }

        if (hasLocale) {
            val raw = intent.getStringExtra(EXTRA_LOCALE)?.trim().orEmpty()
            nextLocale = if (raw.isEmpty() || raw.equals("system", ignoreCase = true)) null else raw
        }

        if (hasTheme) {
            val raw = intent.getStringExtra(EXTRA_THEME)?.trim()?.lowercase(Locale.ROOT).orEmpty()
            nextTheme = when (raw) {
                "light", "dark" -> raw
                else -> null
            }
        }

        if (hasReducedMotion) {
            nextReducedMotion = intent.getBooleanExtra(EXTRA_REDUCED_MOTION, false)
        }

        val next = PersistedDebugState(
            scenario = nextScenario,
            localeTag = nextLocale,
            theme = nextTheme,
            reducedMotion = nextReducedMotion,
        )
        writeState(root, next)
        val displayChanged = next.localeTag != previous.localeTag ||
            next.theme != previous.theme ||
            next.reducedMotion != previous.reducedMotion
        return LaunchResult(
            storageChanged = storageChanged,
            displayChanged = displayChanged,
            handled = true,
        )
    }

    fun applyActivityOverrides(base: Context): Context {
        val tag = displayOverrides(base).localeTag ?: return base
        val locale = Locale.forLanguageTag(tag)
        if (locale.language.isEmpty()) return base
        val config = Configuration(base.resources.configuration)
        config.setLocales(LocaleList(locale))
        config.setLayoutDirection(locale)
        return base.createConfigurationContext(config)
    }

    private fun debugRoot(context: Context): File = File(context.noBackupFilesDir, DEBUG_DIR)

    private fun scenarioDir(root: File, name: String): File = File(File(root, SCENARIOS_DIR), name)

    private fun readState(root: File): PersistedDebugState {
        val file = File(root, ACTIVE_FILE)
        if (!file.isFile) return PersistedDebugState()
        val props = Properties()
        runCatching { file.inputStream().use { props.load(it) } }
        return PersistedDebugState(
            scenario = props.getProperty(KEY_SCENARIO)?.takeIf { it.isNotBlank() },
            localeTag = props.getProperty(KEY_LOCALE)?.takeIf { it.isNotBlank() },
            theme = props.getProperty(KEY_THEME)?.takeIf { it.isNotBlank() },
            reducedMotion = props.getProperty(KEY_REDUCED_MOTION)?.toBooleanStrictOrNull(),
        )
    }

    private fun writeState(root: File, state: PersistedDebugState) {
        val file = File(root, ACTIVE_FILE)
        if (state.isEmpty) {
            file.delete()
            return
        }
        root.mkdirs()
        val props = Properties()
        state.scenario?.let { props.setProperty(KEY_SCENARIO, it) }
        state.localeTag?.let { props.setProperty(KEY_LOCALE, it) }
        state.theme?.let { props.setProperty(KEY_THEME, it) }
        state.reducedMotion?.let { props.setProperty(KEY_REDUCED_MOTION, it.toString()) }
        val tmp = File(root, "$ACTIVE_FILE.tmp")
        tmp.outputStream().use { props.store(it, "Verso debug scenario state") }
        if (!tmp.renameTo(file)) {
            tmp.copyTo(file, overwrite = true)
            tmp.delete()
        }
    }

    private data class PersistedDebugState(
        val scenario: String? = null,
        val localeTag: String? = null,
        val theme: String? = null,
        val reducedMotion: Boolean? = null,
    ) {
        val isEmpty: Boolean
            get() = scenario == null && localeTag == null && theme == null && reducedMotion == null
    }
}

/** Deterministic debug scenarios (extended alongside feature phases). */
internal enum class DebugScenario(val canonicalName: String) {
    Home("home"),
    Empty("empty"),
    Single("single"),
    FirstLaunch("first-launch"),
    Notes("notes"),

    /** Dune on its last pages with its next volume unread, as the mockup's finish scenario. */
    LastPages("last-pages"),

    /** Folders with none, one, two and three books, and one mixing covered and plain books. */
    Folders("folders"),

    /** A year of reading across the Home books, for the statistics screens. */
    Stats("stats"),
}

internal fun parseScenario(raw: String): DebugScenario? = when (raw.trim().lowercase(Locale.ROOT)) {
    "home", "default" -> DebugScenario.Home
    "empty" -> DebugScenario.Empty
    "single" -> DebugScenario.Single
    "first-launch" -> DebugScenario.FirstLaunch
    "notes" -> DebugScenario.Notes
    "last-pages", "finish" -> DebugScenario.LastPages
    "folders", "covers" -> DebugScenario.Folders
    "stats", "statistics" -> DebugScenario.Stats
    else -> null
}

internal data class SeedBookSpec(
    val assetName: String,
    val relativePath: String,
    val progressBp: Int,
    val lastOpenedEpochSec: Long,
)

/**
 * Seeds a scenario directory cleanly from fixture assets. Kept free of Android
 * framework types so unit tests can verify repeatability and isolation directly.
 */
/**
 * What a new install saves where it differs from what a file's missing keys
 * read as, so captures of the default look show it.
 */
private val seededSettings = """
    {
      "first_launch_done": true,
      "typography": {"font": "Literata", "book_margins": false},
      "page_layout": {
        "top": {"on": false, "slots": [null, null, null]},
        "bottom": {"on": true, "slots": ["chapter_title", null, "time_left_chapter"]},
        "progress": "bottom",
        "chapter_marks": false,
        "two_pages": false,
        "margins": {"sides": 3, "top": 3, "bottom": 7},
        "standalone_line": true
      },
      "page_numbers": "book",
      "hide_notes": true,
      "volume_buttons": true
    }
""".trimIndent()

/** Escapes [text] for a JSON string value. */
private fun jsonString(text: String): String = buildString {
    append('"')
    for (ch in text) {
        when (ch) {
            '"' -> append("\\\"")
            '\\' -> append("\\\\")
            '\n' -> append("\\n")
            '\r' -> append("\\r")
            '\t' -> append("\\t")
            else -> if (ch < ' ') append("\\u%04x".format(ch.code)) else append(ch)
        }
    }
    append('"')
}

internal class DebugScenarioSeeder(
    private val assetOpener: (String) -> InputStream,
    private val scenarioRoot: File,
) {
    fun seed(scenario: DebugScenario): List<String> {
        if (scenarioRoot.exists()) {
            check(scenarioRoot.deleteRecursively()) { "cannot clear $scenarioRoot" }
        }
        val filesDir = File(scenarioRoot, "files")
        val cacheDir = File(scenarioRoot, "cache")
        val booksDir = File(filesDir, "books")
        val bookStatesDir = File(filesDir, "verso/books")
        check(booksDir.mkdirs() || booksDir.isDirectory) { "cannot create $booksDir" }
        check(bookStatesDir.mkdirs() || bookStatesDir.isDirectory) { "cannot create $bookStatesDir" }
        check(cacheDir.mkdirs() || cacheDir.isDirectory) { "cannot create $cacheDir" }

        if (scenario != DebugScenario.FirstLaunch) {
            File(filesDir, "verso/settings.json").writeText(seededSettings)
        }
        if (scenario == DebugScenario.Folders) {
            // An empty folder, so the Folders tab shows its larger drawing.
            check(File(booksDir, "Empty").mkdirs() || File(booksDir, "Empty").isDirectory) {
                "cannot create the empty folder"
            }
        }
        val specs = specsFor(scenario)
        val ids = mutableListOf<String>()
        val idsByPath = mutableMapOf<String, String>()
        for (spec in specs) {
            val dest = File(booksDir, spec.relativePath)
            dest.parentFile?.mkdirs()
            assetOpener(spec.assetName).use { input ->
                dest.outputStream().use { output -> input.copyTo(output) }
            }
            val id = bookIdWithSize(dest.name, dest.length())
            ids += id
            idsByPath[spec.relativePath] = id
            if (spec.lastOpenedEpochSec > 0 || spec.progressBp > 0) {
                // Continue reading requires a position. Each fixture has two chapters of 18 paragraphs.
                val paragraph = (spec.progressBp * 36 / 10_000).coerceIn(0, 35)
                val position = "/body[1]/DocFragment[${paragraph / 18 + 1}]/body[1]/p[${paragraph % 18 + 1}]/text()[1].0"
                val json = """{"position":"$position","progress":${spec.progressBp},"last_opened":${spec.lastOpenedEpochSec}}"""
                File(bookStatesDir, "$id.json").writeText(json)
            }
        }
        if (scenario == DebugScenario.Notes) {
            seedAnnotations(filesDir, idsByPath)
        }
        if (scenario == DebugScenario.LastPages) {
            idsByPath["Fiction/Science fiction/Dune/dune.epub"]?.let { seedReading(filesDir, it) }
        }
        if (scenario == DebugScenario.Stats) {
            seedStatsHistory(filesDir, idsByPath)
        }
        return ids
    }

    /**
     * The stats scenario's reading history: sessions over the last year or
     * so, relative to today, so the Overview has a week, months, a previous
     * period to compare with, habits and records to show.
     */
    private fun seedStatsHistory(filesDir: File, idsByPath: Map<String, String>) {
        val dir = File(filesDir, "verso/stats")
        check(dir.mkdirs() || dir.isDirectory) { "cannot create $dir" }
        val today = LocalDate.now()
        val books = listOf(
            "Fiction/the-waves.epub",
            "Fiction/Science fiction/Dune/dune.epub",
            "Classics/the-secret-garden.epub",
            "Classics/the-odyssey.epub",
        ).mapNotNull { idsByPath[it] }
        check(books.size == 4) { "the stats scenario needs its four books" }
        val sessionsByYear = sortedMapOf<Int, MutableList<String>>()
        var id = 0L
        for (back in 400 downTo 0) {
            val day = today.minusDays(back.toLong())
            // Rest days keep streaks and the calendar honest.
            if (back % 7 == 3 || back % 11 == 5) continue
            val count = if (back % 9 == 0) 2 else 1
            for (n in 0 until count) {
                val book = books[(back + n) % books.size]
                val startHour = 7 + (back * 3 + n * 5) % 15
                val startMinute = (back * 13 + n * 25) % 60
                val minutes = 12L + (back * 7 + n * 17) % 45
                val start = day.toEpochDay() * 86_400L + startHour * 3_600L + startMinute * 60L
                id += 1
                sessionsByYear.getOrPut(day.year) { mutableListOf() } +=
                    """{"id":$id,"book_id":"$book","date":"$day","start":$start,""" +
                    """"end":${start + minutes * 60L},"tz_offset_mins":0,""" +
                    """"secs":${minutes * 60L},"pages":${minutes * 2},""" +
                    """"chars":${minutes * 1500},"timed_secs":${minutes * 60L}}"""
            }
        }
        // A book deleted from the library: its reading state is gone, its
        // statistics stay, so the Books tab lists it marked Removed.
        val gone = "gone-book"
        for (back in listOf(35L, 21L, 7L)) {
            val day = today.minusDays(back)
            val start = day.toEpochDay() * 86_400L + 20 * 3_600L
            val minutes = 20L + back
            id += 1
            sessionsByYear.getOrPut(day.year) { mutableListOf() } +=
                """{"id":$id,"book_id":"$gone","date":"$day","start":$start,""" +
                """"end":${start + minutes * 60L},"tz_offset_mins":0,""" +
                """"secs":${minutes * 60L},"pages":${minutes * 2},""" +
                """"chars":${minutes * 1500},"timed_secs":${minutes * 60L}}"""
        }
        for ((year, sessions) in sessionsByYear) {
            File(dir, "$year.json").writeText("""{"version":1,"sessions":[${sessions.joinToString(",")}]}""")
        }
        // One book finished once and another twice, so finishes and rereads
        // show; every book is named, so no day or month list says Untitled.
        val waves = idsByPath.getValue("Fiction/the-waves.epub")
        val dune = idsByPath.getValue("Fiction/Science fiction/Dune/dune.epub")
        val secret = idsByPath.getValue("Classics/the-secret-garden.epub")
        val odyssey = idsByPath.getValue("Classics/the-odyssey.epub")
        File(dir, "books.json").writeText(
            """{"version":1,"books":{""" +
                """"$waves":{"title":"The Waves","authors":"Virginia Woolf","finished":true,""" +
                """"finished_dates":["${today.minusDays(40)}"]},""" +
                """"$dune":{"title":"Dune","authors":"Frank Herbert","finished":true,""" +
                """"finished_dates":["${today.minusDays(200)}","${today.minusDays(60)}"]},""" +
                """"$secret":{"title":"The Secret Garden","authors":"Frances Hodgson Burnett",""" +
                """"finished":false,"finished_dates":[]},""" +
                """"$odyssey":{"title":"The Odyssey","authors":"Homer","finished":false,""" +
                """"finished_dates":[]},""" +
                """"$gone":{"title":"The Vanished Volume","authors":"A. Nomad","finished":true,""" +
                """"finished_dates":["${today.minusDays(7)}"]}""" +
                """}}""",
        )
        // Dune's reading state agrees with its finish record, so the Books
        // tab shows it Finished; The Waves is read again and shows Rereading.
        val duneState = File(filesDir, "verso/books/$dune.json")
        if (duneState.isFile) {
            duneState.writeText(duneState.readText().removeSuffix("}") + ""","finished":true}""")
        }
    }

    /**
     * The last-pages scenario's reading history: two sittings of Dune before it
     * is finished, so the finish page's figures and dates come from sessions
     * the stats model really reads. Dune Messiah stays unread.
     */
    private fun seedReading(filesDir: File, bookId: String) {
        val dir = File(filesDir, "verso/stats")
        check(dir.mkdirs() || dir.isDirectory) { "cannot create $dir" }
        val sessions = lastPagesSittings.mapIndexed { index, sitting ->
            val start = LocalDate.parse(sitting.day).toEpochDay() * 86_400L +
                sitting.hour * 3_600L + sitting.minute * 60L
            """{"id":${index + 1},"book_id":"$bookId","date":"${sitting.day}","start":$start,""" +
                """"end":${start + sitting.minutes * 60L},"tz_offset_mins":0,""" +
                """"secs":${sitting.minutes * 60L},"pages":${sitting.pages},"chars":0,"timed_secs":0}"""
        }
        File(dir, "2026.json").writeText("""{"version":1,"sessions":[${sessions.joinToString(",")}]}""")
    }

    private data class SeedSitting(val day: String, val hour: Int, val minute: Int, val minutes: Int, val pages: Int)

    private val lastPagesSittings = listOf(
        SeedSitting(day = "2026-12-19", hour = 21, minute = 5, minutes = 46, pages = 57),
        SeedSitting(day = "2026-12-21", hour = 20, minute = 40, minutes = 38, pages = 44),
    )

    /**
     * The Notes scenario's saved passages: the mockup's entries for the four
     * seeded books, plus one book deleted from the library whose manifest
     * kept its name (shown as Removed).
     */
    private fun seedAnnotations(filesDir: File, idsByPath: Map<String, String>) {
        val dir = File(filesDir, "verso/annotations")
        check(dir.mkdirs() || dir.isDirectory) { "cannot create $dir" }
        for ((path, records) in notesAnnotations) {
            val key = idsByPath[path] ?: continue
            val name = notesBookNames.getValue(path)
            for (record in records) {
                File(dir, "${record.id}.json").writeText(record.json(key))
            }
            val ids = records.joinToString(",") { "\"" + it.id + "\"" }
            File(dir, "book-$key.json").writeText(manifest(ids, name.first, name.second))
        }
        // A book the library no longer has: its entries stay, named by its manifest.
        val gone = notesRemovedBook
        for (record in gone.records) {
            File(dir, "${record.id}.json").writeText(record.json(gone.key))
        }
        val goneIds = gone.records.joinToString(",") { "\"" + it.id + "\"" }
        File(dir, "book-${gone.key}.json").writeText(manifest(goneIds, gone.title, gone.authors))
    }

    private fun manifest(recordIds: String, title: String, authors: String): String =
        """{"version":1,"records":[$recordIds],"sources":[],""" +
            """"book":{"title":${jsonString(title)},"authors":${jsonString(authors)}}}"""

    private data class SeedNote(
        val id: String,
        val kind: String,
        val style: String?,
        val color: String?,
        val start: String,
        val end: String,
        val quotation: String,
        val note: String?,
        val chapter: String,
        val created: String,
    ) {
        fun json(book: String): String = buildString {
            append("{\"version\":1")
            if (kind == "bookmark") append(",\"kind\":\"bookmark\"")
            if (style != null) append(",\"style\":").append(jsonString(style))
            if (color != null) append(",\"color\":").append(jsonString(color))
            append(",\"id\":").append(jsonString(id))
            append(",\"book\":").append(jsonString(book))
            append(",\"fingerprint\":\"\"")
            append(",\"range\":{\"start\":").append(jsonString(start)).append(",\"end\":").append(jsonString(end)).append("}")
            append(",\"quotation\":").append(jsonString(quotation))
            append(",\"created\":").append(jsonString(created))
            append(",\"chapter\":").append(jsonString(chapter))
            append(",\"note\":").append(note?.let(::jsonString) ?: "null")
            append(",\"provenance\":null}")
        }
    }

    private data class SeedRemovedBook(
        val key: String,
        val title: String,
        val authors: String,
        val records: List<SeedNote>,
    )

    private val notesBookNames = mapOf(
        "Fiction/the-waves.epub" to ("The Waves" to "Virginia Woolf"),
        "Fiction/Science fiction/Dune/dune.epub" to ("Dune" to "Frank Herbert"),
        "Classics/the-secret-garden.epub" to ("The Secret Garden" to "Frances Hodgson Burnett"),
        "Classics/the-odyssey.epub" to ("The Odyssey" to "Homer"),
    )

    /** Matches the mockup's Notes scenario entries, oldest first per book. */
    // Positions and quotations are real places in the debug fixtures (two
    // chapters of 18 paragraphs each), so every seeded entry resolves, names
    // its page and jumps to its passage; the removed book's never resolve.
    private val notesAnnotations: Map<String, List<SeedNote>> = mapOf(
        "Fiction/the-waves.epub" to listOf(
            SeedNote(
                id = "waves-2",
                kind = "highlight",
                style = "underline",
                color = "blue",
                start = "/body[1]/DocFragment[1]/body[1]/p[5]/text()[1].0",
                end = "/body[1]/DocFragment[1]/body[1]/p[5]/text()[1].40",
                quotation = "From the open window I could see the sea",
                note = null,
                chapter = "Chapter 1",
                created = "2026-12-16 21:40:00",
            ),
            SeedNote(
                id = "waves-1",
                kind = "highlight",
                style = null,
                color = "yellow",
                start = "/body[1]/DocFragment[2]/body[1]/p[5]/text()[1].0",
                end = "/body[1]/DocFragment[2]/body[1]/p[5]/text()[1].48",
                quotation = "We had come down to the shore early that morning",
                note = "An opening framed like a painting.",
                chapter = "Chapter 2",
                created = "2026-12-18 19:15:00",
            ),
            SeedNote(
                id = "waves-bm",
                kind = "bookmark",
                style = null,
                color = null,
                start = "/body[1]/DocFragment[2]/body[1]/p[9]/text()[1].0",
                end = "/body[1]/DocFragment[2]/body[1]/p[9]/text()[1].40",
                quotation = "From the open window I could see the sea",
                note = "Compare this shoreline description with the ending.",
                chapter = "Chapter 2",
                created = "2026-12-18 19:12:00",
            ),
        ),
        "Fiction/Science fiction/Dune/dune.epub" to listOf(
            SeedNote(
                id = "dune-1",
                kind = "highlight",
                style = null,
                color = "orange",
                start = "/body[1]/DocFragment[2]/body[1]/p[2]/text()[1].0",
                end = "/body[1]/DocFragment[2]/body[1]/p[2]/text()[1].39",
                quotation = "It was almost evening when we came back",
                note = "Good reminder of how slow the water cycle is described here.",
                chapter = "Chapter 2",
                created = "2026-12-17 08:15:00",
            ),
            SeedNote(
                id = "dune-bm",
                kind = "bookmark",
                style = null,
                color = null,
                start = "/body[1]/DocFragment[2]/body[1]/p[9]/text()[1].0",
                end = "/body[1]/DocFragment[2]/body[1]/p[9]/text()[1].48",
                quotation = "We had come down to the shore early that morning",
                note = null,
                chapter = "Chapter 2",
                created = "2026-12-17 08:30:00",
            ),
        ),
        "Classics/the-secret-garden.epub" to listOf(
            SeedNote(
                id = "garden-1",
                kind = "highlight",
                style = "strikethrough",
                color = "pink",
                start = "/body[1]/DocFragment[1]/body[1]/p[3]/text()[1].0",
                end = "/body[1]/DocFragment[1]/body[1]/p[3]/text()[1].40",
                quotation = "From the open window I could see the sea",
                note = "Recurring sound motif.",
                chapter = "Chapter 1",
                created = "2026-12-14 22:05:00",
            ),
        ),
        "Classics/the-odyssey.epub" to listOf(
            SeedNote(
                id = "odyssey-1",
                kind = "highlight",
                style = null,
                color = "green",
                start = "/body[1]/DocFragment[2]/body[1]/p[2]/text()[1].0",
                end = "/body[1]/DocFragment[2]/body[1]/p[2]/text()[1].48",
                quotation = "We had come down to the shore early that morning",
                note = null,
                chapter = "Chapter 2",
                created = "2026-12-11 17:50:00",
            ),
        ),
    )

    /** A book deleted from the library: its manifest keeps its name. */
    private val notesRemovedBook = SeedRemovedBook(
        key = "persuasion-removed",
        title = "Persuasion",
        authors = "Jane Austen",
        records = listOf(
            SeedNote(
                id = "persuasion-1",
                kind = "highlight",
                style = null,
                color = "yellow",
                start = "/body/DocFragment[2]/body[1]/p[4]/text()[1].0",
                end = "/body/DocFragment[2]/body[1]/p[4]/text()[1].45",
                quotation = "She had been forced into prudence in her youth",
                note = "The novel's whole argument in one line.",
                chapter = "Chapter 1",
                created = "2026-12-08 20:10:00",
            ),
        ),
    )

    companion object {
        // Matches notes/mockups/android/explorations/data.js Home books.
        fun specsFor(scenario: DebugScenario): List<SeedBookSpec> = when (scenario) {
            DebugScenario.Empty, DebugScenario.FirstLaunch -> emptyList()
            DebugScenario.LastPages -> listOf(
                SeedBookSpec(
                    assetName = "dune.epub",
                    relativePath = "Fiction/Science fiction/Dune/dune.epub",
                    progressBp = 9700,
                    lastOpenedEpochSec = 1_797_638_400L,
                ),
                SeedBookSpec(
                    assetName = "dune-messiah.epub",
                    relativePath = "Fiction/Science fiction/Dune/dune-messiah.epub",
                    progressBp = 0,
                    lastOpenedEpochSec = 0,
                ),
                SeedBookSpec(
                    assetName = "children-of-dune.epub",
                    relativePath = "Fiction/Science fiction/Dune/children-of-dune.epub",
                    progressBp = 0,
                    lastOpenedEpochSec = 0,
                ),
            )
            DebugScenario.Single -> listOf(
                SeedBookSpec(
                    assetName = "the-waves.epub",
                    relativePath = "Fiction/the-waves.epub",
                    progressBp = 4200,
                    lastOpenedEpochSec = 1_797_638_400L,
                ),
            )
            // Folder previews: one book each in One and Two, three in Many, and
            // Plain mixing two books without cover art with one that has it.
            DebugScenario.Folders -> listOf(
                SeedBookSpec("the-waves.epub", "One/The Waves.epub", progressBp = 4200, lastOpenedEpochSec = 1_797_638_400L),
                SeedBookSpec("dune.epub", "Two/Dune.epub", progressBp = 6800, lastOpenedEpochSec = 1_797_552_000L),
                SeedBookSpec("the-secret-garden.epub", "Two/The Secret Garden.epub", progressBp = 2100, lastOpenedEpochSec = 1_797_465_600L),
                SeedBookSpec("the-odyssey.epub", "Many/Odyssey.epub", progressBp = 1300, lastOpenedEpochSec = 1_797_379_200L),
                SeedBookSpec("dune-messiah.epub", "Many/Messiah.epub", progressBp = 0, lastOpenedEpochSec = 0),
                SeedBookSpec("children-of-dune.epub", "Many/Children.epub", progressBp = 0, lastOpenedEpochSec = 0),
                SeedBookSpec("field-notes.epub", "Plain/Field Notes.epub", progressBp = 0, lastOpenedEpochSec = 0),
                SeedBookSpec("pocket-almanac.epub", "Plain/Pocket Almanac.epub", progressBp = 0, lastOpenedEpochSec = 0),
                SeedBookSpec("winter-ledger.epub", "Plain/Winter Ledger.epub", progressBp = 0, lastOpenedEpochSec = 0),
            )
            DebugScenario.Notes, DebugScenario.Home, DebugScenario.Stats -> listOf(
                SeedBookSpec(
                    assetName = "the-waves.epub",
                    relativePath = "Fiction/the-waves.epub",
                    progressBp = 4200,
                    lastOpenedEpochSec = 1_797_638_400L,
                ),
                SeedBookSpec(
                    assetName = "dune.epub",
                    relativePath = "Fiction/Science fiction/Dune/dune.epub",
                    progressBp = 6800,
                    lastOpenedEpochSec = 1_797_552_000L,
                ),
                SeedBookSpec(
                    assetName = "the-secret-garden.epub",
                    relativePath = "Classics/the-secret-garden.epub",
                    progressBp = 2100,
                    lastOpenedEpochSec = 1_797_465_600L,
                ),
                SeedBookSpec(
                    assetName = "the-odyssey.epub",
                    relativePath = "Classics/the-odyssey.epub",
                    progressBp = 1300,
                    lastOpenedEpochSec = 1_797_379_200L,
                ),
            )
        }

        /** Matches `verso_core::store::book_id_with_size` (64-bit FNV-1a). */
        fun bookIdWithSize(fileName: String, sizeBytes: Long): String {
            var hash = 0xcbf29ce484222325UL
            val prime = 0x100000001b3UL
            for (b in fileName.encodeToByteArray()) {
                hash = (hash xor b.toUByte().toULong()) * prime
            }
            hash = (hash xor 0UL) * prime
            var remaining = sizeBytes.toULong()
            repeat(8) {
                hash = (hash xor (remaining and 0xffUL)) * prime
                remaining = remaining shr 8
            }
            return hash.toString(16).padStart(16, '0')
        }
    }
}
