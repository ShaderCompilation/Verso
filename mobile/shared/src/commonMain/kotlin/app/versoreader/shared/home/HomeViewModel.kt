package app.versoreader.shared.home

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BookAction
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.HomeBook
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LibraryQuery
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LibrarySort
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.core.StatsEvent
import app.versoreader.shared.core.StatsHome
import app.versoreader.shared.core.VersoCore
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Home's global search over the library; its queries use the Home bridge lane. */
data class HomeSearchState(
    val active: Boolean = false,
    val query: String = "",
    /** Matching books; null while the first listing is in flight. */
    val books: List<BookItem>? = null,
)

data class HomeUiState(
    val current: HomeBook? = null,
    val others: List<HomeBook> = emptyList(),
    /** The last asked-for scan couldn't save its result. Unreadable books are the status line's. */
    val discoveryFailed: Boolean = false,
    /** Whether the library has any book; null until that is known, so a start never claims it is empty. */
    val hasBooks: Boolean? = null,
    /** Home's weekly statistics card, once loaded; null while the first request is in flight. */
    val reading: StatsHome? = null,
    /** Home's global search state. */
    val search: HomeSearchState = HomeSearchState(),
)

/** A partial listing may still be empty although the install has books. */
private fun LibrarySnapshot.knownBooks(): Boolean? = if (books.isEmpty() && partial) null else books.isNotEmpty()

class HomeViewModel(private val core: VersoCore) : ViewModel() {
    private val _state = MutableStateFlow(
        HomeUiState(
            current = core.homeSnapshot.value?.current,
            others = core.homeSnapshot.value?.others.orEmpty(),
            hasBooks = core.librarySnapshot.value?.knownBooks(),
        ),
    )
    val state: StateFlow<HomeUiState> = _state.asStateFlow()

    private var scan: LinkedScan? = null
    private var dismissed = false
    private var latestReadingRequest = 0L
    private var searchJob: Job? = null
    private var searchListingJob: Job? = null
    private var searchSequence = 0L

    init {
        viewModelScope.launch {
            core.homeSnapshot.collect { home ->
                _state.update {
                    it.copy(
                        current = home?.current,
                        others = home?.others.orEmpty(),
                    )
                }
                if (_state.value.search.active) refreshSearch()
            }
        }
        viewModelScope.launch {
            core.librarySnapshot.collect { snapshot ->
                _state.update { it.copy(hasBooks = snapshot?.knownBooks() ?: it.hasBooks) }
                if (_state.value.search.active) refreshSearch()
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.libraryEvents.collect { event ->
                when (event) {
                    is LibraryEvent.Action,
                    is LibraryEvent.Undo,
                    is LibraryEvent.Deleted,
                    -> if (_state.value.search.active) refreshSearch()
                    else -> {}
                }
            }
        }
        viewModelScope.launch {
            core.linkedScan.collect(::onScan)
        }
        // A book flushes its reading when it closes.
        viewModelScope.launch {
            var open = core.reader.value != null
            core.reader.collect { session ->
                val closed = open && session == null
                open = session != null
                if (closed) refreshReading()
            }
        }
        viewModelScope.launch {
            core.statsEvents.collect { event ->
                if (event is StatsEvent.Home && event.requestId >= latestReadingRequest) {
                    latestReadingRequest = event.requestId
                    _state.update { it.copy(reading = event.home) }
                }
            }
        }
    }

    /** Asks the stats worker for Home's current week and goal, off the UI and bridge threads. */
    fun refreshReading() {
        viewModelScope.launch {
            val id = core.requestStatsHome() ?: return@launch
            latestReadingRequest = maxOf(latestReadingRequest, id)
        }
    }

    /** Applies one shared status, pin or hide action through the core. */
    fun applyBookAction(action: BookAction, ids: List<String>) {
        if (ids.isEmpty()) return
        viewModelScope.launch {
            core.applyBookAction(action, ids)
        }
    }

    /** Undoes the action request through the core; an older request does nothing. */
    fun undoBookAction(actionRequestId: Long) {
        viewModelScope.launch {
            core.undoBookAction(actionRequestId)
        }
    }

    /** Opens Home's search, global across the library and independent of Library queries. */
    fun openSearch() {
        searchJob?.cancel()
        searchJob = null
        searchListingJob?.cancel()
        searchListingJob = null
        searchSequence++
        _state.update { it.copy(search = HomeSearchState(active = true, books = null)) }
        refreshSearch()
    }

    fun closeSearch() {
        searchJob?.cancel()
        searchJob = null
        searchListingJob?.cancel()
        searchListingJob = null
        searchSequence++
        _state.update { it.copy(search = HomeSearchState()) }
    }

    fun setSearchQuery(query: String) {
        if (!_state.value.search.active) return
        _state.update { it.copy(search = it.search.copy(query = query)) }
        // Drop replies for the previous text at once, then debounce the next listing.
        searchSequence++
        searchListingJob?.cancel()
        searchListingJob = null
        searchJob?.cancel()
        searchJob = viewModelScope.launch {
            delay(QUERY_DEBOUNCE_MS)
            searchJob = null
            refreshSearch()
        }
    }

    private fun refreshSearch() {
        val search = _state.value.search
        if (!search.active) return
        searchJob?.cancel()
        searchJob = null
        searchListingJob?.cancel()
        val sequence = ++searchSequence
        val query = LibraryQuery(
            query = search.query,
            sort = LibrarySort.Title,
            browse = LibraryBrowse.AllBooks,
        )
        searchListingJob = viewModelScope.launch {
            val listing = core.libraryListing(query, LibraryQuerySource.Home) ?: return@launch
            if (sequence != searchSequence) return@launch
            _state.update { current ->
                if (!current.search.active || current.search.query != query.query) {
                    current
                } else {
                    current.copy(search = current.search.copy(books = listing.books))
                }
            }
        }
    }

    /** The user opened Files and discovery from Home's discovery notice. */
    fun onDiscoveryOpened() {
        dismissed = true
        publish()
    }

    private fun onScan(next: LinkedScan) {
        val wasRunning = scan?.running == true
        scan = next
        if (next.running && !wasRunning) dismissed = false
        publish()
    }

    private fun publish() {
        val current = scan
        val failed = current != null && !current.running && !current.automatic &&
            current.error != null && !dismissed
        _state.update { it.copy(discoveryFailed = failed) }
    }

    private companion object {
        const val QUERY_DEBOUNCE_MS = 150L
    }
}
