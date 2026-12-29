package app.versoreader.shared.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.ReadestSignIn
import app.versoreader.shared.core.SyncChange
import app.versoreader.shared.core.SyncMatching
import app.versoreader.shared.core.SyncProblem
import app.versoreader.shared.core.SyncServer
import app.versoreader.shared.core.SyncSetup
import app.versoreader.shared.core.VersoCore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** A one-shot message over Settings, shown as a notice and never kept. */
data class SyncNotice(val id: Long, val message: SettingText)

/** The field a problem names, for the focus hint. */
internal fun SyncProblem.field(): SyncField? = when (this) {
    SyncProblem.LoginRejected, SyncProblem.Refused -> SyncField.Password
    SyncProblem.NoLogin -> SyncField.Username
    else -> null
}

/**
 * Owns the Sync and Server pages' live state: the saved setup and status from
 * the core, the fields being typed, the last test and the Readest sign-in.
 *
 * Changes run one after another on [changes], so a login save waits for a
 * server change still on its way. Requests take turns on [requests] and don't
 * hold up a change; a test whose server or fields changed meanwhile is dropped
 * ([attempt]). The password itself is never kept here: the Server page's field
 * holds it and passes it to [testConnection].
 */
class SyncSettingsViewModel(private val core: VersoCore) : ViewModel() {
    /** The Server page's typed address; null keeps the saved one. */
    private val _address = MutableStateFlow<String?>(null)

    /** The Server page's typed username; null keeps the saved one. */
    private val _username = MutableStateFlow<String?>(null)

    private val _tested = MutableStateFlow<SyncTestResult?>(null)
    private val _busy = MutableStateFlow(false)
    private val _readestSheet = MutableStateFlow(false)
    private val _notice = MutableStateFlow<SyncNotice?>(null)

    /** The field to focus after a failed test, with a token that changes per request. */
    private val _focus = MutableStateFlow<Pair<SyncField, Long>?>(null)
    val focus: StateFlow<Pair<SyncField, Long>?> = _focus.asStateFlow()

    /** A one-shot message over Settings, shown once and cleared. */
    val notice: StateFlow<SyncNotice?> = _notice.asStateFlow()

    private var noticeCounter = 0L
    private var focusCounter = 0L

    private val changes = Mutex()
    private val requests = Mutex()

    /** Changes with every test and with whatever makes one's result stale. */
    private var attempt = 0L

    /** What the Sync and Server pages draw. */
    val state: StateFlow<SyncPageData> = combine(
        core.sync.setup,
        core.sync.status,
        core.sync.offers,
        _address,
        _username,
    ) { setup, status, offers, address, username ->
        SyncPageData(setup = setup, status = status, offers = offers, address = address, username = username)
    }.combine(_tested) { data, tested -> data.copy(tested = tested) }
        .combine(_busy) { data, busy -> data.copy(busy = busy) }
        .combine(_readestSheet) { data, open -> data.copy(readestSheet = open) }
        .stateIn(viewModelScope, SharingStarted.Eagerly, SyncPageData())

    init {
        // A sign-in that was approved closes the sheet and checks the saved
        // login, which turns sync on the first time.
        viewModelScope.launch {
            core.sync.status.collect { status ->
                if (_readestSheet.value && status.readest is ReadestSignIn.SignedIn) {
                    _readestSheet.value = false
                    testConnection("")
                }
            }
        }
    }

    /** A row's switch; false when it isn't one of sync's. */
    fun onToggle(rowId: String, on: Boolean): Boolean {
        when (rowId) {
            SettingIds.SyncOn -> setOn(on)
            SettingIds.SyncDetails -> setSendDetails(on)
            SettingIds.SyncHighlights -> setSendHighlights(on)
            else -> return false
        }
        return true
    }

    /** A row's choice; false when it isn't one of sync's. */
    fun onChoice(rowId: String, value: String): Boolean {
        when (rowId) {
            SettingIds.SyncService -> syncServerFromValue(value)?.let(::setServer)
            SettingIds.SyncMatch -> syncMatchingFromValue(value)?.let(::setMatching)
            else -> return false
        }
        return true
    }

