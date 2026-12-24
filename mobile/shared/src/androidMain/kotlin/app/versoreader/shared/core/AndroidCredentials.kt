package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.Credentials as RustCredentials
import uniffi.verso_mobile.CredentialsEvent as RustCredentialsEvent
import uniffi.verso_mobile.DeepLKeyException
import uniffi.verso_mobile.DeepLTier as RustDeepLTier
import uniffi.verso_mobile.MobileException

/**
 * [Credentials] over the UniFFI object, which is only touched on the bridge dispatcher.
 * [AndroidVersoCore] starts, drains and closes it. [onLoaded] runs on the dispatcher each time the
 * saved logins were read.
 */
internal class AndroidCredentials(
    private val dispatcher: BridgeDispatcher,
    open: () -> RustCredentials?,
    nanos: () -> Long = System::nanoTime,
    private val onLoaded: () -> Unit,
) : Credentials {
    private val handle: BridgeObject<RustCredentials> = BridgeObject("credentials", open, nanos) { onLost() }

    /** Whether the saved logins were read, which sync waits for. */
    private var loaded = false

    /** They were lost before they were read, and nothing has opened them since. */
    private var reopen = false
    private val savedDeepLKey = MutableStateFlow<SavedDeepLKey?>(null)
    override val deepLKey: StateFlow<SavedDeepLKey?> = savedDeepLKey.asStateFlow()

    /**
     * The DeepL key changes that wait for their answer, by request id; on the dispatcher. Not
     * [Operations], which answers a refused call with null and would lose why the key was refused.
     */
    private val pending = mutableMapOf<Long, CancellableContinuation<DeepLKeyResult>>()

    override suspend fun setDeepLKey(key: String): DeepLKeyResult = change { it.setDeeplKey(key) }

    override suspend fun removeDeepLKey(): Boolean = change { it.removeDeeplKey() } == DeepLKeyResult.Saved

    private suspend fun change(call: (RustCredentials) -> ULong): DeepLKeyResult =
        suspendCancellableCoroutine { continuation ->
            val posted = dispatcher.post {
                if (!continuation.isActive) return@post
                var refused = DeepLKeyResult.Failed
                val request = try {
                    handle.use(call)?.toLong()
                } catch (e: DeepLKeyException) {
                    refused = e.toModel()
                    // It doesn't tell a panic, which the drain then finds.
                    if (e is DeepLKeyException.Unavailable) drain()
                    null
                } catch (e: Exception) {
                    VersoLog.e("VersoCore", "changing the DeepL key failed: $e")
                    null
                }
                if (request == null) {
                    if (continuation.isActive) continuation.resume(refused)
                } else {
                    pending[request] = continuation
                    continuation.invokeOnCancellation { dispatcher.post { pending.remove(request) } }
                }
            }
            if (!posted && continuation.isActive) continuation.resume(DeepLKeyResult.Failed)
        }

    /** Makes the object, which reads the saved logins; on the dispatcher, as all below. */
    fun start() {
        try {
            if (handle.use {} != null) reopen = false
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "open_credentials failed: $e")
            unreadable()
        }
    }

    /** Hands out the answers that are ready. */
    fun drain() {
        if (reopen) start()
        handle.drain({ it.drain() }, ::deliver)
    }

    private fun deliver(event: RustCredentialsEvent) {
        when (event) {
            is RustCredentialsEvent.Loaded -> {
                loaded = true
                savedDeepLKey.value = SavedDeepLKey(event.deepl?.toModel())
                onLoaded()
            }
            is RustCredentialsEvent.DeepL -> {
                savedDeepLKey.value = SavedDeepLKey(event.deepl?.toModel())
                pending.remove(event.requestId.toLong())?.let {
                    if (it.isActive) it.resume(if (event.saved) DeepLKeyResult.Saved else DeepLKeyResult.Failed)
                }
            }
            RustCredentialsEvent.WorkerGone -> handle.lose()
        }
    }

    private fun onLost() {
        unreadable()
        settle()
        // Only a DeepL change would open them again, and sync can't start without them. While the
        // object rests, a later drain does it.
        if (!loaded) {
            reopen = true
            start()
        }
    }

    /** There may be a key: says so, unless its plan is known. */
    private fun unreadable() {
        if (savedDeepLKey.value == null) savedDeepLKey.value = SavedDeepLKey(DeepLTier.Unknown)
    }

    /** Fails the changes that will never be answered. */
    fun settle() {
        pending.values.forEach { if (it.isActive) it.resume(DeepLKeyResult.Failed) }
        pending.clear()
    }

    /** Lets go of the object at the app's end, after [settle]. */
    fun close() {
        reopen = false
        handle.close()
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
