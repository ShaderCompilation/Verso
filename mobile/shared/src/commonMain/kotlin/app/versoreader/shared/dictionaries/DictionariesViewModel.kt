package app.versoreader.shared.dictionaries

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.BatteryMonitor
import app.versoreader.shared.core.DeepLKeyResult
import app.versoreader.shared.core.Dictionaries
import app.versoreader.shared.core.DictionaryEditResult
import app.versoreader.shared.core.DictionaryLanguage
import app.versoreader.shared.core.DictionaryManageError
import app.versoreader.shared.core.DictionarySet
import app.versoreader.shared.core.InstalledDictionary
import app.versoreader.shared.core.OnlineLanguage
import app.versoreader.shared.core.PackCategory
import app.versoreader.shared.core.PackError
import app.versoreader.shared.core.PackInfo
import app.versoreader.shared.core.PackStep
import app.versoreader.shared.core.PacksSnapshot
import app.versoreader.shared.core.SavedDeepLKey
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.settings.SettingsStore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What a pack's job is doing right now. */
sealed interface PackJob {
    data object Queued : PackJob
    data class Working(val step: PackStep) : PackJob
    data class Failed(val error: PackError) : PackJob
}

/** An offered pack that isn't installed yet. */
data class AvailablePack(val pack: PackInfo, val job: PackJob?)

/** An installed dictionary, or a pack whose dictionaries aren't read yet. */
data class InstalledEntry(
    val key: String,
    val name: String,
    /** The downloaded pack, when this came from one; only those can be removed or updated. */
    val packId: String?,
    /** Null while the pack's dictionary hasn't been read yet, so it can't be switched. */
    val dictionaryId: String?,
    val enabled: Boolean,
    val wordCount: Int?,
    val unreadable: Boolean,
    val updateAvailable: Boolean,
    val job: PackJob?,
    /** The groups that have it on, by name. */
    val usedBy: List<String> = emptyList(),
) {
    /** No job under way: a failed one leaves Update and Remove, to try it again. */
    val idle: Boolean get() = job == null || job is PackJob.Failed
}

/** One dictionary's place in a group. */
data class GroupDictionary(
    val dictionaryId: String,
    val name: String,
    /** False when it isn't downloaded now; null when the pack's dictionary isn't read yet. */
    val installed: Boolean?,
    /** Whether the group includes it. */
    val enabled: Boolean,
    val unreadable: Boolean,
)

/** A group of dictionaries (a core dictionary set) and its ordered dictionaries. */
data class GroupEntry(
    val id: String,
    val name: String,
    val languages: List<String>,
    /** False while the group follows the main list's order. */
    val customOrder: Boolean,
    val dictionaries: List<GroupDictionary>,
    /**
     * For a group without languages, the ones its dictionaries explain, as far
     * as Verso's downloads tell. Offered, never set silently.
     */
    val suggestedLanguages: List<String> = emptyList(),
)

/** One section of the download search: a category of offered packs. */
data class DownloadGroup(val category: PackCategory, val packs: List<AvailablePack>)

/** A pack removed in this session, while Undo is offered. */
data class RemovedPack(val id: String, val name: String)

/** A failed change of the dictionaries, shown once over whatever screen is up; the App hosts it. */
data class DictionariesNotice(val id: Long, val error: DictionaryManageError)

