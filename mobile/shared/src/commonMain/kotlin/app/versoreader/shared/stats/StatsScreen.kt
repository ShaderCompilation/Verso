package app.versoreader.shared.stats

import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.remember
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.core.StatsBar
import app.versoreader.shared.core.StatsBook
import app.versoreader.shared.core.StatsBookFilter
import app.versoreader.shared.core.StatsCalendar
import app.versoreader.shared.core.StatsCalendarDay
import app.versoreader.shared.core.StatsCalendarKind
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.StatsOverview
import app.versoreader.shared.core.StatsRead
import app.versoreader.shared.core.StatsSpan
import app.versoreader.shared.core.Strings
import app.versoreader.shared.design.AlertDialog
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.design.VersoFilterChip
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoScreenHeader
import app.versoreader.shared.design.VersoSwap
import app.versoreader.shared.design.accentFill
import app.versoreader.shared.design.motionMillis
import app.versoreader.shared.design.onAccentFill
import app.versoreader.shared.design.versoControlBounds
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.ui.VersoIcons as LegacyIcons
import app.versoreader.shared.design.VersoIcons as DesignIcons
import kotlin.math.abs

/** What the Stats screen asks of its view model. */
class StatsActions(
    val onBack: () -> Unit,
    val onRetry: () -> Unit,
    val onTab: (StatsTab) -> Unit,
    val onSpan: (StatsSpan) -> Unit,
    val onOlder: () -> Unit,
    val onNewer: () -> Unit,
    val onMetric: (StatsMetric) -> Unit,
    val onDrill: (StatsBar, Int, Int) -> Unit,
    val onCalendarKind: (StatsCalendarKind) -> Unit,
    val onCalendarUnit: (StatsCalendarUnit) -> Unit,
    val onCalendarStep: (Boolean) -> Unit,
    val onCalendarMonth: (String) -> Unit,
    val onCalendarTitle: () -> Unit,
    val onYear: (Int) -> Unit,
    val onDay: (String) -> Unit,
    val onDayDismiss: () -> Unit,
    val onDayGroup: (StatsDayGroup) -> Unit,
    /** A day row: the book's id and the name its page shows while it loads. */
    val onDayBook: (String, String) -> Unit,
    val onBookFilter: (StatsBookFilter) -> Unit,
    val onBookQuery: (String) -> Unit,
    val onBookSortSheet: () -> Unit,
    val onBookSort: (StatsBookSort) -> Unit,
    val onBook: (StatsBook) -> Unit,
    val onSeeAllBooks: () -> Unit,
    val onClearBookScope: () -> Unit,
    // The open book's statistics page.
    val onBookRead: (Int?) -> Unit,
    val onBookTimelineDay: (String) -> Unit,
    val onBookTimelineDayDismiss: () -> Unit,
    val onBookCalendarKind: (StatsCalendarKind) -> Unit,
    val onBookCalendarStep: (Boolean) -> Unit,
    val onBookCalendarMonth: (String) -> Unit,
    val onBookCalendarTitle: () -> Unit,
    val onBookReset: () -> Unit,
    val onBookResetDismiss: () -> Unit,
    val onBookResetConfirm: () -> Unit,
    /** Read again: ask, and (from the App) dismiss the page and open the reader. */
    val onBookReread: () -> Unit,
    val onBookRereadDismiss: () -> Unit,
    val onBookRereadConfirm: () -> Unit,
    val onMenu: () -> Unit,
    val onEditGoal: () -> Unit,
    val onInfo: () -> Unit,
    val onAskReset: () -> Unit,
    val onResetDismiss: () -> Unit,
    val onResetConfirm: () -> Unit,
    val onGoalChoice: (StatsGoalChoice) -> Unit,
    val onGoalStep: (Boolean) -> Unit,
    val onCountListening: (Boolean) -> Unit,
    val onGoalDone: () -> Unit,
    val onGoalDismiss: () -> Unit,
    val onSheetDismiss: () -> Unit,
    val onNoticeShown: (Long) -> Unit,
)

/** Reading statistics: Overview's period figures and Books, over one options menu. */
@Composable
fun StatsScreen(state: StatsUiState, actions: StatsActions) {
    val overviewList = rememberLazyListState()
    val booksList = rememberLazyListState()
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        VersoScreenHeader(
            title = tr("stats-title"),
            backLabel = tr("library-back"),
            onBack = actions.onBack,
            actions = {
                IconButton(onClick = actions.onMenu) {
                    Icon(DesignIcons.More, contentDescription = tr("stats-menu"))
                }
            },
        )
        StatsTabs(state.tab, actions.onTab)
        when (state.tab) {
            StatsTab.Overview -> OverviewTab(state, actions, overviewList)
            StatsTab.Calendar -> CalendarTab(state, actions)
            StatsTab.Books -> BooksTab(state, actions, booksList)
        }
    }
}

/** The tabs, with one underline that slides to the chosen one; tap-only, as the prototype. */
@Composable
private fun StatsTabs(selected: StatsTab, onTab: (StatsTab) -> Unit) {
    val reduced = LocalReducedMotion.current
    val colors = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().selectableGroup()) {
            StatsTab.entries.forEach { tab ->
                val active = tab == selected
                Column(
                    modifier = Modifier.weight(1f).selectable(active, role = Role.Tab) { onTab(tab) },
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(Modifier.heightIn(min = Layout.touchTarget).fillMaxWidth(), contentAlignment = Alignment.Center) {
                        Text(
                            tr(tab.labelId),
                            style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.SemiBold),
                            color = if (active) colors.primary else colors.onSurfaceVariant,
                            maxLines = 1,
                        )
                    }
                    val fraction by animateFloatAsState(if (active) 1f else 0f, tween(motionMillis(reduced)), label = "statsTab")
                    Box(Modifier.fillMaxWidth(fraction).height(3.dp).background(colors.primary))
                }
            }
        }
        HorizontalDivider(color = colors.outlineVariant)
    }
}

