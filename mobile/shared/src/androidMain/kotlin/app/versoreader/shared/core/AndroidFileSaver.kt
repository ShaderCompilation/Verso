package app.versoreader.shared.core

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.result.contract.ActivityResultContract
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext

/** One file the create-document picker is asked for. */
data class SaveRequest(val name: String, val mimeType: String)

/** Sends ACTION_CREATE_DOCUMENT and returns the chosen file's URI, or null when cancelled. */
class CreateDocument : ActivityResultContract<SaveRequest, Uri?>() {
    override fun createIntent(context: Context, input: SaveRequest): Intent =
        Intent(Intent.ACTION_CREATE_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType(input.mimeType)
            .putExtra(Intent.EXTRA_TITLE, input.name)

    override fun parseResult(resultCode: Int, intent: Intent?): Uri? =
        if (resultCode == Activity.RESULT_OK) intent?.data else null
}

/**
 * Android's [FileSaver]: the create-document picker (launched by the activity it is
 * attached to) and the write to the chosen file off the main thread.
 */
class AndroidFileSaver(context: Context) : FileSaver {
    private val context = context.applicationContext
    private var owner: Any? = null
    private var launcher: ((SaveRequest) -> Unit)? = null
    private var pending: CancellableContinuation<Uri?>? = null
    private val lost = Channel<Unit>(Channel.CONFLATED)
    override val lostSaves: Flow<Unit> = lost.receiveAsFlow()

    /** Whether the system picker hasn't answered yet. */
    val pickerOpen: Boolean get() = pending != null

    /** The activity registers its create-document launcher here before it is started. */
    fun attach(owner: Any, launch: (SaveRequest) -> Unit) {
        this.owner = owner
        launcher = launch
    }

    fun detach(owner: Any) {
        if (this.owner === owner) {
            this.owner = null
            launcher = null
        }
    }

    /**
     * The activity forwards the picker's result here; null is a cancelled pick. With no save
     * waiting (Android may stop the app while the picker is open) the chosen file gets nothing.
     */
    fun onResult(uri: Uri?) {
        val continuation = pending
        pending = null
        if (continuation != null && continuation.isActive) {
            continuation.resume(uri)
        } else if (uri != null) {
            VersoLog.w("FileSaver", "a file was chosen with no text left to save")
            lost.trySend(Unit)
        }
    }

    override suspend fun saveText(name: String, mimeType: String, text: String): SaveResult {
        val uri = pick(SaveRequest(name, mimeType)) ?: return SaveResult.Cancelled
        return withContext(Dispatchers.IO) {
            try {
                // "wt" truncates a file the user chose to replace.
                val stream = context.contentResolver.openOutputStream(uri, "wt")
                if (stream == null) {
                    VersoLog.w("FileSaver", "no stream for $uri")
                    SaveResult.Failed
                } else {
                    stream.use { it.write(text.toByteArray()) }
                    SaveResult.Saved
                }
            } catch (e: Exception) {
                VersoLog.w("FileSaver", "writing $uri failed: $e")
                SaveResult.Failed
            }
        }
    }

    private suspend fun pick(request: SaveRequest): Uri? = suspendCancellableCoroutine { continuation ->
        if (!continuation.isActive) return@suspendCancellableCoroutine
        if (pending != null) {
            continuation.resume(null)
            return@suspendCancellableCoroutine
        }
        val launch = launcher
        if (launch == null) {
            continuation.resume(null)
            return@suspendCancellableCoroutine
        }
        pending = continuation
        continuation.invokeOnCancellation {
            if (pending === continuation) pending = null
        }
        try {
            launch(request)
        } catch (e: Exception) {
            VersoLog.e("FileSaver", "launching the picker failed: $e")
            if (pending === continuation) pending = null
            if (continuation.isActive) continuation.resume(null)
        }
    }
}