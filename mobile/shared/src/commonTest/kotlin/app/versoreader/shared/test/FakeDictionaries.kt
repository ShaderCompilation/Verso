package app.versoreader.shared.test

import app.versoreader.shared.core.BatteryReading
import app.versoreader.shared.core.Dictionaries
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

    override suspend fun showLookupDictionary(dictionaryId: String) {
        shownDictionaries += dictionaryId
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

    var nextSetId = 1
    val createdSets = mutableListOf<String>()
    val renamedSets = mutableListOf<Pair<String, String>>()
    val deletedSets = mutableListOf<String>()
    val languageChanges = mutableListOf<Triple<String, String, Boolean>>()
    val groupEnabledChanges = mutableListOf<Triple<String, String, Boolean>>()
    val groupMoves = mutableListOf<Triple<String, String, Int>>()
    val resetOrders = mutableListOf<String>()

    override suspend fun createDictionarySet(name: String): String {
        createdSets += name
        return "set-" + nextSetId++
    }

    override suspend fun renameDictionarySet(id: String, name: String) {
        renamedSets += id to name
    }

    override suspend fun deleteDictionarySet(id: String) {
        deletedSets += id
    }

    var languages = listOf(
        DictionaryLanguage("en", "English"),
        DictionaryLanguage("de", "German", "Deutsch"),
    )

    override suspend fun languages() = languages

    override suspend fun setDictionarySetLanguage(id: String, code: String, chosen: Boolean) {
        languageChanges += Triple(id, code, chosen)
    }

    override suspend fun setGroupDictionaryEnabled(setId: String, dictionaryId: String, enabled: Boolean) {
        groupEnabledChanges += Triple(setId, dictionaryId, enabled)
    }

    override suspend fun moveGroupDictionary(setId: String, dictionaryId: String, position: Int) {
        groupMoves += Triple(setId, dictionaryId, position)
    }

    override suspend fun resetDictionarySetOrder(setId: String) {
        resetOrders += setId
    }

    override suspend fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean) {
        enabledChanges += dictionaryId to enabled
    }

    val dictionaryMoves = mutableListOf<Pair<String, Int>>()

    override suspend fun moveDictionary(dictionaryId: String, position: Int) {
        dictionaryMoves += dictionaryId to position
    }
}