    /** A row's action; false when it isn't one of sync's. */
    fun onAction(rowId: String): Boolean {
        when (rowId) {
            SettingIds.SyncNow -> syncNow()
            SettingIds.SyncSignOut -> signOut()
            SettingIds.SyncReadestSignIn -> signInReadest()
            SettingIds.SyncReadestSignOut -> signOutReadest()
            SettingIds.SyncReadestForget -> forgetReadest()
            SettingIds.SyncReadestDismiss -> closeReadestSheet()
            else -> return false
        }
        return true
    }

    /** A field was typed in: the last result was about the old text. */
    fun fieldEdited(rowId: String, value: String) {
        when (rowId) {
            SettingIds.SyncAddress -> _address.value = value
            SettingIds.SyncUsername -> _username.value = value
        }
        forgetTest()
    }

    fun setOn(on: Boolean) = change { core.sync.setOn(on) }

    /** Another server: the typed login belongs to the one before it. */
    fun setServer(server: SyncServer) {
        _address.value = null
        _username.value = null
        forgetTest()
        val cancelSignIn = _readestSheet.value || core.sync.status.value.readest.isSignInActive()
        _readestSheet.value = false
        change {
            if (cancelSignIn) core.sync.cancelReadestSignIn()
            core.sync.setServer(server)
        }
    }

    fun setMatching(matching: SyncMatching) = change { core.sync.setMatching(matching) }

    fun setSendDetails(on: Boolean) = change { core.sync.setSendDetails(on) }

    fun setSendHighlights(on: Boolean) = change { core.sync.setSendHighlights(on) }

    /** Removes the typed login from this phone; the server and options stay. */
    fun signOut() {
        _address.value = null
        _username.value = null
        forgetTest()
        change {
            core.sync.signOut().also { if (it == SyncChange.Saved) notice(key("sync-signed-out")) }
        }
    }

    /**
     * Checks the server and login, saving a typed one first. [password] comes
     * from the field and is not kept. A successful test turns sync on, unless
     * the reader turned it off with the switch.
     */
    fun testConnection(password: String) {
        forgetTest()
        val current = attempt
        val address = _address.value
        val username = _username.value
        request { test(current, address, username, password) }
    }

    /** Sends what is waiting and checks the books being read. */
    fun syncNow() {
        if (_busy.value) return
        request {
            // After the changes made before it.
            val server = changes.withLock { core.sync.setup.value?.server }
            val problem = core.sync.syncNow().problem
            if (core.sync.setup.value?.server == server) {
                notice(problem?.let { syncProblemText(it, server) } ?: key("sync-now-synced"))
            }
        }
    }

    /** Opens the Readest sheet and asks Readest for a code. */
    fun signInReadest() {
        forgetTest()
        _readestSheet.value = true
        viewModelScope.launch {
            changes.withLock { core.sync.signInReadest() }
        }
    }

    /** The sheet was dismissed: stop waiting for approval. */
    fun closeReadestSheet() {
        if (!_readestSheet.value) return
        _readestSheet.value = false
        viewModelScope.launch {
            changes.withLock { core.sync.cancelReadestSignIn() }
        }
    }

    /** Revokes the Readest login, then forgets it. The worker answers through status. */
    fun signOutReadest() {
        if (_busy.value) return
        forgetTest()
        request {
            core.sync.signOutReadest()
            // SigningOut is the worker taking the job; its answer replaces
            // it. Waiting for the answer keeps the row disabled until it is
            // in, and tells a second failure from the first.
            val outcome = core.sync.status.first { it.readest !is ReadestSignIn.SigningOut }.readest
            notice(
                when (outcome) {
                    ReadestSignIn.SignedOut -> key("sync-readest-signed-out")
                    is ReadestSignIn.SignOutFailed -> syncProblemText(outcome.problem, SyncServer.Readest)
                    // The worker never took it: still signed in.
                    else -> syncProblemText(SyncProblem.Storage, SyncServer.Readest)
                },
            )
        }
    }

    /** Forgets the Readest login on this device only, after a failed sign-out. */
    fun forgetReadest() {
        if (_busy.value) return
        forgetTest()
        request { core.sync.forgetReadest() }
    }

    /** Clears a shown notice. */
    fun noticeShown(id: Long) {
        if (_notice.value?.id == id) _notice.value = null
    }

    /** A focus request was taken; the next one gets a fresh token. */
    fun focusShown(token: Long) {
        if (_focus.value?.second == token) _focus.value = null
    }

    private fun change(edit: suspend () -> SyncChange) {
        viewModelScope.launch {
            changes.withLock {
                if (edit() != SyncChange.Saved) notice(key("sync-not-saved"))
            }
        }
    }

