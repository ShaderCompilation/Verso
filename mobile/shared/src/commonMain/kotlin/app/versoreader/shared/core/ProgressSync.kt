package app.versoreader.shared.core

import kotlinx.coroutines.flow.StateFlow

enum class SyncServer { BookOrbit, KoReader, CrossPoint, Readest, Other }

/** How the same book is found on the other devices. */
enum class SyncMatching { Contents, FileName }

/** The saved setup, without the login's secrets. */
data class SyncSetup(
    val on: Boolean = false,
    /** Off because the reader turned it off, not because it never was on. */
    val turnedOff: Boolean = false,
    val server: SyncServer = SyncServer.BookOrbit,
    /** The typed address; null for a server that has its own. */
    val address: String? = "",
    /** The account signed in to [server]; null when signed out. */
    val username: String? = null,
    val matching: SyncMatching = SyncMatching.Contents,
    /** Null: [server] takes no book details. */
    val sendDetails: Boolean? = null,
    /** Null: [server] takes no highlights. */
    val sendHighlights: Boolean? = null,
    /** [server] says which position is newer. With any other the app can only ask. */
    val canMove: Boolean = true,
)

sealed interface SyncProblem {
    /** Wrong username or password, or a revoked key. */
    data object LoginRejected : SyncProblem
    data object Refused : SyncProblem

    /** The server asked to wait, [retryAfter] seconds if it said. */
    data class Busy(val retryAfter: Long?) : SyncProblem
    data class ServerStatus(val code: Int) : SyncProblem

    /** The phone has no network: nothing is wrong with the setup. */
    data object Offline : SyncProblem
    data object Unreachable : SyncProblem
    data object Unreadable : SyncProblem

    /** The address answers, but not as a sync server. */
    data object NotSyncServer : SyncProblem

    /** The server took a position and didn't keep it. */
    data object NotKept : SyncProblem

    /** It worked, and another device's newer position waits to be answered. */
    data object NewerElsewhere : SyncProblem
    data object Off : SyncProblem
    data object NoLogin : SyncProblem

    /** The phone couldn't read or save its own files, or sync isn't running. */
    data object Storage : SyncProblem

    /** A sign-in code ran out. */
    data object Expired : SyncProblem
}

/** How a request to the server ended; without a [problem] it worked. */
data class SyncAnswer(val problem: SyncProblem?)

/** Signing in to Readest, and out. */
sealed interface ReadestSignIn {
    data object SignedOut : ReadestSignIn
    data object Asking : ReadestSignIn

    /** [code] waits to be confirmed at [link] until [expiresAt] (Unix seconds). */
    data class Code(val code: String, val link: String, val expiresAt: Long) : ReadestSignIn
    data object SignedIn : ReadestSignIn
    data class Failed(val problem: SyncProblem) : ReadestSignIn
    data object SigningOut : ReadestSignIn

    /** Still signed in. */
    data class SignOutFailed(val problem: SyncProblem) : ReadestSignIn
}

data class SyncStatus(
    /** When the last request with this login ended (Unix seconds), since the app started. */
    val lastAt: Long? = null,
    val lastProblem: SyncProblem? = null,
    /** The server refused the login while sync is on. Being offline never sets it. */
    val loginRejected: Boolean = false,
    /** The server turned out to take no highlights. */
    val highlightsUnsupported: Boolean = false,
    val readest: ReadestSignIn = ReadestSignIn.SignedOut,
)

/** Another device's newer position in a book. */
data class SyncOffer(
    val bookId: String,
    /** Of the whole book, 0 to 1. */
    val progress: Double?,
    /** May be empty. */
    val device: String,
    /** Unix seconds by the server's clock, only for showing; 0 when it gave no time. */
    val leftAt: Long,
    /** Certainly left after everything read here: only then may the app move by itself. */
    val newest: Boolean,
)

/** What became of a change to the setup. */
enum class SyncChange {
    Saved,

    /** Nothing changed. */
    NotSaved,
    NoAddress,
    AddressSpaces,
    AddressScheme,

    /** The address has a username or password in it. */
    AddressHasLogin,

    /** The username or password is missing. */
    NoLogin,
    BadLogin,
}

/**
 * Progress sync: its setup, its requests and what they found. The open book's own
 * checks and sends belong to its reader session.
 */
interface ProgressSync {
    /** Null until the saved logins were read, and while they can't be. */
    val setup: StateFlow<SyncSetup?>
    val status: StateFlow<SyncStatus>

    /**
     * Other devices' newer positions the reader hasn't answered, for this server and
     * account. They are kept on the phone, so they are there offline too.
     */
    val offers: StateFlow<List<SyncOffer>>

    suspend fun setOn(on: Boolean): SyncChange

    /** Another server is signed out until a login is saved for it. */
    suspend fun setServer(server: SyncServer): SyncChange

    suspend fun setMatching(matching: SyncMatching): SyncChange

    suspend fun setSendDetails(on: Boolean): SyncChange

    suspend fun setSendHighlights(on: Boolean): SyncChange

    /** Replaces the login, and the address for a server that has none of its own. Not for Readest. */
    suspend fun saveLogin(address: String, username: String, password: String): SyncChange

    /** Removes the typed login. Not for Readest. */
    suspend fun signOut(): SyncChange

    /** Checks the saved address and login, also with sync off. */
    suspend fun testConnection(): SyncAnswer

    /** Sends what is waiting and checks the books being read. */
    suspend fun syncNow(): SyncAnswer

    /** Asks for a code; [SyncStatus.readest] has the steps. */
    suspend fun signInReadest()

    suspend fun cancelReadestSignIn()

    /** Revokes the login at Readest, then forgets it. */
    suspend fun signOutReadest()

    /** Forgets the login without asking Readest. */
    suspend fun forgetReadest()

    /**
     * The app came back to the front: checks the books being read, at most once a
     * minute, and sends what waits. A start, a new login and a reconnect do it unasked.
     */
    suspend fun returned()
}
