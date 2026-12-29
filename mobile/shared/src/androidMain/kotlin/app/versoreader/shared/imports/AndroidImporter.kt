package app.versoreader.shared.imports

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import app.versoreader.shared.core.AndroidBookSource
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.VersoLog
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.coroutines.resume
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext

/**
 * Android's [Importer]: the document picker (launched by the activity it is
 * attached to), incoming Open with/Share intents, and ContentResolver access
 * to each URI off the main thread with the right read grant.
 */
class AndroidImporter(context: Context) : Importer {
    private val context = context.applicationContext
    private val incomingChannel = Channel<List<ImportSource>>(Channel.UNLIMITED)
    private val noticesChannel = Channel<ImportNotice>(Channel.UNLIMITED)
    private val lateFolderChannel = Channel<FolderPick>(Channel.UNLIMITED)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override val incoming: Flow<List<ImportSource>> = incomingChannel.receiveAsFlow()
    override val notices: Flow<ImportNotice> = noticesChannel.receiveAsFlow()
    override val lateFolders: Flow<FolderPick> = lateFolderChannel.receiveAsFlow()

    private var pickerOwner: Any? = null
    private var pickerLauncher: (() -> Unit)? = null
    private var folderLauncher: (() -> Unit)? = null
    private var pendingPick: CancellableContinuation<List<ImportSource>>? = null
    private var pendingFolder: CancellableContinuation<Uri?>? = null

    /** Whether a system picker opened from here hasn't answered yet. */
    val pickerOpen: Boolean get() = pendingPick != null || pendingFolder != null

    /** The activity registers its picker launchers here before it is started. */
    fun attachPicker(owner: Any, launch: () -> Unit, launchFolder: () -> Unit = {}) {
        pickerOwner = owner
        pickerLauncher = launch
        folderLauncher = launchFolder
    }

    fun detachPicker(owner: Any) {
        if (pickerOwner === owner) {
            pickerOwner = null
            pickerLauncher = null
            folderLauncher = null
        }
    }

    /**
     * The activity forwards the picker's result here. With no import waiting
     * (the process died while the picker was open), the files go to
     * [incoming] so the pick still imports.
     */
    fun onPickerResult(uris: List<Uri>) {
        val continuation = pendingPick
        pendingPick = null
        if (uris.isEmpty()) {
            if (continuation != null && continuation.isActive) continuation.resume(emptyList())
            return
        }
        val sources = uris.map { uri ->
            AndroidImportSource(
                uri = uri,
                hintName = hintName(uri),
                mimeType = null,
                persistable = true,
                temporary = false,
                document = documentOf(uri),
            )
        }
        if (continuation != null && continuation.isActive) {
            continuation.resume(sources)
        } else {
            incomingChannel.trySend(sources)
        }
    }

    /**
     * The activity forwards the folder picker's result here. With no pick waiting
     * (the process died while the picker was open), a picked folder goes to
     * [lateFolders] so the pick still links.
     */
    fun onFolderResult(uri: Uri?) {
        val continuation = pendingFolder
        pendingFolder = null
        if (continuation != null && continuation.isActive) {
            continuation.resume(uri)
            return
        }
        if (uri == null) return
        scope.launch {
            try {
                folderPick(uri)?.let { lateFolderChannel.trySend(it) }
            } catch (e: Exception) {
                VersoLog.w("Import", "handling a late folder pick for $uri failed: $e")
            }
        }
    }

    override suspend fun releaseFolder(folder: LinkedFolder) {
        withContext(Dispatchers.IO) {
            AndroidBookSource(context.contentResolver).releaseTree(Uri.parse(folder.uri))
        }
    }

