package app.versoreader.shared.reader

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.versoreader.shared.LONG_MS
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.core.NextBookKind
import app.versoreader.shared.core.Strings
import app.versoreader.shared.covers.BookCover
import app.versoreader.shared.covers.coverAspect
import app.versoreader.shared.design.AccessibilityAnnouncement
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.PressSurface
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.VersoScene
import app.versoreader.shared.design.controlTarget
import app.versoreader.shared.design.sceneColors
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.stats.CivilDay
import app.versoreader.shared.stats.date
import app.versoreader.shared.stats.duration
import app.versoreader.shared.stats.shortDate
import coil3.ImageLoader

/** What the finish page asks of the app. */
internal class ReaderFinishActions(
    /** Back to the last page, and the top arrow. */
    val onBack: () -> Unit,
    /** Mark unfinished: takes the finish back and returns to the last page. */
    val onUndo: () -> Unit,
    val onContinueToNotes: () -> Unit,
    /** Opens the offered next book in the reader's place. */
    val onNext: (String) -> Unit,
    val onHome: () -> Unit,
    val onOpenLibrary: () -> Unit,
    /** Opens the finished book's own statistics page. */
    val onStatistics: () -> Unit,
    /** Opens a listened book's bookmarks and notes. */
    val onNotes: () -> Unit = {},
)

/** How long a title may be before the finish page sets it smaller. */
private const val FINISH_LONG_TITLE = 36

/** The room the figures keep while their request is in flight, so nothing jumps. */
private val FINISH_FIGURES_SLOT = 112.dp

/** The room the next book keeps while its request is in flight, so nothing jumps. */
private val FINISH_NEXT_SLOT = 122.dp

/**
 * The finish page over the reader: it slides in over the book and Back reverses
 * it. It stays composed while it slides away, so the state it had stays drawn.
 */
@Composable
internal fun ReaderFinishHost(
    finish: ReaderFinish?,
    title: String,
    authors: String,
    appearance: AppearancePalette,
    dark: Boolean,
    imageLoader: ImageLoader,
    actions: ReaderFinishActions,
) {
    // Kept for the way out: the next book closes this one before the page has left.
    var lastShown by remember { mutableStateOf<ShownFinish?>(null) }
    LaunchedEffect(finish, title, authors) { if (finish != null) lastShown = ShownFinish(finish, title, authors) }
    val shown = finish?.let { ShownFinish(it, title, authors) } ?: lastShown
    val reduced = LocalReducedMotion.current
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val direction = if (rtl) -1f else 1f
    val enterMs = if (reduced) 0 else LONG_MS
    val exitMs = if (reduced) 0 else STANDARD_MS
    AnimatedVisibility(
        visible = finish != null,
        enter = slideInHorizontally(tween(enterMs)) { (it * direction * .32f).toInt() } + fadeIn(tween(enterMs)),
        exit = slideOutHorizontally(tween(exitMs)) { (it * direction * .32f).toInt() } + fadeOut(tween(exitMs)),
        modifier = Modifier.fillMaxSize(),
    ) {
        shown?.let {
            ReaderFinishPage(it.finish, it.title, it.authors, appearance, dark, imageLoader, actions)
        }
    }
}

/** What the page last showed. */
private data class ShownFinish(val finish: ReaderFinish, val title: String, val authors: String)

/**
 * The finished book's page: the scene with the check, this read, the next book and the actions.
 * On a wide and low window the book stands beside the rest.
 */
