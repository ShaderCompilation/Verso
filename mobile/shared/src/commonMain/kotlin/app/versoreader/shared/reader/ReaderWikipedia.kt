package app.versoreader.shared.reader

import app.versoreader.shared.core.OnlineError
import app.versoreader.shared.core.OnlineEvent
import app.versoreader.shared.core.OnlineLanguage
import app.versoreader.shared.core.OnlineTool
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.core.WikipediaResult
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What one page of the Wikipedia tab asked for. */
sealed interface WikipediaPage {
    /** [text] is what other tabs take over: the whole text when [query] is a shortened one. */
    data class Search(val query: String, val text: String = query) : WikipediaPage
    data class Article(val title: String) : WikipediaPage
}

/** A page of the tab's history and its answer. */
data class WikipediaVisit(
    val id: Long,
    val page: WikipediaPage,
    /** Null while the answer is on its way. */
    val result: WikipediaResult? = null,
    /** The request couldn't be made at all. */
    val unavailable: Boolean = false,
    /** For a text over the limit: what the reader can choose to search instead. */
    val shortened: String? = null,
) {
    val answered: Boolean get() = result != null && result !is WikipediaResult.Failed
}

/** The card's Wikipedia tab. */
data class WikipediaUi(
    val visits: List<WikipediaVisit>,
    /** The Wikipedia asked; null until the book's is known. */
    val edition: String? = null,
    val editions: List<OnlineLanguage> = emptyList(),
    /** The Wikipedia in the book's language, if there is one. */
    val bookEdition: String? = null,
) {
    val current: WikipediaVisit get() = visits.last()

    private val search: WikipediaPage.Search
        get() = visits.asReversed().firstNotNullOf { it.page as? WikipediaPage.Search }

    /** The text searched for, as the field shows it. */
    val query: String get() = search.query

    /** The text the other tabs take over. */
    val text: String get() = search.text
}

/** Each page keeps its article, so the history is short. */
internal const val MAX_WIKIPEDIA_VISITS = 10

/**
 * The Wikipedia tab of the lookup card. Something is sent only by [open],
 * [search], [openArticle], [chooseEdition] and [retry]; Back shows the answers
 * it already has. An answer is taken only for the newest request.
 */
internal class ReaderWikipediaController(
    private val core: VersoCore,
    private val scope: CoroutineScope,
    private val logDebug: (String) -> Unit,
) {
    private val _ui = MutableStateFlow<WikipediaUi?>(null)

    /** Null until the tab is first shown. */
    val ui: StateFlow<WikipediaUi?> = _ui.asStateFlow()

    private var session: ReaderSession? = null
    private var nextVisit = 0L
    private val requests = ReaderOnlineRequests<WikipediaResult>(core, scope, OnlineTool.Wikipedia, logDebug)

    init {
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.online.events.collect { if (it is OnlineEvent.Wikipedia) requests.answer(it.requestId, it.result) }
        }
    }

    fun open(query: String, session: ReaderSession) {
        if (_ui.value != null) return
        this.session = session
        _ui.value = WikipediaUi(listOf(visit(WikipediaPage.Search(query))))
        send()
    }

    /** Searches for [text]; a page without an answer gives its place up. */
    fun search(text: String) {
        val ui = _ui.value ?: return
        val query = lookupQuery(text)
        val page = ui.current.page
        val same = page is WikipediaPage.Search && page.query == query
        if (query.isEmpty() || same && ui.current.answered) return
        push(WikipediaPage.Search(query))
    }

    /** Searches the shortened text the reader was shown. It stays out of the other tabs. */
    fun searchShortened() {
        val ui = _ui.value ?: return
        push(WikipediaPage.Search(ui.current.shortened ?: return, ui.text))
    }

    fun openArticle(title: String) {
        if (_ui.value == null) return
        push(WikipediaPage.Article(title))
    }

    /** Repeats the search in another Wikipedia, which the book remembers. */
    fun chooseEdition(code: String) {
        val ui = _ui.value ?: return
        if (ui.edition == null || ui.edition == code) return
        session?.setWikipediaLanguage(code)
        // The articles behind belong to the other language.
        val page = WikipediaPage.Search(ui.query, ui.text)
        _ui.value = ui.copy(edition = code, visits = listOf(visit(page)))
        send()
    }

    fun retry() {
        val ui = _ui.value ?: return
        if (ui.current.result == null && !ui.current.unavailable) return
        updateCurrent { WikipediaVisit(it.id, it.page) }
        send()
    }

    /** To the page before; false when there is none. */
    fun back(): Boolean {
        val ui = _ui.value ?: return false
        if (ui.visits.size == 1) return false
        requests.stop()
        _ui.value = ui.copy(visits = ui.visits.dropLast(1))
        return true
    }

    /** The card closed. */
    fun close() {
        if (_ui.value == null) return
        requests.stop()
        _ui.value = null
        session = null
    }

    private fun visit(page: WikipediaPage) = WikipediaVisit(++nextVisit, page)

    private fun push(page: WikipediaPage) {
        val ui = _ui.value ?: return
        val kept = if (ui.current.answered) ui.visits else ui.visits.dropLast(1)
        // An article has no hits to open another from, so a search always stays.
        _ui.value = ui.copy(visits = (kept + visit(page)).takeLast(MAX_WIKIPEDIA_VISITS))
        send()
    }

    /** Asks for the current page. */
    private fun send() {
        val asking = session
        requests.send(
            ask = ask@{ current ->
                var ui = _ui.value ?: return@ask null
                if (ui.edition == null) {
                    val languages = asking?.onlineLanguages()
                    val editions = core.online.wikipediaEditions()
                    if (!current()) return@ask null
                    ui = _ui.value?.copy(
                        edition = languages?.wikipedia,
                        bookEdition = languages?.bookWikipedia,
                        editions = editions,
                    ) ?: return@ask null
                    _ui.value = ui
                }
                val edition = ui.edition ?: return@ask null
                when (val page = ui.current.page) {
                    is WikipediaPage.Search -> core.online.wikipedia(page.query, edition)
                    is WikipediaPage.Article -> core.online.article(page.title, edition)
                }
            },
            unavailable = { updateCurrent { it.copy(unavailable = true) } },
            answered = ::show,
        )
    }

    private fun show(result: WikipediaResult) {
        updateCurrent { it.copy(result = result) }
        val error = (result as? WikipediaResult.Failed)?.error as? OnlineError.TooLong ?: return
        val ui = _ui.value ?: return
        val visit = ui.current
        val page = visit.page as? WikipediaPage.Search ?: return
        scope.launch {
            val shortened = requests.attempt("shortening ${error.length} characters") {
                core.online.shorten(page.query, OnlineTool.Wikipedia)
            } ?: return@launch
            _ui.update { now ->
                if (now?.current?.id != visit.id) return@update now
                now.copy(visits = now.visits.dropLast(1) + now.current.copy(shortened = shortened))
            }
        }
    }

    private fun updateCurrent(change: (WikipediaVisit) -> WikipediaVisit) {
        _ui.update { ui -> ui?.copy(visits = ui.visits.dropLast(1) + change(ui.current)) }
    }
}
