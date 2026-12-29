package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.App
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.Storyteller as RustStoryteller
import uniffi.verso_mobile.StorytellerBook as RustStorytellerBook
import uniffi.verso_mobile.StorytellerBrowserStep as RustStorytellerBrowserStep
import uniffi.verso_mobile.StorytellerDownload as RustStorytellerDownload
import uniffi.verso_mobile.StorytellerEdition as RustStorytellerEdition
import uniffi.verso_mobile.StorytellerEvent as RustStorytellerEvent
import uniffi.verso_mobile.StorytellerFile as RustStorytellerFile
import uniffi.verso_mobile.StorytellerProblem as RustStorytellerProblem
import uniffi.verso_mobile.StorytellerRequest as RustStorytellerRequest
import uniffi.verso_mobile.StorytellerSeries as RustStorytellerSeries
import uniffi.verso_mobile.StorytellerSetup as RustStorytellerSetup
import uniffi.verso_mobile.StorytellerStep as RustStorytellerStep
import uniffi.verso_mobile.StorytellerSyncOffer as RustStorytellerSyncOffer
import uniffi.verso_mobile.StorytellerSyncStatus as RustStorytellerSyncStatus

/**
 * [Storyteller] over the UniFFI object, only touched on the bridge dispatcher.
 * [AndroidVersoCore] starts it once the saved logins were read, drains and closes
 * it. A panic or `WorkerGone` closes the object for good, so the next call makes
 * a new one.
 */