@Composable
private fun ReaderFinishPage(
    finish: ReaderFinish,
    title: String,
    authors: String,
    appearance: AppearancePalette,
    dark: Boolean,
    imageLoader: ImageLoader,
    actions: ReaderFinishActions,
) {
    val strings = LocalStrings.current
    val scroll = rememberSaveable(saver = ScrollState.Saver) { ScrollState(0) }
    // The page opens over the book: its title is what a screen reader hears first.
    AccessibilityAnnouncement(strings.fmt("finish-announce", mapOf("title" to title)))
    BoxWithConstraints(
        Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)
            // Nothing of the page underneath is reachable while the finish page covers it.
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) {
                        awaitPointerEvent().changes.forEach { it.consume() }
                    }
                }
            },
    ) {
        val wide = maxWidth > 560.dp && maxHeight < 560.dp
        val safe = WindowInsets.safeDrawing.asPaddingValues()
        val layoutDirection = LocalLayoutDirection.current
        val top = maxOf(safe.calculateTopPadding(), 8.dp)
        val bottom = maxOf(safe.calculateBottomPadding(), 18.dp)
        val coverHeight = if (wide) 150.dp else (maxHeight * 0.45f - 133.dp).coerceIn(150.dp, 270.dp)
        val side = if (wide) 24.dp else maxOf(maxWidth * 0.05f, maxWidth / 2 - 305.dp)
        val start = maxOf(side, safe.calculateStartPadding(layoutDirection))
        val end = maxOf(side, safe.calculateEndPadding(layoutDirection))
        val space = (maxHeight * 0.052f - 19.dp).coerceIn(14.dp, 30.dp)
        val nextCover = (maxHeight * 0.14f - 50.dp).coerceIn(46.dp, 72.dp)
        val home = @Composable { modifier: Modifier ->
            Box(modifier.padding(top = Space.xs, bottom = bottom)) {
                VersoButton(tr("nav-home"), secondary = true, icon = VersoIcons.Home, onClick = actions.onHome)
            }
        }
        val book = @Composable { modifier: Modifier, bookEnd: Dp ->
            FinishBook(
                finish, title, authors, appearance, dark, imageLoader, coverHeight, top,
                PaddingValues(start = start, end = bookEnd), if (wide) WIDE_SHAPE else TALL_SHAPE, actions, modifier,
            )
        }
        if (wide) {
            Row(Modifier.fillMaxSize()) {
                // Only the book's own column grows with its text, so each side scrolls alone.
                BoxWithConstraints(Modifier.fillMaxWidth(0.44f).fillMaxHeight()) {
                    val height = maxHeight
                    Column(Modifier.verticalScroll(rememberScrollState())) {
                        book(Modifier.heightIn(min = height), side)
                    }
                }
                Column(Modifier.weight(1f).fillMaxHeight()) {
                    Column(
                        Modifier.weight(1f).verticalScroll(scroll).padding(start = side, end = end, top = top + space),
                    ) { FinishMore(finish, nextCover, space, imageLoader, actions) }
                    home(Modifier.padding(start = side, end = end))
                }
            }
        } else {
            Column(Modifier.fillMaxSize()) {
                Column(Modifier.weight(1f).verticalScroll(scroll)) {
                    book(Modifier, end)
                    Column(Modifier.fillMaxWidth().padding(start = start, end = end, top = space)) {
                        FinishMore(finish, nextCover, space, imageLoader, actions)
                    }
                }
                home(Modifier.padding(start = start, end = end))
            }
        }
    }
}

/** This read, the next book and the notes, below or beside the book. */
@Composable
private fun FinishMore(
    finish: ReaderFinish,
    nextCover: Dp,
    space: Dp,
    imageLoader: ImageLoader,
    actions: ReaderFinishActions,
) {
    val listening = finish.listening
    // Statistics keep no time for one finish of an audiobook: its length is what there is to say.
    if (listening == null) FinishFigures(finish) else FinishLength(listening.lengthMs)
    // The figures open the book's statistics, as the prototype's block does;
    // a read with no figures has none to open.
    if (listening == null && finish.read?.figures != null) FinishSeeAllStatistics(actions.onStatistics)
    FinishNext(finish, nextCover, space, imageLoader, actions)
    if (finish.notesFollow) {
        Box(Modifier.padding(top = space)) {
            VersoButton(
                tr("finish-continue-notes"),
                icon = VersoIcons.BookText,
                onClick = actions.onContinueToNotes,
            )
        }
    }
    if (listening?.notes == true) {
        Box(Modifier.padding(top = space)) {
            VersoButton(tr("finish-view-notes"), icon = VersoIcons.BookText, onClick = actions.onNotes)
        }
    }
    Spacer(Modifier.height(Space.m))
}

