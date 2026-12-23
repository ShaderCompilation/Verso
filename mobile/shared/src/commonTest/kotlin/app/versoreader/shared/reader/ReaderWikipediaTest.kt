package app.versoreader.shared.reader

import app.versoreader.shared.core.OnlineError
import app.versoreader.shared.core.OnlineEvent
import app.versoreader.shared.core.OnlineTool
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.WikiHit
import app.versoreader.shared.core.WikipediaResult
import app.versoreader.shared.test.FakePageDecoder
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeSharing
import app.versoreader.shared.test.FakeVersoCore
import androidx.lifecycle.viewModelScope
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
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
class ReaderWikipediaTest {
    private val dispatcher = StandardTestDispatcher()
    private val core = FakeVersoCore()
    private lateinit var viewModel: ReaderViewModel

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private val online get() = core.online

    private val visit get() = viewModel.wikipedia.value!!.current

    private fun TestScope.openCard(text: String): FakeReaderSession {
        viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        viewModel.open("book", ReaderScreen(400, 600, 160))
        advanceUntilIdle()
        val session = core.reader.value as FakeReaderSession
        session.showSelection(testSelection(text))
        advanceUntilIdle()
        viewModel.lookupSelection()
        advanceUntilIdle()
        return session
    }

    private fun TestScope.show(tab: LookupTool) {
        viewModel.showLookupTab(tab, "fr")
        advanceUntilIdle()
    }

    private suspend fun TestScope.answer(id: Long, result: WikipediaResult) {
        online.events.emit(OnlineEvent.Wikipedia(id, result))
        advanceUntilIdle()
    }

    private fun matches(vararg titles: String) =
        WikipediaResult.Matches(titles.map { WikiHit(it, null, "") }, suggestion = null)

    @Test
    fun nothingIsSentUntilAskedAndItStartsFromTheEditedWord() = runTest(dispatcher) {
        openCard("boats")
        viewModel.lookupText("boat")
        advanceUntilIdle()
        assertEquals(emptyList(), online.searches)

        show(LookupTool.Wikipedia)
        assertEquals(listOf("boat" to "en"), online.searches)
        assertEquals("boats", viewModel.annotations.value.selection?.text)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun onlyTheNewestRequestIsAnsweredAndNoneAfterClosing() = runTest(dispatcher) {
        openCard("mercury")
        show(LookupTool.Wikipedia)
        viewModel.searchWikipedia("venus")
        advanceUntilIdle()
        answer(1, matches("Mercury"))
        assertNull(visit.result, "the old search's answer is dropped")
        answer(2, matches("Venus"))
        assertEquals(matches("Venus"), visit.result)

        viewModel.dismissLookup()
        advanceUntilIdle()
        answer(2, matches("Venus"))
        assertNull(viewModel.wikipedia.value)
        assertEquals(listOf(OnlineTool.Wikipedia), online.cancelled)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun backGoesThroughItsHistoryAndTheHeightAndNeverToAnotherTab() = runTest(dispatcher) {
        openCard("mercury")
        viewModel.lookupText("planet")
        viewModel.setLookupFull(true)
        show(LookupTool.Wikipedia)
        answer(1, matches("Mercury (planet)"))
        viewModel.openWikipediaArticle("Mercury (planet)")
        advanceUntilIdle()
        answer(2, matches())
        viewModel.searchWikipedia("venus")
        advanceUntilIdle()

        viewModel.onSystemBack()
        assertEquals(WikipediaPage.Article("Mercury (planet)"), visit.page)
        viewModel.onSystemBack()
        assertEquals(matches("Mercury (planet)"), visit.result, "the answer is kept")
        assertEquals(2, online.searches.size, "Back asks for nothing")
        viewModel.onSystemBack()
        val lookup = viewModel.state.value.lookup!!
        assertEquals(LookupTool.Wikipedia to false, lookup.tab to lookup.full)
        assertEquals("planet", lookup.query, "the definition's own history stays")
        viewModel.onSystemBack()
        assertNull(viewModel.state.value.lookup)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTabKeepsItsContentAndALateAnswerDoesNotShowItAgain() = runTest(dispatcher) {
        openCard("mercury")
        show(LookupTool.Wikipedia)
        viewModel.searchWikipedia("venus")
        advanceUntilIdle()
        show(LookupTool.Dictionary)
        assertEquals("venus", viewModel.state.value.lookup?.query)
        answer(2, matches("Venus"))
        assertEquals(LookupTool.Dictionary, viewModel.state.value.lookup?.tab)

        show(LookupTool.Wikipedia)
        assertEquals(matches("Venus"), visit.result)
        assertEquals(2, online.searches.size, "nothing new was typed")

        viewModel.draftLookup("sea  air")
        show(LookupTool.Dictionary)
        assertEquals("sea air", viewModel.state.value.lookup?.query, "a word typed but not searched goes along")
        viewModel.lookupText("tide")
        show(LookupTool.Wikipedia)
        assertEquals("tide" to "en", online.searches.last(), "only the newest text is searched")
        assertEquals(3, online.searches.size)
        assertEquals(listOf("mercury", "venus", "sea air", "tide"), core.dictionaries.lookups)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTextOverTheLimitIsShortenedOnlyByChoice() = runTest(dispatcher) {
        online.shortened = "The first sentence."
        openCard("The first sentence. And much more.")
        show(LookupTool.Wikipedia)
        answer(1, WikipediaResult.Failed(OnlineError.TooLong(320, 300), retryable = false))
        assertEquals("The first sentence.", visit.shortened)
        assertEquals(1, online.searches.size)

        viewModel.searchShortenedWikipedia()
        advanceUntilIdle()
        assertEquals("The first sentence.", online.searches.last().first)
        show(LookupTool.Dictionary)
        assertEquals("The first sentence. And much more.", viewModel.state.value.lookup?.query)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun retryOfflineKeepsTheQueryAndTheBookKeepsItsLanguage() = runTest(dispatcher) {
        val session = openCard("mercury")
        show(LookupTool.Wikipedia)
        answer(1, WikipediaResult.Failed(OnlineError.Offline, retryable = true))
        viewModel.retryWikipedia()
        advanceUntilIdle()
        assertNull(visit.result)
        answer(2, matches("Mercury"))

        viewModel.chooseWikipediaLanguage("fr")
        advanceUntilIdle()
        assertEquals(listOf("mercury" to "en", "mercury" to "en", "mercury" to "fr"), online.searches)
        assertEquals("fr", session.languages?.wikipedia)

        viewModel.viewModelScope.cancel()
    }
}
