package app.versoreader.shared.core

import android.content.res.AssetManager
import java.io.File
import java.io.IOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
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
import uniffi.verso_mobile.CollectionPreviews as RustCollectionPreviews
import uniffi.verso_mobile.DefinitionPosition as RustDefinitionPosition
import uniffi.verso_mobile.LanguageResolution as RustLanguageResolution
import uniffi.verso_mobile.LocaleInfo as RustLocaleInfo
import uniffi.verso_mobile.HighlightMark as RustHighlightMark
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.PageLayoutSettings as RustPageLayoutSettings
import uniffi.verso_mobile.PageNumberSource as RustPageNumberSource
import uniffi.verso_mobile.ParagraphsMode as RustParagraphsMode
import uniffi.verso_mobile.PhoneSettings as RustPhoneSettings
import uniffi.verso_mobile.ProgressLineMode as RustProgressLineMode
import uniffi.verso_mobile.ProgressScope as RustProgressScope
import uniffi.verso_mobile.Rotation as RustRotation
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

    /** The saved logins' object; on the dispatcher. */
    private val credentials: BridgeObject<RustCredentials> =
        BridgeObject("credentials", { app?.openCredentials(secretsDir, secretCipher) }) { onCredentialsLost() }

    /** Whether the saved logins were read, which sync waits for. */
    private var secretsLoaded = false
    private val savedDeepLKey = MutableStateFlow<SavedDeepLKey?>(null)
    override val deepLKey: StateFlow<SavedDeepLKey?> = savedDeepLKey.asStateFlow()

    /** The DeepL key changes that wait for their answer, by request id; on the dispatcher. */
    private val pendingDeepLKeys = mutableMapOf<Long, CancellableContinuation<DeepLKeyResult>>()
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
    private val androidDictionaries =
        AndroidDictionaries(dispatcher, { app?.dictionary() }) { activeReader.value?.rustSession }
    override val dictionaries: Dictionaries get() = androidDictionaries
    private val androidStats = AndroidStats(dispatcher) { app?.stats() }
    override val stats: Stats get() = androidStats
    private val androidNotes = AndroidNotes(dispatcher) { app }
    override val notes: Notes get() = androidNotes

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
            androidDictionaries.start()
            val session = AndroidReaderSession(bookId, app.openReader(bookId, screen.toRust(), appDark), dispatcher, {
                books.linkedFolders.scanAgain(bookId)
            }) { ended ->
                if (activeReader.value === ended) activeReader.value = null
                // Frees Hunspell and the lookup's memory; the next lookup loads them again.
                androidDictionaries.readerClosed()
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
                androidDictionaries.close()
                androidStats.close()
                androidNotes.close()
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
        androidDictionaries.close()
        androidStats.close()
        androidNotes.close()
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
            androidDictionaries.drain()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "dictionary drain failed: $t")
        }
        try {
            androidStats.drain()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "stats drain failed: $t")
        }
        try {
            androidNotes.drain()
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
