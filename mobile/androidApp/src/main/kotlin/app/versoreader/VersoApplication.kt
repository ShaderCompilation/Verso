package app.versoreader

import android.app.ActivityManager
import android.app.Application
import android.app.PendingIntent
import android.content.ComponentCallbacks2
import android.content.Intent
import android.os.Process
import android.os.SystemClock
import android.util.Log
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import app.versoreader.shared.core.AndroidBatteryMonitor
import app.versoreader.shared.core.AndroidBookSource
import app.versoreader.shared.core.AndroidFileSaver
import app.versoreader.shared.core.AndroidLanguagePlatform
import app.versoreader.shared.core.AndroidLocalNetwork
import app.versoreader.shared.core.AndroidNetworkMonitor
import app.versoreader.shared.core.AndroidSharing
import app.versoreader.shared.core.AndroidVersoCore
import app.versoreader.shared.core.AudioPlayer
import app.versoreader.shared.core.BatteryMonitor
import app.versoreader.shared.core.CapturedBuild
import app.versoreader.shared.core.LanguagePlatform
import app.versoreader.shared.core.Sharing
import app.versoreader.shared.core.SleepTimer
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.covers.CoverLoader
import app.versoreader.shared.covers.versoImageLoader
import app.versoreader.shared.imports.AndroidImporter
import app.versoreader.shared.playback.AndroidShakeSource
import app.versoreader.shared.playback.AudioPlaybackHost
import app.versoreader.shared.playback.Media3Backend
import app.versoreader.shared.playback.PlayerSleepTimer
import app.versoreader.shared.playback.SessionAudioPlayer
import app.versoreader.shared.reader.AndroidLinkOpener
import app.versoreader.shared.reader.AndroidPageDecoder
import app.versoreader.shared.reader.LinkOpener
import coil3.ImageLoader
import coil3.memory.MemoryCache
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Holds the bridge objects in app scope, never in an activity. */
class VersoApplication : Application(), AudioPlaybackHost {
    private val coreLock = Any()
    private var androidCore: AndroidVersoCore? = null
    private var activeStorage: StorageDirs? = null

    val core: VersoCore
        get() = ensureCore()

    private lateinit var sessionPlayer: SessionAudioPlayer

    /** The one player of the app, for the main thread; it plays on without an activity. */
    override val audioPlayer: AudioPlayer
        get() {
            ensureCore()
            return sessionPlayer
        }

    private lateinit var playerSleepTimer: PlayerSleepTimer

