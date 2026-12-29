package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.App
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.ProgressSync as RustProgressSync
import uniffi.verso_mobile.SyncChange as RustSyncChange
import uniffi.verso_mobile.SyncEvent as RustSyncEvent
import uniffi.verso_mobile.SyncMatching as RustSyncMatching
import uniffi.verso_mobile.SyncOffer as RustSyncOffer
import uniffi.verso_mobile.SyncProblem as RustSyncProblem
import uniffi.verso_mobile.SyncServer as RustSyncServer
import uniffi.verso_mobile.SyncSetup as RustSyncSetup
import uniffi.verso_mobile.SyncSignIn as RustSyncSignIn
import uniffi.verso_mobile.SyncStatus as RustSyncStatus

/**
 * [ProgressSync] over the UniFFI object, only touched on the bridge dispatcher.
 * [AndroidVersoCore] starts it once the saved logins were read, drains and closes
 * it. A panic in Rust closes the object for good, so the next call makes a new one.
 */
internal class AndroidProgressSync(
    private val dispatcher: BridgeDispatcher,
    private val localNetwork: LocalNetworkAccess = LocalNetworkAccess { true },
    private val app: () -> App?,
) : ProgressSync {
    private var handle: RustProgressSync? = null

    /** Requests on their way, each told its result or null; on the dispatcher. */
    private val changes = mutableMapOf<ULong, (SyncChange?) -> Unit>()
    private val questions = mutableMapOf<ULong, (SyncAnswer?) -> Unit>()

    private val setupFlow = MutableStateFlow<SyncSetup?>(null)
    private val statusFlow = MutableStateFlow(SyncStatus())
    private val offersFlow = MutableStateFlow<List<SyncOffer>>(emptyList())
    override val setup: StateFlow<SyncSetup?> = setupFlow.asStateFlow()
    override val status: StateFlow<SyncStatus> = statusFlow.asStateFlow()
    override val offers: StateFlow<List<SyncOffer>> = offersFlow.asStateFlow()

    override suspend fun setOn(on: Boolean) = change { it.setOn(on) }

    override suspend fun setServer(server: SyncServer) = change { it.setServer(server.toRust()) }

    override suspend fun setMatching(matching: SyncMatching) = change { it.setMatching(matching.toRust()) }

    override suspend fun setSendDetails(on: Boolean) = change { it.setSendDetails(on) }

    override suspend fun setSendHighlights(on: Boolean) = change { it.setSendHighlights(on) }

    override suspend fun saveLogin(address: String, username: String, password: String) =
        change { it.saveLogin(address, username, password) }

    override suspend fun signOut() = change { it.signOut() }

    override suspend fun testConnection() = askServer { it.testConnection() }

    override suspend fun syncNow() = askServer { it.syncNow() }

    override suspend fun signInReadest() = tell { it.signInReadest() }

    override suspend fun cancelReadestSignIn() = tell { it.cancelReadestSignIn() }

    override suspend fun signOutReadest() = tell { sync ->
        sync.signOutReadest()
        // The step is SigningOut by now, or the worker was faster than this
        // call. Publishing it keeps a caller waiting for the answer from
        // missing the change when separate wakes coalesce into one drain.
        publish(sync)
    }

    override suspend fun forgetReadest() = tell { it.forgetReadest() }

    override suspend fun returned() = tell { it.returned() }

    /** Makes the object and publishes the saved setup; on the dispatcher. */
    fun start() {
        try {
            publish(open() ?: return)
        } catch (e: MobileException) {
            VersoLog.e("ProgressSync", "starting failed: $e")
        }
    }

    /** Publishes what changed; on the dispatcher. */
    fun drain() {
        val sync = handle ?: return
        try {
            drain(sync)
        } catch (t: Throwable) {
            VersoLog.e("ProgressSync", "drain failed: $t")
            // The answers taken with it are lost.
            close()
        }
    }

    private fun drain(sync: RustProgressSync) {
        val events = sync.drain()
        if (events.isEmpty()) return
        // Before the answers, so a caller finds its change in [setup].
        if (RustSyncEvent.WorkerGone !in events) publish(sync)
        for (event in events) {
            when (event) {
                is RustSyncEvent.Changed -> changes.remove(event.requestId)?.invoke(event.result.toModel())
                is RustSyncEvent.Answered ->
                    questions.remove(event.requestId)?.invoke(SyncAnswer(event.problem?.toModel()))
                is RustSyncEvent.Updated -> Unit
                is RustSyncEvent.WorkerGone -> close()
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
        val waiting = changes.values.map { { it(null) } } + questions.values.map { { it(null) } }
        changes.clear()
        questions.clear()
        // Before the answers, so a caller they wake finds the settled step.
        statusFlow.value = statusFlow.value.let { it.copy(readest = it.readest.interrupted()) }
        waiting.forEach { it() }
    }

    private fun open(): RustProgressSync? = handle ?: app()?.sync()?.also { handle = it }

    private fun publish(sync: RustProgressSync) = use(sync) {
        setupFlow.value = it.setup().toModel()
        statusFlow.value = it.status().toModel()
        offersFlow.value = it.offers().map { offer -> offer.toModel() }
    }

    /** Calls [block], and drops an object that a panic closed: its requests never answer. */
    private fun <T> use(sync: RustProgressSync, block: (RustProgressSync) -> T): T = try {
        block(sync)
    } catch (e: MobileException) {
        if (e is MobileException.Panicked || e is MobileException.Closed || e is MobileException.WorkerGone) close()
        throw e
    }

    private suspend fun change(send: (RustProgressSync) -> ULong): SyncChange =
        request(changes, send) ?: SyncChange.NotSaved

    private suspend fun question(send: (RustProgressSync) -> ULong): SyncAnswer =
        request(questions, send) ?: SyncAnswer(SyncProblem.Storage)

    /** [question] for a request that reaches the saved server. */
    private suspend fun askServer(send: (RustProgressSync) -> ULong): SyncAnswer {
        val allowed = localNetwork.ensure(setupFlow.value?.address)
        val answer = question(send)
        return if (!allowed && answer.problem == SyncProblem.Unreachable) {
            SyncAnswer(SyncProblem.LocalNetworkDenied)
        } else {
            answer
        }
    }

    private suspend fun tell(send: (RustProgressSync) -> Unit) {
        suspendCancellableCoroutine { continuation ->
            post(continuation) { sync ->
                send(sync)
                continuation.give(Unit)
            }
        }
    }

    /** Null when it can't be asked. A caller that left loses only the answer. */
    private suspend fun <T> request(
        waiting: MutableMap<ULong, (T?) -> Unit>,
        send: (RustProgressSync) -> ULong,
    ): T? = suspendCancellableCoroutine { continuation ->
        post(continuation) { sync -> waiting[send(sync)] = { continuation.give(it) } }
    }

    /** Runs [block] with the object; a caller left waiting would hang its screen. */
    private fun <T> post(continuation: CancellableContinuation<T?>, block: (RustProgressSync) -> Unit) {
        val posted = dispatcher.post {
            if (continuation.isActive) {
                try {
                    val sync = open()
                    if (sync == null) continuation.give(null) else use(sync, block)
                } catch (t: Throwable) {
                    VersoLog.e("ProgressSync", "bridge call failed: $t")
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

private fun SyncServer.toRust() = when (this) {
    SyncServer.BookOrbit -> RustSyncServer.BOOK_ORBIT
    SyncServer.KoReader -> RustSyncServer.KO_READER
    SyncServer.CrossPoint -> RustSyncServer.CROSS_POINT
    SyncServer.Readest -> RustSyncServer.READEST
    SyncServer.Other -> RustSyncServer.OTHER
}

private fun RustSyncServer.toModel() = when (this) {
    RustSyncServer.BOOK_ORBIT -> SyncServer.BookOrbit
    RustSyncServer.KO_READER -> SyncServer.KoReader
    RustSyncServer.CROSS_POINT -> SyncServer.CrossPoint
    RustSyncServer.READEST -> SyncServer.Readest
    RustSyncServer.OTHER -> SyncServer.Other
}

private fun SyncMatching.toRust() = when (this) {
    SyncMatching.Contents -> RustSyncMatching.CONTENTS
    SyncMatching.FileName -> RustSyncMatching.FILE_NAME
}

private fun RustSyncSetup.toModel() = SyncSetup(
    on = on,
    turnedOff = turnedOff,
    server = server.toModel(),
    address = address,
    username = username,
    matching = when (matching) {
        RustSyncMatching.CONTENTS -> SyncMatching.Contents
        RustSyncMatching.FILE_NAME -> SyncMatching.FileName
    },
    sendDetails = sendDetails,
    sendHighlights = sendHighlights,
    canMove = canMove,
)

private fun RustSyncStatus.toModel() = SyncStatus(
    lastAt = last?.at?.toLong(),
    lastProblem = last?.problem?.toModel(),
    loginRejected = loginRejected,
    highlightsUnsupported = highlightsUnsupported,
    readest = readest.toModel(),
)

private fun RustSyncOffer.toModel() = SyncOffer(
    bookId = bookId,
    progress = progress,
    device = device,
    leftAt = leftAt.toLong(),
    newest = newest,
)

/**
 * The step once the object that worked on it is gone: nothing would ever end a
 * running one. A cut off sign-out never reads as signed out, as the login may
 * still be stored.
 */
private fun ReadestSignIn.interrupted(): ReadestSignIn = when (this) {
    ReadestSignIn.Asking, is ReadestSignIn.Code -> ReadestSignIn.Failed(SyncProblem.Storage)
    ReadestSignIn.SigningOut -> ReadestSignIn.SignOutFailed(SyncProblem.Storage)
    ReadestSignIn.SignedOut,
    ReadestSignIn.SignedIn,
    is ReadestSignIn.Failed,
    is ReadestSignIn.SignOutFailed,
    -> this
}

private fun RustSyncSignIn.toModel(): ReadestSignIn = when (this) {
    RustSyncSignIn.SignedOut -> ReadestSignIn.SignedOut
    RustSyncSignIn.Asking -> ReadestSignIn.Asking
    is RustSyncSignIn.Code -> ReadestSignIn.Code(code, link, expiresAt.toLong())
    RustSyncSignIn.SignedIn -> ReadestSignIn.SignedIn
    is RustSyncSignIn.Failed -> ReadestSignIn.Failed(problem.toModel())
    RustSyncSignIn.SigningOut -> ReadestSignIn.SigningOut
    is RustSyncSignIn.SignOutFailed -> ReadestSignIn.SignOutFailed(problem.toModel())
}

private fun RustSyncProblem.toModel(): SyncProblem = when (this) {
    RustSyncProblem.LoginRejected -> SyncProblem.LoginRejected
    RustSyncProblem.Refused -> SyncProblem.Refused
    is RustSyncProblem.Busy -> SyncProblem.Busy(retryAfter?.toLong())
    is RustSyncProblem.ServerStatus -> SyncProblem.ServerStatus(code.toInt())
    RustSyncProblem.Offline -> SyncProblem.Offline
    RustSyncProblem.Unreachable -> SyncProblem.Unreachable
    RustSyncProblem.Unreadable -> SyncProblem.Unreadable
    RustSyncProblem.NotSyncServer -> SyncProblem.NotSyncServer
    RustSyncProblem.NotKept -> SyncProblem.NotKept
    RustSyncProblem.NewerElsewhere -> SyncProblem.NewerElsewhere
    RustSyncProblem.Off -> SyncProblem.Off
    RustSyncProblem.NoLogin -> SyncProblem.NoLogin
    RustSyncProblem.Storage -> SyncProblem.Storage
    RustSyncProblem.Expired -> SyncProblem.Expired
}

private fun RustSyncChange.toModel() = when (this) {
    RustSyncChange.SAVED -> SyncChange.Saved
    RustSyncChange.NOT_SAVED -> SyncChange.NotSaved
    RustSyncChange.NO_ADDRESS -> SyncChange.NoAddress
    RustSyncChange.ADDRESS_SPACES -> SyncChange.AddressSpaces
    RustSyncChange.ADDRESS_SCHEME -> SyncChange.AddressScheme
    RustSyncChange.ADDRESS_HAS_LOGIN -> SyncChange.AddressHasLogin
    RustSyncChange.NO_LOGIN -> SyncChange.NoLogin
    RustSyncChange.BAD_LOGIN -> SyncChange.BadLogin
}
