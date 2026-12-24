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
    fun theCardTakesUpToThreeFifthsUnlessThatIsTooLittle() {
        assertEquals(600, lookupLimit(height = 1000, minHeight = 250))
        assertEquals(300, lookupLimit(height = 400, minHeight = 300), "a low window")
        assertEquals(200, lookupLimit(height = 200, minHeight = 300))
    }

    @Test
    fun aDragAndAFollowedEntryKeepTheHeight() = runTest {
        val height = LookupHeight(full = false)
        fun range() = height.range(600, 1000, keeps = false)
        assertEquals(0..600, range())
        height.measured(300)

        height.drag(100f)
        assertEquals(400..600, range(), "the edge follows the finger")
        assertEquals(LookupRest.Normal, height.ends(velocity = 0f, fling = 1000f))
        assertEquals(LookupRest.Full, height.ends(velocity = 1000f, fling = 1000f))
        height.drag(450f)
        assertEquals(850..850, range())
        assertEquals(LookupRest.Full, height.ends(velocity = 0f, fling = 1000f))
        height.settle(LookupRest.Full, durationMs = 0)
        assertEquals(1000..1000, range())
        height.measured(1000)

        val followed = ReaderLookupUi(listOf(LookupVisit("cat")), full = true).visit("dog")
        assertTrue(followed.full)
        assertEquals(1000..1000, range(), "a shorter entry changes nothing")
        height.settle(LookupRest.Normal, durationMs = 0)
        assertEquals(0..600, range())
    }

    @Test
    fun aDragBelowTheNormalHeightClosesTheCardOrSnapsBack() = runTest {
        val height = LookupHeight(full = false)
        // The content is 300 tall, and more only when it has to be.
        fun layout() = height.measured(height.range(600, 1000, keeps = false).let { 300.coerceIn(it) })
        fun drag(by: Float) {
            height.drag(by)
            layout()
        }
        fun ends(velocity: Float = 0f) = height.ends(velocity, fling = 1000f)
        layout()

        drag(-100f)
        assertEquals(100, height.sunk, "it slides down with the finger")
        assertEquals(LookupRest.Normal, ends())
        assertEquals(LookupRest.Closed, ends(velocity = -1000f))
        assertEquals(LookupRest.Normal, ends(velocity = 1000f), "a flick back up goes one step")
        drag(-60f)
        assertEquals(LookupRest.Closed, ends(), "past half its height")
        height.settle(LookupRest.Normal, durationMs = 0)
        layout()
        assertEquals(0, height.sunk)

        height.settle(LookupRest.Full, durationMs = 0)
        layout()
        drag(-800f)
        assertEquals(100, height.sunk)
        assertEquals(LookupRest.Normal, ends(velocity = -1000f), "a flick from the full height stops at the normal one")
        height.settle(LookupRest.Closed, durationMs = 0)
        assertEquals(300, height.sunk, "out of sight until it is gone")
    }

    @Test
    fun switchingTabsNeverShrinksTheCardOrMakesItFull() {
        val height = LookupHeight(full = false)
        height.range(limit = 600, room = 1000, keeps = false)
        height.measured(300)
        for ((content, range) in listOf(
            200 to 300..600,
            450 to 300..600,
            200 to 450..600,
            5000 to 450..600,
            200 to 600..600,
        )) {
            assertEquals(range, height.range(600, 1000, keeps = true))
            height.measured(content.coerceIn(range))
        }
        assertEquals(400..400, height.range(600, 400, keeps = true), "over the keyboard")
        height.measured(400)
        assertEquals(600..600, height.range(600, 1000, keeps = true))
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
