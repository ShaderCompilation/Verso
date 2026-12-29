package app.versoreader.shared.home

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.HomeBook
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LibraryQuery
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.LibrarySort
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.StatsHome
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.library.MergedRefresh
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.emptyFlow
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
    /** The library holds exactly one book; false until that is known. */
    val singleBook: Boolean = false,
    /** Home's weekly statistics card, once loaded; null while the first request is in flight. */
    val reading: StatsHome? = null,
    /** Home's global search state. */
    val search: HomeSearchState = HomeSearchState(),
) {
    /** Home offers to add a book only when the library has nothing else to read. */
    val offersAnotherBook: Boolean get() = current != null && others.isEmpty() && singleBook
}

/** A partial listing may still be empty although the install has books. */
private fun LibrarySnapshot.knownBooks(): Boolean? = if (books.isEmpty() && partial) null else books.isNotEmpty()

/** A partial listing of one book or none doesn't say how many there are. */
private fun LibrarySnapshot.knownSingleBook(): Boolean? = if (books.size <= 1 && partial) null else books.size == 1

class HomeViewModel(
    private val core: VersoCore,
    /** [AudioPlayer.saves][app.versoreader.shared.core.AudioPlayer.saves]. */
    listened: Flow<String> = emptyFlow(),
    /** [SettingsStore.goalCounting][app.versoreader.shared.settings.SettingsStore.goalCounting]. */
    goalCounting: Flow<Boolean> = emptyFlow(),
    /** [SettingsStore.settings][app.versoreader.shared.settings.SettingsStore.settings]. */
    settings: Flow<PhoneSettings?> = emptyFlow(),
) : ViewModel() {
    val crash = CrashPrompt(core.reports, settings, viewModelScope)

    private val _state = MutableStateFlow(
        HomeUiState(
            current = core.library.homeSnapshot.value?.current,
            others = core.library.homeSnapshot.value?.others.orEmpty(),
            hasBooks = core.library.librarySnapshot.value?.knownBooks(),
            singleBook = core.library.librarySnapshot.value?.knownSingleBook() ?: false,
        ),
    )
    val state: StateFlow<HomeUiState> = _state.asStateFlow()

    private var scan: LinkedScan? = null
    private var dismissed = false
    private var readingJob: Job? = null
    private var searchJob: Job? = null
    private var searchListingJob: Job? = null
    private var searchSequence = 0L
    private val searchChanges = MergedRefresh(viewModelScope, ::refreshSearch)

    init {
        viewModelScope.launch {
            core.library.homeSnapshot.collect { home ->
                _state.update {
                    it.copy(
                        current = home?.current,
                        others = home?.others.orEmpty(),
                    )
                }
                searchChanged()
            }
        }
        viewModelScope.launch {
            core.library.librarySnapshot.collect { snapshot ->
                _state.update {
                    it.copy(
                        hasBooks = snapshot?.knownBooks() ?: it.hasBooks,
                        singleBook = snapshot?.knownSingleBook() ?: it.singleBook,
                    )
                }
                searchChanged()
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.library.libraryEvents.collect { event ->
                when (event) {
                    LibraryEvent.BooksEdited,
                    LibraryEvent.BooksDeleted,
                    -> searchChanged()
                    else -> {}
                }
            }
        }
        viewModelScope.launch {
            core.linked.linkedScan.collect(::onScan)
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
        // Listening is saved at every pause and jump, and a close may tell of it twice.
        val saved = MergedRefresh(viewModelScope, ::refreshReading)
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) { listened.collect { saved.request() } }
        // The first value is the setting as loaded, which the card already follows.
        viewModelScope.launch {
            goalCounting.drop(1).collect { refreshReading() }
        }
        val initial = core.stats.changes.value
        viewModelScope.launch {
            core.stats.changes.collect { if (it != initial) refreshReading() }
        }
    }

    /** Asks the stats worker for Home's current week and goal. */
    fun refreshReading() {
        readingJob?.cancel()
        readingJob = viewModelScope.launch {
            val home = core.stats.home() ?: return@launch
            _state.update { it.copy(reading = home) }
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

    private fun searchChanged() {
        if (_state.value.search.active) searchChanges.request()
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
            val listing = core.library.libraryListing(query, LibraryQuerySource.Home) ?: return@launch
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
