package app.versoreader.shared.core

import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * The installed dictionaries and their groups, the packs to download, and word lookup.
 *
 * An edit of the lists or groups returns its own outcome, or null when it was refused before it
 * was sent and changes nothing. Edits are made in the order they were called, and [packs] follows
 * them. One whose caller leaves before its turn isn't sent; once sent, it is made all the same.
 */
interface Dictionaries {
    /** Lookup results as they are drained: progressive replies, then the complete one. */
    val lookupResults: SharedFlow<LookupResult>

    /**
     * Starts a lookup of [text] in the dictionaries for the open book's
     * language (Rust passes the language the reader resolved, detection
     * included, when it prepared the book); a newer lookup replaces the older. Returns its request id, or
     * null when the dictionaries aren't available. With [selected], the text is
     * the word held in the open book, and a longer phrase around it wins.
     */
    suspend fun lookupWord(text: String, selected: Boolean = false): Long?

    /**
     * Shows another matching dictionary's definition for the latest lookup. False when it can't, as
     * the lookup was lost with the dictionaries: the word must be looked up again.
     */
    suspend fun showLookupDictionary(dictionaryId: String): Boolean

    /** The lookup card closed: the core forgets the lookup and frees its memory. */
    suspend fun cancelLookup()

    /** The latest pack catalog, installed packs, dictionaries and jobs; null until the dictionaries start. */
    val packs: StateFlow<PacksSnapshot?>

    /**
     * A change that no edit asked for couldn't be saved, such as a new pack's place in the lists.
     * Told once until a save has worked again; edits have their own outcome.
     */
    val failures: SharedFlow<DictionaryManageError>

    /**
     * Starts the dictionary object if needed and loads the pack catalog (the saved one first,
     * then a fresh one) and the installed dictionaries.
     */
    suspend fun refreshPacks()

    /** Downloads and installs (or updates) pack [id]; the core refuses it on a low [battery]. */
    suspend fun installPack(id: String, battery: BatteryReading)

    /** Stops pack [id]'s queued or running job. */
    suspend fun cancelPack(id: String)

    /**
     * Removes installed pack [id], keeping its files for an Undo until the next removal or a
     * restart; its dictionaries keep their places in the groups. Undo with [undoRemovePack].
     */
    suspend fun removePack(id: String)

    /** Puts a removed pack [id] back, files, record and place in the order included. */
    suspend fun undoRemovePack(id: String)

    /** Deletes a removed pack [id]'s kept files now; its Undo offer has gone. */
    suspend fun discardRemovedPack(id: String)

    /** Turns one installed dictionary on or off. */
    suspend fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean): DictionaryEditResult?

    /** Moves one installed dictionary to [position] in the main list. */
    suspend fun moveDictionary(dictionaryId: String, position: Int): DictionaryEditResult?

    /** Creates a group named [name]; it follows the main list until customized. */
    suspend fun createDictionarySet(name: String): DictionaryEditResult?

    /** Renames group [id]. */
    suspend fun renameDictionarySet(id: String, name: String): DictionaryEditResult?

    /** Deletes group [id]; the main list can't be deleted. */
    suspend fun deleteDictionarySet(id: String): DictionaryEditResult?

    /** Every language a group can be for, by name. */
    suspend fun languages(): List<DictionaryLanguage>

    /** Adds or removes one of group [id]'s languages; adding takes it from any group that had it. */
    suspend fun setDictionarySetLanguage(id: String, code: String, chosen: Boolean): DictionaryEditResult?

    /** Includes or excludes one dictionary in a group; excluding keeps its place. */
    suspend fun setGroupDictionaryEnabled(setId: String, dictionaryId: String, enabled: Boolean): DictionaryEditResult?

    /** Moves one dictionary inside a group; the group keeps its own order from then on. */
    suspend fun moveGroupDictionary(setId: String, dictionaryId: String, position: Int): DictionaryEditResult?

    /** The group follows the main list's order again. */
    suspend fun resetDictionarySetOrder(setId: String): DictionaryEditResult?
}

