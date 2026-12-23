package app.versoreader.shared.test

import app.versoreader.shared.core.BatteryReading
import app.versoreader.shared.core.Dictionaries
import app.versoreader.shared.core.DictionaryEditResult
import app.versoreader.shared.core.DictionaryLanguage
import app.versoreader.shared.core.DictionaryManageError
import app.versoreader.shared.core.LookupResult
import app.versoreader.shared.core.PacksSnapshot
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow

class FakeDictionaries : Dictionaries {
    override val lookupResults = MutableSharedFlow<LookupResult>(extraBufferCapacity = 16)
    val lookups = mutableListOf<String>()
    val shownDictionaries = mutableListOf<String>()
    var nextLookupId = 0L
    /** The lookups that asked for the phrase around the held word. */
    val selectedLookups = mutableListOf<String>()

    override suspend fun lookupWord(text: String, selected: Boolean): Long {
        lookups += text
        if (selected) selectedLookups += text
        return ++nextLookupId
    }

    /** How many of the next shows find the lookup lost with the dictionaries. */
    var lostShows = 0

    override suspend fun showLookupDictionary(dictionaryId: String): Boolean {
        shownDictionaries += dictionaryId
        return if (lostShows > 0) false.also { lostShows-- } else true
    }

    var lookupCancels = 0

    override suspend fun cancelLookup() {
        lookupCancels++
    }

    override val packs = MutableStateFlow<PacksSnapshot?>(null)
    override val failures = MutableSharedFlow<DictionaryManageError>(extraBufferCapacity = 16)
    var packRefreshes = 0
    val installs = mutableListOf<Pair<String, BatteryReading>>()
    val cancelledPacks = mutableListOf<String>()
    val removedPacks = mutableListOf<String>()
    val enabledChanges = mutableListOf<Pair<String, Boolean>>()

    override suspend fun refreshPacks() {
        packRefreshes += 1
    }

    override suspend fun installPack(id: String, battery: BatteryReading) {
        installs += id to battery
    }

    override suspend fun cancelPack(id: String) {
        cancelledPacks += id
    }

    override suspend fun removePack(id: String) {
        removedPacks += id
    }

    val undonePacks = mutableListOf<String>()

    override suspend fun undoRemovePack(id: String) {
        undonePacks += id
    }

    val discardedPacks = mutableListOf<String>()

    override suspend fun discardRemovedPack(id: String) {
        discardedPacks += id
    }

    /** What becomes of the next edits; null makes and saves them. */
    var editFailure: DictionaryEditResult? = null

    private fun edited(setId: String) = editFailure ?: DictionaryEditResult.Edited(setId, saved = true)

    var nextSetId = 1
    val createdSets = mutableListOf<String>()
    val renamedSets = mutableListOf<Pair<String, String>>()
    val deletedSets = mutableListOf<String>()
    val languageChanges = mutableListOf<Triple<String, String, Boolean>>()
    val groupEnabledChanges = mutableListOf<Triple<String, String, Boolean>>()
    val groupMoves = mutableListOf<Triple<String, String, Int>>()
    val resetOrders = mutableListOf<String>()

    override suspend fun createDictionarySet(name: String): DictionaryEditResult? {
        createdSets += name
        return edited("set-" + nextSetId++)
    }

    override suspend fun renameDictionarySet(id: String, name: String): DictionaryEditResult? {
        renamedSets += id to name
        return edited(id)
    }

    override suspend fun deleteDictionarySet(id: String): DictionaryEditResult? {
        deletedSets += id
        return edited(id)
    }

    var languages = listOf(
        DictionaryLanguage("en", "English"),
        DictionaryLanguage("de", "German", "Deutsch"),
    )

    override suspend fun languages() = languages

    override suspend fun setDictionarySetLanguage(id: String, code: String, chosen: Boolean): DictionaryEditResult? {
        languageChanges += Triple(id, code, chosen)
        return edited(id)
    }

    override suspend fun setGroupDictionaryEnabled(setId: String, dictionaryId: String, enabled: Boolean): DictionaryEditResult? {
        groupEnabledChanges += Triple(setId, dictionaryId, enabled)
        return edited(setId)
    }

    override suspend fun moveGroupDictionary(setId: String, dictionaryId: String, position: Int): DictionaryEditResult? {
        groupMoves += Triple(setId, dictionaryId, position)
        return edited(setId)
    }

    override suspend fun resetDictionarySetOrder(setId: String): DictionaryEditResult? {
        resetOrders += setId
        return edited(setId)
    }

    override suspend fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean): DictionaryEditResult? {
        enabledChanges += dictionaryId to enabled
        return edited("default")
    }

    val dictionaryMoves = mutableListOf<Pair<String, Int>>()

    override suspend fun moveDictionary(dictionaryId: String, position: Int): DictionaryEditResult? {
        dictionaryMoves += dictionaryId to position
        return edited("default")
    }
}
