package app.versoreader.shared.core

import android.content.res.AssetManager
import app.versoreader.shared.traced
import java.io.File
import java.io.IOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.concurrent.thread
import kotlin.coroutines.resume
import uniffi.verso_mobile.App
import uniffi.verso_mobile.AppConfig
import uniffi.verso_mobile.BookFont as RustBookFont
import uniffi.verso_mobile.LanguageResolution as RustLanguageResolution
import uniffi.verso_mobile.LocaleInfo as RustLocaleInfo
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.Strings as RustStrings
import uniffi.verso_mobile.Waker
import uniffi.verso_mobile.resolveLanguage as rustResolveLanguage
import uniffi.verso_mobile.supportedLocales as rustSupportedLocales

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
    private val androidSettings = AndroidSettings(dispatcher) { app }
    override val settings: Settings get() = androidSettings
    // Sync signs in with the saved logins, so it waits until they were read.
    private val androidCredentials = AndroidCredentials(
        dispatcher,
        { app?.openCredentials(secretsDir, secretCipher) },
        onLoaded = { progressSync.start() },
    )
    override val credentials: Credentials get() = androidCredentials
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
            books.setLanguage(resolution.code)
            if (stringsFlow.value == null || currentLanguageCode != resolution.code) {
                try {
                    val strings = RustStrings(resolution.code)
                    rustStrings?.let { retiredStrings += it }
                    rustStrings = strings
                    currentLanguageCode = resolution.code
                    stringsFlow.value = cachedStrings(strings)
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
            androidCredentials.settle()
            try {
                // Saves the open book, if any.
                activeReader.value?.end(saved = true)
                activeReader.value = null
                books.close()
                androidDictionaries.close()
                androidStats.close()
                androidNotes.close()
                androidCredentials.close()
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
            androidCredentials.start()
            val strings = app.strings()
            rustStrings?.close()
            rustStrings = strings
            currentLanguageCode = strings.code()
            stringsFlow.value = cachedStrings(strings)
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
        androidCredentials.close()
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
            stringsFlow.value = cachedStrings(english)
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
            androidCredentials.drain()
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
}

/** One cache per Rust object, so a language change starts empty. */
private fun cachedStrings(strings: RustStrings): Strings {
    val adapter = RustStringsAdapter(strings)
    return CachedStrings(adapter, template = adapter::template)
}

private class RustStringsAdapter(private val strings: RustStrings) : Strings {
    override val code: String get() = strings.code()
    override val name: String get() = strings.name()
    override fun t(id: String): String = traced("verso.text.t") { strings.t(id) }
    override fun fmt(id: String, args: Map<String, String>): String = traced("verso.text.fmt") { strings.fmt(id, args) }
    fun template(id: String) = traced("verso.text.template") { strings.template(id) }
    override fun count(id: String, count: Long): String =
        traced("verso.text.count") { strings.count(id, count.coerceAtLeast(0L).toULong()) }
}

private fun RustBookFont.toModel() = BookFont(name = name, file = file, index = index.toInt())

private fun RustLanguageResolution.toModel() = LanguageResolution(code, name, matched)

private fun RustLocaleInfo.toModel() = LocaleInfo(code, name)
