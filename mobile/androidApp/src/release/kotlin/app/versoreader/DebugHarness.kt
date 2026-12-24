package app.versoreader

import android.content.Context
import android.content.Intent

/**
 * Release no-op stub: release builds contain no scenario controls, no isolated
 * debug storage, and no sample library fixtures.
 */
internal object DebugHarness {
    const val isScenarioControlAvailable: Boolean = false

    fun resolveStorage(context: Context): StorageDirs =
        StorageDirs(context.filesDir, context.cacheDir, context.noBackupFilesDir, isolated = false)

    fun displayOverrides(context: Context): DisplayOverrides = DisplayOverrides()

    fun onLaunchIntent(context: Context, intent: Intent?): LaunchResult = LaunchResult()

    fun applyActivityOverrides(base: Context): Context = base
}
