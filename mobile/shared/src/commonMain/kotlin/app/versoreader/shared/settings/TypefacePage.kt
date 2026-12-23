package app.versoreader.shared.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.VersoHeader
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.rememberBookFontFamily
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr

internal const val DEFAULT_TYPEFACE = "Literata"

/** The saved font that makes the reader use the book's own fonts; matches the engine's constant. */
internal const val PUBLISHER_FONT = "Publisher font"

/**
 * The face the engine lays out with when the saved font is Publisher font and
 * the book has none of its own: the core sends this face with the publisher
 * flag, and it is the bundled default. The saved setting stays Publisher font.
 */
internal const val PUBLISHER_FALLBACK_TYPEFACE = "Literata"

internal fun typefaceName(name: String): String = name.ifBlank { DEFAULT_TYPEFACE }

/**
 * The font the reader really uses for [font] on a book that has its own fonts
 * or doesn't: a saved Publisher font falls back to the engine's face.
 */
internal fun effectiveTypeface(
    font: String,
    publisherFonts: Boolean,
    defaultFont: String? = null,
): String {
    val saved = font.ifBlank { defaultFont ?: DEFAULT_TYPEFACE }
    return if (saved == PUBLISHER_FONT && !publisherFonts) PUBLISHER_FALLBACK_TYPEFACE else saved
}

/** Registered fonts plus the font in use, sorted by name; the current font always stays listed. */
internal fun typefaceChoices(fonts: List<BookFont>, current: String): List<BookFont> {
    val byName = LinkedHashMap<String, BookFont>()
    for (font in fonts) {
        if (font.name.isNotBlank()) byName.putIfAbsent(font.name, font)
    }
    val active = typefaceName(current)
    byName.putIfAbsent(active, BookFont(active))
    return byName.values.sortedBy { it.name }
}

/**
 * Whether the page offers Publisher font: only while the open book carries
 * fonts of its own, and only while it matches the search.
 */
internal fun publisherTypefaceOffered(publisherFonts: Boolean, query: String, label: String): Boolean =
    publisherFonts && filterTypefaces(listOf(BookFont(label)), query).isNotEmpty()

/** Fonts whose words start every search token; blank queries show every font. */
internal fun filterTypefaces(choices: List<BookFont>, query: String): List<BookFont> {
    val tokens = searchTokens(query)
    if (tokens.isEmpty()) return choices
    return choices.filter { font ->
        val words = searchWords(font.name)
        tokens.all { token -> words.any { it.startsWith(token) } }
    }
}

/**
 * The shared typeface chooser: search over fonts, each name drawn in its own
 * face where possible. Publisher font is offered only while the open book
 * carries fonts of its own; a saved Publisher font on a book without them
 * keeps the setting and shows the face the reader really uses.
 */
