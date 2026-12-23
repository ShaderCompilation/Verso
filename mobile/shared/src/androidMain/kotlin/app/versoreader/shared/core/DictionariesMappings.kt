package app.versoreader.shared.core

import uniffi.verso_mobile.DictionaryManageError as RustDictionaryManageError
import uniffi.verso_mobile.DictionarySet as RustDictionarySet
import uniffi.verso_mobile.InstalledDictionary as RustInstalledDictionary
import uniffi.verso_mobile.LookupBlock as RustLookupBlock
import uniffi.verso_mobile.LookupBlockKind as RustLookupBlockKind
import uniffi.verso_mobile.LookupDictionary as RustLookupDictionary
import uniffi.verso_mobile.LookupEntry as RustLookupEntry
import uniffi.verso_mobile.LookupError as RustLookupError
import uniffi.verso_mobile.LookupMatch as RustLookupMatch
import uniffi.verso_mobile.LookupResult as RustLookupResult
import uniffi.verso_mobile.LookupSpan as RustLookupSpan
import uniffi.verso_mobile.LookupState as RustLookupState
import uniffi.verso_mobile.PackCategory as RustPackCategory
import uniffi.verso_mobile.PackError as RustPackError
import uniffi.verso_mobile.PackInfo as RustPackInfo
import uniffi.verso_mobile.PackKind as RustPackKind
import uniffi.verso_mobile.PackStep as RustPackStep
import uniffi.verso_mobile.PackVariant as RustPackVariant
import uniffi.verso_mobile.PacksSnapshot as RustPacksSnapshot
import uniffi.verso_mobile.SetDictionary as RustSetDictionary

internal fun RustLookupResult.toModel() = LookupResult(
    requestId = requestId.toLong(),
    query = query,
    state = state.toModel(),
    complete = complete,
    preparing = preparing?.let { LookupPreparing(it.dictionaryId, it.dictionaryName) },
    dictionary = dictionary?.toModel(),
    matches = matches.map { it.toModel() },
    error = error?.toModel(),
    sets = sets.map { LookupSet(it.id, it.name) },
    group = group?.let { group ->
        LookupGroup(group.setId, group.language?.let { DictionaryLanguage(it.code, it.name) })
    },
    missingLanguage = missingLanguage?.let { DictionaryLanguage(it.code, it.name) },
)

private fun RustLookupState.toModel() = when (this) {
    RustLookupState.FOUND -> LookupState.Found
    RustLookupState.NOT_FOUND -> LookupState.NotFound
    RustLookupState.NO_DICTIONARIES -> LookupState.NoDictionaries
    RustLookupState.DISABLED -> LookupState.Disabled
    RustLookupState.SEARCHING -> LookupState.Searching
    RustLookupState.INDEXING -> LookupState.Indexing
    RustLookupState.ERROR -> LookupState.Error
}

private fun RustLookupError.toModel(): LookupError = when (this) {
    is RustLookupError.QueryTooLong -> LookupError.QueryTooLong(maxChars.toInt())
    is RustLookupError.ReadFailed -> LookupError.ReadFailed
}

private fun RustLookupDictionary.toModel() = LookupDictionary(
    id = id,
    name = name,
    baseForms = baseForms?.let { LookupBaseForms(it.query, it.count.toInt(), it.parts) },
    entries = entries.map { it.toModel() },
)

private fun RustLookupEntry.toModel() = LookupEntry(headword = headword, blocks = blocks.map { it.toModel() })

private fun RustLookupBlock.toModel() = LookupBlock(
    kind = kind.toModel(),
    depth = depth.toInt(),
    text = text,
    spans = spans.map { it.toModel() },
)

private fun RustLookupBlockKind.toModel() = when (this) {
    RustLookupBlockKind.TEXT -> LookupBlockKind.Text
    RustLookupBlockKind.HEADING -> LookupBlockKind.Heading
    RustLookupBlockKind.GAP -> LookupBlockKind.Gap
    RustLookupBlockKind.RULE -> LookupBlockKind.Rule
    RustLookupBlockKind.NOTICE_NO_TEXT -> LookupBlockKind.NoticeNoText
    RustLookupBlockKind.NOTICE_OMITTED -> LookupBlockKind.NoticeOmitted
}

private fun RustLookupSpan.toModel() = LookupSpan(
    start = start.toInt(),
    end = end.toInt(),
    bold = bold,
    italic = italic,
    muted = muted,
    phonetic = phonetic,
    link = link,
)

private fun RustLookupMatch.toModel() = LookupMatch(
    dictionaryId = dictionaryId,
    dictionaryName = dictionaryName,
    query = query,
    headwords = headwords,
)

