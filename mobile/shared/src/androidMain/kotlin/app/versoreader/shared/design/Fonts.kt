package app.versoreader.shared.design

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight

/** Literata from the engine assets. No Bold is bundled, so bold draws SemiBold. */
@Composable
internal actual fun readingFont(): FontFamily {
    val assets = LocalContext.current.assets
    return remember(assets) {
        FontFamily(
            Font("engine/fonts/Literata-Regular.ttf", assets),
            Font("engine/fonts/Literata-SemiBold.ttf", assets, weight = FontWeight.SemiBold),
            Font("engine/fonts/Literata-Italic.ttf", assets, style = FontStyle.Italic),
            Font("engine/fonts/Literata-SemiBoldItalic.ttf", assets, FontWeight.SemiBold, FontStyle.Italic),
        )
    }
}

/** Android shapes missing scripts with its system fallback fonts in the same layout. */
@Composable
internal actual fun interfaceFont(): FontFamily {
    val assets = LocalContext.current.assets
    return remember(assets) {
        FontFamily((400..800 step 100).map { weight ->
            Font(
                "DMSans.ttf", assets, weight = FontWeight(weight),
                variationSettings = FontVariation.Settings(FontVariation.weight(weight)),
            )
        })
    }
}