@Composable
private fun OverviewTab(state: StatsUiState, actions: StatsActions, listState: LazyListState) {
    val strings = LocalStrings.current
    val overview = state.overview
    LaunchedEffect(state.scrollToken) {
        if (state.scrollToken > 0) listState.scrollToItem(0)
    }
    LaunchedEffect(state.restoreScroll?.token) {
        state.restoreScroll?.let { listState.scrollToItem(it.index, it.offset) }
    }
    when {
        overview == null && state.loadFailed -> LoadFailed(actions.onRetry)
        overview == null -> Box(Modifier.fillMaxSize())
        else -> LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = Space.xl),
        ) {
            if (overview.empty) {
                item(key = "empty", contentType = "empty") {
                    Column(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.xl, vertical = Space.xl),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Text(
                            tr("stats-empty-title"),
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            tr("stats-empty-note"),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            textAlign = TextAlign.Center,
                            modifier = Modifier.padding(top = Space.s),
                        )
                    }
                }
            } else {
                item(key = "spans", contentType = "spans") {
                    val labels = spanChoices.associateWith { tr(it.labelId) }
                    Column(Modifier.padding(horizontal = Space.l, vertical = Space.s)) {
                        VersoChoices(spanChoices, state.span, { labels.getValue(it) }, actions.onSpan)
                    }
                }
                item(key = "period", contentType = "period") { PeriodStepper(state, overview, actions) }
                item(key = "card", contentType = "card") {
                    PeriodSwap(overview) { ChartCard(it, state.metric, actions, listState) }
                }
                item(key = "figures", contentType = "figures") {
                    PeriodSwap(overview) { Figures(it, strings) }
                }
                if (!overview.listenOnly && overview.totals.listeningSecs > 0) {
                    item(key = "listening", contentType = "listening") {
                        PeriodSwap(overview) { Listening(it, strings) }
                    }
                }
            }
            item(key = "goal", contentType = "goal") { GoalArea(overview, actions.onEditGoal) }
            if (!overview.empty) {
                if (overview.books.isNotEmpty()) {
                    item(key = "most-read", contentType = "most-read") { MostRead(overview, actions) }
                }
                if (overview.habits.sessions > 0) {
                    item(key = "habits", contentType = "habits") { Habits(overview, strings) }
                    item(key = "records", contentType = "records") { Records(overview, strings) }
                } else if (overview.books.isEmpty()) {
                    item(key = "no-reading", contentType = "no-reading") {
                        Text(
                            tr(if (overview.listenOnly) "stats-no-listening" else "stats-no-reading"),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = Space.l, vertical = Space.l),
                        )
                    }
                }
            }
        }
    }
}

/** The period's most-read books, with the way into the whole list. */
@Composable
private fun MostRead(overview: StatsOverview, actions: StatsActions) {
    val strings = LocalStrings.current
    Column(Modifier.fillMaxWidth().padding(top = Space.s)) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = Space.l),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                tr("stats-most-read"),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
            )
            TextButton(shape = Layout.controlShape, onClick = actions.onSeeAllBooks) { Text(tr("stats-see-all")) }
        }
        overview.books.take(3).forEach { book ->
            StatsReadingRow(
                title = book.title,
                sub = strings.bookTimeParts(book),
                minutes = book.rowMinutes,
                pages = null,
            ) { actions.onBook(book) }
        }
    }
}

/** A step's chevron, mirrored where the reading direction runs the other way. */
@Composable
private fun StepIcon(icon: ImageVector, label: String) {
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    Icon(icon, label, Modifier.graphicsLayer { scaleX = if (rtl) -1f else 1f })
}

/** The period's title between Older and Newer; All time has no steps. */
@Composable
private fun PeriodStepper(state: StatsUiState, overview: StatsOverview, actions: StatsActions) {
    val strings = LocalStrings.current
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (state.span != StatsSpan.AllTime) {
            IconButton(onClick = actions.onOlder, enabled = overview.hasOlder) {
                StepIcon(LegacyIcons.ChevronLeft, tr("stats-older"))
            }
        }
        Text(
            strings.periodTitle(overview),
            style = MaterialTheme.typography.titleMedium,
            textAlign = TextAlign.Center,
            modifier = Modifier.weight(1f),
        )
        if (state.span != StatsSpan.AllTime) {
            IconButton(onClick = actions.onNewer, enabled = overview.hasNewer) {
                StepIcon(LegacyIcons.ChevronRight, tr("stats-newer"))
            }
        }
    }
}

/** The big figure, how it compares with the period before, the bars and the metric. */
@Composable
private fun ChartCard(overview: StatsOverview, chosen: StatsMetric, actions: StatsActions, listState: LazyListState) {
    val strings = LocalStrings.current
    // Someone who only listens has no pages or sessions to choose.
    val metric = if (overview.listenOnly) StatsMetric.Time else chosen
    Surface(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s),
        shape = Layout.cardShape,
        color = MaterialTheme.colorScheme.surfaceVariant,
    ) {
        Column(Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.l)) {
            Text(
                strings.amountText(metric, overview.amount(metric)),
                style = MaterialTheme.typography.displaySmall.copy(fontWeight = FontWeight.Bold),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                strings.comparison(overview, metric),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 2.dp),
            )
            Chart(overview, metric) { bar ->
                actions.onDrill(bar, listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset)
            }
            if (!overview.listenOnly) {
                val labels = metrics.associateWith { tr(it.labelId) }
                Box(Modifier.padding(top = Space.s)) {
                    VersoChoices(metrics, metric, { labels.getValue(it) }, actions.onMetric)
                }
            }
        }
    }
}

