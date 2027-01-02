package app.versoreader.shared.library

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BookDetails
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.CollectionResult
import app.versoreader.shared.core.CollectionSummary
import app.versoreader.shared.core.DeleteResult
import app.versoreader.shared.core.DetailsConsumer
import app.versoreader.shared.core.LibraryBrowse
import app.versoreader.shared.core.LibraryEvent
import app.versoreader.shared.core.LibraryGroup
import app.versoreader.shared.core.LibraryGroupSort
import app.versoreader.shared.core.LibraryMediaFilter
import app.versoreader.shared.core.LibraryQuery
import app.versoreader.shared.core.LibraryQuerySource
import app.versoreader.shared.core.LibrarySort
import app.versoreader.shared.core.LinkedFileChange
import app.versoreader.shared.core.LinkedFileEdit
import app.versoreader.shared.core.LinkedFileTarget
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.traced
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

enum class LibraryViewMode { Grid, List }

/** One step of a Library tab's nested path: a folder, group or series. */
data class LibrarySegment(val key: String, val name: String)

/** A list's remembered first visible item, used when returning to a view. */
data class LibraryPosition(val index: Int = 0, val offset: Int = 0)

/** One Library tab's cached listing, kept so tab switches and refreshes don't blank the screen. */
data class LibraryTabListing(
    /** The tab's books; null until its first listing arrives. */
    val books: List<BookItem>? = null,
    val groups: List<LibraryGroup> = emptyList(),
    /** Books are in series order rather than the shared book sort. */
    val seriesOrder: Boolean = false,
    /** Folders: the core-resolved folder path, including a single root shown at the top. */
    val currentFolder: String? = null,
)

private data class LibraryViewOrigin(
    val browse: LibraryBrowse,
    val path: List<LibrarySegment>,
    val paths: Map<LibraryBrowse, List<LibrarySegment>>,
    val sort: LibrarySort,
    val groupSort: LibraryGroupSort,
    val groupSorts: Map<LibraryBrowse, LibraryGroupSort>,
    val searchActive: Boolean,
    val query: String,
    val searchAll: Boolean,
)

private data class DetailsOrigin(val fromHome: Boolean, val view: LibraryViewOrigin)

private data class DetailsDrill(
    val targetBrowse: LibraryBrowse,
    val targetPath: List<LibrarySegment>,
    val origin: DetailsOrigin,
    val detailsBook: BookItem,
    val details: BookDetails?,
    val detailsLoading: Boolean,
)

private fun LibraryBrowse.rewriteFolders(path: List<LibrarySegment>, edits: List<LinkedFileEdit>) =
    if (this == LibraryBrowse.Folders) rewriteFolderPath(path, edits) else path

private fun DetailsOrigin.rewriteFolders(edits: List<LinkedFileEdit>) = copy(
    view = view.copy(
        path = view.browse.rewriteFolders(view.path, edits),
        paths = view.paths.mapValues { (browse, path) -> browse.rewriteFolders(path, edits) },
    ),
)

private fun LibraryUiState.viewOrigin() = LibraryViewOrigin(
    browse = browse,
    path = path,
    paths = paths,
    sort = sort,
    groupSort = groupSort,
    groupSorts = groupSorts,
    searchActive = searchActive,
    query = query,
    searchAll = searchAll,
)