    /**
     * The activity forwards onCreate's first intent and onNewIntent here. An
     * intent relaunched from Recents was already imported, and only content
     * URIs are opened: a file:// URI would be read with Verso's own
     * permissions, so another app could make it import Verso's private files.
     */
    fun onIntent(intent: Intent?) {
        if (intent == null) return
        if ((intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return
        val uris = when (intent.action) {
            Intent.ACTION_VIEW -> listOfNotNull(intent.data ?: clipUris(intent).firstOrNull())
            Intent.ACTION_SEND -> listOfNotNull(streamUri(intent) ?: clipUris(intent).firstOrNull())
            Intent.ACTION_SEND_MULTIPLE -> (streamUris(intent) + clipUris(intent)).distinct()
            else -> emptyList()
        }
        val sources = uris
            .filter { it.scheme == ContentResolver.SCHEME_CONTENT }
            .map { sourceFor(intent, it) }
        when {
            sources.isNotEmpty() -> incomingChannel.trySend(sources)
            intent.action == Intent.ACTION_SEND || intent.action == Intent.ACTION_SEND_MULTIPLE ->
                noticesChannel.trySend(ImportNotice.NothingShared)
        }
    }

    override suspend fun pickBooks(): List<ImportSource> = suspendCancellableCoroutine { continuation ->
        if (!continuation.isActive) return@suspendCancellableCoroutine
        if (pendingPick != null) {
            continuation.resume(emptyList())
            return@suspendCancellableCoroutine
        }
        val launch = pickerLauncher
        if (launch == null) {
            continuation.resume(emptyList())
            return@suspendCancellableCoroutine
        }
        pendingPick = continuation
        continuation.invokeOnCancellation {
            if (pendingPick === continuation) pendingPick = null
        }
        try {
            launch()
        } catch (e: Exception) {
            VersoLog.e("Import", "launching the picker failed: $e")
            if (pendingPick === continuation) pendingPick = null
            if (continuation.isActive) continuation.resume(emptyList())
        }
    }

    override suspend fun pickFolder(): FolderPick? {
        val uri = pickTree() ?: return null
        // Taking the grant and asking the folder's name both call out of the app.
        return withContext(Dispatchers.IO) { folderPick(uri) }
    }

    private suspend fun pickTree(): Uri? = suspendCancellableCoroutine { continuation ->
        if (!continuation.isActive) return@suspendCancellableCoroutine
        if (pendingFolder != null) {
            continuation.resume(null)
            return@suspendCancellableCoroutine
        }
        val launch = folderLauncher
        if (launch == null) {
            continuation.resume(null)
            return@suspendCancellableCoroutine
        }
        pendingFolder = continuation
        continuation.invokeOnCancellation {
            if (pendingFolder === continuation) pendingFolder = null
        }
        try {
            launch()
        } catch (e: Exception) {
            VersoLog.e("Import", "launching the folder picker failed: $e")
            if (pendingFolder === continuation) pendingFolder = null
            if (continuation.isActive) continuation.resume(null)
        }
    }

    private fun folderPick(uri: Uri): FolderPick? {
        val label = treeLabel(uri)
        return try {
            FolderPick.Linked(AndroidBookSource(context.contentResolver).persist(uri, label))
        } catch (e: SecurityException) {
            VersoLog.w("Import", "no persistable read grant for $uri: $e")
            FolderPick.Temporary(label)
        } catch (e: Exception) {
            VersoLog.e("Import", "using folder $uri failed: $e")
            null
        }
    }

    private fun treeLabel(uri: Uri): String {
        val documentId = try {
            DocumentsContract.getTreeDocumentId(uri)
        } catch (_: Exception) {
            null
        }
        if (documentId != null) {
            try {
                queryDisplayName(
                    context.contentResolver,
                    DocumentsContract.buildDocumentUriUsingTree(uri, documentId),
                )?.let { return it }
            } catch (_: Exception) {
            }
        }
        return uri.lastPathSegment
            ?.substringAfterLast(':')
            ?.substringAfterLast('/')
            ?.takeIf { it.isNotBlank() }
            ?: uri.toString()
    }

    override suspend fun open(source: ImportSource): OpenedImport? {
        val android = source as? AndroidImportSource ?: return null
        var detachedFd = -1
        try {
            return withContext(Dispatchers.IO) {
                val resolver = context.contentResolver
                val uri = android.uri
                if (android.persistable) {
                    try {
                        resolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        android.tookPersistable.set(true)
                    } catch (e: SecurityException) {
                        VersoLog.w("Import", "no persistable read grant for $uri: $e")
                    } catch (e: Exception) {
                        VersoLog.w("Import", "taking persistable grant for $uri failed: $e")
                    }
                }
                val displayName = queryDisplayName(resolver, uri) ?: android.displayName
                val mimeType = try {
                    resolver.getType(uri)
                } catch (e: Exception) {
                    VersoLog.w("Import", "reading MIME type for $uri failed: $e")
                    null
                } ?: android.mimeType
                val descriptor = try {
                    resolver.openFileDescriptor(uri, "r")
                } catch (e: Exception) {
                    VersoLog.e("Import", "opening $uri failed: $e")
                    null
                }
                if (descriptor == null) {
                    VersoLog.e("Import", "no descriptor for $uri")
                    return@withContext null
                }
                val fd = try {
                    descriptor.detachFd()
                } catch (e: Exception) {
                    try {
                        descriptor.close()
                    } catch (_: Exception) {
                    }
                    VersoLog.e("Import", "detaching descriptor for $uri failed: $e")
                    return@withContext null
                }
                if (fd < 0) {
                    VersoLog.e("Import", "invalid descriptor for $uri")
                    return@withContext null
                }
                detachedFd = fd
                ensureActive()
                OpenedImport(fd = fd, displayName = displayName, mimeType = mimeType)
            }
        } catch (e: CancellationException) {
            if (detachedFd >= 0) closeFd(detachedFd)
            throw e
        }
    }

    private fun closeFd(fd: Int) {
        try {
            ParcelFileDescriptor.adoptFd(fd).close()
        } catch (e: Exception) {
            VersoLog.w("Import", "closing descriptor $fd failed: $e")
        }
    }

    override fun release(source: ImportSource) {
        val android = source as? AndroidImportSource ?: return
        if (!android.tookPersistable.compareAndSet(true, false)) return
        try {
            context.contentResolver.releasePersistableUriPermission(
                android.uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION,
            )
        } catch (e: Exception) {
            VersoLog.w("Import", "releasing URI grant for ${android.uri} failed: $e")
        }
    }

    private fun sourceFor(intent: Intent, uri: Uri): AndroidImportSource {
        val flags = intent.flags
        val persistable =
            (flags and Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION) != 0 &&
                (flags and Intent.FLAG_GRANT_READ_URI_PERMISSION) != 0
        val mimeType = intent.type?.takeIf { it.isNotBlank() && it != "*/*" }
        return AndroidImportSource(
            uri = uri,
            hintName = hintName(uri),
            mimeType = mimeType,
            persistable = persistable,
            temporary = !persistable,
            document = documentOf(uri),
        )
    }

    private fun documentOf(uri: Uri): ImportDocument? = try {
        val id = DocumentsContract.getDocumentId(uri)
        val authority = uri.authority
        if (authority.isNullOrBlank() || id.isBlank()) null else ImportDocument(authority, id)
    } catch (_: Exception) {
        null
    }

    private fun hintName(uri: Uri): String =
        uri.lastPathSegment?.substringAfterLast('/')?.takeIf { it.isNotBlank() } ?: uri.toString()

    private fun queryDisplayName(resolver: ContentResolver, uri: Uri): String? =
        try {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (!cursor.moveToFirst()) return@use null
                val column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (column < 0) null else cursor.getString(column)?.takeIf { it.isNotBlank() }
            }
        } catch (e: Exception) {
            VersoLog.w("Import", "reading display name for $uri failed: $e")
            null
        }

    private fun streamUri(intent: Intent): Uri? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(Intent.EXTRA_STREAM)
        }