/** What a dictionary lookup shows, matching the core's lookup states. */
enum class LookupState { Found, NotFound, NoDictionaries, Disabled, Searching, Indexing, Error }

/** Why a lookup failed before or while reading dictionaries. */
sealed interface LookupError {
    data class QueryTooLong(val maxChars: Int) : LookupError
    data object ReadFailed : LookupError
}

/**
 * A lookup result. Progressive replies arrive with the same [requestId]
 * until [complete]; showing another match's definition answers with the same
 * [requestId] too.
 */
data class LookupResult(
    val requestId: Long,
    /** The query after trimming and joining whitespace. */
    val query: String,
    val state: LookupState,
    val complete: Boolean,
    /** The dictionary whose index is being built, if any. */
    val preparing: LookupPreparing?,
    /** The selected dictionary's definition, when one was found. */
    val dictionary: LookupDictionary?,
    /** Every dictionary that matched, in lookup order. */
    val matches: List<LookupMatch>,
    val error: LookupError?,
    /** Every dictionary group, for choosing the book's. */
    val sets: List<LookupSet> = emptyList(),
    /** The group this lookup searched; null when it never reached one. */
    val group: LookupGroup? = null,
    /** The book's language, when nothing was found and no dictionary for it is on. */
    val missingLanguage: DictionaryLanguage? = null,
)

data class LookupSet(val id: String, val name: String)

/**
 * The group a lookup searched, and the book's or the word's language among its
 * languages that led there; null for the main list and for a group picked by
 * hand in another language.
 */
data class LookupGroup(val setId: String, val language: DictionaryLanguage? = null)

/** A language a dictionary group can be for, by its English name and what its speakers call it. */
data class DictionaryLanguage(val code: String, val name: String, val nativeName: String? = null)

data class LookupPreparing(val dictionaryId: String, val dictionaryName: String)

/** The definition from the selected dictionary. */
data class LookupDictionary(
    val id: String,
    val name: String,
    /** Present when the definition is for base forms or compound parts. */
    val baseForms: LookupBaseForms?,
    val entries: List<LookupEntry>,
)

/** How the query was inflected to find the definition. */
data class LookupBaseForms(val query: String, val count: Int, val parts: Boolean)

data class LookupEntry(val headword: String, val blocks: List<LookupBlock>)

enum class LookupBlockKind { Text, Heading, Gap, Rule, NoticeNoText, NoticeOmitted }

/** A definition block; span offsets are UTF-16 code units into [text]. */
data class LookupBlock(
    val kind: LookupBlockKind,
    /** Indentation depth for nested senses. */
    val depth: Int,
    val text: String,
    val spans: List<LookupSpan>,
)

data class LookupSpan(
    val start: Int,
    val end: Int,
    val bold: Boolean,
    val italic: Boolean,
    val muted: Boolean,
    val phonetic: Boolean,
    val link: Boolean,
)

/** A dictionary that matched the lookup. */
data class LookupMatch(
    val dictionaryId: String,
    val dictionaryName: String,
    val query: String,
    val headwords: List<String>,
)

/** What became of an edit of the lists or groups. */
sealed interface DictionaryEditResult {
    /**
     * It was made, in group [setId]. When it isn't [saved] it counts all the same, but is gone
     * after a restart unless a later save works.
     */
    data class Edited(val setId: String, val saved: Boolean) : DictionaryEditResult

    /** It changed nothing. */
    data class Refused(val reason: DictionaryManageError) : DictionaryEditResult

    /** The dictionaries stopped before they answered; it may be made and saved. */
    data object Lost : DictionaryEditResult
}

/** Why changing a dictionary's preferences failed. */
enum class DictionaryManageError {
    UnknownDictionary,

    /** Refused for another reason, such as a name without letters or too many groups. */
    NotChanged,
    SaveFailed,
}

