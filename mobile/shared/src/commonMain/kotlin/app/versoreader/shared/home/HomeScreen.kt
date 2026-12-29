package app.versoreader.shared.home

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleResumeEffect
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.AudioKind
import app.versoreader.shared.core.AudioPlayer
import app.versoreader.shared.core.BookStatus
import app.versoreader.shared.covers.AudioBadge
import app.versoreader.shared.covers.CoverSlot
import app.versoreader.shared.design.accentFill
import app.versoreader.shared.design.onAccentFill
import app.versoreader.shared.library.audioTime
import app.versoreader.shared.library.canListen
import app.versoreader.shared.library.listenLabelId
import app.versoreader.shared.library.playOrPause
import app.versoreader.shared.library.rememberListenState
import app.versoreader.shared.library.audioTimeLeft
import app.versoreader.shared.library.bookAudioBadge
import app.versoreader.shared.library.narratedBy
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.HomeBook
import app.versoreader.shared.core.StatsHome
import app.versoreader.shared.covers.BookCover
import app.versoreader.shared.covers.CoverShape
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Palette
import app.versoreader.shared.design.PressSurface
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.toAppearancePalette
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoIcons as DesignIcons
import app.versoreader.shared.design.VersoNoticeHost
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoScene
import app.versoreader.shared.design.VersoSheet
import app.versoreader.shared.design.homeToneFor
import app.versoreader.shared.design.showUndo
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.displayStrings
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.imports.ImportStatus
import app.versoreader.shared.imports.ImportStatusLine
import app.versoreader.shared.LocalPageShown
import app.versoreader.shared.library.opensEarly
import app.versoreader.shared.library.shownProgress
import app.versoreader.shared.ui.VersoIcons as LegacyIcons
import coil3.ImageLoader
import kotlinx.coroutines.launch

