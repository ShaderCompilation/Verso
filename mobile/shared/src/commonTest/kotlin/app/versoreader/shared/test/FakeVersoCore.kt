package app.versoreader.shared.test

import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BarItem
import app.versoreader.shared.core.BarSettings
import app.versoreader.shared.core.BatteryReading
import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.BookDetails
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.DeepLKeyResult
import app.versoreader.shared.core.DismissedUnreadable
import app.versoreader.shared.core.DeepLTier
import app.versoreader.shared.core.DictionaryLanguage
import app.versoreader.shared.core.DictionaryManageError
import app.versoreader.shared.core.SavedDeepLKey
import app.versoreader.shared.core.PacksSnapshot
import app.versoreader.shared.core.StatsCalendar
import app.versoreader.shared.core.StatsCalendarKind
import app.versoreader.shared.core.StatsDay
import app.versoreader.shared.core.StatsEvent
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.StatsSpan
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.CollectionError
import app.versoreader.shared.core.CollectionResult
import app.versoreader.shared.core.CollectionSummary
import app.versoreader.shared.core.FinishUndo
import app.versoreader.shared.core.FixedPageLimits
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.HomeSnapshot
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.ImportError
import app.versoreader.shared.core.ImportResult
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.LibraryListing
import app.versoreader.shared.core.LibraryQuery
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LibraryStatus
import app.versoreader.shared.core.LinkedBookCheck
import app.versoreader.shared.core.LinkedFileResult
import app.versoreader.shared.core.LinkedFileTarget
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.core.LocaleInfo
import app.versoreader.shared.core.LanguageResolution
import app.versoreader.shared.core.LookupResult
import app.versoreader.shared.core.NextBook
import app.versoreader.shared.core.NotesBookSort
import app.versoreader.shared.core.NotesEvent
import app.versoreader.shared.core.NotesExportFormat
import app.versoreader.shared.core.NotesQuery
import app.versoreader.shared.core.OpenReaderResult
import app.versoreader.shared.core.PageLayoutSettings
import app.versoreader.shared.core.PageNumberSource
import app.versoreader.shared.core.ParagraphsMode
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ProgressLineMode
import app.versoreader.shared.core.ProgressScope
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.ReadingReset
import app.versoreader.shared.core.ReadingSettings
import app.versoreader.shared.core.SettingLimits
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.TextAlignment
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.Theme
import app.versoreader.shared.core.TypographySettings
import app.versoreader.shared.core.VersoCore
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine

/** In-memory [VersoCore] for common view-model tests. */
class FakeVersoCore : VersoCore {
    override val strings = MutableStateFlow<Strings?>(null)
    override val openError = MutableStateFlow<String?>(null)
    override val librarySnapshot = MutableStateFlow<LibrarySnapshot?>(null)
    override val libraryStatus = MutableStateFlow<LibraryStatus?>(null)
    override val homeSnapshot = MutableStateFlow<HomeSnapshot?>(null)
    override val libraryEvents = MutableSharedFlow<LibraryEvent>(extraBufferCapacity = 64)

    /** The current settings returned by [settings] and replaced by [updateSettings]. */
    var phoneSettings: PhoneSettings = defaultPhoneSettings()
    val settingsUpdates = mutableListOf<PhoneSettings>()
    /** Counts resets, so an older Undo does nothing (as in Rust). */
    private var resetSequence = 0L
    /** Holds settings saves open until completed, for in-flight edit tests. */
    var settingsUpdateGate: CompletableDeferred<Unit>? = null
    var fonts: List<BookFont> = listOf(BookFont("Literata"), BookFont("Noto Serif"))