@Immutable
data class LibraryUiState(
    /** The visible books; null until the first listing arrives. */
    val books: List<BookItem>? = null,
    val groups: List<LibraryGroup> = emptyList(),
    /**
     * Counts listing replies adopted by the view this state draws, even when the rows are unchanged.
     * In a tab's page it is that tab's count from [tabRevisions].
     */
    val listingRevision: Long = 0,
    /** Counts the top-level listings adopted for each tab, shown or preloaded. */
    val tabRevisions: Map<LibraryBrowse, Long> = emptyMap(),
    /** Counts book-sort changes across tabs, so the UI can reset scroll after a sort reply. */
    val sortRevision: Long = 0,
    /** Counts per-tab group-sort changes so sorting one tab doesn't scroll neighbouring pager tabs. */
    val groupSortRevisions: Map<LibraryBrowse, Long> = emptyMap(),
    /** Counts bulk book deletions across tabs so off-screen pager pages can reset lazily. */
    val bulkRevision: Long = 0,
    /** Each tab's cached top-level listing, keyed by tab, for instant switching and the Library pager. */
    val tabListings: Map<LibraryBrowse, LibraryTabListing> = emptyMap(),
    /** Layout for views that contain groups; independent from [bookLayout]. */
    val groupLayout: LibraryViewMode = LibraryViewMode.Grid,
    /** Layout for books-only views; independent from [groupLayout]. */
    val bookLayout: LibraryViewMode = LibraryViewMode.Grid,
    val browse: LibraryBrowse = LibraryBrowse.AllBooks,
    /** The current tab's nested path; empty at the top level. */
    val path: List<LibrarySegment> = emptyList(),
    /** Each tab keeps its own nested path while another tab is open. */
    val paths: Map<LibraryBrowse, List<LibrarySegment>> = emptyMap(),
    /** Folders: the core-resolved folder path, including a single root shown at the top. */
    val currentFolder: String? = null,
    val sort: LibrarySort = LibrarySort.Title,
    /** The kind of book every tab, group and search shows; saved in the phone settings. */
    val media: LibraryMediaFilter = LibraryMediaFilter.All,
    /** The current view's group sort; each tab keeps its own in [groupSorts]. */
    val groupSort: LibraryGroupSort = LibraryGroupSort.Name,
    val groupSorts: Map<LibraryBrowse, LibraryGroupSort> = emptyMap(),
    /** Books are in series order rather than [sort]. */
    val seriesOrder: Boolean = false,
    val searchActive: Boolean = false,
    val query: String = "",
    /** Search the whole library instead of the current tab/path scope. */
    val searchAll: Boolean = false,
    /** The Library view was opened from Book Details; Back returns to Details. */
    val fromDetails: Boolean = false,
    val detailsBook: BookItem? = null,
    val details: BookDetails? = null,
    val detailsLoading: Boolean = false,
    /** Select mode for batch actions on books and groups. */
    val selectionActive: Boolean = false,
    val selectedBookIds: Set<String> = emptySet(),
    val selectedGroupKeys: Set<String> = emptySet(),
    /** Title of a book whose delete failed, shown in a snackbar until cleared. */
    val deleteFailedTitle: String? = null,
    /** Whether a Storyteller server is currently signed in (controls the Library shortcut). */
    val storytellerConfigured: Boolean = false,
) {
    /** The layout the current listing uses: a view with groups uses the group layout. */
    val viewMode: LibraryViewMode
        get() = if (!searchActive && groups.isNotEmpty()) groupLayout else bookLayout

    val selectedCount: Int
        get() = selectedBookIds.size + selectedGroupKeys.size

    /** The open collection's id when browsing inside a user collection. */
    val currentCollectionId: String?
        get() = if (browse == LibraryBrowse.Collections) path.firstOrNull()?.key else null

    /** The cached top-level listing for [tab], or an unloaded placeholder if not loaded yet. */
    fun tabListing(tab: LibraryBrowse): LibraryTabListing =
        tabListings[tab] ?: LibraryTabListing()

    /** Combined sort revision affecting [tab]: book sorts affect all tabs, group sorts only [tab]. */
    fun sortRevisionFor(tab: LibraryBrowse): Long = sortRevision + (groupSortRevisions[tab] ?: 0L)

    /** This state projected to [tab]'s top-level page for the Library tab pager. */
    fun pageState(tab: LibraryBrowse): LibraryUiState {
        val revision = tabRevisions[tab] ?: 0L
        if (tab == browse && path.isEmpty() && !searchActive) return contentState().copy(listingRevision = revision)
        val listing = tabListing(tab)
        return copy(
            browse = tab,
            path = emptyList(),
            books = listing.books,
            groups = listing.groups,
            seriesOrder = listing.seriesOrder,
            currentFolder = listing.currentFolder,
            groupSort = groupSorts[tab] ?: LibraryGroupSort.Name,
            searchActive = false,
            query = "",
            searchAll = false,
            selectionActive = false,
            selectedBookIds = emptySet(),
            selectedGroupKeys = emptySet(),
            listingRevision = revision,
        ).contentState()
    }

    /**
     * This state without what a page's list doesn't draw, so that a change to the rest leaves the
     * page equal and Compose skips it.
     */
    fun contentState(): LibraryUiState = copy(
        tabListings = emptyMap(),
        tabRevisions = emptyMap(),
        paths = emptyMap(),
        groupSorts = emptyMap(),
        groupSortRevisions = groupSortRevisions.filterKeys { it == browse },
        bulkRevision = 0,
        detailsBook = null,
        details = null,
        detailsLoading = false,
        fromDetails = false,
        deleteFailedTitle = null,
    )

    /** The folder that book and selection actions work in; null outside Folders and in search. */
    val actionFolder: String?
        get() = if (browse == LibraryBrowse.Folders && !searchActive) currentFolder else null

    /** The nested path for [tab]; empty at its top level. */
    fun pathFor(tab: LibraryBrowse): List<LibrarySegment> =
        if (tab == browse) path else paths[tab].orEmpty()

    /** The group sort for [tab]. */
    fun groupSortFor(tab: LibraryBrowse): LibraryGroupSort =
        if (tab == browse) groupSort else groupSorts[tab] ?: LibraryGroupSort.Name
}

/** Whether the top of this tab orders groups by its own group sort rather than the book sort. */
internal fun libraryUsesGroupSort(browse: LibraryBrowse, path: List<LibrarySegment>): Boolean =
    path.isEmpty() &&
        (browse == LibraryBrowse.Authors || browse == LibraryBrowse.Series ||
            browse == LibraryBrowse.Genres || browse == LibraryBrowse.Collections)

/** Other top-level tabs ordered by distance from [browse] (`+1, -1, +2, -2, …`), up to [maxDistance] away. */
internal fun preloadTabs(
    browse: LibraryBrowse,
    maxDistance: Int = LibraryBrowse.entries.lastIndex,
): List<LibraryBrowse> {
    val tabs = LibraryBrowse.entries
    val index = tabs.indexOf(browse)
    return buildList {
        for (distance in 1..maxDistance) {
            if (index + distance < tabs.size) add(tabs[index + distance])
            if (index - distance >= 0) add(tabs[index - distance])
        }
    }
}

/** The key for remembering a view's row and scroll position, matching the prototype. */
internal fun libraryViewKey(
    browse: LibraryBrowse,
    path: List<LibrarySegment>,
    hasGroups: Boolean,
    groupLayout: LibraryViewMode,
    bookLayout: LibraryViewMode,
    searchActive: Boolean = false,
    searchAll: Boolean = false,
): String {
    val pathKey = path.joinToString("\u001f") { it.key }
    if (searchActive) {
        val scope = if (searchAll) "all" else "here"
        return "search|${browse.name}|$pathKey|$scope|${bookLayout.name}"
    }
    val layout = if (hasGroups) groupLayout else bookLayout
    val kind = if (hasGroups) "groups" else "books"
    return "${browse.name}|$pathKey|${layout.name}|$kind"
}

internal fun LibraryUiState.viewKey(layout: LibraryViewMode = viewMode): String = libraryViewKey(
    browse = browse,
    path = path,
    hasGroups = groups.isNotEmpty(),
    groupLayout = if (!searchActive && groups.isNotEmpty()) layout else groupLayout,
    bookLayout = if (searchActive || groups.isEmpty()) layout else bookLayout,
    searchActive = searchActive,
    searchAll = searchAll,
)