/** Home: Continue reading, a few other active books, discovery notice and the weekly card. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun HomeScreen(
    state: HomeUiState,
    importStatus: ImportStatus?,
    showReadingStats: Boolean,
    palette: Palette,
    imageLoader: ImageLoader,
    audioPlayer: AudioPlayer,
    onRefreshReading: () -> Unit,
    onOpenBook: (BookItem) -> Unit,
    onShowDetails: (BookItem) -> Unit,
    onOpenSearch: () -> Unit,
    onOpenStats: () -> Unit,
    onOpenSettings: () -> Unit,
    onOpenHomeAndLibrary: () -> Unit,
    onOpenLibrary: () -> Unit,
    /** Sync's login was rejected: the gear is marked. */
    syncRejected: Boolean = false,
    onSetShowReadingStats: (Boolean) -> Unit,
    onOpenBookFile: () -> Unit,
    onChooseFolder: () -> Unit,
    onOpenDiscovery: () -> Unit = {},
    onDismissUnreadable: () -> Unit = {},
    crash: CrashPromptState = CrashPromptState(),
    onSendCrash: (String) -> Unit = {},
    onDismissCrash: (String) -> Unit = {},
    onCrashNoticeShown: (Long) -> Unit = {},
) {
    val appearance = palette.toAppearancePalette()
    val strings = LocalStrings.current
    val snackbar = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    var addBooksOpen by remember { mutableStateOf(false) }
    var readingMenuOpen by remember { mutableStateOf(false) }
    var crashDetailsOpen by remember(crash.prompt?.id) { mutableStateOf(false) }
    LaunchedEffect(crash.notice?.id) {
        val notice = crash.notice ?: return@LaunchedEffect
        scope.launch { snackbar.showSnackbar(strings.t(notice.messageId)) }
        onCrashNoticeShown(notice.id)
    }
    // Each time Home is come to, and on return to the app: the day or week may have changed.
    val shown = LocalPageShown.current
    LifecycleResumeEffect(showReadingStats, shown) {
        if (showReadingStats && shown) onRefreshReading()
        onPauseOrDispose {}
    }

    Box(Modifier.fillMaxSize()) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            // Prototype cqh/cqw measure the whole app window, not the area above the tabs.
            val screenHeight = LocalWindowInfo.current.containerDpSize.height
            val wide = maxWidth > 560.dp
            val compactHeight = screenHeight < 785.dp
            val wideShort = wide && screenHeight < 550.dp
            val gutter = Layout.gutter(maxWidth)
            val gridGap = maxWidth * 0.04f
            val rowGap = if (wideShort) Space.xs else Space.m
            val heroHeight = when {
                wideShort -> 235.dp
                wide -> 290.dp
                else -> (screenHeight * 0.33f).coerceIn(232.dp, 290.dp)
            }
            val heroCover = state.current != null
            val gridCoverMaxHeight = when {
                !heroCover -> null
                wide && screenHeight < 550.dp -> screenHeight * 0.29f
                // A larger cover would push its title off a short screen.
                compactHeight && (wide || screenHeight < 700.dp) -> screenHeight * 0.18f
                else -> null
            }
            val gridCentered = gridCoverMaxHeight != null
            val emptySceneHeight = (screenHeight * 0.24f).coerceIn(96.dp, 260.dp)
            val headerHeight = (screenHeight * 0.09f).coerceIn(60.dp, 80.dp)
            val statsMargin = if (compactHeight) Space.s else Space.m
            val fullWidth = maxWidth

            Column(
                Modifier.fillMaxSize().statusBarsPadding().verticalScroll(rememberScrollState())
                    .padding(horizontal = gutter).padding(bottom = Space.s),
            ) {
                HomeHeader(
                    height = headerHeight,
                    onOpenSearch = onOpenSearch,
                    onOpenSettings = onOpenSettings,
                    syncRejected = syncRejected,
                )
                crash.prompt?.let { prompt ->
                    CrashPromptCard(
                        state = crash,
                        onDetails = { crashDetailsOpen = true },
                        onDismiss = { onDismissCrash(prompt.id) },
                        onSend = { onSendCrash(prompt.id) },
                        modifier = Modifier.padding(top = Space.xs, bottom = Space.s),
                    )
                }
                if (wide) {
                    Spacer(Modifier.height(rowGap))
                    if (state.current == null) {
                        EmptyHomeSection(
                            hasBooks = state.hasBooks,
                            appearance = appearance,
                            sceneHeight = emptySceneHeight,
                            onChooseFolder = onChooseFolder,
                            onOpenBookFile = onOpenBookFile,
                            onOpenLibrary = onOpenLibrary,
                        )
                        if (state.others.isNotEmpty()) {
                            Spacer(Modifier.height(Space.s))
                            OthersSection(
                                others = state.others,
                                imageLoader = imageLoader,
                                gridGap = gridGap,
                                coverMaxHeight = null,
                                centered = false,
                                topGap = 0.dp,
                                headingGap = rowGap,
                                onOpenBook = onOpenBook,
                                onShowDetails = onShowDetails,
                                onOpenLibrary = onOpenLibrary,
                            )
                        }
                    } else {
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(Space.xl),
                            verticalAlignment = Alignment.Top,
                        ) {
                            Box(Modifier.weight(1f)) {
                                HomeHero(
                                    entry = state.current,
                                    appearance = appearance,
                                    height = heroHeight,
                                    imageLoader = imageLoader,
                                    audioPlayer = audioPlayer,
                                    onClick = { onOpenBook(state.current.book) },
                                    onLongClick = { onShowDetails(state.current.book) },
                                )
                            }
                            if (state.others.isNotEmpty()) {
                                Column(Modifier.weight(1f)) {
                                    OthersSection(
                                        others = state.others,
                                        imageLoader = imageLoader,
                                        gridGap = gridGap,
                                        coverMaxHeight = gridCoverMaxHeight,
                                        centered = gridCentered,
                                        topGap = 0.dp,
                                        headingGap = rowGap,
                                        onOpenBook = onOpenBook,
                                        onShowDetails = onShowDetails,
                                        onOpenLibrary = onOpenLibrary,
                                    )
                                }
                            } else {
                                Spacer(Modifier.weight(1f))
                            }
                        }
                        if (state.others.isEmpty()) {
                            Spacer(Modifier.height(rowGap + Space.m))
                            HomeBanner(
                                icon = DesignIcons.Plus,
                                text = tr("home-add-another-book"),
                                showChevron = false,
                                onClick = { addBooksOpen = true },
                            )
                        }
                    }
                    ImportStatusLine(importStatus, onOpenDiscovery, onDismissUnreadable, Modifier.padding(top = rowGap))
                    if (state.discoveryFailed) {
                        Spacer(Modifier.height(Space.m))
                        DiscoveryBanner(onOpenDiscovery)
                    }
                    if (showReadingStats && state.reading != null) {
                        Spacer(Modifier.height(statsMargin))
                        WeeklyStatsCard(
                            reading = state.reading,
                            compact = compactHeight,
                            maxWidth = fullWidth,
                            onClick = onOpenStats,
                            onLongClick = { readingMenuOpen = true },
                        )
                    }
                } else {
                    if (state.current == null) {
                        EmptyHomeSection(
                            hasBooks = state.hasBooks,
                            appearance = appearance,
                            sceneHeight = emptySceneHeight,
                            onChooseFolder = onChooseFolder,
                            onOpenBookFile = onOpenBookFile,
                            onOpenLibrary = onOpenLibrary,
                        )
                    } else {
                        HomeHero(
                            entry = state.current,
                            appearance = appearance,
                            height = heroHeight,
                            imageLoader = imageLoader,
                            audioPlayer = audioPlayer,
                            onClick = { onOpenBook(state.current.book) },
                            onLongClick = { onShowDetails(state.current.book) },
                        )
                    }
                    if (state.others.isNotEmpty()) {
                        OthersSection(
                            others = state.others,
                            imageLoader = imageLoader,
                            gridGap = gridGap,
                            coverMaxHeight = gridCoverMaxHeight,
                            centered = gridCentered,
                            topGap = if (heroCover) {
                                if (compactHeight) Space.xs else Space.s
                            } else {
                                Space.s
                            },
                            headingGap = Space.xs,
                            onOpenBook = onOpenBook,
                            onShowDetails = onShowDetails,
                            onOpenLibrary = onOpenLibrary,
                        )
                    }
                    if (state.current != null && state.others.isEmpty()) {
                        Spacer(Modifier.height(Space.m))
                        HomeBanner(
                            icon = DesignIcons.Plus,
                            text = tr("home-add-another-book"),
                            showChevron = false,
                            onClick = { addBooksOpen = true },
                        )
                    }
                    ImportStatusLine(importStatus, onOpenDiscovery, onDismissUnreadable, Modifier.padding(top = Space.m))
                    if (state.discoveryFailed) {
                        Spacer(Modifier.height(Space.m))
                        DiscoveryBanner(onOpenDiscovery)
                    }
                    if (showReadingStats && state.reading != null) {
                        Spacer(Modifier.height(statsMargin))
                        WeeklyStatsCard(
                            reading = state.reading,
                            compact = compactHeight,
                            maxWidth = fullWidth,
                            onClick = onOpenStats,
                            onLongClick = { readingMenuOpen = true },
                        )
                    }
                }
            }
        }
        VersoNoticeHost(
            snackbar,
            Modifier.align(Alignment.BottomCenter).padding(horizontal = Space.l, vertical = Space.m),
        )
    }

    crash.prompt?.takeIf { crashDetailsOpen }?.let { prompt ->
        CrashReportSheet(prompt, onDismiss = { crashDetailsOpen = false })
    }

    if (addBooksOpen) {
        VersoSheet(
            title = tr("home-add-books-title"),
            closeLabel = tr("common-close"),
            onDismiss = { addBooksOpen = false },
        ) {
            VersoRow(
                title = tr("first-launch-open-book"),
                icon = DesignIcons.File,
                showArrow = false,
                onClick = {
                    addBooksOpen = false
                    onOpenBookFile()
                },
            )
            VersoRow(
                title = tr("discovery-add-folder"),
                icon = DesignIcons.Folder,
                showArrow = false,
                onClick = {
                    addBooksOpen = false
                    onChooseFolder()
                },
            )
        }
    }

    if (readingMenuOpen) {
        VersoSheet(
            title = tr("home-stats-title"),
            closeLabel = tr("common-close"),
            onDismiss = { readingMenuOpen = false },
        ) {
            VersoRow(
                title = tr("home-hide-stats"),
                icon = DesignIcons.Close,
                showArrow = false,
                onClick = {
                    readingMenuOpen = false
                    onSetShowReadingStats(false)
                    scope.launch {
                        if (snackbar.showUndo(strings.t("home-stats-hidden"), strings.t("common-undo"))) {
                            onSetShowReadingStats(true)
                        }
                    }
                },
            )
            VersoRow(
                title = tr("home-stats-settings"),
                icon = LegacyIcons.Settings,
                showArrow = false,
                onClick = {
                    readingMenuOpen = false
                    onOpenHomeAndLibrary()
                },
            )
        }
    }
}

