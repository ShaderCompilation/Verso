package app.versoreader.shared.core

import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread
import kotlin.test.Test
import kotlin.test.assertEquals

class BridgeDispatcherTest {
    @Test
    fun whateverIsTakenWhileStoppingStillRuns() = repeat(200) {
        val ran = AtomicInteger()
        val dispatcher = BridgeDispatcher {}
        var taken = 0
        val posting = thread { while (dispatcher.post { ran.incrementAndGet() }) taken++ }
        dispatcher.shutdown()
        posting.join()
        assertEquals(taken, ran.get())
    }
}
