package app.versoreader.shared.design

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.versoreader.shared.core.AppearancePalette

enum class Palette { Modern, Warm, Nord, Dracula, GitHub, TokyoNight }
enum class InterfaceMode { System, Light, Dark, Black }

/** The steps for gaps and paddings, instead of literal sizes. */
object Space {
    val xs = 4.dp
    val s = 8.dp
    val m = 12.dp
    val l = 16.dp
    val xl = 24.dp
}

object Layout {
    val unit = 4.dp
    val gap = unit * 4
    /** Above a section's title. */
    val sectionSpace = 14.dp
    val toggleHeight = 56.dp
    /** A shared row, with a second line of text or without one. */
    fun rowHeight(hint: Boolean) = if (hint) 60.dp else 52.dp
    val touchTarget = 48.dp
    /** A control is drawn this high, centred in a [touchTarget] that a finger still hits. */
    val controlHeight = 40.dp
    /** The room above and below a control's fill. */
    val controlInset = (touchTarget - controlHeight) / 2
    val coverElevation = 4.dp
    val sheetElevation = 12.dp
    /**
     * The three corner sizes: small items (a segment, a thumbnail), controls, and cards and sheets.
     * Only dots and icon buttons are circles. The `Dp`s are for shapes that round some corners only.
     */
    val itemCorner = 8.dp
    val controlCorner = 12.dp
    val cardCorner = 20.dp
    val itemShape = RoundedCornerShape(itemCorner)
    val controlShape = RoundedCornerShape(controlCorner)
    val cardShape = RoundedCornerShape(cardCorner)
    /** For screens not yet on the three sizes; don't use them in new code. */
    val pill = RoundedCornerShape(50)
    val hero = RoundedCornerShape(25.dp)
    /** What Material components take by default: a field and a chip are controls, a dialog and a sheet cards. */
    val shapes = Shapes(
        extraSmall = itemShape,
        small = itemShape,
        medium = controlShape,
        large = cardShape,
        extraLarge = cardShape,
    )

    fun gutter(width: Dp) = width * 0.05f
    fun sheetGutter(width: Dp) = minOf(width * 0.06f, 26.dp)
}

private data class Colors(val base: Color, val ink: Color, val accent: Color, val dye: Color, val shade: Color)

private val modern = Colors(Color(0xFFF7F9FF), Color(0xFF111935), Color(0xFF2148BC), Color(0xFFE2EAFF), Color(0xFF515973))
private val warm = Colors(Color(0xFFFCF5E6), Color(0xFF382519), Color(0xFF913819), Color(0xFFF5DFC4), Color(0xFF745641))
private val modernDark = Colors(Color(0xFF141926), Color(0xFFF0F4FF), Color(0xFFABC3FF), Color(0xFF273352), Color(0xFFB7BFD6))
private val warmDark = Colors(Color(0xFF261B17), Color(0xFFFFF5E8), Color(0xFFFFBB94), Color(0xFF48302A), Color(0xFFD9C2AE))
// Each dye stands at least 1.14:1 off its base, so a filled control shows its shape.
// Nord's accent is Frost darkened until it reads at 4.5:1 on that dye.
private val nord = Colors(Color(0xFFECEFF4), Color(0xFF2E3440), Color(0xFF4A6282), Color(0xFFD8DEE9), Color(0xFF4C566A))
private val nordDark = Colors(Color(0xFF2E3440), Color(0xFFECEFF4), Color(0xFF88C0D0), Color(0xFF3B4252), Color(0xFFD8DEE9))
private val dracula = Colors(Color(0xFFFFFBEB), Color(0xFF1F1F1F), Color(0xFFA3144D), Color(0xFFCFCFDE), Color(0xFF595440))
private val draculaDark = Colors(Color(0xFF282A36), Color(0xFFF8F8F2), Color(0xFF8BE9FD), Color(0xFF44475A), Color(0xFFBCC2D3))
private val github = Colors(Color(0xFFFFFFFF), Color(0xFF1F2328), Color(0xFF0969DA), Color(0xFFEEF0F2), Color(0xFF59636E))
private val githubDark = Colors(Color(0xFF0D1117), Color(0xFFF0F6FC), Color(0xFF4493F8), Color(0xFF191F26), Color(0xFF9198A1))
// Tokyo Night Light's muted #707280 is under 4.5:1 on its own paper; this is it darkened.
private val tokyoNight = Colors(Color(0xFFE6E7ED), Color(0xFF343B59), Color(0xFF2959AA), Color(0xFFD6D8DF), Color(0xFF5A5B66))
private val tokyoNightDark = Colors(Color(0xFF1A1B26), Color(0xFFA9B1D6), Color(0xFF7AA2F7), Color(0xFF242635), Color(0xFF9699A8))

