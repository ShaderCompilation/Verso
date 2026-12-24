package app.versoreader.shared.reader

import app.versoreader.shared.core.LookupDictionary
import app.versoreader.shared.core.LookupEntry
import app.versoreader.shared.core.LookupMatch
import app.versoreader.shared.core.LookupResult
import app.versoreader.shared.core.LookupState
import app.versoreader.shared.core.OnlineError
import app.versoreader.shared.core.OnlineEvent
import app.versoreader.shared.core.OnlineTool
import app.versoreader.shared.core.OnlineTranslation
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.core.TranslationResult
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.test.FakeOnlineLookups.Translation
import app.versoreader.shared.test.FakePageDecoder
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeSharing
import app.versoreader.shared.test.FakeVersoCore
import androidx.lifecycle.viewModelScope
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain

@OptIn(ExperimentalCoroutinesApi::class)
class ReaderTranslationTest {
    private val dispatcher = StandardTestDispatcher()
    private val core = FakeVersoCore()
    private lateinit var viewModel: ReaderViewModel
    private lateinit var session: FakeReaderSession
    private val settings = SettingsStore(core)

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private val online get() = core.online

    private val tool get() = viewModel.translation.value!!

    private fun TestScope.openCard(text: String) {
        viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = settings)
        viewModel.open("book", ReaderScreen(400, 600, 160))
        advanceUntilIdle()
        session = core.reader.value as FakeReaderSession
        select(text)
    }

    private fun TestScope.select(text: String) {
        session.showSelection(testSelection(text))
        advanceUntilIdle()
        viewModel.lookupSelection()
        advanceUntilIdle()
    }

    private fun TestScope.show(tab: LookupTool) {
        viewModel.showLookupTab(tab, "fr")
        advanceUntilIdle()
    }

    private fun TestScope.openTranslation() = show(LookupTool.Translate)

    private fun TestScope.translate() {
        viewModel.translate()
        advanceUntilIdle()
    }

    private suspend fun TestScope.answer(id: Long, result: TranslationResult) {
        online.events.emit(OnlineEvent.Translation(id, result))
        advanceUntilIdle()
    }

    private fun done(text: String) = TranslationResult.Done(
        OnlineTranslation(text, "en", false, TranslationProvider.Google, null),
    )

    private fun failed(error: OnlineError) = TranslationResult.Failed(error, retryable = false)

    @Test
    fun backFromATextAnotherTabBroughtDoesNotReplaceIt() = runTest(dispatcher) {
        openCard("boats")
        openTranslation()
        viewModel.editTranslation("The boats left at dawn")
        show(LookupTool.Dictionary)
        assertEquals("The boats left at dawn", viewModel.state.value.lookup?.query)
        viewModel.onSystemBack()
        advanceUntilIdle()
        assertEquals("boats", viewModel.state.value.lookup?.query)
        openTranslation()
        assertEquals("The boats left at dawn", tool.text)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theTextIsSentOnceWhenItsTabOpensAndNeverWhileTyping() = runTest(dispatcher) {
        openCard("boats")
        viewModel.showLookupTab(LookupTool.Translate, "fr")
        show(LookupTool.Dictionary)
        assertEquals(emptyList(), online.translations, "left before the languages were read")
        openTranslation()
        assertEquals(listOf("boats"), online.translations.map { it.text })
        show(LookupTool.Dictionary)
        openTranslation()
        viewModel.editTranslation("ship")
        advanceUntilIdle()
        assertEquals(1, online.translations.size)
        assertTrue(tool.offersSend)

        settings.edit { it.copy(translateLanguage = "en") }
        advanceUntilIdle()
        assertNull(tool.asked, "the answer was in the old language")
        assertEquals(1, online.translations.size)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun openingTranslationSettingsDropsASendStillWaiting() = runTest(dispatcher) {
        openCard("boats")
        viewModel.showLookupTab(LookupTool.Translate, "fr")
        viewModel.manageDictionaries()
        advanceUntilIdle()
        viewModel.setAppScreenCovered(false)
        advanceUntilIdle()
        assertEquals(emptyList(), online.translations)
        assertTrue(tool.offersSend)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTextFromAnotherTabAndARestoredOneAreSent() = runTest(dispatcher) {
        openCard("boats")
        viewModel.lookupText("boat")
        advanceUntilIdle()
        openTranslation()
        assertEquals("boat", tool.text)
        viewModel.editTranslation("ship")
        show(LookupTool.Wikipedia)
        assertEquals(listOf("ship" to "en"), online.searches)
        viewModel.searchWikipedia("sail")
        openTranslation()
        assertEquals("sail", tool.text)

        viewModel.restoreTranslationText()
        advanceUntilIdle()
        assertEquals(listOf("boat", "sail", "boats"), online.translations.map { it.text })
        assertFalse(tool.offersSend)
        show(LookupTool.Dictionary)
        assertEquals("boats", viewModel.state.value.lookup?.query)
        assertEquals(1, viewModel.state.value.lookup?.visits?.size, "the selected text again, not a new entry")
        assertEquals("boats", viewModel.annotations.value.selection?.text)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theToolsStartFromTheMatchedPhraseWhichIsNoEdit() = runTest(dispatcher) {
        openCard("gave")
        core.dictionaries.lookupResults.emit(matched(requestId = 1, query = "gave up"))
        advanceUntilIdle()
        val card = { viewModel.state.value.lookup!! }
        assertEquals("gave up", card().query)
        assertFalse(card().changed)

        show(LookupTool.Wikipedia)
        assertEquals(listOf("gave up" to "en"), online.searches)
        openTranslation()
        assertEquals("gave up", tool.text)
        assertEquals("gave up", online.translations.single().text)
        viewModel.editTranslation("give")
        viewModel.restoreTranslationText()
        assertEquals("gave up", tool.text)
        show(LookupTool.Dictionary)
        assertEquals(listOf("gave"), core.dictionaries.lookups, "nothing was edited")

        viewModel.lookupText("water")
        viewModel.restoreLookup()
        assertEquals("gave up", card().query)
        viewModel.noteLookup()
        val target = viewModel.annotations.value.noteEditor?.target as ReaderNoteTarget.NewHighlight
        assertEquals("gave", target.quotation, "Highlight and Note stay on the held word")
        viewModel.viewModelScope.cancel()
    }

    private fun matched(requestId: Long, query: String) = LookupResult(
        requestId = requestId,
        query = "gave",
        state = LookupState.Found,
        complete = true,
        preparing = null,
        dictionary = LookupDictionary("Alpha", "Alpha", null, listOf(LookupEntry("give up", emptyList()))),
        matches = listOf(LookupMatch("Alpha", "Alpha", query, listOf("give up"))),
        error = null,
    )

    @Test
    fun theTargetIsSavedAndTheSourceHoldsForThisSelectionOnly() = runTest(dispatcher) {
        openCard("boats")
        openTranslation()
        assertEquals("fr", tool.target, "the app's language until one is chosen")
        assertNull(core.settings.phoneSettings?.translateLanguage)
        viewModel.chooseTranslationSource("fr")
        viewModel.chooseTranslationTarget("en")
        advanceUntilIdle()
        viewModel.chooseTranslationProvider(TranslationProvider.DeepL)
        advanceUntilIdle()
        assertEquals(
            List(2) { TranslationProvider.Google } + TranslationProvider.DeepL,
            online.translations.map { it.provider },
        )
        viewModel.editTranslation("boat")
        viewModel.chooseTranslationProvider(TranslationProvider.Google)
        advanceUntilIdle()
        assertEquals(3, online.translations.size, "a text still being written isn't sent")

        show(LookupTool.Dictionary)
        openTranslation()
        assertEquals("fr", tool.source)
        viewModel.dismissLookup()
        select("tide")
        openTranslation()
        assertNull(tool.source)
        assertEquals("en", tool.target)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun onlyTheNewestRequestIsAnsweredAndNoneAfterClosing() = runTest(dispatcher) {
        openCard("boats")
        openTranslation()
        viewModel.chooseTranslationSource("en")
        advanceUntilIdle()
        answer(1, done("old"))
        assertNull(tool.asked?.result)
        answer(2, done("bateaux"))
        assertEquals(done("bateaux"), tool.asked?.result)

        viewModel.dismissLookup()
        advanceUntilIdle()
        answer(2, done("bateaux"))
        assertNull(viewModel.translation.value)
        assertEquals(listOf(OnlineTool.Translation), online.cancelled)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aRemovedKeyTakesItsRefusalWithItAndRetryAsksAgain() = runTest(dispatcher) {
        core.credentials.setDeepLKey("key:fx")
        openCard("boats")
        openTranslation()
        assertEquals(true, tool.hasKey)
        answer(1, failed(OnlineError.KeyRejected))
        core.credentials.removeDeepLKey()
        advanceUntilIdle()
        assertEquals(false, tool.hasKey)
        assertNull(tool.asked)

        translate()
        answer(2, TranslationResult.Failed(OnlineError.Offline, retryable = true))
        viewModel.retryTranslation()
        advanceUntilIdle()
        answer(3, done("bateaux"))
        assertEquals(3, online.translations.size)
        assertEquals(done("bateaux"), tool.asked?.result)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aLongTextIsShortenedOnlyWhenChosen() = runTest(dispatcher) {
        openCard("a passage. and more of it")
        online.shortened = "a passage."
        openTranslation()
        answer(1, failed(OnlineError.TooLong(4001, 4000)))
        assertEquals("a passage.", tool.asked?.shortened)
        assertEquals(1, online.translations.size)

        viewModel.translateShortened()
        advanceUntilIdle()
        assertEquals(Translation("a passage.", null, "fr", TranslationProvider.Google), online.translations.last())
        show(LookupTool.Dictionary)
        assertEquals("a passage. and more of it", viewModel.state.value.lookup?.query)
        viewModel.viewModelScope.cancel()
    }
}