    val rescans = MutableStateFlow(0)
    var nextCoverRequest = 0L
    var groups: List<LibraryGroup> = emptyList()
    var listingSeriesOrder = false
    /** Optional query-dependent listing reply for navigation and lazy-loading tests. */
    var onLibraryListing: (suspend (LibraryQuery, LibraryQuerySource) -> LibraryListing?)? = null
    val listingQueries = mutableListOf<LibraryQuery>()
    val listingSources = mutableListOf<LibraryQuerySource>()
    val deletedBatches = mutableListOf<List<String>>()
    val bookActions = mutableListOf<Pair<BookAction, List<String>>>()
    val undoRequests = mutableListOf<Long>()
    val finishUndos = mutableListOf<FinishUndo>()
    var collectionList: List<CollectionSummary> = emptyList()
    var collectionError: CollectionError? = null
    var collectionsHoldingResult: List<String> = emptyList()
    var collectionsHoldingError: CollectionError? = null
    val collectionQueries = mutableListOf<List<String>>()
    val collectionCreates = mutableListOf<Pair<String, List<String>>>()
    val collectionRenames = mutableListOf<Pair<String, String>>()
    val collectionDeletes = mutableListOf<String>()
    val collectionAdds = mutableListOf<Pair<String, List<String>>>()
    val collectionRemoves = mutableListOf<Pair<String, List<String>>>()
    val collectionMoves = mutableListOf<Triple<String, String, List<String>>>()
    val collectionUndoRequests = mutableListOf<Long>()
    var lastDeleteRequest: Long? = null
    var lastActionRequest: Long? = null
    var lastUndoRequest: Long? = null
    var lastCollectionRequest: Long? = null
    val importCalls = mutableListOf<ImportCall>()
    var importStarts = true
    val detailsById = mutableMapOf<String, BookDetails>()
    private var nextRequest = 100L
    private var nextImport = 0L
    private val pendingImports = mutableMapOf<Long, CancellableContinuation<ImportResult>>()

    override fun rescan() {
        rescans.value += 1
    }

    override val linkedScan = MutableStateFlow(LinkedScan())
    override val dismissedUnreadable = DismissedUnreadable()
    val linkedFoldersList = mutableListOf<LinkedFolder>()
    val savedFolders = mutableListOf<LinkedFolder>()
    var saveFolderGate: CompletableDeferred<Unit>? = null
    var saveFolderResult = true
    val linkedBooks = mutableMapOf<Pair<String, String>, BookItem>()
    val linkedBookQueries = mutableListOf<Pair<String, String>>()
    val linkedChecks = mutableMapOf<String, LinkedBookCheck>()
    val linkedCheckCalls = mutableListOf<String>()
    val linkedRescans = mutableListOf<List<LinkedFolder>>()
    var onLinkedRescan: suspend () -> Unit = {}
    val linkedScans = mutableListOf<List<LinkedFolder>?>()
    val linkedScanAutomatic = mutableListOf<Boolean>()
    var stopLinkedScans = 0
    val unlinkCalls = mutableListOf<String>()
    var unlinkResult = true
    var unlinkGate: CompletableDeferred<Unit>? = null
    val linkedFolderCreates = mutableListOf<Pair<String, String>>()
    val linkedFolderRenames = mutableListOf<Pair<String, String>>()
    val linkedItemMoves = mutableListOf<Pair<List<LinkedFileTarget>, String>>()
    val linkedDeletePreviews = mutableListOf<List<LinkedFileTarget>>()
    val linkedDeleteConfirms = mutableListOf<Long>()
    val linkedFileUndos = mutableListOf<Long>()
    var linkedFileRequestsAvailable = true
    var lastLinkedCreateRequest: Long? = null
    var lastLinkedRenameRequest: Long? = null
    var lastLinkedMoveRequest: Long? = null
    var lastLinkedPreviewRequest: Long? = null
    var lastLinkedConfirmRequest: Long? = null
    var lastLinkedUndoRequest: Long? = null

    override suspend fun linkedFolders(): List<LinkedFolder> = linkedFoldersList.toList()

    override suspend fun saveLinkedFolder(folder: LinkedFolder): Boolean {
        saveFolderGate?.await()
        savedFolders += folder
        if (!saveFolderResult) return false
        val index = linkedFoldersList.indexOfFirst { it.uri == folder.uri }
        if (index >= 0) {
            linkedFoldersList[index] = folder
        } else {
            linkedFoldersList += folder
        }
        return true
    }

    override suspend fun linkedBook(authority: String, documentId: String): BookItem? {
        linkedBookQueries += authority to documentId
        return linkedBooks[authority to documentId]
    }

    override suspend fun checkLinkedBook(bookId: String): LinkedBookCheck {
        linkedCheckCalls += bookId
        return linkedChecks[bookId] ?: LinkedBookCheck.Open
    }

    override suspend fun rescanLinkedFolders(folders: List<LinkedFolder>) {
        linkedRescans += folders
        onLinkedRescan()
    }

    override fun scanLinkedFolders(folders: List<LinkedFolder>?, retry: Boolean, automatic: Boolean) {
        linkedScans += folders
        linkedScanAutomatic += automatic
    }

    override fun stopLinkedScan() {
        stopLinkedScans += 1
    }

    override suspend fun unlinkLinkedFolder(uri: String): Boolean {
        unlinkCalls += uri
        unlinkGate?.await()
        if (unlinkResult) linkedFoldersList.removeAll { it.uri == uri }
        return unlinkResult
    }

