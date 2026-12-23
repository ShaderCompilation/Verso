package app.versoreader

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import kotlinx.coroutines.launch
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.design.*

/** adb shell am start -n app.versoreader/.GalleryActivity */
class GalleryActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            val reading = remember { FontFamily(Font("engine/fonts/Literata-Regular.ttf", assets)) }
            var mode by rememberSaveable { mutableStateOf(InterfaceMode.System) }
            VersoTheme(mode = mode) {
                Surface(Modifier.fillMaxSize()) {
                    Gallery(reading, mode, { mode = it }, ::finish)
                }
            }
        }
    }
}

private enum class Panel { Goal, Rename, Remove }

/** English specimens only. Gallery edits never reach the reader's store. */
@Composable
private fun Gallery(reading: FontFamily, mode: InterfaceMode, setMode: (InterfaceMode) -> Unit, back: () -> Unit) {
    var panel by rememberSaveable { mutableStateOf<Panel?>(null) }
    var stats by rememberSaveable { mutableStateOf(true) }
    var goal by rememberSaveable { mutableStateOf("Off") }
    var name by rememberSaveable { mutableStateOf("Favorites") }
    var removed by rememberSaveable { mutableStateOf(false) }
    var size by rememberSaveable { mutableStateOf(16) }
    var level by rememberSaveable { mutableStateOf(60f) }
    val notices = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val dismiss = { panel = null }

    BoxWithConstraints(Modifier.safeDrawingPadding(), contentAlignment = Alignment.TopCenter) {
        val gutter = Layout.gutter(maxWidth.coerceAtMost(640.dp))
        Column(Modifier.widthIn(max = 640.dp)) {
            VersoHeader("Home and Library", "Back", back)
            Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = gutter)) {
                VersoSection("Statistics")
                VersoToggle(
                    "Show reading statistics", stats, "Hiding the card keeps your history and goal.", VersoIcons.Chart,
                ) { stats = it }
                HorizontalDivider()
                VersoRow("Daily goal", goal, VersoIcons.Goal) { panel = Panel.Goal }
                HorizontalDivider()
                VersoSection("Collections")
                if (!removed) {
                    VersoRow(
                        name, "Rename collection", VersoIcons.Library,
                        action = RowAction("Remove collection") { panel = Panel.Remove },
                    ) { panel = Panel.Rename }
                } else {
                    VersoButton("Restore collection", secondary = true) {
                        notices.currentSnackbarData?.dismiss()
                        removed = false
                    }
                }
                VersoSection("Appearance")
                VersoChoices(InterfaceMode.entries, mode, { it.name }, setMode)
                VersoSection("Filters")
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    VersoFilterChip("All", selected = true) {}
                    VersoFilterChip("Notes", selected = false) {}
                    VersoFilterChip("Blue", selected = false, swatch = Color(0xFF64B5F6)) {}
                }
                VersoSection("Buttons and values")
                VersoButton("Continue reading", icon = VersoIcons.Library) {}
                VersoButton("Cancel", secondary = true) {}
                Spacer(Modifier.height(8.dp))
                VersoStepper("Text size", size, 10..30, { "$it pt" }, "Smaller text", "Larger text", { size += it })
                VersoRange("Brightness", level, 0f..100f, 1, { "${it.toInt()}%" }, { level = it })
                VersoSection("Visual foundations")
                for (palette in Palette.entries) {
                    for (sample in InterfaceMode.entries) {
                        VersoTheme(palette, sample) { Specimen(palette, sample, reading) }
                        Spacer(Modifier.height(Layout.gap))
                    }
                }
            }
        }
        VersoNoticeHost(notices, Modifier.align(Alignment.BottomCenter))
    }
    when (panel) {
        Panel.Goal -> VersoSheet("Daily goal", "Close", dismiss) {
            VersoChoices(listOf("Off", "Time", "Pages"), goal, { it }) { goal = it }
            Text(
                "Streaks update with your goal. Home shows today’s progress after you start reading.",
                style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            VersoButton("Done", onClick = dismiss)
        }
        Panel.Rename -> VersoSheet("Rename collection", "Close", dismiss) {
            var draft by rememberSaveable { mutableStateOf(name) }
            val focus = remember { FocusRequester() }
            VersoField(
                "Collection name", draft, Modifier.focusRequester(focus),
                error = if (draft.isBlank()) "Enter a name" else null,
            ) { if (it.length <= 50) draft = it }
            LaunchedEffect(Unit) { focus.requestFocus() }
            VersoButton("Save", enabled = draft.isNotBlank() && draft.trim() != name) {
                name = draft.trim()
                dismiss()
            }
            VersoButton("Cancel", secondary = true, onClick = dismiss)
        }
        Panel.Remove -> VersoConfirmation(
            "Remove collection?", "Remove “$name”? Books stay in your library.", "Remove", "Cancel", dismiss,
        ) {
            dismiss()
            removed = true
            scope.launch { if (notices.showUndo("Collection removed", "Undo")) removed = false }
        }
        null -> Unit
    }
}

@Composable
private fun Specimen(palette: Palette, mode: InterfaceMode, reading: FontFamily) {
    val colors = MaterialTheme.colorScheme
    val type = MaterialTheme.typography
    Surface(shape = Layout.cardShape, shadowElevation = Layout.coverElevation) {
        Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Text("Verso", style = type.displaySmall, color = colors.primary)
            Text(palette.name, style = type.headlineSmall)
            Text(mode.name, color = colors.onSurfaceVariant, style = type.labelMedium)
            val swatchWidth = 48.dp * LocalDensity.current.fontScale
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((name, color) in listOf(
                    "base" to colors.surface, "ink" to colors.onSurface, "accent" to colors.primary,
                    "dye" to colors.primaryContainer, "shade" to colors.onSurfaceVariant,
                )) {
                    Column(Modifier.weight(1f).widthIn(min = swatchWidth)) {
                        val shape = MaterialTheme.shapes.small
                        Box(Modifier.fillMaxWidth().height(50.dp).background(color, shape).border(1.dp, colors.outlineVariant, shape))
                        Spacer(Modifier.height(6.dp))
                        Text(name, style = type.labelSmall)
                    }
                }
            }
            Text(
                "We had come down to the shore early that morning.",
                fontFamily = reading, fontWeight = FontWeight.Normal, fontSize = 18.sp, lineHeight = 30.sp,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(Layout.gap)) {
                for (icon in listOf(VersoIcons.Home, VersoIcons.Library, VersoIcons.Notes)) {
                    Icon(icon, icon.name, tint = colors.primary)
                }
            }
            Text("Съешь ещё этих мягких французских булок", style = type.bodyMedium)
            Text("قِرَاءَةُ الْكُتُبِ بِاللُّغَةِ الْعَرَبِيَّةِ", style = type.bodyMedium)
        }
    }
}