/** The bars of the period, with the goal line on a week counted in the goal's kind. */
@Composable
private fun Chart(overview: StatsOverview, metric: StatsMetric, onDrill: (StatsBar) -> Unit) {
    val strings = LocalStrings.current
    val colors = MaterialTheme.colorScheme
    val goalLine = overview.goalLine(metric)
    val peak = overview.chartPeak(metric)
    val stacked = overview.bars.any { overview.barListening(it, metric) > 0 }
    val listeningColor = colors.primary.copy(alpha = ListeningShade)
    val counted = metric == StatsMetric.Time && overview.totals.listeningSecs > 0
    val chartTitle = when (overview.span) {
        StatsSpan.Week -> if (counted) "stats-chart-daily-counted" else "stats-chart-daily"
        StatsSpan.Month -> if (counted) "stats-chart-weekly-counted" else "stats-chart-weekly"
        StatsSpan.Year -> if (counted) "stats-chart-monthly-counted" else "stats-chart-monthly"
        StatsSpan.AllTime -> if (counted) "stats-chart-yearly-counted" else "stats-chart-yearly"
    }
    // Room for the labels and the value grows with the font, so nothing clips at large text.
    val fontScale = LocalDensity.current.fontScale.coerceIn(1f, 2f)
    val labelArea = 18.dp * fontScale
    Box(
        Modifier.fillMaxWidth().padding(top = Space.m).height(BarArea + labelArea + 16.dp * fontScale)
            .semantics { contentDescription = strings.t(chartTitle) },
    ) {
        if (goalLine != null) {
            Canvas(Modifier.fillMaxSize()) {
                val y = size.height - labelArea.toPx() - BarArea.toPx() * goalLine.toFloat() / peak
                drawLine(
                    color = colors.primary.copy(alpha = 0.6f),
                    start = Offset(0f, y),
                    end = Offset(size.width, y),
                    strokeWidth = 1.dp.toPx(),
                    pathEffect = PathEffect.dashPathEffect(floatArrayOf(4f, 4f)),
                )
            }
        }
        Row(
            modifier = Modifier.fillMaxSize(),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            verticalAlignment = Alignment.Bottom,
        ) {
            overview.bars.forEach { bar ->
                val amount = bar.amount(metric)
                val listening = overview.barListening(bar, metric)
                val future = bar.firstDay > overview.todayDay
                val description = strings.barDescription(overview, bar, metric)
                Column(
                    modifier = Modifier.weight(1f).fillMaxHeight()
                        .clickable(enabled = !future, role = Role.Button) { onDrill(bar) }
                        .semantics { contentDescription = description },
                    verticalArrangement = Arrangement.Bottom,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    if (overview.span == StatsSpan.Week && amount > 0) {
                        Text(
                            amount.toString(),
                            style = MaterialTheme.typography.labelSmall,
                            color = colors.primary,
                            maxLines = 1,
                            // The bar's description already says this; the drawing itself is silent.
                            modifier = Modifier.clearAndSetSemantics {},
                        )
                    }
                    val height = (BarArea * (amount.toFloat() / peak.toFloat())).coerceAtLeast(3.dp)
                    // Listening sits on top of the reading, both inside the bar's rounded top.
                    val listened = if (amount == 0L) 0.dp else height * (listening.toFloat() / amount)
                    Column(
                        Modifier.fillMaxWidth(0.55f).height(height)
                            .clip(RoundedCornerShape(topStart = 9.dp, topEnd = 9.dp)),
                    ) {
                        if (listening > 0) Box(Modifier.fillMaxWidth().height(listened).background(listeningColor))
                        Box(
                            Modifier.fillMaxWidth().weight(1f)
                                .background(colors.primary.copy(alpha = if (future) 0.38f else 1f)),
                        )
                    }
                    Text(
                        strings.barLabel(overview.span, bar.firstDay, bar.lastDay),
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.onSurfaceVariant,
                        maxLines = 1,
                        modifier = Modifier.height(labelArea).padding(top = Space.xs).clearAndSetSemantics {},
                    )
                }
            }
        }
    }
    if (stacked) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(top = Space.s),
            horizontalArrangement = Arrangement.spacedBy(Space.l, Alignment.CenterHorizontally),
        ) {
            LegendKey(tr("stats-reading"), colors.primary)
            LegendKey(tr("stats-listening"), listeningColor)
        }
    }
}

@Composable
private fun LegendKey(label: String, color: Color) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.xs)) {
        Box(Modifier.size(10.dp).background(color, RoundedCornerShape(3.dp)))
        Text(label, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

private val BarArea = 88.dp
private const val ListeningShade = 0.4f

/** The period's figures: days read, its average, pages, sessions, finishes and pace. Listening alone has fewer. */
@Composable
private fun Figures(overview: StatsOverview, strings: Strings) {
    val cells = buildList {
        add(tr("stats-days-read") to overview.daysRead.toString())
        add(
            tr("stats-avg-day") to if (overview.daysRead == 0) {
                "—"
            } else {
                strings.duration((overview.secsPerReadingDay + 30) / 60)
            },
        )
        if (!overview.listenOnly) {
            add(tr("stats-pages-read") to overview.totals.pages.toString())
            add(tr("stats-sessions-label") to overview.habits.sessions.toString())
        }
        add(tr("stats-books-finished") to overview.booksFinished.toString())
        if (!overview.listenOnly) {
            add(
                tr("stats-pace") to (overview.totals.wordsPerMin?.let {
                    strings.fmt("stats-pace-wpm", mapOf("wpm" to it.toString()))
                } ?: "—"),
            )
        }
    }
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s),
        verticalArrangement = Arrangement.spacedBy(Space.s),
    ) {
        cells.chunked(2).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(Space.s)) {
                row.forEach { (label, value) -> Figure(label, value, Modifier.weight(1f)) }
                if (row.size == 1) Box(modifier = Modifier.weight(1f))
            }
        }
    }
}

/** The period's listening beside its reading. */
@Composable
private fun Listening(overview: StatsOverview, strings: Strings) {
    val totals = overview.totals
    Column(Modifier.fillMaxWidth().padding(horizontal = Space.l).padding(bottom = Space.s)) {
        SectionTitle(tr("stats-listening-split"))
        RhythmRows(
            listOf(tr("stats-reading") to totals.secs, tr("stats-listening") to totals.listeningSecs),
            strings,
        )
    }
}