@Composable
private fun FinishLength(lengthMs: Long) {
    if (lengthMs <= 0) return
    FinishFigure(tr("finish-length"), LocalStrings.current.duration((lengthMs + 30_000) / 60_000))
}

private val TALL_SHAPE = RoundedCornerShape(bottomStart = Layout.cardCorner, bottomEnd = Layout.cardCorner)
private val WIDE_SHAPE = RoundedCornerShape(topEnd = Layout.cardCorner, bottomEnd = Layout.cardCorner)

/**
 * The scene with the check, the cover and the book's title, author and read
 * dates. The text goes under the cover when it is too large to share its row.
 */
@Composable
private fun FinishBook(
    finish: ReaderFinish,
    title: String,
    authors: String,
    appearance: AppearancePalette,
    dark: Boolean,
    imageLoader: ImageLoader,
    coverHeight: Dp,
    top: Dp,
    sides: PaddingValues,
    shape: Shape,
    actions: ReaderFinishActions,
    modifier: Modifier = Modifier,
) {
    val colors = remember(appearance) { sceneColors(appearance) }
    val sceneHeight = coverHeight * 0.48f + 60.dp
    val largeText = LocalDensity.current.fontScale > 1.3f
    Box(modifier.fillMaxWidth().clip(shape).background(colors.deep)) {
        Box(Modifier.fillMaxWidth().height(top + sceneHeight).background(colors.sky)) {
            // The check takes the sun's place, so the scene is drawn without it.
            VersoScene(
                appearance,
                Modifier.fillMaxWidth().height(sceneHeight - 20.dp).offset(y = top + 44.dp),
                sun = false,
            )
        }
        // Over the scene and the color below it, so no seam shows between them.
        if (dark) Box(Modifier.matchParentSize().background(Color.Black.copy(alpha = 0.28f)))
        Column(Modifier.fillMaxWidth().padding(sides).padding(top = top, bottom = Space.l)) {
            Row(Modifier.fillMaxWidth().heightIn(min = Layout.touchTarget), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = actions.onBack, modifier = controlTarget) {
                    Icon(VersoIcons.Back, tr("reader-back"), tint = colors.deep)
                }
                Spacer(Modifier.weight(1f))
                PressSurface(
                    onClick = actions.onUndo,
                    modifier = Modifier.heightIn(min = Layout.controlHeight).semantics { role = Role.Button },
                    shape = Layout.controlShape, color = Color.White, contentColor = colors.deep,
                ) {
                    Row(
                        Modifier.padding(horizontal = Space.m, vertical = Space.s),
                        horizontalArrangement = Arrangement.spacedBy(Space.s),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(VersoIcons.Undo, null, Modifier.size(18.dp))
                        Text(
                            tr("library-action-mark-unfinished"),
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                        )
                    }
                }
            }
            Box(Modifier.fillMaxWidth()) {
                val cover = @Composable { place: Modifier ->
                    // An audiobook's square cover is as wide as a book's tall one.
                    val width = coverHeight * 2f / 3f
                    BookCover(
                        coverKey = finish.coverKey,
                        title = title,
                        imageLoader = imageLoader,
                        modifier = place.width(width).height(if (finish.listening != null) width else coverHeight),
                        elevation = 10.dp,
                    )
                }
                if (largeText) {
                    Column {
                        cover(Modifier)
                        FinishTitle(finish, title, authors, colors.sky, Modifier.padding(top = Space.l))
                    }
                } else {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Space.l)) {
                        cover(Modifier.align(Alignment.Bottom))
                        FinishTitle(
                            finish, title, authors, colors.sky, Modifier.weight(1f).padding(top = sceneHeight - 60.dp),
                        )
                    }
                }
                // The scene's sun, drawn as the finished check.
                Box(
                    Modifier.align(Alignment.TopEnd).padding(top = 2.dp, end = Space.s).size(52.dp)
                        .clip(CircleShape).background(colors.sun),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(VersoIcons.Check, null, tint = colors.deep, modifier = Modifier.size(28.dp))
                }
            }
        }
    }
}

