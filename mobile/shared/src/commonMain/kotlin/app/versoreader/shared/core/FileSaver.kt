package app.versoreader.shared.core

import kotlinx.coroutines.flow.Flow

/** Why saving a file through the platform's picker didn't happen. */
sealed interface SaveResult {
    /** The file was written. */
    data object Saved : SaveResult

    /** The picker was closed without choosing a file. */
    data object Cancelled : SaveResult

    /** The chosen file couldn't be written. */
    data object Failed : SaveResult
}

/** Saves text as a file through the platform's create-document picker. */
interface FileSaver {
    /**
     * Files chosen in the picker after the app had closed, and the text for them with it: nothing
     * was saved. Kept until it is collected.
     */
    val lostSaves: Flow<Unit>

    /**
     * Opens the system's create-document picker suggesting [name], and writes [text] to the
     * file the user chooses. Off the main thread; the picker itself needs the activity.
     */
    suspend fun saveText(name: String, mimeType: String, text: String): SaveResult
}