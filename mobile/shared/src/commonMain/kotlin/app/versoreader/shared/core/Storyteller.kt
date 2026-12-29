package app.versoreader.shared.core

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow

/** The editions a Storyteller server keeps for one book. */
enum class StorytellerEdition { Ebook, Audiobook, Readaloud }

/** Why a Storyteller request, download or sync failed. */
sealed interface StorytellerProblem {
    data object NoAddress : StorytellerProblem
    data object AddressSpaces : StorytellerProblem
    data object AddressScheme : StorytellerProblem
    data object AddressHasLogin : StorytellerProblem
    data object AddressInvalid : StorytellerProblem
    data object BadLogin : StorytellerProblem
    data object SignedOut : StorytellerProblem
    data object LoginRejected : StorytellerProblem

    /** The server has no browser sign-in: it is too old, or no Storyteller. */
    data object NoBrowserSignIn : StorytellerProblem
    data object SignInDenied : StorytellerProblem
    data object SignInExpired : StorytellerProblem

    /** The account or token may not list books. */
    data object NotAllowed : StorytellerProblem

    /** The account or token may not sync positions. */
    data object SyncNotAllowed : StorytellerProblem
    data object SyncOff : StorytellerProblem
    data class Busy(val retryAfter: Long?) : StorytellerProblem
    data object Offline : StorytellerProblem
    data object Unreachable : StorytellerProblem

    /** Unreachable, and Android hasn't let the app onto the local network. */
    data object LocalNetworkDenied : StorytellerProblem
    data object NotSecure : StorytellerProblem
    data object Redirected : StorytellerProblem
    data object NotStoryteller : StorytellerProblem
    data object NotFound : StorytellerProblem
    data class ServerStatus(val code: Int) : StorytellerProblem
    data object TooLarge : StorytellerProblem
    data object NoSpace : StorytellerProblem
    data object BadFile : StorytellerProblem
    data object Unsupported : StorytellerProblem
    data object Storage : StorytellerProblem
    data object Cancelled : StorytellerProblem
}

/** The saved Storyteller setup, without the token. */
data class StorytellerSetup(
    val address: String = "",
    val signedIn: Boolean = false,
    val serverId: String? = null,
    val syncEnabled: Boolean = true,
)

/** Snapshot of Storyteller v2 position sync status. */
data class StorytellerSyncStatus(
    /** True after a 401 paused automatic sync until the user signs in again. */
    val authPaused: Boolean = false,
    /** Pending local positions waiting to be pushed. */
    val pendingCount: Int = 0,
    val lastProblem: StorytellerProblem? = null,
)

/** A remembered newer remote Storyteller position for a library book. */
data class StorytellerSyncOffer(
    val bookId: String,
    val bookUuid: String,
    /** Total progression across the book (`0.0..=1.0`), if known. */
    val progress: Double?,
    /** UTC Unix milliseconds. */
    val timestampMs: Long,
    val title: String?,
)

data class StorytellerSeries(
    val name: String,
    val position: Double? = null,
)

data class StorytellerFile(
    val size: Long? = null,
    val durationMs: Long? = null,
    val coverKey: String? = null,
)

data class StorytellerBook(
    val uuid: String,
    val title: String,
    val subtitle: String? = null,
    val description: String? = null,
    val language: String? = null,
    val authors: List<String> = emptyList(),
    val narrators: List<String> = emptyList(),
    val series: List<StorytellerSeries> = emptyList(),
    val ebook: StorytellerFile? = null,
    val audiobook: StorytellerFile? = null,
    val readaloud: StorytellerFile? = null,
)

data class StorytellerRequest(
    val bookUuid: String,
    val edition: StorytellerEdition,
    val title: String,
    val author: String,
    val size: Long? = null,
)

sealed interface StorytellerStep {
    data object Queued : StorytellerStep
    data object Preparing : StorytellerStep
    data class Downloading(val done: Long, val total: Long?) : StorytellerStep
    data object Finishing : StorytellerStep
}

data class StorytellerDownload(
    val downloadId: Long,
    val bookUuid: String,
    val edition: StorytellerEdition,
    val step: StorytellerStep,
)

/** Outcome of a Storyteller auth, setting or manual sync request; null [problem] means success. */
data class StorytellerAnswer(val problem: StorytellerProblem?)

/** A sign-in to approve on the server's page at [link], which shows [code]. */
data class StorytellerBrowserSignIn(val link: String, val code: String, val intervalMs: Long)

sealed interface StorytellerBrowserStart {
    data class Started(val signIn: StorytellerBrowserSignIn) : StorytellerBrowserStart
    data class Failed(val problem: StorytellerProblem) : StorytellerBrowserStart
}

sealed interface StorytellerBrowserStep {
    /** Not approved yet, or the server is out of reach for now. */
    data object Waiting : StorytellerBrowserStep
    data object SignedIn : StorytellerBrowserStep
    data class Failed(val problem: StorytellerProblem) : StorytellerBrowserStep
}

sealed interface StorytellerCatalogResult {
    data class Books(val books: List<StorytellerBook>) : StorytellerCatalogResult
    data class Failed(val problem: StorytellerProblem) : StorytellerCatalogResult
}

sealed interface StorytellerCoverResult {
    data class Image(val bytes: ByteArray) : StorytellerCoverResult {
        override fun equals(other: Any?): Boolean = other is Image && bytes.contentEquals(other.bytes)
        override fun hashCode(): Int = bytes.contentHashCode()
    }

    data class Failed(val problem: StorytellerProblem) : StorytellerCoverResult
}

sealed interface StorytellerDownloadEvent {
    data class Downloaded(val downloadId: Long, val bookId: String?) : StorytellerDownloadEvent
    data class Failed(val downloadId: Long, val problem: StorytellerProblem) : StorytellerDownloadEvent
}

/**
 * Storyteller v2 server integration: auth, catalog, covers, downloads, and
 * bidirectional reading/listening position sync.
 */
interface Storyteller {
    /** Null until the saved credentials were read. */
    val setup: StateFlow<StorytellerSetup?>
    val syncStatus: StateFlow<StorytellerSyncStatus>
    val syncOffers: StateFlow<List<StorytellerSyncOffer>>
    val downloads: StateFlow<List<StorytellerDownload>>
    val downloadEvents: Flow<StorytellerDownloadEvent>

    suspend fun signIn(address: String, username: String, password: String): StorytellerAnswer
    suspend fun signInWithToken(address: String, token: String): StorytellerAnswer

    /** Starts a sign-in on the server's own page, in place of one that waits. */
    suspend fun startBrowserSignIn(address: String): StorytellerBrowserStart

    /** Asks once whether it was approved, and saves the login then. Wait its interval between two. */
    suspend fun checkBrowserSignIn(): StorytellerBrowserStep
    suspend fun cancelBrowserSignIn()
    suspend fun signOut(): StorytellerAnswer
    suspend fun testConnection(): StorytellerAnswer
    suspend fun setSyncEnabled(enabled: Boolean): StorytellerAnswer

    /** Flushes pending pushes and pulls the open Storyteller book if any. */
    suspend fun syncNow(): StorytellerAnswer

    /** The app returned to the foreground: flushes pending Storyteller pushes. */
    suspend fun returned()

    suspend fun fetchCatalog(): StorytellerCatalogResult
    suspend fun fetchCover(bookUuid: String, audiobook: Boolean, size: Int): StorytellerCoverResult

    /** Starts a download; returns its id, or null if that edition is already queued. */
    suspend fun download(request: StorytellerRequest): Long?
    suspend fun cancelDownload(downloadId: Long)
}