    private fun request(work: suspend () -> Unit) {
        viewModelScope.launch {
            requests.withLock {
                _busy.value = true
                try {
                    work()
                } finally {
                    _busy.value = false
                }
            }
        }
    }

    /** What was tested, or is being tested, is no longer what the page shows. */
    private fun forgetTest() {
        attempt += 1
        _tested.value = null
        _focus.value = null
    }

    private suspend fun test(current: Long, address: String?, username: String?, password: String) {
        val setup = changes.withLock {
            if (current != attempt) return
            val setup = core.sync.setup.value ?: return
            // Readest's saved sign-in is its login; the other servers take a
            // typed address, username and password.
            if (setup.server != SyncServer.Readest && !saveTyped(current, setup, address, username, password)) return
            setup
        }
        if (current != attempt) return
        val problem = core.sync.testConnection().problem
        val turnedOn = problem == null && changes.withLock {
            val now = core.sync.setup.value
            current == attempt && now != null && !now.on && !now.turnedOff &&
                core.sync.setOn(true) == SyncChange.Saved
        }
        if (current != attempt) return
        val field = problem?.takeIf { setup.server != SyncServer.Readest }?.field()
        _tested.value = SyncTestResult(problem, setup.server, field)
        notice(
            when {
                problem != null -> syncProblemText(problem, setup.server)
                turnedOn -> key("sync-test-notice-on")
                else -> key("sync-test-notice")
            },
        )
        focus(field)
    }

    /** Saves a typed login; false when there is nothing to test, and the page says why. */
    private suspend fun saveTyped(
        current: Long,
        setup: SyncSetup,
        typedAddress: String?,
        typedUsername: String?,
        password: String,
    ): Boolean {
        val address = (typedAddress ?: setup.address.orEmpty()).trim()
        val username = (typedUsername ?: setup.username.orEmpty()).trim()
        fun failed(field: SyncField?, messageId: String): Boolean {
            if (current == attempt) {
                _tested.value = SyncTestResult(null, setup.server, field, key(messageId))
                focus(field)
            }
            return false
        }
        if (password.isEmpty()) {
            // Without a typed password the saved login can only be checked as
            // it is; a changed address or username needs it typed again.
            if (setup.hasLoginFor(typedAddress, typedUsername)) return true
            val saved = setup.username != null
            if (!saved && setup.server.hasAddress && address.isEmpty()) return failed(SyncField.Address, "sync-address-required")
            if (!saved && username.isEmpty()) return failed(SyncField.Username, "sync-username-required")
            return failed(SyncField.Password, "sync-password-required")
        }
        if (setup.server.hasAddress && address.isEmpty()) return failed(SyncField.Address, "sync-address-required")
        if (username.isEmpty()) return failed(SyncField.Username, "sync-username-required")
        return when (core.sync.saveLogin(address, username, password)) {
            SyncChange.Saved -> {
                // Text typed while it was being saved stays.
                if (_address.value == typedAddress) _address.value = null
                if (_username.value == typedUsername) _username.value = null
                true
            }
            SyncChange.NoAddress -> failed(SyncField.Address, "sync-address-required")
            SyncChange.AddressSpaces -> failed(SyncField.Address, "sync-address-spaces")
            SyncChange.AddressScheme -> failed(SyncField.Address, "sync-address-scheme")
            SyncChange.AddressHasLogin -> failed(SyncField.Address, "sync-address-login")
            SyncChange.NoLogin, SyncChange.BadLogin -> failed(SyncField.Username, "sync-username-required")
            // The phone couldn't save it; no field is at fault.
            SyncChange.NotSaved -> failed(null, "sync-not-saved")
        }
    }

    private fun focus(field: SyncField?) {
        if (field == null) return
        focusCounter += 1
        _focus.value = field to focusCounter
    }

    private fun notice(message: SettingText) {
        noticeCounter += 1
        _notice.value = SyncNotice(noticeCounter, message)
    }
}

private fun ReadestSignIn.isSignInActive(): Boolean = when (this) {
    ReadestSignIn.Asking, is ReadestSignIn.Code, is ReadestSignIn.Failed -> true
    ReadestSignIn.SignedOut,
    ReadestSignIn.SignedIn,
    ReadestSignIn.SigningOut,
    is ReadestSignIn.SignOutFailed,
    -> false
}