@Composable
private fun HomeHeader(
    height: Dp,
    onOpenSearch: () -> Unit,
    onOpenSettings: () -> Unit,
    syncRejected: Boolean,
) {
    Row(
        Modifier.fillMaxWidth().height(height),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = "Verso",
            modifier = Modifier.weight(1f),
            style = MaterialTheme.typography.displaySmall,
            color = MaterialTheme.colorScheme.primary,
            maxLines = 1,
        )
        IconButton(onClick = onOpenSearch) {
            Icon(DesignIcons.Search, contentDescription = tr("library-search"))
        }
        Box {
            IconButton(onClick = onOpenSettings) {
                Icon(
                    LegacyIcons.Settings,
                    contentDescription = if (syncRejected) {
                        tr("home-settings-attention")
                    } else {
                        tr("settings-title")
                    },
                )
            }
            // A rejected login marks the gear; the Sync row says what it is.
            if (syncRejected) {
                Box(
                    Modifier
                        .align(Alignment.TopEnd)
                        .padding(top = Space.s, end = Space.s)
                        .size(10.dp)
                        .background(MaterialTheme.colorScheme.error, CircleShape)
                        .border(1.dp, MaterialTheme.colorScheme.background, CircleShape),
                )
            }
        }
    }
}

/** Where the hero's cover goes, its size, and how many lines its title may take. */
internal data class HeroLayout(val beside: Boolean, val coverHeight: Dp, val sceneHeight: Dp, val titleLines: Int)