data class DictionariesUiState(
    val visible: Boolean = false,
    /** The catalog has loaded, saved or fresh. */
    val catalogLoaded: Boolean = false,
    val fetching: Boolean = false,
    val catalogError: PackError? = null,
    /** Every installed dictionary in the main list's order. */
    val installed: List<InstalledEntry> = emptyList(),
    val available: List<AvailablePack> = emptyList(),
    /** The dictionary groups, in their own order. */
    val groups: List<GroupEntry> = emptyList(),
    /** Every language a group can be for; empty until they load. */
    val languages: List<DictionaryLanguage> = emptyList(),
    /** What the download search is looking for; empty shows everything offered. */
    val downloadQuery: String = "",
    /** The one language the page was opened to get; null offers every one. */
    val downloadLanguage: DictionaryLanguage? = null,
    /** The offered packs the search asks for, grouped by category. */
    val downloads: List<DownloadGroup> = emptyList(),
    /** The open book this choice is for; null when no book is open. */
    val bookId: String? = null,
    /** The open book's group; null while its language decides. */
    val bookSetId: String? = null,
    /** The group whose editor is open; null while the management list shows. */
    val editingGroupId: String? = null,
    /** The installed pack waiting for the user to confirm its removal. */
    val confirmRemove: PackInfo? = null,
    /** The pack just removed, while Undo is offered. */
    val removed: RemovedPack? = null,
    /** A failed change to show once; the app's notice host takes it, also after the page closed. */
    val notice: DictionariesNotice? = null,
    /** The languages translation can go into, sorted by name; empty until they load. */
    val translationLanguages: List<OnlineLanguage> = emptyList(),
    /** The saved DeepL key's plan; null until the saved secrets were read. */
    val deepL: SavedDeepLKey? = null,
    /** The DeepL key sheet is open. */
    val keySheetOpen: Boolean = false,
    /** Why the last typed DeepL key wasn't taken; shown under the field. */
    val keyError: DeepLKeyResult? = null,
    /** The saved key's removal is waiting for the user to confirm it. */
    val confirmRemoveKey: Boolean = false,
    /** Removing the key failed; shown once. */
    val keyRemoveFailed: Boolean = false,
)

