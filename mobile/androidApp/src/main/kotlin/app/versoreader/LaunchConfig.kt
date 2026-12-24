package app.versoreader

import java.io.File

/** Directories passed to [app.versoreader.shared.core.AndroidVersoCore]. */
internal data class StorageDirs(
    val filesDir: File,
    val cacheDir: File,
    /** Never backed up: `noBackupFilesDir`, or a scenario's own folder. */
    val secretsDir: File,
    val isolated: Boolean,
)

/** Optional deterministic display overrides supplied only in debug builds. */
internal data class DisplayOverrides(
    val localeTag: String? = null,
    val theme: String? = null,
    val reducedMotion: Boolean? = null,
)

/** Outcome of inspecting a launch intent in [DebugHarness]. */
internal data class LaunchResult(
    val storageChanged: Boolean = false,
    val displayChanged: Boolean = false,
    val handled: Boolean = false,
)