private val HeroPadding = Space.l
private val HeroGap = 18.dp

/** The hero's colors on the app's background, which it shares in every theme. */
internal data class HeroColors(val card: Color, val accent: Color, val title: Color, val author: Color, val track: Color)

internal fun heroColors(scheme: ColorScheme) = HeroColors(
    card = scheme.background,
    accent = scheme.primary,
    title = scheme.onBackground,
    author = scheme.onSurfaceVariant,
    track = scheme.primaryContainer,
)

/**
 * Fits the hero to a card [width] wide and about [height] tall. The text sits
 * beside the cover and grows upwards, so its title loses a line rather than
 * cover more of the scene. Text too large for that goes under the cover.
 */
internal fun heroLayout(width: Dp, height: Dp, fontScale: Float): HeroLayout {
    val scale = fontScale.coerceAtLeast(1f)
    val roomForCover = width - HeroPadding * 2 - HeroGap - 120.dp * scale
    val coverHeight = minOf(height - HeroPadding * 2, roomForCover * 1.5f)
    val cardHeight = coverHeight + HeroPadding * 2
    val sceneHeight = cardHeight * 0.48f
    // The hills start about halfway down the scene. The text is a label, the title, the author and progress.
    val roomForText = cardHeight - HeroPadding - sceneHeight * 0.55f
    fun textHeight(titleLines: Int) = (49.dp + 26.5.dp * titleLines) * scale + 23.dp
    val lines = (3 downTo 2).firstOrNull { textHeight(it) <= roomForText }
    if (lines != null) return HeroLayout(true, coverHeight, sceneHeight, lines)
    val stacked = minOf(height - HeroPadding * 2, 190.dp)
    return HeroLayout(false, stacked, stacked + HeroPadding, 3)
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun HomeHero(
    entry: HomeBook,
    appearance: AppearancePalette,
    height: Dp,
    imageLoader: ImageLoader,
    audioPlayer: AudioPlayer,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
) {
    val tone = remember(entry.book.id) { homeToneFor(entry.book.id) }
    val colors = heroColors(MaterialTheme.colorScheme)
    var textHeight by remember { mutableIntStateOf(0) }
    val fontScale = LocalDensity.current.fontScale
    BoxWithConstraints(
        Modifier.fillMaxWidth().clip(Layout.cardShape).background(colors.card)
            .combinedClickable(
                onClick = onClick,
                onLongClick = onLongClick,
                onLongClickLabel = tr("book-actions-for", mapOf("title" to entry.book.title)),
                role = Role.Button,
            )
            .opensEarly(entry.book)
            .semantics(mergeDescendants = true) {},
    ) {
        val layout = heroLayout(maxWidth, height, fontScale)
        VersoScene(appearance, Modifier.fillMaxWidth().height(layout.sceneHeight), tone, sunRadius = 28.dp, page = colors.card)
        // The scene fades into the card above the text, which sits at the bottom.
        Spacer(
            Modifier.matchParentSize().drawWithCache {
                val textTop = size.height - HeroPadding.toPx() - textHeight
                val end = minOf(layout.sceneHeight.toPx(), textTop - Space.xs.toPx())
                val start = end * 0.45f
                val fade =
                    Brush.verticalGradient(listOf(colors.card.copy(alpha = 0f), colors.card), startY = start, endY = end)
                // One rectangle to the bottom, solid past `end`: two that meet there would leave a hairline.
                onDrawBehind {
                    drawRect(fade, topLeft = Offset(0f, start), size = Size(size.width, size.height - start))
                }
            },
        )
        val measureText = Modifier.onSizeChanged { textHeight = it.height }
        val cover: @Composable (Modifier) -> Unit = { modifier ->
            // A square cover takes the same room, so the text and the card are as for any book.
            CoverSlot(entry.book, modifier.height(layout.coverHeight).width(layout.coverHeight * (2f / 3f))) {
                BookCover(
                    coverKey = entry.book.coverKey,
                    title = entry.book.title,
                    imageLoader = imageLoader,
                    // The edge keeps a cover apart from a card of its own color.
                    modifier = Modifier.fillMaxSize()
                        .border(1.dp, MaterialTheme.colorScheme.outlineVariant, CoverShape),
                    // A higher shadow is cut off at the card's edge, which now shows on the page.
                    elevation = 4.dp,
                )
                bookAudioBadge(entry.book)?.let {
                    AudioBadge(it, Modifier.align(Alignment.TopStart).padding(Space.xs))
                }
                if (canListen(entry.book.audio?.kind)) {
                    HeroPlayButton(entry, audioPlayer, Modifier.align(Alignment.BottomEnd).padding(Space.xs))
                }
            }
        }
        if (layout.beside) {
            Row(
                Modifier.fillMaxWidth().padding(HeroPadding),
                horizontalArrangement = Arrangement.spacedBy(HeroGap),
                verticalAlignment = Alignment.Bottom,
            ) {
                cover(Modifier.align(Alignment.Top))
                HeroText(entry, colors, layout.titleLines, measureText.weight(1f))
            }
        } else {
            Column(
                Modifier.fillMaxWidth().padding(HeroPadding),
                verticalArrangement = Arrangement.spacedBy(Space.m),
            ) {
                cover(Modifier.align(Alignment.CenterHorizontally))
                HeroText(entry, colors, layout.titleLines, measureText.fillMaxWidth())
            }
        }
    }
}

/** Plays or pauses the hero's book without leaving Home; the Mini-Player tells why when it can't. */
@Composable
private fun HeroPlayButton(entry: HomeBook, player: AudioPlayer, modifier: Modifier) {
    val state by rememberListenState(player, entry.book.id)
    val status = if (entry.finished) BookStatus.Finished else BookStatus.Reading
    IconButton(
        onClick = { player.playOrPause(entry.book.id) },
        modifier = modifier.size(Layout.touchTarget),
        colors = IconButtonDefaults.iconButtonColors(
            containerColor = MaterialTheme.colorScheme.accentFill,
            contentColor = MaterialTheme.colorScheme.onAccentFill,
        ),
    ) {
        Icon(
            if (state.active) DesignIcons.Pause else DesignIcons.Play,
            contentDescription = tr(if (state.active) "audio-pause" else listenLabelId(status, entry.progress)),
        )
    }
}

/** The hero's label, title, author and progress. */
@Composable
private fun HeroText(entry: HomeBook, colors: HeroColors, titleLines: Int, modifier: Modifier) {
    val progress = shownProgress(entry.book.id, entry.progress)
    val percent = ((progress + 50) / 100).coerceIn(0, 100)
    val fraction = (progress / 10_000f).coerceIn(0f, 1f)
    val audio = entry.book.audio
    val audiobook = audio?.kind == AudioKind.Audiobook
    val label = tr(
        when {
            !audiobook -> if (entry.started) "continue-reading" else "home-start-reading"
            entry.finished -> "book-listen-again"
            entry.started -> "book-continue-listening"
            else -> "home-start-listening"
        },
    )
    val strings = displayStrings()
    // In the percentage's place, which the bar beside it shows too.
    val time = remember(strings, entry) {
        val status = if (entry.finished) BookStatus.Finished else BookStatus.Reading
        if (audiobook && !entry.finished) strings.audioTime(audio, status) else strings.audioTimeLeft(audio, status)
    }
    val spokenProgress = if (time == null) {
        null
    } else {
        tr(if (audiobook) "book-progress-listened" else "library-progress-read", mapOf("percent" to percent.toString()))
    }
    val narrator = remember(strings, entry) { strings.narratedBy(audio) }
    Column(modifier) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (entry.pinned) {
                Icon(
                    DesignIcons.Pin,
                    contentDescription = tr("home-pinned"),
                    tint = colors.accent,
                    modifier = Modifier.size(12.dp),
                )
                Spacer(Modifier.width(Space.xs))
            }
            Text(
                text = label.uppercase(),
                style = MaterialTheme.typography.labelSmall.copy(
                    fontSize = 10.sp, lineHeight = 13.sp, fontWeight = FontWeight.Bold,
                    letterSpacing = 0.15.em,
                ),
                color = colors.accent,
                // Spaced capitals need a second line at large text.
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.height(Space.xs))
        // The narrator's line takes the place of the title's third.
        HeroTitle(entry.book.title, if (narrator != null) minOf(titleLines, 2) else titleLines, colors.title)
        val bylines = listOfNotNull(entry.book.authors.takeIf { it.isNotBlank() }, narrator)
        if (bylines.isNotEmpty()) Spacer(Modifier.height(Space.xs))
        bylines.forEach {
            Text(
                text = it,
                style = MaterialTheme.typography.bodyMedium.copy(lineHeight = 20.sp),
                color = colors.author,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.height(Space.m))
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(Space.m),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                Modifier.weight(1f).height(5.dp).clip(RoundedCornerShape(4.dp))
                    .background(colors.track)
                    .then(
                        if (spokenProgress != null) {
                            Modifier.semantics { contentDescription = spokenProgress }
                        } else {
                            Modifier
                        },
                    ),
            ) {
                Box(Modifier.fillMaxWidth(fraction).fillMaxHeight().background(colors.accent))
            }
            Text(
                text = time ?: tr("reading-progress", mapOf("percent" to percent.toString())),
                style = MaterialTheme.typography.labelSmall.copy(
                    fontSize = 12.sp, lineHeight = 16.sp, fontWeight = FontWeight.Bold,
                ),
                color = colors.title,
                maxLines = 1,
            )
        }
    }
}