class DictionariesViewModel(
    private val core: VersoCore,
    private val settings: SettingsStore = SettingsStore(core),
    private val battery: BatteryMonitor,
) : ViewModel() {
    private val _state = MutableStateFlow(DictionariesUiState())
    val state: StateFlow<DictionariesUiState> = _state.asStateFlow()
    private var nextNotice = 0L

    init {
        viewModelScope.launch {
            core.dictionaries.packs.collect { snapshot ->
                _state.update { snapshot.toState(it) }
            }
        }
        viewModelScope.launch {
            core.dictionaries.failures.collect { error ->
                val notice = DictionariesNotice(++nextNotice, error)
                _state.update { it.copy(notice = notice) }
            }
        }
        viewModelScope.launch {
            core.credentials.deepLKey.collect { key -> _state.update { it.copy(deepL = key) } }
        }
    }

    /**
     * Shows the screen and loads the catalog, the installed dictionaries and the book's choice.
     * [language] offers only the downloads that explain it.
     */
    fun open(language: DictionaryLanguage? = null) {
        // A fresh view starts unfiltered, like the prototype's page.
        _state.update {
            it.copy(
                visible = true,
                editingGroupId = null,
                downloadQuery = "",
                downloadLanguage = language,
                downloads = downloadsFor(it.available, "", language, it.languages),
            )
        }
        viewModelScope.launch {
            val session = core.reader.value
            _state.update { it.copy(bookId = session?.bookId, bookSetId = session?.dictionarySet()) }
            core.dictionaries.refreshPacks()
        }
        viewModelScope.launch {
            val languages = core.dictionaries.languages()
            _state.update {
                // A search typed before the names arrived can match now.
                it.copy(languages = languages, downloads = downloadsFor(it.available, it.downloadQuery, it.downloadLanguage, languages))
            }
        }
        loadTranslationLanguages()
    }

    val packs get() = core.dictionaries.packs

    fun loadTranslationLanguages() {
        viewModelScope.launch {
            val languages = core.online.translationLanguages()
            _state.update { it.copy(translationLanguages = languages) }
        }
    }

    fun close() {
        // The Undo offer leaves with the page.
        undoDismissed()
        _state.update {
            it.copy(
                visible = false,
                editingGroupId = null,
                confirmRemove = null,
                keySheetOpen = false,
                keyError = null,
                confirmRemoveKey = false,
                keyRemoveFailed = false,
            )
        }
    }

    /** Opens the editor for group [id], pushed over the management list. */
    fun openGroupEditor(id: String) {
        if (_state.value.groups.none { it.id == id }) return
        _state.update { it.copy(editingGroupId = id) }
    }

    /** Back to the management list from a group editor. */
    fun closeGroupEditor() {
        _state.update { it.copy(editingGroupId = null) }
    }

    fun refresh() {
        viewModelScope.launch { core.dictionaries.refreshPacks() }
    }

    /** Downloads a pack, or updates an installed one; the core checks the battery reading. */
    fun install(packId: String) {
        val reading = battery.reading()
        viewModelScope.launch { core.dictionaries.installPack(packId, reading) }
    }

    fun cancel(packId: String) {
        viewModelScope.launch { core.dictionaries.cancelPack(packId) }
    }

    fun askRemove(packId: String) {
        val pack = core.dictionaries.packs.value?.installed?.firstOrNull { it.id == packId } ?: return
        _state.update { it.copy(confirmRemove = pack) }
    }

    fun dismissRemove() {
        _state.update { it.copy(confirmRemove = null) }
    }

    /** Removes the pack, keeping its files while Undo is offered. */
    fun confirmRemove() {
        val pack = _state.value.confirmRemove ?: return
        _state.update { it.copy(confirmRemove = null, removed = RemovedPack(pack.id, pack.name)) }
        viewModelScope.launch { core.dictionaries.removePack(pack.id) }
    }

    /** Puts the removed pack back, files and place in the order included. */
    fun undoRemove() {
        val removed = _state.value.removed ?: return
        _state.update { it.copy(removed = null) }
        viewModelScope.launch { core.dictionaries.undoRemovePack(removed.id) }
    }

    /** The Undo offer went away without being used: the kept files can go now. */
    fun undoDismissed() {
        val removed = _state.value.removed ?: return
        _state.update { it.copy(removed = null) }
        viewModelScope.launch { core.dictionaries.discardRemovedPack(removed.id) }
    }

    /** Makes [change] and shows a notice unless it was made and saved. */
    private fun edit(change: suspend Dictionaries.() -> DictionaryEditResult?) {
        viewModelScope.launch {
            val result = core.dictionaries.change()
            val error = when (result) {
                is DictionaryEditResult.Edited -> if (result.saved) return@launch else DictionaryManageError.SaveFailed
                is DictionaryEditResult.Refused -> result.reason
                DictionaryEditResult.Lost, null -> DictionaryManageError.NotChanged
            }
            val notice = DictionariesNotice(++nextNotice, error)
            _state.update {
                // Without a change no new snapshot takes back what is shown already.
                val shown = if (result is DictionaryEditResult.Edited) it else core.dictionaries.packs.value.toState(it)
                shown.copy(notice = notice)
            }
        }
    }

    fun setEnabled(dictionaryId: String, enabled: Boolean) {
        edit { setDictionaryEnabled(dictionaryId, enabled) }
    }

    /** Moves one dictionary to [position] in the main list. */
    fun moveDictionary(dictionaryId: String, position: Int) {
        edit { moveDictionary(dictionaryId, position) }
    }

    /** What the download search looks for; an empty query shows everything offered. */
    fun searchDownloads(query: String) {
        _state.update {
            it.copy(downloadQuery = query, downloads = downloadsFor(it.available, query, it.downloadLanguage, it.languages))
        }
    }

    /** Back to every language's downloads. */
    fun clearDownloadLanguage() {
        _state.update {
            it.copy(downloadLanguage = null, downloads = downloadsFor(it.available, it.downloadQuery, null, it.languages))
        }
    }

    /** Chooses the open book's dictionary group, or null to let its language decide. */
    fun chooseBookSet(setId: String?) {
        val session = core.reader.value ?: return
        session.setDictionarySet(setId)
        _state.update { it.copy(bookSetId = setId) }
    }

    fun createGroup(name: String) {
        edit { createDictionarySet(name) }
    }

    fun renameGroup(id: String, name: String) {
        edit { renameDictionarySet(id, name) }
    }

    fun deleteGroup(id: String) {
        edit { deleteDictionarySet(id) }
    }

    /** Adds or removes one of group [id]'s languages, taking an added one from any group that had it. */
    fun setGroupLanguage(id: String, code: String, chosen: Boolean) {
        // Shown at once. Only the one change is sent: a snapshot from before it
        // was saved can put the old list back on screen.
        _state.update { state ->
            state.copy(
                groups = state.groups.map { group ->
                    when {
                        group.id == id -> group.copy(
                            languages = if (chosen) (group.languages - code) + code else group.languages - code,
                            suggestedLanguages = emptyList(),
                        )
                        chosen -> group.copy(languages = group.languages - code)
                        else -> group
                    }
                },
            )
        }
        edit { setDictionarySetLanguage(id, code, chosen) }
    }

    /** Includes or excludes one dictionary in a group; excluding keeps its place. */
    fun setGroupEnabled(setId: String, dictionaryId: String, enabled: Boolean) {
        edit { setGroupDictionaryEnabled(setId, dictionaryId, enabled) }
    }

    /** Moves one dictionary inside a group; the group keeps its own order from then on. */
    fun moveGroupDictionary(setId: String, dictionaryId: String, position: Int) {
        edit { moveGroupDictionary(setId, dictionaryId, position) }
    }

    /** The group follows the main list's order again. */
    fun resetGroupOrder(setId: String) {
        edit { resetDictionarySetOrder(setId) }
    }

    /** The notice with this id was shown; drop it so it isn't shown again. */
    fun noticeShown(id: Long) {
        _state.update { if (it.notice?.id == id) it.copy(notice = null) else it }
    }

    /** Opens the DeepL key sheet for a first or replacement key. */
    fun addKey() {
        _state.update { it.copy(keySheetOpen = true, keyError = null) }
    }

    fun closeKeySheet() {
        _state.update { it.copy(keySheetOpen = false, keyError = null) }
    }

    /**
     * Checks and saves [key]. A refused key leaves the old one in place and shows
     * its reason; a saved one switches the translation service to DeepL. The
     * typed key never enters the state.
     */
    fun saveKey(key: String) {
        viewModelScope.launch {
            when (val result = core.credentials.setDeepLKey(key)) {
                DeepLKeyResult.Saved -> {
                    settings.edit { it.copy(translateProvider = TranslationProvider.DeepL) }
                    _state.update { it.copy(keySheetOpen = false, keyError = null) }
                }
                else -> _state.update { it.copy(keyError = result) }
            }
        }
    }

    fun askRemoveKey() {
        _state.update { it.copy(confirmRemoveKey = true) }
    }

    fun dismissRemoveKey() {
        _state.update { it.copy(confirmRemoveKey = false) }
    }

    /** Removes the saved key and returns the service to Google; a failure keeps the key. */
    fun confirmRemoveKey() {
        _state.update { it.copy(confirmRemoveKey = false) }
        viewModelScope.launch {
            if (core.credentials.removeDeepLKey()) {
                settings.edit { it.copy(translateProvider = TranslationProvider.Google) }
            } else {
                _state.update { it.copy(keyRemoveFailed = true) }
            }
        }
    }

    fun keyRemoveFailedShown() {
        _state.update { it.copy(keyRemoveFailed = false) }
    }

    private fun PacksSnapshot?.toState(previous: DictionariesUiState): DictionariesUiState {
        if (this == null) {
            return previous.copy(
                catalogLoaded = false,
                fetching = false,
                installed = emptyList(),
                available = emptyList(),
                groups = emptyList(),
                downloads = emptyList(),
            )
        }
        // The main list is the dictionaries in their saved order, with the
        // packs whose dictionaries aren't read yet after them.
        val packs = installed.associateBy { it.id }
        val entries = mutableListOf<InstalledEntry>()
        dictionaries.forEach { dictionary ->
            val pack = dictionary.packId?.let(packs::get)
            entries += InstalledEntry(
                key = "dictionary:" + dictionary.id,
                name = dictionary.name,
                packId = dictionary.packId,
                dictionaryId = dictionary.id,
                enabled = dictionary.enabled,
                wordCount = dictionary.wordCount,
                unreadable = dictionary.unreadable,
                updateAvailable = pack?.updateAvailable == true,
                job = dictionary.packId?.let(::jobOf),
            )
        }
        val read = dictionaries.mapNotNullTo(HashSet()) { it.packId }
        installed.filter { it.id !in read }.forEach { pack ->
            entries += InstalledEntry(
                key = "pack:" + pack.id,
                name = pack.name,
                packId = pack.id,
                dictionaryId = null,
                enabled = true,
                wordCount = null,
                unreadable = false,
                updateAvailable = pack.updateAvailable,
                job = jobOf(pack.id),
            )
        }
        val byId = dictionaries.associateBy { it.id }
        val groups = sets.map { set -> set.toGroup(byId, packs) }
        val usedBy = sets.filter { it.id != MAIN_DICTIONARY_SET }
            .flatMap { set -> set.dictionaries.filter { it.enabled }.map { it.id to set.name } }
            .groupBy({ it.first }, { it.second })
        val offered = catalog.orEmpty().filter { it.installedVersion == null }.map { AvailablePack(it, jobOf(it.id)) }
        // A deleted group takes the book's choice and an open editor with it; the
        // sets are only known once they have loaded (before that, keep the choice).
        val known = previous.groups.isNotEmpty()
        return previous.copy(
            catalogLoaded = catalog != null,
            fetching = fetching,
            catalogError = catalogError,
            installed = entries.map { it.copy(usedBy = usedBy[it.dictionaryId].orEmpty()) },
            available = offered,
            groups = groups,
            downloads = downloadsFor(offered, previous.downloadQuery, previous.downloadLanguage, previous.languages),
            bookSetId = if (known) previous.bookSetId?.takeIf { id -> sets.any { it.id == id } } else previous.bookSetId,
            editingGroupId =
                if (known) previous.editingGroupId?.takeIf { id -> sets.any { it.id == id } }
                else previous.editingGroupId,
        )
    }

    private fun DictionarySet.toGroup(installed: Map<String, InstalledDictionary>, packs: Map<String, PackInfo>) = GroupEntry(
        id = id,
        name = name,
        languages = languages,
        customOrder = customOrder,
        dictionaries = dictionaries.map { entry ->
            val dictionary = installed[entry.id]
            GroupDictionary(
                dictionaryId = entry.id,
                name = dictionary?.name ?: fallbackName(entry.id),
                installed = dictionary?.let { !it.unreadable },
                enabled = entry.enabled,
                unreadable = dictionary?.unreadable == true,
            )
        },
        suggestedLanguages = if (languages.isNotEmpty() || id == MAIN_DICTIONARY_SET) {
            emptyList()
        } else {
            dictionaries.filter { it.enabled }
                .mapNotNull { entry -> installed[entry.id]?.packId?.let(packs::get)?.languageFrom }
                .distinct()
        },
    )

    /** The offered packs the query asks for, grouped by category in a fixed order. */
    private fun downloadsFor(
        offered: List<AvailablePack>,
        query: String,
        language: DictionaryLanguage?,
        languages: List<DictionaryLanguage>,
    ): List<DownloadGroup> {
        val needle = query.trim().lowercase()
        // By code: "ru" is part of many descriptions.
        val matching = offered.filter {
            (language == null || it.pack.languageFrom == language.code) && (needle.isEmpty() || it.pack.matches(needle, languages))
        }
        return CATEGORY_ORDER.mapNotNull { category ->
            matching.filter { it.pack.category == category }.takeIf { it.isNotEmpty() }?.let { DownloadGroup(category, it) }
        }
    }

    private fun PackInfo.matches(needle: String, languages: List<DictionaryLanguage>): Boolean =
        languages.any {
            (it.code == languageFrom || it.code == languageTo) && it.nativeName?.lowercase()?.contains(needle) == true
        } ||
            name.lowercase().contains(needle) ||
            description.lowercase().contains(needle) ||
            languageFrom.lowercase().contains(needle) ||
            languageTo.lowercase().contains(needle) ||
            (languageFrom + "-" + languageTo).lowercase().contains(needle)
}

