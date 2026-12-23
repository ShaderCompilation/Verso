package app.versoreader.shared.core

import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import uniffi.verso_mobile.BatteryReading as RustBatteryReading
import uniffi.verso_mobile.Dictionary as RustDictionary
import uniffi.verso_mobile.DictionaryEvent as RustDictionaryEvent
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.ReaderSession as RustReaderSession

/**
 * [Dictionaries] over the one UniFFI object, which is made on first use and only
 * touched on the bridge dispatcher. [AndroidVersoCore] drains and closes it.
 */
internal class AndroidDictionaries(
    private val dispatcher: BridgeDispatcher,
    open: () -> RustDictionary?,
    /** The open book's session, for the phrase around its held word. */
    private val reader: () -> RustReaderSession?,
) : Dictionaries {
    private val handle: BridgeObject<RustDictionary> = BridgeObject("dictionary", open) { onLost() }

    /**
     * The object's latest lookup. It is [waiting] until its last answer, and again from a [show] on
     * until the definition of the dictionary [shown] came.
     */
    private class ActiveLookup(val id: Long, val text: String) {
        var waiting = true
        var shown: String? = null

        /** Another dictionary's definition may still come before the one of [shown]. */
        fun answered(result: LookupResult) {
            if (result.requestId != id || !result.complete) return
            val shown = shown
            waiting = shown != null && result.state == LookupState.Found && result.dictionary?.id != shown &&
                result.matches.any { it.dictionaryId == shown }
        }
    }

    private var lookup: ActiveLookup? = null

    /** Rust makes the edits one after another, in the order they were sent. */
    private val operations = Operations<RustDictionary, DictionaryEditResult>(
        dispatcher,
        { call -> handle.use(call) },
        DictionaryEditResult.Lost,
    )
    private val lookups = MutableSharedFlow<LookupResult>(extraBufferCapacity = 32)
    private val packsFlow = MutableStateFlow<PacksSnapshot?>(null)
    private val saveFailures = MutableSharedFlow<DictionaryManageError>(extraBufferCapacity = 16)
    override val packs: StateFlow<PacksSnapshot?> = packsFlow.asStateFlow()
    override val failures: SharedFlow<DictionaryManageError> = saveFailures.asSharedFlow()
    override val lookupResults: SharedFlow<LookupResult> = lookups.asSharedFlow()

    override suspend fun lookupWord(text: String, selected: Boolean): Long? = dispatcher.call {
        try {
            val session = if (selected) reader() else null
            handle.use {
                val id = if (session != null) it.lookupSelection(text, session) else it.lookup(text, null)
                id.toLong().also { request -> lookup = ActiveLookup(request, text) }
            }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "lookup failed: $e")
            null
        }
    }

    override suspend fun showLookupDictionary(dictionaryId: String): Boolean = dispatcher.call {
        try {
            val shown = handle.use { it.show(dictionaryId) } == true
            if (shown) {
                lookup?.let {
                    it.shown = dictionaryId
                    it.waiting = true
                }
            }
            shown
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "show failed: $e")
            false
        }
    } ?: false

    override suspend fun cancelLookup() {
        dispatcher.call {
            try {
                lookup = null
                // Only an existing dictionary has a lookup to cancel.
                handle.ifOpen { it.cancelLookup() }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "cancel lookup failed: $e")
            }
        }
    }

    override suspend fun refreshPacks() {
        dispatcher.call { refresh() }
    }

    /** Reads the lists and the catalog again. Without an object, nothing is under way to show. */
    private fun refresh() {
        try {
            handle.use {
                // The snapshot shows what is saved before the fresh catalog arrives.
                packsFlow.value = it.packs().toModel()
                it.refresh()
            }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "refresh packs failed: $e")
        }
        if (handle.ifOpen {} == null) {
            packsFlow.value = packsFlow.value?.copy(fetching = false, working = null, queued = emptyList())
        }
    }

    override suspend fun installPack(id: String, battery: BatteryReading) {
        dispatcher.call {
            try {
                handle.use { it.installPack(id, RustBatteryReading(battery.percent.coerceIn(0, 100).toUByte(), battery.charging)) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "install_pack failed: $e")
            }
        }
    }

    override suspend fun cancelPack(id: String) {
        dispatcher.call {
            try {
                handle.use { it.cancelPack(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "cancel_pack failed: $e")
            }
        }
    }

    override suspend fun removePack(id: String) {
        dispatcher.call {
            try {
                handle.use { it.removePack(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "remove_pack failed: $e")
            }
        }
    }

    override suspend fun undoRemovePack(id: String) {
        dispatcher.call {
            try {
                handle.use { it.undoRemovePack(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "undo_remove_pack failed: $e")
            }
        }
    }

    override suspend fun discardRemovedPack(id: String) {
        dispatcher.call {
            try {
                handle.use { it.discardRemovedPack(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "discard_removed_pack failed: $e")
            }
        }
    }

    override suspend fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean): DictionaryEditResult? =
        operations.request("set_dictionary_enabled") { it.setDictionaryEnabled(dictionaryId, enabled) }

    override suspend fun moveDictionary(dictionaryId: String, position: Int): DictionaryEditResult? =
        operations.request("move_dictionary") { it.moveDictionary(dictionaryId, position.coerceAtLeast(0).toUInt()) }

    override suspend fun createDictionarySet(name: String): DictionaryEditResult? =
        operations.request("create_dictionary_set") { it.createDictionarySet(name) }

    override suspend fun renameDictionarySet(id: String, name: String): DictionaryEditResult? =
        operations.request("rename_dictionary_set") { it.renameDictionarySet(id, name) }

    override suspend fun deleteDictionarySet(id: String): DictionaryEditResult? =
        operations.request("delete_dictionary_set") { it.deleteDictionarySet(id) }

    override suspend fun languages(): List<DictionaryLanguage> = dispatcher.call {
        uniffi.verso_mobile.dictionaryLanguages().map { DictionaryLanguage(it.code, it.name, it.nativeName) }
    }.orEmpty()

    override suspend fun setDictionarySetLanguage(id: String, code: String, chosen: Boolean): DictionaryEditResult? =
        operations.request("set_dictionary_set_language") { it.setDictionarySetLanguage(id, code, chosen) }

    override suspend fun setGroupDictionaryEnabled(
        setId: String,
        dictionaryId: String,
        enabled: Boolean,
    ): DictionaryEditResult? = operations.request("set_group_dictionary_enabled") {
        it.setGroupDictionaryEnabled(setId, dictionaryId, enabled)
    }

    override suspend fun moveGroupDictionary(
        setId: String,
        dictionaryId: String,
        position: Int,
    ): DictionaryEditResult? = operations.request("move_group_dictionary") {
        it.moveGroupDictionary(setId, dictionaryId, position.coerceAtLeast(0).toUInt())
    }

    override suspend fun resetDictionarySetOrder(setId: String): DictionaryEditResult? =
        operations.request("reset_dictionary_set_order") { it.resetDictionarySetOrder(setId) }

    /** Makes the object if there is none, as opening a book needs it; on the dispatcher. */
    fun start() {
        try {
            handle.use {}
        } catch (e: MobileException) {
            VersoLog.w("VersoCore", "dictionary start failed: $e")
        }
    }

    /** Lets go of the ended reader's lookup and word forms; on the dispatcher. */
    fun readerClosed() {
        try {
            handle.ifOpen { it.readerClosed() }
        } catch (e: MobileException) {
            VersoLog.w("VersoCore", "reader_closed failed: $e")
        }
    }

    /** Hands out the answers that are ready; on the dispatcher. */
    fun drain() = handle.drain({ it.drain() }) { event ->
        when (event) {
            is RustDictionaryEvent.Lookup -> {
                val result = event.result.toModel()
                lookup?.answered(result)
                publish(result)
            }
            is RustDictionaryEvent.Packs -> packsFlow.value = event.packs.toModel()
            is RustDictionaryEvent.Edited -> {
                event.saveError?.let { VersoLog.w("VersoCore", "a dictionary edit isn't saved: $it") }
                operations.answer(event.requestId.toLong(), DictionaryEditResult.Edited(event.set, event.saveError == null))
            }
            is RustDictionaryEvent.EditRefused -> {
                VersoLog.w("VersoCore", "a dictionary edit was refused: ${event.error}")
                operations.answer(event.requestId.toLong(), DictionaryEditResult.Refused(event.error.toModel()))
            }
            is RustDictionaryEvent.SaveFailed -> if (!saveFailures.tryEmit(event.error.toModel())) {
                VersoLog.w("VersoCore", "dictionary failure dropped: a collector is behind")
            }
            RustDictionaryEvent.WorkerGone -> handle.lose()
        }
    }

    private fun publish(result: LookupResult) {
        if (!lookups.tryEmit(result)) VersoLog.w("VersoCore", "lookup result dropped: a collector is behind")
    }

    private fun onLost() {
        settle()
        // The lists and downloads on screen go on with the next object, in a turn of its own:
        // this one may be inside the call that lost the object.
        if (packsFlow.value != null) dispatcher.post { refresh() }
    }

    /** Ends what a lost object will never answer. */
    private fun settle() {
        failLookup()
        operations.lose()
    }

    /** The object was lost: fails its lookup if that waits for an answer. */
    private fun failLookup() {
        val lost = lookup?.takeIf { it.waiting }
        lookup = null
        if (lost == null) return
        publish(
            LookupResult(
                requestId = lost.id,
                query = lost.text,
                state = LookupState.Error,
                complete = true,
                preparing = null,
                dictionary = null,
                matches = emptyList(),
                error = LookupError.ReadFailed,
            ),
        )
    }

    /** Lets go of the object at the app's end; on the dispatcher. */
    fun close() {
        handle.close()
        settle()
        packsFlow.value = null
    }
}
