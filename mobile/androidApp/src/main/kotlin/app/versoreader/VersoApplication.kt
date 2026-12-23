package app.versoreader

import android.app.ActivityManager
import android.app.Application
import android.content.Intent
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import app.versoreader.shared.core.AndroidBatteryMonitor
import app.versoreader.shared.core.AndroidBookSource
import app.versoreader.shared.core.AndroidFileSaver
import app.versoreader.shared.core.AndroidLanguagePlatform
import app.versoreader.shared.core.AndroidNetworkMonitor
import app.versoreader.shared.core.AndroidSharing
import app.versoreader.shared.core.AndroidVersoCore
import app.versoreader.shared.core.BatteryMonitor
import app.versoreader.shared.core.LanguagePlatform
import app.versoreader.shared.core.Sharing
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.covers.CoverLoader
import app.versoreader.shared.covers.versoImageLoader
import app.versoreader.shared.imports.AndroidImporter
import app.versoreader.shared.reader.AndroidLinkOpener
import app.versoreader.shared.reader.AndroidPageDecoder
import app.versoreader.shared.reader.LinkOpener
import coil3.ImageLoader
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Holds the bridge objects in app scope, never in an activity. */
class VersoApplication : Application() {
    private val coreLock = Any()
    private var androidCore: AndroidVersoCore? = null
    private var activeStorage: StorageDirs? = null

    val core: VersoCore
        get() = ensureCore()

    lateinit var importer: AndroidImporter
        private set
    lateinit var sharing: Sharing
        private set
    lateinit var fileSaver: AndroidFileSaver
        private set
    lateinit var coverLoader: CoverLoader
        private set
    lateinit var imageLoader: ImageLoader
        private set
    lateinit var pageDecoder: AndroidPageDecoder
        private set
    lateinit var linkOpener: LinkOpener
        private set
    lateinit var battery: BatteryMonitor
        private set
    val languagePlatform: LanguagePlatform by lazy { AndroidLanguagePlatform(this) }
    val appVersion: String by lazy {
        @Suppress("DEPRECATION")
        packageManager.getPackageInfo(packageName, 0).versionName ?: ""
    }

    private val _coreGeneration = MutableStateFlow(0)
    internal val coreGeneration: StateFlow<Int> = _coreGeneration.asStateFlow()

    private val _displayOverrides = MutableStateFlow(DisplayOverrides())
    internal val displayOverrides: StateFlow<DisplayOverrides> = _displayOverrides.asStateFlow()

    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    override fun onCreate() {
        super.onCreate()
        importer = AndroidImporter(this)
        sharing = AndroidSharing(this)
        fileSaver = AndroidFileSaver(this)
        battery = AndroidBatteryMonitor(this)
        pageDecoder = AndroidPageDecoder(this)
        linkOpener = AndroidLinkOpener(this)
        _displayOverrides.value = DebugHarness.displayOverrides(this)
        ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
            private var startedOnce = false

            override fun onStart(owner: LifecycleOwner) {
                val core = androidCore
                // Returning to the app may find files changed or a folder's grant gone.
                if (startedOnce && core != null && !core.linked.linkedScan.value.running) {
                    core.linked.scanLinkedFolders(automatic = true)
                }
                // The open book is checked first, then the others; a start does it by itself.
                core?.reader?.value?.foreground(appReturned = startedOnce)
                if (startedOnce && core?.sync?.setup?.value != null) appScope.launch { core.sync.returned() }
                startedOnce = true
            }

            override fun onStop(owner: LifecycleOwner) {
                val session = androidCore?.reader?.value ?: return
                appScope.launch { session.background() }
            }
        })
    }

    /** Also when the app goes out of sight, where what it keeps is worth less than staying alive. */
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        @Suppress("DEPRECATION")
        if (level >= TRIM_MEMORY_RUNNING_LOW && ::pageDecoder.isInitialized) pageDecoder.onMemoryLow()
    }

    /**
     * Processes any debug launch extras before opening [AndroidVersoCore] so
     * isolated scenario launches never touch the user's real data directories.
     */
    internal fun prepareForIntent(intent: Intent?): LaunchResult {
        val result = DebugHarness.onLaunchIntent(this, intent)
        _displayOverrides.value = DebugHarness.displayOverrides(this)
        ensureCore(forceReopen = result.storageChanged)
        return result
    }

    private fun ensureCore(forceReopen: Boolean = false): VersoCore = synchronized(coreLock) {
        val desired = DebugHarness.resolveStorage(this)
        val existing = androidCore
        if (existing != null && !forceReopen && activeStorage == desired) {
            return existing
        }
        existing?.close()
        if (::imageLoader.isInitialized) {
            try {
                imageLoader.shutdown()
            } catch (_: Exception) {
            }
        }
        val opened = AndroidVersoCore(
            filesDir = desired.filesDir.absolutePath,
            cacheDir = desired.cacheDir.absolutePath,
            assets = assets,
            engineMarker = engineMarker(),
            network = AndroidNetworkMonitor(this),
            bookSource = AndroidBookSource(contentResolver),
            secretsDir = desired.secretsDir.absolutePath,
            lowRam = getSystemService(ActivityManager::class.java)?.isLowRamDevice == true,
        )
        androidCore = opened
        activeStorage = desired
        coverLoader = CoverLoader(opened)
        imageLoader = versoImageLoader(this, coverLoader)
        _coreGeneration.value += 1
        opened
    }

    /** Version name plus install time, so a reinstalled dev build re-extracts. */
    private fun engineMarker(): String {
        @Suppress("DEPRECATION")
        val info = packageManager.getPackageInfo(packageName, 0)
        return "${info.versionName ?: "0"}:${info.lastUpdateTime}"
    }
}