/** The daily goal and its way in, today's progress, and the streaks. */
@Composable
private fun GoalArea(overview: StatsOverview, onEditGoal: () -> Unit) {
    val strings = LocalStrings.current
    val goal = overview.goal
    val hasGoal = goal.target > 0
    Column(Modifier.fillMaxWidth().padding(horizontal = Space.l)) {
        VersoRow(title = tr("stats-daily-goal"), hint = goalHint(overview, strings), onClick = onEditGoal)
        if (hasGoal) {
            LinearProgressIndicator(
                progress = { (overview.goalDone.toFloat() / goal.target).coerceIn(0f, 1f) },
                modifier = Modifier.fillMaxWidth().padding(top = 2.dp),
                gapSize = 0.dp,
                drawStopIndicator = {},
            )
        }
        Row(
            modifier = Modifier.fillMaxWidth().padding(top = Space.s),
            horizontalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            Figure(tr("stats-current-streak"), strings.count("stats-days", overview.currentStreak.toLong()), Modifier.weight(1f))
            Figure(tr("stats-longest-streak"), strings.count("stats-days", overview.longestStreak.toLong()), Modifier.weight(1f))
        }
    }
}

private fun goalHint(overview: StatsOverview, strings: Strings): String {
    val goal = overview.goal
    if (goal.target == 0) return strings.t("stats-goal-set-hint")
    val met = if (overview.goalMetToday) " · ${strings.t("stats-goal-met")}" else ""
    return if (goal.kind == StatsGoalKind.Time) {
        strings.fmt(
            "stats-goal-today-time",
            mapOf("done" to strings.duration(overview.goalDone), "goal" to strings.duration(goal.minutes.toLong())),
        ) + met
    } else {
        strings.fmt(
            "stats-goal-today-pages",
            mapOf("done" to overview.goalDone.toString(), "goal" to goal.pages.toString()),
        ) + met
    }
}

/** Average and longest session, when sessions start, and the weekdays they land on. */
@Composable
private fun Habits(overview: StatsOverview, strings: Strings) {
    val habits = overview.habits
    Column(Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s)) {
        SectionTitle(tr("stats-habits"))
        Row(horizontalArrangement = Arrangement.spacedBy(Space.s)) {
            Figure(tr("finish-average-session"), strings.duration((habits.averageSessionSecs + 30) / 60), Modifier.weight(1f))
            Figure(tr("stats-longest-session"), strings.duration((habits.longestSessionSecs + 30) / 60), Modifier.weight(1f))
        }
        Text(
            tr("stats-by-start"),
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.padding(top = Space.l, bottom = Space.xs),
        )
        val starts = listOf(
            tr("stats-morning") to habits.morningSecs,
            tr("stats-afternoon") to habits.afternoonSecs,
            tr("stats-evening") to habits.eveningSecs,
            tr("stats-night") to habits.nightSecs,
        )
        RhythmRows(starts, strings)
        Text(
            tr("stats-by-weekday"),
            style = MaterialTheme.typography.titleSmall,
            modifier = Modifier.padding(top = Space.l, bottom = Space.xs),
        )
        // Monday first, as the model's weekday series is.
        val weekdayIds = listOf(
            "stats-weekday-short-1", "stats-weekday-short-2", "stats-weekday-short-3", "stats-weekday-short-4",
            "stats-weekday-short-5", "stats-weekday-short-6", "stats-weekday-short-7",
        )
        val weekdays = weekdayIds.mapIndexed { index, id ->
            tr(id) to habits.weekdaySecs.getOrElse(index) { 0L }
        }
        RhythmRows(weekdays, strings)
    }
}

/** Rows of label, a bar against the group's tallest, and the time. */
@Composable
private fun RhythmRows(rows: List<Pair<String, Long>>, strings: Strings) {
    val peak = maxOf(1L, rows.maxOfOrNull { it.second } ?: 0L)
    val style = MaterialTheme.typography.bodySmall
    val values = rows.map { strings.duration((it.second + 30) / 60) }
    // One width for every value, so the tracks are equally long and the bars compare.
    val measurer = rememberTextMeasurer()
    val valueWidth = with(LocalDensity.current) {
        (values.maxOfOrNull { measurer.measure(it, style, maxLines = 1).size.width } ?: 0).toDp() + 1.dp
    }
    rows.forEachIndexed { index, (label, secs) ->
        Row(
            modifier = Modifier.fillMaxWidth().padding(vertical = Space.xs),
            horizontalArrangement = Arrangement.spacedBy(Space.m),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(label, Modifier.width(72.dp), style = MaterialTheme.typography.bodySmall, maxLines = 1)
            LinearProgressIndicator(
                progress = { secs.toFloat() / peak },
                modifier = Modifier.weight(1f),
                gapSize = 0.dp,
                drawStopIndicator = {},
            )
            Text(values[index], Modifier.width(valueWidth), style = style, textAlign = TextAlign.End, maxLines = 1)
        }
    }
}

/** The whole history's most-read day, month and year. */
@Composable
private fun Records(overview: StatsOverview, strings: Strings) {
    val habits = overview.habits
    Column(Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s)) {
        SectionTitle(tr("stats-records"))
        Text(
            tr("stats-records-note"),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        habits.bestDay?.let { RecordsRow(strings.date(it), strings.duration((habits.bestDaySecs + 30) / 60)) }
        habits.bestMonth?.let { day ->
            val parsed = CivilDay.parse(day)
            val label = if (parsed != null) {
                strings.fmt(
                    "stats-period-month",
                    mapOf("month" to strings.t("stats-month-long-${parsed.month}"), "year" to parsed.year.toString()),
                )
            } else {
                day
            }
            RecordsRow(label, strings.duration((habits.bestMonthSecs + 30) / 60))
        }
        habits.bestYear?.let { RecordsRow(it.toString(), strings.duration((habits.bestYearSecs + 30) / 60)) }
    }
}

@Composable
private fun RecordsRow(label: String, value: String) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = Space.s),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        Text(value, style = MaterialTheme.typography.bodyMedium)
    }
    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
}

@Composable
private fun SectionTitle(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.titleMedium,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(top = Space.l, bottom = Space.xs),
    )
}

@Composable
private fun LoadFailed(onRetry: () -> Unit) {
    Column(
        modifier = Modifier.fillMaxSize().padding(Space.xl),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(tr("stats-load-failed"), color = MaterialTheme.colorScheme.onSurfaceVariant)
        TextButton(shape = Layout.controlShape, onClick = onRetry) { Text(tr("stats-retry")) }
    }
}

