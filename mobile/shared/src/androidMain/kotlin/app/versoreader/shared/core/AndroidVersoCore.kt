package app.versoreader.shared.core

import android.content.res.AssetManager
import java.io.File
import java.io.IOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.concurrent.thread
import kotlin.coroutines.resume
import uniffi.verso_mobile.App
import uniffi.verso_mobile.AppConfig
import uniffi.verso_mobile.Credentials as RustCredentials
import uniffi.verso_mobile.CredentialsEvent as RustCredentialsEvent
import uniffi.verso_mobile.DeepLKeyException
import uniffi.verso_mobile.DeepLTier as RustDeepLTier
import uniffi.verso_mobile.AppearanceMode as RustAppearanceMode
import uniffi.verso_mobile.AppearancePalette as RustAppearancePalette
import uniffi.verso_mobile.BarItem as RustBarItem
import uniffi.verso_mobile.BarSettings as RustBarSettings
import uniffi.verso_mobile.BookFont as RustBookFont
import uniffi.verso_mobile.BatteryReading as RustBatteryReading
import uniffi.verso_mobile.CollectionPreviews as RustCollectionPreviews
import uniffi.verso_mobile.DefinitionPosition as RustDefinitionPosition
import uniffi.verso_mobile.Dictionary as RustDictionary
import uniffi.verso_mobile.DictionaryManageError as RustDictionaryManageError
import uniffi.verso_mobile.DictionarySet as RustDictionarySet
import uniffi.verso_mobile.InstalledDictionary as RustInstalledDictionary
import uniffi.verso_mobile.PackCategory as RustPackCategory
import uniffi.verso_mobile.PackError as RustPackError
import uniffi.verso_mobile.PackInfo as RustPackInfo
import uniffi.verso_mobile.PackKind as RustPackKind
import uniffi.verso_mobile.PackStep as RustPackStep
import uniffi.verso_mobile.PackVariant as RustPackVariant
import uniffi.verso_mobile.PacksSnapshot as RustPacksSnapshot
import uniffi.verso_mobile.SetDictionary as RustSetDictionary
import uniffi.verso_mobile.DictionaryEvent as RustDictionaryEvent
import uniffi.verso_mobile.LanguageResolution as RustLanguageResolution
import uniffi.verso_mobile.LocaleInfo as RustLocaleInfo
import uniffi.verso_mobile.LookupBlock as RustLookupBlock
import uniffi.verso_mobile.LookupBlockKind as RustLookupBlockKind
import uniffi.verso_mobile.LookupDictionary as RustLookupDictionary
import uniffi.verso_mobile.LookupEntry as RustLookupEntry
import uniffi.verso_mobile.HighlightMark as RustHighlightMark
import uniffi.verso_mobile.LookupError as RustLookupError
import uniffi.verso_mobile.LookupMatch as RustLookupMatch
import uniffi.verso_mobile.LookupResult as RustLookupResult
import uniffi.verso_mobile.LookupSpan as RustLookupSpan
import uniffi.verso_mobile.LookupState as RustLookupState
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.NoteEntry as RustNoteEntry
import uniffi.verso_mobile.Notes as RustNotes
import uniffi.verso_mobile.NotesBook as RustNotesBook
import uniffi.verso_mobile.NotesBookLine as RustNotesBookLine
import uniffi.verso_mobile.NotesBookSort as RustNotesBookSort
import uniffi.verso_mobile.NotesBooks as RustNotesBooks
import uniffi.verso_mobile.NotesCounts as RustNotesCounts
import uniffi.verso_mobile.NotesEditFailure as RustNotesEditFailure
import uniffi.verso_mobile.NotesEntries as RustNotesEntries
import uniffi.verso_mobile.NotesEvent as RustNotesEvent
import uniffi.verso_mobile.NotesExport as RustNotesExport
import uniffi.verso_mobile.NotesExportFormat as RustNotesExportFormat
import uniffi.verso_mobile.NotesQuery as RustNotesQuery
import uniffi.verso_mobile.NotesScope as RustNotesScope
import uniffi.verso_mobile.NotesShow as RustNotesShow
import uniffi.verso_mobile.NotesSkipped as RustNotesSkipped
import uniffi.verso_mobile.NotesSort as RustNotesSort
import uniffi.verso_mobile.PageLayoutSettings as RustPageLayoutSettings
import uniffi.verso_mobile.PageNumberSource as RustPageNumberSource
import uniffi.verso_mobile.ParagraphsMode as RustParagraphsMode
import uniffi.verso_mobile.PhoneSettings as RustPhoneSettings
import uniffi.verso_mobile.ProgressLineMode as RustProgressLineMode
import uniffi.verso_mobile.ProgressScope as RustProgressScope
import uniffi.verso_mobile.Rotation as RustRotation
import uniffi.verso_mobile.Stats as RustStats
import uniffi.verso_mobile.StatsBar as RustStatsBar
import uniffi.verso_mobile.StatsBook as RustStatsBook
import uniffi.verso_mobile.StatsBookDetail as RustStatsBookDetail
import uniffi.verso_mobile.StatsBookStatus as RustStatsBookStatus
import uniffi.verso_mobile.StatsCalendar as RustStatsCalendar
import uniffi.verso_mobile.StatsCalendarDay as RustStatsCalendarDay
import uniffi.verso_mobile.StatsCalendarKind as RustStatsCalendarKind
import uniffi.verso_mobile.StatsDay as RustStatsDay
import uniffi.verso_mobile.StatsDayBook as RustStatsDayBook
import uniffi.verso_mobile.StatsEvent as RustStatsEvent
import uniffi.verso_mobile.StatsGoal as RustStatsGoal
import uniffi.verso_mobile.StatsGoalKind as RustStatsGoalKind
import uniffi.verso_mobile.StatsHabits as RustStatsHabits
import uniffi.verso_mobile.StatsHome as RustStatsHome
import uniffi.verso_mobile.StatsOverview as RustStatsOverview
import uniffi.verso_mobile.StatsRead as RustStatsRead
import uniffi.verso_mobile.StatsSession as RustStatsSession
import uniffi.verso_mobile.StatsSpan as RustStatsSpan
import uniffi.verso_mobile.StatsTotals as RustStatsTotals
import uniffi.verso_mobile.Strings as RustStrings
import uniffi.verso_mobile.TapZone as RustTapZone
import uniffi.verso_mobile.TextAlignment as RustTextAlignment
import uniffi.verso_mobile.Theme as RustTheme
import uniffi.verso_mobile.TypographySettings as RustTypographySettings
import uniffi.verso_mobile.Waker
import uniffi.verso_mobile.FixedCrop as RustFixedCrop
import uniffi.verso_mobile.FixedFit as RustFixedFit
import uniffi.verso_mobile.FixedLayout as RustFixedLayout
import uniffi.verso_mobile.FixedPageLimits as RustFixedPageLimits
import uniffi.verso_mobile.FixedPageView as RustFixedPageView
import uniffi.verso_mobile.ReadingReset as RustReadingReset
import uniffi.verso_mobile.ReadingSettings as RustReadingSettings
import uniffi.verso_mobile.SettingLimits as RustSettingLimits
import uniffi.verso_mobile.TextSettingsLimits as RustTextSettingsLimits
import uniffi.verso_mobile.fixedPageLimits as rustFixedPageLimits
import uniffi.verso_mobile.resolveLanguage as rustResolveLanguage
import uniffi.verso_mobile.supportedLocales as rustSupportedLocales
import uniffi.verso_mobile.textSettingsLimits as rustTextSettingsLimits

private const val FONTS_WAIT_MS = 10_000L

/**
 * [VersoCore] over the UniFFI objects. The App and Library are opened on the
 * bridge dispatcher, never on the main thread; Rust's waker posts to the same
 * dispatcher, which calls drain and publishes the events as flows.
 */
