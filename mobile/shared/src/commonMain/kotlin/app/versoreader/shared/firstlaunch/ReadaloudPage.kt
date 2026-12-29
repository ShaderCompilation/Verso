package app.versoreader.shared.firstlaunch

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.style.TextIndent
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.CueEnds
import app.versoreader.shared.core.CueGeometry
import app.versoreader.shared.core.CueLine
import app.versoreader.shared.core.DemoAudioPlayer
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ReadaloudHighlight
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.Samples
import app.versoreader.shared.core.SelectionRect
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.design.VersoControlLabel
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.narrationInk
import app.versoreader.shared.design.paperPreviewColors
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.reader.LineShapePath
import app.versoreader.shared.reader.NARRATION_LINE
import app.versoreader.shared.reader.NARRATION_PADDING
import app.versoreader.shared.reader.NarrationMotion
import app.versoreader.shared.reader.NarrationPaint
import app.versoreader.shared.reader.ReaderViewport
import app.versoreader.shared.reader.drawNarration
import app.versoreader.shared.reader.markSlideMillis
import app.versoreader.shared.reader.narrationMark
import app.versoreader.shared.settings.bookTextStyle
import app.versoreader.shared.settings.readingTheme
import kotlin.math.roundToInt

internal data class CueSpan(val start: Int, val end: Int)

internal data class DemoPassage(
    val text: AnnotatedString,
    val spans: List<CueSpan>,
)

/** Returns the index of the cue spoken at [positionMs], or -1 when [cues] is empty. */
internal fun activeCueIndex(positionMs: Int, cues: List<DemoCue> = ReadaloudDemo.cues): Int {
    if (cues.isEmpty()) return -1
    val index = cues.indexOfFirst { positionMs >= it.startMs && positionMs < it.endMs }
    if (index >= 0) return index
    return if (positionMs < cues.first().startMs) 0 else cues.lastIndex
}

/** Builds the tappable English demo passage and records each cue's character range. */
internal fun readaloudDemoPassage(
    cues: List<DemoCue>,
    onCueTap: (Int) -> Unit,
): DemoPassage {
    val spans = mutableListOf<CueSpan>()
    val text = buildAnnotatedString {
        cues.forEachIndexed { index, cue ->
            if (index > 0) append(if (cue.startsParagraph) '\n' else ' ')
            val start = length
            withLink(LinkAnnotation.Clickable("cue-$index", TextLinkStyles(SpanStyle())) { onCueTap(index) }) {
                append(cue.text)
            }
            spans += CueSpan(start, length)
        }
    }
    return DemoPassage(text, spans)
}

/** Where `[start, end)` of cue [index] is in [layout], as the reader gets it for a page: a box per line, of the line's whole height. */
internal fun demoCueGeometry(layout: TextLayoutResult, index: Int, start: Int, end: Int): CueGeometry {
    val rects = mutableListOf<SelectionRect>()
    val lines = mutableListOf<CueLine?>()
    val ends = mutableListOf<CueEnds>()
    val length = layout.layoutInput.text.length
    if (start in 0..<minOf(end, length)) {
        val last = minOf(end, length) - 1
        // The engine takes the font's own offset, close to this in most.
        val underline = (with(layout.layoutInput.density) { layout.layoutInput.style.fontSize.toPx() } * 0.1f).roundToInt()
        for (line in layout.getLineForOffset(start)..layout.getLineForOffset(last)) {
            val lineStart = layout.getLineStart(line)
            val lineEnd = layout.getLineEnd(line, visibleEnd = true)
            val from = maxOf(start, lineStart)
            val to = minOf(last + 1, lineEnd)
            if (from >= to) continue
            val first = layout.getBoundingBox(from)
            val final = layout.getBoundingBox(to - 1)
            val left = minOf(first.left, final.left).roundToInt()
            val top = layout.getLineTop(line).roundToInt()
            val width = maxOf(first.right, final.right).roundToInt() - left
            if (width <= 0) continue
            rects += SelectionRect(left, top, width, layout.getLineBottom(line).roundToInt() - top)
            lines += CueLine(layout.getLineBaseline(line).roundToInt(), xHeight = 0, underline = underline)
            ends += CueEnds(left = from == lineStart, right = to == lineEnd)
        }
    }
    return CueGeometry(listOf(index), rects, lines, ends)
}

internal fun ReadaloudHighlight.labelKey(): String = when (this) {
    ReadaloudHighlight.Tint -> "settings-readaloud-highlight-tint"
    ReadaloudHighlight.Text -> "settings-readaloud-highlight-text"
    ReadaloudHighlight.Underline -> "settings-readaloud-highlight-underline"
    ReadaloudHighlight.Dim -> "settings-readaloud-highlight-dim"
}

/** Releases [player] on step leave, dispose, or ON_STOP. */
@Composable
internal fun DemoAudioLifecycle(player: DemoAudioPlayer) {
    DisposableEffect(player) {
        onDispose { player.release() }
    }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        player.release()
    }
}