private val HeroTitleSizes = listOf(1f, 0.93f, 0.86f, 0.79f, 0.72f)

/** The hero's title, a little smaller when its longest word would otherwise break across lines. */
@Composable
private fun HeroTitle(title: String, maxLines: Int, color: Color) {
    val style = MaterialTheme.typography.titleLarge.copy(
        fontSize = 23.sp, lineHeight = 26.5.sp, fontWeight = FontWeight.Bold,
        letterSpacing = (-0.035).em, lineBreak = LineBreak.Heading,
    )
    val measurer = rememberTextMeasurer()
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val room = constraints.maxWidth
        val fit = remember(title, style, measurer, room) {
            val words = title.split(' ')
            // Measured at each size: Android's font scale isn't linear, so a computed size can be too wide.
            HeroTitleSizes.firstOrNull { size ->
                val sized = style.copy(fontSize = style.fontSize * size)
                words.all { measurer.measure(it, sized, softWrap = false, maxLines = 1).size.width <= room }
            } ?: HeroTitleSizes.last()
        }
        Text(
            text = title,
            style = style.copy(fontSize = style.fontSize * fit, lineHeight = style.lineHeight * fit),
            color = color,
            maxLines = maxLines,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

internal fun emptyHomeAction(hasBooks: Boolean, onChooseFolder: () -> Unit, onOpenLibrary: () -> Unit): () -> Unit =
    if (hasBooks) onOpenLibrary else onChooseFolder

@Composable
private fun EmptyHomeSection(
    hasBooks: Boolean?,
    appearance: AppearancePalette,
    sceneHeight: Dp,
    onChooseFolder: () -> Unit,
    onOpenBookFile: () -> Unit,
    onOpenLibrary: () -> Unit,
) {
    if (hasBooks == null) return
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.widthIn(max = 480.dp).fillMaxWidth()) {
            VersoScene(
                appearance,
                Modifier.fillMaxWidth().height(sceneHeight).clip(Layout.cardShape),
            )
            Spacer(Modifier.height(Space.s))
            Text(
                text = tr(if (hasBooks) "home-choose-next-book" else "home-a-book-to-begin"),
                style = MaterialTheme.typography.headlineSmall,
                modifier = Modifier.semantics { heading() },
            )
            Spacer(Modifier.height(Space.xs))
            Text(
                text = tr(if (hasBooks) "home-nothing-in-progress" else "home-folder-body"),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurface,
            )
            Spacer(Modifier.height(Space.l))
            VersoButton(
                label = tr(if (hasBooks) "home-open-library" else "first-launch-choose-folder"),
                onClick = emptyHomeAction(hasBooks, onChooseFolder, onOpenLibrary),
            )
            if (!hasBooks) {
                Spacer(Modifier.height(Space.s))
                VersoButton(tr("home-open-file"), secondary = true, onClick = onOpenBookFile)
            }
        }
    }
}