    /** Follows [audioPlayer]; for the main thread too. */
    val sleepTimer: SleepTimer
        get() {
            ensureCore()
            return playerSleepTimer
        }
    override val audioBackend by lazy { Media3Backend(this) { audioPlayer } }
    override val notificationIcon: Int get() = R.drawable.ic_notification
    override val openApp: PendingIntent
        get() = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).setAction(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER),
            PendingIntent.FLAG_IMMUTABLE,
        )

    lateinit var importer: AndroidImporter
        private set
    lateinit var sharing: Sharing
        private set
    lateinit var fileSaver: AndroidFileSaver
        private set
    lateinit var localNetwork: AndroidLocalNetwork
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

    /** As Rust names it in its own markers: the version there is verso-mobile's Cargo.toml's too. */
    private val runningBuild = CapturedBuild(BuildConfig.VERSION_NAME, BuildConfig.BUILD_ID)
    private lateinit var crashHandler: CrashHandler
    private val reportsChecked = AtomicBoolean(false)

    /** One at a time, so that the last one stays. */
    private val summaries = Dispatchers.IO.limitedParallelism(1)

    override fun onCreate() {
        super.onCreate()
        val storage = DebugHarness.resolveStorage(this)
        crashHandler = CrashHandler(runningBuild, Process.myPid(), Thread.getDefaultUncaughtExceptionHandler())
        crashHandler.reportsDir = storage.reportsDir
        Thread.setDefaultUncaughtExceptionHandler(crashHandler)
        recordSummary(storage)
        importer = AndroidImporter(this)
        sharing = AndroidSharing(this)
        fileSaver = AndroidFileSaver(this)
        localNetwork = AndroidLocalNetwork(this)
        battery = AndroidBatteryMonitor(this)
        pageDecoder = AndroidPageDecoder(this)
        linkOpener = AndroidLinkOpener(this)
        _displayOverrides.value = DebugHarness.displayOverrides(this)
        ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
            private var startedOnce = false

            /** Verso went out of sight behind a system picker it opened itself. */
            private var behindPicker = false

            override fun onStart(owner: LifecycleOwner) {
                pageDecoder.onHidden(false)
                // First, as what follows may ask where the audio is.
                if (::playerSleepTimer.isInitialized) showPlayer(true)
                val core = androidCore
                // Returning to the app may find files changed or a folder's grant gone. Verso's own
                // pickers cover it too, but closing one is no reason to list every folder again.
                val fromPicker = behindPicker
                behindPicker = false
                if (startedOnce && !fromPicker && core != null && !core.linked.linkedScan.value.running) {
                    core.linked.scanLinkedFolders(automatic = true)
                }
                // The open book is checked first, then the others; a start does it by itself.
                core?.reader?.value?.foreground(appReturned = startedOnce)
                if (startedOnce && core?.sync?.setup?.value != null) appScope.launch { core.sync.returned() }
                if (startedOnce && core?.storyteller?.setup?.value?.signedIn == true) {
                    appScope.launch { core.storyteller.returned() }
                }
                startedOnce = true
            }

            // Not in onTrimMemory: Android doesn't call that while the audio plays on, as its service
            // keeps the process important. This comes 700 ms late, so a rotation doesn't get here.
            override fun onStop(owner: LifecycleOwner) {
                behindPicker = importer.pickerOpen || fileSaver.pickerOpen
                pageDecoder.onHidden(true)
                if (::imageLoader.isInitialized) imageLoader.memoryCache?.trimCovers(TRIM_MEMORY_UI_HIDDEN)
                if (androidCore == null) return
                appScope.launch(Dispatchers.Main.immediate) {
                    showPlayer(false)
                    audioPlayer.flush()
                }
                val session = androidCore?.reader?.value ?: return
                appScope.launch { session.background() }
            }
        })
    }

    /** Below Android 14 also with the app on the screen; out of sight, onStop above has freed most. */
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (::imageLoader.isInitialized) imageLoader.memoryCache?.trimCovers(level)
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

    /**
     * Reports what earlier runs left behind, once per process and in its scope: it may wait for the
     * saved logins longer than an activity lives. For after the first draw.
     */
    internal fun checkReports() {
        if (!reportsChecked.compareAndSet(false, true)) return
        val (core, storage) = synchronized(coreLock) { (androidCore ?: return) to (activeStorage ?: return) }
        appScope.launch(Dispatchers.IO) {
            // A scenario keeps its crashes to itself, unless it was given a server of its own.
            if (storage.isolated && DebugHarness.reportUrl(this@VersoApplication) == null) return@launch
            @Suppress("DEPRECATION")
            val installedAtMs = packageManager.getPackageInfo(packageName, 0).lastUpdateTime
            ReportCheck(
                dir = storage.reportsDir,
                isolated = storage.isolated,
                running = runningBuild,
                installedAtMs = installedAtMs,
                exits = { processExits(this@VersoApplication) },
                log = { Log.w("Verso", "[Reports] $it") },
            ).run(core.reports)
        }
    }

    /** For the record Android makes of this process's exit; it asks another process, so off the main thread. */
    private fun recordSummary(storage: StorageDirs) {
        appScope.launch(summaries) {
            try {
                recordProcessSummary(this@VersoApplication, ProcessSummary(runningBuild, storage.isolated))
            } catch (e: RuntimeException) {
                Log.w("Verso", "[Reports] cannot record the running build: $e")
            }
        }
    }

    private fun showPlayer(visible: Boolean) {
        sessionPlayer.visible = visible
        playerSleepTimer.visible = visible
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
        val activityManager = getSystemService(ActivityManager::class.java)
        val opened = AndroidVersoCore(
            filesDir = desired.filesDir.absolutePath,
            cacheDir = desired.cacheDir.absolutePath,
            assets = assets,
            engineMarker = engineMarker(),
            network = AndroidNetworkMonitor(this),
            bookSource = AndroidBookSource(contentResolver),
            secretsDir = desired.secretsDir.absolutePath,
            lowRam = activityManager?.isLowRamDevice == true,
            buildId = BuildConfig.BUILD_ID,
            defaultCrashReports = BuildConfig.DEFAULT_CRASH_REPORTS,
            reportUrl = DebugHarness.reportUrl(this),
            localNetwork = localNetwork,
        )
        androidCore = opened
        activeStorage = desired
        if (crashHandler.reportsDir != desired.reportsDir) {
            // A debug scenario began or ended.
            crashHandler.reportsDir = desired.reportsDir
            recordSummary(desired)
        }
        if (::playerSleepTimer.isInitialized) playerSleepTimer.dispose()
        if (::sessionPlayer.isInitialized) sessionPlayer.dispose()
        val player = SessionAudioPlayer(
            opened, audioBackend, languagePlatform,
            CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate), SystemClock::elapsedRealtime,
        )
        sessionPlayer = player
        playerSleepTimer = PlayerSleepTimer(
            player, opened.settings.current, AndroidShakeSource(this),
            CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate), SystemClock::elapsedRealtime,
        ) { player.timed = it }
        // A headset starts the app without a screen, and then no onStop comes.
        showPlayer(ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED))
        imageLoader = versoImageLoader(
            this, CoverLoader(opened), desired.filesDir.absolutePath,
            heapMiB = activityManager?.memoryClass ?: 256,
        )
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

@Suppress("DEPRECATION")
internal fun MemoryCache.trimCovers(level: Int) {
    when {
        level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW -> clear()
        level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_MODERATE -> trimToSize(size / 2)
    }
}
