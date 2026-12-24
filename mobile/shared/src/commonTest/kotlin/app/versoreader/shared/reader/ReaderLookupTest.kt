package app.versoreader.shared.reader

import app.versoreader.shared.core.LookupBaseForms
import app.versoreader.shared.core.LookupDictionary
import app.versoreader.shared.core.LookupEntry
import app.versoreader.shared.core.LookupMatch
import app.versoreader.shared.core.LookupResult
import app.versoreader.shared.core.LookupState
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.test.runTest

class ReaderLookupTest {
    private fun found(
        headword: String,
        matched: String = headword,
        forms: LookupBaseForms? = null,
        dictionary: String = "a",
        complete: Boolean = true,
    ) = LookupResult(
        requestId = 1,
        query = matched,
        state = LookupState.Found,
        complete = complete,
        preparing = null,
        dictionary = LookupDictionary(dictionary, dictionary, forms, listOf(LookupEntry(headword, emptyList()))),
        matches = listOf("a", "b").map { LookupMatch(it, it, matched, listOf(headword)) },
        error = null,
    )

    @Test
    fun theTitleNamesTheEntryAndTheFormItWasFoundBy() {
        val stem = LookupBaseForms("went", 1, parts = false)
        val parts = LookupBaseForms("haustür", 2, parts = true)
        for ((query, result, title) in listOf(
            Triple("went", null, "went" to null),
            Triple("went", found("go", "went", stem), "go" to "went"),
            Triple("gave", found("give up", "gave up", stem), "give up" to "gave up"),
            Triple("mercury", found("Mercury", "mercury"), "Mercury" to null),
            Triple("haustür", found("Haus", "haustür", parts), "haustür" to null),
        )) {
            assertEquals(title, lookupTitle(query, result), query)
        }
    }

    @Test
    fun theCardTakesThreeFifthsUnlessThatIsTooLittle() {
        assertEquals(600, lookupLimit(height = 1000, minHeight = 250))
        assertEquals(300, lookupLimit(height = 400, minHeight = 300), "a low window")
        assertEquals(200, lookupLimit(height = 200, minHeight = 300))
    }

    @Test
    fun aDragMovesTheCardOneStepOrSnapsBack() = runTest {
        val height = LookupHeight(full = false)
        fun layout(room: Int = 1000) = height.layout(limit = 600, room)
        fun ends(velocity: Float = 0f) = height.ends(velocity, fling = 1000f)
        assertEquals(600, layout())
        assertEquals(400, layout(room = 400), "over the keyboard")
        assertEquals(600, layout())

        height.drag(100f)
        assertEquals(700, layout(), "the edge follows the finger")
        assertEquals(LookupRest.Normal, ends())
        assertEquals(LookupRest.Full, ends(velocity = 1000f))
        assertEquals(LookupRest.Normal, ends(velocity = -1000f))
        height.drag(150f)
        assertEquals(LookupRest.Full, ends())
        height.settle(LookupRest.Full, durationMs = 0)
        assertEquals(1000, layout())

        height.drag(-500f)
        assertEquals(600 to 100, layout() to height.sunk, "below normal it slides down at its size")
        assertEquals(LookupRest.Normal, ends(velocity = -1000f), "a flick from the full height stops at the normal one")
        height.settle(LookupRest.Normal, durationMs = 0)
        assertEquals(600 to 0, layout() to height.sunk)

        height.drag(-200f)
        assertEquals(LookupRest.Normal, ends())
        assertEquals(LookupRest.Closed, ends(velocity = -1000f))
        assertEquals(LookupRest.Normal, ends(velocity = 1000f), "a flick back up goes one step")
        height.drag(-150f)
        assertEquals(LookupRest.Closed, ends(), "past half its height")
        height.settle(LookupRest.Closed, durationMs = 0)
        assertEquals(600, height.sunk, "out of sight until it is gone")
    }

    @Test
    fun aFollowedEntryKeepsTheFullHeight() {
        assertTrue(ReaderLookupUi(listOf(LookupVisit("cat")), full = true).visit("dog").full)
    }

    @Test
    fun aDefinitionStaysUntilABetterAnswerIsIn() {
        val shown = LookupVisit("cat", result = found("cat"))
        assertFalse(shown.accepts(found("cat", complete = false)))
        assertTrue(shown.accepts(found("cat")))
        val picked = shown.copy(dictionaryId = "b")
        assertFalse(picked.accepts(found("cat")), "the picked dictionary's own entry is on its way")
        assertTrue(picked.accepts(found("cat", dictionary = "b")))
        assertTrue(picked.accepts(found("cat").copy(matches = emptyList())), "it no longer has the word")
        assertTrue(picked.accepts(found("cat").copy(state = LookupState.Error, dictionary = null)))
    }

    @Test
    fun theHistoryIsBoundedAndKeepsTheSelectedText() {
        var lookup = ReaderLookupUi(listOf(LookupVisit("start")))
        repeat(MAX_LOOKUP_VISITS + 5) { lookup = lookup.visit("word $it") }
        assertEquals(MAX_LOOKUP_VISITS, lookup.visits.size)
        assertEquals("start", lookup.restored().query)
        assertEquals(lookup.visits, lookup.visit(" WORD  ${MAX_LOOKUP_VISITS + 4}").visits, "the same word adds nothing")
    }
}
