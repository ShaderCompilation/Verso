package app.versoreader.shared.reader

import android.app.Activity
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.graphics.Rect
import android.text.format.DateFormat
import android.os.Build
import android.util.DisplayMetrics
import android.view.KeyEvent
import android.view.RoundedCorner
import android.view.View
import android.view.WindowInsets
import android.view.WindowManager
import androidx.annotation.RequiresApi
import androidx.compose.foundation.layout.WindowInsets as ComposeWindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import app.versoreader.shared.core.AndroidBatteryMonitor
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.Rotation
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.delay

// The scrims enableEdgeToEdge uses.
private val LIGHT_SCRIM = Color.argb(0xe6, 0xff, 0xff, 0xff)
private val DARK_SCRIM = Color.argb(0x80, 0x1b, 0x1b, 0x1b)

private const val LARGE_SCREEN_DP = 600

/** The composition-side reader platform pieces; holds the activity it is shown in. */
class AndroidReaderDisplay(private val activity: Activity) : ReaderDisplay {
    private var effectsOwner: Any? = null
    private var readingActive = false
    private var foreground = true
    private var rotation = Rotation.FollowPhone
    private var keepScreenOn = false
    private var volumeButtons = false
    private var turnHandler: ((Boolean) -> Unit)? = null

    @Composable
    override fun viewport(): ReaderViewport {
        val configuration = LocalConfiguration.current
        // A half turn moves the cutout to the other side without a configuration change.
        val density = LocalDensity.current
        val direction = LocalLayoutDirection.current
        val cutout = ComposeWindowInsets.displayCutout
        val content = remember { activity.findViewById<View>(android.R.id.content) }
        var gaps by remember { mutableStateOf(contentGaps(content)) }
        DisposableEffect(content) {
            val listener = View.OnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> gaps = contentGaps(content) }
            content.addOnLayoutChangeListener(listener)
            gaps = contentGaps(content)
            onDispose { content.removeOnLayoutChangeListener(listener) }
        }
        return remember(
            configuration,
            gaps,
            cutout.getLeft(density, direction),
            cutout.getTop(density),
            cutout.getRight(density, direction),
            cutout.getBottom(density),
        ) {
            // The header's place depends on the final size, so it is decided last.
            computeViewport().insideContent(gaps.left, gaps.top, gaps.right, gaps.bottom).withHeaderPlace()
        }
    }

    /** How far in from the window's edges the content starts; nothing before it is laid out. */
    private fun contentGaps(content: View): Rect {
        if (content.width == 0 || content.height == 0) return Rect()
        val at = IntArray(2)
        content.getLocationInWindow(at)
        val window = content.rootView
        return Rect(
            at[0].coerceAtLeast(0),
            at[1].coerceAtLeast(0),
            (window.width - at[0] - content.width).coerceAtLeast(0),
            (window.height - at[1] - content.height).coerceAtLeast(0),
        )
    }

    private fun computeViewport(): ReaderViewport {
        val dpi = activity.resources.configuration.densityDpi
        val wm = activity.windowManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val metrics = wm.currentWindowMetrics
            val bounds = metrics.bounds
            val cutout = metrics.windowInsets.getInsetsIgnoringVisibility(WindowInsets.Type.displayCutout())
            return ReaderViewport(
                screen = ReaderScreen(
                    width = (bounds.width() - cutout.left - cutout.right).coerceAtLeast(1),
                    height = (bounds.height() - cutout.top - cutout.bottom).coerceAtLeast(1),
                    dpi = dpi,
                ),
                left = cutout.left,
                top = cutout.top,
                right = cutout.right,
                bottom = cutout.bottom,
                camera = topCamera(metrics.windowInsets),
            )
        }
        val dm = DisplayMetrics()
        @Suppress("DEPRECATION")
        wm.defaultDisplay.getRealMetrics(dm)
        var left = 0
        var top = 0
        var right = 0
        var bottom = 0
        var camera: TopCamera? = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val cutout = activity.window.decorView.rootWindowInsets?.displayCutout
            if (cutout != null) {
                camera = topCamera(activity.window.decorView.rootWindowInsets)
                left = cutout.safeInsetLeft
                top = cutout.safeInsetTop
                right = cutout.safeInsetRight
                bottom = cutout.safeInsetBottom
            }
        }
        return ReaderViewport(
            screen = ReaderScreen(
                width = (dm.widthPixels - left - right).coerceAtLeast(1),
                height = (dm.heightPixels - top - bottom).coerceAtLeast(1),
                dpi = dpi,
            ),
            left = left,
            top = top,
            right = right,
            bottom = bottom,
            camera = camera,
        )
    }

    /** The camera at the window's top; null in split screen, where the status bar may stay over that strip. */
    @RequiresApi(Build.VERSION_CODES.P)
    private fun topCamera(insets: WindowInsets?): TopCamera? {
        val cutout = insets?.displayCutout ?: return null
        if (activity.isInMultiWindowMode) return null
        val rects = cutout.boundingRects.filter { it.top < cutout.safeInsetTop }
        if (rects.isEmpty()) return null
        val corner = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            listOf(RoundedCorner.POSITION_TOP_LEFT, RoundedCorner.POSITION_TOP_RIGHT)
                .maxOf { insets.getRoundedCorner(it)?.radius ?: 0 }
        } else {
            0
        }
        return TopCamera(rects.minOf { it.left }, rects.maxOf { it.right }, corner)
    }

    @Composable
    override fun immersive(active: Boolean) {
        val view = LocalView.current
        DisposableEffect(active, view) {
            val window = activity.window
            val controller = WindowCompat.getInsetsController(window, view)
            if (active) {
                controller.systemBarsBehavior =
                    WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                controller.hide(WindowInsetsCompat.Type.systemBars())
            } else {
                controller.show(WindowInsetsCompat.Type.systemBars())
            }
            onDispose {
                if (active) controller.show(WindowInsetsCompat.Type.systemBars())
            }
        }
    }

    @Composable
    override fun systemBarAppearance(lightBackground: Boolean) {
        val view = LocalView.current
        SideEffect {
            val controller = WindowCompat.getInsetsController(activity.window, view)
            controller.isAppearanceLightStatusBars = lightBackground
            controller.isAppearanceLightNavigationBars = lightBackground
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
                // Older phones draw a fixed scrim behind the buttons, which otherwise follows the phone's mode.
                @Suppress("DEPRECATION")
                activity.window.navigationBarColor = if (lightBackground) LIGHT_SCRIM else DARK_SCRIM
            }
        }
    }

    @Composable
    override fun excludeSystemGestures(rects: List<ReaderGestureRect>) {
        val view = LocalView.current
        SideEffect {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                view.systemGestureExclusionRects = rects.map { Rect(it.left, it.top, it.right, it.bottom) }
            }
        }
    }

    @Composable
    override fun rotates(): Boolean {
        val smallestWidth = LocalConfiguration.current.smallestScreenWidthDp
        if (activity.isInMultiWindowMode) return false
        // From Android 16, apps that target it can't choose the orientation on a large screen.
        return Build.VERSION.SDK_INT < Build.VERSION_CODES.BAKLAVA || smallestWidth < LARGE_SCREEN_DP
    }

    @Composable
    override fun readingEffects(
        active: Boolean,
        rotation: Rotation,
        keepScreenOn: Boolean,
        volumeButtons: Boolean,
        onTurn: (forward: Boolean) -> Unit,
    ) {
        val latestOnTurn = rememberUpdatedState(onTurn)
        val owner = remember { Any() }
        DisposableEffect(owner) {
            onDispose {
                if (effectsOwner === owner) {
                    effectsOwner = null
                    readingActive = false
                    turnHandler = null
                    // A rotation-triggered recreation keeps the new activity's effects.
                    if (!activity.isChangingConfigurations && !activity.isDestroyed) applyEffects()
                }
            }
        }
        DisposableEffect(owner, active, rotation, keepScreenOn, volumeButtons) {
            effectsOwner = owner
            readingActive = active
            this@AndroidReaderDisplay.rotation = rotation
            this@AndroidReaderDisplay.keepScreenOn = keepScreenOn
            this@AndroidReaderDisplay.volumeButtons = volumeButtons
            turnHandler = { forward -> latestOnTurn.value(forward) }
            applyEffects()
            onDispose {}
        }
    }

    /** Tells the display whether the app is in the foreground; leaving restores system behaviour. */
    fun setAppForeground(foreground: Boolean) {
        if (this.foreground == foreground) return
        this.foreground = foreground
        applyEffects()
    }

    /** Handles a volume key event, returning true when the reader consumed it. */
    fun handleVolumeKeyEvent(event: KeyEvent): Boolean {
        val key = when (event.keyCode) {
            KeyEvent.KEYCODE_VOLUME_DOWN -> ReaderVolumeKey.Down
            KeyEvent.KEYCODE_VOLUME_UP -> ReaderVolumeKey.Up
            else -> return false
        }
        val action = volumeKeyAction(
            key = key,
            down = event.action == KeyEvent.ACTION_DOWN,
            repeat = event.repeatCount > 0,
            enabled = volumeButtons,
            readerTopmost = readingActive && foreground,
        )
        return when (action) {
            VolumeKeyAction.System -> false
            VolumeKeyAction.Consume -> true
            VolumeKeyAction.TurnForward -> {
                turnHandler?.invoke(true)
                true
            }
            VolumeKeyAction.TurnBack -> {
                turnHandler?.invoke(false)
                true
            }
        }
    }

    private fun applyEffects() {
        if (activity.isDestroyed) return
        val reading = readingActive && foreground
        val wantedOrientation = if (reading) {
            when (rotation) {
                Rotation.FollowPhone -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
                Rotation.Portrait -> ActivityInfo.SCREEN_ORIENTATION_USER_PORTRAIT
                Rotation.Landscape -> ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE
            }
        } else {
            ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
        if (activity.requestedOrientation != wantedOrientation) {
            activity.requestedOrientation = wantedOrientation
        }
        val window = activity.window
        val flags = window.attributes.flags
        val wantedKeepOn = reading && keepScreenOn
        val hasKeepOn = (flags and WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) != 0
        if (wantedKeepOn && !hasKeepOn) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else if (!wantedKeepOn && hasKeepOn) {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
    }

    @Composable
    override fun clockText(): String {
        val configuration = LocalConfiguration.current
        val is24 = DateFormat.is24HourFormat(activity)
        var now by remember { mutableStateOf(System.currentTimeMillis()) }
        LaunchedEffect(is24) {
            while (true) {
                now = System.currentTimeMillis()
                delay(60_000L - now % 60_000L + 50L)
            }
        }
        return remember(now, is24, configuration) {
            val locale = Locale.getDefault()
            val skeleton = if (is24) "Hm" else "hm"
            val pattern = DateFormat.getBestDateTimePattern(locale, skeleton)
            SimpleDateFormat(pattern, locale).format(Date(now))
        }
    }

    @Composable
    override fun batteryPercent(): Int? {
        var tick by remember { mutableStateOf(0) }
        LaunchedEffect(Unit) {
            while (true) {
                delay(60_000L)
                tick++
            }
        }
        return remember(tick) { AndroidBatteryMonitor(activity).reading().percent }
    }
}