private val CATEGORY_ORDER = listOf(
    PackCategory.EnglishExplanations,
    PackCategory.ToEnglish,
    PackCategory.Thesaurus,
    PackCategory.Monolingual,
)

/**
 * The language the translation picker shows: the saved one, else the app's own
 * language when the service takes it, else English. A default is never saved.
 */
internal fun translationTarget(
    saved: String?,
    languages: List<OnlineLanguage>,
    appLanguage: String,
): String? {
    if (saved != null) return saved
    if (languages.isEmpty()) return null
    return languages.firstOrNull { it.code == appLanguage }?.code
        ?: languages.firstOrNull { it.code == "en" }?.code
}

/** A missing dictionary's name from its id, as a saved preference holds it. */
private fun fallbackName(id: String): String {
    var name = id.substringAfterLast('/')
    for (suffix in listOf(".ifo.gz", ".ifo", ".idx.gz", ".idx")) {
        if (name.endsWith(suffix)) {
            name = name.dropLast(suffix.length)
            break
        }
    }
    return name
}

internal fun PacksSnapshot.jobOf(id: String): PackJob? = when {
    working?.id == id -> PackJob.Working(working.step)
    id in queued -> PackJob.Queued
    else -> failed.firstOrNull { it.id == id && it.error != PackError.Cancelled }?.let { PackJob.Failed(it.error) }
}
