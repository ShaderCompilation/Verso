package app.versoreader.shared.settings

import app.versoreader.shared.core.ReadestSignIn
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.SyncAnswer
import app.versoreader.shared.core.SyncMatching
import app.versoreader.shared.core.SyncOffer
import app.versoreader.shared.core.SyncProblem
import app.versoreader.shared.core.SyncServer
import app.versoreader.shared.core.SyncSetup
import app.versoreader.shared.core.SyncStatus
import app.versoreader.shared.design.nowSeconds
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class SyncSettingsTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun setupFor(server: SyncServer, on: Boolean = true, username: String? = "reader"): SyncSetup {
        val takesMore = server == SyncServer.CrossPoint || server == SyncServer.Readest || server == SyncServer.Other
        return SyncSetup(
            on = on,
            server = server,
            address = if (server.hasAddress) "https://books.example" else null,
            username = username,
            matching = SyncMatching.Contents,
            sendDetails = if (takesMore) true else null,
            sendHighlights = if (takesMore) false else null,
            canMove = server == SyncServer.BookOrbit || server == SyncServer.KoReader,
        )
    }

    private fun rows(page: SettingsPage, sync: SyncPageData) =
        settingsPage(page, FakeVersoCore().settings.phoneSettings, sync = sync).rows

    @Test
    fun eachServerOffersOnlyTheChoicesItSupports() {
        for (server in SyncServer.entries) {
            val data = settingsPage(
                SettingsPage.SyncServer,
                FakeVersoCore().settings.phoneSettings,
                sync = SyncPageData(setup = setupFor(server)),
            )
            val ids = data.rows.map { it.id }
            val readest = server == SyncServer.Readest
            val takesMore = server == SyncServer.CrossPoint || readest || server == SyncServer.Other
            assertEquals(server.hasAddress, ids.contains(SettingIds.SyncAddress), "$server address")
            assertEquals(!readest, ids.contains(SettingIds.SyncUsername), "$server username")
            assertEquals(!readest, ids.contains(SettingIds.SyncPassword), "$server password")
            assertTrue(ids.contains(SettingIds.SyncMatch), "$server matching")
            assertFalse(ids.contains(SettingIds.SyncReadestSignIn), "$server is signed in")
            assertEquals(takesMore, ids.contains(SettingIds.SyncDetails), "$server details")
            assertEquals(takesMore, ids.contains(SettingIds.SyncHighlights), "$server highlights")
            val service = data.rows.filterIsInstance<SettingChoice>().single { it.id == SettingIds.SyncService }
            assertEquals(SyncServer.entries.map { it.settingValue() }, service.options.map { it.value })
            assertEquals(server.settingValue(), service.selected)
        }
    }

    @Test
    fun theSyncPageAlwaysHasTheServerRow() {
        assertEquals(
            listOf(SettingIds.SyncServerNote, SettingsPage.SyncServer.id),
            rows(SettingsPage.Sync, SyncPageData(setup = SyncSetup())).map { it.id },
        )
        val ready = rows(SettingsPage.Sync, SyncPageData(setup = setupFor(SyncServer.Other)))
        assertEquals(
            listOf(SettingIds.SyncOn, SettingsPage.SyncServer.id, SettingIds.SyncAuto, SettingIds.SyncNow),
            ready.map { it.id },
        )
        assertEquals(
            listOf(SettingIds.SyncOn, SettingsPage.SyncServer.id),
            rows(SettingsPage.Sync, SyncPageData(setup = setupFor(SyncServer.Other, on = false))).map { it.id },
        )
    }

    @Test
    fun theAutomaticMoveRowSaysWhatTheServerCanDo() {
        fun hint(server: SyncServer): String =
            (rows(SettingsPage.Sync, SyncPageData(setup = setupFor(server)))
                .filterIsInstance<SettingSwitch>()
                .single { it.id == SettingIds.SyncAuto }
                .hint as SettingText.Key).id
        assertEquals("sync-auto-hint", hint(SyncServer.BookOrbit))
        assertEquals("sync-auto-hint", hint(SyncServer.KoReader))
        // These can't say which position is newer, so the row must not
        // promise a move that would never happen.
        assertEquals("sync-auto-hint-asks", hint(SyncServer.CrossPoint))
        assertEquals("sync-auto-hint-asks", hint(SyncServer.Readest))
        assertEquals("sync-auto-hint-asks", hint(SyncServer.Other))
    }

    @Test
    fun highlightsRowSaysWhenTheServerDoesNotTakeHighlights() {
        fun hint(server: SyncServer, unsupported: Boolean): String =
            (rows(
                SettingsPage.SyncServer,
                SyncPageData(
                    setup = setupFor(server),
                    status = SyncStatus(highlightsUnsupported = unsupported),
                ),
            ).filterIsInstance<SettingSwitch>().single { it.id == SettingIds.SyncHighlights }.hint as SettingText.Key).id

        assertEquals("sync-send-highlights-hint", hint(SyncServer.CrossPoint, unsupported = false))
        assertEquals("sync-send-highlights-hint-readest", hint(SyncServer.Readest, unsupported = false))
        assertEquals("sync-send-highlights-hint", hint(SyncServer.Other, unsupported = false))
        for (server in listOf(SyncServer.CrossPoint, SyncServer.Readest, SyncServer.Other)) {
            assertEquals("sync-send-highlights-hint-unsupported", hint(server, unsupported = true), "$server unsupported")
        }
    }

    @Test
    fun onlyARejectedLoginMarksTheRows() {
        val strings = SyncStrings()
        fun serverRow(status: SyncStatus) = rows(
            SettingsPage.Sync,
            SyncPageData(setup = setupFor(SyncServer.BookOrbit), status = status),
        ).filterIsInstance<SettingPageRow>().single { it.id == SettingsPage.SyncServer.id }

        val rejected = serverRow(SyncStatus(lastProblem = SyncProblem.LoginRejected, loginRejected = true))
        assertTrue(rejected.alert)
        assertEquals("Wrong username or password", rejected.value!!.resolve(strings))

        // Readest has no username or password to correct.
        val readest = rows(
            SettingsPage.Sync,
            SyncPageData(setup = setupFor(SyncServer.Readest), status = SyncStatus(loginRejected = true)),
        )
        assertEquals("sync-wrong-login-readest", readest.filterIsInstance<SettingPageRow>().single().value!!.resolve(strings))
        assertEquals("sync-last-wrong-login-readest", readest.filterIsInstance<SettingAction>().single().value!!.resolve(strings))

        // Offline, and a server that is down, are never a login problem: the
        // last result says it in words and nothing is marked.
        for (problem in listOf(SyncProblem.Offline, SyncProblem.Unreachable, SyncProblem.Busy(null))) {
            val row = serverRow(SyncStatus(lastAt = 1_700_000_000, lastProblem = problem, loginRejected = false))
            assertFalse(row.alert, "$problem must not mark the row")
            assertEquals("BookOrbit · " + isolateBidi("reader"), row.value!!.resolve(strings))
        }
        val now = rows(
            SettingsPage.Sync,
            SyncPageData(setup = setupFor(SyncServer.BookOrbit), status = SyncStatus(loginRejected = false)),
        ).filterIsInstance<SettingAction>().single { it.id == SettingIds.SyncNow }
        assertEquals("Not synced yet.", now.value!!.resolve(strings))
    }

    @Test
    fun theLastResultSaysWhatHappenedAndHowManyBooksWait() {
        val strings = SyncStrings()
        fun syncNow(status: SyncStatus, offers: List<SyncOffer>) = rows(
            SettingsPage.Sync,
            SyncPageData(setup = setupFor(SyncServer.BookOrbit), status = status, offers = offers),
        ).filterIsInstance<SettingAction>().single { it.id == SettingIds.SyncNow }.value!!.resolve(strings)

        val at = nowSeconds() - 300
        assertEquals(
            "You're offline.",
            syncNow(SyncStatus(lastAt = at, lastProblem = SyncProblem.Offline), emptyList()),
        )
        assertEquals(
            "Wrong username or password. Sync waits until you change the login.",
            syncNow(SyncStatus(lastAt = at, lastProblem = SyncProblem.LoginRejected, loginRejected = true), emptyList()),
        )
        // Test connection's answer is only in loginRejected, not in the last result.
        assertEquals(
            "Wrong username or password. Sync waits until you change the login.",
            syncNow(SyncStatus(lastAt = at, loginRejected = true), emptyList()),
        )
        assertEquals(
            "Tried 5 min ago.",
            syncNow(SyncStatus(lastAt = at, lastProblem = SyncProblem.LoginRejected), emptyList()),
        )
        assertEquals(
            "Synced 5 min ago.",
            syncNow(SyncStatus(lastAt = at), emptyList()),
        )
        val offer = SyncOffer(bookId = "a", progress = 0.5, device = "Kindle", leftAt = at, newest = false)
        assertEquals(
            "Synced 5 min ago. One book has a newer position.",
            syncNow(SyncStatus(lastAt = at, lastProblem = SyncProblem.NewerElsewhere), listOf(offer)),
        )
        assertEquals(
            "Synced 5 min ago. 2 books have a newer position.",
            syncNow(SyncStatus(lastAt = at), listOf(offer, offer.copy(bookId = "b"))),
        )
    }

    @Test
    fun readestShowsItsSignInOrWhoIsSignedIn() {
        val settings = FakeVersoCore().settings.phoneSettings
        val signedOut = settingsPage(
            SettingsPage.SyncServer,
            settings,
            sync = SyncPageData(setup = setupFor(SyncServer.Readest, username = null)),
        )
        assertTrue(signedOut.rows.any { it.id == SettingIds.SyncReadestSignIn })
        assertFalse(signedOut.rows.any { it.id == SettingIds.SyncTest })

        val signedIn = settingsPage(
            SettingsPage.SyncServer,
            settings,
            sync = SyncPageData(setup = setupFor(SyncServer.Readest, username = "me@example.test")),
        )
        assertTrue(signedIn.rows.any { it.id == SettingIds.SyncReadestSignOut })
        assertTrue(signedIn.rows.any { it.id == SettingIds.SyncTest })
        assertFalse(signedIn.rows.any { it.id == SettingIds.SyncReadestSignIn })
        assertFalse(signedIn.rows.any { it.id == SettingIds.SyncReadestForget })

        val failed = rows(
            SettingsPage.SyncServer,
            SyncPageData(
                setup = setupFor(SyncServer.Readest),
                status = SyncStatus(readest = ReadestSignIn.SignOutFailed(SyncProblem.Offline)),
            ),
        ).filterIsInstance<SettingAction>()
        assertTrue(failed.any { it.id == SettingIds.SyncReadestForget })
        assertEquals("You're offline.", failed.single { it.id == SettingIds.SyncReadestSignOut }.value!!.resolve(SyncStrings()))
    }

    @Test
    fun savedIsShownOnlyForTheLoginThatIsSaved() {
        fun saved(address: String? = null, username: String? = null) = rows(
            SettingsPage.SyncServer,
            SyncPageData(setup = setupFor(SyncServer.BookOrbit), address = address, username = username),
        ).filterIsInstance<SettingField>().single { it.secret }.placeholder != null
        assertTrue(saved())
        assertTrue(saved("https://books.example ", "reader"))
        assertFalse(saved(address = "https://other.example"))
        assertFalse(saved(username = "bob"))
    }

    @Test
    fun everySyncRowReachesItsHandler() = runTest(dispatcher) {
        val viewModel = SyncSettingsViewModel(FakeVersoCore())
        val status = SyncStatus(readest = ReadestSignIn.SignOutFailed(SyncProblem.Offline))
        val shown = SyncServer.entries.flatMap { server ->
            listOf("reader", null).flatMap { user ->
                val data = SyncPageData(setup = setupFor(server, username = user), status = status)
                rows(SettingsPage.Sync, data) + rows(SettingsPage.SyncServer, data)
            }
        }
        // The automatic move is a phone setting, and Test connection takes the password.
        val elsewhere = setOf(SettingIds.SyncAuto, SettingIds.SyncTest)
        for (row in shown.filter { it.id !in elsewhere }.distinctBy { it.id }) {
            when (row) {
                is SettingSwitch -> assertTrue(viewModel.onToggle(row.id, true), row.id)
                is SettingChoice -> assertTrue(viewModel.onChoice(row.id, row.selected), row.id)
                is SettingAction -> assertTrue(viewModel.onAction(row.id), row.id)
                else -> Unit
            }
        }
        assertFalse(viewModel.onToggle(SettingIds.SyncAuto, true))
    }

    @Test
    fun aTestOfWhatThePageNoLongerShowsIsDropped() = runTest(dispatcher) {
        val changes = listOf<(SyncSettingsViewModel) -> Unit>(
            { it.setServer(SyncServer.Other) },
            { it.fieldEdited(SettingIds.SyncUsername, "bob") },
        )
        for (change in changes) for (problem in listOf(null, SyncProblem.LoginRejected)) {
            val core = FakeVersoCore()
            val sync = core.sync
            sync.setup.value = setupFor(SyncServer.BookOrbit, on = false)
            sync.answer = SyncAnswer(problem)
            sync.testGate = CompletableDeferred()
            val viewModel = SyncSettingsViewModel(core)
            viewModel.testConnection("")
            runCurrent()

            change(viewModel)
            viewModel.setMatching(SyncMatching.FileName)
            runCurrent()
            assertEquals("setMatching FileName", sync.calls.last(), "a change doesn't wait for the request")

            sync.testGate!!.complete(Unit)
            advanceUntilIdle()
            assertNull(viewModel.state.value.tested)
            assertNull(viewModel.notice.value)
            assertNull(viewModel.focus.value)
            assertFalse(sync.setup.value!!.on)
            assertFalse(viewModel.state.value.busy)
        }
    }

    @Test
    fun aRejectedReadestLoginAsksForNoPassword() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.sync.setup.value = setupFor(SyncServer.Readest)
        core.sync.answer = SyncAnswer(SyncProblem.LoginRejected)
        val viewModel = SyncSettingsViewModel(core)
        viewModel.testConnection("")
        advanceUntilIdle()
        assertEquals("sync-problem-login-readest", (viewModel.notice.value!!.message as SettingText.Key).id)
        assertNull(viewModel.focus.value)
    }

    @Test
    fun aGoodTestLeavesSyncOffWhenTheReaderTurnedItOff() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.sync.setup.value = setupFor(SyncServer.BookOrbit)
        val viewModel = SyncSettingsViewModel(core)
        viewModel.setOn(false)
        viewModel.testConnection("")
        advanceUntilIdle()
        assertFalse(viewModel.state.value.tested!!.failed)
        assertFalse(viewModel.state.value.setup!!.on)
        assertEquals("sync-test-notice", (viewModel.notice.value!!.message as SettingText.Key).id)
    }

    @Test
    fun signingOutRemovesTheTypedLogin() = runTest(dispatcher) {
        fun offered(setup: SyncSetup) =
            rows(SettingsPage.SyncServer, SyncPageData(setup = setup)).any { it.id == SettingIds.SyncSignOut }
        val core = FakeVersoCore()
        core.sync.setup.value = setupFor(SyncServer.BookOrbit)
        val viewModel = SyncSettingsViewModel(core)
        viewModel.fieldEdited(SettingIds.SyncUsername, "bob")
        assertTrue(offered(core.sync.setup.value!!))
        viewModel.onAction(SettingIds.SyncSignOut)
        advanceUntilIdle()
        assertNull(viewModel.state.value.setup!!.username)
        assertNull(viewModel.state.value.username, "nor is the text typed over it left")
        assertEquals("sync-signed-out", (viewModel.notice.value!!.message as SettingText.Key).id)
        assertFalse(offered(core.sync.setup.value!!))
    }

    @Test
    fun aSignOutThatNeverRanIsNotCalledDone() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.sync.setup.value = setupFor(SyncServer.Readest)
        core.sync.status.value = SyncStatus(readest = ReadestSignIn.SignedIn)
        core.sync.takesSignOut = false
        val viewModel = SyncSettingsViewModel(core)
        viewModel.signOutReadest()
        advanceUntilIdle()
        assertEquals("sync-problem-storage", (viewModel.notice.value!!.message as SettingText.Key).id)
    }

    @Test
    fun readestTestConnectionRunsWithTheSavedSignInAndTurnsSyncOn() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sync = core.sync
        sync.setup.value = SyncSetup(
            on = false,
            server = SyncServer.Readest,
            address = null,
            username = "me@example.test",
            canMove = false,
        )
        val viewModel = SyncSettingsViewModel(core)
        advanceUntilIdle()

        viewModel.testConnection("")
        advanceUntilIdle()

        assertTrue(sync.calls.contains("testConnection"), "Readest's Test connection asks the server")
        assertNull(viewModel.state.value.tested?.problem)
        assertTrue(viewModel.state.value.setup!!.on, "a good test turns sync on")
        assertFalse(sync.calls.any { it.startsWith("saveLogin") }, "there is no typed login to save")
    }

    @Test
    fun anApprovedReadestSignInIsTestedAndTurnsSyncOn() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sync = core.sync
        sync.setup.value = SyncSetup(
            on = false,
            server = SyncServer.Readest,
            address = null,
            username = null,
            canMove = false,
        )
        val viewModel = SyncSettingsViewModel(core)
        advanceUntilIdle()

        viewModel.signInReadest()
        runCurrent()
        assertTrue(viewModel.state.value.readestSheet, "the sheet waits for approval")

        // Readest approved the code: the login was saved, then the step said so.
        sync.setup.value = sync.setup.value!!.copy(username = "me@example.test")
        sync.status.value = sync.status.value.copy(readest = ReadestSignIn.SignedIn)
        advanceUntilIdle()

        assertFalse(viewModel.state.value.readestSheet, "approval closes the sheet")
        assertTrue(sync.calls.contains("testConnection"), "approval checks the new login")
        assertTrue(viewModel.state.value.setup!!.on, "the first good test turns sync on")
    }

    @Test
    fun switchingServerCancelsAnInFlightReadestSignInOnlyWhenOneIsActive() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sync = core.sync
        sync.setup.value = setupFor(SyncServer.Readest, username = null)
        val viewModel = SyncSettingsViewModel(core)
        advanceUntilIdle()

        // Active via the open sheet (even before status reflects Asking): cancel runs after signInReadest and before setServer.
        viewModel.signInReadest()
        viewModel.setServer(SyncServer.Other)
        advanceUntilIdle()
        assertFalse(viewModel.state.value.readestSheet)
        assertEquals(listOf("signInReadest", "cancelReadestSignIn", "setServer Other"), sync.calls)

        // Active in status without the sheet open (Asking, Code, Failed): still cancels.
        for (step in listOf(
            ReadestSignIn.Asking,
            ReadestSignIn.Code("ABCD-1234", "https://web.readest.com/link", 9999),
            ReadestSignIn.Failed(SyncProblem.Expired),
        )) {
            sync.calls.clear()
            sync.setup.value = setupFor(SyncServer.Readest, username = null)
            sync.status.value = SyncStatus(readest = step)
            viewModel.setServer(SyncServer.BookOrbit)
            advanceUntilIdle()
            assertEquals(listOf("cancelReadestSignIn", "setServer BookOrbit"), sync.calls, "$step")
        }

        // Idle, signed in, or signing out: must not send a spurious cancel (which would disrupt sign-out).
        for (step in listOf(
            ReadestSignIn.SignedOut,
            ReadestSignIn.SignedIn,
            ReadestSignIn.SigningOut,
            ReadestSignIn.SignOutFailed(SyncProblem.Offline),
        )) {
            sync.calls.clear()
            sync.setup.value = setupFor(SyncServer.Readest)
            sync.status.value = SyncStatus(readest = step)
            viewModel.setServer(SyncServer.BookOrbit)
            advanceUntilIdle()
            assertEquals(listOf("setServer BookOrbit"), sync.calls, "$step")
        }
    }

    @Test
    fun readestSignOutWaitsForTheAnswer() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sync = core.sync
        sync.setup.value = SyncSetup(
            on = true,
            server = SyncServer.Readest,
            address = null,
            username = "me@example.test",
            canMove = false,
        )
        sync.status.value = SyncStatus(readest = ReadestSignIn.SignedIn)
        val viewModel = SyncSettingsViewModel(core)
        advanceUntilIdle()

        viewModel.signOutReadest()
        runCurrent()
        // The worker is taking the job: nothing is said and the row is disabled.
        assertTrue(viewModel.state.value.busy, "the row stays disabled until the answer")
        assertNull(viewModel.notice.value)

        sync.status.value = SyncStatus(readest = ReadestSignIn.SignedOut)
        advanceUntilIdle()
        assertFalse(viewModel.state.value.busy)
        assertEquals("sync-readest-signed-out", (viewModel.notice.value!!.message as SettingText.Key).id)
    }

    @Test
    fun aSecondReadestSignOutFailureIsStillTold() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sync = core.sync
        sync.setup.value = SyncSetup(
            on = true,
            server = SyncServer.Readest,
            address = null,
            username = "me@example.test",
            canMove = false,
        )
        sync.status.value = SyncStatus(readest = ReadestSignIn.SignedIn)
        val viewModel = SyncSettingsViewModel(core)
        advanceUntilIdle()

        fun fail() {
            sync.status.value = SyncStatus(readest = ReadestSignIn.SignOutFailed(SyncProblem.Unreachable))
        }
        viewModel.signOutReadest()
        runCurrent()
        fail()
        advanceUntilIdle()
        val first = viewModel.notice.value!!
        assertEquals("sync-problem-unreachable", (first.message as SettingText.Key).id)

        // The second try fails the same way: the same answer must still be told.
        viewModel.noticeShown(first.id)
        viewModel.signOutReadest()
        runCurrent()
        assertNull(viewModel.notice.value, "the second answer hasn't come yet")
        assertTrue(viewModel.state.value.busy)
        fail()
        advanceUntilIdle()
        assertEquals("sync-problem-unreachable", (viewModel.notice.value!!.message as SettingText.Key).id)
        assertFalse(viewModel.state.value.busy)
    }

    @Test
    fun aLoginSaveWaitsForAServerChangeStillBeingMade() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sync = core.sync
        sync.setup.value = SyncSetup(
            on = false,
            server = SyncServer.BookOrbit,
            address = "https://books.example",
            username = "reader",
            canMove = true,
        )
        val viewModel = SyncSettingsViewModel(core)
        advanceUntilIdle()

        // A server change is still on its way when the reader saves a login.
        sync.serverGate = CompletableDeferred()
        viewModel.setServer(SyncServer.Other)
        runCurrent()
        viewModel.fieldEdited(SettingIds.SyncUsername, "bob")
        viewModel.testConnection("secret")
        runCurrent()
        assertEquals(listOf("setServer Other"), sync.calls, "the login save waits")

        sync.serverGate!!.complete(Unit)
        advanceUntilIdle()
        assertTrue(sync.calls.indexOf("saveLogin https://books.example bob") > sync.calls.indexOf("setServer Other"))
        assertTrue(sync.calls.indexOf("testConnection") > sync.calls.indexOf("saveLogin https://books.example bob"))
    }

    @Test
    fun aRejectedLoginIsRetriedWithANewPassword() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sync = core.sync
        sync.setup.value = SyncSetup(
            on = false,
            server = SyncServer.BookOrbit,
            address = "https://books.example",
            username = "reader",
            canMove = true,
        )
        val viewModel = SyncSettingsViewModel(core)
        advanceUntilIdle()

        sync.answer = SyncAnswer(SyncProblem.LoginRejected)
        viewModel.testConnection("")
        advanceUntilIdle()
        val rejected = viewModel.state.value.tested
        assertEquals(SyncProblem.LoginRejected, rejected?.problem)
        assertFalse(viewModel.state.value.setup!!.on, "a rejected test doesn't turn sync on")

        assertFalse(sync.calls.any { it.startsWith("saveLogin") }, "an unchanged login isn't saved again")

        viewModel.fieldEdited(SettingIds.SyncPassword, "")
        advanceUntilIdle()
        assertNull(viewModel.state.value.tested, "the rejection was about the old password")

        sync.answer = SyncAnswer(null)
        viewModel.testConnection("new password")
        advanceUntilIdle()
        assertEquals(
            listOf("testConnection", "saveLogin https://books.example reader", "testConnection", "setOn true"),
            sync.calls,
        )
        assertFalse(viewModel.state.value.tested!!.failed)
        assertTrue(viewModel.state.value.setup!!.on, "a successful test turns sync on")
    }

    @Test
    fun offlineIsSaidInWordsAndMarksNothing() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val sync = core.sync
        sync.setup.value = SyncSetup(
            on = true,
            server = SyncServer.BookOrbit,
            address = "https://books.example",
            username = "reader",
            canMove = true,
        )
        val viewModel = SyncSettingsViewModel(core)
        advanceUntilIdle()

        sync.answer = SyncAnswer(SyncProblem.Offline)
        viewModel.testConnection("")
        advanceUntilIdle()
        assertEquals(SyncProblem.Offline, viewModel.state.value.tested?.problem)
        assertFalse(viewModel.state.value.status.loginRejected)
        assertEquals("sync-problem-offline", (viewModel.notice.value!!.message as SettingText.Key).id)
        // The Sync page keeps its normal row: offline never looks like a login problem.
        val serverRow = settingsPage(SettingsPage.Sync, FakeVersoCore().settings.phoneSettings, sync = viewModel.state.value)
            .rows.filterIsInstance<SettingPageRow>().single { it.id == SettingsPage.SyncServer.id }
        assertFalse(serverRow.alert)
    }

    @Test
    fun fieldTextSyncIgnoresStaleEchoesAndAppliesExternalResets() {
        val sync = FieldTextSync("")
        assertEquals("h", sync.onLocalEdit("h"))
        assertEquals("ht", sync.onLocalEdit("ht"))
        assertEquals("htt", sync.onLocalEdit("htt"))
        assertEquals("http", sync.onLocalEdit("http"))
        // Stale and conflated echoes from an async StateFlow must not rewind local input.
        assertEquals("http", sync.onExternalValue("h"))
        assertEquals("http", sync.onExternalValue("http"))
        // Genuine external changes (e.g. server switch or sign-out) still apply.
        assertEquals("", sync.onExternalValue(""))
        assertEquals("https://saved.example", sync.onExternalValue("https://saved.example"))
    }

    /** Only the messages these tests read, with Fluent-like substitution. */
    private class SyncStrings : Strings {
        override val code = "en"
        override val name = "English"

        override fun t(id: String): String = when (id) {
            "sync-not-set" -> "Not set"
            "sync-wrong-login" -> "Wrong username or password"
            "sync-on" -> "On"
            "sync-off" -> "Off"
            "sync-last-not-synced" -> "Not synced yet."
            "sync-last-synced" -> "Synced { \$ago }."
            "sync-last-tried" -> "Tried { \$ago }."
            "sync-last-offline" -> "You're offline."
            "sync-last-wrong-login" -> "Wrong username or password. Sync waits until you change the login."
            "sync-last-newer-one" -> "One book has a newer position."
            "sync-ago-just-now" -> "just now"
            "sync-problem-offline" -> "You're offline."
            else -> id
        }

        override fun fmt(id: String, args: Map<String, String>): String {
            var text = t(id)
            for ((key, value) in args) text = text.replace("{ \$$key }", value).replace("\$$key", value)
            return text
        }

        override fun count(id: String, count: Long): String = when (id) {
            "sync-ago-minutes" -> "$count min ago"
            "sync-last-newer-many" -> "$count books have a newer position."
            else -> t(id).replace("\$count", count.toString())
        }
    }
}