internal fun RustPacksSnapshot.toModel() = PacksSnapshot(
    revision = revision.toLong(),
    catalog = catalog?.packs?.map { it.toModel() },
    fetching = fetching,
    catalogError = catalogError?.toModel(),
    installed = installed.map { it.toModel() },
    dictionaries = dictionaries.map { it.toModel() },
    sets = sets.map { it.toModel() },
    working = working?.let { PackWorking(it.id, it.step.toModel()) },
    queued = queued,
    failed = failed.map { PackFailure(it.id, it.error.toModel()) },
)

private fun RustDictionarySet.toModel() = DictionarySet(
    id = id,
    name = name,
    languages = languages,
    customOrder = customOrder,
    dictionaries = dictionaries.map { SetDictionary(it.id, it.enabled) },
)

private fun RustSetDictionary.toModel() = SetDictionary(id = id, enabled = enabled)

private fun RustPackInfo.toModel() = PackInfo(
    id = id,
    version = version,
    name = name,
    description = description,
    kind = when (kind) {
        RustPackKind.DICTIONARY -> PackKind.Dictionary
        RustPackKind.THESAURUS -> PackKind.Thesaurus
    },
    category = when (category) {
        RustPackCategory.ENGLISH_EXPLANATIONS -> PackCategory.EnglishExplanations
        RustPackCategory.TO_ENGLISH -> PackCategory.ToEnglish
        RustPackCategory.THESAURUS -> PackCategory.Thesaurus
        RustPackCategory.MONOLINGUAL -> PackCategory.Monolingual
    },
    languageFrom = languageFrom,
    languageTo = languageTo,
    variant = when (variant) {
        RustPackVariant.FULL -> PackVariant.Full
        RustPackVariant.COMPACT -> PackVariant.Compact
    },
    downloadBytes = downloadBytes.toLong(),
    unpackedBytes = unpackedBytes.toLong(),
    licence = licence,
    installedVersion = installedVersion,
    updateAvailable = updateAvailable,
)

private fun RustInstalledDictionary.toModel() = InstalledDictionary(
    id = id,
    name = name,
    packId = packId,
    wordCount = wordCount?.toInt(),
    enabled = enabled,
    unreadable = error != null,
)

private fun RustPackStep.toModel(): PackStep = when (this) {
    is RustPackStep.Preparing -> PackStep.Preparing
    is RustPackStep.Downloading -> PackStep.Downloading(done.toLong(), total.toLong())
    is RustPackStep.Unpacking -> PackStep.Unpacking
    is RustPackStep.Installing -> PackStep.Installing
    is RustPackStep.Removing -> PackStep.Removing
}

private fun RustPackError.toModel(): PackError = when (this) {
    is RustPackError.LowBattery -> PackError.LowBattery(percent.toInt(), minimum.toInt())
    is RustPackError.NotEnoughSpace -> PackError.NotEnoughSpace(needed.toLong(), free.toLong())
    is RustPackError.DiskFull -> PackError.DiskFull
    is RustPackError.NoNetwork -> PackError.NoNetwork
    is RustPackError.Timeout -> PackError.Timeout
    is RustPackError.Unreachable -> PackError.Unreachable
    is RustPackError.Tls -> PackError.Tls
    is RustPackError.HttpStatus -> PackError.HttpStatus(status.toInt())
    is RustPackError.BadResponse -> PackError.BadResponse
    is RustPackError.Signature -> PackError.Signature
    is RustPackError.Damaged -> PackError.Damaged
    is RustPackError.CatalogTooNew -> PackError.CatalogTooNew
    is RustPackError.CatalogInvalid -> PackError.CatalogInvalid(detail)
    is RustPackError.StaleCatalog -> PackError.StaleCatalog
    is RustPackError.UpdateApp -> PackError.UpdateApp(version)
    is RustPackError.NotOffered -> PackError.NotOffered
    is RustPackError.NotInstalled -> PackError.NotInstalled
    is RustPackError.NotSetAside -> PackError.NotSetAside
    is RustPackError.Storage -> PackError.Storage(detail)
    is RustPackError.Cancelled -> PackError.Cancelled
    is RustPackError.Other -> PackError.Other(detail)
}

internal fun RustDictionaryManageError.toModel(): DictionaryManageError = when (this) {
    is RustDictionaryManageError.UnknownDictionary, is RustDictionaryManageError.UnknownSet ->
        DictionaryManageError.UnknownDictionary
    is RustDictionaryManageError.PreferencesSave -> DictionaryManageError.SaveFailed
    else -> DictionaryManageError.NotChanged
}