class AndroidVersoCore(
    private val filesDir: String,
    private val cacheDir: String,
    assets: AssetManager,
    engineMarker: String,
    private val network: AndroidNetworkMonitor? = null,
    private val bookSource: AndroidBookSource? = null,
    /** Android's `noBackupFilesDir`; by default the folder of that name beside [filesDir]. */
    private val secretsDir: String = File(filesDir).resolveSibling("no_backup").path,
    private val secretCipher: KeystoreCipher = KeystoreCipher(),
    /** Android's `isLowRamDevice`. */
    private val lowRam: Boolean = false,
) : VersoCore {
    private val stringsFlow = MutableStateFlow<Strings?>(null)
    private val openErrorFlow = MutableStateFlow<String?>(null)
    private val fontsReady = MutableStateFlow<List<BookFont>>(emptyList())
    private val fontsRequested = AtomicBoolean(false)
    @Volatile
    private var fontsLanguage: String? = null
    private val engineFiles = EngineFiles(assets, File(filesDir, "verso"), engineMarker)

    override val strings: StateFlow<Strings?> = stringsFlow.asStateFlow()
    override val openError: StateFlow<String?> = openErrorFlow.asStateFlow()

    private var app: App? = null

    /** The features' objects and their waiting requests; on the dispatcher. */
    private val dictionary: BridgeObject<RustDictionary> =
        BridgeObject("dictionary", { app?.dictionary() }) { failLookup() }

    /** The lookup without its last answer, by request id, and its text. */
    private var pendingLookup: Pair<Long, String>? = null
    private val stats: BridgeObject<RustStats> =
        BridgeObject("stats", { app?.stats() }) { publish(StatsEvent.WorkerGone) }
    private val statsFlow = MutableSharedFlow<StatsEvent>(extraBufferCapacity = 32)
    override val statsEvents: SharedFlow<StatsEvent> = statsFlow.asSharedFlow()
    private val credentials: BridgeObject<RustCredentials> =
        BridgeObject("credentials", { app?.openCredentials(secretsDir, secretCipher) }) { onCredentialsLost() }

    /** Whether the saved logins were read, which sync waits for. */
    private var secretsLoaded = false
    private val savedDeepLKey = MutableStateFlow<SavedDeepLKey?>(null)
    override val deepLKey: StateFlow<SavedDeepLKey?> = savedDeepLKey.asStateFlow()
    private val pendingDeepLKeys = mutableMapOf<Long, CancellableContinuation<DeepLKeyResult>>()
    private val notes: BridgeObject<RustNotes> =
        BridgeObject("notes", { app?.notes() }) { publish(NotesEvent.WorkerGone) }
    private val notesFlow = MutableSharedFlow<NotesEvent>(extraBufferCapacity = 32)
    override val notesEvents: SharedFlow<NotesEvent> = notesFlow.asSharedFlow()
    private val lookups = MutableSharedFlow<LookupResult>(extraBufferCapacity = 32)
    private val packsFlow = MutableStateFlow<PacksSnapshot?>(null)
    private val manageFailures = MutableSharedFlow<DictionaryManageError>(extraBufferCapacity = 16)
    override val packs: StateFlow<PacksSnapshot?> = packsFlow.asStateFlow()
    override val dictionaryFailures: SharedFlow<DictionaryManageError> = manageFailures.asSharedFlow()
    override val lookupResults: SharedFlow<LookupResult> = lookups.asSharedFlow()
    private val activeReader = MutableStateFlow<AndroidReaderSession?>(null)
    private var rustStrings: RustStrings? = null
    private var currentLanguageCode: String? = null
    private val retiredStrings = mutableListOf<RustStrings>()
    override val reader: StateFlow<ReaderSession?> = activeReader.asStateFlow()
    private val closed = AtomicBoolean(false)

    private val waker = object : Waker {
        override fun wake() {
            dispatcher.wake()
        }
    }

    private val dispatcher = BridgeDispatcher(::drain)
    private val books =
        AndroidLibrary(dispatcher, bookSource?.let { AndroidLinkedTree(it.resolver) }) { activeReader.value != null }
    override val library: Library get() = books
    override val linked: LinkedFolders get() = books.linkedFolders
    override val bookActions: BookActions get() = books.bookActions
    private val lookupsOnline = AndroidOnline(dispatcher) { app }
    override val online: OnlineLookups get() = lookupsOnline
    private val progressSync = AndroidProgressSync(dispatcher) { app }
    override val sync: ProgressSync get() = progressSync

    init {
        dispatcher.post { open() }
    }

    override suspend fun settings(): PhoneSettings? = onDispatcher {
        try {
            app?.settings()?.toModel()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "settings failed: $e")
            null
        }
    }

    override suspend fun updateSettings(settings: PhoneSettings): PhoneSettings? = onDispatcher {
        try {
            app?.updateSettings(settings.toRust())?.toModel()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "update_settings failed: $e")
            null
        }
    }

    override suspend fun textSettingsLimits(): TextSettingsLimits? = onDispatcher {
        try {
            rustTextSettingsLimits().toModel()
        } catch (e: Exception) {
            VersoLog.e("VersoCore", "text_settings_limits failed: $e")
            null
        }
    }

    override suspend fun fixedPageLimits(): FixedPageLimits? = onDispatcher {
        try {
            rustFixedPageLimits().toModel()
        } catch (e: Exception) {
            VersoLog.e("VersoCore", "fixed_page_limits failed: $e")
            null
        }
    }

    override suspend fun resetReadingSettings(): ReadingReset? = onDispatcher {
        try {
            app?.resetReadingSettings()?.toModel()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "reset_reading_settings failed: $e")
            null
        }
    }

    override suspend fun undoReadingReset(reset: ReadingReset): Boolean = onDispatcher {
        try {
            app?.undoReadingReset(reset.toRust()) ?: false
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "undo_reading_reset failed: $e")
            false
        }
    } ?: false

    override suspend fun interfaceLocales(): List<LocaleInfo> = onDispatcher {
        try {
            rustSupportedLocales().map { LocaleInfo(it.code, it.name) }
        } catch (e: Exception) {
            VersoLog.e("VersoCore", "supported_locales failed: $e")
            listOf(LocaleInfo("en", "English"))
        }
    }.orEmpty()

    override suspend fun resolveLanguage(choice: String, phoneLocales: List<String>): LanguageResolution =
        onDispatcher {
            try {
                rustResolveLanguage(choice, phoneLocales).toModel()
            } catch (e: Exception) {
                VersoLog.e("VersoCore", "resolve_language failed: $e")
                LanguageResolution("en", "English", matched = false)
            }
        } ?: LanguageResolution("en", "English", matched = false)

    override suspend fun applyAppLanguage(choice: String, phoneLocales: List<String>): LanguageResolution =
        onDispatcher {
            val resolution = try {
                rustResolveLanguage(choice, phoneLocales).toModel()
            } catch (e: Exception) {
                VersoLog.e("VersoCore", "resolve_language failed: $e")
                LanguageResolution("en", "English", matched = false)
            }
            if (stringsFlow.value == null || currentLanguageCode != resolution.code) {
                try {
                    val strings = RustStrings(resolution.code)
                    rustStrings?.let { retiredStrings += it }
                    rustStrings = strings
                    currentLanguageCode = resolution.code
                    stringsFlow.value = RustStringsAdapter(strings)
                } catch (e: Exception) {
                    VersoLog.e("VersoCore", "switching language failed: $e")
                }
            }
            resolution
        } ?: LanguageResolution("en", "English", matched = false)

    override suspend fun availableFonts(language: String?): List<BookFont> {
        fontsRequested.set(true)
        fontsLanguage = language
        val immediate = onDispatcher {
            try {
                app?.availableFonts(language).orEmpty().map { it.toModel() }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "available_fonts failed: $e")
                emptyList()
            }
        }.orEmpty()
        if (immediate.isNotEmpty()) {
            fontsReady.value = immediate
            return immediate
        }
        // The worker registers fonts on verso-book; its reply wakes drain(),
        // which publishes the list here without blocking the bridge dispatcher.
        return withTimeoutOrNull(FONTS_WAIT_MS) {
            fontsReady.first { it.isNotEmpty() || closed.get() }
        }.orEmpty()
    }

    override suspend fun lookupWord(text: String, selected: Boolean): Long? = onDispatcher {
        try {
            val reader = if (selected) activeReader.value?.rustSession else null
            dictionary.use {
                val id = if (reader != null) it.lookupSelection(text, reader) else it.lookup(text, null)
                id.toLong().also { request -> pendingLookup = request to text }
            }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "lookup failed: $e")
            null
        }
    }

    override suspend fun showLookupDictionary(dictionaryId: String) {
        onDispatcher {
            try {
                dictionary.use { it.show(dictionaryId) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "show failed: $e")
            }
        }
    }

    override suspend fun cancelLookup() {
        onDispatcher {
            try {
                pendingLookup = null
                // Only an existing dictionary has a lookup to cancel.
                dictionary.ifOpen { it.cancelLookup() }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "cancel lookup failed: $e")
            }
        }
    }

    override suspend fun refreshPacks() {
        onDispatcher {
            try {
                dictionary.use {
                    // The snapshot shows what is saved before the fresh catalog arrives.
                    packsFlow.value = it.packs().toModel()
                    it.refresh()
                }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "refresh packs failed: $e")
            }
        }
    }

    override suspend fun installPack(id: String, battery: BatteryReading) {
        onDispatcher {
            try {
                dictionary.use { it.installPack(id, RustBatteryReading(battery.percent.coerceIn(0, 100).toUByte(), battery.charging)) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "install_pack failed: $e")
            }
        }
    }

    override suspend fun cancelPack(id: String) {
        onDispatcher {
            try {
                dictionary.use { it.cancelPack(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "cancel_pack failed: $e")
            }
        }
    }

    override suspend fun removePack(id: String) {
        onDispatcher {
            try {
                dictionary.use { it.removePack(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "remove_pack failed: $e")
            }
        }
    }

    override suspend fun undoRemovePack(id: String) {
        onDispatcher {
            try {
                dictionary.use { it.undoRemovePack(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "undo_remove_pack failed: $e")
            }
        }
    }

    override suspend fun discardRemovedPack(id: String) {
        onDispatcher {
            try {
                dictionary.use { it.discardRemovedPack(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "discard_removed_pack failed: $e")
            }
        }
    }

    override suspend fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean) {
        onDispatcher {
            try {
                dictionary.use { it.setDictionaryEnabled(dictionaryId, enabled) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "set_dictionary_enabled failed: $e")
            }
        }
    }

    override suspend fun moveDictionary(dictionaryId: String, position: Int) {
        onDispatcher {
            try {
                dictionary.use { it.moveDictionary(dictionaryId, position.coerceAtLeast(0).toUInt()) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "move_dictionary failed: $e")
            }
        }
    }

    override suspend fun createDictionarySet(name: String): String? = onDispatcher {
        try {
            dictionary.use { it.createDictionarySet(name) }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "create_dictionary_set failed: $e")
            null
        }
    }

    override suspend fun renameDictionarySet(id: String, name: String) {
        onDispatcher {
            try {
                dictionary.use { it.renameDictionarySet(id, name) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "rename_dictionary_set failed: $e")
            }
        }
    }

    override suspend fun deleteDictionarySet(id: String) {
        onDispatcher {
            try {
                dictionary.use { it.deleteDictionarySet(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "delete_dictionary_set failed: $e")
            }
        }
    }

    override suspend fun dictionaryLanguages(): List<DictionaryLanguage> = onDispatcher {
        uniffi.verso_mobile.dictionaryLanguages().map { DictionaryLanguage(it.code, it.name, it.nativeName) }
    }.orEmpty()

    override suspend fun setDictionarySetLanguage(id: String, code: String, chosen: Boolean) {
        onDispatcher {
            try {
                dictionary.use { it.setDictionarySetLanguage(id, code, chosen) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "set_dictionary_set_language failed: $e")
            }
        }
    }

    override suspend fun setGroupDictionaryEnabled(setId: String, dictionaryId: String, enabled: Boolean) {
        onDispatcher {
            try {
                dictionary.use { it.setGroupDictionaryEnabled(setId, dictionaryId, enabled) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "set_group_dictionary_enabled failed: $e")
            }
        }
    }

    override suspend fun moveGroupDictionary(setId: String, dictionaryId: String, position: Int) {
        onDispatcher {
            try {
                dictionary.use { it.moveGroupDictionary(setId, dictionaryId, position.coerceAtLeast(0).toUInt()) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "move_group_dictionary failed: $e")
            }
        }
    }

    override suspend fun resetDictionarySetOrder(setId: String) {
        onDispatcher {
            try {
                dictionary.use { it.resetDictionarySetOrder(setId) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "reset_dictionary_set_order failed: $e")
            }
        }
    }

    override suspend fun requestStatsOverview(span: StatsSpan, periodsBack: Int): Long? = onDispatcher {
        try {
            stats.use { it.overview(span.toRust(), periodsBack.coerceAtLeast(0).toUInt()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats overview failed: $e")
            null
        }
    }

    override suspend fun requestStatsOverviewOf(span: StatsSpan, day: String): Long? = onDispatcher {
        try {
            stats.use { it.overviewOf(span.toRust(), day).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats overview_of failed: $e")
            null
        }
    }

    override suspend fun requestStatsBooks(): Long? = onDispatcher {
        try {
            stats.use { it.books().toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats books failed: $e")
            null
        }
    }

    override suspend fun requestStatsBook(bookId: String): Long? = onDispatcher {
        try {
            stats.use { it.book(bookId).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats book failed: $e")
            null
        }
    }

    override suspend fun requestStatsCalendar(kind: StatsCalendarKind, day: String, bookId: String?): Long? =
        onDispatcher {
            try {
                stats.use { it.calendar(kind.toRust(), day, bookId).toLong() }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "stats calendar failed: $e")
                null
            }
        }

    override suspend fun requestStatsDay(day: String, bookId: String?): Long? = onDispatcher {
        try {
            stats.use { it.day(day, bookId).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats day failed: $e")
            null
        }
    }

    override suspend fun requestStatsThisRead(bookId: String): Long? = onDispatcher {
        try {
            stats.use { it.thisRead(bookId).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats this_read failed: $e")
            null
        }
    }

    override suspend fun resetStats(bookId: String?): Long? = onDispatcher {
        try {
            stats.use { it.reset(bookId).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats reset failed: $e")
            null
        }
    }

    override suspend fun requestStatsHome(): Long? = onDispatcher {
        try {
            stats.use { it.home().toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats home failed: $e")
            null
        }
    }

    override suspend fun statsGoal(): StatsGoal? = onDispatcher {
        try {
            stats.use { it.goal().toModel() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats goal failed: $e")
            null
        }
    }

    override suspend fun setStatsGoal(goal: StatsGoal): StatsGoal? = onDispatcher {
        try {
            stats.use { it.setGoal(goal.toRust()).toModel() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "set_goal failed: $e")
            null
        }
    }

    override suspend fun setDeepLKey(key: String): DeepLKeyResult = changeDeepLKey { it.setDeeplKey(key) }

    override suspend fun removeDeepLKey(): Boolean =
        changeDeepLKey { it.removeDeeplKey() } == DeepLKeyResult.Saved

    private suspend fun changeDeepLKey(change: (RustCredentials) -> ULong): DeepLKeyResult =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                var refused = DeepLKeyResult.Failed
                val request = try {
                    credentials.use(change)?.toLong()
                } catch (e: DeepLKeyException) {
                    refused = e.toModel()
                    // It doesn't tell a panic, which the drain then finds.
                    if (e is DeepLKeyException.Unavailable) drainCredentials()
                    null
                } catch (e: Exception) {
                    VersoLog.e("VersoCore", "changing the DeepL key failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(refused)
                } else {
                    pendingDeepLKeys[request] = continuation
                    continuation.invokeOnCancellation { dispatcher.post { pendingDeepLKeys.remove(request) } }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(DeepLKeyResult.Failed)
        }

    override suspend fun requestNotesEntries(query: NotesQuery, limit: Int): Long? = onDispatcher {
        try {
            notes.use { it.entries(query.toRust(), limit.coerceIn(1, NOTES_PAGE).toUInt()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes entries failed: $e")
            null
        }
    }

    override suspend fun requestNotesEntriesPage(list: Long, offset: Int, limit: Int): Long? = onDispatcher {
        try {
            notes.use { it.entriesPage(list.toULong(), offset.coerceAtLeast(0).toUInt(), limit.coerceIn(1, NOTES_PAGE).toUInt()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes entries page failed: $e")
            null
        }
    }

    override suspend fun requestNotesBooks(text: String, sort: NotesBookSort, limit: Int): Long? = onDispatcher {
        try {
            notes.use { it.books(text, sort.toRust(), limit.coerceIn(1, NOTES_PAGE).toUInt()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes books failed: $e")
            null
        }
    }

    override suspend fun requestNotesBooksPage(list: Long, offset: Int, limit: Int): Long? = onDispatcher {
        try {
            notes.use { it.booksPage(list.toULong(), offset.coerceAtLeast(0).toUInt(), limit.coerceIn(1, NOTES_PAGE).toUInt()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes books page failed: $e")
            null
        }
    }

    override suspend fun requestNotesExport(query: NotesQuery, format: NotesExportFormat): Long? = onDispatcher {
        try {
            notes.use { it.export(query.toRust(), format.toRust()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes export failed: $e")
            null
        }
    }

    override suspend fun setNoteNote(key: String, id: String, note: String?): Long? = onDispatcher {
        try {
            notes.use { it.setNote(key, id, note).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes set_note failed: $e")
            null
        }
    }

    override suspend fun setNoteStyle(
        key: String,
        id: String,
        style: HighlightStyle,
        color: HighlightColor,
    ): Long? = onDispatcher {
        try {
            notes.use { it.setStyle(key, id, style.toRust(), color.toRust()).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes set_style failed: $e")
            null
        }
    }

    override suspend fun removeNote(key: String, id: String): Long? = onDispatcher {
        try {
            notes.use { it.remove(key, id).toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes remove failed: $e")
            null
        }
    }

    override suspend fun noteSaves(): Long? = onDispatcher {
        try {
            notes.use { it.saves().toLong() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes saves failed: $e")
            null
        }
    }

    override suspend fun openReader(bookId: String, screen: ReaderScreen, appDark: Boolean): OpenReaderResult =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val result = openReaderNow(bookId, screen, appDark)
                continuation.resume(result) { _, _, _ ->
                    // Nobody took the session: the next book must be able to open.
                    val session = (result as? OpenReaderResult.Opened)?.session as? AndroidReaderSession
                    if (session != null) dispatcher.post { session.end(saved = true) }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(OpenReaderResult.NotReady)
        }

    private fun openReaderNow(bookId: String, screen: ReaderScreen, appDark: Boolean): OpenReaderResult {
        val app = app ?: return OpenReaderResult.NotReady
        return try {
            // The reader prepares the book's language only once the dictionary exists.
            try {
                dictionary.use {}
            } catch (e: MobileException) {
                VersoLog.w("VersoCore", "dictionary start failed: $e")
            }
            val session = AndroidReaderSession(bookId, app.openReader(bookId, screen.toRust(), appDark), dispatcher, {
                books.linkedFolders.scanAgain(bookId)
            }) { ended ->
                if (activeReader.value === ended) activeReader.value = null
                // Frees Hunspell and the lookup's memory; the next lookup loads them again.
                try {
                    dictionary.ifOpen { it.readerClosed() }
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "reader_closed failed: $e")
                }
                if (books.deferringSnapshot) dispatcher.post { books.drain() }
            }
            activeReader.value = session
            OpenReaderResult.Opened(session)
        } catch (e: MobileException) {
            VersoLog.w("VersoCore", "open_reader failed: $e")
            when (e) {
                is MobileException.ReaderOpen -> OpenReaderResult.AlreadyOpen(e.id)
                is MobileException.UnknownBook -> OpenReaderResult.UnknownBook
                is MobileException.NotReady, is MobileException.Closed -> OpenReaderResult.NotReady
                else -> OpenReaderResult.Failed(e.toString())
            }
        }
    }

    private suspend fun <T> onDispatcher(block: () -> T): T? = dispatcher.call(block)

    /** Closes the Rust objects on the dispatcher and stops the dispatcher. */
    fun close() {
        if (!closed.compareAndSet(false, true)) return
        val done = CountDownLatch(1)
        books.linkedFolders.stop()
        network?.stop()
        val posted = dispatcher.post {
            books.settle()
            failDeepLKeys()
            try {
                // Saves the open book, if any.
                activeReader.value?.end(saved = true)
                activeReader.value = null
                books.close()
                dictionary.close()
                stats.close()
                notes.close()
                credentials.close()
                lookupsOnline.close()
                progressSync.close()
                app?.close()
                rustStrings?.close()
                retiredStrings.forEach { it.close() }
                retiredStrings.clear()
                app = null
                rustStrings = null
                currentLanguageCode = null
                stringsFlow.value = null
                packsFlow.value = null
            } finally {
                done.countDown()
            }
        }
        if (posted && !dispatcher.isOnDispatcherThread) {
            try {
                done.await(2, TimeUnit.SECONDS)
            } catch (_: InterruptedException) {
                Thread.currentThread().interrupt()
            }
        }
        dispatcher.shutdown()
    }

    /** Off the bridge thread: only a lookup needs the word forms, and it retries a missing pack. */
    private fun extractWordForms() = thread(name = "verso-wordforms") {
        try {
            val started = System.nanoTime()
            if (engineFiles.extractWordForms()) {
                VersoLog.i("EngineFiles", "extracted word forms in ${(System.nanoTime() - started) / 1_000_000}ms")
            }
        } catch (e: IOException) {
            VersoLog.e("EngineFiles", "word forms failed: $e")
        }
    }

    private fun open() {
        VersoLog.init(filesDir)
        extractWordForms()
        try {
            val started = System.nanoTime()
            val extracted = engineFiles.extractIfNeeded()
            val elapsedMs = (System.nanoTime() - started) / 1_000_000
            VersoLog.i(
                "EngineFiles",
                if (extracted) "extracted engine files in ${elapsedMs}ms" else "engine files up to date in ${elapsedMs}ms",
            )
            val app = App(AppConfig(filesDir = filesDir, cacheDir = cacheDir), waker)
            this.app = app
            app.setBookSource(bookSource)
            app.setLowRam(lowRam)
            try {
                credentials.use {}
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "open_credentials failed: $e")
                savedDeepLKey.value = SavedDeepLKey(DeepLTier.Unknown)
            }
            val strings = app.strings()
            rustStrings?.close()
            rustStrings = strings
            currentLanguageCode = strings.code()
            stringsFlow.value = RustStringsAdapter(strings)
            books.open(app.library())
            network?.let { monitor ->
                app.setNetworkLink(monitor.current())
                monitor.start { link -> dispatcher.post { this.app?.setNetworkLink(link) } }
            }
            openErrorFlow.value = null
            drain()
        } catch (e: Exception) {
            VersoLog.e("VersoCore", "open failed: $e")
            closeOpenObjects()
            fallBackToEnglishStrings()
            openErrorFlow.value = e.message?.takeIf { it.isNotBlank() } ?: e.toString()
        }
    }

    private fun closeOpenObjects() {
        try {
            books.close()
        } catch (_: Exception) {
        }
        dictionary.close()
        stats.close()
        notes.close()
        credentials.close()
        lookupsOnline.close()
        progressSync.close()
        try {
            app?.close()
        } catch (_: Exception) {
        }
        try {
            rustStrings?.close()
        } catch (_: Exception) {
        }
        app = null
        rustStrings = null
        currentLanguageCode = null
        stringsFlow.value = null
    }

    private fun fallBackToEnglishStrings() {
        try {
            val english = RustStrings("en")
            rustStrings = english
            currentLanguageCode = "en"
            stringsFlow.value = RustStringsAdapter(english)
        } catch (e: Exception) {
            VersoLog.e("VersoCore", "fallback strings failed: $e")
        }
    }

    /** A wake may be for any open object, so it drains them all. */
    private fun drain() {
        try {
            drainFonts()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "font drain failed: $t")
        }
        try {
            books.drain()
            books.linkedFolders.scanAtStart()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "library drain failed: $t")
        }
        try {
            activeReader.value?.drain()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "reader drain failed: $t")
        }
        if (activeReader.value == null && books.deferringSnapshot) {
            try {
                books.drain()
            } catch (t: Throwable) {
                VersoLog.e("VersoCore", "deferred snapshot drain failed: $t")
            }
        }
        try {
            drainDictionary()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "dictionary drain failed: $t")
        }
        try {
            drainStats()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "stats drain failed: $t")
        }
        try {
            drainNotes()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "notes drain failed: $t")
        }
        try {
            drainCredentials()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "credentials drain failed: $t")
        }
        try {
            lookupsOnline.drain()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "online drain failed: $t")
        }
        try {
            progressSync.drain()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "sync drain failed: $t")
        }
    }

    private fun drainFonts() {
        if (!fontsRequested.get() || fontsReady.value.isNotEmpty()) return
        val app = app ?: return
        val fonts = try {
            app.availableFonts(fontsLanguage).orEmpty().map { it.toModel() }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "available_fonts failed: $e")
            emptyList()
        }
        if (fonts.isNotEmpty()) fontsReady.value = fonts
    }

    private fun drainStats() = stats.drain({ it.drain() }) { event ->
        when (event) {
            is RustStatsEvent.Overview -> publish(StatsEvent.Overview(event.requestId.toLong(), event.overview.toModel()))
            is RustStatsEvent.Books ->
                publish(StatsEvent.Books(event.requestId.toLong(), event.books.map { it.toModel() }))
            is RustStatsEvent.Book ->
                publish(StatsEvent.Book(event.requestId.toLong(), event.bookId, event.book?.toModel()))
            is RustStatsEvent.Calendar -> publish(StatsEvent.Calendar(event.requestId.toLong(), event.calendar.toModel()))
            is RustStatsEvent.Day -> publish(StatsEvent.Day(event.requestId.toLong(), event.day.toModel()))
            is RustStatsEvent.ThisRead -> publish(StatsEvent.ThisRead(event.requestId.toLong(), event.read?.toModel()))
            is RustStatsEvent.Home -> publish(StatsEvent.Home(event.requestId.toLong(), event.home.toModel()))
            is RustStatsEvent.Reset -> publish(StatsEvent.Reset(event.requestId.toLong(), event.bookId, event.error))
            is RustStatsEvent.WorkerGone -> stats.lose()
        }
    }

    private fun publish(event: StatsEvent) {
        if (!statsFlow.tryEmit(event)) VersoLog.w("VersoCore", "stats result dropped: a collector is behind")
    }

    private fun drainCredentials() = credentials.drain({ it.drain() }) { event ->
        when (event) {
            is RustCredentialsEvent.Loaded -> {
                secretsLoaded = true
                savedDeepLKey.value = SavedDeepLKey(event.deepl?.toModel())
                progressSync.start()
            }
            is RustCredentialsEvent.DeepL -> {
                savedDeepLKey.value = SavedDeepLKey(event.deepl?.toModel())
                pendingDeepLKeys.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(if (event.saved) DeepLKeyResult.Saved else DeepLKeyResult.Failed)
                }
            }
            RustCredentialsEvent.WorkerGone -> credentials.lose()
        }
    }

    private fun onCredentialsLost() {
        if (savedDeepLKey.value == null) savedDeepLKey.value = SavedDeepLKey(DeepLTier.Unknown)
        failDeepLKeys()
        if (secretsLoaded) return
        // Only a DeepL change would open them again, and sync can't start without them.
        try {
            credentials.use {}
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "open_credentials failed: $e")
        }
    }

    private fun failDeepLKeys() {
        pendingDeepLKeys.values.forEach { if (it.isActive) it.resume(DeepLKeyResult.Failed) }
        pendingDeepLKeys.clear()
    }

    private fun drainNotes() = notes.drain({ it.drain() }) { event ->
        when (event) {
            is RustNotesEvent.Entries -> publish(NotesEvent.Entries(event.requestId.toLong(), event.entries.toModel()))
            is RustNotesEvent.Books -> publish(NotesEvent.Books(event.requestId.toLong(), event.books.toModel()))
            is RustNotesEvent.ListGone -> publish(NotesEvent.ListGone(event.requestId.toLong()))
            is RustNotesEvent.Exported -> publish(
                NotesEvent.Exported(
                    event.requestId.toLong(),
                    event.query.toModel(),
                    event.format.toModel(),
                    event.export.toModel(),
                ),
            )
            is RustNotesEvent.Edited ->
                publish(NotesEvent.Edited(event.requestId.toLong(), event.key, event.id, event.replacement))
            is RustNotesEvent.EditFailed ->
                publish(NotesEvent.EditFailed(event.requestId.toLong(), event.key, event.id, event.failure.toModel()))
            RustNotesEvent.WorkerGone -> notes.lose()
        }
    }

    private fun publish(event: NotesEvent) {
        if (!notesFlow.tryEmit(event)) VersoLog.w("VersoCore", "notes result dropped: a collector is behind")
    }

    private fun drainDictionary() = dictionary.drain({ it.drain() }) { event ->
        when (event) {
            is RustDictionaryEvent.Lookup -> {
                val result = event.result.toModel()
                if (result.complete && result.requestId == pendingLookup?.first) pendingLookup = null
                publish(result)
            }
            is RustDictionaryEvent.Packs -> packsFlow.value = event.packs.toModel()
            is RustDictionaryEvent.ManageFailed -> if (!manageFailures.tryEmit(event.error.toModel())) {
                VersoLog.w("VersoCore", "dictionary failure dropped: a collector is behind")
            }
        }
    }

    private fun publish(result: LookupResult) {
        if (!lookups.tryEmit(result)) VersoLog.w("VersoCore", "lookup result dropped: a collector is behind")
    }

    /** The dictionary was lost before the lookup's last answer. */
    private fun failLookup() {
        val (id, text) = pendingLookup ?: return
        pendingLookup = null
        publish(
            LookupResult(
                requestId = id,
                query = text,
                state = LookupState.Error,
                complete = true,
                preparing = null,
                dictionary = null,
                matches = emptyList(),
                error = LookupError.ReadFailed,
            ),
        )
    }

}

private fun RustLookupResult.toModel() = LookupResult(
    requestId = requestId.toLong(),
    query = query,
    state = state.toModel(),
    complete = complete,
    preparing = preparing?.let { LookupPreparing(it.dictionaryId, it.dictionaryName) },
    dictionary = dictionary?.toModel(),
    matches = matches.map { it.toModel() },
    error = error?.toModel(),
    sets = sets.map { LookupSet(it.id, it.name) },
    group = group?.let { group ->
        LookupGroup(group.setId, group.language?.let { DictionaryLanguage(it.code, it.name) })
    },
    missingLanguage = missingLanguage?.let { DictionaryLanguage(it.code, it.name) },
)

private fun RustLookupState.toModel() = when (this) {
    RustLookupState.FOUND -> LookupState.Found
    RustLookupState.NOT_FOUND -> LookupState.NotFound
    RustLookupState.NO_DICTIONARIES -> LookupState.NoDictionaries
    RustLookupState.DISABLED -> LookupState.Disabled
    RustLookupState.SEARCHING -> LookupState.Searching
    RustLookupState.INDEXING -> LookupState.Indexing
    RustLookupState.ERROR -> LookupState.Error
}

private fun RustLookupError.toModel(): LookupError = when (this) {
    is RustLookupError.QueryTooLong -> LookupError.QueryTooLong(maxChars.toInt())
    is RustLookupError.ReadFailed -> LookupError.ReadFailed
}

private fun RustLookupDictionary.toModel() = LookupDictionary(
    id = id,
    name = name,
    baseForms = baseForms?.let { LookupBaseForms(it.query, it.count.toInt(), it.parts) },
    entries = entries.map { it.toModel() },
)

private fun RustLookupEntry.toModel() = LookupEntry(headword = headword, blocks = blocks.map { it.toModel() })

private fun RustLookupBlock.toModel() = LookupBlock(
    kind = kind.toModel(),
    depth = depth.toInt(),
    text = text,
    spans = spans.map { it.toModel() },
)

private fun RustLookupBlockKind.toModel() = when (this) {
    RustLookupBlockKind.TEXT -> LookupBlockKind.Text
    RustLookupBlockKind.HEADING -> LookupBlockKind.Heading
    RustLookupBlockKind.GAP -> LookupBlockKind.Gap
    RustLookupBlockKind.RULE -> LookupBlockKind.Rule
    RustLookupBlockKind.NOTICE_NO_TEXT -> LookupBlockKind.NoticeNoText
    RustLookupBlockKind.NOTICE_OMITTED -> LookupBlockKind.NoticeOmitted
}

private fun RustLookupSpan.toModel() = LookupSpan(
    start = start.toInt(),
    end = end.toInt(),
    bold = bold,
    italic = italic,
    muted = muted,
    phonetic = phonetic,
    link = link,
)

private fun RustLookupMatch.toModel() = LookupMatch(
    dictionaryId = dictionaryId,
    dictionaryName = dictionaryName,
    query = query,
    headwords = headwords,
)

private fun NotesQuery.toRust() = RustNotesQuery(
    scope = scope.toRust(),
    show = show.toRust(),
    color = color?.toRust(),
    text = text,
    sort = sort.toRust(),
)

private fun NotesScope.toRust(): RustNotesScope = when (this) {
    NotesScope.All -> RustNotesScope.All
    is NotesScope.Book -> RustNotesScope.Book(key)
    is NotesScope.LibraryBook -> RustNotesScope.LibraryBook(id)
}

private fun NotesShow.toRust(): RustNotesShow = when (this) {
    NotesShow.All -> RustNotesShow.ALL
    NotesShow.Notes -> RustNotesShow.NOTES
    NotesShow.Highlights -> RustNotesShow.HIGHLIGHTS
    NotesShow.Bookmarks -> RustNotesShow.BOOKMARKS
}

private fun NotesSort.toRust(): RustNotesSort = when (this) {
    NotesSort.Newest -> RustNotesSort.NEWEST
    NotesSort.Oldest -> RustNotesSort.OLDEST
    NotesSort.ByBook -> RustNotesSort.BY_BOOK
    NotesSort.BookOrder -> RustNotesSort.BOOK_ORDER
}

private fun NotesBookSort.toRust(): RustNotesBookSort = when (this) {
    NotesBookSort.Recent -> RustNotesBookSort.RECENT
    NotesBookSort.MostEntries -> RustNotesBookSort.MOST_ENTRIES
    NotesBookSort.Title -> RustNotesBookSort.TITLE
}

private fun NotesExportFormat.toRust(): RustNotesExportFormat = when (this) {
    NotesExportFormat.Markdown -> RustNotesExportFormat.MARKDOWN
    NotesExportFormat.Text -> RustNotesExportFormat.TEXT
}

private fun RustNotesExport.toModel() = NotesExport(
    fileName = fileName,
    text = text,
    total = total.toInt(),
    included = included.toInt(),
    truncated = truncated,
)

private fun RustNotesQuery.toModel() = NotesQuery(
    scope = scope.toModel(),
    show = show.toModel(),
    color = color?.toModel(),
    text = text,
    sort = sort.toModel(),
)

private fun RustNotesScope.toModel(): NotesScope = when (this) {
    RustNotesScope.All -> NotesScope.All
    is RustNotesScope.Book -> NotesScope.Book(key)
    is RustNotesScope.LibraryBook -> NotesScope.LibraryBook(id)
}

private fun RustNotesShow.toModel(): NotesShow = when (this) {
    RustNotesShow.ALL -> NotesShow.All
    RustNotesShow.NOTES -> NotesShow.Notes
    RustNotesShow.HIGHLIGHTS -> NotesShow.Highlights
    RustNotesShow.BOOKMARKS -> NotesShow.Bookmarks
}

private fun RustNotesSort.toModel(): NotesSort = when (this) {
    RustNotesSort.NEWEST -> NotesSort.Newest
    RustNotesSort.OLDEST -> NotesSort.Oldest
    RustNotesSort.BY_BOOK -> NotesSort.ByBook
    RustNotesSort.BOOK_ORDER -> NotesSort.BookOrder
}

private fun RustNotesExportFormat.toModel(): NotesExportFormat = when (this) {
    RustNotesExportFormat.MARKDOWN -> NotesExportFormat.Markdown
    RustNotesExportFormat.TEXT -> NotesExportFormat.Text
}

private fun RustNotesEditFailure.toModel(): NotesEditFailure = when (this) {
    RustNotesEditFailure.Missing -> NotesEditFailure.Missing
    RustNotesEditFailure.Busy -> NotesEditFailure.Busy
    is RustNotesEditFailure.Failed -> NotesEditFailure.Failed(detail)
}

private fun RustNotesEntries.toModel() = NotesEntries(
    list = list.toLong(),
    offset = offset.toInt(),
    total = total.toInt(),
    entries = entries.map { it.toModel() },
    counts = counts.toModel(),
    book = book?.toModel(),
    skipped = skipped.toModel(),
    limited = limited,
    outdated = outdated,
)

private fun RustNotesBooks.toModel() = NotesBooks(
    list = list.toLong(),
    offset = offset.toInt(),
    total = total.toInt(),
    lines = lines.map { it.toModel() },
    skipped = skipped.toModel(),
    limited = limited,
    outdated = outdated,
)

private fun RustNotesBookLine.toModel() = NotesBookLine(book = book.toModel(), counts = counts.toModel(), latest = latest)

private fun RustNotesBook.toModel() = NotesBook(
    key = key,
    bookId = bookId,
    available = available,
    title = title,
    authors = authors,
)

private fun RustNotesCounts.toModel() = NotesCounts(
    highlights = highlights.toInt(),
    bookmarks = bookmarks.toInt(),
    notes = notes.toInt(),
)

private fun RustNotesSkipped.toModel() = NotesSkipped(books = books.toInt(), entries = entries.toInt())

private fun RustNoteEntry.toModel() = NoteEntry(
    id = id,
    book = book.toModel(),
    kind = kind.toModel(),
    style = style.toModel(),
    color = color.toModel(),
    quotation = quotation,
    note = note,
    chapter = chapter,
    created = created,
    startPosition = startPosition,
    endPosition = endPosition,
)

private fun RustPacksSnapshot.toModel() = PacksSnapshot(
    revision = revision.toLong(),
    catalog = catalog?.packs?.map { it.toModel() },
    fetching = fetching,
    catalogError = catalogError?.toModel(),
    installed = installed.map { it.toModel() },
    dictionaries = dictionaries.map { it.toModel() },
    sets = sets.map { it.toModel() },
    working = working?.let { PackWorking(it.id, it.step.toModel()) },
    queued = queued,
    failed = failed.map { PackFailure(it.id, it.error.toModel()) },
)

private fun RustDictionarySet.toModel() = DictionarySet(
    id = id,
    name = name,
    languages = languages,
    customOrder = customOrder,
    dictionaries = dictionaries.map { SetDictionary(it.id, it.enabled) },
)

private fun RustSetDictionary.toModel() = SetDictionary(id = id, enabled = enabled)

private fun RustPackInfo.toModel() = PackInfo(
    id = id,
    version = version,
    name = name,
    description = description,
    kind = when (kind) {
        RustPackKind.DICTIONARY -> PackKind.Dictionary
        RustPackKind.THESAURUS -> PackKind.Thesaurus
    },
    category = when (category) {
        RustPackCategory.ENGLISH_EXPLANATIONS -> PackCategory.EnglishExplanations
        RustPackCategory.TO_ENGLISH -> PackCategory.ToEnglish
        RustPackCategory.THESAURUS -> PackCategory.Thesaurus
        RustPackCategory.MONOLINGUAL -> PackCategory.Monolingual
    },
    languageFrom = languageFrom,
    languageTo = languageTo,
    variant = when (variant) {
        RustPackVariant.FULL -> PackVariant.Full
        RustPackVariant.COMPACT -> PackVariant.Compact
    },
    downloadBytes = downloadBytes.toLong(),
    unpackedBytes = unpackedBytes.toLong(),
    licence = licence,
    installedVersion = installedVersion,
    updateAvailable = updateAvailable,
)

private fun RustInstalledDictionary.toModel() = InstalledDictionary(
    id = id,
    name = name,
    packId = packId,
    wordCount = wordCount?.toInt(),
    enabled = enabled,
    unreadable = error != null,
)

private fun RustPackStep.toModel(): PackStep = when (this) {
    is RustPackStep.Preparing -> PackStep.Preparing
    is RustPackStep.Downloading -> PackStep.Downloading(done.toLong(), total.toLong())
    is RustPackStep.Unpacking -> PackStep.Unpacking
    is RustPackStep.Installing -> PackStep.Installing
    is RustPackStep.Removing -> PackStep.Removing
}

private fun RustPackError.toModel(): PackError = when (this) {
    is RustPackError.LowBattery -> PackError.LowBattery(percent.toInt(), minimum.toInt())
    is RustPackError.NotEnoughSpace -> PackError.NotEnoughSpace(needed.toLong(), free.toLong())
    is RustPackError.DiskFull -> PackError.DiskFull
    is RustPackError.NoNetwork -> PackError.NoNetwork
    is RustPackError.Timeout -> PackError.Timeout
    is RustPackError.Unreachable -> PackError.Unreachable
    is RustPackError.Tls -> PackError.Tls
    is RustPackError.HttpStatus -> PackError.HttpStatus(status.toInt())
    is RustPackError.BadResponse -> PackError.BadResponse
    is RustPackError.Signature -> PackError.Signature
    is RustPackError.Damaged -> PackError.Damaged
    is RustPackError.CatalogTooNew -> PackError.CatalogTooNew
    is RustPackError.CatalogInvalid -> PackError.CatalogInvalid(detail)
    is RustPackError.StaleCatalog -> PackError.StaleCatalog
    is RustPackError.UpdateApp -> PackError.UpdateApp(version)
    is RustPackError.NotOffered -> PackError.NotOffered
    is RustPackError.NotInstalled -> PackError.NotInstalled
    is RustPackError.NotSetAside -> PackError.NotSetAside
    is RustPackError.Storage -> PackError.Storage(detail)
    is RustPackError.Cancelled -> PackError.Cancelled
    is RustPackError.Other -> PackError.Other(detail)
}

private fun RustDictionaryManageError.toModel(): DictionaryManageError = when (this) {
    is RustDictionaryManageError.UnknownDictionary, is RustDictionaryManageError.UnknownSet ->
        DictionaryManageError.UnknownDictionary
    else -> DictionaryManageError.SaveFailed
}

private fun RustDeepLTier.toModel() = when (this) {
    RustDeepLTier.FREE -> DeepLTier.Free
    RustDeepLTier.PRO -> DeepLTier.Pro
    RustDeepLTier.UNKNOWN -> DeepLTier.Unknown
}

private fun DeepLKeyException.toModel() = when (this) {
    is DeepLKeyException.Empty -> DeepLKeyResult.Empty
    is DeepLKeyException.TooLong -> DeepLKeyResult.TooLong
    is DeepLKeyException.Invalid -> DeepLKeyResult.Invalid
    is DeepLKeyException.Unavailable -> DeepLKeyResult.Failed
}

private fun StatsSpan.toRust() = when (this) {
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

private fun StatsGoal.toRust() = RustStatsGoal(
    kind = kind.toRust(),
    minutes = minutes.coerceAtLeast(0).toUInt(),
    pages = pages.coerceAtLeast(0).toUInt(),
)

private fun RustStatsGoal.toModel() = StatsGoal(kind.toModel(), minutes.toInt(), pages.toInt())

private fun RustStatsTotals.toModel() = StatsTotals(
    secs = secs.toLong(),
    minutes = minutes.toLong(),
    pages = pages.toLong(),
    wordsPerMin = wordsPerMin?.toInt(),
)

private fun RustStatsBar.toModel() = StatsBar(firstDay, lastDay, totals.toModel(), sessions.toInt())

private fun RustStatsOverview.toModel() = StatsOverview(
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
    goalMetToday = goalMetToday,
    empty = empty,
    books = books.map { it.toModel() },
)

private fun RustStatsHome.toModel() = StatsHome(
    goal = goal.toModel(),
    todayIndex = todayIndex.toInt(),
    today = today.toModel(),
    week = week.toModel(),
    daysRead = daysRead.toInt(),
    days = days.map { it.toModel() },
    hasReading = hasReading,
)

private fun RustStatsBook.toModel() = StatsBook(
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
    bestYear = bestYear?.toInt(),
    bestYearSecs = bestYearSecs.toLong(),
)

private fun RustStatsRead.toModel() = StatsRead(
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

private fun RustStatsBookDetail.toModel() = StatsBookDetail(book = book.toModel(), reads = reads.map { it.toModel() })

private fun StatsCalendarKind.toRust() = when (this) {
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

private fun RustStatsCalendar.toModel() = StatsCalendar(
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

private fun RustStatsDay.toModel() = StatsDay(
    day = day,
    totals = totals.toModel(),
    sessions = sessions.map { it.toModel() },
    books = books.map { it.toModel() },
    bookId = bookId,
)

private class RustStringsAdapter(private val strings: RustStrings) : Strings {
    override val code: String get() = strings.code()
    override val name: String get() = strings.name()
    override fun t(id: String): String = strings.t(id)
    override fun fmt(id: String, args: Map<String, String>): String = strings.fmt(id, args)
    override fun count(id: String, count: Long): String = strings.count(id, count.coerceAtLeast(0L).toULong())
}

private fun RustBookFont.toModel() = BookFont(name = name, file = file, index = index.toInt())

private fun RustPhoneSettings.toModel() = PhoneSettings(
    typography = typography.toModel(),
    pageLayout = pageLayout.toModel(),
    tapZones = tapZones.toModel(),
    theme = theme.toModel(),
    themeDark = themeDark.toModel(),
    appPalette = appPalette.toModel(),
    appMode = appMode.toModel(),
    language = language,
    firstLaunchDone = firstLaunchDone,
    showReadingStats = showReadingStats,
    collectionPreviews = collectionPreviews.toModel(),
    stretchCovers = stretchCovers,
    seriesBadges = seriesBadges,
    formatBadges = formatBadges,
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation.toModel(),
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope.toModel(),
    pageNumbers = pageNumbers.toModel(),
    brightness = brightness.toInt(),
    fixedView = fixedView.toModel(),
    highlight = highlight.toModel(),
    definitionPosition = definitionPosition.toModel(),
    largeDefinitions = largeDefinitions,
    translateLanguage = translateLanguage,
    translateProvider = translateProvider.toModel(),
    syncAuto = syncAuto,
)

private fun PhoneSettings.toRust() = RustPhoneSettings(
    typography = typography.toRust(),
    pageLayout = pageLayout.toRust(),
    tapZones = tapZones.toRust(),
    theme = theme.toRust(),
    themeDark = themeDark.toRust(),
    appPalette = appPalette.toRust(),
    appMode = appMode.toRust(),
    language = language,
    firstLaunchDone = firstLaunchDone,
    showReadingStats = showReadingStats,
    collectionPreviews = collectionPreviews.toRust(),
    stretchCovers = stretchCovers,
    seriesBadges = seriesBadges,
    formatBadges = formatBadges,
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation.toRust(),
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope.toRust(),
    pageNumbers = pageNumbers.toRust(),
    brightness = brightness.coerceAtLeast(0).toUInt(),
    fixedView = fixedView.toRust(),
    highlight = highlight.toRust(),
    definitionPosition = definitionPosition.toRust(),
    largeDefinitions = largeDefinitions,
    translateLanguage = translateLanguage,
    translateProvider = translateProvider.toRust(),
    syncAuto = syncAuto,
)

private fun RustTypographySettings.toModel() = TypographySettings(
    font = font,
    sizePt = sizePt,
    weight = weight,
    contrast = contrast,
    lineSpacing = lineSpacing,
    wordSpacing = wordSpacing,
    paragraphs = paragraphs.toModel(),
    spacedIndent = spacedIndent,
    paragraphSpacing = paragraphSpacing,
    alignment = alignment.toModel(),
    hyphenate = hyphenate,
    bookStyles = bookStyles,
    bookMargins = bookMargins,
)

internal fun TypographySettings.toRust() = RustTypographySettings(
    font = font,
    sizePt = sizePt,
    weight = weight,
    contrast = contrast,
    lineSpacing = lineSpacing,
    wordSpacing = wordSpacing,
    paragraphs = paragraphs.toRust(),
    spacedIndent = spacedIndent,
    paragraphSpacing = paragraphSpacing,
    alignment = alignment.toRust(),
    hyphenate = hyphenate,
    bookStyles = bookStyles,
    bookMargins = bookMargins,
)

private fun RustPageLayoutSettings.toModel() = PageLayoutSettings(
    top = top.toModel(),
    bottom = bottom.toModel(),
    progress = progress.toModel(),
    chapterMarks = chapterMarks,
    twoPages = twoPages,
    marginsSides = marginsSides.toInt(),
    marginsTop = marginsTop.toInt(),
    marginsBottom = marginsBottom.toInt(),
)

private fun PageLayoutSettings.toRust() = RustPageLayoutSettings(
    top = top.toRust(),
    bottom = bottom.toRust(),
    progress = progress.toRust(),
    chapterMarks = chapterMarks,
    twoPages = twoPages,
    marginsSides = marginsSides.coerceAtLeast(0).toUInt(),
    marginsTop = marginsTop.coerceAtLeast(0).toUInt(),
    marginsBottom = marginsBottom.coerceAtLeast(0).toUInt(),
)

private fun RustSettingLimits.toModel() = SettingLimits(
    min = min,
    max = max,
    step = step,
    coarseFrom = coarseFrom,
    coarseStep = coarseStep,
    default = default,
)

private fun RustTextSettingsLimits.toModel() = TextSettingsLimits(
    size = size.toModel(),
    weight = weight.toModel(),
    lineSpacing = lineSpacing.toModel(),
    wordSpacing = wordSpacing.toModel(),
    paragraphSpacing = paragraphSpacing.toModel(),
    brightness = brightness.toModel(),
    defaultFont = defaultFont,
)

private fun RustReadingReset.toModel() = ReadingReset(
    id = id.toLong(),
    before = before.toModel(),
)

private fun ReadingReset.toRust() = RustReadingReset(
    id = id.coerceAtLeast(0L).toULong(),
    before = before.toRust(),
)

private fun RustReadingSettings.toModel() = ReadingSettings(
    typography = typography.toModel(),
    pageLayout = pageLayout.toModel(),
    theme = theme.toModel(),
    themeDark = themeDark.toModel(),
    brightness = brightness.toInt(),
    tapZones = tapZones.toModel(),
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation.toModel(),
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope.toModel(),
    pageNumbers = pageNumbers.toModel(),
    fixedView = fixedView.toModel(),
    highlight = highlight.toModel(),
)

private fun ReadingSettings.toRust() = RustReadingSettings(
    typography = typography.toRust(),
    pageLayout = pageLayout.toRust(),
    theme = theme.toRust(),
    themeDark = themeDark.toRust(),
    brightness = brightness.coerceAtLeast(0).toUInt(),
    tapZones = tapZones.toRust(),
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation.toRust(),
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope.toRust(),
    pageNumbers = pageNumbers.toRust(),
    fixedView = fixedView.toRust(),
    highlight = highlight.toRust(),
)

internal fun RustHighlightMark.toModel() = HighlightMark(
    style = style.toModel(),
    color = color.toModel(),
)

internal fun HighlightMark.toRust() = RustHighlightMark(
    style = style.toRust(),
    color = color.toRust(),
)

internal fun RustFixedPageView.toModel() = FixedPageView(
    fit = when (fit) {
        RustFixedFit.PAGE -> FixedFit.Page
        RustFixedFit.WIDTH -> FixedFit.Width
        RustFixedFit.ZOOM -> FixedFit.Zoom
    },
    layout = when (layout) {
        RustFixedLayout.SINGLE -> FixedLayout.Single
        RustFixedLayout.CONTINUOUS -> FixedLayout.Continuous
    },
    crop = when (crop) {
        RustFixedCrop.OFF -> FixedCrop.Off
        RustFixedCrop.AUTO -> FixedCrop.Auto
        RustFixedCrop.MANUAL -> FixedCrop.Manual
    },
    cropLeft = cropLeft.toInt(),
    cropTop = cropTop.toInt(),
    cropRight = cropRight.toInt(),
    cropBottom = cropBottom.toInt(),
    contrast = contrast.toInt(),
    invert = invert,
    zoom = zoom.toInt(),
)

internal fun FixedPageView.toRust() = RustFixedPageView(
    fit = when (fit) {
        FixedFit.Page -> RustFixedFit.PAGE
        FixedFit.Width -> RustFixedFit.WIDTH
        FixedFit.Zoom -> RustFixedFit.ZOOM
    },
    layout = when (layout) {
        FixedLayout.Single -> RustFixedLayout.SINGLE
        FixedLayout.Continuous -> RustFixedLayout.CONTINUOUS
    },
    crop = when (crop) {
        FixedCrop.Off -> RustFixedCrop.OFF
        FixedCrop.Auto -> RustFixedCrop.AUTO
        FixedCrop.Manual -> RustFixedCrop.MANUAL
    },
    cropLeft = cropLeft.coerceAtLeast(0).toUInt(),
    cropTop = cropTop.coerceAtLeast(0).toUInt(),
    cropRight = cropRight.coerceAtLeast(0).toUInt(),
    cropBottom = cropBottom.coerceAtLeast(0).toUInt(),
    contrast = contrast.coerceAtLeast(0).toUInt(),
    invert = invert,
    zoom = zoom.coerceAtLeast(0).toUInt(),
)

private fun RustFixedPageLimits.toModel() = FixedPageLimits(
    trim = trim.toModel(),
    contrast = contrast.toModel(),
    zoom = zoom.toModel(),
)

private fun RustBarSettings.toModel() = BarSettings(
    on = on,
    left = left?.toModel(),
    center = center?.toModel(),
    right = right?.toModel(),
)

private fun BarSettings.toRust() = RustBarSettings(
    on = on,
    left = left?.toRust(),
    center = center?.toRust(),
    right = right?.toRust(),
)

private fun RustBarItem.toModel(): BarItem = when (this) {
    RustBarItem.CHAPTER_TITLE -> BarItem.ChapterTitle
    RustBarItem.CHAPTER_PAGES_LEFT -> BarItem.ChapterPagesLeft
    RustBarItem.BOOK_TITLE -> BarItem.BookTitle
    RustBarItem.AUTHOR -> BarItem.Author
    RustBarItem.PAGES_LEFT -> BarItem.PagesLeft
    RustBarItem.PAGE_IN_CHAPTER -> BarItem.PageInChapter
    RustBarItem.TIME_LEFT_CHAPTER -> BarItem.TimeLeftChapter
    RustBarItem.PERCENT -> BarItem.Percent
    RustBarItem.PAGE -> BarItem.Page
    RustBarItem.PAGE_TOTAL -> BarItem.PageTotal
    RustBarItem.BOOK_PAGE -> BarItem.BookPage
    RustBarItem.TIME_LEFT_BOOK -> BarItem.TimeLeftBook
    RustBarItem.CLOCK24H -> BarItem.Clock24h
    RustBarItem.CLOCK12H -> BarItem.Clock12h
    RustBarItem.BATTERY -> BarItem.Battery
}

private fun BarItem.toRust(): RustBarItem = when (this) {
    BarItem.ChapterTitle -> RustBarItem.CHAPTER_TITLE
    BarItem.ChapterPagesLeft -> RustBarItem.CHAPTER_PAGES_LEFT
    BarItem.BookTitle -> RustBarItem.BOOK_TITLE
    BarItem.Author -> RustBarItem.AUTHOR
    BarItem.PagesLeft -> RustBarItem.PAGES_LEFT
    BarItem.PageInChapter -> RustBarItem.PAGE_IN_CHAPTER
    BarItem.TimeLeftChapter -> RustBarItem.TIME_LEFT_CHAPTER
    BarItem.Percent -> RustBarItem.PERCENT
    BarItem.Page -> RustBarItem.PAGE
    BarItem.PageTotal -> RustBarItem.PAGE_TOTAL
    BarItem.BookPage -> RustBarItem.BOOK_PAGE
    BarItem.TimeLeftBook -> RustBarItem.TIME_LEFT_BOOK
    BarItem.Clock24h -> RustBarItem.CLOCK24H
    BarItem.Clock12h -> RustBarItem.CLOCK12H
    BarItem.Battery -> RustBarItem.BATTERY
}

private fun RustTheme.toModel(): Theme = when (this) {
    RustTheme.LIGHT -> Theme.Light
    RustTheme.SEPIA -> Theme.Sepia
    RustTheme.DARK -> Theme.Dark
    RustTheme.BLACK -> Theme.Black
    RustTheme.SOLARIZED_LIGHT -> Theme.SolarizedLight
    RustTheme.SOLARIZED_DARK -> Theme.SolarizedDark
    RustTheme.GRUVBOX_LIGHT -> Theme.GruvboxLight
    RustTheme.GRUVBOX_DARK -> Theme.GruvboxDark
    RustTheme.NORD_LIGHT -> Theme.NordLight
    RustTheme.NORD -> Theme.Nord
    RustTheme.DRACULA_ALUCARD -> Theme.DraculaAlucard
    RustTheme.DRACULA -> Theme.Dracula
    RustTheme.CATPPUCCIN_LATTE -> Theme.CatppuccinLatte
    RustTheme.CATPPUCCIN_MOCHA -> Theme.CatppuccinMocha
    RustTheme.GITHUB_LIGHT -> Theme.GitHubLight
    RustTheme.GITHUB_DARK -> Theme.GitHubDark
    RustTheme.TOKYO_NIGHT_LIGHT -> Theme.TokyoNightLight
    RustTheme.TOKYO_NIGHT -> Theme.TokyoNight
}

private fun Theme.toRust(): RustTheme = when (this) {
    Theme.Light -> RustTheme.LIGHT
    Theme.Sepia -> RustTheme.SEPIA
    Theme.Dark -> RustTheme.DARK
    Theme.Black -> RustTheme.BLACK
    Theme.SolarizedLight -> RustTheme.SOLARIZED_LIGHT
    Theme.SolarizedDark -> RustTheme.SOLARIZED_DARK
    Theme.GruvboxLight -> RustTheme.GRUVBOX_LIGHT
    Theme.GruvboxDark -> RustTheme.GRUVBOX_DARK
    Theme.NordLight -> RustTheme.NORD_LIGHT
    Theme.Nord -> RustTheme.NORD
    Theme.DraculaAlucard -> RustTheme.DRACULA_ALUCARD
    Theme.Dracula -> RustTheme.DRACULA
    Theme.CatppuccinLatte -> RustTheme.CATPPUCCIN_LATTE
    Theme.CatppuccinMocha -> RustTheme.CATPPUCCIN_MOCHA
    Theme.GitHubLight -> RustTheme.GITHUB_LIGHT
    Theme.GitHubDark -> RustTheme.GITHUB_DARK
    Theme.TokyoNightLight -> RustTheme.TOKYO_NIGHT_LIGHT
    Theme.TokyoNight -> RustTheme.TOKYO_NIGHT
}

private fun RustLanguageResolution.toModel() = LanguageResolution(code, name, matched)

private fun RustLocaleInfo.toModel() = LocaleInfo(code, name)

private fun RustAppearancePalette.toModel(): AppearancePalette = when (this) {
    RustAppearancePalette.MODERN -> AppearancePalette.Modern
    RustAppearancePalette.WARM -> AppearancePalette.Warm
    RustAppearancePalette.SOLARIZED -> AppearancePalette.Solarized
    RustAppearancePalette.GRUVBOX -> AppearancePalette.Gruvbox
    RustAppearancePalette.NORD -> AppearancePalette.Nord
    RustAppearancePalette.DRACULA -> AppearancePalette.Dracula
    RustAppearancePalette.CATPPUCCIN -> AppearancePalette.Catppuccin
    RustAppearancePalette.GITHUB -> AppearancePalette.GitHub
    RustAppearancePalette.TOKYO_NIGHT -> AppearancePalette.TokyoNight
}

private fun AppearancePalette.toRust(): RustAppearancePalette = when (this) {
    AppearancePalette.Modern -> RustAppearancePalette.MODERN
    AppearancePalette.Warm -> RustAppearancePalette.WARM
    AppearancePalette.Solarized -> RustAppearancePalette.SOLARIZED
    AppearancePalette.Gruvbox -> RustAppearancePalette.GRUVBOX
    AppearancePalette.Nord -> RustAppearancePalette.NORD
    AppearancePalette.Dracula -> RustAppearancePalette.DRACULA
    AppearancePalette.Catppuccin -> RustAppearancePalette.CATPPUCCIN
    AppearancePalette.GitHub -> RustAppearancePalette.GITHUB
    AppearancePalette.TokyoNight -> RustAppearancePalette.TOKYO_NIGHT
}

private fun RustDefinitionPosition.toModel(): DefinitionPosition = when (this) {
    RustDefinitionPosition.AUTOMATIC -> DefinitionPosition.Automatic
    RustDefinitionPosition.ABOVE -> DefinitionPosition.Above
    RustDefinitionPosition.BELOW -> DefinitionPosition.Below
}

private fun DefinitionPosition.toRust(): RustDefinitionPosition = when (this) {
    DefinitionPosition.Automatic -> RustDefinitionPosition.AUTOMATIC
    DefinitionPosition.Above -> RustDefinitionPosition.ABOVE
    DefinitionPosition.Below -> RustDefinitionPosition.BELOW
}

private fun RustCollectionPreviews.toModel(): CollectionPreviews = when (this) {
    RustCollectionPreviews.MOSAICS -> CollectionPreviews.Mosaics
    RustCollectionPreviews.STACKS -> CollectionPreviews.Stacks
}

private fun CollectionPreviews.toRust(): RustCollectionPreviews = when (this) {
    CollectionPreviews.Mosaics -> RustCollectionPreviews.MOSAICS
    CollectionPreviews.Stacks -> RustCollectionPreviews.STACKS
}

private fun RustAppearanceMode.toModel(): AppearanceMode = when (this) {
    RustAppearanceMode.SYSTEM -> AppearanceMode.System
    RustAppearanceMode.LIGHT -> AppearanceMode.Light
    RustAppearanceMode.DARK -> AppearanceMode.Dark
    RustAppearanceMode.BLACK -> AppearanceMode.Black
}

private fun AppearanceMode.toRust(): RustAppearanceMode = when (this) {
    AppearanceMode.System -> RustAppearanceMode.SYSTEM
    AppearanceMode.Light -> RustAppearanceMode.LIGHT
    AppearanceMode.Dark -> RustAppearanceMode.DARK
    AppearanceMode.Black -> RustAppearanceMode.BLACK
}

private fun RustTapZone.toModel(): TapZone = when (this) {
    RustTapZone.STANDARD -> TapZone.Standard
    RustTapZone.MIRRORED -> TapZone.Mirrored
    RustTapZone.HALVES -> TapZone.Halves
    RustTapZone.SWIPE_ONLY -> TapZone.SwipeOnly
}

private fun TapZone.toRust(): RustTapZone = when (this) {
    TapZone.Standard -> RustTapZone.STANDARD
    TapZone.Mirrored -> RustTapZone.MIRRORED
    TapZone.Halves -> RustTapZone.HALVES
    TapZone.SwipeOnly -> RustTapZone.SWIPE_ONLY
}

private fun RustRotation.toModel(): Rotation = when (this) {
    RustRotation.FOLLOW_PHONE -> Rotation.FollowPhone
    RustRotation.PORTRAIT -> Rotation.Portrait
    RustRotation.LANDSCAPE -> Rotation.Landscape
}

private fun Rotation.toRust(): RustRotation = when (this) {
    Rotation.FollowPhone -> RustRotation.FOLLOW_PHONE
    Rotation.Portrait -> RustRotation.PORTRAIT
    Rotation.Landscape -> RustRotation.LANDSCAPE
}

private fun RustParagraphsMode.toModel(): ParagraphsMode = when (this) {
    RustParagraphsMode.BOOK -> ParagraphsMode.Book
    RustParagraphsMode.INDENTED -> ParagraphsMode.Indented
    RustParagraphsMode.SPACED -> ParagraphsMode.Spaced
}

private fun ParagraphsMode.toRust(): RustParagraphsMode = when (this) {
    ParagraphsMode.Book -> RustParagraphsMode.BOOK
    ParagraphsMode.Indented -> RustParagraphsMode.INDENTED
    ParagraphsMode.Spaced -> RustParagraphsMode.SPACED
}

private fun RustTextAlignment.toModel(): TextAlignment = when (this) {
    RustTextAlignment.BOOK -> TextAlignment.Book
    RustTextAlignment.LEFT -> TextAlignment.Left
    RustTextAlignment.JUSTIFY -> TextAlignment.Justify
}

private fun TextAlignment.toRust(): RustTextAlignment = when (this) {
    TextAlignment.Book -> RustTextAlignment.BOOK
    TextAlignment.Left -> RustTextAlignment.LEFT
    TextAlignment.Justify -> RustTextAlignment.JUSTIFY
}

private fun RustProgressLineMode.toModel(): ProgressLineMode = when (this) {
    RustProgressLineMode.OFF -> ProgressLineMode.Off
    RustProgressLineMode.TOP -> ProgressLineMode.Top
    RustProgressLineMode.BOTTOM -> ProgressLineMode.Bottom
}

private fun ProgressLineMode.toRust(): RustProgressLineMode = when (this) {
    ProgressLineMode.Off -> RustProgressLineMode.OFF
    ProgressLineMode.Top -> RustProgressLineMode.TOP
    ProgressLineMode.Bottom -> RustProgressLineMode.BOTTOM
}

private fun RustProgressScope.toModel(): ProgressScope = when (this) {
    RustProgressScope.BOOK -> ProgressScope.Book
    RustProgressScope.CHAPTER -> ProgressScope.Chapter
}

private fun ProgressScope.toRust(): RustProgressScope = when (this) {
    ProgressScope.Book -> RustProgressScope.BOOK
    ProgressScope.Chapter -> RustProgressScope.CHAPTER
}

private fun RustPageNumberSource.toModel(): PageNumberSource = when (this) {
    RustPageNumberSource.SCREEN -> PageNumberSource.Screen
    RustPageNumberSource.BOOK -> PageNumberSource.Book
}

private fun PageNumberSource.toRust(): RustPageNumberSource = when (this) {
    PageNumberSource.Screen -> RustPageNumberSource.SCREEN
    PageNumberSource.Book -> RustPageNumberSource.BOOK
}
