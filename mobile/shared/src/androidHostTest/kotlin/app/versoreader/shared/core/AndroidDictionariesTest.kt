package app.versoreader.shared.core

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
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

class AndroidDictionariesTest {
    /** Panics once [panics] is set. */
    private class Worker : RustDictionary(NoHandle) {
        private var next = 1uL
        var panics = false
        var ready = emptyList<Event>()

        override fun lookup(text: String, bookLanguage: String?): ULong {
            if (panics) throw MobileException.Panicked("test")
            return next++
        }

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
    private val dictionaries = AndroidDictionaries(dispatcher, { Worker().also { opened += it } }) { null }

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

            // Each new object numbers its lookups from 1 again.
            assertEquals(1, dictionaries.lookupWord("fox"))
            dispatcher.call { dictionaries.close() }
            assertEquals(Triple(1L, LookupState.Error, true), next())
            assertEquals(1, dictionaries.lookupWord("fox"))
            drain { ready = listOf(answer(1u, RustState.NOT_FOUND, true)) }
            assertEquals(Triple(1L, LookupState.NotFound, true), next())
            opened.last().panics = true
            assertNull(dictionaries.lookupWord("wolf"))
            assertNull(answers.tryReceive().getOrNull(), "an answered lookup doesn't fail afterwards")
            coroutineContext.cancelChildren()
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
