package app.versoreader.shared.settings

import app.versoreader.shared.core.StorytellerAnswer
import app.versoreader.shared.core.StorytellerBrowserStart
import app.versoreader.shared.core.StorytellerBrowserStep
import app.versoreader.shared.core.StorytellerProblem
import app.versoreader.shared.core.StorytellerSetup
import app.versoreader.shared.core.StorytellerSyncOffer
import app.versoreader.shared.core.StorytellerSyncStatus
import app.versoreader.shared.core.Strings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.test.FakeVersoCore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class StorytellerSettingsTest {
    private val dispatcher = StandardTestDispatcher()

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun rows(data: StorytellerPageData) =
        settingsPage(SettingsPage.Storyteller, FakeVersoCore().settings.phoneSettings, storyteller = data).rows

    @Test
    fun signedOutPageShowsTokenAndPasswordSignInModes() {
        val tokenPage = rows(StorytellerPageData(setup = StorytellerSetup(), authMode = StorytellerAuthMode.Token))
        val tokenIds = tokenPage.map { it.id }
        assertTrue(SettingIds.StorytellerAuthMode in tokenIds)
        assertTrue(SettingIds.StorytellerAddress in tokenIds)
        assertTrue(SettingIds.StorytellerToken in tokenIds)
        assertTrue(SettingIds.StorytellerSignIn in tokenIds)
        assertFalse(SettingIds.StorytellerUsername in tokenIds)
        assertFalse(SettingIds.StorytellerPassword in tokenIds)
        assertFalse(SettingIds.StorytellerSignOut in tokenIds)
        val tokenField = tokenPage.filterIsInstance<SettingField>().single { it.id == SettingIds.StorytellerToken }
        assertTrue(tokenField.secret)
        assertEquals("storyteller-token-hint", (tokenField.hint as SettingText.Key).id)

        val passwordPage = rows(StorytellerPageData(setup = StorytellerSetup(), authMode = StorytellerAuthMode.Password))
        val passwordIds = passwordPage.map { it.id }
        assertTrue(SettingIds.StorytellerUsername in passwordIds)
        assertTrue(SettingIds.StorytellerPassword in passwordIds)
        assertFalse(SettingIds.StorytellerToken in passwordIds)
    }

    @Test
    fun browserSignInOpensThePageAndWaitsForApproval() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val vm = StorytellerSettingsViewModel(core)
        advanceUntilIdle()
        assertEquals(StorytellerAuthMode.Browser, vm.state.value.authMode)
        assertTrue(rows(vm.state.value).none { it is SettingField && it.secret })

        // An older server has no such page.
        val started = core.storyteller.browserStart
        core.storyteller.browserStart = StorytellerBrowserStart.Failed(StorytellerProblem.NoBrowserSignIn)
        vm.fieldEdited(SettingIds.StorytellerAddress, "https://storyteller.example")
        vm.signIn("")
        advanceUntilIdle()
        assertEquals(StorytellerProblem.NoBrowserSignIn, vm.state.value.tested?.problem)
        assertNull(vm.browserLink.value)

        // The page opens once, and the form makes way until the user cancels.
        core.storyteller.browserStart = started
        core.storyteller.browserStep = StorytellerBrowserStep.Waiting
        vm.signIn("")
        advanceTimeBy(12_000)
        assertEquals("https://storyteller.example/device?user_code=ABCD-2345", vm.browserLink.value)
        vm.browserLinkOpened()
        assertNull(vm.browserLink.value)
        assertEquals(2, core.storyteller.browserChecks)
        assertFalse(vm.state.value.busy, "the rest of the page goes on working")
        val waiting = rows(vm.state.value).map { it.id }
        assertTrue(SettingIds.StorytellerWebOpen in waiting)
        assertFalse(SettingIds.StorytellerSignIn in waiting)
        vm.onAction(SettingIds.StorytellerWebCancel)
        advanceUntilIdle()
        assertEquals(1, core.storyteller.browserCancels)
        assertEquals(2, core.storyteller.browserChecks)
        assertNull(vm.state.value.browserSignIn)

        // Denied, then approved.
        core.storyteller.browserStep = StorytellerBrowserStep.Failed(StorytellerProblem.SignInDenied)
        vm.signIn("")
        advanceUntilIdle()
        assertEquals(StorytellerProblem.SignInDenied, vm.state.value.tested?.problem)
        core.storyteller.browserStep = StorytellerBrowserStep.SignedIn
        vm.signIn("")
        advanceUntilIdle()
        assertTrue(vm.state.value.setup?.signedIn == true)
        assertNull(vm.state.value.browserSignIn)
        assertEquals(1L, vm.signInSuccessToken.value)
        assertEquals("storyteller-signed-in", (vm.notice.value?.message as SettingText.Key).id)
    }

    @Test
    fun signedInPageShowsServerInfoSyncControlsAndAuthPausedReauth() {
        val setup = StorytellerSetup(
            address = "https://books.example\u0007\n/st",
            signedIn = true,
            serverId = "srv-1",
            syncEnabled = true,
        )
        val normal = rows(StorytellerPageData(setup = setup))
        val normalIds = normal.map { it.id }
        assertTrue(SettingIds.StorytellerServerInfo in normalIds)
        assertTrue(SettingIds.StorytellerTest in normalIds)
        assertTrue(SettingIds.StorytellerSignOut in normalIds)
        assertTrue(SettingIds.StorytellerSyncOn in normalIds)
        assertTrue(SettingIds.StorytellerSyncNow in normalIds)
        assertFalse(SettingIds.StorytellerAuthPaused in normalIds)
        assertFalse(SettingIds.StorytellerSignIn in normalIds)

        // Control characters are stripped and the address is bidi-isolated.
        val info = normal.filterIsInstance<SettingInfo>().single { it.id == SettingIds.StorytellerServerInfo }
        assertEquals(isolateBidi("https://books.example /st"), (info.value as SettingText.Raw).value)

        // Sync off hides Sync now.
        val syncOff = rows(StorytellerPageData(setup = setup.copy(syncEnabled = false)))
        assertFalse(syncOff.any { it.id == SettingIds.StorytellerSyncNow })

        // Auth-paused shows notice and inline re-authentication form, and alerts the Root row.
        val pausedData = StorytellerPageData(
            setup = setup,
            status = StorytellerSyncStatus(authPaused = true, pendingCount = 2),
        )
        val paused = rows(pausedData)
        assertTrue(paused.any { it.id == SettingIds.StorytellerAuthPaused })
        assertTrue(paused.any { it.id == SettingIds.StorytellerSignIn })
        val rootRow = settingsPage(
            SettingsPage.Root,
            FakeVersoCore().settings.phoneSettings,
            storyteller = pausedData,
        ).rows.filterIsInstance<SettingPageRow>().single { it.id == SettingsPage.Storyteller.id }
        assertTrue(rootRow.alert)
        assertEquals("storyteller-auth-paused-short", (rootRow.value as SettingText.Key).id)

        // Rejected/forbidden Test connection while signed in also reveals inline re-auth.
        val rejectedTest = rows(
            StorytellerPageData(
                setup = setup,
                tested = StorytellerTestResult(StorytellerProblem.NotAllowed, StorytellerField.Token),
            ),
        )
        assertTrue(rejectedTest.any { it.id == SettingIds.StorytellerSignIn })
    }

    @Test
    fun authFormValidatesUrlAndRequiredCredentialsBeforeCallingServer() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val vm = StorytellerSettingsViewModel(core)
        advanceUntilIdle()

        vm.onChoice(SettingIds.StorytellerAuthMode, StorytellerAuthMode.Token.value)
        // Empty address.
        vm.signIn("tok")
        advanceUntilIdle()
        assertEquals(StorytellerProblem.NoAddress, vm.state.value.tested?.problem)
        assertEquals(StorytellerField.Address, vm.focus.value?.first)
        assertTrue(core.storyteller.tokenSignIns.isEmpty())

        // Spaces in address.
        vm.fieldEdited(SettingIds.StorytellerAddress, "https://my server.example")
        vm.signIn("tok")
        advanceUntilIdle()
        assertEquals(StorytellerProblem.AddressSpaces, vm.state.value.tested?.problem)
        assertEquals(StorytellerField.Address, vm.focus.value?.first)

        // Missing scheme.
        vm.fieldEdited(SettingIds.StorytellerAddress, "storyteller.example")
        vm.signIn("tok")
        advanceUntilIdle()
        assertEquals(StorytellerProblem.AddressScheme, vm.state.value.tested?.problem)

        // Login embedded in URL.
        vm.fieldEdited(SettingIds.StorytellerAddress, "https://user:pass@storyteller.example")
        vm.signIn("tok")
        advanceUntilIdle()
        assertEquals(StorytellerProblem.AddressHasLogin, vm.state.value.tested?.problem)

        // Valid URL, empty API token.
        vm.fieldEdited(SettingIds.StorytellerAddress, "https://storyteller.example")
        vm.signIn("   ")
        advanceUntilIdle()
        assertEquals("storyteller-token-required", (vm.state.value.tested?.message as SettingText.Key).id)
        assertEquals(StorytellerField.Token, vm.focus.value?.first)

        // Password mode: missing username, then missing password.
        vm.onChoice(SettingIds.StorytellerAuthMode, StorytellerAuthMode.Password.value)
        vm.signIn("secret")
        advanceUntilIdle()
        assertEquals("sync-username-required", (vm.state.value.tested?.message as SettingText.Key).id)
        assertEquals(StorytellerField.Username, vm.focus.value?.first)

        vm.fieldEdited(SettingIds.StorytellerUsername, "alice")
        vm.signIn("")
        advanceUntilIdle()
        assertEquals("sync-password-required", (vm.state.value.tested?.message as SettingText.Key).id)
        assertEquals(StorytellerField.Password, vm.focus.value?.first)
        assertTrue(core.storyteller.signIns.isEmpty())
    }

    @Test
    fun tokenAndPasswordSignInHandleErrorsAndSuccess() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val vm = StorytellerSettingsViewModel(core)
        advanceUntilIdle()

        vm.fieldEdited(SettingIds.StorytellerAddress, "https://storyteller.example")

        vm.onChoice(SettingIds.StorytellerAuthMode, StorytellerAuthMode.Token.value)
        // Server rejects Reading-only token with NotAllowed -> focuses Token and shows full-access hint.
        val cases = listOf(
            StorytellerProblem.NotAllowed to ("storyteller-problem-not-allowed" to StorytellerField.Token),
            StorytellerProblem.LoginRejected to ("storyteller-problem-login" to StorytellerField.Token),
            StorytellerProblem.NotSecure to ("storyteller-problem-not-secure" to StorytellerField.Address),
            StorytellerProblem.Unreachable to ("sync-problem-unreachable" to null),
            StorytellerProblem.Offline to ("sync-problem-offline" to null),
            StorytellerProblem.LocalNetworkDenied to ("sync-problem-local-network" to null),
            StorytellerProblem.Redirected to ("storyteller-problem-redirected" to StorytellerField.Address),
            StorytellerProblem.NotStoryteller to ("storyteller-problem-not-server" to StorytellerField.Address),
        )
        for ((problem, expected) in cases) {
            core.storyteller.signInAnswer = StorytellerAnswer(problem)
            vm.signIn("my-token")
            advanceUntilIdle()
            assertEquals(problem, vm.state.value.tested?.problem)
            assertEquals(expected.first, (storytellerProblemText(problem) as SettingText.Key).id)
            assertEquals(expected.second, vm.state.value.tested?.field)
            assertEquals(expected.first, (vm.notice.value?.message as SettingText.Key).id)
        }

        // Successful API token sign-in.
        core.storyteller.signInAnswer = StorytellerAnswer(null)
        vm.signIn("full-access-token")
        advanceUntilIdle()
        assertEquals("https://storyteller.example" to "full-access-token", core.storyteller.tokenSignIns.last())
        assertTrue(vm.state.value.setup?.signedIn == true)
        assertFalse(vm.state.value.tested?.failed == true)
        assertEquals("storyteller-signed-in", (vm.notice.value?.message as SettingText.Key).id)

        // Sign out, then sign in with username & password.
        vm.onAction(SettingIds.StorytellerSignOut)
        advanceUntilIdle()
        assertEquals(1, core.storyteller.signOutCalls)
        assertFalse(vm.state.value.setup?.signedIn == true)
        assertEquals("sync-signed-out", (vm.notice.value?.message as SettingText.Key).id)

        vm.onChoice(SettingIds.StorytellerAuthMode, StorytellerAuthMode.Password.value)
        vm.fieldEdited(SettingIds.StorytellerUsername, "alice")
        vm.signIn("hunter2")
        advanceUntilIdle()
        assertEquals(Triple("https://storyteller.example", "alice", "hunter2"), core.storyteller.signIns.single())
        assertTrue(vm.state.value.setup?.signedIn == true)
        assertEquals("", vm.state.value.username, "username cleared after sign-in")
    }

    @Test
    fun testConnectionSyncToggleAndSyncNowWork() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.storyteller.setup.value = StorytellerSetup(
            address = "https://storyteller.example",
            signedIn = true,
            serverId = "srv-1",
            syncEnabled = true,
        )
        val vm = StorytellerSettingsViewModel(core)
        advanceUntilIdle()

        // Test connection success & failure.
        vm.onAction(SettingIds.StorytellerTest)
        advanceUntilIdle()
        assertEquals(1, core.storyteller.testConnectionCalls)
        assertFalse(vm.state.value.tested?.failed == true)
        assertEquals("storyteller-test-connected", (vm.notice.value?.message as SettingText.Key).id)

        core.storyteller.testConnectionAnswer = StorytellerAnswer(StorytellerProblem.NotSecure)
        vm.onAction(SettingIds.StorytellerTest)
        advanceUntilIdle()
        assertEquals(StorytellerProblem.NotSecure, vm.state.value.tested?.problem)
        assertEquals("storyteller-problem-not-secure", (vm.notice.value?.message as SettingText.Key).id)

        // Toggle position sync off and back on.
        assertTrue(vm.onToggle(SettingIds.StorytellerSyncOn, false))
        advanceUntilIdle()
        assertEquals(listOf(false), core.storyteller.syncEnabledCalls)
        assertFalse(vm.state.value.setup?.syncEnabled == true)

        assertTrue(vm.onToggle(SettingIds.StorytellerSyncOn, true))
        advanceUntilIdle()
        assertTrue(vm.state.value.setup?.syncEnabled == true)

        // Sync now.
        vm.onAction(SettingIds.StorytellerSyncNow)
        advanceUntilIdle()
        assertEquals(1, core.storyteller.syncNowCalls)
        assertEquals("sync-now-synced", (vm.notice.value?.message as SettingText.Key).id)

        // A refused position says so, and nothing about listing books.
        core.storyteller.syncNowAnswer = StorytellerAnswer(StorytellerProblem.SyncNotAllowed)
        vm.onAction(SettingIds.StorytellerSyncNow)
        advanceUntilIdle()
        assertEquals("storyteller-problem-sync-not-allowed", (vm.notice.value?.message as SettingText.Key).id)
    }

    @Test
    fun syncStatusRowSummarizesPendingOffersAndAuthPaused() {
        val strings = object : Strings {
            override val code = "en"
            override val name = "English"
            override fun t(id: String) = when (id) {
                "storyteller-sync-ready" -> "Ready to sync."
                "storyteller-sync-auth-paused" -> "Session expired."
                "sync-last-newer-one" -> "One book has a newer position."
                else -> id
            }
            override fun fmt(id: String, args: Map<String, String>) = id
            override fun count(id: String, count: Long) = when (id) {
                "storyteller-sync-pending" -> "$count pending."
                "sync-last-newer-many" -> "$count newer."
                else -> "$id:$count"
            }
        }
        val setup = StorytellerSetup(address = "https://st.example", signedIn = true, syncEnabled = true)
        fun syncNowText(status: StorytellerSyncStatus, offers: List<StorytellerSyncOffer> = emptyList()): String {
            val row = rows(StorytellerPageData(setup = setup, status = status, offers = offers))
                .filterIsInstance<SettingAction>()
                .single { it.id == SettingIds.StorytellerSyncNow }
            return assertNotNull(row.value).resolve(strings)
        }

        assertEquals("Ready to sync.", syncNowText(StorytellerSyncStatus()))
        assertEquals("2 pending.", syncNowText(StorytellerSyncStatus(pendingCount = 2)))
        assertEquals(
            "1 pending. One book has a newer position.",
            syncNowText(
                StorytellerSyncStatus(pendingCount = 1),
                listOf(StorytellerSyncOffer("b1", "u1", 0.5, 1000L, "Ch 1")),
            ),
        )
        assertEquals("Session expired.", syncNowText(StorytellerSyncStatus(authPaused = true, pendingCount = 3)))
    }

    @Test
    fun testConnectionAndSignInKeepResultsSeparateAndBusyDisablesSyncSwitch() = runTest(dispatcher) {
        val setup = StorytellerSetup(
            address = "https://storyteller.example",
            signedIn = true,
            serverId = "srv-1",
            syncEnabled = true,
        )

        // Test connection error shows only on the Test connection row, not on inline Sign in.
        val afterTestFail = rows(
            StorytellerPageData(
                setup = setup,
                reauthRequested = true,
                authMode = StorytellerAuthMode.Token,
                tested = StorytellerTestResult(
                    problem = StorytellerProblem.NotSecure,
                    field = StorytellerField.Address,
                    source = StorytellerTestSource.Test,
                ),
            ),
        )
        val testRowAfterTest = afterTestFail.filterIsInstance<SettingAction>().single { it.id == SettingIds.StorytellerTest }
        val signInRowAfterTest = afterTestFail.filterIsInstance<SettingAction>().single { it.id == SettingIds.StorytellerSignIn }
        assertTrue(testRowAfterTest.alert)
        assertEquals("storyteller-problem-not-secure", (testRowAfterTest.value as SettingText.Key).id)
        assertFalse(signInRowAfterTest.alert)
        assertEquals("storyteller-sign-in-hint", (signInRowAfterTest.value as SettingText.Key).id)

        // Sign-in validation error shows only on the inline Sign in row, not on Test connection.
        val afterSignInFail = rows(
            StorytellerPageData(
                setup = setup,
                reauthRequested = true,
                authMode = StorytellerAuthMode.Token,
                tested = StorytellerTestResult(
                    problem = null,
                    field = StorytellerField.Token,
                    message = key("storyteller-token-required"),
                    source = StorytellerTestSource.SignIn,
                ),
            ),
        )
        val testRowAfterSignIn = afterSignInFail.filterIsInstance<SettingAction>().single { it.id == SettingIds.StorytellerTest }
        val signInRowAfterSignIn = afterSignInFail.filterIsInstance<SettingAction>().single { it.id == SettingIds.StorytellerSignIn }
        assertFalse(testRowAfterSignIn.alert)
        assertEquals("storyteller-test-hint", (testRowAfterSignIn.value as SettingText.Key).id)
        assertTrue(signInRowAfterSignIn.alert)
        assertEquals("storyteller-token-required", (signInRowAfterSignIn.value as SettingText.Key).id)

        // Busy disables the position sync switch so it can't visually snap back while a request runs.
        val busyRows = rows(StorytellerPageData(setup = setup, busy = true))
        val syncSwitch = busyRows.filterIsInstance<SettingSwitch>().single { it.id == SettingIds.StorytellerSyncOn }
        assertFalse(syncSwitch.enabled)

        // ViewModel tags Test vs SignIn sources and keeps re-auth open after a NotAllowed test.
        val core = FakeVersoCore()
        core.storyteller.setup.value = setup
        core.storyteller.testConnectionAnswer = StorytellerAnswer(StorytellerProblem.NotAllowed)
        val vm = StorytellerSettingsViewModel(core)
        advanceUntilIdle()

        vm.onChoice(SettingIds.StorytellerAuthMode, StorytellerAuthMode.Token.value)
        vm.testConnection()
        advanceUntilIdle()
        assertEquals(StorytellerTestSource.Test, vm.state.value.tested?.source)
        assertTrue(vm.state.value.reauthRequested)

        vm.signIn("   ")
        advanceUntilIdle()
        assertEquals(StorytellerTestSource.SignIn, vm.state.value.tested?.source)
        assertTrue(vm.state.value.reauthRequested)

        vm.signOut()
        advanceUntilIdle()
        assertFalse(vm.state.value.reauthRequested)
    }
}
