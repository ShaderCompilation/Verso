package app.versoreader.shared.core

import kotlin.concurrent.thread
import kotlin.test.Test
import kotlin.test.assertEquals

class LinkRepliesTest {
    private val got = mutableListOf<String>()
    private val replies = LinkReplies("lost")

    /** Runs [block] on another thread while a listing is handed over; it must not wait for that. */
    private fun during(block: () -> Unit) {
        val other = thread { block() }
        other.join(5_000)
        check(!other.isAlive) { "waited for the running call" }
    }

    @Test
    fun repliesDuringACallNeverWaitForIt() {
        replies.send({ 1 }) { got += "first $it" }
        replies.send({
            during {
                replies.answer(1, "a")
                replies.answer(2, "b")
                replies.answer(7, "of an import")
            }
            2
        }) { got += "second $it" }
        assertEquals(listOf("first a", "second b"), got)
        replies.answer(2, "again")
        assertEquals(2, got.size, "each is answered once")
    }

    @Test
    fun losingTheLibraryAnswersWaitingAndRunningCalls() {
        replies.send({ 1 }) { got += "first $it" }
        replies.send({
            during { replies.failAll() }
            2
        }) { got += "second $it" }
        replies.send({ null }) { got += "refused $it" }
        assertEquals(listOf("first lost", "second lost", "refused lost"), got)
    }

    @Test
    fun aForgottenCallIsNotAnswered() {
        val request = replies.send({ 1 }) { got += it }!!
        replies.forget(request)
        replies.answer(request, "late")
        assertEquals(emptyList(), got)
    }
}