internal class AndroidStoryteller(
    private val dispatcher: BridgeDispatcher,
    private val localNetwork: LocalNetworkAccess = LocalNetworkAccess { true },
    private val app: () -> App?,
) : Storyteller {
    private var handle: RustStoryteller? = null

    private val answers = mutableMapOf<ULong, (StorytellerAnswer?) -> Unit>()
    private val browserStarts = mutableMapOf<ULong, (StorytellerBrowserStart?) -> Unit>()
    private val browserSteps = mutableMapOf<ULong, (StorytellerBrowserStep?) -> Unit>()
    private val catalogs = mutableMapOf<ULong, (StorytellerCatalogResult?) -> Unit>()
    private val covers = mutableMapOf<ULong, (StorytellerCoverResult?) -> Unit>()

    private val setupFlow = MutableStateFlow<StorytellerSetup?>(null)
    private val syncStatusFlow = MutableStateFlow(StorytellerSyncStatus())
    private val syncOffersFlow = MutableStateFlow<List<StorytellerSyncOffer>>(emptyList())
    private val downloadsFlow = MutableStateFlow<List<StorytellerDownload>>(emptyList())
    private val downloadEventFlow = MutableSharedFlow<StorytellerDownloadEvent>(
        extraBufferCapacity = 32,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    override val setup: StateFlow<StorytellerSetup?> = setupFlow.asStateFlow()
    override val syncStatus: StateFlow<StorytellerSyncStatus> = syncStatusFlow.asStateFlow()
    override val syncOffers: StateFlow<List<StorytellerSyncOffer>> = syncOffersFlow.asStateFlow()
    override val downloads: StateFlow<List<StorytellerDownload>> = downloadsFlow.asStateFlow()
    override val downloadEvents: Flow<StorytellerDownloadEvent> = downloadEventFlow.asSharedFlow()

    override suspend fun signIn(address: String, username: String, password: String): StorytellerAnswer =
        askServer(address) { it.signIn(address, username, password) }

    override suspend fun signInWithToken(address: String, token: String): StorytellerAnswer =
        askServer(address) { it.signInWithToken(address, token) }

    override suspend fun startBrowserSignIn(address: String): StorytellerBrowserStart {
        val allowed = localNetwork.ensure(address)
        val result = request(browserStarts) { it.startBrowserSignIn(address) }
            ?: StorytellerBrowserStart.Failed(StorytellerProblem.Storage)
        return if (!allowed && result == StorytellerBrowserStart.Failed(StorytellerProblem.Unreachable)) {
            StorytellerBrowserStart.Failed(StorytellerProblem.LocalNetworkDenied)
        } else {
            result
        }
    }

    override suspend fun checkBrowserSignIn(): StorytellerBrowserStep =
        request(browserSteps) { it.checkBrowserSignIn() }
            ?: StorytellerBrowserStep.Failed(StorytellerProblem.Storage)

    override suspend fun cancelBrowserSignIn() = tell { it.cancelBrowserSignIn() }

    override suspend fun signOut(): StorytellerAnswer = askAnswer { it.signOut() }

    override suspend fun testConnection(): StorytellerAnswer =
        askServer(setupFlow.value?.address) { it.testConnection() }

    override suspend fun setSyncEnabled(enabled: Boolean): StorytellerAnswer =
        askAnswer { it.setSyncEnabled(enabled) }

    override suspend fun syncNow(): StorytellerAnswer =
        askServer(setupFlow.value?.address) { it.syncNow() }

    override suspend fun returned() = tell { it.returned() }

    override suspend fun fetchCatalog(): StorytellerCatalogResult {
        val allowed = localNetwork.ensure(setupFlow.value?.address)
        val result = request(catalogs) { it.fetchCatalog() }
            ?: StorytellerCatalogResult.Failed(StorytellerProblem.Storage)
        return if (!allowed && result == StorytellerCatalogResult.Failed(StorytellerProblem.Unreachable)) {
            StorytellerCatalogResult.Failed(StorytellerProblem.LocalNetworkDenied)
        } else {
            result
        }
    }

    override suspend fun fetchCover(bookUuid: String, audiobook: Boolean, size: Int): StorytellerCoverResult =
        request(covers) { it.fetchCover(bookUuid, audiobook, size.coerceAtLeast(1).toUInt()) }
            ?: StorytellerCoverResult.Failed(StorytellerProblem.Storage)

    override suspend fun download(request: StorytellerRequest): Long? = suspendCancellableCoroutine { continuation ->
        post(continuation) { st ->
            val id = st.download(request.toRust())
            publish(st)
            continuation.give(id?.toLong())
        }
    }

    override suspend fun cancelDownload(downloadId: Long) = tell { st ->
        st.cancelDownload(downloadId.coerceAtLeast(0).toULong())
        publish(st)
    }

    /** Makes the object and publishes the saved setup; on the dispatcher. */
    fun start() {
        try {
            publish(open() ?: return)
        } catch (e: MobileException) {
            VersoLog.e("Storyteller", "starting failed: $e")
        }
    }

    /** Publishes what changed; on the dispatcher. */
    fun drain() {
        val st = handle ?: return
        try {
            drain(st)
        } catch (t: Throwable) {
            VersoLog.e("Storyteller", "drain failed: $t")
            close()
        }
    }

    private fun drain(st: RustStoryteller) {
        val events = st.drain()
        if (events.isEmpty()) return
        if (RustStorytellerEvent.WorkerGone !in events) publish(st)
        for (event in events) {
            when (event) {
                is RustStorytellerEvent.Answered ->
                    answers.remove(event.requestId)?.invoke(StorytellerAnswer(event.problem?.toModel()))
                is RustStorytellerEvent.SyncNowDone ->
                    answers.remove(event.requestId)?.invoke(StorytellerAnswer(event.problem?.toModel()))
                is RustStorytellerEvent.BrowserSignInStarted ->
                    browserStarts.remove(event.requestId)?.invoke(
                        StorytellerBrowserStart.Started(
                            StorytellerBrowserSignIn(event.link, event.code, event.intervalMs.toLong()),
                        ),
                    )
                is RustStorytellerEvent.BrowserSignInFailed ->
                    browserStarts.remove(event.requestId)
                        ?.invoke(StorytellerBrowserStart.Failed(event.problem.toModel()))
                is RustStorytellerEvent.BrowserSignInChecked ->
                    browserSteps.remove(event.requestId)?.invoke(event.step.toModel())
                is RustStorytellerEvent.Catalog ->
                    catalogs.remove(event.requestId)
                        ?.invoke(StorytellerCatalogResult.Books(event.books.map { it.toModel() }))
                is RustStorytellerEvent.CatalogFailed ->
                    catalogs.remove(event.requestId)
                        ?.invoke(StorytellerCatalogResult.Failed(event.problem.toModel()))
                is RustStorytellerEvent.Cover ->
                    covers.remove(event.requestId)?.invoke(StorytellerCoverResult.Image(event.image))
                is RustStorytellerEvent.CoverFailed ->
                    covers.remove(event.requestId)
                        ?.invoke(StorytellerCoverResult.Failed(event.problem.toModel()))
                is RustStorytellerEvent.Downloads ->
                    downloadsFlow.value = event.downloads.map { it.toModel() }
                is RustStorytellerEvent.Downloaded ->
                    downloadEventFlow.tryEmit(
                        StorytellerDownloadEvent.Downloaded(event.downloadId.toLong(), event.bookId),
                    )
                is RustStorytellerEvent.DownloadFailed ->
                    downloadEventFlow.tryEmit(
                        StorytellerDownloadEvent.Failed(event.downloadId.toLong(), event.problem.toModel()),
                    )
                is RustStorytellerEvent.SyncStatusChanged -> {
                    syncStatusFlow.value = event.status.toModel()
                    syncOffersFlow.value = event.offers.map { it.toModel() }
                }
                RustStorytellerEvent.AuthPaused ->
                    syncStatusFlow.value = syncStatusFlow.value.copy(authPaused = true)
                RustStorytellerEvent.WorkerGone -> close()
            }
        }
    }

    /** Lets go of the object; on the dispatcher. */
    fun close() {
        try {
            handle?.close()
        } catch (_: Exception) {
        }
        handle = null
        val waiting = answers.values.map { { it(null) } } +
            browserStarts.values.map { { it(null) } } +
            browserSteps.values.map { { it(null) } } +
            catalogs.values.map { { it(null) } } +
            covers.values.map { { it(null) } }
        answers.clear()
        browserStarts.clear()
        browserSteps.clear()
        catalogs.clear()
        covers.clear()
        waiting.forEach { it() }
    }

    private fun open(): RustStoryteller? = handle ?: app()?.storyteller()?.also { handle = it }

    private fun publish(st: RustStoryteller) = use(st) {
        setupFlow.value = it.setup().toModel()
        syncStatusFlow.value = it.syncStatus().toModel()
        syncOffersFlow.value = it.syncOffers().map { offer -> offer.toModel() }
        downloadsFlow.value = it.downloads().map { dl -> dl.toModel() }
    }

    private fun <T> use(st: RustStoryteller, block: (RustStoryteller) -> T): T = try {
        block(st)
    } catch (e: MobileException) {
        if (e is MobileException.Panicked || e is MobileException.Closed || e is MobileException.WorkerGone) close()
        throw e
    }

    private suspend fun askAnswer(send: (RustStoryteller) -> ULong): StorytellerAnswer =
        request(answers, send) ?: StorytellerAnswer(StorytellerProblem.Storage)

    /** [askAnswer] for a request that reaches the server at [address]. */
    private suspend fun askServer(address: String?, send: (RustStoryteller) -> ULong): StorytellerAnswer {
        val allowed = localNetwork.ensure(address)
        val answer = askAnswer(send)
        return if (!allowed && answer.problem == StorytellerProblem.Unreachable) {
            StorytellerAnswer(StorytellerProblem.LocalNetworkDenied)
        } else {
            answer
        }
    }

    private suspend fun tell(send: (RustStoryteller) -> Unit) {
        suspendCancellableCoroutine { continuation ->
            post(continuation) { st ->
                send(st)
                continuation.give(Unit)
            }
        }
    }

    private suspend fun <T> request(
        waiting: MutableMap<ULong, (T?) -> Unit>,
        send: (RustStoryteller) -> ULong,
    ): T? = suspendCancellableCoroutine { continuation ->
        post(continuation) { st -> waiting[send(st)] = { continuation.give(it) } }
    }

    private fun <T> post(continuation: CancellableContinuation<T?>, block: (RustStoryteller) -> Unit) {
        val posted = dispatcher.post {
            if (continuation.isActive) {
                try {
                    val st = open()
                    if (st == null) continuation.give(null) else use(st, block)
                } catch (t: Throwable) {
                    VersoLog.e("Storyteller", "bridge call failed: $t")
                    continuation.give(null)
                }
            }
        }
        if (!posted) continuation.give(null)
    }

    private fun <T> CancellableContinuation<T>.give(value: T) {
        if (isActive) resume(value)
    }
}

internal fun StorytellerEdition.toRust() = when (this) {
    StorytellerEdition.Ebook -> RustStorytellerEdition.EBOOK
    StorytellerEdition.Audiobook -> RustStorytellerEdition.AUDIOBOOK
    StorytellerEdition.Readaloud -> RustStorytellerEdition.READALOUD
}

internal fun RustStorytellerEdition.toModel() = when (this) {
    RustStorytellerEdition.EBOOK -> StorytellerEdition.Ebook
    RustStorytellerEdition.AUDIOBOOK -> StorytellerEdition.Audiobook
    RustStorytellerEdition.READALOUD -> StorytellerEdition.Readaloud
}

private fun RustStorytellerProblem.toModel(): StorytellerProblem = when (this) {
    RustStorytellerProblem.NoAddress -> StorytellerProblem.NoAddress
    RustStorytellerProblem.AddressSpaces -> StorytellerProblem.AddressSpaces
    RustStorytellerProblem.AddressScheme -> StorytellerProblem.AddressScheme
    RustStorytellerProblem.AddressHasLogin -> StorytellerProblem.AddressHasLogin
    RustStorytellerProblem.AddressInvalid -> StorytellerProblem.AddressInvalid
    RustStorytellerProblem.BadLogin -> StorytellerProblem.BadLogin
    RustStorytellerProblem.SignedOut -> StorytellerProblem.SignedOut
    RustStorytellerProblem.LoginRejected -> StorytellerProblem.LoginRejected
    RustStorytellerProblem.NoBrowserSignIn -> StorytellerProblem.NoBrowserSignIn
    RustStorytellerProblem.SignInDenied -> StorytellerProblem.SignInDenied
    RustStorytellerProblem.SignInExpired -> StorytellerProblem.SignInExpired
    RustStorytellerProblem.NotAllowed -> StorytellerProblem.NotAllowed
    RustStorytellerProblem.SyncNotAllowed -> StorytellerProblem.SyncNotAllowed
    RustStorytellerProblem.SyncOff -> StorytellerProblem.SyncOff
    is RustStorytellerProblem.Busy -> StorytellerProblem.Busy(retryAfter?.toLong())
    RustStorytellerProblem.Offline -> StorytellerProblem.Offline
    RustStorytellerProblem.Unreachable -> StorytellerProblem.Unreachable
    RustStorytellerProblem.NotSecure -> StorytellerProblem.NotSecure
    RustStorytellerProblem.Redirected -> StorytellerProblem.Redirected
    RustStorytellerProblem.NotStoryteller -> StorytellerProblem.NotStoryteller
    RustStorytellerProblem.NotFound -> StorytellerProblem.NotFound
    is RustStorytellerProblem.ServerStatus -> StorytellerProblem.ServerStatus(code.toInt())
    RustStorytellerProblem.TooLarge -> StorytellerProblem.TooLarge
    RustStorytellerProblem.NoSpace -> StorytellerProblem.NoSpace
    RustStorytellerProblem.BadFile -> StorytellerProblem.BadFile
    RustStorytellerProblem.Unsupported -> StorytellerProblem.Unsupported
    RustStorytellerProblem.Storage -> StorytellerProblem.Storage
    RustStorytellerProblem.Cancelled -> StorytellerProblem.Cancelled
}

private fun RustStorytellerBrowserStep.toModel(): StorytellerBrowserStep = when (this) {
    RustStorytellerBrowserStep.Waiting -> StorytellerBrowserStep.Waiting
    RustStorytellerBrowserStep.SignedIn -> StorytellerBrowserStep.SignedIn
    is RustStorytellerBrowserStep.Failed -> StorytellerBrowserStep.Failed(problem.toModel())
}

private fun RustStorytellerSetup.toModel() = StorytellerSetup(
    address = address,
    signedIn = signedIn,
    serverId = serverId,
    syncEnabled = syncEnabled,
)

private fun RustStorytellerSyncStatus.toModel() = StorytellerSyncStatus(
    authPaused = authPaused,
    pendingCount = pendingCount.toInt(),
    lastProblem = lastProblem?.toModel(),
)

private fun RustStorytellerSyncOffer.toModel() = StorytellerSyncOffer(
    bookId = bookId,
    bookUuid = bookUuid,
    progress = progress,
    timestampMs = timestampMs.toLong(),
    title = title,
)

private fun RustStorytellerSeries.toModel() = StorytellerSeries(name = name, position = position)

private fun RustStorytellerFile.toModel() = StorytellerFile(
    size = size?.toLong(),
    durationMs = durationMs?.toLong(),
    coverKey = coverKey,
)

private fun RustStorytellerBook.toModel() = StorytellerBook(
    uuid = uuid,
    title = title,
    subtitle = subtitle,
    description = description,
    language = language,
    authors = authors,
    narrators = narrators,
    series = series.map { it.toModel() },
    ebook = ebook?.toModel(),
    audiobook = audiobook?.toModel(),
    readaloud = readaloud?.toModel(),
)

private fun StorytellerRequest.toRust() = RustStorytellerRequest(
    bookUuid = bookUuid,
    edition = edition.toRust(),
    title = title,
    author = author,
    size = size?.coerceAtLeast(0)?.toULong(),
)

private fun RustStorytellerStep.toModel(): StorytellerStep = when (this) {
    RustStorytellerStep.Queued -> StorytellerStep.Queued
    RustStorytellerStep.Preparing -> StorytellerStep.Preparing
    is RustStorytellerStep.Downloading -> StorytellerStep.Downloading(done.toLong(), total?.toLong())
    RustStorytellerStep.Finishing -> StorytellerStep.Finishing
}

private fun RustStorytellerDownload.toModel() = StorytellerDownload(
    downloadId = downloadId.toLong(),
    bookUuid = bookUuid,
    edition = edition.toModel(),
    step = step.toModel(),
)
