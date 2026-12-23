package app.versoreader.shared.core

import kotlinx.coroutines.flow.StateFlow

/** The saved secrets the phone lets the reader change. A saved key itself never comes back. */
interface Credentials {
    /** The saved DeepL key's plan; null until reading the saved secrets was tried. */
    val deepLKey: StateFlow<SavedDeepLKey?>

    /** Checks a typed DeepL key and saves it in place of the old one. */
    suspend fun setDeepLKey(key: String): DeepLKeyResult

    /** Removes the saved DeepL key; false when that failed and the key stays. */
    suspend fun removeDeepLKey(): Boolean
}

/** Which DeepL plan a key is for. [Unknown] when the saved keys couldn't be read for now: there may be one. */
enum class DeepLTier { Free, Pro, Unknown }

/** The saved DeepL key as the UI may know it: only its plan, null without a key. */
data class SavedDeepLKey(val tier: DeepLTier?)

/** What became of a typed DeepL key. Anything but [Saved] leaves the old key in place. */
enum class DeepLKeyResult { Saved, Empty, TooLong, Invalid, Failed }