/** Fades to a new period; a refresh of the same one settles in place. */
@Composable
private fun PeriodSwap(overview: StatsOverview, content: @Composable (StatsOverview) -> Unit) {
    VersoSwap(
        target = overview,
        modifier = Modifier.fillMaxWidth(),
        contentKey = { it.span to it.firstDay to it.lastDay },
        content = content,
    )
}

private val spanChoices = listOf(StatsSpan.Week, StatsSpan.Month, StatsSpan.Year, StatsSpan.AllTime)
private val metrics = listOf(StatsMetric.Time, StatsMetric.Pages, StatsMetric.Sessions)

internal val StatsSpan.labelId: String
    get() = when (this) {
        StatsSpan.Week -> "stats-span-week"
        StatsSpan.Month -> "stats-span-month"
        StatsSpan.Year -> "stats-span-year"
        StatsSpan.AllTime -> "stats-span-all-time"
    }

@Composable
private fun Figure(label: String, value: String, modifier: Modifier = Modifier) {
    Card(modifier = modifier, shape = Layout.cardShape) {
        Column(modifier = Modifier.fillMaxWidth().padding(Space.m)) {
            Text(value, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
            Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun BooksTab(state: StatsUiState, actions: StatsActions, listState: LazyListState) {
    val strings = LocalStrings.current
    LaunchedEffect(state.bookScrollToken) {
        if (state.bookScrollToken > 0) listState.scrollToItem(0)
    }
    // Most read's See all shows the period's books; otherwise the whole history's.
    val source = if (state.bookScope != null) state.overview?.books else state.books
    if (source == null && state.loadFailed) {
        LoadFailed(actions.onRetry)
        return
    }
    val books = source.orEmpty()
        .filter { it.matches(state.bookFilter) }
        .matching(state.bookQuery)
        .sorted(state.bookSort)
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(bottom = Space.xl),
    ) {
        state.bookScope?.let { scope ->
            item(key = "scope", contentType = "scope") {
                BookScopeChip(strings.periodTitle(scope.span, scope.firstDay, scope.lastDay), actions.onClearBookScope)
            }
        }
        item(key = "search", contentType = "search") {
            OutlinedTextField(
                shape = Layout.controlShape,
                value = state.bookQuery,
                onValueChange = actions.onBookQuery,
                modifier = Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s),
                singleLine = true,
                placeholder = { Text(tr("stats-books-search")) },
                leadingIcon = { Icon(DesignIcons.Search, contentDescription = null) },
                trailingIcon = {
                    if (state.bookQuery.isNotEmpty()) {
                        IconButton(onClick = { actions.onBookQuery("") }) {
                            Icon(DesignIcons.Close, contentDescription = tr("library-search-clear"))
                        }
                    }
                },
            )
        }
        item(key = "filters", contentType = "filters") {
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = Space.l),
                horizontalArrangement = Arrangement.spacedBy(Space.s),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                bookFilters.forEach { filter ->
                    VersoFilterChip(
                        label = tr(filter.labelId()),
                        selected = state.bookFilter == filter,
                        onClick = { actions.onBookFilter(filter) },
                    )
                }
            }
        }
        item(key = "sort", contentType = "sort") {
            Row(
                modifier = Modifier.fillMaxWidth().heightIn(min = Layout.touchTarget)
                    .clickable(role = Role.Button, onClick = actions.onBookSortSheet)
                    .padding(horizontal = Space.l, vertical = Space.s),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    DesignIcons.ArrowDownUp,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    tr("stats-sort-by"),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = Space.s),
                )
                Text(
                    tr(state.bookSort.labelId),
                    style = MaterialTheme.typography.titleSmall,
                    modifier = Modifier.weight(1f).padding(start = Space.s),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
                Icon(
                    DesignIcons.Next,
                    contentDescription = null,
                    modifier = Modifier.graphicsLayer { scaleX = if (rtl) -1f else 1f },
                    tint = MaterialTheme.colorScheme.primary,
                )
            }
        }
        if (source != null && books.isEmpty()) {
            item(key = "empty", contentType = "empty") {
                Text(
                    strings.booksEmpty(state.bookScope != null, source.isEmpty()),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = Space.l, vertical = Space.s),
                )
            }
        }
        items(books, key = { "book:" + it.bookId }, contentType = { "book" }) { book ->
            StatsReadingRow(
                title = book.title,
                sub = strings.bookSub(book, state.bookSort),
                minutes = book.rowMinutes,
                pages = null,
            ) { actions.onBook(book) }
            HorizontalDivider(modifier = Modifier.padding(horizontal = Space.l))
        }
    }
}

/** The Books tab's scope chip: the shown period, tapped to leave it. */
@Composable
private fun BookScopeChip(period: String, onClear: () -> Unit) {
    val description = tr("stats-clear-scope", mapOf("period" to period))
    Row(Modifier.fillMaxWidth().padding(horizontal = Space.l)) {
        val source = remember { MutableInteractionSource() }
        Row(
            modifier = Modifier.heightIn(min = Layout.touchTarget)
                .clickable(source, indication = null, role = Role.Button, onClick = onClear)
                .versoControlBounds(source)
                .background(MaterialTheme.colorScheme.primaryContainer)
                .padding(start = Space.m, end = Space.s)
                .semantics { contentDescription = description },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            val color = MaterialTheme.colorScheme.onPrimaryContainer
            Text(period, color = color, style = MaterialTheme.typography.labelMedium, maxLines = 1)
            Icon(DesignIcons.Close, contentDescription = null, modifier = Modifier.size(16.dp), tint = color)
        }
    }
}

private val calendarKinds = listOf(StatsCalendarKind.Month, StatsCalendarKind.Year)
private val calendarUnits = listOf(StatsCalendarUnit.Time, StatsCalendarUnit.Pages)

