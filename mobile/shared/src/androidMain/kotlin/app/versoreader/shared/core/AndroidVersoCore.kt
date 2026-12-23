package app.versoreader.shared.core

import android.content.res.AssetManager
import android.os.ParcelFileDescriptor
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
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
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
import uniffi.verso_mobile.BookAction as RustBookAction
import uniffi.verso_mobile.BookActionError as RustBookActionError
import uniffi.verso_mobile.BookDetails as RustBookDetails
import uniffi.verso_mobile.BookFont as RustBookFont
import uniffi.verso_mobile.BookFolder as RustBookFolder
import uniffi.verso_mobile.BookItem as RustBookItem
import uniffi.verso_mobile.BookLink as RustBookLink
import uniffi.verso_mobile.BookStatus as RustBookStatus
import uniffi.verso_mobile.BatteryReading as RustBatteryReading
import uniffi.verso_mobile.CollectionAction as RustCollectionAction
import uniffi.verso_mobile.CollectionChange as RustCollectionChange
import uniffi.verso_mobile.CollectionError as RustCollectionError
import uniffi.verso_mobile.CollectionPreviews as RustCollectionPreviews
import uniffi.verso_mobile.DefinitionPosition as RustDefinitionPosition
import uniffi.verso_mobile.CollectionSummary as RustCollectionSummary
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
import uniffi.verso_mobile.HomeBook as RustHomeBook
import uniffi.verso_mobile.HomeSnapshot as RustHomeSnapshot
import uniffi.verso_mobile.ImportException
import uniffi.verso_mobile.LibraryBrowse as RustLibraryBrowse
import uniffi.verso_mobile.LibraryEvent as RustLibraryEvent
import uniffi.verso_mobile.LibraryGroup as RustLibraryGroup
import uniffi.verso_mobile.LibraryGroupCover as RustLibraryGroupCover
import uniffi.verso_mobile.LibraryGroupSort as RustLibraryGroupSort
import uniffi.verso_mobile.LibraryHandle
import uniffi.verso_mobile.LibraryListing as RustLibraryListing
import uniffi.verso_mobile.LibraryQuery as RustLibraryQuery
import uniffi.verso_mobile.LibraryQuerySource as RustLibraryQuerySource
import uniffi.verso_mobile.LibrarySnapshot as RustLibrarySnapshot
import uniffi.verso_mobile.LibrarySort as RustLibrarySort
import uniffi.verso_mobile.LibraryStatus as RustLibraryStatus
import uniffi.verso_mobile.LinkFailure as RustLinkFailure
import uniffi.verso_mobile.LinkedBookCheck as RustLinkedBookCheck
import uniffi.verso_mobile.LinkedDocument as RustLinkedDocument
import uniffi.verso_mobile.LinkedFileChange as RustLinkedFileChange
import uniffi.verso_mobile.LinkedFileEdit as RustLinkedFileEdit
import uniffi.verso_mobile.LinkedFileError as RustLinkedFileError
import uniffi.verso_mobile.LinkedFileFailure as RustLinkedFileFailure
import uniffi.verso_mobile.LinkedFileTarget as RustLinkedFileTarget
import uniffi.verso_mobile.LinkedFolder as RustLinkedFolder
import uniffi.verso_mobile.LanguageResolution as RustLanguageResolution
import uniffi.verso_mobile.LinkedListing as RustLinkedListing
import uniffi.verso_mobile.LocaleInfo as RustLocaleInfo
import uniffi.verso_mobile.LookupBlock as RustLookupBlock
import uniffi.verso_mobile.LookupBlockKind as RustLookupBlockKind
import uniffi.verso_mobile.LookupDictionary as RustLookupDictionary
import uniffi.verso_mobile.LookupEntry as RustLookupEntry
import uniffi.verso_mobile.HighlightColor as RustHighlightColor
import uniffi.verso_mobile.HighlightMark as RustHighlightMark
import uniffi.verso_mobile.HighlightStyle as RustHighlightStyle
import uniffi.verso_mobile.LookupError as RustLookupError
import uniffi.verso_mobile.LookupMatch as RustLookupMatch
import uniffi.verso_mobile.LookupResult as RustLookupResult
import uniffi.verso_mobile.LookupSpan as RustLookupSpan
import uniffi.verso_mobile.LookupState as RustLookupState
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.NextBook as RustNextBook
import uniffi.verso_mobile.NextBookKind as RustNextBookKind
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
import uniffi.verso_mobile.SizeLimit as RustSizeLimit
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