internal fun AppearancePalette.toPalette(): Palette = when (this) {
    AppearancePalette.Modern -> Palette.Modern
    AppearancePalette.Warm -> Palette.Warm
    AppearancePalette.Nord -> Palette.Nord
    AppearancePalette.Dracula -> Palette.Dracula
    AppearancePalette.GitHub -> Palette.GitHub
    AppearancePalette.TokyoNight -> Palette.TokyoNight
}

internal fun Palette.toAppearancePalette(): AppearancePalette = when (this) {
    Palette.Modern -> AppearancePalette.Modern
    Palette.Warm -> AppearancePalette.Warm
    Palette.Nord -> AppearancePalette.Nord
    Palette.Dracula -> AppearancePalette.Dracula
    Palette.GitHub -> AppearancePalette.GitHub
    Palette.TokyoNight -> AppearancePalette.TokyoNight
}

internal fun interfaceScheme(palette: Palette, mode: InterfaceMode, systemDark: Boolean): ColorScheme {
    val dark = when (mode) {
        InterfaceMode.System -> systemDark
        InterfaceMode.Light -> false
        InterfaceMode.Dark, InterfaceMode.Black -> true
    }
    val colors = when (palette) {
        Palette.Modern -> if (dark) modernDark else modern
        Palette.Warm -> if (dark) warmDark else warm
        Palette.Nord -> if (dark) nordDark else nord
        Palette.Dracula -> if (dark) draculaDark else dracula
        Palette.GitHub -> if (dark) githubDark else github
        Palette.TokyoNight -> if (dark) tokyoNightDark else tokyoNight
    }
    val base = if (mode == InterfaceMode.Black) Color.Black else colors.base
    val scheme = if (dark) darkColorScheme() else lightColorScheme()
    return with(colors) {
        scheme.copy(
            background = base, onBackground = ink, surface = base, onSurface = ink,
            surfaceVariant = dye, onSurfaceVariant = shade, surfaceTint = accent,
            surfaceContainerLowest = base, surfaceContainerLow = base, surfaceContainer = base,
            surfaceContainerHigh = dye, surfaceContainerHighest = dye,
            surfaceBright = dye, surfaceDim = base,
            primary = accent, onPrimary = base, primaryContainer = dye, onPrimaryContainer = accent,
            secondary = accent, onSecondary = base, secondaryContainer = dye, onSecondaryContainer = accent,
            tertiary = accent, onTertiary = base, tertiaryContainer = dye, onTertiaryContainer = accent,
            outline = shade, outlineVariant = ink.copy(alpha = 0.12f),
            inverseSurface = ink, inverseOnSurface = base,
            error = if (dark) Color(0xFFFFA8A8) else Color(0xFFAD313D), onError = base,
            scrim = Color(0xFF080E20),
        )
    }
}

@Composable
internal expect fun interfaceFont(): FontFamily

private fun typography(font: FontFamily): Typography {
    fun style(size: Int, line: Int, weight: Int = 500, tracking: Float = 0f) = TextStyle(
        fontFamily = font, fontWeight = FontWeight(weight), fontSize = size.sp,
        lineHeight = line.sp, letterSpacing = tracking.em,
    )
    return Typography(
        displayLarge = style(57, 68, 800), displayMedium = style(45, 56, 800),
        displaySmall = style(34, 44, 800, -0.06f),
        headlineLarge = style(32, 40, 700), headlineMedium = style(26, 34, 700),
        headlineSmall = style(22, 30, 700, -0.045f),
        titleLarge = style(21, 28, 700, -0.04f), titleMedium = style(16, 24, 700),
        titleSmall = style(14, 20, 700),
        bodyLarge = style(16, 24), bodyMedium = style(15, 22), bodySmall = style(13, 20),
        labelLarge = style(15, 22, 700), labelMedium = style(14, 20, 600), labelSmall = style(12, 18),
    )
}

@Composable
fun VersoTheme(
    palette: Palette = Palette.Modern,
    mode: InterfaceMode = InterfaceMode.System,
    content: @Composable () -> Unit,
) {
    val dark = isSystemInDarkTheme()
    val font = interfaceFont()
    MaterialTheme(
        colorScheme = remember(palette, mode, dark) { interfaceScheme(palette, mode, dark) },
        typography = remember(font) { typography(font) },
        shapes = Layout.shapes,
        content = content,
    )
}