/** The status line, title, author and dates of the finished read. */
@Composable
private fun FinishTitle(finish: ReaderFinish, title: String, authors: String, sky: Color, modifier: Modifier) {
    val strings = LocalStrings.current
    Column(modifier) {
        val readNumber = finish.read?.number ?: 1
        val status = strings.t(if (finish.listening != null) "finish-listened" else "book-status-finished")
        Text(
            // Reads count reading, not listening.
            text = if (readNumber > 1 && finish.listening == null) {
                status + " · " + strings.fmt("finish-read", mapOf("n" to readNumber.toString()))
            } else {
                status
            }.uppercase(),
            color = sky,
            style = MaterialTheme.typography.labelSmall.copy(
                fontSize = 11.sp, fontWeight = FontWeight.Bold, letterSpacing = 0.13.em,
            ),
        )
        Text(
            text = title,
            color = Color.White,
            style = if (title.length > FINISH_LONG_TITLE) {
                MaterialTheme.typography.headlineSmall.copy(
                    fontSize = 20.sp, lineHeight = 23.sp, letterSpacing = (-0.04).em,
                )
            } else {
                MaterialTheme.typography.headlineMedium.copy(
                    fontSize = 26.sp, lineHeight = 29.sp, letterSpacing = (-0.04).em,
                )
            },
            modifier = Modifier.padding(top = Space.xs).semantics { heading() },
        )
        if (authors.isNotBlank()) {
            Text(
                authors,
                color = Color.White,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = Space.xs),
            )
        }
        val dates = finishDates(strings, finish)
        if (dates != null) {
            Text(
                dates,
                color = Color.White,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.padding(top = Space.xs),
            )
        }
    }
}

/** The days this read covers, as the statistics screens show them; null when none are known. */
private fun finishDates(strings: Strings, finish: ReaderFinish): String? {
    val days = finish.read?.days ?: return null
    return when (days.size) {
        0 -> null
        1 -> strings.date(days[0])
        else -> {
            // One year stated once, as the statistics screens' week range does.
            val first = CivilDay.parse(days[0])
            val last = CivilDay.parse(days[1])
            val firstText = if (first != null && last != null && first.year == last.year) {
                strings.shortDate(days[0])
            } else {
                strings.date(days[0])
            }
            strings.fmt("finish-dates", mapOf("first" to firstText, "last" to strings.date(days[1])))
        }
    }
}

/** This read's figures; the slot is held while they load, and left out when there are none. */
@Composable
private fun FinishFigures(finish: ReaderFinish) {
    val strings = LocalStrings.current
    val figures = finish.read?.figures
    if (!finish.readLoaded) {
        Spacer(Modifier.fillMaxWidth().height(FINISH_FIGURES_SLOT))
        return
    }
    if (figures == null) return
    val cells = listOf(
        strings.t("stats-time-read") to strings.duration(figures.minutes),
        strings.t("stats-days-read") to figures.daysRead.toString(),
        strings.t("finish-screen-pages") to figures.pages.toString(),
        if (figures.listeningMinutes > 0) {
            strings.t("stats-time-listened") to strings.duration(figures.listeningMinutes)
        } else {
            strings.t("finish-average-session") to strings.duration(figures.averageMinutes)
        },
    )
    Column(
        Modifier.fillMaxWidth().padding(horizontal = Space.xs),
        verticalArrangement = Arrangement.spacedBy(Space.l),
    ) {
        cells.chunked(2).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                row.forEach { (label, value) -> FinishFigure(label, value, Modifier.weight(1f)) }
                if (row.size == 1) Box(Modifier.weight(1f))
            }
        }
    }
}

/** The link under the read's figures into the book's own statistics page. */
@Composable
private fun FinishSeeAllStatistics(onClick: () -> Unit) {
    TextButton(
        shape = Layout.controlShape,
        onClick = onClick,
        modifier = Modifier.heightIn(min = Layout.touchTarget),
        // Lines up with the figures above.
        contentPadding = PaddingValues(horizontal = Space.xs),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                tr("finish-see-all-statistics"),
                style = MaterialTheme.typography.labelLarge,
                fontWeight = FontWeight.Bold,
            )
            Icon(VersoIcons.Next, contentDescription = null, modifier = Modifier.size(17.dp))
        }
    }
}

