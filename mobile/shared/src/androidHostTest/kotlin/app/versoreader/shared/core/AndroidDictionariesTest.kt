package app.versoreader.shared.core

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import uniffi.verso_mobile.Dictionary as RustDictionary
import uniffi.verso_mobile.DictionaryEvent as Event
import uniffi.verso_mobile.DictionaryManageError as RustDictionaryManageError
import uniffi.verso_mobile.LookupResult as RustResult
import uniffi.verso_mobile.LookupState as RustState
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.NoHandle
import uniffi.verso_mobile.PackStep as RustPackStep
import uniffi.verso_mobile.PackWorking as RustPackWorking
import uniffi.verso_mobile.PacksSnapshot as RustPacksSnapshot

class AndroidDictionariesTest {
    /** Panics once [panics] is set. Numbers its requests on from the object before it, as Rust does. */
    private class Worker(var next: ULong) : RustDictionary(NoHandle) {
        private var looksUp = false
        var panics = false
        var ready = emptyList<Event>()

        override fun lookup(text: String, bookLanguage: String?): ULong {
            if (panics) throw MobileException.Panicked("test")
            looksUp = true
            return next++
        }

        override fun show(dictionaryId: String) = looksUp

        override fun packs() = RustPacksSnapshot(
            revision = 1u,
            catalog = null,
            catalogFresh = false,
            fetching = true,
            catalogError = null,
            installed = emptyList(),
            dictionaries = emptyList(),
            sets = emptyList(),
            warnings = emptyList(),
            working = RustPackWorking("en", RustPackStep.Unpacking),
            queued = listOf("de"),
            failed = emptyList(),
        )

        override fun refresh() {}

        override fun setDictionaryEnabled(dictionaryId: String, enabled: Boolean): ULong {
            if (panics) throw MobileException.Panicked("test")
            return next++
        }

        override fun drain(): List<Event> {
            if (panics) throw MobileException.Panicked("test")
            return ready.also { ready = emptyList() }
        }
    }

    private val dispatcher = BridgeDispatcher {}
    private val opened = mutableListOf<Worker>()
    private val dictionaries = AndroidDictionaries(dispatcher, { Worker(opened.lastOrNull()?.next ?: 1u).also { opened += it } }) { null }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    private suspend fun drain(change: Worker.() -> Unit) {
        dispatcher.call {
            opened.last().change()
            dictionaries.drain()
        }
    }

    private fun answer(id: ULong, state: RustState, complete: Boolean) = Event.Lookup(
        RustResult(
            requestId = id,
            query = "fox",
            state = state,
            complete = complete,
            preparing = null,
            dictionary = null,
            matches = emptyList(),
            sets = emptyList(),
            group = null,
            missingLanguage = null,
            warnings = emptyList(),
            error = null,
        ),
    )

    @Test
    fun aLostObjectFailsOnlyTheLookupStillWaitingAndTheNextOneWorks() = runBlocking {
        withTimeout(5_000) {
            val answers = Channel<LookupResult>(Channel.UNLIMITED)
            launch(start = CoroutineStart.UNDISPATCHED) { dictionaries.lookupResults.collect(answers::send) }
            suspend fun next() = answers.receive().let { Triple(it.requestId, it.state, it.complete) }

            assertEquals(1, dictionaries.lookupWord("fox"))
            drain {
                ready = listOf(answer(1u, RustState.SEARCHING, false), answer(1u, RustState.NOT_FOUND, true))
            }
            assertEquals(Triple(1L, LookupState.Searching, false), next())
            assertEquals(Triple(1L, LookupState.NotFound, true), next())

            assertEquals(2, dictionaries.lookupWord("fox"))
            drain { ready = listOf(answer(2u, RustState.SEARCHING, false)) }
            assertEquals(Triple(2L, LookupState.Searching, false), next())
            drain { panics = true }
            assertEquals(Triple(2L, LookupState.Error, true), next())

            // The new object has no lookup to show another dictionary for; its ids go on.
            assertFalse(dictionaries.showLookupDictionary("a.ifo"))
            assertEquals(3, dictionaries.lookupWord("fox"))
            dispatcher.call { dictionaries.close() }
            assertEquals(Triple(3L, LookupState.Error, true), next())
            assertEquals(4, dictionaries.lookupWord("fox"))
            drain { ready = listOf(answer(4u, RustState.NOT_FOUND, true)) }
            assertEquals(Triple(4L, LookupState.NotFound, true), next())
            opened.last().panics = true
            assertNull(dictionaries.lookupWord("wolf"))
            assertNull(answers.tryReceive().getOrNull(), "an answered lookup doesn't fail afterwards")

            // Showing another dictionary for an answered lookup waits for an answer again.
            dispatcher.call { dictionaries.close() }
            assertEquals(5, dictionaries.lookupWord("fox"))
            drain { ready = listOf(answer(5u, RustState.NOT_FOUND, true)) }
            assertEquals(Triple(5L, LookupState.NotFound, true), next())
            assertTrue(dictionaries.showLookupDictionary("a.ifo"))
            drain { ready = listOf(Event.WorkerGone) }
            assertEquals(Triple(5L, LookupState.Error, true), next())
            coroutineContext.cancelChildren()
        }
    }

    @Test
    fun whileTheObjectRestsNothingLooksUnderWay() = runBlocking {
        withTimeout(5_000) {
            dictionaries.refreshPacks()
            // The first loss goes on with the next object, the second finds none.
            drain { ready = listOf(Event.WorkerGone) }
            dispatcher.call {}
            assertEquals(2 to true, opened.size to dictionaries.packs.value?.fetching)
            drain { ready = listOf(Event.WorkerGone) }
            dispatcher.call {}
            val shown = dictionaries.packs.value!!
            assertEquals(Triple(false, null, emptyList()), Triple(shown.fetching, shown.working, shown.queued))
            assertEquals(2, opened.size)
        }
    }

    /** Sends an edit and returns once it was handed over. */
    private suspend fun CoroutineScope.edit() =
        async(start = CoroutineStart.UNDISPATCHED) { dictionaries.setDictionaryEnabled("a.ifo", false) }
            .also { dispatcher.call {} }

    @Test
    fun everyEditGetsItsOwnOutcomeAlsoWhenTheObjectIsLostOrClosed() = runBlocking {
        withTimeout(5_000) {
            val edits = List(4) { edit() }
            drain {
                val failed = RustDictionaryManageError.PreferencesSave("disk full")
                ready = listOf(
                    Event.Edited(1u, "default", null),
                    Event.EditRefused(2u, RustDictionaryManageError.UnknownDictionary),
                    Event.Edited(3u, "default", failed),
                    Event.WorkerGone,
                )
            }
            assertEquals(
                listOf(
                    DictionaryEditResult.Edited("default", saved = true),
                    DictionaryEditResult.Refused(DictionaryManageError.UnknownDictionary),
                    DictionaryEditResult.Edited("default", saved = false),
                    DictionaryEditResult.Lost,
                ),
                edits.awaitAll(),
            )

            val waiting = edit()
            assertEquals(2, opened.size)
            dispatcher.call { dictionaries.close() }
            assertEquals(DictionaryEditResult.Lost, waiting.await())

            edit().let { made ->
                drain { panics = true }
                assertEquals(DictionaryEditResult.Lost, made.await())
            }
            assertNull(edit().await(), "nothing takes an edit while the object rests")
        }
    }
}