/** The phone's battery, passed with each pack install; the core refuses a download on a low one. */
data class BatteryReading(val percent: Int, val charging: Boolean)

/** What a pack holds. */
enum class PackKind { Dictionary, Thesaurus }

/** What a pack explains, for grouping the download list. */
enum class PackCategory {
    /** English words explained in English (or another language). */
    EnglishExplanations,

    /** Another language's words explained in English. */
    ToEnglish,

    /** Synonyms for English words. */
    Thesaurus,

    /** A language's words explained in that language. */
    Monolingual,
}

/** A pack's size variant. */
enum class PackVariant { Full, Compact }

/** A pack offered by the catalog, or installed. */
data class PackInfo(
    val id: String,
    val version: String,
    val name: String,
    val description: String,
    val kind: PackKind,
    val category: PackCategory,
    val languageFrom: String,
    val languageTo: String,
    val variant: PackVariant,
    val downloadBytes: Long,
    val unpackedBytes: Long,
    val licence: String,
    /** The installed version when this pack is installed. */
    val installedVersion: String?,
    /** A newer catalog version is offered than the installed one. */
    val updateAvailable: Boolean,
)

/** Why a pack download, install or removal failed, or the catalog didn't load. */
sealed interface PackError {
    data class LowBattery(val percent: Int, val minimum: Int) : PackError
    data class NotEnoughSpace(val needed: Long, val free: Long) : PackError
    data object DiskFull : PackError
    data object NoNetwork : PackError
    data object Timeout : PackError
    data object Unreachable : PackError
    data object Tls : PackError
    data class HttpStatus(val status: Int) : PackError
    data object BadResponse : PackError
    data object Signature : PackError
    data object Damaged : PackError
    data object CatalogTooNew : PackError
    data class CatalogInvalid(val detail: String) : PackError
    data object StaleCatalog : PackError
    data class UpdateApp(val version: String) : PackError
    data object NotOffered : PackError
    data object NotInstalled : PackError

    /** Undoing a removal that isn't set aside any more. */
    data object NotSetAside : PackError
    data class Storage(val detail: String) : PackError
    data object Cancelled : PackError
    data class Other(val detail: String) : PackError
}

/** How far a pack job has got. */
sealed interface PackStep {
    data object Preparing : PackStep
    data class Downloading(val done: Long, val total: Long) : PackStep
    data object Unpacking : PackStep
    data object Installing : PackStep
    data object Removing : PackStep
}

data class PackWorking(val id: String, val step: PackStep)

data class PackFailure(val id: String, val error: PackError)

/** One dictionary's place in a group: its order and whether it answers. */
data class SetDictionary(val id: String, val enabled: Boolean)

/**
 * A group of dictionaries: its languages, whether it keeps its own order or
 * follows the main list, and its dictionaries in order.
 */
data class DictionarySet(
    val id: String,
    val name: String,
    val languages: List<String>,
    /** False while the group follows the main list's order. */
    val customOrder: Boolean,
    val dictionaries: List<SetDictionary>,
)

/** An installed dictionary, from a downloaded pack or the native folder. */
data class InstalledDictionary(
    val id: String,
    val name: String,
    /** The downloaded pack this dictionary came from, when it did. */
    val packId: String?,
    val wordCount: Int?,
    val enabled: Boolean,
    /** True when the dictionary couldn't be read. */
    val unreadable: Boolean,
)

/** The pack catalog, installed packs and dictionaries, and jobs, as of one revision. */
data class PacksSnapshot(
    val revision: Long,
    /** The offered packs; null until a catalog (saved or fetched) has loaded. */
    val catalog: List<PackInfo>?,
    val fetching: Boolean,
    val catalogError: PackError?,
    val installed: List<PackInfo>,
    val dictionaries: List<InstalledDictionary>,
    val sets: List<DictionarySet>,
    val working: PackWorking?,
    val queued: List<String>,
    val failed: List<PackFailure>,
)
