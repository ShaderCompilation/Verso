package app.versoreader.shared.core

import kotlin.concurrent.thread
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse

class CachedStringsTest {
    private class Source(override val code: String = "en") : Strings {
        val asked = mutableListOf<String>()
        var onAsk: (String) -> Unit = {}
        override val name: String get() = ask("name")
        override fun t(id: String) = ask("t $id")
        override fun fmt(id: String, args: Map<String, String>) = ask("fmt $id $args")
        override fun count(id: String, count: Long) = ask("count $id $count")

        private fun ask(what: String): String {
            asked += what
            onAsk(what)
            return "$code: $what"
        }
    }

    @Test
    fun eachQuestionIsAskedOnceAndNeverSharesAnAnswer() {
        val source = Source()
        val cached = CachedStrings(source)
        val args = mutableMapOf("name" to "a", "other" to "b")
        fun askAll() = listOf(
            cached.name, cached.t("x"), cached.t("y"), cached.fmt("x", emptyMap()), cached.fmt("x", args),
            cached.fmt("x", mapOf("name" to "b", "other" to "a")), cached.count("x", 1), cached.count("x", 2),
        )

        val first = askAll()
        assertEquals(first, askAll())
        assertEquals(first.size, first.toSet().size)
        assertEquals(first.size, source.asked.size)
        // The caller's map is theirs to change.
        args["name"] = "c"
        assertEquals("en: fmt x {name=c, other=b}", cached.fmt("x", args))
        // Another language has its own cache.
        assertEquals("ru: t x", CachedStrings(Source("ru")).t("x"))
    }

    @Test
    fun onlyTheAnswersUsedLastAndShortOnesAreKept() {
        val source = Source()
        val cached = CachedStrings(source, maxEntries = 2, maxText = 20)
        cached.t("a")
        cached.t("b")
        cached.t("a")
        cached.t("c") // Drops b, not a.
        source.asked.clear()
        cached.t("a")
        cached.t("b")
        assertEquals(listOf("t b"), source.asked)

        source.asked.clear()
        val longArgument = mapOf("v" to "x".repeat(20))
        val longAnswer = "y".repeat(16)
        repeat(2) {
            cached.fmt("a", longArgument)
            cached.t(longAnswer)
        }
        assertEquals(4, source.asked.size)
    }

    @Test
    fun aFailedCallIsAskedAgain() {
        val source = Source()
        val cached = CachedStrings(source)
        source.onAsk = { error("native") }
        assertFailsWith<IllegalStateException> { cached.t("x") }
        source.onAsk = {}
        assertEquals("en: t x", cached.t("x"))
    }

    @Test
    fun aSlowCallDoesNotBlockOtherThreads() {
        val source = Source()
        val cached = CachedStrings(source)
        cached.t("kept")
        source.onAsk = { what ->
            if (what == "t slow") {
                val other = thread(isDaemon = true) { cached.t("kept") }
                other.join(5_000)
                assertFalse(other.isAlive)
            }
        }
        cached.t("slow")
    }
}