class LibraryViewModel(
    private val core: VersoCore,
    private val settingsStore: SettingsStore,
) : ViewModel() {
    private val _state = MutableStateFlow(LibraryUiState())
    val state: StateFlow<LibraryUiState> = _state.asStateFlow()

    private var listingJob: Job? = null
    private var preloadJob: Job? = null
    private var queryJob: Job? = null
    private var collectionNamesJob: Job? = null
    private var listingSequence = 0L
    private var detailsSequence = 0L
    private var detailsOrigin: DetailsOrigin? = null
    private var drill: DetailsDrill? = null

    private val changes = MergedRefresh(viewModelScope, ::refreshChanged)
    /** The open details may be old, for the next [refreshChanged]. */
    private var detailsStale = false

    /** The user picked a filter, so a saved one that loads late no longer counts. */
    private var mediaPicked = false

    /** The library changed under an open book. */
    private var listingStale = false
    /** Distant tabs (`> 1` away) wait to preload until the user visits Library. */
    private var libraryVisited = false
    /** Tabs whose cached listing must be reloaded when shown or preloaded. */
    private val staleTabs = LibraryBrowse.entries.toMutableSet()
    /** Books being deleted, hidden until a snapshot leaves them out or their delete fails. */
    private val pendingDeletes = mutableSetOf<String>()

    /** Scroll positions by [viewKey]; kept out of state so scrolling doesn't recompose. */
    private val scrollPositions = mutableMapOf<String, LibraryPosition>()

    init {
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            val saved = settingsStore.load()?.libraryMedia ?: return@launch
            if (mediaPicked || saved == _state.value.media) return@launch
            // Before the first request it only has to be remembered; after it, one refresh is due anyway.
            if (showMedia(saved)) changes.request()
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.library.libraryEvents.collect { event -> onLibraryEvent(event) }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.storyteller.setup.collect { setup ->
                val configured = setup?.signedIn == true
                if (_state.value.storytellerConfigured != configured) {
                    _state.update { it.copy(storytellerConfigured = configured) }
                }
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.library.librarySnapshot.collect { snapshot ->
                if (snapshot == null) return@collect
                val present = snapshot.books.mapTo(HashSet()) { it.id }
                pendingDeletes.retainAll(present)
                if (!snapshot.partial) forgetDetails { it !in present }
                libraryChanged()
            }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            // Rust names the copies folder in the interface's language.
            core.strings.mapNotNull { it?.code }.distinctUntilChanged().drop(1)
                .collect { libraryChanged(details = true) }
        }
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.reader.collect { reader ->
                if (reader != null) {
                    cancelPreload()
                } else if (listingStale) {
                    refreshListing()
                } else if (listingJob?.isActive != true &&
                    !_state.value.searchActive &&
                    _state.value.path.isEmpty() &&
                    _state.value.books != null
                ) {
                    startPreload(listingSequence)
                }
            }
        }
    }

    private fun queryForTab(
        browse: LibraryBrowse,
        path: List<LibrarySegment>,
        sort: LibrarySort,
        groupSort: LibraryGroupSort,
        query: String = "",
        media: LibraryMediaFilter = _state.value.media,
    ): LibraryQuery {
        val folder: String?
        val group: String?
        val series: String?
        when (browse) {
            LibraryBrowse.AllBooks -> {
                folder = null
                group = null
                series = null
            }
            LibraryBrowse.Folders -> {
                folder = path.lastOrNull()?.key
                group = null
                series = null
            }
            LibraryBrowse.Authors, LibraryBrowse.Genres -> {
                folder = null
                group = path.getOrNull(0)?.key
                series = path.getOrNull(1)?.key
            }
            LibraryBrowse.Series, LibraryBrowse.Status, LibraryBrowse.Collections -> {
                folder = null
                group = path.getOrNull(0)?.key
                series = null
            }
        }
        return LibraryQuery(
            query = query,
            sort = sort,
            groupSort = groupSort,
            browse = browse,
            folder = folder,
            group = group,
            series = series,
            media = media,
        )
    }

    private fun queryFor(state: LibraryUiState): LibraryQuery =
        if (state.searchActive && state.searchAll) {
            LibraryQuery(
                query = state.query,
                sort = state.sort,
                groupSort = state.groupSort,
                browse = LibraryBrowse.AllBooks,
                group = null,
                media = state.media,
            )
        } else {
            queryForTab(
                browse = state.browse,
                path = state.path,
                sort = state.sort,
                groupSort = state.groupSort,
                query = if (state.searchActive) state.query else "",
                media = state.media,
            )
        }

    private fun needsLoad(state: LibraryUiState, tab: LibraryBrowse): Boolean =
        state.tabListings[tab]?.books == null || tab in staleTabs

    private fun cancelPreload() {
        preloadJob?.cancel()
        preloadJob = null
    }

    /**
     * Marks every tab stale and refreshes the current one, and the open details when [details] may
     * have changed, once for all changes that arrive together.
     */
    private fun libraryChanged(details: Boolean = false) {
        staleTabs += LibraryBrowse.entries
        // A reply from before the change must not count as fresh.
        listingSequence++
        listingJob?.cancel()
        cancelPreload()
        detailsStale = detailsStale || details
        changes.request()
    }

    private fun refreshChanged() {
        refreshListing()
        if (!detailsStale) return
        detailsStale = false
        _state.value.detailsBook?.let { reloadDetails(it.id) }
    }

    /**
     * Requests the current tab, but under an open book only once it closes (loaded or not): a large
     * listing holds up page turns, and a scan changes the library all the time.
     */
    private fun refreshListing() {
        queryJob?.cancel()
        queryJob = null
        cancelPreload()
        if (core.reader.value != null) {
            listingStale = true
            staleTabs += _state.value.browse
            return
        }
        listingStale = false
        val snapshot = _state.value
        val requestBrowse = snapshot.browse
        val requestPath = snapshot.path
        val requestSort = snapshot.sort
        val requestGroupSort = snapshot.groupSort
        val requestSearch = snapshot.searchActive
        val requestSearchAll = snapshot.searchAll
        val query = queryFor(snapshot)
        val sequence = ++listingSequence
        listingJob?.cancel()
        listingJob = viewModelScope.launch {
            val listing = core.library.libraryListing(query, LibraryQuerySource.Library) ?: return@launch
            if (sequence != listingSequence) return@launch
            var applied = false
            val cacheTopLevel = !requestSearch && requestPath.isEmpty()
            traced("verso.listing.apply") {
                val visible = listing.books.filterNot { it.id in pendingDeletes }
                val visibleBookIds = visible.mapTo(HashSet()) { it.id }
                val visibleGroupKeys = listing.groups.mapTo(HashSet()) { it.key }
                val tabListing = LibraryTabListing(
                    books = visible,
                    groups = listing.groups,
                    seriesOrder = listing.seriesOrder,
                    currentFolder = listing.folder,
                )
                _state.update { current ->
                    if (current.browse != requestBrowse || current.searchActive != requestSearch ||
                        // A collection's display name may have arrived while this listing was loading.
                        current.path.map { it.key } != requestPath.map { it.key } || current.sort != requestSort ||
                        current.groupSort != requestGroupSort || current.searchAll != requestSearchAll
                    ) {
                        return@update current
                    }
                    applied = true
                    // A nested group's listing contains its series sub-folders, not the group itself.
                    val prunedBooks = current.selectedBookIds.filterTo(LinkedHashSet()) { it in visibleBookIds }
                    val prunedGroups = current.selectedGroupKeys.filterTo(LinkedHashSet()) { it in visibleGroupKeys }
                    current.copy(
                        books = visible,
                        groups = listing.groups,
                        listingRevision = current.listingRevision + 1,
                        tabRevisions = if (cacheTopLevel) {
                            current.tabRevisions.raised(requestBrowse)
                        } else {
                            current.tabRevisions
                        },
                        seriesOrder = listing.seriesOrder,
                        currentFolder = listing.folder,
                        tabListings = if (cacheTopLevel) {
                            current.tabListings + (requestBrowse to tabListing)
                        } else {
                            current.tabListings
                        },
                        selectedBookIds = prunedBooks,
                        selectedGroupKeys = prunedGroups,
                    )
                }
            }
            if (applied && cacheTopLevel) {
                staleTabs.remove(requestBrowse)
                if (core.reader.value == null) startPreload(sequence)
            }
        }
    }

    /** Called once the user visits the Library tab, allowing distant tabs (`> 1` away) to preload. */
    fun onLibraryVisited() {
        if (libraryVisited) return
        libraryVisited = true
        if (core.reader.value == null &&
            listingJob?.isActive != true &&
            preloadJob?.isActive != true &&
            !_state.value.searchActive &&
            _state.value.path.isEmpty() &&
            _state.value.books != null
        ) {
            startPreload(listingSequence)
        }
    }

    /**
     * Preloads other top-level tabs' listings sequentially in distance order (`+1, -1, +2, -2, …`)
     * after the active tab replies, since the bridge keeps only one Library query in flight and
     * swiping always opens a tab at its top level. Tabs more than one away wait until Library is
     * visited so cold start on Home is unaffected. Any cancelled preload stays stale/unloaded and
     * is retried after the newer request completes.
     */
    private fun startPreload(sequence: Long) {
        cancelPreload()
        if (core.reader.value != null) return
        val current = _state.value
        if (current.searchActive || current.path.isNotEmpty()) return
        val initialLimit = if (libraryVisited) LibraryBrowse.entries.lastIndex else 1
        if (preloadTabs(current.browse, initialLimit).none { needsLoad(current, it) }) return
        preloadJob = viewModelScope.launch {
            val attempted = mutableSetOf<LibraryBrowse>()
            while (true) {
                if (sequence != listingSequence || core.reader.value != null) return@launch
                val snapshot = _state.value
                if (snapshot.searchActive || snapshot.path.isNotEmpty()) return@launch
                val maxDistance = if (libraryVisited) LibraryBrowse.entries.lastIndex else 1
                val target = preloadTabs(snapshot.browse, maxDistance)
                    .firstOrNull { it !in attempted && needsLoad(snapshot, it) }
                    ?: return@launch
                attempted += target
                val sort = snapshot.sort
                val groupSort = snapshot.groupSortFor(target)
                val query = queryForTab(target, emptyList(), sort, groupSort)
                val listing = core.library.libraryListing(query, LibraryQuerySource.Library) ?: return@launch
                if (sequence != listingSequence || core.reader.value != null) return@launch
                applyTabListing(target, sort, groupSort, listing)
            }
        }
    }

    private fun applyTabListing(
        target: LibraryBrowse,
        sort: LibrarySort,
        groupSort: LibraryGroupSort,
        listing: app.versoreader.shared.core.LibraryListing,
    ) = traced("verso.listing.apply") {
        val visible = listing.books.filterNot { it.id in pendingDeletes }
        val tabListing = LibraryTabListing(
            books = visible,
            groups = listing.groups,
            seriesOrder = listing.seriesOrder,
            currentFolder = listing.folder,
        )
        var applied = false
        _state.update { current ->
            if (current.browse == target && current.path.isEmpty()) return@update current
            if (current.sort != sort || current.groupSortFor(target) != groupSort) {
                return@update current
            }
            applied = true
            current.copy(
                tabListings = current.tabListings + (target to tabListing),
                tabRevisions = current.tabRevisions.raised(target),
            )
        }
        if (applied) staleTabs.remove(target)
    }

    private fun Map<LibraryBrowse, Long>.raised(tab: LibraryBrowse) = this + (tab to (this[tab] ?: 0L) + 1)

    private fun Map<LibraryBrowse, LibraryTabListing>.withoutBooks(ids: Set<String>): Map<LibraryBrowse, LibraryTabListing> =
        mapValues { (_, tab) ->
            val filtered = tab.books?.filterNot { it.id in ids }
            if (filtered === tab.books || filtered?.size == tab.books?.size) tab else tab.copy(books = filtered)
        }

    /** Shows the current kind of view, with groups or books only, as [mode]. */
    fun setViewMode(mode: LibraryViewMode) {
        _state.update {
            if (!it.searchActive && it.groups.isNotEmpty()) it.copy(groupLayout = mode) else it.copy(bookLayout = mode)
        }
    }

    /**
     * Switches to [browse]. Tapping a tab ([restorePath] = true) restores its saved nested path;
     * swiping to a tab ([restorePath] = false) opens it at its top level.
     */
    fun setBrowse(browse: LibraryBrowse, restorePath: Boolean = true) {
        val current = _state.value
        if (drill == null && browse == current.browse && !current.searchActive &&
            (restorePath || current.path.isEmpty())
        ) {
            return
        }
        if (drill != null) {
            drill = null
            detailsOrigin = null
        }
        var needsRefresh = false
        _state.update { state ->
            val savedPaths = state.paths + (state.browse to state.path)
            val nextPath = if (restorePath) savedPaths[browse].orEmpty() else emptyList()
            val paths = if (restorePath) savedPaths else savedPaths + (browse to emptyList())
            val cached = if (nextPath.isEmpty()) state.tabListings[browse] else null
            needsRefresh = nextPath.isNotEmpty() || cached?.books == null || browse in staleTabs
            state.copy(
                browse = browse,
                path = nextPath,
                paths = paths,
                currentFolder = cached?.currentFolder
                    ?: if (browse == LibraryBrowse.Folders) nextPath.lastOrNull()?.key else null,
                books = cached?.books,
                groups = cached?.groups.orEmpty(),
                seriesOrder = cached?.seriesOrder ?: false,
                searchActive = false,
                query = "",
                searchAll = false,
                selectionActive = false,
                selectedBookIds = emptySet(),
                selectedGroupKeys = emptySet(),
                fromDetails = false,
                groupSort = state.groupSorts[browse] ?: LibraryGroupSort.Name,
            )
        }
        if (needsRefresh) {
            refreshListing()
        } else {
            queryJob?.cancel()
            queryJob = null
            listingJob?.cancel()
            listingJob = null
            cancelPreload()
            val sequence = ++listingSequence
            if (core.reader.value == null) startPreload(sequence)
        }
    }

    /**
     * A swipe that left [from] came to rest on [to]. A tab tapped since then wins: the pager can
     * report its rest before the screen has shown that tab.
     */
    fun swipeBrowse(from: LibraryBrowse, to: LibraryBrowse) {
        if (_state.value.browse == from) setBrowse(to, restorePath = false)
    }

    private fun setPath(path: List<LibrarySegment>) {
        showPath(path)
        refreshListing()
    }

    /** Shows [path] with what is cached for it; the caller refreshes. */
    private fun showPath(path: List<LibrarySegment>) {
        if (path.isNotEmpty()) staleTabs += _state.value.browse
        _state.update { state ->
            val cached = if (path.isEmpty()) state.tabListings[state.browse] else null
            state.copy(
                path = path,
                paths = state.paths + (state.browse to path),
                currentFolder = cached?.currentFolder
                    ?: if (state.browse == LibraryBrowse.Folders) path.lastOrNull()?.key else null,
                books = cached?.books,
                groups = cached?.groups.orEmpty(),
                seriesOrder = cached?.seriesOrder ?: false,
                searchActive = false,
                query = "",
                searchAll = false,
                selectionActive = false,
                selectedBookIds = emptySet(),
                selectedGroupKeys = emptySet(),
            )
        }
    }

    fun openGroup(group: LibraryGroup) {
        setPath(_state.value.path + LibrarySegment(group.key, group.name))
    }

    /** Opens search scoped to [group], navigating into it first if needed. */
    fun searchInGroup(group: LibraryGroup, isCurrentOpen: Boolean) {
        val current = _state.value
        val nextPath = if (isCurrentOpen) {
            current.path
        } else {
            current.path + LibrarySegment(group.key, group.name)
        }
        if (!isCurrentOpen) staleTabs += current.browse
        _state.update { state ->
            state.copy(
                path = nextPath,
                paths = state.paths + (state.browse to nextPath),
                currentFolder = if (state.browse == LibraryBrowse.Folders) nextPath.lastOrNull()?.key else state.currentFolder,
                books = null,
                groups = emptyList(),
                seriesOrder = false,
                searchActive = true,
                query = "",
                searchAll = false,
                selectionActive = false,
                selectedBookIds = emptySet(),
                selectedGroupKeys = emptySet(),
            )
        }
        refreshListing()
    }

    fun startSelection() {
        _state.update {
            it.copy(selectionActive = true, selectedBookIds = emptySet(), selectedGroupKeys = emptySet())
        }
    }

    fun cancelSelection() {
        _state.update {
            if (!it.selectionActive && it.selectedBookIds.isEmpty() && it.selectedGroupKeys.isEmpty()) {
                it
            } else {
                it.copy(selectionActive = false, selectedBookIds = emptySet(), selectedGroupKeys = emptySet())
            }
        }
    }

    fun toggleSelectBook(id: String) {
        _state.update { state ->
            if (!state.selectionActive) return@update state
            val next = if (id in state.selectedBookIds) state.selectedBookIds - id else state.selectedBookIds + id
            state.copy(selectedBookIds = next)
        }
    }

    fun toggleSelectGroup(key: String) {
        _state.update { state ->
            if (!state.selectionActive) return@update state
            val next = if (key in state.selectedGroupKeys) state.selectedGroupKeys - key else state.selectedGroupKeys + key
            state.copy(selectedGroupKeys = next)
        }
    }

    fun selectAll() {
        _state.update { state ->
            if (!state.selectionActive) return@update state
            val visibleGroups = if (state.searchActive) emptySet() else state.groups.mapTo(LinkedHashSet()) { it.key }
            val visibleBooks = state.books.orEmpty().mapTo(LinkedHashSet()) { it.id }
            state.copy(
                selectedGroupKeys = state.selectedGroupKeys + visibleGroups,
                selectedBookIds = state.selectedBookIds + visibleBooks,
            )
        }
    }

    fun selectedBooks(): List<BookItem> {
        val state = _state.value
        val ids = state.selectedBookIds
        return state.books.orEmpty().filter { it.id in ids }
    }

    fun selectedGroups(): List<LibraryGroup> {
        val state = _state.value
        val keys = state.selectedGroupKeys
        return state.groups.filter { it.key in keys }
    }

    /** An unlinked folder's path is gone, so Folders goes back to the top from inside it. */
    fun onFolderUnlinked(root: String) {
        fun inside(path: List<LibrarySegment>) = path.any { it.key == root || it.key.startsWith("$root/") }
        // Back from a Details link would restore a view of the folder.
        if (drill?.origin?.view?.let { inside(it.path) || inside(it.paths[LibraryBrowse.Folders].orEmpty()) } == true) {
            dismissDrill()
        }
        _state.update { current ->
            val folders = if (current.browse == LibraryBrowse.Folders) {
                current.path
            } else {
                current.paths[LibraryBrowse.Folders].orEmpty()
            }
            // With one root the top is the root itself, so the path below it is empty.
            val gone = inside(folders) || folders.isEmpty() && current.currentFolder == root
            if (!gone) return@update current
            val paths = current.paths + (LibraryBrowse.Folders to emptyList())
            if (current.browse != LibraryBrowse.Folders) return@update current.copy(paths = paths)
            current.copy(
                path = emptyList(),
                paths = paths,
                currentFolder = null,
                books = null,
                groups = emptyList(),
                searchActive = false,
                query = "",
                searchAll = false,
                selectedBookIds = emptySet(),
                selectedGroupKeys = emptySet(),
            )
        }
        libraryChanged(details = true)
    }

    /** Applies a linked file edit: moves the visible path, closes deleted details and refreshes. */
    fun onLinkedFileChange(change: LinkedFileChange) {
        val deleted = change.deletedIds.toSet()
        if (change.edits.isNotEmpty()) {
            // Back from a Details link compares and restores these.
            detailsOrigin = detailsOrigin?.rewriteFolders(change.edits)
            drill = drill?.let {
                it.copy(
                    targetPath = it.targetBrowse.rewriteFolders(it.targetPath, change.edits),
                    origin = it.origin.rewriteFolders(change.edits),
                )
            }
            _state.update { current ->
                val foldersPath = if (current.browse == LibraryBrowse.Folders) {
                    current.path
                } else {
                    current.paths[LibraryBrowse.Folders].orEmpty()
                }
                val rewritten = rewriteFolderPath(foldersPath, change.edits)
                val newPath = if (current.browse == LibraryBrowse.Folders) rewritten else current.path
                val newPaths = if (current.browse == LibraryBrowse.Folders ||
                    current.paths.containsKey(LibraryBrowse.Folders)
                ) {
                    current.paths + (LibraryBrowse.Folders to rewritten)
                } else {
                    current.paths
                }
                current.copy(
                    path = newPath,
                    paths = newPaths,
                    currentFolder = if (current.browse == LibraryBrowse.Folders) {
                        rewritten.lastOrNull()?.key ?: current.currentFolder
                    } else {
                        current.currentFolder
                    },
                )
            }
        }
        if (deleted.isNotEmpty()) {
            forgetDetails { it in deleted }
            _state.update { current ->
                current.copy(
                    books = current.books?.filterNot { it.id in deleted },
                    tabListings = current.tabListings.withoutBooks(deleted),
                    bulkRevision = current.bulkRevision + 1,
                )
            }
        }
        staleTabs += LibraryBrowse.entries
        cancelSelection()
        refreshListing()
        val details = _state.value.detailsBook
        if (details != null && details.id !in deleted) {
            reloadDetails(details.id)
        }
    }

    /** Closes Details, or the way back to it from a link, when its book is [gone]. */
    private fun forgetDetails(gone: (String) -> Boolean) {
        val state = _state.value
        val id = drill?.detailsBook?.id ?: state.detailsBook?.id ?: state.details?.book?.id ?: return
        if (!gone(id)) return
        detailsSequence++
        detailsOrigin = null
        drill = null
        _state.update {
            it.copy(detailsBook = null, details = null, detailsLoading = false, fromDetails = false)
        }
    }

    /**
     * A book or collection action succeeded: ends the selection and leaves a deleted collection.
     * What it changed is refreshed by its [LibraryEvent].
     */
    fun onActionDone(deletedCollectionId: String? = null) {
        cancelSelection()
        val current = _state.value
        if (deletedCollectionId != null &&
            current.browse == LibraryBrowse.Collections &&
            current.path.firstOrNull()?.key == deletedCollectionId
        ) {
            showPath(emptyList())
            libraryChanged()
        }
    }

    /** Goes up one level in the current tab; Back and the header arrow call this. */
    fun closeGroup() {
        val state = _state.value
        val active = drill
        if (active != null && (state.path.isEmpty() || state.path.map { it.key } == active.targetPath.map { it.key })) {
            exitDrillToDetails()
            return
        }
        val path = state.path
        if (path.isEmpty()) return
        setPath(path.dropLast(1))
    }

    /** Back at a tab's top level: returns to Book Details when it was opened from there. */
    fun leaveLibrary(): Boolean {
        if (drill == null) return false
        exitDrillToDetails()
        return true
    }

    /** Leaves a Details drill-down when the user switches to another tab. */
    fun dismissDrill() {
        val active = drill != null || detailsOrigin != null || _state.value.fromDetails
        if (!active) return
        drill = null
        detailsOrigin = null
        detailsSequence++
        _state.update {
            it.copy(detailsBook = null, details = null, detailsLoading = false, fromDetails = false)
        }
    }

    /** Opens a Library group from a Book Details metadata link. */
    fun openFromDetails(browse: LibraryBrowse, path: List<LibrarySegment>) {
        val state = _state.value
        val book = state.detailsBook ?: return
        val origin = detailsOrigin ?: DetailsOrigin(fromHome = false, view = state.viewOrigin())
        detailsOrigin = origin
        drill = DetailsDrill(
            targetBrowse = browse,
            targetPath = path,
            origin = origin,
            detailsBook = book,
            details = state.details,
            detailsLoading = state.detailsLoading,
        )
        if (path.isNotEmpty()) staleTabs += browse
        _state.update { current ->
            current.copy(
                browse = browse,
                path = path,
                paths = current.paths + (browse to path),
                currentFolder = if (browse == LibraryBrowse.Folders) path.lastOrNull()?.key else null,
                books = null,
                groups = emptyList(),
                seriesOrder = false,
                searchActive = false,
                query = "",
                searchAll = false,
                groupSort = current.groupSorts[browse] ?: LibraryGroupSort.Name,
                detailsBook = null,
                details = null,
                detailsLoading = false,
                fromDetails = true,
            )
        }
        refreshListing()
    }

    private fun exitDrillToDetails() {
        val active = drill ?: return
        drill = null
        val restored = active.origin.view
        staleTabs += LibraryBrowse.entries
        _state.update { current ->
            current.copy(
                browse = restored.browse,
                path = restored.path,
                paths = restored.paths,
                currentFolder = if (restored.browse == LibraryBrowse.Folders) restored.path.lastOrNull()?.key else null,
                sort = restored.sort,
                groupSort = restored.groupSort,
                groupSorts = restored.groupSorts,
                searchActive = restored.searchActive,
                query = restored.query,
                searchAll = restored.searchAll,
                books = null,
                groups = emptyList(),
                seriesOrder = false,
                detailsBook = active.detailsBook,
                details = active.details,
                detailsLoading = active.detailsLoading,
                fromDetails = false,
            )
        }
        refreshListing()
        // The book may have moved, changed or gone since the link was followed.
        reloadDetails(active.detailsBook.id)
    }

    /** Jumps to [depth] steps from the tab's top, as a breadcrumb does. */
    fun goToPath(depth: Int) {
        val path = _state.value.path
        val target = depth.coerceIn(0, path.size)
        if (target == path.size) return
        setPath(path.take(target))
    }

    fun setSort(sort: LibrarySort) {
        val changed = sort != _state.value.sort
        if (changed) {
            staleTabs += LibraryBrowse.entries
            scrollPositions.clear()
        }
        _state.update {
            it.copy(sort = sort, sortRevision = it.sortRevision + if (changed) 1 else 0)
        }
        refreshListing()
    }

    /** Shows only [media] everywhere in the Library, and saves the choice. */
    fun setMedia(media: LibraryMediaFilter) {
        mediaPicked = true
        if (media == _state.value.media) return
        if (showMedia(media)) refreshListing()
        viewModelScope.launch { settingsStore.edit { it.copy(libraryMedia = media) } }
    }

    /** Whether a listing was asked for before, so that a new one is needed. */
    private fun showMedia(media: LibraryMediaFilter): Boolean {
        val listed = listingSequence > 0
        // Nothing listed under the old filter may stay on screen, selected or cached, or still arrive.
        if (listed) listingSequence++
        listingJob?.cancel()
        staleTabs += LibraryBrowse.entries
        scrollPositions.clear()
        _state.update {
            it.copy(
                media = media,
                books = null,
                groups = emptyList(),
                seriesOrder = false,
                tabListings = emptyMap(),
                sortRevision = it.sortRevision + 1,
                selectionActive = false,
                selectedBookIds = emptySet(),
                selectedGroupKeys = emptySet(),
            )
        }
        return listed
    }

    /** Changes the group order for the current view; other views keep their own. */
    fun setGroupSort(groupSort: LibraryGroupSort) {
        val changed = groupSort != _state.value.groupSort
        if (changed) {
            val prefix = "${_state.value.browse.name}|"
            scrollPositions.keys.removeAll { it.startsWith(prefix) }
        }
        staleTabs += _state.value.browse
        _state.update {
            val nextGroupRev = (it.groupSortRevisions[it.browse] ?: 0L) + if (changed) 1 else 0
            it.copy(
                groupSort = groupSort,
                groupSorts = it.groupSorts + (it.browse to groupSort),
                groupSortRevisions = it.groupSortRevisions + (it.browse to nextGroupRev),
            )
        }
        refreshListing()
    }

    fun openSearch() {
        _state.update {
            it.copy(
                books = null,
                groups = emptyList(),
                seriesOrder = false,
                searchActive = true,
                query = "",
                searchAll = false,
                selectionActive = false,
                selectedBookIds = emptySet(),
                selectedGroupKeys = emptySet(),
            )
        }
        refreshListing()
    }

    fun closeSearch() {
        staleTabs += _state.value.browse
        setPath(_state.value.path)
    }

    /** Switches search between the current tab/path scope and the whole library. */
    fun setSearchAll(all: Boolean) {
        if (!_state.value.searchActive || _state.value.searchAll == all) return
        _state.update { it.copy(books = null, searchAll = all) }
        refreshListing()
    }

    fun setQuery(query: String) {
        _state.update { it.copy(query = query) }
        // Drop any reply for the previous text immediately, then debounce the next listing.
        listingSequence++
        listingJob?.cancel()
        listingJob = null
        cancelPreload()
        queryJob?.cancel()
        queryJob = viewModelScope.launch {
            delay(QUERY_DEBOUNCE_MS)
            queryJob = null
            refreshListing()
        }
    }

    /** The remembered first visible row for [viewKey]. */
    fun savedPosition(viewKey: String = _state.value.viewKey()): LibraryPosition =
        scrollPositions[viewKey] ?: LibraryPosition()

    /** Remembers [viewKey]'s first visible row for when the screen returns to it. */
    fun rememberPosition(viewKey: String, position: LibraryPosition) {
        scrollPositions[viewKey] = LibraryPosition(
            index = position.index.coerceAtLeast(0),
            offset = position.offset.coerceAtLeast(0),
        )
    }

    /** Remembers the current view's first visible row for when the screen returns to it. */
    fun rememberPosition(position: LibraryPosition) = rememberPosition(_state.value.viewKey(), position)

    fun openBook(book: BookItem, fromHome: Boolean = false) {
        val sequence = ++detailsSequence
        detailsOrigin = DetailsOrigin(fromHome = fromHome, view = _state.value.viewOrigin())
        drill = null
        _state.update {
            it.copy(detailsBook = book, details = null, detailsLoading = true, fromDetails = false)
        }
        viewModelScope.launch {
            val details = core.library.bookDetails(book.id, DetailsConsumer.Library)
            if (sequence != detailsSequence) return@launch
            _state.update { current ->
                if (current.detailsBook?.id != book.id) {
                    current
                } else {
                    current.copy(detailsBook = details?.book ?: current.detailsBook, details = details, detailsLoading = false)
                }
            }
        }
    }

    /** Closes Book Details; true when Back should return to the Home tab. */
    fun closeDetails(): Boolean {
        detailsSequence++
        val fromHome = detailsOrigin?.fromHome == true
        detailsOrigin = null
        drill = null
        _state.update {
            it.copy(detailsBook = null, details = null, detailsLoading = false, fromDetails = false)
        }
        return fromHome
    }

    /** Removes the book from the visible list immediately, then asks the core to delete it. */
    fun deleteBook(id: String, title: String = "") =
        deleteBooks(listOf(id), if (title.isNotBlank()) mapOf(id to title) else emptyMap())

    /** Removes [ids] from the visible list immediately, then asks the core to delete them. */
    fun deleteBooks(ids: List<String>, titlesById: Map<String, String> = emptyMap()) {
        val targets = ids.distinct().filterNot { it in pendingDeletes }
        if (targets.isEmpty()) return
        val state = _state.value
        val titles = targets.associateWith { id ->
            titlesById[id]?.takeIf { it.isNotBlank() }
                ?: state.books?.firstOrNull { it.id == id }?.title
                ?: state.details?.book?.takeIf { it.id == id }?.title
                ?: state.detailsBook?.takeIf { it.id == id }?.title
                ?: ""
        }
        pendingDeletes += targets
        val targetSet = targets.toSet()
        forgetDetails { it in targetSet }
        _state.update { current ->
            current.copy(
                books = current.books?.filterNot { it.id in targetSet },
                tabListings = current.tabListings.withoutBooks(targetSet),
                bulkRevision = current.bulkRevision + 1,
                selectionActive = false,
                selectedBookIds = emptySet(),
                selectedGroupKeys = emptySet(),
            )
        }
        viewModelScope.launch {
            val result = core.library.deleteBooks(targets) ?: DeleteResult()
            val removed = result.removed.toSet()
            // One that a snapshot already left out is gone, even if the answer was lost.
            val kept = targets.filter { it !in removed && pendingDeletes.remove(it) }
            val failed = kept.firstOrNull() ?: targets.firstOrNull { it in removed && result.errors.isNotEmpty() }
            if (failed != null) _state.update { it.copy(deleteFailedTitle = titles[failed].orEmpty()) }
            if (kept.isNotEmpty()) libraryChanged()
        }
    }

    /** Clears the failed-delete snackbar message after it has been shown. */
    fun deleteFailureShown() {
        _state.update { if (it.deleteFailedTitle == null) it else it.copy(deleteFailedTitle = null) }
    }

    private fun onLibraryEvent(event: LibraryEvent) {
        when (event) {
            // Reading moves the progress shown by the details under the reader.
            is LibraryEvent.Home, LibraryEvent.BooksEdited -> libraryChanged(details = true)
            LibraryEvent.CollectionsEdited -> {
                reloadCollectionNames()
                libraryChanged()
            }
            else -> {}
        }
    }

    /** The open collection, also behind another tab, may have a new name. */
    private fun reloadCollectionNames() {
        collectionNamesJob?.cancel()
        if (_state.value.paths[LibraryBrowse.Collections].isNullOrEmpty()) return
        collectionNamesJob = viewModelScope.launch {
            val collections = core.library.collections() as? CollectionResult.Loaded ?: return@launch
            applyCollectionNames(collections.value)
        }
    }

    private fun applyCollectionNames(collections: List<CollectionSummary>) {
        val names = collections.associate { it.id to it.name }
        if (names.isEmpty()) return
        _state.update { current ->
            val savedPath = current.paths[LibraryBrowse.Collections]
            val updatedSaved = savedPath?.map { seg ->
                names[seg.key]?.let { seg.copy(name = it) } ?: seg
            }
            val updatedPath = if (current.browse == LibraryBrowse.Collections) {
                current.path.map { seg -> names[seg.key]?.let { seg.copy(name = it) } ?: seg }
            } else {
                current.path
            }
            val updatedPaths = when {
                updatedSaved != null && updatedSaved != savedPath ->
                    current.paths + (LibraryBrowse.Collections to updatedSaved)
                current.browse == LibraryBrowse.Collections && updatedPath != current.path ->
                    current.paths + (LibraryBrowse.Collections to updatedPath)
                else -> current.paths
            }
            if (updatedPath == current.path && updatedPaths == current.paths) {
                current
            } else {
                current.copy(path = updatedPath, paths = updatedPaths)
            }
        }
    }

    private fun reloadDetails(id: String) {
        val sequence = ++detailsSequence
        viewModelScope.launch {
            val details = core.library.bookDetails(id, DetailsConsumer.Library)
            if (sequence != detailsSequence) return@launch
            if (details == null) {
                _state.update { current ->
                    if (current.details?.book?.id == id || current.detailsBook?.id == id) {
                        detailsOrigin = null
                        drill = null
                        current.copy(
                            detailsBook = null,
                            details = null,
                            detailsLoading = false,
                            fromDetails = false,
                        )
                    } else {
                        current
                    }
                }
                return@launch
            }
            _state.update { current ->
                if (current.details?.book?.id == id || current.detailsBook?.id == id) {
                    current.copy(detailsBook = details.book, details = details, detailsLoading = false)
                } else {
                    current
                }
            }
        }
    }

    private companion object {
        const val QUERY_DEBOUNCE_MS = 150L
    }
}

