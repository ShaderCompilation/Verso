package app.versoreader.shared.test

import app.versoreader.shared.core.Credentials
import app.versoreader.shared.core.DeepLKeyResult
import app.versoreader.shared.core.DeepLTier
import app.versoreader.shared.core.SavedDeepLKey
import kotlinx.coroutines.flow.MutableStateFlow

class FakeCredentials : Credentials {
    override val deepLKey = MutableStateFlow<SavedDeepLKey?>(SavedDeepLKey(null))

    /** What [setDeepLKey] and [removeDeepLKey] answer; anything but Saved keeps the old key. */
    var deepLKeyResult = DeepLKeyResult.Saved
    val typedDeepLKeys = mutableListOf<String>()

    override suspend fun setDeepLKey(key: String): DeepLKeyResult {
        typedDeepLKeys += key
        if (deepLKeyResult == DeepLKeyResult.Saved) {
            deepLKey.value = SavedDeepLKey(if (key.trim().endsWith(":fx")) DeepLTier.Free else DeepLTier.Pro)
        }
        return deepLKeyResult
    }

    override suspend fun removeDeepLKey(): Boolean {
        if (deepLKeyResult == DeepLKeyResult.Saved) deepLKey.value = SavedDeepLKey(null)
        return deepLKeyResult == DeepLKeyResult.Saved
    }
}