/** The Calendar tab: a month grid or a year heatmap, over the month's most-read books. */
@Composable
private fun CalendarTab(state: StatsUiState, actions: StatsActions) {
    val calendar = state.calendar
    when {
        calendar == null && state.loadFailed -> LoadFailed(actions.onRetry)
        calendar == null -> Box(Modifier.fillMaxSize())
        else -> LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = Space.xl),
        ) {
            item(key = "calendar", contentType = "calendar") {
                CalendarSection(
                    calendar = calendar,
                    kind = state.calendarKind,
                    unit = state.calendarUnit,
                    step = state.calendarStep,
                    today = state.overview?.todayDay,
                    goalTarget = (state.goal ?: state.overview?.goal)?.target ?: 0,
                    showBooks = true,
                    onKind = actions.onCalendarKind,
                    onUnit = actions.onCalendarUnit,
                    onStep = actions.onCalendarStep,
                    onMonth = actions.onCalendarMonth,
                    onTitle = actions.onCalendarTitle,
                    onDay = actions.onDay,
                    onBook = actions.onBook,
                )
            }
        }
    }
}

/**
 * A calendar over one period: the Month/Year choice, its stepper, the grid or
 * heatmap and its legend. The Calendar tab shows the month's books under it;
 * a book's timeline doesn't (the book is the only one).
 */
@Composable
internal fun CalendarSection(
    calendar: StatsCalendar,
    kind: StatsCalendarKind,
    unit: StatsCalendarUnit,
    step: Int,
    today: String?,
    goalTarget: Int,
    showBooks: Boolean,
    onKind: (StatsCalendarKind) -> Unit,
    onUnit: (StatsCalendarUnit) -> Unit,
    onStep: (Boolean) -> Unit,
    onMonth: (String) -> Unit,
    onTitle: () -> Unit,
    onDay: (String) -> Unit,
    onBook: (StatsBook) -> Unit,
) {
    val strings = LocalStrings.current
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    Column(
        modifier = Modifier.fillMaxWidth().pointerInput(kind, rtl) {
            var travelled = 0f
            detectHorizontalDragGestures(
                onDragStart = { travelled = 0f },
                onHorizontalDrag = { _, drag -> travelled += drag },
                onDragEnd = {
                    // A side swipe steps a period; a vertical drag never starts this gesture.
                    if (abs(travelled) >= 55.dp.toPx()) {
                        onStep(if (rtl) travelled > 0f else travelled < 0f)
                    }
                },
            )
        },
    ) {
        Box(Modifier.padding(horizontal = Space.l, vertical = Space.s)) {
            val labels = calendarKinds.associateWith { tr(it.labelId) }
            VersoChoices(calendarKinds, kind, { labels.getValue(it) }, onKind)
        }
        VersoSwap(
            target = calendar,
            direction = step,
            contentKey = { it.kind to it.firstDay },
        ) { shown ->
            Column(Modifier.fillMaxWidth()) {
                CalendarStepper(shown, strings, onStep, onTitle)
                CalendarTotal(shown, unit, onUnit)
                when (shown.kind) {
                    StatsCalendarKind.Month -> MonthGrid(shown, today, unit, onDay)
                    StatsCalendarKind.Year -> YearHeatmap(shown, today, onMonth)
                }
                CalendarLegend(showGoal = shown.kind == StatsCalendarKind.Month && goalTarget > 0)
                if (showBooks && shown.kind == StatsCalendarKind.Month && shown.books.isNotEmpty()) {
                    Box(Modifier.padding(horizontal = Space.l)) { SectionTitle(tr("stats-calendar-books")) }
                    shown.books.take(3).forEach { book ->
                        StatsReadingRow(
                            title = book.title,
                            sub = strings.bookTimeParts(book),
                            minutes = book.rowMinutes,
                            pages = null,
                        ) { onBook(book) }
                    }
                }
            }
        }
    }
}

/** The shown period between Older and Newer; its title opens the jump-to-year sheet. */
@Composable
private fun CalendarStepper(
    calendar: StatsCalendar,
    strings: Strings,
    onStep: (Boolean) -> Unit,
    onTitle: () -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = { onStep(false) }, enabled = calendar.hasOlder) {
            StepIcon(LegacyIcons.ChevronLeft, tr("stats-older"))
        }
        TextButton(shape = Layout.controlShape, onClick = onTitle, modifier = Modifier.weight(1f)) {
            Text(
                strings.calendarTitle(calendar),
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Icon(
                LegacyIcons.ChevronRight,
                contentDescription = null,
                modifier = Modifier.padding(start = Space.xs).size(18.dp).rotate(90f),
            )
        }
        IconButton(onClick = { onStep(true) }, enabled = calendar.hasNewer) {
            StepIcon(LegacyIcons.ChevronRight, tr("stats-newer"))
        }
    }
}

/** The period's reading and the measure its figures are counted in. */
@Composable
private fun CalendarTotal(calendar: StatsCalendar, unit: StatsCalendarUnit, onUnit: (StatsCalendarUnit) -> Unit) {
    val strings = LocalStrings.current
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.xs),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.s),
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                strings.calendarTotal(calendar.days),
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
            )
            strings.calendarListened(calendar.days)?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        // The chips keep their own width, so the total beside them keeps its room.
        Box(Modifier.widthIn(max = 200.dp)) {
            val labels = calendarUnits.associateWith { tr(it.labelId) }
            VersoChoices(calendarUnits, unit, { labels.getValue(it) }, onUnit)
        }
    }
}

/** A month as a Monday-first grid: a cell per day, shaded by what it read. */
@Composable
private fun MonthGrid(calendar: StatsCalendar, today: String?, unit: StatsCalendarUnit, onDay: (String) -> Unit) {
    val strings = LocalStrings.current
    val cells = buildList<StatsCalendarDay?> {
        repeat(calendar.lead) { add(null) }
        addAll(calendar.days)
    }
    Column(Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s)) {
        Row(Modifier.fillMaxWidth()) {
            for (weekday in 1..7) {
                Text(
                    strings.t("stats-weekday-narrow-$weekday"),
                    modifier = Modifier.weight(1f),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                )
            }
        }
        Column(Modifier.padding(top = Space.xs), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
            cells.chunked(7).forEach { week ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Space.xs)) {
                    week.forEach { day ->
                        if (day == null) {
                            Box(Modifier.weight(1f))
                        } else {
                            DayCell(day, today, unit, Modifier.weight(1f)) { onDay(day.day) }
                        }
                    }
                    repeat(7 - week.size) { Box(Modifier.weight(1f)) }
                }
            }
        }
    }
}

