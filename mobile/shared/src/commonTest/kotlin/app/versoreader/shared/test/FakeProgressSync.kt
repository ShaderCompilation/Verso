package app.versoreader.shared.test

import app.versoreader.shared.core.ProgressSync
import app.versoreader.shared.core.ReadestSignIn
import app.versoreader.shared.core.SyncAnswer
import app.versoreader.shared.core.SyncChange
import app.versoreader.shared.core.SyncMatching
import app.versoreader.shared.core.SyncOffer
import app.versoreader.shared.core.SyncServer
import app.versoreader.shared.core.SyncSetup
import app.versoreader.shared.core.SyncStatus
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update

/** Applies changes to [setup] while [result] is Saved, and records every call by name. */
class FakeProgressSync : ProgressSync {
    override val setup = MutableStateFlow<SyncSetup?>(SyncSetup())
    override val status = MutableStateFlow(SyncStatus())
    override val offers = MutableStateFlow<List<SyncOffer>>(emptyList())

    val calls = mutableListOf<String>()
    var result = SyncChange.Saved
    var answer = SyncAnswer(null)

    /** When set, [setServer] waits for it before applying: a change still on its way. */
    var serverGate: CompletableDeferred<Unit>? = null

    /** When set, [testConnection] waits for it before answering. */
    var testGate: CompletableDeferred<Unit>? = null

    /** Off: the worker never takes a Readest sign-out. */
    var takesSignOut = true

    private fun change(call: String, edit: (SyncSetup) -> SyncSetup): SyncChange {
        calls += call
        if (result == SyncChange.Saved) setup.update { it?.let(edit) }
        return result
    }

    override suspend fun setOn(on: Boolean) = change("setOn $on") { it.copy(on = on, turnedOff = !on) }

    override suspend fun setServer(server: SyncServer): SyncChange {
        calls += "setServer $server"
        serverGate?.await()
        if (result != SyncChange.Saved) return result
        setup.update { it?.copy(server = server, username = null) }
        return result
    }

    override suspend fun setMatching(matching: SyncMatching) =
        change("setMatching $matching") { it.copy(matching = matching) }

    override suspend fun setSendDetails(on: Boolean) = change("setSendDetails $on") { it.copy(sendDetails = on) }

    override suspend fun setSendHighlights(on: Boolean) =
        change("setSendHighlights $on") { it.copy(sendHighlights = on) }

    override suspend fun saveLogin(address: String, username: String, password: String) =
        change("saveLogin $address $username") {
            it.copy(address = it.address?.let { address }, username = username)
        }

    override suspend fun signOut() = change("signOut") { it.copy(username = null) }

    override suspend fun testConnection(): SyncAnswer {
        calls += "testConnection"
        testGate?.await()
        return answer
    }

    override suspend fun syncNow() = answer.also { calls += "syncNow" }

    override suspend fun signInReadest() {
        calls += "signInReadest"
    }

    override suspend fun cancelReadestSignIn() {
        calls += "cancelReadestSignIn"
    }

    override suspend fun signOutReadest() {
        calls += "signOutReadest"
        // The worker shows SigningOut as it takes the job; the answer follows
        // through [status], as the real one's does.
        if (takesSignOut) status.update { it.copy(readest = ReadestSignIn.SigningOut) }
    }

    override suspend fun forgetReadest() {
        calls += "forgetReadest"
    }

    override suspend fun returned() {
        calls += "returned"
    }
}
