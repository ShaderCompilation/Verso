package app.versoreader

import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.database.ContentObserver
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.text.TextUtils
import android.view.KeyEvent
import android.view.View
import android.view.ViewTreeObserver
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.platform.createLifecycleAwareWindowRecomposer
import app.versoreader.shared.App
import app.versoreader.shared.core.CreateDocument
import app.versoreader.shared.design.InterfaceMode
import app.versoreader.shared.imports.AndroidImporter
import app.versoreader.shared.reader.AndroidReaderDisplay
import java.util.Locale

class MainActivity : ComponentActivity() {
    private val openDocuments = registerForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        (application as VersoApplication).importer.onPickerResult(uris)
    }
    private val openFolder = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        (application as VersoApplication).importer.onFolderResult(uri)
    }
    private val createDocument = registerForActivityResult(CreateDocument()) { uri ->
        (application as VersoApplication).fileSaver.onResult(uri)
    }
    private val askPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        (application as VersoApplication).localNetwork.onResult(granted)
    }
    private var animatorScale by mutableFloatStateOf(1f)
    private var stillness by mutableStateOf(false)
    private val animatorScaleObserver = object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(selfChange: Boolean) = readAnimatorScale()
    }

    /** Compose's own scale follows only the phone; this one also stops for the app's setting. */
    private val motionScale = object : MotionDurationScale {
        override val scaleFactor: Float get() = if (stillness) 0f else animatorScale
    }
    private val readerDisplay by lazy { AndroidReaderDisplay(this) }

    override fun attachBaseContext(newBase: Context) {
        super.attachBaseContext(DebugHarness.applyActivityOverrides(newBase))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val app = application as VersoApplication
        val launch = if (savedInstanceState == null) app.prepareForIntent(intent) else app.prepareForIntent(null)
        if (needsLocaleRecreate(app.displayOverrides.value.localeTag)) {
            recreate()
            return
        }
        app.importer.attachPicker(
            this,
            launch = { openDocuments.launch(AndroidImporter.MIME_TYPES) },
            launchFolder = { openFolder.launch(null) },
        )
        app.fileSaver.attach(this) { request -> createDocument.launch(request) }
        app.localNetwork.attach(this) { permission -> askPermission.launch(permission) }
        if (savedInstanceState == null && !launch.handled) {
            app.importer.onIntent(intent)
        }
        // Hold the first draw until the app has the saved look and language, so neither flashes a default.
        var ready = false
        // As Compose's default for a window, stopping with the activity, but with our motion scale.
        val recomposer = window.decorView.createLifecycleAwareWindowRecomposer(motionScale, lifecycle)
        setContent(recomposer) {
            val generation by app.coreGeneration.collectAsState()
            val overrides by app.displayOverrides.collectAsState()
            val mode = when (overrides.theme) {
                "dark" -> InterfaceMode.Dark
                "light" -> InterfaceMode.Light
                else -> null
            }
            val reducedMotion = overrides.reducedMotion == true || animatorScale == 0f
            key(generation) {
                App(
                    core = app.core,
                    importer = app.importer,
                    sharing = app.sharing,
                    fileSaver = app.fileSaver,
                    imageLoader = app.imageLoader,
                    pageDecoder = app.pageDecoder,
                    linkOpener = app.linkOpener,
                    readerDisplay = readerDisplay,
                    battery = app.battery,
                    audioPlayer = app.audioPlayer,
                    sleepTimer = app.sleepTimer,
                    mode = mode,
                    onMode = ::keepLaunchTheme,
                    reducedMotion = reducedMotion,
                    onReducedMotion = { stillness = it },
                    languagePlatform = app.languagePlatform,
                    appVersion = app.appVersion,
                    rightToLeft = overrides.localeTag?.let(::isRightToLeft),
                    onReady = { ready = true },
                )
            }
        }
        val content = findViewById<View>(android.R.id.content)
        content.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
            override fun onPreDraw(): Boolean {
                if (ready) {
                    content.viewTreeObserver.removeOnPreDrawListener(this)
                    content.post { app.checkReports() }
                }
                return ready
            }
        })
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        val app = application as VersoApplication
        val launch = app.prepareForIntent(intent)
        if (needsLocaleRecreate(app.displayOverrides.value.localeTag)) {
            recreate()
            return
        }
        app.languagePlatform.refresh()
        if (!launch.handled) {
            app.importer.onIntent(intent)
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        (application as VersoApplication).languagePlatform.refresh()
    }

    override fun onStart() {
        super.onStart()
        contentResolver.registerContentObserver(
            Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE), false, animatorScaleObserver,
        )
        readAnimatorScale()
        readerDisplay.setAppForeground(true)
    }

    override fun onStop() {
        super.onStop()
        contentResolver.unregisterContentObserver(animatorScaleObserver)
        if (!isChangingConfigurations) readerDisplay.setAppForeground(false)
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (readerDisplay.handleVolumeKeyEvent(event)) return true
        return super.dispatchKeyEvent(event)
    }

    override fun onDestroy() {
        (application as VersoApplication).importer.detachPicker(this)
        (application as VersoApplication).fileSaver.detach(this)
        (application as VersoApplication).localNetwork.detach(this)
        super.onDestroy()
    }

    private fun needsLocaleRecreate(wantedTag: String?): Boolean {
        if (wantedTag.isNullOrBlank()) return false
        val wanted = Locale.forLanguageTag(wantedTag)
        if (wanted.language.isEmpty()) return false
        val current = resources.configuration.locales[0]
        return !current.toLanguageTag().equals(wanted.toLanguageTag(), ignoreCase = true)
    }

    override fun onResume() {
        super.onResume()
        (application as VersoApplication).languagePlatform.refresh()
    }

    /**
     * Android draws the launch screen before the app runs, and remembers this theme for it. Before
     * Android 12 it always follows the phone.
     */
    private fun keepLaunchTheme(mode: InterfaceMode) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return
        splashScreen.setSplashScreenTheme(
            when (mode) {
                InterfaceMode.System -> R.style.Theme_Verso
                InterfaceMode.Light -> R.style.Theme_Verso_Light
                InterfaceMode.Dark -> R.style.Theme_Verso_Dark
                InterfaceMode.Black -> R.style.Theme_Verso_Black
            },
        )
    }

    private fun readAnimatorScale() {
        animatorScale = Settings.Global.getFloat(contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
    }
}

private fun isRightToLeft(tag: String): Boolean =
    TextUtils.getLayoutDirectionFromLocale(Locale.forLanguageTag(tag)) == View.LAYOUT_DIRECTION_RTL