/** One figure of the read: its value over its label, as the statistics screens set them. */
@Composable
private fun FinishFigure(label: String, value: String, modifier: Modifier = Modifier) {
    // One stop for a screen reader: the value with its label.
    Column(modifier.semantics(mergeDescendants = true) {}) {
        Text(value, style = MaterialTheme.typography.titleLarge.copy(fontSize = 20.sp), fontWeight = FontWeight.Bold)
        Text(label, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** The next book to read, the end of a series, or the library when there is nothing left. */
@Composable
private fun FinishNext(
    finish: ReaderFinish,
    coverWidth: Dp,
    space: Dp,
    imageLoader: ImageLoader,
    actions: ReaderFinishActions,
) {
    val strings = LocalStrings.current
    if (!finish.nextLoaded) {
        Spacer(Modifier.fillMaxWidth().height(FINISH_NEXT_SLOT))
        return
    }
    // A failed request leaves its part out; a null book is a real "nothing left".
    val next = finish.next ?: return
    Column(Modifier.fillMaxWidth()) {
        if (next.ended) {
            Text(
                strings.fmt("finish-series-ended", mapOf("series" to isolateBidi(next.series))),
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = space),
            )
        }
        val book = next.book
        if (book == null) {
            Box(Modifier.padding(top = if (next.ended) 12.dp else space)) {
                VersoButton(tr("home-open-library"), icon = VersoIcons.Library, onClick = actions.onOpenLibrary)
            }
            return@Column
        }
        Text(
            tr(if (next.kind == NextBookKind.Series) "finish-next-series" else "finish-next-folder"),
            color = MaterialTheme.colorScheme.primary,
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.padding(top = space, bottom = Space.s).semantics { heading() },
        )
        Surface(
            shape = Layout.cardShape,
            color = MaterialTheme.colorScheme.surfaceVariant,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Row(
                Modifier.fillMaxWidth().clickable(role = Role.Button) { actions.onNext(book.id) }
                    .padding(start = Space.m, end = Space.l, top = Space.m, bottom = Space.m),
                horizontalArrangement = Arrangement.spacedBy(Space.m),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                BookCover(
                    coverKey = book.coverKey,
                    title = book.title,
                    imageLoader = imageLoader,
                    modifier = Modifier.width(coverWidth).height(coverWidth / book.coverAspect),
                    small = true,
                )
                Column(Modifier.weight(1f)) {
                    Text(
                        book.title.ifBlank { tr("stats-untitled") },
                        color = MaterialTheme.colorScheme.onSurface,
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val line = if (next.kind == NextBookKind.Series) {
                        if (book.seriesNumber.isNotBlank()) {
                            strings.fmt(
                                "finish-next-series-number",
                                mapOf("n" to book.seriesNumber, "series" to isolateBidi(book.series)),
                            )
                        } else {
                            book.series
                        }
                    } else {
                        next.folder.ifBlank { strings.t("nav-library") }
                    }
                    if (line.isNotBlank()) {
                        Text(
                            line,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(top = Space.xs),
                        )
                    }
                    nextBookStatus(strings, book.status, book.progress)?.let { status ->
                        Text(
                            status,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(top = Space.xs),
                        )
                    }
                }
                Icon(VersoIcons.ArrowRight, null, tint = MaterialTheme.colorScheme.primary)
            }
        }
    }
}

/** The offered book's reading line: nothing for unread or hardly begun, its progress while reading, else its status. */
private fun nextBookStatus(strings: Strings, status: BookStatus, progress: Int): String? = when (status) {
    BookStatus.Unread -> null
    BookStatus.Reading -> {
        val percent = ((progress + 50) / 100).coerceIn(0, 100)
        if (percent == 0) null else strings.fmt("library-progress-read", mapOf("percent" to percent.toString()))
    }
    BookStatus.Finished -> strings.t("book-status-finished")
    BookStatus.DidNotFinish -> strings.t("book-status-did-not-finish")
}