/** One day: its number over its figure, its shade, a met goal marked and today outlined. */
@Composable
private fun DayCell(
    day: StatsCalendarDay,
    today: String?,
    unit: StatsCalendarUnit,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val strings = LocalStrings.current
    val colors = MaterialTheme.colorScheme
    val future = today != null && day.day > today
    val amount = day.totals.calendarAmount(unit)
    val number = CivilDay.parse(day.day)?.day ?: return
    val foreground = if (day.shade >= 3) colors.onAccentFill else colors.onSurface
    val shape = Layout.itemShape
    Box(
        modifier = modifier
            .heightIn(min = 52.dp)
            .clip(shape)
            .background(shadeColor(day.shade))
            .then(if (day.day == today) Modifier.border(2.dp, colors.onSurface, shape) else Modifier)
            .alpha(if (future) 0.32f else 1f)
            .clickable(enabled = !future, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = strings.calendarDayLabel(day, unit) },
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(
                number.toString(),
                style = MaterialTheme.typography.labelLarge,
                fontWeight = FontWeight.Bold,
                color = foreground,
                modifier = Modifier.clearAndSetSemantics {},
            )
            Text(
                if (amount > 0) amount.toString() else "",
                style = MaterialTheme.typography.labelSmall,
                color = foreground,
                maxLines = 1,
                modifier = Modifier.clearAndSetSemantics {},
            )
        }
        if (day.goalMet) {
            Text(
                "✓",
                color = foreground,
                fontSize = 10.sp,
                modifier = Modifier.align(Alignment.TopEnd).padding(end = Space.xs, top = 1.dp).clearAndSetSemantics {},
            )
        }
    }
}

/** A year as twelve month cells, each a mini grid of its days, shaded the same way. */
@Composable
private fun YearHeatmap(calendar: StatsCalendar, today: String?, onMonth: (String) -> Unit) {
    val months = calendar.days.groupBy { CivilDay.parse(it.day)?.month ?: 0 }.values.toList()
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s),
        verticalArrangement = Arrangement.spacedBy(Space.m),
    ) {
        months.chunked(3).forEach { row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                row.forEach { days -> MonthHeatCell(days, today, onMonth) }
                repeat(3 - row.size) { Box(Modifier.weight(1f)) }
            }
        }
    }
}

/** One month of the year heatmap: its name over a square per day; a tap opens the month. */
@Composable
private fun RowScope.MonthHeatCell(days: List<StatsCalendarDay>, today: String?, onMonth: (String) -> Unit) {
    val strings = LocalStrings.current
    val first = days.firstOrNull() ?: return
    val day = CivilDay.parse(first.day) ?: return
    val future = today != null && first.day > today
    val label = strings.fmt(
        "stats-period-month",
        mapOf("month" to strings.t("stats-month-long-${day.month}"), "year" to day.year.toString()),
    )
    Column(
        modifier = Modifier.weight(1f)
            .clickable(enabled = !future, role = Role.Button) { onMonth(first.day) }
            .alpha(if (future) 0.32f else 1f)
            .semantics { contentDescription = "$label · ${strings.duration(days.minutes())}" },
    ) {
        Text(
            strings.t("stats-month-short-${day.month}"),
            style = MaterialTheme.typography.labelMedium,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.clearAndSetSemantics {},
        )
        val cells = buildList<StatsCalendarDay?> {
            repeat(first.weekday) { add(null) }
            addAll(days)
        }
        Column(Modifier.padding(top = Space.xs), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            cells.chunked(7).forEach { week ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    week.forEach { cell ->
                        Box(
                            Modifier.weight(1f).aspectRatio(1f).clip(RoundedCornerShape(3.dp))
                                .background(if (cell == null) Color.Transparent else shadeColor(cell.shade)),
                        )
                    }
                    repeat(7 - week.size) { Box(Modifier.weight(1f).aspectRatio(1f)) }
                }
            }
        }
    }
}

/** Less to more, and what the check on a day means. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CalendarLegend(showGoal: Boolean) {
    val colors = MaterialTheme.colorScheme
    FlowRow(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.m),
        horizontalArrangement = Arrangement.spacedBy(Space.s, Alignment.CenterHorizontally),
        verticalArrangement = Arrangement.spacedBy(Space.xs),
    ) {
        Text(tr("stats-calendar-less"), style = MaterialTheme.typography.labelSmall, color = colors.onSurfaceVariant)
        Row(Modifier.align(Alignment.CenterVertically), horizontalArrangement = Arrangement.spacedBy(Space.xs)) {
            for (shade in 0..3) {
                Box(Modifier.size(13.dp).clip(RoundedCornerShape(3.dp)).background(shadeColor(shade)))
            }
        }
        Text(tr("stats-calendar-more"), style = MaterialTheme.typography.labelSmall, color = colors.onSurfaceVariant)
        if (showGoal) {
            Text(
                "· ✓ " + tr("stats-goal-met"),
                style = MaterialTheme.typography.labelSmall,
                color = colors.onSurfaceVariant,
            )
        }
    }
}

/** A calendar cell's fill for the model's 0 (not read) to 3 (most) shade. */
@Composable
private fun shadeColor(shade: Int): Color {
    val colors = MaterialTheme.colorScheme
    return when (shade) {
        0 -> colors.onSurface.copy(alpha = 0.05f)
        1 -> colors.surfaceVariant
        2 -> colors.primary.copy(alpha = 0.32f)
        else -> colors.accentFill
    }
}

/**
 * One book's statistics page: its name and status, the days it was finished,
 * a choice of reads when there is more than one, its figures and its reading
 * timeline, and its own reset. Back returns to whatever opened it, a day
 * sheet included.
 */