@Composable
fun TypefacePage(
    fonts: List<BookFont>,
    selected: String,
    onSelect: (String) -> Unit,
    onBack: () -> Unit,
    publisherFonts: Boolean = false,
) {
    val saved = typefaceName(selected)
    val active = effectiveTypeface(selected, publisherFonts)
    var query by rememberSaveable { mutableStateOf("") }
    val choices = remember(fonts, saved, active) {
        typefaceChoices(fonts, if (saved == PUBLISHER_FONT) PUBLISHER_FALLBACK_TYPEFACE else active)
    }
    val shown = remember(choices, query) { filterTypefaces(choices, query) }
    val publisherLabel = tr("reader-settings-publisher-font")
    val showPublisher = publisherTypefaceOffered(publisherFonts, query, publisherLabel)
    val listState = rememberLazyListState()
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(query) { listState.scrollToItem(0) }

    BoxWithConstraints(
        modifier = Modifier.fillMaxSize().safeDrawingPadding().imePadding(),
        contentAlignment = Alignment.TopCenter,
    ) {
        val gutter = Layout.gutter(maxWidth.coerceAtMost(640.dp))
        Column(Modifier.widthIn(max = 640.dp).fillMaxSize()) {
            VersoHeader(tr("reader-settings-font"), tr("library-back"), onBack)
            TypefaceSearchField(
                query = query,
                onQueryChange = { query = it.take(SEARCH_QUERY_MAX) },
                onClear = { query = "" },
                onSearchAction = { keyboard?.hide() },
                modifier = Modifier.padding(start = gutter, end = gutter, bottom = 8.dp),
            )
            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxWidth().weight(1f).selectableGroup(),
                contentPadding = PaddingValues(start = gutter, end = gutter, bottom = 24.dp),
            ) {
                if (shown.isEmpty() && !showPublisher) {
                    item(key = "empty") {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(vertical = 26.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            Text(
                                text = tr(
                                    "reader-settings-font-empty",
                                    mapOf("query" to isolateBidi(query.trim())),
                                ),
                                style = MaterialTheme.typography.bodyMedium,
                                textAlign = TextAlign.Center,
                            )
                            Spacer(Modifier.height(4.dp))
                            Text(
                                text = tr("settings-search-try"),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                textAlign = TextAlign.Center,
                            )
                        }
                    }
                } else {
                    if (showPublisher) {
                        item(key = "publisher") {
                            TypefaceRow(
                                name = publisherLabel,
                                family = null,
                                selected = saved == PUBLISHER_FONT,
                                onSelect = { onSelect(PUBLISHER_FONT) },
                            )
                            if (shown.isNotEmpty()) {
                                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            }
                        }
                    }
                    itemsIndexed(shown, key = { _, font -> font.name }) { index, font ->
                        TypefaceRow(
                            name = font.name,
                            family = rememberBookFontFamily(font),
                            selected = font.name == active,
                            onSelect = { onSelect(font.name) },
                        )
                        if (index != shown.lastIndex) {
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TypefaceRow(
    name: String,
    family: FontFamily?,
    selected: Boolean,
    onSelect: () -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.rowHeight(false))
            .selectable(selected, role = Role.RadioButton, onClick = onSelect)
            .padding(vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(Layout.gap),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = name,
            style = MaterialTheme.typography.bodyLarge,
            fontFamily = family,
            modifier = Modifier.weight(1f),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        if (selected) {
            Icon(VersoIcons.Check, null, tint = MaterialTheme.colorScheme.primary)
        }
    }
}

@Suppress("DEPRECATION")
@Composable
private fun TypefaceSearchField(
    query: String,
    onQueryChange: (String) -> Unit,
    onClear: () -> Unit,
    onSearchAction: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    var focused by remember { mutableStateOf(false) }
    Surface(
        modifier = modifier.fillMaxWidth().heightIn(min = Layout.touchTarget).drawBehind {
            if (focused) {
                drawRoundRect(
                    color = colors.primary,
                    topLeft = Offset(-3.dp.toPx(), -3.dp.toPx()),
                    size = Size(size.width + 6.dp.toPx(), size.height + 6.dp.toPx()),
                    cornerRadius = CornerRadius(26.dp.toPx()),
                    style = Stroke(width = 2.dp.toPx()),
                )
            }
        },
        shape = Layout.pill,
        color = colors.primaryContainer,
    ) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = Layout.touchTarget).padding(start = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(VersoIcons.Search, null, tint = colors.primary)
            Spacer(Modifier.width(8.dp))
            BasicTextField(
                value = query,
                onValueChange = onQueryChange,
                modifier = Modifier.weight(1f).heightIn(min = Layout.touchTarget)
                    .onFocusChanged { focused = it.isFocused },
                singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(
                    fontWeight = FontWeight.Medium,
                    color = colors.onSurface,
                ),
                cursorBrush = SolidColor(colors.primary),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onSearchAction() }),
                decorationBox = { innerTextField ->
                    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterStart) {
                        if (query.isEmpty()) {
                            Text(
                                tr("reader-settings-font-search"),
                                style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.Medium),
                                color = colors.onSurfaceVariant,
                            )
                        }
                        innerTextField()
                    }
                },
            )
            if (query.isNotEmpty()) {
                IconButton(onClick = onClear, modifier = Modifier.size(Layout.touchTarget)) {
                    Icon(
                        VersoIcons.Close,
                        contentDescription = tr("settings-search-clear"),
                        tint = colors.primary,
                    )
                }
            } else {
                Spacer(Modifier.width(14.dp))
            }
        }
    }
}
