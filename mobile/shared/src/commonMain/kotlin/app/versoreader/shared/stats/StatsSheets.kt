package app.versoreader.shared.stats

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.MAX_GOAL_MINUTES
import app.versoreader.shared.core.MAX_GOAL_PAGES
import app.versoreader.shared.core.StatsDay
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.StatsListened
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.design.VersoConfirmation
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoSheet
import app.versoreader.shared.design.VersoStepper
import app.versoreader.shared.design.VersoToggle
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr

/**
 * The statistics sheets, over whatever screen is up: the options menu, How
 * reading is counted, the jump-to-year list, a day's sessions, the one goal
 * editor both the stats screen and Settings open, and the reset confirmation.
 * [showDays]: whether the screen that is up is one a day sheet belongs to;
 * the day waits in the state until then.
 */
@Composable
fun StatsSheets(state: StatsUiState, actions: StatsActions, showDays: Boolean) {
    when (state.sheet) {
        StatsSheet.Menu -> VersoSheet(
            title = tr("home-stats-title"),
            closeLabel = tr("common-close"),
            onDismiss = actions.onSheetDismiss,
        ) {
            VersoRow(
                title = tr("stats-daily-goal"),
                showArrow = false,
                onClick = actions.onEditGoal,
            )
            VersoRow(
                title = tr("stats-menu-info"),
                showArrow = false,
                onClick = actions.onInfo,
            )
            // The whole history's reset belongs to the statistics screen, not
            // to one book's page, as in the prototype.
            if (state.bookPage == null) {
                VersoRow(
                    title = tr("stats-menu-reset"),
                    showArrow = false,
                    enabled = !state.resetting,
                    onClick = actions.onAskReset,
                )
            }
        }
        StatsSheet.Info -> VersoSheet(
            title = tr("stats-info-title"),
            closeLabel = tr("common-close"),
            onDismiss = actions.onSheetDismiss,
        ) {
            Text(tr("stats-info-listening"), style = MaterialTheme.typography.bodyMedium)
            Text(tr("stats-info-measures"), style = MaterialTheme.typography.bodyMedium)
            Text(tr("stats-info-days"), style = MaterialTheme.typography.bodyMedium)
        }
        StatsSheet.Years -> VersoSheet(
            title = tr("stats-years-title"),
            closeLabel = tr("common-close"),
            onDismiss = actions.onSheetDismiss,
        ) {
            val years = state.years
            if (years == null) {
                if (state.loadFailed) {
                    Text(tr("stats-load-failed"), style = MaterialTheme.typography.bodyMedium)
                }
            } else {
                years.forEach { year ->
                    VersoRow(title = year.toString(), showArrow = false, onClick = { actions.onYear(year) })
                }
            }
        }
        StatsSheet.Sort -> VersoSheet(
            title = tr("stats-sort-title"),
            closeLabel = tr("common-close"),
            onDismiss = actions.onSheetDismiss,
        ) {
            Column(Modifier.selectableGroup()) {
                StatsBookSort.entries.forEach { sort ->
                    SortRow(tr(sort.labelId), sort == state.bookSort) { actions.onBookSort(sort) }
                }
            }
        }
        null -> Unit
    }
    // A day sheet belongs to the screen under the book page; a book's own
    // timeline opens its own, showing that book's sessions.
    if (showDays && state.bookPage == null) {
        state.daySheet?.let { day ->
            DaySheet(day, state.day?.takeIf { it.day == day }, state.loadFailed, state.dayGroup, actions)
        }
    } else if (showDays) {
        state.bookDaySheet?.let { day ->
            BookDaySheet(day, state.bookDay?.takeIf { it.day == day }, state.loadFailed, actions.onBookTimelineDayDismiss)
        }
    }
    state.goalDraft?.let { GoalEditorSheet(it, state.countListening, actions) }
    if (state.confirmReset) {
        VersoConfirmation(
            title = tr("stats-reset-title"),
            message = tr("stats-reset-message"),
            confirmLabel = tr("stats-reset-confirm"),
            cancelLabel = tr("common-cancel"),
            onDismiss = actions.onResetDismiss,
            onConfirm = actions.onResetConfirm,
        )
    }
    if (state.confirmBookReset) {
        VersoConfirmation(
            title = tr("stats-book-reset-title"),
            message = tr("stats-book-reset-message"),
            confirmLabel = tr("stats-reset-confirm"),
            cancelLabel = tr("common-cancel"),
            onDismiss = actions.onBookResetDismiss,
            onConfirm = actions.onBookResetConfirm,
        )
    }
    if (state.confirmBookReread) {
        val strings = LocalStrings.current
        val title = state.bookPage?.book?.title.orEmpty().ifBlank { tr("stats-untitled") }
        VersoConfirmation(
            title = tr("stats-book-reread-title"),
            message = strings.fmt("stats-book-reread-message", mapOf("title" to isolateBidi(title))),
            confirmLabel = tr("stats-book-reread-confirm"),
            cancelLabel = tr("common-cancel"),
            onDismiss = actions.onBookRereadDismiss,
            onConfirm = actions.onBookRereadConfirm,
        )
    }
}

