package app.versoreader.shared.design

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp

/** Lucide outlines, tinted by the enclosing Icon. See assets/licenses/icons-LICENSE. */
object VersoIcons {
    // The arrows that lead back point the other way in a right-to-left interface.
    val Back = icon("Back", listOf("M19 12H5m7 7-7-7 7-7"), autoMirror = true)
    val Next = outline("Next", "m9 18 6-6-6-6")
    /** A tilted phone between two arrows; Lucide's rotating square looks too much like Share. */
    val Rotate = outline(
        "RotateScreen",
        "M8.6 5.5 5.5 8.6a1.4 1.4 0 0 0 0 2l7.9 7.9a1.4 1.4 0 0 0 2 0l3.1-3.1a1.4 1.4 0 0 0 0-2l-7.9-7.9a1.4 1.4 0 0 0-2 0z",
        "M15 2.5a9.7 9.7 0 0 1 6.5 6.5", "m17.8 1.2-2.8 1.3 1.3 2.8",
        "M9 21.5a9.7 9.7 0 0 1-6.5-6.5", "m6.2 22.8 2.8-1.3-1.3-2.8",
    )
    val Search = outline("Search", "m21 21-4.34-4.34", "M19 11a8 8 0 1 1-16 0 8 8 0 1 1 16 0")
    val Close = outline("Close", "M6 6l12 12M6 18 18 6")
    val Chart = outline("Chart", "M3 3v16a2 2 0 0 0 2 2h16M8 17v-3m5 3V5m5 12V9")
    val Goal = outline("Goal", "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M8 12l3 3 5-6")
    val Check = outline("Check", "M20 6 9 17l-5-5")
    val ArrowRight = outline("ArrowRight", "M5 12h14", "m12 5 7 7-7 7")
    val ArrowDownUp = outline("ArrowDownUp", "m3 16 4 4 4-4", "M7 20V4", "m21 8-4-4-4 4", "M17 4v16")
    val More = outline("More", "M5 12h.1M12 12h.1M19 12h.1")
    val Home = outline(
        "House",
        "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8",
        "M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    )
    val Library = outline("Library", "m16 6 4 14 M12 6v14 M8 8v12 M4 4v16")
    val Notes = outline(
        "Notebook",
        "M2 6h4 M2 10h4 M2 14h4 M2 18h4 M16 2v20",
        "M6 2h12a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z",
    )
    val BookOpen = outline(
        "BookOpen",
        "M12 5v16",
        "M20.001 19A2 2 0 0 0 22 17V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2 5 5 0 0 1 4-2z",
    )
    val Typeface = outline(
        "Type",
        "M12 4v16",
        "M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2",
        "M9 20h6",
    )
    val BookText = outline(
        "BookText",
        "M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H19a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6.5a1 1 0 0 1 0-5H20",
        "M8 11h8",
        "M8 7h6",
    )
    val BookA = outline(
        "BookA",
        "M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H19a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6.5a1 1 0 0 1 0-5H20",
        "m8 13 4-7 4 7",
        "M9.1 11h5.7",
    )
    val Minus = outline("Minus", "M5 12h14")
    val Plus = outline("Plus", "M5 12h14", "M12 5v14")
    val Palette = icon(
        "Palette",
        listOf("M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z"),
        listOf(
            "M14 6.5a0.5 0.5 0 1 1-1 0 0.5 0.5 0 1 1 1 0z",
            "M18 10.5a0.5 0.5 0 1 1-1 0 0.5 0.5 0 1 1 1 0z",
            "M7 12.5a0.5 0.5 0 1 1-1 0 0.5 0.5 0 1 1 1 0z",
            "M9 7.5a0.5 0.5 0 1 1-1 0 0.5 0.5 0 1 1 1 0z",
        ),
    )
    val TextSelect = outline(
        "TextSelect",
        "M5 3a2 2 0 0 0-2 2",
        "M19 3a2 2 0 0 1 2 2",
        "M21 19a2 2 0 0 1-2 2",
        "M5 21a2 2 0 0 1-2-2",
        "M9 3h1M14 3h1M9 21h1M14 21h1",
        "M3 9v1M21 9v1M3 14v1M21 14v1",
        "M7 8h8M7 12h10M7 16h6",
    )
    val Highlighter = outline(
        "Highlighter",
        "m9 11-6 6v3h9l3-3",
        "m22 12-4.6 4.6a2 2 0 0 1-2.8 0l-5.2-5.2a2 2 0 0 1 0-2.8L14 4",
    )
    val Languages = outline(
        "Languages",
        "m5 8 6 6",
        "m4 14 6-6 2-3",
        "M2 5h12",
        "M7 2h1",
        "m22 22-5-10-5 10",
        "M14 18h6",
    )
    val HelpCircle = outline(
        "HelpCircle",
        "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0",
        "M9 9.5a3 2.5 0 0 1 6 0c0 2-2 2-3 3.5",
        "M12 17h.01",
    )
    val Info = outline(
        "Info",
        "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0",
        "M12 16v-4",
        "M12 8h.01",
    )
    val ScrollText = outline(
        "ScrollText",
        "M15 12h-5",
        "M15 8h-5",
        "M19 17V5a2 2 0 0 0-2-2H4",
        "M8 21h12a2 2 0 0 0 2-2v-1a1 1 0 0 0-1-1H11a1 1 0 0 0-1 1v1a2 2 0 1 1-4 0V5a2 2 0 1 0-4 0v2a1 1 0 0 0 1 1h3",
    )
    val Pin = outline(
        "Pin",
        "M12 17v5",
        "M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z",
    )
    val PinOff = outline(
        "PinOff",
        "M12 17v5",
        "M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89",
        "m2 2 20 20",
        "M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11",
    )
    val Eye = outline(
        "Eye",
        "M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0",
        "M15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
    )
    val EyeOff = outline(
        "EyeOff",
        "M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.8 10.8 0 0 1-1.444 2.49",
        "M14.084 14.158a3 3 0 0 1-4.242-4.242",
        "M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143",
        "m2 2 20 20",
    )
    val BookX = outline(
        "BookX",
        "m14.5 7.5-5 5",
        "M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H19a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6.5a1 1 0 0 1 0-5H20",
        "m9.5 7.5 5 5",
    )
    val Undo = outline(
        "Undo2",
        "M9 14 4 9l5-5",
        "M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11",
    )
    val CheckAll = outline(
        "CheckCheck",
        "M18 6 7 17l-5-5",
        "m22 10-7.5 7.5L13 16",
    )
    val Pencil = outline(
        "Pencil",
        "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z",
        "m15 5 4 4",
    )
    val Heart = outline(
        "Heart",
        "M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5",
    )
    val Sun = outline(
        "Sun",
        "M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
        "M12 2v2",
        "M12 20v2",
        "m4.93 4.93 1.41 1.41",
        "m17.66 17.66 1.41 1.41",
        "M2 12h2",
        "M20 12h2",
        "m6.34 17.66-1.41 1.41",
        "m19.07 4.93-1.41 1.41",
    )
    val Moon = outline(
        "Moon",
        "M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401",
    )
    val Smartphone = outline(
        "Smartphone",
        "M8 2h8a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z",
        "M12 18h.01",
    )
    val Monitor = outline(
        "Monitor",
        "M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
        "M8 21h8",
        "M12 17v4",
    )
    val ExternalLink = outline(
        "ExternalLink",
        "M15 3h6v6",
        "M10 14 21 3",
        "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6",
    )
    val Cloud = outline("Cloud", "M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z")
    val Globe = outline(
        "Globe",
        "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0",
        "M2 12h20",
        "M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z",
    )
    val CircleCheck = outline(
        "CircleCheck",
        "M22 11.08V12a10 10 0 1 1-5.93-9.14",
        "m9 11 3 3L22 4",
    )
    val Folder = outline(
        "Folder",
        "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
    )
    val File = outline(
        "File",
        "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z",
        "M14 2v4a2 2 0 0 0 2 2h4",
    )
    val Upload = outline(
        "Upload",
        "M12 3v12",
        "m17 8-5-5-5 5",
        "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4",
    )
    val Refresh = outline(
        "RefreshCw",
        "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8",
        "M21 3v5h-5",
        "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16",
        "M8 16H3v5",
    )
    val Trash = outline(
        "Trash2",
        "M3 6h18",
        "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6",
        "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2",
        "M10 11v6",
        "M14 11v6",
    )
    val Copy = outline(
        "Copy",
        "M8 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2z",
        "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2",
    )
    val Share = outline(
        "Share2",
        "M21 5a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
        "M9 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
        "M21 19a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
        "m8.59 13.51 6.83 3.98",
        "m15.41 6.51-6.82 3.98",
    )
    val Bookmark = outline(
        "Bookmark",
        "M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2z",
    )
    val BookmarkFilled = icon(
        "BookmarkFilled",
        listOf("M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2z"),
        listOf("M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2z"),
    )
    val List = outline(
        "List",
        "M3 5h.01",
        "M3 12h.01",
        "M3 19h.01",
        "M8 5h13",
        "M8 12h13",
        "M8 19h13",
    )
    val ChevronLeft = outline("ChevronLeft", "m15 18-6-6 6-6")
    val ChevronRight = outline("ChevronRight", "m9 18 6-6-6-6")
    val Settings = outline(
        "Settings",
        "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915",
        "M15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
    )
    val Scan = outline(
        "ScanLine",
        "M3 7V5a2 2 0 0 1 2-2h2",
        "M17 3h2a2 2 0 0 1 2 2v2",
        "M21 17v2a2 2 0 0 1-2 2h-2",
        "M7 21H5a2 2 0 0 1-2-2v-2",
        "M7 12h10",
    )
    val Maximize = outline(
        "Maximize",
        "M8 3H5a2 2 0 0 0-2 2v3",
        "M21 8V5a2 2 0 0 0-2-2h-3",
        "M3 16v3a2 2 0 0 0 2 2h3",
        "M16 21h3a2 2 0 0 0 2-2v-3",
    )
    val Download = outline(
        "Download",
        "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4",
        "m7 10 5 5 5-5",
        "M12 15V3",
    )
    val Grip = outline(
        "GripVertical",
        "M9 5h.01",
        "M9 12h.01",
        "M9 19h.01",
        "M15 5h.01",
        "M15 12h.01",
        "M15 19h.01",
    )

    private fun outline(name: String, vararg paths: String): ImageVector = icon(name, paths.toList())

    private fun icon(
        name: String, strokes: List<String>, fills: List<String> = emptyList(), autoMirror: Boolean = false,
    ): ImageVector =
        ImageVector.Builder(name, 22.dp, 22.dp, 24f, 24f, autoMirror = autoMirror).apply {
            strokes.forEach {
                addPath(
                    PathParser().parsePathString(it).toNodes(),
                    stroke = SolidColor(Color.Black), strokeLineWidth = 2f,
                    strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round,
                )
            }
            fills.forEach {
                addPath(
                    PathParser().parsePathString(it).toNodes(),
                    fill = SolidColor(Color.Black),
                )
            }
        }.build()
}