@Composable
private fun OthersSection(
    others: List<HomeBook>,
    imageLoader: ImageLoader,
    gridGap: Dp,
    coverMaxHeight: Dp?,
    centered: Boolean,
    topGap: Dp,
    headingGap: Dp,
    onOpenBook: (BookItem) -> Unit,
    onShowDetails: (BookItem) -> Unit,
    onOpenLibrary: () -> Unit,
) {
    val pins = others.count { it.pinned }
    val heading = when {
        pins == 0 -> tr("home-also-reading")
        pins == others.size -> tr("home-pinned")
        else -> tr("home-pinned-and-recent")
    }
    if (topGap > 0.dp) Spacer(Modifier.height(topGap))
    Row(
        Modifier.fillMaxWidth().heightIn(min = Layout.touchTarget),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = heading,
            modifier = Modifier.weight(1f).semantics { heading() },
            style = MaterialTheme.typography.headlineSmall,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Row(
            Modifier.heightIn(min = Layout.touchTarget).clickable(role = Role.Button, onClick = onOpenLibrary)
                .padding(horizontal = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(1.dp),
        ) {
            Text(
                text = tr("nav-library"),
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
                maxLines = 1,
            )
            Icon(
                DesignIcons.Next,
                null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(18.dp),
            )
        }
    }
    Spacer(Modifier.height(headingGap))
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(gridGap)) {
        repeat(3) { index ->
            Box(Modifier.weight(1f)) {
                others.getOrNull(index)?.let { entry ->
                    OtherBookItem(
                        entry = entry,
                        imageLoader = imageLoader,
                        coverMaxHeight = coverMaxHeight,
                        centered = centered,
                        onClick = { onOpenBook(entry.book) },
                        onLongClick = { onShowDetails(entry.book) },
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun OtherBookItem(
    entry: HomeBook,
    imageLoader: ImageLoader,
    coverMaxHeight: Dp?,
    centered: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
) {
    val alignment = if (centered) Alignment.CenterHorizontally else Alignment.Start
    Column(
        Modifier.fillMaxWidth()
            .combinedClickable(
                onClick = onClick,
                onLongClick = onLongClick,
                onLongClickLabel = tr("book-actions-for", mapOf("title" to entry.book.title)),
                role = Role.Button,
            )
            .opensEarly(entry.book)
            .semantics(mergeDescendants = true) {},
        horizontalAlignment = alignment,
    ) {
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            val slot = if (coverMaxHeight != null) Modifier.heightIn(max = coverMaxHeight) else Modifier.fillMaxWidth()
            CoverSlot(entry.book, slot, matchHeight = coverMaxHeight != null) {
                BookCover(
                    coverKey = entry.book.coverKey,
                    title = entry.book.title,
                    imageLoader = imageLoader,
                    modifier = Modifier.fillMaxSize(),
                )
                bookAudioBadge(entry.book)?.let {
                    AudioBadge(it, Modifier.align(Alignment.TopStart).padding(Space.xs))
                }
            }
        }
        Spacer(Modifier.height(Space.s))
        Text(
            text = entry.book.title,
            style = MaterialTheme.typography.titleSmall.copy(letterSpacing = (-0.025).em),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            textAlign = if (centered) TextAlign.Center else TextAlign.Start,
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(2.dp))
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = if (centered) Arrangement.Center else Arrangement.Start,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (entry.pinned) {
                Icon(
                    DesignIcons.Pin,
                    contentDescription = tr("home-pinned"),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(12.dp),
                )
                Spacer(Modifier.width(Space.xs))
            }
            val percent = ((shownProgress(entry.book.id, entry.progress) + 50) / 100).coerceIn(0, 100)
            Text(
                text = if (entry.finished) tr("book-status-finished") else tr("reading-progress", mapOf("percent" to percent.toString())),
                style = MaterialTheme.typography.labelSmall.copy(fontSize = 12.sp, lineHeight = 16.sp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun HomeBanner(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    text: String,
    showChevron: Boolean,
    onClick: () -> Unit,
) {
    PressSurface(
        onClick = onClick,
        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.touchTarget),
        shape = Layout.controlShape,
        color = MaterialTheme.colorScheme.primaryContainer,
        contentColor = MaterialTheme.colorScheme.primary,
    ) {
        Row(
            Modifier.padding(horizontal = Space.l, vertical = Space.m),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            Icon(icon, null, tint = MaterialTheme.colorScheme.primary)
            Text(
                text = text,
                modifier = Modifier.weight(1f),
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (showChevron) Icon(DesignIcons.Next, null, tint = MaterialTheme.colorScheme.primary)
        }
    }
}

@Composable
private fun DiscoveryBanner(onClick: () -> Unit) {
    HomeBanner(icon = DesignIcons.Scan, text = tr("home-discovery-error"), showChevron = true, onClick = onClick)
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun WeeklyStatsCard(
    reading: StatsHome,
    compact: Boolean,
    maxWidth: Dp,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
) {
    val strings = displayStrings()
    val display = remember(reading) { homeReadingDisplay(reading) }
    val line = remember(display, strings) { strings.homeReadingLine(display) }
    val colors = MaterialTheme.colorScheme
    Surface(
        modifier = Modifier.fillMaxWidth().combinedClickable(
            onClick = onClick,
            onLongClick = onLongClick,
            onLongClickLabel = tr("home-stats-title"),
            role = Role.Button,
        ),
        shape = Layout.cardShape,
        color = colors.surfaceVariant,
        contentColor = colors.onSurface,
    ) {
        Row(
            Modifier.fillMaxWidth().padding(
                horizontal = if (compact) Space.m else Space.l,
                vertical = Space.s,
            ),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f).padding(end = Space.m)) {
                Text(
                    text = strings.t(display.labelKey),
                    style = MaterialTheme.typography.bodySmall.copy(fontSize = 13.sp, lineHeight = 16.sp),
                    color = colors.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = buildAnnotatedString {
                        append(line.main)
                        line.detail?.let { detail ->
                            append(" ")
                            withStyle(SpanStyle(fontSize = 13.sp, fontWeight = FontWeight.Medium, letterSpacing = 0.em)) {
                                append(detail)
                            }
                        }
                    },
                    style = MaterialTheme.typography.titleLarge.copy(
                        fontSize = 22.sp, lineHeight = 27.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.04).em,
                    ),
                    color = colors.onSurface,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            MiniWeekBars(display, maxWidth)
        }
    }
}

@Composable
private fun MiniWeekBars(display: HomeReadingDisplay, maxWidth: Dp) {
    val colors = MaterialTheme.colorScheme
    val strings = LocalStrings.current
    val barWidth = 10.dp
    val barGap = maxWidth * 0.02f
    val chartWidth = 70.dp + barGap * 6
    val chartHeight = 28.dp
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.width(chartWidth).height(chartHeight)) {
            if (display.goalTarget > 0) {
                Canvas(Modifier.fillMaxSize()) {
                    val y = (size.height * (1f - display.goalTarget.toFloat() / display.maxAmount))
                        .coerceIn(0.5f, size.height - 0.5f)
                    drawLine(
                        color = colors.primary.copy(alpha = 0.6f),
                        start = Offset(0f, y),
                        end = Offset(size.width, y),
                        strokeWidth = 1f,
                        pathEffect = PathEffect.dashPathEffect(floatArrayOf(4f, 4f)),
                    )
                }
            }
            Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(barGap)) {
                display.dayAmounts.forEachIndexed { index, amount ->
                    val fraction = (amount.toFloat() / display.maxAmount).coerceIn(0f, 1f)
                    val future = index > display.todayIndex
                    val barAlpha = when {
                        index == display.todayIndex -> 1f
                        future -> 0.52f * 0.55f
                        else -> 0.52f
                    }
                    Box(
                        Modifier.width(barWidth).fillMaxHeight(),
                        contentAlignment = Alignment.BottomCenter,
                    ) {
                        val height = chartHeight * maxOf(2f / chartHeight.value, fraction)
                        val listening = display.dayListening[index]
                        // Listening sits on top of the reading in a lighter shade.
                        Column(Modifier.width(barWidth).height(height).clip(RoundedCornerShape(6.dp))) {
                            if (listening > 0) {
                                Box(
                                    Modifier.fillMaxWidth().height(height * (listening.toFloat() / amount))
                                        .background(colors.primary.copy(alpha = barAlpha * 0.5f)),
                                )
                            }
                            Box(Modifier.fillMaxWidth().weight(1f).background(colors.primary.copy(alpha = barAlpha)))
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(Space.xs))
        Row(Modifier.width(chartWidth), horizontalArrangement = Arrangement.spacedBy(barGap)) {
            display.dayAmounts.forEachIndexed { index, _ ->
                val future = index > display.todayIndex
                val today = index == display.todayIndex
                Text(
                    text = strings.t("stats-weekday-narrow-${index + 1}"),
                    modifier = Modifier.width(barWidth),
                    style = MaterialTheme.typography.labelSmall.copy(
                        fontSize = 10.sp,
                        lineHeight = 12.sp,
                        fontWeight = if (today) FontWeight.Black else FontWeight.Medium,
                    ),
                    color = (if (today) colors.primary else colors.onSurface).copy(alpha = if (future) 0.55f else 1f),
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                )
            }
        }
    }
}