@Composable
internal fun ReadaloudPage(
    settings: PhoneSettings,
    dark: Boolean,
    fonts: List<BookFont>,
    player: DemoAudioPlayer,
    samples: Samples,
    onHighlight: (ReadaloudHighlight) -> Unit,
) {
    val playback = player.state.collectAsState()
    val reducedMotion = LocalReducedMotion.current
    DemoAudioLifecycle(player)
    // The page demonstrates itself on each visit; leaving the app stops it until a tap.
    LaunchedEffect(player) { player.play() }

    // The position changes many times a second; the page only when the sentence does.
    val activeIndex by remember(playback) { derivedStateOf { activeCueIndex(playback.value.positionMs) } }
    val playing by remember(playback) { derivedStateOf { playback.value.playing } }
    val paper = paperPreviewColors(settings.readingTheme(dark))
    val accent = MaterialTheme.colorScheme.primary
    val highlight = settings.readaloudHighlight
    val color = settings.readaloudColor
    val paint = remember(color, accent, paper) { NarrationPaint(color, accent, paper.background, paper.text) }
    val ink = narrationInk(color, accent, paper.background)

    val passage = remember(player) {
        readaloudDemoPassage(ReadaloudDemo.cues) { index ->
            ReadaloudDemo.cues.getOrNull(index)?.let { player.seekAndPlay(it.startMs) }
        }
    }
    var textLayout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val density = LocalDensity.current
    val mark = remember(textLayout, passage, activeIndex, highlight, density) {
        val layout = textLayout ?: return@remember null
        val span = passage.spans.getOrNull(activeIndex) ?: return@remember null
        with(density) {
            narrationMark(
                demoCueGeometry(layout, activeIndex, span.start, span.end),
                highlight, NARRATION_LINE.toPx(), NARRATION_PADDING.toPx(),
            )
        }
    }
    val motion = remember { NarrationMotion() }
    val slideMs = markSlideMillis(settings.readaloudMotionMs, reducedMotion)
    LaunchedEffect(motion, mark, slideMs) { motion.show(mark, slideMs) }
    val lineShape = remember { LineShapePath() }

    Column(
        Modifier
            .fillMaxWidth()
            .clip(Layout.itemShape)
            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, Layout.itemShape)
            .background(paper.background),
    ) {
        CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
            Box(Modifier.fillMaxWidth().padding(Space.m)) {
                Text(
                    text = passage.text,
                    modifier = Modifier.fillMaxWidth().drawWithContent {
                        drawContent()
                        val layout = textLayout ?: return@drawWithContent
                        val screen = ReaderScreen(layout.size.width, layout.size.height, (density.density * 160).roundToInt())
                        drawNarration(motion, ReaderViewport(screen), paint, page = null, lineShape)
                        // The reader recolors its picture of the page; here the text itself is drawn again.
                        if (motion.style == ReadaloudHighlight.Text) {
                            motion.forEachArea { left, top, right, bottom ->
                                clipRect(left, top, right, bottom) {
                                    drawRect(paper.background)
                                    drawText(layout, color = ink)
                                }
                            }
                        }
                    },
                    color = paper.text,
                    // Each line break starts a paragraph, and so an indent.
                    style = bookTextStyle(settings.typography, fonts).copy(textIndent = TextIndent(firstLine = 1.2.em)),
                    onTextLayout = { textLayout = it },
                )
            }
        }
        Row(
            Modifier
                .fillMaxWidth()
                .background(MaterialTheme.colorScheme.surfaceContainerLow)
                .padding(horizontal = Space.m, vertical = Space.s),
            horizontalArrangement = Arrangement.spacedBy(Space.s),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val playLabel = tr(if (playing) "audio-pause" else "audio-play")
            Surface(
                modifier = Modifier
                    .heightIn(min = Layout.touchTarget)
                    .clip(Layout.controlShape)
                    .clickable(role = Role.Button, onClick = { player.togglePlayPause() }),
                shape = Layout.controlShape,
                color = MaterialTheme.colorScheme.primaryContainer,
                contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
            ) {
                Row(
                    Modifier.padding(horizontal = Space.m, vertical = Space.xs),
                    horizontalArrangement = Arrangement.spacedBy(Space.xs),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        if (playing) VersoIcons.Pause else VersoIcons.Play,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Text(playLabel, style = MaterialTheme.typography.labelLarge)
                }
            }
            Text(
                tr("first-launch-readaloud-tap-hint"),
                Modifier.weight(1f),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }

    VersoControlLabel(tr("settings-readaloud-highlight"), Modifier.padding(top = Space.s))
    val labels = ReadaloudHighlight.entries.associateWith { tr(it.labelKey()) }
    VersoChoices(
        options = ReadaloudHighlight.entries,
        selected = highlight,
        label = labels::getValue,
        onSelect = onHighlight,
    )

    Column(Modifier.fillMaxWidth().padding(top = Space.s), verticalArrangement = Arrangement.spacedBy(Space.s)) {
        SampleReadaloudCard(samples)
        Text(
            tr("first-launch-readaloud-sources"),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
