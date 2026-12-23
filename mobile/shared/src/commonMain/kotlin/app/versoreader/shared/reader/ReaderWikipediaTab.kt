package app.versoreader.shared.reader

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.core.OnlineError
import app.versoreader.shared.core.WikiArticle
import app.versoreader.shared.core.WikiBlock
import app.versoreader.shared.core.WikiHit
import app.versoreader.shared.core.WikipediaResult
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.design.readingFont
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr
import kotlinx.coroutines.launch

/** What the Wikipedia tab asks of the reader. */
class WikipediaActions(
    val onSearch: (String) -> Unit,
    val onSearchShortened: () -> Unit,
    val onArticle: (String) -> Unit,
    val onLanguage: (String) -> Unit,
    val onRetry: () -> Unit,
    val onOpenInBrowser: (String) -> Unit,
    /** To the page before. */
    val onBack: () -> Unit,
)

/** The card's Wikipedia tab: the search, the book's language and the answer. */
@Composable
internal fun ReaderWikipediaTab(
    wikipedia: WikipediaUi,
    /** Where each page of the history was left. */
    places: HashMap<Long, LazyListState>,
    large: Boolean,
    actions: WikipediaActions,
    onDraft: (String) -> Unit,
    onAdjustSelection: (() -> Unit)?,
) {
    var choosing by rememberSaveable { mutableStateOf(false) }
    val visit = wikipedia.current
    val place = places.getOrPut(visit.id) { LazyListState() }
    val style = definitionStyle(
        MaterialTheme.typography.bodyLarge.copy(
            fontFamily = readingFont(),
            fontWeight = FontWeight.Normal,
            fontSize = 17.sp,
            lineHeight = 27.sp,
        ),
        large,
    )
    val scope = rememberCoroutineScope()
    LazyColumn(state = place, modifier = Modifier.fillMaxWidth()) {
        item(key = "field") {
            LookupField(
                wikipedia.query,
                actions.onSearch,
                onDraft,
                Modifier.fillMaxWidth(),
                label = tr("wikipedia-search"),
            )
        }
        item(key = "language") {
            val name = wikipedia.editions.firstOrNull { it.code == wikipedia.edition }?.name
            FlowRow(
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                Text(tr("wikipedia-language"), style = MaterialTheme.typography.labelLarge)
                FilledTonalButton(shape = Sizes.controlShape, onClick = { choosing = true }, enabled = name != null) {
                    Text(name ?: "…")
                }
            }
        }
        if (wikipedia.visits.size > 1) {
            item(key = "previous") {
                TextButton(shape = Sizes.controlShape, onClick = actions.onBack) { Text(tr("wikipedia-previous")) }
            }
        }
        val result = visit.result
        val isArticle = visit.page is WikipediaPage.Article
        when {
            visit.unavailable -> item { OnlineProblem(tr("wikipedia-unavailable"), actions.onRetry) }
            result == null -> item {
                OnlineProgress(tr(if (isArticle) "wikipedia-loading" else "wikipedia-searching"))
            }
            result is WikipediaResult.Article -> {
                articleItems(
                    result.article,
                    others = result.others.size,
                    style = style,
                    onShowOthers = {
                        // The heading, the hits and the source line end the list.
                        scope.launch {
                            place.animateScrollToItem(place.layoutInfo.totalItemsCount - result.others.size - 2)
                        }
                    },
                    onOpenInBrowser = actions.onOpenInBrowser,
                )
                if (result.others.isNotEmpty()) hitItems("wikipedia-others", result.others, actions.onArticle)
                sourceItem()
            }
            result is WikipediaResult.Matches -> {
                suggestionItem(result.suggestion, actions.onSearch)
                hitItems("wikipedia-matches", result.hits, actions.onArticle)
                sourceItem()
            }
            result is WikipediaResult.NoResult -> {
                item {
                    OnlineMessage(tr("wikipedia-none", mapOf("query" to isolateBidi(wikipedia.query))))
                }
                suggestionItem(result.suggestion, actions.onSearch)
            }
            result is WikipediaResult.Failed -> item {
                val error = result.error
                if (error is OnlineError.TooLong) {
                    OnlineTooLong(
                        message = tr(
                            "wikipedia-too-long",
                            mapOf("length" to error.length.toString(), "limit" to error.limit.toString()),
                        ),
                        shortened = visit.shortened,
                        useLabel = tr("wikipedia-search-shortened"),
                        onUseShortened = actions.onSearchShortened,
                        onAdjustSelection = onAdjustSelection,
                    )
                } else {
                    OnlineProblem(wikipediaError(error), actions.onRetry.takeIf { result.retryable })
                }
            }
        }
    }
    if (choosing) {
        WikipediaLanguageDialog(
            wikipedia = wikipedia,
            onChoose = {
                choosing = false
                actions.onLanguage(it)
            },
            onDismiss = { choosing = false },
        )
    }
}

