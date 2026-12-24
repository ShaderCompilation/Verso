package app.versoreader.shared.test

import app.versoreader.shared.core.FileSaver
import app.versoreader.shared.core.SaveResult
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.receiveAsFlow

class FakeFileSaver : FileSaver {
    /** name, mime type, text of each save asked for. */
    val saved = mutableListOf<Triple<String, String, String>>()

    val lost = Channel<Unit>(Channel.CONFLATED)
    override val lostSaves = lost.receiveAsFlow()

    /** What the next save answers; set [gate] to hold it until the test resumes. */
    var result: SaveResult = SaveResult.Saved
    var gate: CompletableDeferred<Unit>? = null

    override suspend fun saveText(name: String, mimeType: String, text: String): SaveResult {
        saved += Triple(name, mimeType, text)
        gate?.await()
        return result
    }
}