private fun collectionUnavailable(reason: String): CollectionResult.Failed =
    CollectionResult.Failed(CollectionError.Failed(reason))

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
    private val snapshot = MutableStateFlow<LibrarySnapshot?>(null)
    private val status = MutableStateFlow<LibraryStatus?>(null)
    private val home = MutableStateFlow<HomeSnapshot?>(null)
    private val events = MutableSharedFlow<LibraryEvent>(extraBufferCapacity = 64)
    private val stringsFlow = MutableStateFlow<Strings?>(null)
    private val openErrorFlow = MutableStateFlow<String?>(null)
    private val fontsReady = MutableStateFlow<List<BookFont>>(emptyList())
    private val fontsRequested = AtomicBoolean(false)
    @Volatile
    private var fontsLanguage: String? = null
    private val engineFiles = EngineFiles(assets, File(filesDir, "verso"), engineMarker)

    override val strings: StateFlow<Strings?> = stringsFlow.asStateFlow()
    override val openError: StateFlow<String?> = openErrorFlow.asStateFlow()
    override val librarySnapshot: StateFlow<LibrarySnapshot?> = snapshot.asStateFlow()
    override val libraryStatus: StateFlow<LibraryStatus?> = status.asStateFlow()
    override val homeSnapshot: StateFlow<HomeSnapshot?> = home.asStateFlow()
    override val libraryEvents: SharedFlow<LibraryEvent> = events.asSharedFlow()

    private var app: App? = null
    @Volatile
    private var library: LibraryHandle? = null
    private var dictionary: RustDictionary? = null
    private var stats: RustStats? = null
    private val statsFlow = MutableSharedFlow<StatsEvent>(extraBufferCapacity = 32)
    override val statsEvents: SharedFlow<StatsEvent> = statsFlow.asSharedFlow()
    private var credentials: RustCredentials? = null
    private val savedDeepLKey = MutableStateFlow<SavedDeepLKey?>(null)
    override val deepLKey: StateFlow<SavedDeepLKey?> = savedDeepLKey.asStateFlow()
    private val pendingDeepLKeys = mutableMapOf<Long, CancellableContinuation<DeepLKeyResult>>()
    private var notes: RustNotes? = null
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
    private val pendingListings =
        mutableMapOf<LibraryQuerySource, MutableMap<Long, CancellableContinuation<LibraryListing?>>>()
    private val pendingDetails = mutableMapOf<Long, CancellableContinuation<BookDetails?>>()
    private val pendingScopeBooks = mutableMapOf<Long, CancellableContinuation<List<BookItem>?>>()
    private val pendingNextBooks = mutableMapOf<Long, CancellableContinuation<NextBook?>>()
    private val pendingCovers = mutableMapOf<Long, CancellableContinuation<ByteArray?>>()
    private val pendingImports = mutableMapOf<Long, CancellableContinuation<ImportResult>>()
    private val editReplies = LinkReplies(LinkedFileResult(0, null, LinkedFileError.Failed("worker stopped")))
    private val pendingUnlinks = mutableMapOf<Long, CancellableContinuation<Boolean>>()
    private val pendingLinkedBooks = mutableMapOf<Long, CancellableContinuation<BookItem?>>()
    private val pendingLinkedChecks = mutableMapOf<Long, CancellableContinuation<LinkedBookCheck>>()
    private val pendingFolderSaves = mutableMapOf<Long, CancellableContinuation<Boolean>>()
    private val pendingCollections =
        mutableMapOf<Long, CancellableContinuation<CollectionResult<List<CollectionSummary>>>>()
    private val pendingCollectionsHolding =
        mutableMapOf<Long, CancellableContinuation<CollectionResult<List<String>>>>()

    private val linkReplies = LinkReplies<LinkedReply>(LinkedReply.Failed(ImportError.WorkerGone))

    /** Held while a listing is handed over, so that the library isn't closed under it. */
    private val linkLock = Any()
    private var deferringSnapshot = false

    private val linkedLibrary = object : LinkedLibrary {
        override suspend fun beginScan() {
            onDispatcher { library?.beginLinkedScan() }
        }

        override suspend fun folders(): List<LinkedFolder> = onDispatcher {
            try {
                library?.linkedFolders()?.map { it.toModel() }
            } catch (e: MobileException) {
                VersoLog.w("VersoCore", "linked_folders failed: $e")
                null
            }
        }.orEmpty()

        override suspend fun reconcile(listings: List<LinkedListing>, retry: Boolean): LinkedReply {
            // Lowering a full listing (the complete one has every document) would hold up the
            // bridge dispatcher for hundreds of ms. This call only queues the job on the
            // thread-safe Library; the reply is still received and resumed on the dispatcher.
            val records = listings.map { it.toRust() }
            return suspendCancellableCoroutine { continuation ->
                val request = synchronized(linkLock) {
                    linkReplies.send({
                        try {
                            if (closed.get()) null else library?.reconcileLinks(records, retry)?.toLong()
                        } catch (e: MobileException) {
                            VersoLog.e("VersoCore", "reconcile_links failed: $e")
                            null
                        }
                    }) { if (continuation.isActive) continuation.resume(it) }
                }
                if (request != null) continuation.invokeOnCancellation { linkReplies.forget(request) }
            }
        }

        override fun stopReading() {
            dispatcher.post {
                try {
                    library?.stopLinking()
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "stop_linking failed: $e")
                }
            }
        }
    }

    /** It lives as long as the core, so no activity starts, ends or repeats a scan. */
    private val scanner = bookSource?.let {
        LinkedScanner(
            tree = AndroidLinkedTree(it.resolver),
            library = linkedLibrary,
            scope = CoroutineScope(SupervisorJob() + Dispatchers.Default.limitedParallelism(1)),
        )
    }
    override val linkedScan: StateFlow<LinkedScan> = scanner?.state ?: MutableStateFlow(LinkedScan())
    override val dismissedUnreadable = DismissedUnreadable()

    /** Whether the app's own scan was started, or there was nothing to scan. */
    private var scannedAtStart = false

    private val waker = object : Waker {
        override fun wake() {
            dispatcher.wake()
        }
    }

    private val dispatcher = BridgeDispatcher(::drain)
    private val lookupsOnline = AndroidOnline(dispatcher) { app }
    override val online: OnlineLookups get() = lookupsOnline
    private val progressSync = AndroidProgressSync(dispatcher) { app }
    override val sync: ProgressSync get() = progressSync

    init {
        dispatcher.post { open() }
    }

    override fun rescan() {
        dispatcher.post {
            try {
                library?.rescan()
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "rescan failed: $e")
            }
        }
    }

    override suspend fun linkedFolders(): List<LinkedFolder> = linkedLibrary.folders()

    override suspend fun saveLinkedFolder(folder: LinkedFolder): Boolean =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.addLinkedFolder(RustLinkedFolder(folder.uri, folder.authority, folder.label))?.toLong()
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "add_linked_folder failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(false)
                } else {
                    pendingFolderSaves[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { if (pendingFolderSaves[request] === continuation) pendingFolderSaves.remove(request) }
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(false)
        }

    override suspend fun linkedBook(authority: String, documentId: String): BookItem? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.linkedBookFor(authority, documentId)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "linked_book_for failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pendingLinkedBooks[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { if (pendingLinkedBooks[request] === continuation) pendingLinkedBooks.remove(request) }
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    override suspend fun checkLinkedBook(bookId: String): LinkedBookCheck =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.checkLinkedBook(bookId)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "check_linked_book failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(LinkedBookCheck.Open)
                } else {
                    pendingLinkedChecks[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { if (pendingLinkedChecks[request] === continuation) pendingLinkedChecks.remove(request) }
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(LinkedBookCheck.Open)
        }

    override suspend fun rescanLinkedFolders(folders: List<LinkedFolder>) {
        scanner?.scanAndWait(folders.ifEmpty { null })
    }

    override fun scanLinkedFolders(folders: List<LinkedFolder>?, retry: Boolean, automatic: Boolean) {
        scanner?.scan(folders, retry, automatic)
    }

    override fun stopLinkedScan() {
        scanner?.stop()
    }

    override suspend fun unlinkLinkedFolder(uri: String): Boolean {
        val scanner = scanner ?: return unlinkOnDispatcher(uri)
        // Stop handing over batches before removing the folder on the import thread; a running
        // scan resumes afterwards.
        return scanner.stopForEdit {
            val ok = unlinkOnDispatcher(uri)
            if (ok) scanner.forget(uri)
            ok
        }
    }

    private suspend fun unlinkOnDispatcher(uri: String): Boolean = suspendCancellableCoroutine { continuation ->
        val posted = dispatcher.post {
            if (!continuation.isActive) return@post
            val request = try {
                library?.unlinkFolder(uri)?.toLong()
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "unlink_folder failed: $e")
                null
            }
            if (request == null) {
                if (continuation.isActive) continuation.resume(false)
            } else {
                pendingUnlinks[request] = continuation
                continuation.invokeOnCancellation { dispatcher.post { pendingUnlinks.remove(request) } }
            }
        }
        if (!posted && continuation.isActive) continuation.resume(false)
    }

    private suspend fun editOriginal(action: () -> Long?): LinkedFileResult? {
        val scanner = scanner ?: return fileReply(action = action)
        val finished = CompletableDeferred<Unit>()
        var submitted = false
        return try {
            scanner.stopForEdit(finished) {
                submitted = true
                fileReply(finished, action)
            }
        } finally {
            // Cancellation while waiting for the scanner never reached fileReply.
            if (!submitted) finished.complete(Unit)
        }
    }

    private suspend fun fileReply(
        finished: CompletableDeferred<Unit>? = null,
        action: () -> Long?,
    ): LinkedFileResult? = suspendCancellableCoroutine { continuation ->
        // A throw would leave the caller and the held scans waiting for ever.
        fun request(): Long? = try {
            action()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "file operation failed to start: $t")
            null
        }

        // Once queued, the worker owns the scan hold even if the caller leaves.
        fun complete(result: LinkedFileResult?) {
            finished?.complete(Unit)
            if (continuation.isActive) continuation.resume(result)
        }
        val posted = dispatcher.post {
            if (continuation.isActive) editReplies.send(::request, ::complete) else complete(null)
        }
        if (!posted) complete(null)
    }

    override suspend fun createLinkedFolder(parent: String, name: String): LinkedFileResult? = editOriginal {
        try {
            library?.createLinkedFolder(parent, name)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "create_linked_folder failed: $e")
            null
        }
    }

    override suspend fun renameLinkedFolder(folder: String, name: String): LinkedFileResult? = editOriginal {
        try {
            library?.renameLinkedFolder(folder, name)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "rename_linked_folder failed: $e")
            null
        }
    }

    override suspend fun moveLinkedItems(items: List<LinkedFileTarget>, destination: String): LinkedFileResult? = editOriginal {
        try {
            library?.moveLinkedItems(items.map { it.toRust() }, destination)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "move_linked_items failed: $e")
            null
        }
    }

    override suspend fun previewLinkedDelete(items: List<LinkedFileTarget>): LinkedFileResult? = fileReply {
        try {
            library?.previewLinkedDelete(items.map { it.toRust() })?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "preview_linked_delete failed: $e")
            null
        }
    }

    override suspend fun confirmLinkedDelete(confirmation: Long): LinkedFileResult? = editOriginal {
        try {
            library?.confirmLinkedDelete(confirmation.toULong())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "confirm_linked_delete failed: $e")
            null
        }
    }

    override suspend fun undoLinkedFileAction(actionRequestId: Long): LinkedFileResult? = editOriginal {
        try {
            library?.undoLinkedFileAction(actionRequestId.coerceAtLeast(0L).toULong())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "undo_linked_file_action failed: $e")
            null
        }
    }

    override suspend fun requestCover(key: String, small: Boolean): ByteArray? =
        suspendCancellableCoroutine { continuation ->
            val requestId = java.util.concurrent.atomic.AtomicLong(0L)
            continuation.invokeOnCancellation {
                val id = requestId.get()
                if (id != 0L) {
                    dispatcher.post {
                        pendingCovers.remove(id)
                        cancelCover(id)
                    }
                }
            }
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestCover(key, small)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_cover failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    requestId.set(request)
                    pendingCovers[request] = continuation
                    if (!continuation.isActive) {
                        pendingCovers.remove(request)
                        cancelCover(request)
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    private fun cancelCover(requestId: Long) {
        try {
            library?.cancelCover(requestId.toULong())
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "cancel_cover failed: $e")
        }
    }

    override suspend fun libraryListing(query: LibraryQuery, source: LibraryQuerySource): LibraryListing? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                val pending = pendingListings.getOrPut(source) { mutableMapOf() }
                pending.values.forEach { if (it.isActive) it.resume(null) }
                pending.clear()
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestListing(query.toRust(), source.toRust())?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_listing failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pending[request] = continuation
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    private fun resumeAllListings() {
        pendingListings.values.forEach { pending ->
            pending.values.forEach { if (it.isActive) it.resume(null) }
        }
        pendingListings.clear()
    }

    private fun takePendingListing(requestId: Long): CancellableContinuation<LibraryListing?>? {
        for (pending in pendingListings.values) {
            pending.remove(requestId)?.let { return it }
        }
        return null
    }

    override suspend fun scopeBooks(query: LibraryQuery): List<BookItem>? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestScopeBooks(query.toRust())?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_scope_books failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pendingScopeBooks[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { pendingScopeBooks.remove(request) }
                    }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    override suspend fun bookDetails(id: String): BookDetails? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                pendingDetails.values.forEach { if (it.isActive) it.resume(null) }
                pendingDetails.clear()
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestDetails(id)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_details failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pendingDetails[request] = continuation
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    override suspend fun nextBook(bookId: String): NextBook? =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                pendingNextBooks.values.forEach { if (it.isActive) it.resume(null) }
                pendingNextBooks.clear()
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestNextBook(bookId)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_next_book failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(null)
                } else {
                    pendingNextBooks[request] = continuation
                }
            }
            if (!posted && continuation.isActive) continuation.resume(null)
        }

    override suspend fun deleteBooks(ids: List<String>): Long? = onDispatcher {
        try {
            library?.delete(ids)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "delete failed: $e")
            null
        }
    }

    override suspend fun applyBookAction(action: BookAction, ids: List<String>): Long? = onDispatcher {
        try {
            library?.applyBookAction(action.toRust(), ids)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "apply_book_action failed: $e")
            null
        }
    }

    override suspend fun undoBookAction(actionRequestId: Long): Long? = onDispatcher {
        try {
            library?.undoBookAction(actionRequestId.coerceAtLeast(0L).toULong())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "undo_book_action failed: $e")
            null
        }
    }

    override suspend fun undoFinish(undo: FinishUndo): Long? = onDispatcher {
        try {
            library?.undoFinish(undo.toRust())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "undo_finish failed: $e")
            null
        }
    }

    override suspend fun collections(): CollectionResult<List<CollectionSummary>> =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestCollections()?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_collections failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(collectionUnavailable("the library is not available"))
                } else {
                    pendingCollections[request] = continuation
                    continuation.invokeOnCancellation { dispatcher.post { pendingCollections.remove(request) } }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(collectionUnavailable("the library is not available"))
        }

    override suspend fun collectionsHolding(bookIds: List<String>): CollectionResult<List<String>> =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                val request = try {
                    library?.requestCollectionsHolding(bookIds)?.toLong()
                } catch (e: MobileException) {
                    VersoLog.e("VersoCore", "request_collections_holding failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(collectionUnavailable("the library is not available"))
                } else {
                    pendingCollectionsHolding[request] = continuation
                    continuation.invokeOnCancellation { dispatcher.post { pendingCollectionsHolding.remove(request) } }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(collectionUnavailable("the library is not available"))
        }

    override suspend fun createCollection(name: String, bookIds: List<String>): Long? = onDispatcher {
        try {
            library?.createCollection(name, bookIds)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "create_collection failed: $e")
            null
        }
    }

    override suspend fun renameCollection(id: String, name: String): Long? = onDispatcher {
        try {
            library?.renameCollection(id, name)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "rename_collection failed: $e")
            null
        }
    }

    override suspend fun deleteCollection(id: String): Long? = onDispatcher {
        try {
            library?.deleteCollection(id)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "delete_collection failed: $e")
            null
        }
    }

    override suspend fun addToCollection(id: String, bookIds: List<String>): Long? = onDispatcher {
        try {
            library?.addToCollection(id, bookIds)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "add_to_collection failed: $e")
            null
        }
    }

    override suspend fun removeFromCollection(id: String, bookIds: List<String>): Long? = onDispatcher {
        try {
            library?.removeFromCollection(id, bookIds)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "remove_from_collection failed: $e")
            null
        }
    }

    override suspend fun moveToCollection(fromId: String, toId: String, bookIds: List<String>): Long? = onDispatcher {
        try {
            library?.moveToCollection(fromId, toId, bookIds)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "move_to_collection failed: $e")
            null
        }
    }

    override suspend fun undoCollectionAction(actionRequestId: Long): Long? = onDispatcher {
        try {
            library?.undoCollectionAction(actionRequestId.coerceAtLeast(0L).toULong())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "undo_collection_action failed: $e")
            null
        }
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

    override suspend fun importBook(fd: Int, displayName: String, mimeType: String?): ImportResult =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) {
                    closeFd(fd)
                    return@post
                }
                val handle = library
                if (handle == null) {
                    closeFd(fd)
                    if (continuation.isActive) continuation.resume(ImportResult.Failed(ImportError.WorkerGone))
                    return@post
                }
                val request = try {
                    handle.`import`(fd, displayName, mimeType).toLong()
                } catch (e: MobileException) {
                    // Rust takes ownership of the descriptor before it can fail.
                    VersoLog.e("VersoCore", "import failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(ImportResult.Failed(ImportError.WorkerGone))
                } else {
                    pendingImports[request] = continuation
                    continuation.invokeOnCancellation {
                        dispatcher.post { if (pendingImports[request] === continuation) pendingImports.remove(request) }
                    }
                }
            }
            if (!posted) {
                closeFd(fd)
                if (continuation.isActive) continuation.resume(ImportResult.Failed(ImportError.WorkerGone))
            }
        }

    override suspend fun lookupWord(text: String, selected: Boolean): Long? = onDispatcher {
        try {
            val dictionary = dictionaryObject()
            val reader = if (selected) activeReader.value?.rustSession else null
            if (reader != null) {
                dictionary?.lookupSelection(text, reader)?.toLong()
            } else {
                dictionary?.lookup(text, null)?.toLong()
            }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "lookup failed: $e")
            null
        }
    }

    override suspend fun showLookupDictionary(dictionaryId: String) {
        onDispatcher {
            try {
                dictionaryObject()?.show(dictionaryId)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "show failed: $e")
            }
        }
    }

    override suspend fun cancelLookup() {
        onDispatcher {
            try {
                // Only an existing dictionary has a lookup to cancel.
                dictionary?.cancelLookup()
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "cancel lookup failed: $e")
            }
        }
    }

    override suspend fun refreshPacks() {
        onDispatcher {
            try {
                val dictionary = dictionaryObject() ?: return@onDispatcher
                // The snapshot shows what is saved before the fresh catalog arrives.
                packsFlow.value = dictionary.packs().toModel()
                dictionary.refresh()
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "refresh packs failed: $e")
            }
        }
    }

    override suspend fun installPack(id: String, battery: BatteryReading) {
        onDispatcher {
            try {
                dictionaryObject()?.installPack(id, RustBatteryReading(battery.percent.coerceIn(0, 100).toUByte(), battery.charging))
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "install_pack failed: $e")
            }
        }
    }

    override suspend fun cancelPack(id: String) {
        onDispatcher {
            try {
                dictionaryObject()?.cancelPack(id)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "cancel_pack failed: $e")
            }
        }
    }

    override suspend fun removePack(id: String) {
        onDispatcher {
            try {
                dictionaryObject()?.removePack(id)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "remove_pack failed: $e")
            }
        }
    }

    override suspend fun undoRemovePack(id: String) {
        onDispatcher {
            try {
                dictionaryObject()?.undoRemovePack(id)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "undo_remove_pack failed: $e")
            }
        }
    }

    override suspend fun discardRemovedPack(id: String) {
        onDispatcher {
            try {
                dictionaryObject()?.discardRemovedPack(id)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "discard_removed_pack failed: $e")
            }
        }
    }

    override suspend fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean) {
        onDispatcher {
            try {
                dictionaryObject()?.setDictionaryEnabled(dictionaryId, enabled)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "set_dictionary_enabled failed: $e")
            }
        }
    }

    override suspend fun moveDictionary(dictionaryId: String, position: Int) {
        onDispatcher {
            try {
                dictionaryObject()?.moveDictionary(dictionaryId, position.coerceAtLeast(0).toUInt())
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "move_dictionary failed: $e")
            }
        }
    }

    override suspend fun createDictionarySet(name: String): String? = onDispatcher {
        try {
            dictionaryObject()?.createDictionarySet(name)
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "create_dictionary_set failed: $e")
            null
        }
    }

    override suspend fun renameDictionarySet(id: String, name: String) {
        onDispatcher {
            try {
                dictionaryObject()?.renameDictionarySet(id, name)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "rename_dictionary_set failed: $e")
            }
        }
    }

    override suspend fun deleteDictionarySet(id: String) {
        onDispatcher {
            try {
                dictionaryObject()?.deleteDictionarySet(id)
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
                dictionaryObject()?.setDictionarySetLanguage(id, code, chosen)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "set_dictionary_set_language failed: $e")
            }
        }
    }

    override suspend fun setGroupDictionaryEnabled(setId: String, dictionaryId: String, enabled: Boolean) {
        onDispatcher {
            try {
                dictionaryObject()?.setGroupDictionaryEnabled(setId, dictionaryId, enabled)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "set_group_dictionary_enabled failed: $e")
            }
        }
    }

    override suspend fun moveGroupDictionary(setId: String, dictionaryId: String, position: Int) {
        onDispatcher {
            try {
                dictionaryObject()?.moveGroupDictionary(setId, dictionaryId, position.coerceAtLeast(0).toUInt())
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "move_group_dictionary failed: $e")
            }
        }
    }

    override suspend fun resetDictionarySetOrder(setId: String) {
        onDispatcher {
            try {
                dictionaryObject()?.resetDictionarySetOrder(setId)
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "reset_dictionary_set_order failed: $e")
            }
        }
    }

    override suspend fun requestStatsOverview(span: StatsSpan, periodsBack: Int): Long? = onDispatcher {
        try {
            statsObject()?.overview(span.toRust(), periodsBack.coerceAtLeast(0).toUInt())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats overview failed: $e")
            null
        }
    }

    override suspend fun requestStatsOverviewOf(span: StatsSpan, day: String): Long? = onDispatcher {
        try {
            statsObject()?.overviewOf(span.toRust(), day)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats overview_of failed: $e")
            null
        }
    }

    override suspend fun requestStatsBooks(): Long? = onDispatcher {
        try {
            statsObject()?.books()?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats books failed: $e")
            null
        }
    }

    override suspend fun requestStatsBook(bookId: String): Long? = onDispatcher {
        try {
            statsObject()?.book(bookId)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats book failed: $e")
            null
        }
    }

    override suspend fun requestStatsCalendar(kind: StatsCalendarKind, day: String, bookId: String?): Long? =
        onDispatcher {
            try {
                statsObject()?.calendar(kind.toRust(), day, bookId)?.toLong()
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "stats calendar failed: $e")
                null
            }
        }

    override suspend fun requestStatsDay(day: String, bookId: String?): Long? = onDispatcher {
        try {
            statsObject()?.day(day, bookId)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats day failed: $e")
            null
        }
    }

    override suspend fun requestStatsThisRead(bookId: String): Long? = onDispatcher {
        try {
            statsObject()?.thisRead(bookId)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats this_read failed: $e")
            null
        }
    }

    override suspend fun resetStats(bookId: String?): Long? = onDispatcher {
        try {
            statsObject()?.reset(bookId)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats reset failed: $e")
            null
        }
    }

    override suspend fun requestStatsHome(): Long? = onDispatcher {
        try {
            statsObject()?.home()?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats home failed: $e")
            null
        }
    }

    override suspend fun statsGoal(): StatsGoal? = onDispatcher {
        try {
            statsObject()?.goal()?.toModel()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "stats goal failed: $e")
            null
        }
    }

    override suspend fun setStatsGoal(goal: StatsGoal): StatsGoal? = onDispatcher {
        try {
            statsObject()?.setGoal(goal.toRust())?.toModel()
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
                    credentialsObject()?.let(change)?.toLong()
                } catch (e: DeepLKeyException) {
                    refused = e.toModel()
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
            notesObject()?.entries(query.toRust(), limit.coerceIn(1, NOTES_PAGE).toUInt())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes entries failed: $e")
            null
        }
    }

    override suspend fun requestNotesEntriesPage(list: Long, offset: Int, limit: Int): Long? = onDispatcher {
        try {
            notesObject()
                ?.entriesPage(list.toULong(), offset.coerceAtLeast(0).toUInt(), limit.coerceIn(1, NOTES_PAGE).toUInt())
                ?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes entries page failed: $e")
            null
        }
    }

    override suspend fun requestNotesBooks(text: String, sort: NotesBookSort, limit: Int): Long? = onDispatcher {
        try {
            notesObject()?.books(text, sort.toRust(), limit.coerceIn(1, NOTES_PAGE).toUInt())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes books failed: $e")
            null
        }
    }

    override suspend fun requestNotesBooksPage(list: Long, offset: Int, limit: Int): Long? = onDispatcher {
        try {
            notesObject()
                ?.booksPage(list.toULong(), offset.coerceAtLeast(0).toUInt(), limit.coerceIn(1, NOTES_PAGE).toUInt())
                ?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes books page failed: $e")
            null
        }
    }

    override suspend fun requestNotesExport(query: NotesQuery, format: NotesExportFormat): Long? = onDispatcher {
        try {
            notesObject()?.export(query.toRust(), format.toRust())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes export failed: $e")
            null
        }
    }

    override suspend fun setNoteNote(key: String, id: String, note: String?): Long? = onDispatcher {
        try {
            notesObject()?.setNote(key, id, note)?.toLong()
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
            notesObject()?.setStyle(key, id, style.toRust(), color.toRust())?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes set_style failed: $e")
            null
        }
    }

    override suspend fun removeNote(key: String, id: String): Long? = onDispatcher {
        try {
            notesObject()?.remove(key, id)?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes remove failed: $e")
            null
        }
    }

    override suspend fun noteSaves(): Long? = onDispatcher {
        try {
            notesObject()?.saves()?.toLong()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "notes saves failed: $e")
            null
        }
    }

    /** The app's notes object, started on first use and again after its thread died; only on the dispatcher. */
    private fun notesObject(): RustNotes? {
        notes?.let { return it }
        val started = app?.notes() ?: return null
        notes = started
        return started
    }

    /** The app's saved secrets, opened with the app and again after its thread died; only on the dispatcher. */
    private fun credentialsObject(): RustCredentials? {
        credentials?.let { return it }
        val started = app?.openCredentials(secretsDir, secretCipher) ?: return null
        credentials = started
        return started
    }

    /** The app's stats object, started on first use and again after its thread died; only on the dispatcher. */
    private fun statsObject(): RustStats? {
        stats?.let { return it }
        val started = app?.stats() ?: return null
        stats = started
        return started
    }

    /** The app's dictionary object, started on first use; only on the dispatcher. */
    private fun dictionaryObject(): RustDictionary? {
        dictionary?.let { return it }
        val started = app?.dictionary() ?: return null
        dictionary = started
        return started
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
                dictionaryObject()
            } catch (e: MobileException) {
                VersoLog.w("VersoCore", "dictionary start failed: $e")
            }
            val session = AndroidReaderSession(bookId, app.openReader(bookId, screen.toRust(), appDark), dispatcher, {
                scanAgain(bookId)
            }) { ended ->
                if (activeReader.value === ended) activeReader.value = null
                // Frees Hunspell and the lookup's memory; the next lookup loads them again.
                try {
                    dictionary?.readerClosed()
                } catch (e: MobileException) {
                    VersoLog.w("VersoCore", "reader_closed failed: $e")
                }
                if (deferringSnapshot) dispatcher.post { drainLibrary() }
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

    /** Lists the folders of a book whose file changed; until then it stays refused. */
    private fun scanAgain(bookId: String) {
        val folders = try {
            library?.linkedFoldersOf(bookId)?.map { it.toModel() }
        } catch (e: MobileException) {
            VersoLog.w("VersoCore", "linked_folders_of failed: $e")
            null
        }
        // Any of them may have it when its own isn't known.
        scanner?.scan(folders?.takeIf { it.isNotEmpty() }, retry = false, automatic = true)
    }

    /** Called for every wake: the folders are known once the import thread has read them. */
    private fun scanAtStart() {
        val library = library
        if (scannedAtStart || library == null) return
        val folders = try {
            library.linkedFolders()
        } catch (_: MobileException.NotReady) {
            return
        } catch (e: MobileException) {
            VersoLog.w("VersoCore", "linked folders can't be read: $e")
            emptyList()
        }
        scannedAtStart = true
        if (folders.isNotEmpty()) scanner?.scan(null, retry = false, automatic = true)
    }

    private fun closeFd(fd: Int) {
        if (fd < 0) return
        try {
            ParcelFileDescriptor.adoptFd(fd).close()
        } catch (e: Exception) {
            VersoLog.w("VersoCore", "closing import descriptor $fd failed: $e")
        }
    }

    private suspend fun <T> onDispatcher(block: () -> T): T? = suspendCancellableCoroutine { continuation ->
        val posted = dispatcher.post {
            if (continuation.isActive) {
                // A caller left waiting would hang its screen.
                val result = try {
                    block()
                } catch (t: Throwable) {
                    VersoLog.e("VersoCore", "bridge call failed: $t")
                    null
                }
                continuation.resume(result)
            }
        }
        if (!posted && continuation.isActive) continuation.resume(null)
    }

    /** Closes the Rust objects on the dispatcher and stops the dispatcher. */
    fun close() {
        if (!closed.compareAndSet(false, true)) return
        val done = CountDownLatch(1)
        scanner?.close()
        network?.stop()
        val posted = dispatcher.post {
            resumeAllListings()
            pendingDetails.values.forEach { if (it.isActive) it.resume(null) }
            pendingDetails.clear()
            pendingScopeBooks.values.forEach { if (it.isActive) it.resume(null) }
            pendingScopeBooks.clear()
            pendingNextBooks.values.forEach { if (it.isActive) it.resume(null) }
            pendingNextBooks.clear()
            pendingCovers.values.forEach { if (it.isActive) it.resume(null) }
            pendingCovers.clear()
            pendingImports.values.forEach {
                if (it.isActive) it.resume(ImportResult.Failed(ImportError.WorkerGone))
            }
            pendingImports.clear()
            pendingUnlinks.values.forEach { if (it.isActive) it.resume(false) }
            pendingUnlinks.clear()
            editReplies.failAll()
            pendingLinkedBooks.values.forEach { if (it.isActive) it.resume(null) }
            pendingLinkedBooks.clear()
            pendingLinkedChecks.values.forEach { if (it.isActive) it.resume(LinkedBookCheck.Open) }
            pendingLinkedChecks.clear()
            pendingFolderSaves.values.forEach { if (it.isActive) it.resume(false) }
            pendingFolderSaves.clear()
            pendingCollections.values.forEach {
                if (it.isActive) it.resume(collectionUnavailable("the library is closed"))
            }
            pendingCollections.clear()
            pendingCollectionsHolding.values.forEach {
                if (it.isActive) it.resume(collectionUnavailable("the library is closed"))
            }
            pendingCollectionsHolding.clear()
            failDeepLKeys()
            linkReplies.failAll()
            try {
                // Saves the open book, if any.
                activeReader.value?.end(saved = true)
                activeReader.value = null
                synchronized(linkLock) {
                    library?.close()
                    library = null
                }
                dictionary?.close()
                stats?.close()
                notes?.close()
                credentials?.close()
                lookupsOnline.close()
                progressSync.close()
                app?.close()
                rustStrings?.close()
                retiredStrings.forEach { it.close() }
                retiredStrings.clear()
                dictionary = null
                stats = null
                notes = null
                credentials = null
                app = null
                rustStrings = null
                currentLanguageCode = null
                stringsFlow.value = null
                packsFlow.value = null
                home.value = null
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
                credentialsObject()
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "open_credentials failed: $e")
                savedDeepLKey.value = SavedDeepLKey(DeepLTier.Unknown)
            }
            val strings = app.strings()
            rustStrings?.close()
            rustStrings = strings
            currentLanguageCode = strings.code()
            stringsFlow.value = RustStringsAdapter(strings)
            library = app.library()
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
            library?.close()
        } catch (_: Exception) {
        }
        try {
            dictionary?.close()
        } catch (_: Exception) {
        }
        try {
            stats?.close()
        } catch (_: Exception) {
        }
        try {
            notes?.close()
        } catch (_: Exception) {
        }
        try {
            credentials?.close()
        } catch (_: Exception) {
        }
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
        library = null
        dictionary = null
        stats = null
        notes = null
        credentials = null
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
            drainLibrary()
            scanAtStart()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "library drain failed: $t")
        }
        try {
            activeReader.value?.drain()
        } catch (t: Throwable) {
            VersoLog.e("VersoCore", "reader drain failed: $t")
        }
        if (activeReader.value == null && deferringSnapshot) {
            try {
                drainLibrary()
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

    private fun drainStats() {
        val stats = stats ?: return
        for (event in stats.drain()) {
            val model = when (event) {
                is RustStatsEvent.Overview -> StatsEvent.Overview(event.requestId.toLong(), event.overview.toModel())
                is RustStatsEvent.Books -> StatsEvent.Books(event.requestId.toLong(), event.books.map { it.toModel() })
                is RustStatsEvent.Book -> StatsEvent.Book(event.requestId.toLong(), event.bookId, event.book?.toModel())
                is RustStatsEvent.Calendar -> StatsEvent.Calendar(event.requestId.toLong(), event.calendar.toModel())
                is RustStatsEvent.Day -> StatsEvent.Day(event.requestId.toLong(), event.day.toModel())
                is RustStatsEvent.ThisRead -> StatsEvent.ThisRead(event.requestId.toLong(), event.read?.toModel())
                is RustStatsEvent.Home -> StatsEvent.Home(event.requestId.toLong(), event.home.toModel())
                is RustStatsEvent.Reset -> StatsEvent.Reset(event.requestId.toLong(), event.bookId, event.error)
                is RustStatsEvent.WorkerGone -> {
                    // The next request asks the app for a fresh stats object.
                    this.stats = null
                    try {
                        stats.close()
                    } catch (_: Exception) {
                    }
                    StatsEvent.WorkerGone
                }
            }
            if (model != null && !statsFlow.tryEmit(model)) {
                VersoLog.w("VersoCore", "stats result dropped: a collector is behind")
            }
        }
    }

    private fun drainCredentials() {
        val credentials = credentials ?: return
        for (event in credentials.drain()) {
            when (event) {
                is RustCredentialsEvent.Loaded -> {
                    savedDeepLKey.value = SavedDeepLKey(event.deepl?.toModel())
                    progressSync.start()
                }
                is RustCredentialsEvent.DeepL -> {
                    savedDeepLKey.value = SavedDeepLKey(event.deepl?.toModel())
                    pendingDeepLKeys.remove(event.requestId.toLong())?.let {
                        if (it.isActive) it.resume(if (event.saved) DeepLKeyResult.Saved else DeepLKeyResult.Failed)
                    }
                }
                RustCredentialsEvent.WorkerGone -> {
                    // The next change asks the app for a fresh object.
                    this.credentials = null
                    try {
                        credentials.close()
                    } catch (_: Exception) {
                    }
                    if (savedDeepLKey.value == null) savedDeepLKey.value = SavedDeepLKey(DeepLTier.Unknown)
                    failDeepLKeys()
                }
            }
        }
    }

    private fun failDeepLKeys() {
        pendingDeepLKeys.values.forEach { if (it.isActive) it.resume(DeepLKeyResult.Failed) }
        pendingDeepLKeys.clear()
    }

    private fun drainNotes() {
        val notes = notes ?: return
        for (event in notes.drain()) {
            val model = when (event) {
                is RustNotesEvent.Entries -> NotesEvent.Entries(event.requestId.toLong(), event.entries.toModel())
                is RustNotesEvent.Books -> NotesEvent.Books(event.requestId.toLong(), event.books.toModel())
                is RustNotesEvent.ListGone -> NotesEvent.ListGone(event.requestId.toLong())
                is RustNotesEvent.Exported -> NotesEvent.Exported(
                    event.requestId.toLong(),
                    event.query.toModel(),
                    event.format.toModel(),
                    event.export.toModel(),
                )
                is RustNotesEvent.Edited ->
                    NotesEvent.Edited(event.requestId.toLong(), event.key, event.id, event.replacement)
                is RustNotesEvent.EditFailed ->
                    NotesEvent.EditFailed(event.requestId.toLong(), event.key, event.id, event.failure.toModel())
                RustNotesEvent.WorkerGone -> {
                    // The next request asks the app for a fresh notes object.
                    this.notes = null
                    try {
                        notes.close()
                    } catch (_: Exception) {
                    }
                    NotesEvent.WorkerGone
                }
            }
            if (!notesFlow.tryEmit(model)) {
                VersoLog.w("VersoCore", "notes result dropped: a collector is behind")
            }
        }
    }

    private fun drainDictionary() {
        val dictionary = dictionary ?: return
        for (event in dictionary.drain()) {
            when (event) {
                is RustDictionaryEvent.Lookup -> if (!lookups.tryEmit(event.result.toModel())) {
                    VersoLog.w("VersoCore", "lookup result dropped: a collector is behind")
                }
                is RustDictionaryEvent.Packs -> packsFlow.value = event.packs.toModel()
                is RustDictionaryEvent.ManageFailed -> if (!manageFailures.tryEmit(event.error.toModel())) {
                    VersoLog.w("VersoCore", "dictionary failure dropped: a collector is behind")
                }
            }
        }
    }

    private fun drainLibrary() {
        val library = library ?: return
        val defer = activeReader.value != null
        deferringSnapshot = defer
        val ready = try {
            if (defer) library.drainWhileReading() else library.drain()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "drain failed: $e")
            return
        }
        for (event in ready) {
            when (event) {
                is RustLibraryEvent.Cover -> {
                    pendingCovers.remove(event.requestId.toLong())?.let { if (it.isActive) it.resume(event.png) }
                }
                // The snapshot carries the resulting books.
                is RustLibraryEvent.Linked -> linkReplies.answer(
                    event.requestId.toLong(),
                    LinkedReply.Saved(
                        event.failures.map { it.toModel() },
                        event.waiting.toInt(),
                        event.found.toInt(),
                        event.unread.toLong(),
                    ),
                )
                is RustLibraryEvent.LinkedBook -> pendingLinkedBooks.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(event.book?.toModel())
                }
                is RustLibraryEvent.LinkedCheck -> pendingLinkedChecks.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(event.check.toModel())
                }
                is RustLibraryEvent.LinkedFolderSaved -> pendingFolderSaves.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(event.error == null)
                }
                is RustLibraryEvent.LinkedFileEdited -> {
                    val id = event.requestId.toLong()
                    editReplies.answer(id, LinkedFileResult(id, event.change?.toModel(), event.error?.toModel()))
                }
                is RustLibraryEvent.Unlinked -> pendingUnlinks.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(event.error == null)
                }
                RustLibraryEvent.LinkedRescan -> scanner?.scan(null, retry = true, automatic = true)
                is RustLibraryEvent.LinkedRead ->
                    scanner?.onRead(event.remaining.toLong(), event.failures.map { it.toModel() }, event.error?.toModel())
                is RustLibraryEvent.Imported -> {
                    pendingImports.remove(event.requestId.toLong())?.let {
                        if (it.isActive) it.resume(ImportResult.Imported(event.book.toModel()))
                    }
                }
                is RustLibraryEvent.ImportFailed -> {
                    pendingImports.remove(event.requestId.toLong())?.let {
                        if (it.isActive) it.resume(ImportResult.Failed(event.error.toModel()))
                    }
                    linkReplies.answer(event.requestId.toLong(), LinkedReply.Failed(event.error.toModel()))
                }
                is RustLibraryEvent.NextBook -> {
                    pendingNextBooks.remove(event.requestId.toLong())?.let {
                        if (it.isActive) it.resume(event.next.toModel())
                    }
                }
                else -> publish(event.toModel())
            }
        }
    }

    private fun publish(event: LibraryEvent) {
        when (event) {
            is LibraryEvent.Snapshot -> snapshot.value = event.snapshot
            is LibraryEvent.Status -> status.value = event.status
            is LibraryEvent.Home -> home.value = event.home
            is LibraryEvent.Listing -> {
                takePendingListing(event.requestId)?.let { if (it.isActive) it.resume(event.listing) }
            }
            is LibraryEvent.ScopeBooks -> {
                pendingScopeBooks.remove(event.requestId)?.let { if (it.isActive) it.resume(event.books) }
            }
            is LibraryEvent.Details -> {
                pendingDetails.remove(event.requestId)?.let { if (it.isActive) it.resume(event.details) }
            }
            is LibraryEvent.Collections -> {
                if (event.error != null) VersoLog.w("VersoCore", "reading collections failed: ${event.error}")
                pendingCollections.remove(event.requestId)?.let {
                    if (it.isActive) {
                        val result = if (event.error == null) {
                            CollectionResult.Loaded(event.collections)
                        } else {
                            CollectionResult.Failed(event.error)
                        }
                        it.resume(result)
                    }
                }
            }
            is LibraryEvent.CollectionsHolding -> {
                if (event.error != null) VersoLog.w("VersoCore", "reading collections failed: ${event.error}")
                pendingCollectionsHolding.remove(event.requestId)?.let {
                    if (it.isActive) {
                        val result = if (event.error == null) {
                            CollectionResult.Loaded(event.ids)
                        } else {
                            CollectionResult.Failed(event.error)
                        }
                        it.resume(result)
                    }
                }
            }
            is LibraryEvent.WorkerGone -> {
                resumeAllListings()
                pendingDetails.values.forEach { if (it.isActive) it.resume(null) }
                pendingDetails.clear()
                pendingScopeBooks.values.forEach { if (it.isActive) it.resume(null) }
                pendingScopeBooks.clear()
                pendingNextBooks.values.forEach { if (it.isActive) it.resume(null) }
                pendingNextBooks.clear()
                pendingCovers.values.forEach { if (it.isActive) it.resume(null) }
                pendingCovers.clear()
                pendingImports.values.forEach {
                    if (it.isActive) it.resume(ImportResult.Failed(ImportError.WorkerGone))
                }
                pendingImports.clear()
                pendingUnlinks.values.forEach { if (it.isActive) it.resume(false) }
                pendingUnlinks.clear()
                editReplies.failAll()
                pendingLinkedBooks.values.forEach { if (it.isActive) it.resume(null) }
                pendingLinkedBooks.clear()
                pendingLinkedChecks.values.forEach { if (it.isActive) it.resume(LinkedBookCheck.Open) }
                pendingLinkedChecks.clear()
                pendingFolderSaves.values.forEach { if (it.isActive) it.resume(false) }
                pendingFolderSaves.clear()
                pendingCollections.values.forEach {
                    if (it.isActive) it.resume(collectionUnavailable("the library worker stopped"))
                }
                pendingCollections.clear()
                pendingCollectionsHolding.values.forEach {
                    if (it.isActive) it.resume(collectionUnavailable("the library worker stopped"))
                }
                pendingCollectionsHolding.clear()
                linkReplies.failAll()
            }
            else -> {}
        }
        if (!events.tryEmit(event)) {
            VersoLog.w("VersoCore", "library event dropped: a collector is behind")
        }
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

private fun RustBookItem.toModel() = BookItem(
    id = id,
    title = title,
    authors = authors,
    series = series,
    seriesIndex = seriesIndex,
    seriesNumber = seriesNumber,
    format = format,
    coverKey = coverKey,
    available = available,
    status = status.toModel(),
    progress = progress.toInt(),
    linked = linked,
    pinned = pinned,
    hidden = hidden,
)

private fun RustNextBook.toModel() = NextBook(
    book = book?.toModel(),
    kind = kind?.toModel(),
    ended = ended,
    series = series,
    folder = folder,
)

private fun RustNextBookKind.toModel(): NextBookKind = when (this) {
    RustNextBookKind.SERIES -> NextBookKind.Series
    RustNextBookKind.FOLDER -> NextBookKind.Folder
}

private fun LibrarySort.toRust(): RustLibrarySort = when (this) {
    LibrarySort.Title -> RustLibrarySort.TITLE
    LibrarySort.Author -> RustLibrarySort.AUTHOR
    LibrarySort.Series -> RustLibrarySort.SERIES
    LibrarySort.RecentlyRead -> RustLibrarySort.RECENTLY_READ
    LibrarySort.RecentlyAdded -> RustLibrarySort.RECENTLY_ADDED
}

private fun LibraryBrowse.toRust(): RustLibraryBrowse = when (this) {
    LibraryBrowse.AllBooks -> RustLibraryBrowse.ALL_BOOKS
    LibraryBrowse.Folders -> RustLibraryBrowse.FOLDERS
    LibraryBrowse.Authors -> RustLibraryBrowse.AUTHORS
    LibraryBrowse.Series -> RustLibraryBrowse.SERIES
    LibraryBrowse.Genres -> RustLibraryBrowse.GENRES
    LibraryBrowse.Status -> RustLibraryBrowse.STATUS
    LibraryBrowse.Collections -> RustLibraryBrowse.COLLECTIONS
}

private fun LibraryGroupSort.toRust(): RustLibraryGroupSort = when (this) {
    LibraryGroupSort.Name -> RustLibraryGroupSort.NAME
    LibraryGroupSort.RecentlyRead -> RustLibraryGroupSort.RECENTLY_READ
    LibraryGroupSort.RecentlyAdded -> RustLibraryGroupSort.RECENTLY_ADDED
    LibraryGroupSort.MostBooks -> RustLibraryGroupSort.MOST_BOOKS
}

private fun LibraryQuerySource.toRust(): RustLibraryQuerySource = when (this) {
    LibraryQuerySource.Library -> RustLibraryQuerySource.LIBRARY
    LibraryQuerySource.Home -> RustLibraryQuerySource.HOME
    LibraryQuerySource.Files -> RustLibraryQuerySource.FILES
}

private fun LibraryQuery.toRust() = RustLibraryQuery(
    query = query,
    sort = sort.toRust(),
    groupSort = groupSort.toRust(),
    browse = browse.toRust(),
    folder = folder,
    group = group,
    series = series,
)

private fun RustLibraryGroupCover.toModel() = LibraryGroupCover(
    coverKey = coverKey,
    title = title,
)

private fun RustLibraryGroup.toModel() = LibraryGroup(
    key = key,
    name = name,
    bookCount = bookCount.toInt(),
    covers = covers.map { it.toModel() },
    linked = linked,
)

private fun RustLibraryListing.toModel() = LibraryListing(
    books = books.map { it.toModel() },
    groups = groups.map { it.toModel() },
    seriesOrder = seriesOrder,
    folder = folder,
)

private fun RustBookStatus.toModel() = when (this) {
    RustBookStatus.READING -> BookStatus.Reading
    RustBookStatus.UNREAD -> BookStatus.Unread
    RustBookStatus.FINISHED -> BookStatus.Finished
    RustBookStatus.DID_NOT_FINISH -> BookStatus.DidNotFinish
}

private fun RustBookLink.toModel() = BookLink(key = key, name = name)

private fun RustBookFolder.toModel() = BookFolder(
    name = name,
    segments = segments.map { it.toModel() },
)

private fun RustBookFont.toModel() = BookFont(name = name, file = file, index = index.toInt())

private fun RustBookDetails.toModel() = BookDetails(
    book = book.toModel(),
    status = status.toModel(),
    progress = progress.toInt(),
    lastOpened = lastOpened.toLong(),
    finished = finished,
    pinned = pinned,
    hidden = hidden,
    synopsis = synopsis,
    annotations = annotations.toInt(),
    authors = authors.map { it.toModel() },
    series = series?.toModel(),
    genres = genres.map { it.toModel() },
    folder = folder?.toModel(),
    fileName = fileName,
    fileSize = fileSize.toLong(),
    language = language,
    addedDay = addedDay,
)

private fun RustLibrarySnapshot.toModel() = LibrarySnapshot(
    revision = revision.toLong(),
    partial = partial,
    cached = cached,
    books = books.map { it.toModel() },
)

private fun RustHomeBook.toModel() = HomeBook(
    book = book.toModel(),
    progress = progress.toInt(),
    lastOpened = lastOpened.toLong(),
    pinned = pinned,
    finished = finished,
    started = started,
)

private fun RustHomeSnapshot.toModel() = HomeSnapshot(
    current = current?.toModel(),
    others = others.map { it.toModel() },
)

private fun BookAction.toRust(): RustBookAction = when (this) {
    BookAction.MarkFinished -> RustBookAction.MARK_FINISHED
    BookAction.MarkUnfinished -> RustBookAction.MARK_UNFINISHED
    BookAction.MarkDidNotFinish -> RustBookAction.MARK_DID_NOT_FINISH
    BookAction.Pin -> RustBookAction.PIN
    BookAction.Unpin -> RustBookAction.UNPIN
    BookAction.HideFromHome -> RustBookAction.HIDE_FROM_HOME
    BookAction.ShowOnHome -> RustBookAction.SHOW_ON_HOME
}

private fun RustBookAction.toModel(): BookAction = when (this) {
    RustBookAction.MARK_FINISHED -> BookAction.MarkFinished
    RustBookAction.MARK_UNFINISHED -> BookAction.MarkUnfinished
    RustBookAction.MARK_DID_NOT_FINISH -> BookAction.MarkDidNotFinish
    RustBookAction.PIN -> BookAction.Pin
    RustBookAction.UNPIN -> BookAction.Unpin
    RustBookAction.HIDE_FROM_HOME -> BookAction.HideFromHome
    RustBookAction.SHOW_ON_HOME -> BookAction.ShowOnHome
}

private fun RustBookActionError.toModel(): BookActionError = when (this) {
    is RustBookActionError.PinLimit -> BookActionError.PinLimit
    is RustBookActionError.Failed -> BookActionError.Failed(message)
}

private fun RustCollectionAction.toModel(): CollectionAction = when (this) {
    RustCollectionAction.CREATE -> CollectionAction.Create
    RustCollectionAction.RENAME -> CollectionAction.Rename
    RustCollectionAction.DELETE -> CollectionAction.Delete
    RustCollectionAction.ADD_BOOKS -> CollectionAction.AddBooks
    RustCollectionAction.REMOVE_BOOKS -> CollectionAction.RemoveBooks
    RustCollectionAction.MOVE_BOOKS -> CollectionAction.MoveBooks
    RustCollectionAction.UNDO -> CollectionAction.Undo
}

private fun RustCollectionError.toModel(): CollectionError = when (this) {
    is RustCollectionError.InvalidName -> CollectionError.InvalidName
    is RustCollectionError.DuplicateName -> CollectionError.DuplicateName
    is RustCollectionError.NotFound -> CollectionError.NotFound
    is RustCollectionError.TooManyCollections -> CollectionError.TooManyCollections
    is RustCollectionError.TooManyBooks -> CollectionError.TooManyBooks
    is RustCollectionError.Failed -> CollectionError.Failed(message)
}

private fun RustCollectionSummary.toModel() = CollectionSummary(
    id = id,
    name = name,
    availableCount = availableCount.toInt(),
    coverKeys = coverKeys,
)

private fun RustCollectionChange.toModel() = CollectionChange(
    action = action.toModel(),
    id = id,
    otherId = otherId,
    name = name,
    books = books,
    collections = collections.map { it.toModel() },
)

private fun RustLibraryStatus.toModel() = LibraryStatus(
    scanning = scanning,
    working = working,
    errors = errors,
    missing = missing,
    rescan = rescan.toLong(),
)

private fun RustSizeLimit.toModel() = when (this) {
    RustSizeLimit.MARKDOWN -> SizeLimit.Markdown
    RustSizeLimit.FB2_OR_TEXT -> SizeLimit.Fb2OrText
    RustSizeLimit.BOOK -> SizeLimit.Book
}

private fun ImportException.toModel(): ImportError = when (this) {
    is ImportException.InvalidName -> ImportError.InvalidName
    is ImportException.UnsupportedFormat -> ImportError.UnsupportedFormat
    is ImportException.NameTooLong -> ImportError.NameTooLong
    is ImportException.InvalidBook -> ImportError.InvalidBook(detail)
    is ImportException.TooLarge -> ImportError.TooLarge(limit.toModel())
    is ImportException.HiddenText -> ImportError.HiddenText
    is ImportException.Duplicate -> ImportError.Duplicate(bookId)
    is ImportException.NoSpace -> ImportError.NoSpace
    is ImportException.Io -> ImportError.Io(detail)
    is ImportException.WorkerGone -> ImportError.WorkerGone
}

private fun RustLinkedFolder.toModel() = LinkedFolder(uri = uri, authority = authority, label = label)

private fun LinkedFileTarget.toRust(): RustLinkedFileTarget = when (this) {
    is LinkedFileTarget.Folder -> RustLinkedFileTarget.Folder(path)
    is LinkedFileTarget.Book -> RustLinkedFileTarget.Book(id)
}

private fun RustLinkedFileTarget.toModel(): LinkedFileTarget = when (this) {
    is RustLinkedFileTarget.Folder -> LinkedFileTarget.Folder(path)
    is RustLinkedFileTarget.Book -> LinkedFileTarget.Book(id)
}

private fun RustLinkedFileError.toModel(): LinkedFileError = when (this) {
    RustLinkedFileError.NotLinked -> LinkedFileError.NotLinked
    RustLinkedFileError.InvalidName -> LinkedFileError.InvalidName
    RustLinkedFileError.RootProtected -> LinkedFileError.RootProtected
    RustLinkedFileError.AlreadyExists -> LinkedFileError.AlreadyExists
    RustLinkedFileError.AlreadyHere -> LinkedFileError.AlreadyHere
    RustLinkedFileError.Unsupported -> LinkedFileError.Unsupported
    RustLinkedFileError.InsideItself -> LinkedFileError.InsideItself
    RustLinkedFileError.NotFound -> LinkedFileError.NotFound
    RustLinkedFileError.Access -> LinkedFileError.Access
    RustLinkedFileError.Unverifiable -> LinkedFileError.Unverifiable
    RustLinkedFileError.Stale -> LinkedFileError.Stale
    is RustLinkedFileError.Failed -> LinkedFileError.Failed(message)
}

private fun RustLinkedFileChange.toModel() = LinkedFileChange(
    preview = preview?.let { LinkedDeletePreview(it.books.toInt(), it.folders.toInt(), it.confirmation?.toLong()) },
    deletedIds = deletedIds,
    edits = edits.map { LinkedFileEdit(it.target.toModel(), it.result.toModel()) },
    failures = failures.map { LinkedFileFailure(it.target.toModel(), it.error.toModel()) },
    undo = undo?.toLong(),
)

private fun RustLinkedBookCheck.toModel(): LinkedBookCheck = when (this) {
    RustLinkedBookCheck.Open -> LinkedBookCheck.Open
    is RustLinkedBookCheck.Changed -> LinkedBookCheck.Changed(folders.map { it.toModel() })
    is RustLinkedBookCheck.LostAccess -> LinkedBookCheck.LostAccess(folder?.toModel())
}

private fun RustLinkFailure.toModel() = LinkedFailure(authority, id, name, error.toModel())

private fun LinkedListing.toRust() = RustLinkedListing(
    folder = RustLinkedFolder(uri = folder.uri, authority = folder.authority, label = folder.label),
    complete = complete,
    directories = directories,
    documents = documents.map {
        RustLinkedDocument(it.id, it.folders, it.name, it.size?.toULong(), it.modifiedMs?.toULong(), it.mimeType)
    },
)

private fun RustLibraryEvent.toModel(): LibraryEvent = when (this) {
    is RustLibraryEvent.Snapshot -> LibraryEvent.Snapshot(snapshot.toModel())
    is RustLibraryEvent.Status -> LibraryEvent.Status(status.toModel())
    is RustLibraryEvent.Home -> LibraryEvent.Home(home.toModel())
    is RustLibraryEvent.Listing -> LibraryEvent.Listing(requestId.toLong(), listing.toModel())
    is RustLibraryEvent.ScopeBooks -> LibraryEvent.ScopeBooks(requestId.toLong(), books.map { it.toModel() })
    is RustLibraryEvent.Details -> LibraryEvent.Details(requestId.toLong(), details.toModel())
    RustLibraryEvent.LinkedRescan, is RustLibraryEvent.Linked, is RustLibraryEvent.LinkedRead, is RustLibraryEvent.Imported,
    is RustLibraryEvent.ImportFailed, is RustLibraryEvent.Unlinked, is RustLibraryEvent.LinkedBook,
    is RustLibraryEvent.LinkedCheck, is RustLibraryEvent.LinkedFolderSaved, is RustLibraryEvent.LinkedFileEdited,
    -> error("import replies are handled directly")
    is RustLibraryEvent.Cover -> error("cover replies are handled directly")
    is RustLibraryEvent.NextBook -> error("next book replies are handled directly")
    is RustLibraryEvent.Deleted -> LibraryEvent.Deleted(
        requestId = requestId.toLong(),
        deleted = deleted.toLong(),
        removedBooks = removedBooks,
        errors = errors,
    )
    is RustLibraryEvent.BookAction -> LibraryEvent.Action(
        requestId = requestId.toLong(),
        action = action.toModel(),
        changed = changed,
        error = error?.toModel(),
    )
    is RustLibraryEvent.Undo -> LibraryEvent.Undo(
        requestId = requestId.toLong(),
        changed = changed,
        error = error?.toModel(),
    )
    is RustLibraryEvent.Collections -> LibraryEvent.Collections(
        requestId = requestId.toLong(),
        collections = collections.map { it.toModel() },
        error = error?.toModel(),
    )
    is RustLibraryEvent.CollectionsHolding -> LibraryEvent.CollectionsHolding(
        requestId = requestId.toLong(),
        ids = ids,
        error = error?.toModel(),
    )
    is RustLibraryEvent.CollectionEdited -> LibraryEvent.CollectionEdited(
        requestId = requestId.toLong(),
        change = change?.toModel(),
        error = error?.toModel(),
    )
    is RustLibraryEvent.CollectionUndo -> LibraryEvent.CollectionUndo(
        requestId = requestId.toLong(),
        change = change?.toModel(),
        error = error?.toModel(),
    )
    is RustLibraryEvent.Contents -> LibraryEvent.Contents(
        requestId = requestId.toLong(),
        books = books.toLong(),
        folders = folders.toLong(),
        otherFiles = otherFiles.toLong(),
        error = error,
    )
    RustLibraryEvent.WorkerGone -> LibraryEvent.WorkerGone
}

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
