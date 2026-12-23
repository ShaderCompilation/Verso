package app.versoreader.shared.design

import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.window.DialogWindowProvider
import app.versoreader.shared.LocalReducedMotion

@Composable
internal actual fun DialogMotion() {
    val window = (LocalView.current.parent as? DialogWindowProvider)?.window ?: return
    if (LocalReducedMotion.current) SideEffect { window.setWindowAnimations(0) }
}
