package app.versoreader.shared.design

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier

/** Announces a short message to screen readers; null or blank is ignored. */
@Composable
internal expect fun AccessibilityAnnouncement(text: String?)

/** Keeps a drag that starts here from being taken as the system's edge swipe (Back). */
internal expect fun Modifier.excludeSystemGestures(): Modifier