/** The article's title and text, one lazy item per block. */
private fun LazyListScope.articleItems(
    article: WikiArticle,
    others: Int,
    style: TextStyle,
    onShowOthers: () -> Unit,
    onOpenInBrowser: (String) -> Unit,
) {
    item {
        Column(Modifier.padding(top = 12.dp)) {
            Text(
                text = article.title,
                style = MaterialTheme.typography.headlineMedium.copy(
                    fontFamily = readingFont(),
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 0.sp,
                    textDirection = TextDirection.Content,
                ),
                modifier = Modifier.fillMaxWidth().semantics { heading() },
            )
            article.redirectedFrom?.let {
                WikipediaNote(tr("wikipedia-redirected", mapOf("title" to isolateBidi(it))))
            }
            if (article.disambiguation) WikipediaNote(tr("wikipedia-disambiguation"))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(shape = Sizes.controlShape, onClick = { onOpenInBrowser(article.url) }) { Text(tr("wikipedia-open")) }
                // They follow the text, which can be long.
                if (others > 0) {
                    TextButton(shape = Sizes.controlShape, onClick = onShowOthers) {
                        Text(tr("wikipedia-others-count", others.toLong()))
                    }
                }
            }
        }
    }
    items(article.blocks) { block ->
        when (block) {
            is WikiBlock.Heading -> Text(
                text = block.text,
                style = style.copy(
                    fontWeight = FontWeight.Bold,
                    fontSize = style.fontSize * if (block.level <= 2) 1.25f else 1.05f,
                ),
                modifier = Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 4.dp).semantics { heading() },
            )
            is WikiBlock.Paragraph -> Text(
                text = block.text,
                style = style,
                modifier = Modifier.fillMaxWidth().padding(bottom = 10.dp),
            )
        }
    }
}

private fun LazyListScope.hitItems(title: String, hits: List<WikiHit>, onArticle: (String) -> Unit) {
    item {
        Column {
            HorizontalDivider(Modifier.padding(top = 8.dp), color = MaterialTheme.colorScheme.outlineVariant)
            Text(
                tr(title),
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.padding(top = 16.dp, bottom = 4.dp).semantics { heading() },
            )
        }
    }
    items(hits) { hit ->
        Column(
            Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button) { onArticle(hit.title) }
                .heightIn(min = 48.dp)
                .padding(vertical = 10.dp),
        ) {
            Text(
                hit.title,
                style = MaterialTheme.typography.titleMedium.copy(textDirection = TextDirection.Content),
                modifier = Modifier.fillMaxWidth(),
            )
            val line = listOfNotNull(hit.redirect?.let(::isolateBidi), hit.snippet.ifBlank { null }).joinToString(" · ")
            if (line.isNotEmpty()) {
                Text(
                    line,
                    style = MaterialTheme.typography.bodyMedium.copy(textDirection = TextDirection.Content),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

private fun LazyListScope.suggestionItem(suggestion: String?, onSearch: (String) -> Unit) {
    if (suggestion == null) return
    item {
        TextButton(shape = Sizes.controlShape, onClick = { onSearch(suggestion) }) {
            Text(tr("wikipedia-suggestion", mapOf("query" to isolateBidi(suggestion))))
        }
    }
}

private fun LazyListScope.sourceItem() {
    item { WikipediaNote(tr("wikipedia-source")) }
}

@Composable
private fun WikipediaNote(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(vertical = 6.dp),
    )
}

@Composable
private fun wikipediaError(error: OnlineError): String = connectionError(error) ?: when (error) {
    OnlineError.Timeout -> tr("wikipedia-error-timeout")
    OnlineError.Unreachable -> tr("wikipedia-error-unreachable")
    is OnlineError.ServerStatus -> tr("wikipedia-error-status", mapOf("code" to error.code.toString()))
    // Mostly its search being too busy.
    is OnlineError.ServerRefused -> tr("wikipedia-error-busy")
    OnlineError.TooLarge -> tr("wikipedia-error-too-large")
    OnlineError.NoArticle -> tr("wikipedia-error-no-article")
    OnlineError.Empty -> tr("wikipedia-error-empty")
    else -> tr("wikipedia-error-unreadable")
}

/** The book's Wikipedia; the one in its language comes first. */
@Composable
private fun WikipediaLanguageDialog(wikipedia: WikipediaUi, onChoose: (String) -> Unit, onDismiss: () -> Unit) {
    val editions = remember(wikipedia.editions, wikipedia.bookEdition) {
        wikipedia.editions.sortedBy { it.code != wikipedia.bookEdition }
    }
    val chosen = editions.indexOfFirst { it.code == wikipedia.edition }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(tr("wikipedia-language")) },
        text = {
            LazyColumn(state = rememberLazyListState((chosen - 2).coerceAtLeast(0))) {
                items(editions) { edition ->
                    val selected = edition.code == wikipedia.edition
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .selectable(selected, role = Role.RadioButton) { onChoose(edition.code) },
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        RadioButton(selected = selected, onClick = null)
                        Text(edition.name, style = MaterialTheme.typography.bodyLarge)
                    }
                }
            }
        },
        confirmButton = { TextButton(shape = Sizes.controlShape, onClick = onDismiss) { Text(tr("common-cancel")) } },
    )
}
