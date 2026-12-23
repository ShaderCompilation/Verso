package app.versoreader.shared.reader

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.SearchHitMark
import app.versoreader.shared.core.SearchMatch
import app.versoreader.shared.core.SearchSnapshot
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.ui.VersoIcons

/** Which part of the in-book search is showing over the reader page. */
enum class ReaderSearchView { Results, Bar }

/** The in-book search: its latest cumulative snapshot and, once opened, the current hit. */
data class ReaderSearchUi(
    /** The query shown in the field or started; empty before a search is submitted. */
    val query: String = "",
    /** The latest snapshot; null while a new query's first snapshot is awaited. */
    val snapshot: SearchSnapshot? = null,
    /** Index in [SearchSnapshot.matches] of the opened hit, or null in the results list. */
    val current: Int? = null,
    val view: ReaderSearchView = ReaderSearchView.Results,
    /** The opened hit's line rectangles on its page, once Rust returns them. */
    val mark: SearchHitMark? = null,
)

/** The query for a search started from a selection: its text without the punctuation around it. */
internal fun searchQueryForSelection(text: String): String {
    val trimmed = text.trim()
    val start = trimmed.indexOfFirst { it.isLetterOrDigit() }
    if (start < 0) return trimmed
    val end = trimmed.indexOfLast { it.isLetterOrDigit() }
    return trimmed.substring(start, end + 1)
}

/** The full-screen search field and results list over the reader page. */
@Composable
internal fun ReaderSearchScreen(
    search: ReaderSearchUi,
    onBack: () -> Unit,
    onSubmit: (String) -> Unit,
    onOpenResult: (Int) -> Unit,
) {
    var query by remember { mutableStateOf(search.query) }
    val focusRequester = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val focusManager = LocalFocusManager.current
    val listState = rememberLazyListState()
    val snapshot = search.snapshot
    val matches = snapshot?.matches.orEmpty()
    // Reopened from the match bar, the list opens at the hit being visited and
    // leaves the keyboard down; a fresh search focuses the field.
    val current = search.current
    LaunchedEffect(Unit) {
        if (current != null && current in matches.indices) {
            listState.scrollToItem(current)
        } else if (current == null) {
            focusRequester.requestFocus()
            keyboard?.show()
        }
    }
    LaunchedEffect(snapshot?.id) {
        if (snapshot != null && search.current == null) listState.scrollToItem(0)
    }
    Surface(
        modifier = Modifier.fillMaxSize().blockPointerInput(),
        color = MaterialTheme.colorScheme.surface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing)
                .imePadding()
                .padding(horizontal = Space.s),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(top = Space.xs),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = onBack) {
                    Icon(VersoIcons.ArrowBack, contentDescription = tr("reader-back"))
                }
                OutlinedTextField(
                    shape = Layout.controlShape,
                    value = query,
                    onValueChange = { query = it },
                    modifier = Modifier.weight(1f).focusRequester(focusRequester),
                    singleLine = true,
                    placeholder = { Text(tr("reader-search-placeholder")) },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    keyboardActions = KeyboardActions(
                        onSearch = {
                            if (query.isNotBlank()) {
                                onSubmit(query)
                                focusManager.clearFocus()
                                keyboard?.hide()
                            }
                        },
                    ),
                )
            }
            val searching = snapshot?.searching == true || (snapshot == null && search.query.isNotEmpty())
            val percent = if (snapshot != null && snapshot.pages > 0) {
                (snapshot.searchedPages * 100 / snapshot.pages).coerceIn(0, 100)
            } else {
                0
            }
            Column(modifier = Modifier.fillMaxWidth().padding(horizontal = Space.s, vertical = Space.s)) {
                when {
                    snapshot?.error != null -> Text(
                        text = tr("reader-search-error"),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                    searching -> {
                        if (snapshot != null && snapshot.pages > 0) {
                            LinearProgressIndicator(
                                progress = { percent / 100f },
                                modifier = Modifier.fillMaxWidth(),
                            )
                        } else {
                            LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                        }
                        Spacer(Modifier.height(Space.s))
                        Text(
                            text = tr("reader-search-searching", mapOf("percent" to percent.toString())),
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        if (matches.isNotEmpty()) {
                            Text(
                                text = tr("reader-search-count", matches.size.toLong()),
                                style = MaterialTheme.typography.labelMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    snapshot != null && snapshot.done -> {
                        if (matches.isEmpty() && !snapshot.limited) {
                            Text(
                                text = tr("reader-search-no-matches"),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        } else {
                            Text(
                                text = tr("reader-search-count", matches.size.toLong()),
                                style = MaterialTheme.typography.labelLarge,
                            )
                            if (snapshot.limited) {
                                Text(
                                    text = tr("reader-search-limited"),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                    snapshot == null && search.query.isEmpty() -> Text(
                        text = tr("reader-search-prompt"),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            if (matches.isNotEmpty()) {
                val searchId = snapshot?.id ?: 0L
                LazyColumn(
                    modifier = Modifier.fillMaxSize().weight(1f),
                    state = listState,
                ) {
                    itemsIndexed(
                        items = matches,
                        key = { index, _ -> "$searchId:$index" },
                    ) { index, match ->
                        SearchResultRow(
                            match = match,
                            current = index == search.current,
                            onClick = { onOpenResult(index) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun SearchResultRow(match: SearchMatch, current: Boolean, onClick: () -> Unit) {
    val chapter = match.chapter.ifBlank { tr("reader-book-fallback") }
    val colors = MaterialTheme.colorScheme
    val content = if (current) colors.onPrimaryContainer else colors.onSurface
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = Space.s, vertical = 2.dp)
            .clip(Layout.itemShape)
            .background(if (current) colors.primaryContainer else Color.Transparent)
            .clickable(onClick = onClick)
            .padding(horizontal = Space.m, vertical = Space.m),
    ) {
        Text(
            text = tr(
                "reader-search-result",
                mapOf("chapter" to chapter, "page" to match.label.ifBlank { (match.page + 1).toString() }),
            ),
            style = MaterialTheme.typography.labelMedium,
            color = if (current) content else colors.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(2.dp))
        val emphasis = SpanStyle(
            fontWeight = FontWeight.SemiBold,
            color = if (current) content else colors.primary,
        )
        val snippet = buildAnnotatedString {
            append(match.before)
            withStyle(emphasis) { append(match.matched) }
            append(match.after)
        }
        Text(
            text = snippet,
            style = MaterialTheme.typography.bodyMedium,
            color = content,
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
        )
    }
    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f))
}