@Composable
fun BookStatisticsScreen(state: StatsUiState, actions: StatsActions) {
    val strings = LocalStrings.current
    val page = state.bookPage ?: return
    val book = page.book
    val read = page.read?.let { index -> page.reads?.firstOrNull { it.index == index } }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        VersoScreenHeader(
            title = tr("stats-book-title"),
            backLabel = tr("library-back"),
            onBack = actions.onBack,
            actions = {
                IconButton(onClick = actions.onMenu) {
                    Icon(DesignIcons.More, contentDescription = tr("stats-menu"))
                }
            },
        )
        if (!page.loaded && state.loadFailed) {
            LoadFailed(actions.onRetry)
            return@Column
        }
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = Space.xl),
        ) {
            item(key = "title", contentType = "title") { BookTitleBlock(page) }
            if (page.loaded && book.canReadAgain()) {
                item(key = "reread", contentType = "reread") {
                    Box(Modifier.padding(horizontal = Space.l, vertical = Space.xs)) {
                        VersoButton(tr("stats-book-reread"), secondary = true, onClick = actions.onBookReread)
                    }
                }
            }
            page.reads?.takeIf { it.size > 1 }?.let { reads ->
                item(key = "reads", contentType = "reads") {
                    val options: List<Int?> = listOf(null) + reads.map { it.index }
                    val labels = options.associateWith { index ->
                        if (index == null) tr("stats-all-reads") else tr("finish-read", mapOf("n" to index.toString()))
                    }
                    Box(Modifier.padding(horizontal = Space.l, vertical = Space.xs)) {
                        VersoChoices(options, page.read, { labels.getValue(it) }, actions.onBookRead)
                    }
                }
            }
            item(key = "figures", contentType = "figures") { BookFiguresSection(page, read, strings) }
            item(key = "timeline", contentType = "timeline") { BookTimeline(state, actions) }
            if (book.totals.hasTime) {
                item(key = "reset", contentType = "reset") { BookResetRow(enabled = !state.resettingBook, onClick = actions.onBookReset) }
            }
        }
    }
}

/** The page's title block: the name, the author, the status and the finish dates. */
@Composable
private fun BookTitleBlock(page: StatsBookPage) {
    val strings = LocalStrings.current
    val book = page.book
    Column(Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s)) {
        Text(
            book.title.ifBlank { tr("stats-untitled") },
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.semantics { heading() },
        )
        if (book.authors.isNotBlank()) {
            Text(
                book.authors,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        if (page.loaded) {
            strings.bookStatusLine(book)?.let { line ->
                Text(
                    line,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = Space.xs),
                )
            }
        }
        if (book.finishedDays.isNotEmpty()) {
            Text(
                strings.finishedDates(book.finishedDays),
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = Space.xs),
            )
        }
    }
}

/** The chosen read's or the whole book's figures; nothing read says so. */
@Composable
private fun BookFiguresSection(page: StatsBookPage, read: StatsRead?, strings: Strings) {
    if (!page.loaded) return
    val figures = read?.figures() ?: page.book.figures()
    if (!figures.totals.hasTime) {
        Text(
            tr("stats-book-no-reading"),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = Space.l, vertical = Space.s),
        )
        return
    }
    // The book's longest session is the longest of its reads, once they load.
    val longest = read?.longestSessionSecs ?: page.reads?.maxOfOrNull { it.longestSessionSecs }
    val cells = strings.bookFigureCells(figures, longest)
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.s),
        verticalArrangement = Arrangement.spacedBy(Space.s),
    ) {
        cells.chunked(2).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(Space.s)) {
                row.forEach { (label, value) -> Figure(label, value, Modifier.weight(1f)) }
                if (row.size == 1) Box(modifier = Modifier.weight(1f))
            }
        }
    }
}

/** The book's reading timeline; with one read chosen it says it covers all of them. */
@Composable
private fun BookTimeline(state: StatsUiState, actions: StatsActions) {
    val calendar = state.bookCalendar ?: return
    Column(Modifier.fillMaxWidth().padding(top = Space.s)) {
        Box(Modifier.padding(horizontal = Space.l)) { SectionTitle(tr("stats-book-timeline")) }
        if (state.bookPage?.read != null) {
            Text(
                tr("stats-book-timeline-note"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = Space.l),
            )
        }
        CalendarSection(
            calendar = calendar,
            kind = state.bookCalendarKind,
            unit = state.calendarUnit,
            step = state.bookCalendarStep,
            today = state.overview?.todayDay,
            goalTarget = 0,
            showBooks = false,
            onKind = actions.onBookCalendarKind,
            onUnit = actions.onCalendarUnit,
            onStep = actions.onBookCalendarStep,
            onMonth = actions.onBookCalendarMonth,
            onTitle = actions.onBookCalendarTitle,
            onDay = actions.onBookTimelineDay,
            onBook = {},
        )
    }
}

/** The book page's reset row, in the danger colour; it asks before removing anything. */
@Composable
private fun BookResetRow(enabled: Boolean, onClick: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth()
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = Space.l, vertical = Space.m),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            tr("stats-book-reset"),
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.error,
            modifier = Modifier.alpha(if (enabled) 1f else 0.5f),
        )
    }
}
/**
 * A statistics row: a title over a sub line, with its time over its pages at
 * the end. The calendar's books, a day's sessions and its by-book sums use it.
 */
@Composable
internal fun StatsReadingRow(
    title: String,
    sub: String,
    /** Null for a book with no time recorded: its figures show a dash. */
    minutes: Long?,
    pages: Long?,
    inset: Dp = Space.l,
    /** Null where the row leads nowhere, as on a book's own day sheet. */
    onClick: (() -> Unit)? = null,
) {
    val strings = LocalStrings.current
    val click = if (onClick == null) Modifier else Modifier.clickable(role = Role.Button, onClick = onClick)
    Row(
        modifier = Modifier.fillMaxWidth().then(click).padding(horizontal = inset, vertical = Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                title.ifBlank { tr("stats-untitled") },
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (sub.isNotEmpty()) {
                Text(
                    sub,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Column(horizontalAlignment = Alignment.End) {
            Text(
                minutes?.let(strings::duration) ?: "—",
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
            )
            if (pages != null) {
                Text(
                    strings.count("stats-pages", pages),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}