    private val fileReplies = mutableMapOf<Long, CompletableDeferred<LinkedFileResult>>()

    private suspend fun awaitFileReply(id: Long): LinkedFileResult =
        CompletableDeferred<LinkedFileResult>().also { fileReplies[id] = it }.await()

    fun answerFile(result: LinkedFileResult) {
        fileReplies.remove(result.requestId)!!.complete(result)
    }

    override suspend fun createLinkedFolder(parent: String, name: String): LinkedFileResult? {
        linkedFolderCreates += parent to name
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedCreateRequest = it })
    }

    override suspend fun renameLinkedFolder(folder: String, name: String): LinkedFileResult? {
        linkedFolderRenames += folder to name
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedRenameRequest = it })
    }

    override suspend fun moveLinkedItems(items: List<LinkedFileTarget>, destination: String): LinkedFileResult? {
        linkedItemMoves += items to destination
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedMoveRequest = it })
    }

    override suspend fun previewLinkedDelete(items: List<LinkedFileTarget>): LinkedFileResult? {
        linkedDeletePreviews += items
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedPreviewRequest = it })
    }

    override suspend fun confirmLinkedDelete(confirmation: Long): LinkedFileResult? {
        linkedDeleteConfirms += confirmation
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedConfirmRequest = it })
    }

    override suspend fun undoLinkedFileAction(actionRequestId: Long): LinkedFileResult? {
        linkedFileUndos += actionRequestId
        if (!linkedFileRequestsAvailable) return null
        return awaitFileReply((++nextRequest).also { lastLinkedUndoRequest = it })
    }

    override suspend fun requestCover(key: String, small: Boolean): ByteArray? {
        nextCoverRequest += 1
        return null
    }

    override suspend fun libraryListing(query: LibraryQuery, source: LibraryQuerySource): LibraryListing? {
        listingQueries += query
        listingSources += source
        onLibraryListing?.let { return it(query, source) }
        return LibraryListing(
            books = librarySnapshot.value?.books.orEmpty(),
            groups = groups,
            seriesOrder = listingSeriesOrder,
        )
    }

    var onScopeBooks: (suspend (LibraryQuery) -> List<BookItem>?)? = null
    val scopeBookQueries = mutableListOf<LibraryQuery>()

    override suspend fun scopeBooks(query: LibraryQuery): List<BookItem>? {
        scopeBookQueries += query
        onScopeBooks?.let { return it(query) }
        return librarySnapshot.value?.books.orEmpty()
    }

    var settingsUnreadable = false

    override suspend fun settings(): PhoneSettings? = phoneSettings.takeUnless { settingsUnreadable }

    override suspend fun updateSettings(settings: PhoneSettings): PhoneSettings? {
        settingsUpdates += settings
        phoneSettings = settings
        settingsUpdateGate?.await()
        return settings
    }

    /** The engine's ranges, steps and defaults; tests can replace them. */
    var textLimits: TextSettingsLimits = TextSettingsLimits(
        size = SettingLimits(min = 6, max = 48, step = 1, coarseFrom = 24, coarseStep = 2, default = 10),
        weight = SettingLimits(min = 300, max = 700, step = 25, coarseFrom = 700, coarseStep = 25, default = 400),
        lineSpacing = SettingLimits(min = 90, max = 200, step = 5, coarseFrom = 200, coarseStep = 5, default = 120),
        wordSpacing = SettingLimits(min = 50, max = 200, step = 10, coarseFrom = 200, coarseStep = 10, default = 100),
        paragraphSpacing = SettingLimits(min = 20, max = 200, step = 10, coarseFrom = 200, coarseStep = 10, default = 60),
        brightness = SettingLimits(min = 25, max = 100, step = 1, coarseFrom = 100, coarseStep = 1, default = 100),
        defaultFont = "Literata",
    )

    override suspend fun textSettingsLimits(): TextSettingsLimits? = textLimits

    override suspend fun fixedPageLimits(): FixedPageLimits = FixedPageLimits(
        trim = SettingLimits(min = 0, max = 24, step = 1, coarseFrom = 0, coarseStep = 1, default = 4),
        contrast = SettingLimits(min = 60, max = 180, step = 1, coarseFrom = 0, coarseStep = 1, default = 100),
        zoom = SettingLimits(min = 100, max = 500, step = 1, coarseFrom = 100, coarseStep = 1, default = 180),
    )

    /** Resets like Rust: everything the reset covers goes back to the fresh install's. */
    override suspend fun resetReadingSettings(): ReadingReset? {
        val before = phoneSettings
        val defaults = defaultPhoneSettings()
        resetSequence += 1
        val reset = ReadingReset(id = resetSequence, before = before.readingSettings())
        phoneSettings = before.copy(
            typography = defaults.typography,
            pageLayout = defaults.pageLayout,
            theme = defaults.theme,
            themeDark = defaults.themeDark,
            brightness = defaults.brightness,
            tapZones = defaults.tapZones,
            bookmarkCorner = defaults.bookmarkCorner,
            pageAnimation = defaults.pageAnimation,
            rotation = defaults.rotation,
            keepScreenOn = defaults.keepScreenOn,
            volumeButtons = defaults.volumeButtons,
            hideNotes = defaults.hideNotes,
            skipHidden = defaults.skipHidden,
            progressScope = defaults.progressScope,
            pageNumbers = defaults.pageNumbers,
            fixedView = defaults.fixedView,
            highlight = defaults.highlight,
        )
        return reset
    }

    /** Undoes like Rust: only fields the reset changed that nothing has changed since. */
    override suspend fun undoReadingReset(reset: ReadingReset): Boolean {
        if (reset.id != resetSequence) return false
        val current = phoneSettings
        val defaults = defaultPhoneSettings()
        var undone = false
        fun <T> restore(current: T, before: T, after: T, apply: (T) -> Unit) {
            if (before != after && current == after) {
                apply(before)
                undone = true
            }
        }
        restore(current.typography, reset.before.typography, defaults.typography) { phoneSettings = phoneSettings.copy(typography = it) }
        restore(current.pageLayout, reset.before.pageLayout, defaults.pageLayout) { phoneSettings = phoneSettings.copy(pageLayout = it) }
        restore(current.theme, reset.before.theme, defaults.theme) { phoneSettings = phoneSettings.copy(theme = it) }
        restore(current.themeDark, reset.before.themeDark, defaults.themeDark) { phoneSettings = phoneSettings.copy(themeDark = it) }
        restore(current.brightness, reset.before.brightness, defaults.brightness) { phoneSettings = phoneSettings.copy(brightness = it) }
        restore(current.tapZones, reset.before.tapZones, defaults.tapZones) { phoneSettings = phoneSettings.copy(tapZones = it) }
        restore(current.bookmarkCorner, reset.before.bookmarkCorner, defaults.bookmarkCorner) { phoneSettings = phoneSettings.copy(bookmarkCorner = it) }
        restore(current.pageAnimation, reset.before.pageAnimation, defaults.pageAnimation) { phoneSettings = phoneSettings.copy(pageAnimation = it) }
        restore(current.rotation, reset.before.rotation, defaults.rotation) { phoneSettings = phoneSettings.copy(rotation = it) }
        restore(current.keepScreenOn, reset.before.keepScreenOn, defaults.keepScreenOn) { phoneSettings = phoneSettings.copy(keepScreenOn = it) }
        restore(current.volumeButtons, reset.before.volumeButtons, defaults.volumeButtons) { phoneSettings = phoneSettings.copy(volumeButtons = it) }
        restore(current.hideNotes, reset.before.hideNotes, defaults.hideNotes) { phoneSettings = phoneSettings.copy(hideNotes = it) }
        restore(current.skipHidden, reset.before.skipHidden, defaults.skipHidden) { phoneSettings = phoneSettings.copy(skipHidden = it) }
        restore(current.progressScope, reset.before.progressScope, defaults.progressScope) { phoneSettings = phoneSettings.copy(progressScope = it) }
        restore(current.pageNumbers, reset.before.pageNumbers, defaults.pageNumbers) { phoneSettings = phoneSettings.copy(pageNumbers = it) }
        restore(current.fixedView, reset.before.fixedView, defaults.fixedView) { phoneSettings = phoneSettings.copy(fixedView = it) }
        restore(current.highlight, reset.before.highlight, defaults.highlight) { phoneSettings = phoneSettings.copy(highlight = it) }
        return undone
    }

    override suspend fun availableFonts(language: String?): List<BookFont> = fonts

    /** Interface languages this fake build ships; tests can add fixture ones. */
    var locales: List<LocaleInfo> = listOf(LocaleInfo("en", "English"))
    val appliedLanguages = mutableListOf<String>()

    private fun resolveIn(choice: String, phoneLocales: List<String>): LanguageResolution {
        fun find(tag: String): LocaleInfo? {
            val trimmed = tag.trim()
            if (trimmed.isEmpty()) return null
            val base = trimmed.split('-', '_').first()
            return locales.firstOrNull { it.code.equals(trimmed, ignoreCase = true) }
                ?: locales.firstOrNull { it.code.equals(base, ignoreCase = true) }
        }
        fun matched(locale: LocaleInfo) = LanguageResolution(locale.code, locale.name, matched = true)
        val english = locales.firstOrNull { it.code == "en" } ?: LocaleInfo("en", "English")
        val trimmed = choice.trim()
        if (trimmed.isEmpty() || trimmed.equals("phone", ignoreCase = true)) {
            for (tag in phoneLocales) find(tag)?.let { return matched(it) }
            return LanguageResolution(english.code, english.name, matched = false)
        }
        return find(trimmed)?.let(::matched)
            ?: LanguageResolution(english.code, english.name, matched = false)
    }

    override suspend fun interfaceLocales(): List<LocaleInfo> = locales

    override suspend fun resolveLanguage(choice: String, phoneLocales: List<String>): LanguageResolution =
        resolveIn(choice, phoneLocales)

    override suspend fun applyAppLanguage(choice: String, phoneLocales: List<String>): LanguageResolution {
        val resolution = resolveIn(choice, phoneLocales)
        appliedLanguages += resolution.code
        return resolution
    }

    override suspend fun bookDetails(id: String): BookDetails? =
        detailsById[id] ?: librarySnapshot.value?.books?.firstOrNull { it.id == id }?.let { book ->
            BookDetails(
                book = book,
                status = BookStatus.Unread,
                progress = 0,
                lastOpened = 0,
                finished = false,
            )
        }

    /** Optional reply for [nextBook]; the default answers nothing. */
    var onNextBook: (suspend (String) -> NextBook?)? = null
    val nextBookIds = mutableListOf<String>()

    override suspend fun nextBook(bookId: String): NextBook? {
        nextBookIds += bookId
        return onNextBook?.let { it(bookId) }
    }

    override suspend fun deleteBooks(ids: List<String>): Long? {
        deletedBatches += ids
        val request = ++nextRequest
        lastDeleteRequest = request
        return request
    }

    override suspend fun applyBookAction(action: BookAction, ids: List<String>): Long? {
        bookActions += action to ids
        val request = ++nextRequest
        lastActionRequest = request
        return request
    }

    override suspend fun undoBookAction(actionRequestId: Long): Long? {
        undoRequests += actionRequestId
        val request = ++nextRequest
        lastUndoRequest = request
        return request
    }

    override suspend fun undoFinish(undo: FinishUndo): Long? {
        finishUndos += undo
        return ++nextRequest
    }

    override suspend fun collections(): CollectionResult<List<CollectionSummary>> =
        collectionError?.let { CollectionResult.Failed(it) }
            ?: CollectionResult.Loaded(collectionList.toList())

    override suspend fun collectionsHolding(bookIds: List<String>): CollectionResult<List<String>> {
        collectionQueries += bookIds
        return collectionsHoldingError?.let { CollectionResult.Failed(it) }
            ?: CollectionResult.Loaded(collectionsHoldingResult)
    }

    override suspend fun createCollection(name: String, bookIds: List<String>): Long? {
        collectionCreates += name to bookIds
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun renameCollection(id: String, name: String): Long? {
        collectionRenames += id to name
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun deleteCollection(id: String): Long? {
        collectionDeletes += id
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun addToCollection(id: String, bookIds: List<String>): Long? {
        collectionAdds += id to bookIds
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun removeFromCollection(id: String, bookIds: List<String>): Long? {
        collectionRemoves += id to bookIds
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun moveToCollection(fromId: String, toId: String, bookIds: List<String>): Long? {
        collectionMoves += Triple(fromId, toId, bookIds)
        return (++nextRequest).also { lastCollectionRequest = it }
    }

    override suspend fun undoCollectionAction(actionRequestId: Long): Long? {
        collectionUndoRequests += actionRequestId
        return ++nextRequest
    }

    override suspend fun importBook(fd: Int, displayName: String, mimeType: String?): ImportResult {
        val requestId = ++nextImport
        importCalls += ImportCall(fd, displayName, mimeType, requestId)
        if (!importStarts) return ImportResult.Failed(ImportError.WorkerGone)
        return suspendCancellableCoroutine { continuation ->
            pendingImports[requestId] = continuation
            continuation.invokeOnCancellation {
                if (pendingImports[requestId] === continuation) pendingImports.remove(requestId)
            }
        }
    }

    override val lookupResults = MutableSharedFlow<LookupResult>(extraBufferCapacity = 16)
    val lookups = mutableListOf<String>()
    val shownDictionaries = mutableListOf<String>()
    var nextLookupId = 0L
    /** The lookups that asked for the phrase around the held word. */
    val selectedLookups = mutableListOf<String>()

    override suspend fun lookupWord(text: String, selected: Boolean): Long {
        lookups += text
        if (selected) selectedLookups += text
        return ++nextLookupId
    }

    override suspend fun showLookupDictionary(dictionaryId: String) {
        shownDictionaries += dictionaryId
    }

    var lookupCancels = 0

    override suspend fun cancelLookup() {
        lookupCancels++
    }

    override val packs = MutableStateFlow<PacksSnapshot?>(null)
    override val dictionaryFailures = MutableSharedFlow<DictionaryManageError>(extraBufferCapacity = 16)
    var packRefreshes = 0
    val installs = mutableListOf<Pair<String, BatteryReading>>()
    val cancelledPacks = mutableListOf<String>()
    val removedPacks = mutableListOf<String>()
    val enabledChanges = mutableListOf<Pair<String, Boolean>>()

    override suspend fun refreshPacks() {
        packRefreshes += 1
    }

    override suspend fun installPack(id: String, battery: BatteryReading) {
        installs += id to battery
    }

    override suspend fun cancelPack(id: String) {
        cancelledPacks += id
    }

    override suspend fun removePack(id: String) {
        removedPacks += id
    }

    val undonePacks = mutableListOf<String>()

    override suspend fun undoRemovePack(id: String) {
        undonePacks += id
    }

    val discardedPacks = mutableListOf<String>()

    override suspend fun discardRemovedPack(id: String) {
        discardedPacks += id
    }

    var nextSetId = 1
    val createdSets = mutableListOf<String>()
    val renamedSets = mutableListOf<Pair<String, String>>()
    val deletedSets = mutableListOf<String>()
    val languageChanges = mutableListOf<Triple<String, String, Boolean>>()
    val groupEnabledChanges = mutableListOf<Triple<String, String, Boolean>>()
    val groupMoves = mutableListOf<Triple<String, String, Int>>()
    val resetOrders = mutableListOf<String>()

    override suspend fun createDictionarySet(name: String): String {
        createdSets += name
        return "set-" + nextSetId++
    }

    override suspend fun renameDictionarySet(id: String, name: String) {
        renamedSets += id to name
    }

    override suspend fun deleteDictionarySet(id: String) {
        deletedSets += id
    }

    var languages = listOf(
        DictionaryLanguage("en", "English"),
        DictionaryLanguage("de", "German", "Deutsch"),
    )

    override suspend fun dictionaryLanguages() = languages

    override suspend fun setDictionarySetLanguage(id: String, code: String, chosen: Boolean) {
        languageChanges += Triple(id, code, chosen)
    }

    override suspend fun setGroupDictionaryEnabled(setId: String, dictionaryId: String, enabled: Boolean) {
        groupEnabledChanges += Triple(setId, dictionaryId, enabled)
    }

    override suspend fun moveGroupDictionary(setId: String, dictionaryId: String, position: Int) {
        groupMoves += Triple(setId, dictionaryId, position)
    }

    override suspend fun resetDictionarySetOrder(setId: String) {
        resetOrders += setId
    }

    override suspend fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean) {
        enabledChanges += dictionaryId to enabled
    }

    val dictionaryMoves = mutableListOf<Pair<String, Int>>()

    override suspend fun moveDictionary(dictionaryId: String, position: Int) {
        dictionaryMoves += dictionaryId to position
    }

    override val statsEvents = MutableSharedFlow<StatsEvent>(extraBufferCapacity = 16)
    val overviewRequests = mutableListOf<Pair<StatsSpan, Int>>()
    val overviewOfRequests = mutableListOf<Pair<StatsSpan, String>>()
    /** How many times the whole books list was asked for. */
    var bookRequests = 0
    val bookDetailRequests = mutableListOf<String>()
    val calendarRequests = mutableListOf<Triple<StatsCalendarKind, String, String?>>()
    /** The newest calendar request; a newer one supersedes an older answer, as the worker's lane does. */
    var newestCalendarRequest = 0L
    val dayRequests = mutableListOf<Pair<String, String?>>()
    /** The newest day request; a newer one supersedes an older answer, as the worker's lane does. */
    var newestDayRequest = 0L
    val thisReadRequests = mutableListOf<String>()
    val thisReadRequestIds = mutableListOf<Long>()
    val resetRequests = mutableListOf<String?>()
    val homeRequests = mutableListOf<Long>()
    val savedGoals = mutableListOf<StatsGoal>()
    private var nextStatsRequest = 0L

    override suspend fun requestStatsOverview(span: StatsSpan, periodsBack: Int): Long {
        overviewRequests += span to periodsBack
        return ++nextStatsRequest
    }

    override suspend fun requestStatsOverviewOf(span: StatsSpan, day: String): Long {
        overviewOfRequests += span to day
        return ++nextStatsRequest
    }

    override suspend fun requestStatsBooks(): Long {
        bookRequests++
        return ++nextStatsRequest
    }

    override suspend fun requestStatsBook(bookId: String): Long {
        bookDetailRequests += bookId
        return ++nextStatsRequest
    }

    override suspend fun requestStatsCalendar(kind: StatsCalendarKind, day: String, bookId: String?): Long {
        calendarRequests += Triple(kind, day, bookId)
        return (++nextStatsRequest).also { newestCalendarRequest = it }
    }

    override suspend fun requestStatsDay(day: String, bookId: String?): Long {
        dayRequests += day to bookId
        return (++nextStatsRequest).also { newestDayRequest = it }
    }

    /** Answers the newest calendar request, as the worker does; older ones were superseded. */
    suspend fun answerCalendar(calendar: StatsCalendar) {
        statsEvents.emit(StatsEvent.Calendar(newestCalendarRequest, calendar))
    }

    /** Answers the newest day request, as the worker does; older ones were superseded. */
    suspend fun answerDay(day: StatsDay) {
        statsEvents.emit(StatsEvent.Day(newestDayRequest, day))
    }

    override suspend fun requestStatsThisRead(bookId: String): Long {
        thisReadRequests += bookId
        return (++nextStatsRequest).also { thisReadRequestIds += it }
    }

    override suspend fun resetStats(bookId: String?): Long {
        resetRequests += bookId
        return ++nextStatsRequest
    }

    override suspend fun requestStatsHome(): Long {
        val id = ++nextStatsRequest
        homeRequests += id
        return id
    }

    /** The goal [statsGoal] answers; [setStatsGoal] replaces it. */
    var savedStatsGoal: StatsGoal? = null

    /** True makes [setStatsGoal] fail, as a write the core refused. */
    var goalSaveFails = false

    override suspend fun statsGoal(): StatsGoal? = savedStatsGoal

    override suspend fun setStatsGoal(goal: StatsGoal): StatsGoal? {
        savedGoals += goal
        if (goalSaveFails) return null
        savedStatsGoal = goal
        return goal
    }

    override val online = FakeOnlineLookups()
    override val sync = FakeProgressSync()
    override val deepLKey = MutableStateFlow<SavedDeepLKey?>(SavedDeepLKey(null))

    /** What [setDeepLKey] and [removeDeepLKey] answer; anything but Saved keeps the old key. */
    var deepLKeyResult = DeepLKeyResult.Saved
    val typedDeepLKeys = mutableListOf<String>()

    override suspend fun setDeepLKey(key: String): DeepLKeyResult {
        typedDeepLKeys += key
        if (deepLKeyResult == DeepLKeyResult.Saved) {
            deepLKey.value = SavedDeepLKey(if (key.trim().endsWith(":fx")) DeepLTier.Free else DeepLTier.Pro)
        }
        return deepLKeyResult
    }

    override suspend fun removeDeepLKey(): Boolean {
        if (deepLKeyResult == DeepLKeyResult.Saved) deepLKey.value = SavedDeepLKey(null)
        return deepLKeyResult == DeepLKeyResult.Saved
    }

    override val notesEvents = MutableSharedFlow<NotesEvent>(extraBufferCapacity = 32)
    val notesEntriesRequests = mutableListOf<NotesQuery>()
    val notesEntriesPageRequests = mutableListOf<Triple<Long, Int, Int>>()
    val notesBooksRequests = mutableListOf<Pair<String, NotesBookSort>>()
    val notesBooksPageRequests = mutableListOf<Triple<Long, Int, Int>>()
    val notesExportRequests = mutableListOf<Pair<NotesQuery, NotesExportFormat>>()
    val noteNoteChanges = mutableListOf<Triple<String, String, String?>>()
    val noteStyleChanges = mutableListOf<Pair<Pair<String, String>, Pair<HighlightStyle, HighlightColor>>>()
    val noteRemovals = mutableListOf<Pair<String, String>>()
    var noteSavesCount = 0L
    private var nextNotesRequest = 0L

    override suspend fun requestNotesEntries(query: NotesQuery, limit: Int): Long {
        notesEntriesRequests += query
        return ++nextNotesRequest
    }

    override suspend fun requestNotesEntriesPage(list: Long, offset: Int, limit: Int): Long {
        notesEntriesPageRequests += Triple(list, offset, limit)
        return ++nextNotesRequest
    }

    override suspend fun requestNotesBooks(text: String, sort: NotesBookSort, limit: Int): Long {
        notesBooksRequests += text to sort
        return ++nextNotesRequest
    }

    override suspend fun requestNotesBooksPage(list: Long, offset: Int, limit: Int): Long {
        notesBooksPageRequests += Triple(list, offset, limit)
        return ++nextNotesRequest
    }

    /** When true, [requestNotesExport] answers null like an unavailable Notes object. */
    var notesExportFails = false

    override suspend fun requestNotesExport(query: NotesQuery, format: NotesExportFormat): Long? {
        if (notesExportFails) return null
        notesExportRequests += query to format
        return ++nextNotesRequest
    }

    override suspend fun setNoteNote(key: String, id: String, note: String?): Long {
        noteNoteChanges += Triple(key, id, note)
        return ++nextNotesRequest
    }

    override suspend fun setNoteStyle(key: String, id: String, style: HighlightStyle, color: HighlightColor): Long {
        noteStyleChanges += (key to id) to (style to color)
        return ++nextNotesRequest
    }

    override suspend fun removeNote(key: String, id: String): Long {
        noteRemovals += key to id
        return ++nextNotesRequest
    }

    override suspend fun noteSaves(): Long = noteSavesCount

    /** The session [openReader] opened last; null once it ended. */
    override val reader = MutableStateFlow<ReaderSession?>(null)

    /** While set, [openReader] waits for it before creating the session. */
    var openGate: CompletableDeferred<Unit>? = null

    /** When set, [openReader] answers this instead of opening a session. */
    var openReaderResult: OpenReaderResult? = null

    override suspend fun openReader(bookId: String, screen: ReaderScreen, appDark: Boolean): OpenReaderResult {
        openGate?.await()
        openReaderResult?.let { return it }
        (reader.value as? FakeReaderSession)?.takeIf { !it.closed }?.let {
            return OpenReaderResult.AlreadyOpen(it.bookId)
        }
        var opened: FakeReaderSession? = null
        val session = FakeReaderSession(bookId) {
            if (reader.value === opened) reader.value = null
        }.apply {
            openedAppDark = appDark
        }
        opened = session
        reader.value = session
        return OpenReaderResult.Opened(session)
    }

    fun completeImport(requestId: Long, result: ImportResult) {
        pendingImports.remove(requestId)?.let { if (it.isActive) it.resume(result) }
    }
}

data class ImportCall(
    val fd: Int,
    val displayName: String,
    val mimeType: String?,
    val requestId: Long,
)

private fun PhoneSettings.readingSettings() = ReadingSettings(
    typography = typography,
    pageLayout = pageLayout,
    theme = theme,
    themeDark = themeDark,
    brightness = brightness,
    tapZones = tapZones,
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation,
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope,
    pageNumbers = pageNumbers,
    fixedView = fixedView,
    highlight = highlight,
)

/** A new install's settings, as in Rust. */
private fun defaultPhoneSettings() = PhoneSettings(
    typography = TypographySettings(
        font = "Literata",
        sizePt = 10f,
        weight = 400,
        contrast = 0,
        lineSpacing = 120,
        wordSpacing = 100,
        paragraphs = ParagraphsMode.Book,
        spacedIndent = false,
        paragraphSpacing = 60,
        alignment = TextAlignment.Book,
        hyphenate = true,
        bookStyles = true,
        bookMargins = false,
    ),
    pageLayout = PageLayoutSettings(
        top = BarSettings(on = false, left = null, center = null, right = null),
        bottom = BarSettings(on = true, left = BarItem.ChapterTitle, center = null, right = BarItem.TimeLeftChapter),
        progress = ProgressLineMode.Bottom,
        chapterMarks = false,
        twoPages = false,
        marginsSides = 5,
        marginsTop = 3,
        marginsBottom = 7,
    ),
    tapZones = TapZone.Standard,
    theme = Theme.Light,
    themeDark = Theme.Dark,
    appPalette = AppearancePalette.Modern,
    appMode = AppearanceMode.System,
    language = "phone",
    showReadingStats = true,
    progressScope = ProgressScope.Book,
    pageNumbers = PageNumberSource.Book,
    volumeButtons = true,
    hideNotes = true,
    brightness = 100,
)