/** Rewrites a visible Folders path when original folders are renamed or moved. */
internal fun rewriteFolderPath(path: List<LibrarySegment>, edits: List<LinkedFileEdit>): List<LibrarySegment> {
    var result = path
    for (edit in edits) {
        val target = edit.target as? LinkedFileTarget.Folder ?: continue
        val moved = edit.result as? LinkedFileTarget.Folder ?: continue
        val from = target.path.trimEnd('/')
        val to = moved.path.trimEnd('/')
        if (from.isEmpty() || from == to) continue
        val rootKey = linkedRootOf(from) ?: continue
        if (to != rootKey && !to.startsWith("$rootKey/")) continue
        val match = result.indexOfFirst { it.key == from || it.key.startsWith("$from/") }
        if (match < 0) continue
        val byKey = result.associateBy { it.key }
        val includeRoot = result.firstOrNull()?.key == rootKey
        val newChain = buildList {
            if (includeRoot) add(result.first())
            if (to != rootKey) {
                var key = rootKey
                for (part in to.removePrefix("$rootKey/").split('/')) {
                    if (part.isEmpty()) continue
                    key = "$key/$part"
                    add(LibrarySegment(key = key, name = byKey[key]?.name ?: part))
                }
            }
        }
        val tail = result.drop(match + 1).map { segment ->
            segment.copy(key = to + segment.key.removePrefix(from))
        }
        result = newChain + tail
    }
    return result
}