/** One sort order, with a check on the chosen one, as the Library's sort sheet rows. */
@Composable
private fun SortRow(label: String, selected: Boolean, onClick: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.touchTarget)
            .selectable(selected, role = Role.RadioButton, onClick = onClick)
            .padding(vertical = Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, modifier = Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
        if (selected) Icon(VersoIcons.Check, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
    }
}

/**
 * A day's sheet: its totals, then its sessions or the same reading summed by
 * book. A row opens the book's details; Back leaves the sheet as it was.
 */
@Composable
private fun DaySheet(day: String, detail: StatsDay?, failed: Boolean, group: StatsDayGroup, actions: StatsActions) {
    val strings = LocalStrings.current
    VersoSheet(
        title = strings.date(day),
        closeLabel = tr("common-close"),
        onDismiss = actions.onDayDismiss,
    ) {
        if (detail == null) {
            if (failed) Text(tr("stats-load-failed"), style = MaterialTheme.typography.bodyMedium)
            return@VersoSheet
        }
        // A day of listening alone has no reading to sum or group.
        if (detail.sessions.isEmpty() && detail.listened.isNotEmpty()) {
            ListenedRows(detail) { book -> actions.onDayBook(book.bookId, book.title) }
            return@VersoSheet
        }
        Text(
            strings.daySummary(detail),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        val groups = listOf(StatsDayGroup.Sessions, StatsDayGroup.Books)
        val labels = mapOf(
            StatsDayGroup.Sessions to tr("stats-sessions-label"),
            StatsDayGroup.Books to tr("stats-day-by-book"),
        )
        VersoChoices(groups, group, { labels.getValue(it) }, actions.onDayGroup)
        if (detail.sessions.isEmpty()) {
            Text(
                tr("stats-day-empty"),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        } else if (group == StatsDayGroup.Sessions) {
            detail.sessions.forEach { session ->
                StatsReadingRow(
                    title = session.title,
                    sub = strings.sessionTimes(session.start, session.end),
                    minutes = session.totals.minutes,
                    pages = session.totals.pages,
                    inset = 0.dp,
                ) { actions.onDayBook(session.bookId, session.title) }
            }
        } else {
            detail.books.forEach { book ->
                val times = if (book.start != null && book.end != null) {
                    strings.sessionTimes(book.start, book.end)
                } else {
                    strings.count("stats-sessions", book.sessions.toLong())
                }
                StatsReadingRow(
                    title = book.title,
                    sub = times,
                    minutes = book.totals.minutes,
                    pages = book.totals.pages,
                    inset = 0.dp,
                ) { actions.onDayBook(book.bookId, book.title) }
            }
        }
        ListenedRows(detail) { book -> actions.onDayBook(book.bookId, book.title) }
    }
}

/** What a day was listened to, apart from its reading. A row leads to the book's page. */
@Composable
private fun ListenedRows(detail: StatsDay, onBook: ((StatsListened) -> Unit)?) {
    if (detail.listened.isEmpty()) return
    val strings = LocalStrings.current
    Text(
        tr("stats-listening") + " · " + strings.duration(detail.totals.listeningMinutes),
        style = MaterialTheme.typography.titleSmall,
        modifier = Modifier.padding(top = Space.s).semantics { heading() },
    )
    detail.listened.forEach { book ->
        StatsReadingRow(
            title = book.title,
            sub = "",
            minutes = book.totals.listeningMinutes,
            pages = null,
            inset = 0.dp,
            onClick = onBook?.let { open -> { open(book) } },
        )
    }
}

/**
 * A day of one book's timeline: its totals and that book's sessions, which
 * lead nowhere (the page behind them is the book's own).
 */
@Composable
private fun BookDaySheet(day: String, detail: StatsDay?, failed: Boolean, onDismiss: () -> Unit) {
    val strings = LocalStrings.current
    VersoSheet(
        title = strings.date(day),
        closeLabel = tr("common-close"),
        onDismiss = onDismiss,
    ) {
        if (detail == null) {
            if (failed) Text(tr("stats-load-failed"), style = MaterialTheme.typography.bodyMedium)
            return@VersoSheet
        }
        if (detail.sessions.isEmpty() && detail.listened.isNotEmpty()) {
            ListenedRows(detail, onBook = null)
            return@VersoSheet
        }
        Text(
            strings.daySummary(detail),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (detail.sessions.isEmpty()) {
            Text(
                tr("stats-day-empty"),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        } else {
            detail.sessions.forEach { session ->
                StatsReadingRow(
                    title = session.title,
                    sub = strings.sessionTimes(session.start, session.end),
                    minutes = session.totals.minutes,
                    pages = session.totals.pages,
                    inset = 0.dp,
                )
            }
        }
        ListenedRows(detail, onBook = null)
    }
}

/** Off, Time or Pages over the kind's stepper; every change saves at once, as the prototype. */
@Composable
private fun GoalEditorSheet(draft: GoalDraft, countListening: Boolean, actions: StatsActions) {
    val strings = LocalStrings.current
    val time = draft.kind == StatsGoalKind.Time
    VersoSheet(
        title = tr("stats-goal-title"),
        closeLabel = tr("common-close"),
        onDismiss = actions.onGoalDismiss,
    ) {
        val choices = StatsGoalChoice.entries.associateWith { tr(it.labelId) }
        VersoChoices(StatsGoalChoice.entries, draft.choice, { choices.getValue(it) }, actions.onGoalChoice)
        if (draft.choice != StatsGoalChoice.Off) {
            VersoStepper(
                label = tr(if (time) "stats-goal-value-time" else "stats-goal-value-pages"),
                value = draft.value,
                range = if (time) MIN_GOAL_MINUTES..MAX_GOAL_MINUTES else MIN_GOAL_PAGES..MAX_GOAL_PAGES,
                valueText = { value ->
                    if (time) strings.duration(value.toLong()) else strings.count("stats-pages", value.toLong())
                },
                decreaseLabel = tr("stats-goal-less"),
                increaseLabel = tr("stats-goal-more"),
                onStep = { delta -> actions.onGoalStep(delta > 0) },
            )
        }
        // Only a time goal takes listening in.
        if (draft.choice == StatsGoalChoice.Time) {
            VersoToggle(tr("stats-count-listening"), checked = countListening, onChange = actions.onCountListening)
        }
        Text(
            tr("stats-goal-progress-note"),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.s)) {
            VersoButton(tr("common-done"), onClick = actions.onGoalDone)
        }
    }
}