    private fun streamUris(intent: Intent): List<Uri> =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
        }

    private fun clipUris(intent: Intent): List<Uri> {
        val clip = intent.clipData ?: return emptyList()
        return (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
    }

    companion object {
        /** The formats the core reads, matching crates/verso-mobile/src/import.rs. */
        val MIME_TYPES: Array<String> = arrayOf(
            "application/epub+zip",
            "application/pdf",
            "application/x-fictionbook+xml",
            "application/fb2+xml",
            "text/fb2+xml",
            "application/x-fictionbook",
            "application/x-cbz",
            "application/vnd.comicbook+zip",
            "application/x-cbt",
            "application/vnd.comicbook+tar",
            "text/markdown",
            "text/x-markdown",
            "text/plain",
            "audio/x-m4b",
            "audio/m4b",
            "audio/mp4",
            "audio/x-m4a",
            "audio/m4a",
            "audio/mpeg",
            "audio/mp3",
            "audio/ogg",
            "audio/x-ogg",
            "application/ogg",
            "audio/opus",
            "audio/flac",
            "audio/x-flac",
        )
    }
}

private class AndroidImportSource(
    val uri: Uri,
    private val hintName: String,
    override val mimeType: String?,
    val persistable: Boolean,
    override val temporary: Boolean = false,
    override val document: ImportDocument? = null,
) : ImportSource {
    override val displayName: String get() = hintName
    val tookPersistable = AtomicBoolean(false)
}
