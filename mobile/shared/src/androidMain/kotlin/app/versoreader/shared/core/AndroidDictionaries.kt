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
    private val handle: BridgeObject<RustDictionary> = BridgeObject("dictionary", open) { failLookup() }

    /** The lookup without its last answer, by request id, and its text. */
    private var pendingLookup: Pair<Long, String>? = null
    private val lookups = MutableSharedFlow<LookupResult>(extraBufferCapacity = 32)
    private val packsFlow = MutableStateFlow<PacksSnapshot?>(null)
    private val manageFailures = MutableSharedFlow<DictionaryManageError>(extraBufferCapacity = 16)
    override val packs: StateFlow<PacksSnapshot?> = packsFlow.asStateFlow()
    override val failures: SharedFlow<DictionaryManageError> = manageFailures.asSharedFlow()
    override val lookupResults: SharedFlow<LookupResult> = lookups.asSharedFlow()

    override suspend fun lookupWord(text: String, selected: Boolean): Long? = dispatcher.call {
        try {
            val session = if (selected) reader() else null
            handle.use {
                val id = if (session != null) it.lookupSelection(text, session) else it.lookup(text, null)
                id.toLong().also { request -> pendingLookup = request to text }
            }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "lookup failed: $e")
            null
        }
    }

    override suspend fun showLookupDictionary(dictionaryId: String) {
        dispatcher.call {
            try {
                handle.use { it.show(dictionaryId) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "show failed: $e")
            }
        }
    }

    override suspend fun cancelLookup() {
        dispatcher.call {
            try {
                pendingLookup = null
                // Only an existing dictionary has a lookup to cancel.
                handle.ifOpen { it.cancelLookup() }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "cancel lookup failed: $e")
            }
        }
    }

    override suspend fun refreshPacks() {
        dispatcher.call {
            try {
                handle.use {
                    // The snapshot shows what is saved before the fresh catalog arrives.
                    packsFlow.value = it.packs().toModel()
                    it.refresh()
                }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "refresh packs failed: $e")
            }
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

    override suspend fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean) {
        dispatcher.call {
            try {
                handle.use { it.setDictionaryEnabled(dictionaryId, enabled) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "set_dictionary_enabled failed: $e")
            }
        }
    }

    override suspend fun moveDictionary(dictionaryId: String, position: Int) {
        dispatcher.call {
            try {
                handle.use { it.moveDictionary(dictionaryId, position.coerceAtLeast(0).toUInt()) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "move_dictionary failed: $e")
            }
        }
    }

    override suspend fun createDictionarySet(name: String): String? = dispatcher.call {
        try {
            handle.use { it.createDictionarySet(name) }
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "create_dictionary_set failed: $e")
            null
        }
    }

    override suspend fun renameDictionarySet(id: String, name: String) {
        dispatcher.call {
            try {
                handle.use { it.renameDictionarySet(id, name) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "rename_dictionary_set failed: $e")
            }
        }
    }

    override suspend fun deleteDictionarySet(id: String) {
        dispatcher.call {
            try {
                handle.use { it.deleteDictionarySet(id) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "delete_dictionary_set failed: $e")
            }
        }
    }

    override suspend fun languages(): List<DictionaryLanguage> = dispatcher.call {
        uniffi.verso_mobile.dictionaryLanguages().map { DictionaryLanguage(it.code, it.name, it.nativeName) }
    }.orEmpty()

    override suspend fun setDictionarySetLanguage(id: String, code: String, chosen: Boolean) {
        dispatcher.call {
            try {
                handle.use { it.setDictionarySetLanguage(id, code, chosen) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "set_dictionary_set_language failed: $e")
            }
        }
    }

    override suspend fun setGroupDictionaryEnabled(setId: String, dictionaryId: String, enabled: Boolean) {
        dispatcher.call {
            try {
                handle.use { it.setGroupDictionaryEnabled(setId, dictionaryId, enabled) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "set_group_dictionary_enabled failed: $e")
            }
        }
    }

    override suspend fun moveGroupDictionary(setId: String, dictionaryId: String, position: Int) {
        dispatcher.call {
            try {
                handle.use { it.moveGroupDictionary(setId, dictionaryId, position.coerceAtLeast(0).toUInt()) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "move_group_dictionary failed: $e")
            }
        }
    }

    override suspend fun resetDictionarySetOrder(setId: String) {
        dispatcher.call {
            try {
                handle.use { it.resetDictionarySetOrder(setId) }
            } catch (e: MobileException) {
                VersoLog.e("VersoCore", "reset_dictionary_set_order failed: $e")
            }
        }
    }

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
                if (result.complete && result.requestId == pendingLookup?.first) pendingLookup = null
                publish(result)
            }
            is RustDictionaryEvent.Packs -> packsFlow.value = event.packs.toModel()
            is RustDictionaryEvent.ManageFailed -> if (!manageFailures.tryEmit(event.error.toModel())) {
                VersoLog.w("VersoCore", "dictionary failure dropped: a collector is behind")
            }
        }
    }

    private fun publish(result: LookupResult) {
        if (!lookups.tryEmit(result)) VersoLog.w("VersoCore", "lookup result dropped: a collector is behind")
    }

    /** The dictionary was lost before the lookup's last answer. */
    private fun failLookup() {
        val (id, text) = pendingLookup ?: return
        pendingLookup = null
        publish(
            LookupResult(
                requestId = id,
                query = text,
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
        packsFlow.value = null
    }
}
