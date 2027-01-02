package app.versoreader.shared.settings

import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.AppLanguageState
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.design.AccessibilityAnnouncement
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.PressSurface
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoSection
import app.versoreader.shared.design.VersoToggle
import app.versoreader.shared.design.controlTarget
import app.versoreader.shared.design.versoControlFill
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr

/** The search field on the Settings root; tapping it opens Search focused. */
@Composable
internal fun SettingsSearchOpener(modifier: Modifier = Modifier, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    PressSurface(
        onClick = onClick,
        modifier = modifier.fillMaxWidth().heightIn(min = Layout.controlHeight).semantics { role = Role.Button },
        shape = Layout.controlShape,
        color = colors.primaryContainer,
    ) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = Space.m, vertical = Space.s),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s),
        ) {
            Icon(VersoIcons.Search, null, tint = colors.primary)
            Text(
                tr("settings-search"),
                style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.Medium),
                color = colors.onSurfaceVariant,
            )
        }
    }
}

/**
 * A search field's fill, drawn like any control's: [Layout.controlHeight] high in its touch area,
 * with a ring around it while it has focus.
 */
internal fun Modifier.searchFieldFill(fill: Color, ring: Color, focused: Boolean): Modifier =
    versoControlFill(fill).drawBehind {
        if (!focused) return@drawBehind
        val gap = 3.dp.toPx()
        val inset = Layout.controlInset.toPx()
        drawRoundRect(
            color = ring,
            topLeft = Offset(-gap, inset - gap),
            size = Size(size.width + 2 * gap, size.height - 2 * inset + 2 * gap),
            cornerRadius = CornerRadius(Layout.controlCorner.toPx() + gap),
            style = Stroke(width = 2.dp.toPx()),
        )
    }

/** Settings search over the current settings, with its query and saved scroll. */
@Composable
internal fun SettingsSearchScreen(
    query: String,
    focusToken: Long,
    settings: PhoneSettings?,
    fonts: List<BookFont>,
    origin: SettingsOrigin,
    actions: SettingsActions,
    language: AppLanguageState = AppLanguageState(),
    version: String = "",
    discovery: DiscoverySettings = DiscoverySettings(),
    limits: TextSettingsLimits? = null,
    goal: StatsGoal? = null,
    sync: SyncPageData = SyncPageData(),
    storyteller: StorytellerPageData = StorytellerPageData(),
) {
    val strings = LocalStrings.current
    val entries = remember(strings, settings, fonts, origin, language, version, discovery, limits, goal, sync, storyteller) {
        settingsSearchEntries(strings, settings, fonts, origin, language, version, discovery, limits, goal, sync, storyteller)
    }
    val results = remember(entries, query) { searchSettings(entries, query) }
    val popular = remember(entries) { popularSettings(entries) }
    val tokens = remember(query) { searchTokens(query) }
    val typed = query.isNotBlank()
    val listState = rememberLazyListState()
    val focusRequester = remember { FocusRequester() }
    var handledFocus by rememberSaveable { mutableStateOf(0L) }
    var lastQuery by rememberSaveable { mutableStateOf(query) }
    val keyboard = LocalSoftwareKeyboardController.current

    LaunchedEffect(focusToken) {
        if (focusToken > 0L && focusToken != handledFocus) {
            handledFocus = focusToken
            focusRequester.requestFocus()
            keyboard?.show()
        }
    }
    LaunchedEffect(query) {
        if (query != lastQuery) {
            lastQuery = query
            listState.scrollToItem(0)
        }
    }
    val live = if (typed) tr("settings-search-results", results.size.toLong()) else ""
    AccessibilityAnnouncement(live.takeIf { it.isNotEmpty() })

    BoxWithConstraints(
        modifier = Modifier.fillMaxSize().safeDrawingPadding().imePadding(),
        contentAlignment = Alignment.TopCenter,
    ) {
        val gutter = Layout.gutter(maxWidth.coerceAtMost(640.dp))
        Column(Modifier.widthIn(max = 640.dp).fillMaxSize()) {
            SearchTopBar(
                query = query,
                focusToken = focusToken,
                gutter = gutter,
                focusRequester = focusRequester,
                onQueryChange = actions.onSearchChange,
                onClear = actions.onSearchClear,
                onBack = actions.onBack,
                onSearchAction = { keyboard?.hide() },
            )
            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxWidth().weight(1f),
                contentPadding = PaddingValues(start = gutter, end = gutter, bottom = Space.xl),
            ) {
                if (!typed) {
                    item(key = "popular-heading") { VersoSection(tr("settings-search-often")) }
                    itemsIndexed(popular, key = { _, entry -> entry.key }) { index, entry ->
                        Column {
                            SearchResultRow(entry, tokens, actions)
                            if (index != popular.lastIndex) {
                                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            }
                        }
                    }
                } else if (results.isEmpty()) {
                    item(key = "empty") { SearchEmptyState(query.trim()) }
                } else {
                    itemsIndexed(results, key = { _, entry -> entry.key }) { index, entry ->
                        Column {
                            SearchResultRow(entry, tokens, actions)
                            if (index != results.lastIndex) {
                                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Suppress("DEPRECATION")
@Composable
private fun SearchTopBar(
    query: String,
    focusToken: Long,
    gutter: Dp,
    focusRequester: FocusRequester,
    onQueryChange: (String) -> Unit,
    onClear: () -> Unit,
    onBack: () -> Unit,
    onSearchAction: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    var focused by remember { mutableStateOf(false) }
    // The field keeps its own text: waiting for the model's flow can drop fast typing.
    // Opening and clearing a search send a new token.
    var text by remember(focusToken) { mutableStateOf(query) }
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = 60.dp)
            .padding(start = (gutter - 10.dp).coerceAtLeast(0.dp), end = gutter),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Layout.unit),
    ) {
        IconButton(onClick = onBack, modifier = controlTarget) {
            Icon(VersoIcons.Back, contentDescription = tr("library-back"))
        }
        Box(Modifier.weight(1f).searchFieldFill(colors.primaryContainer, colors.primary, focused)) {
            Row(
                Modifier.fillMaxWidth().heightIn(min = Layout.touchTarget).padding(start = Space.m),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(VersoIcons.Search, null, tint = colors.primary)
                Spacer(Modifier.width(Space.s))
                BasicTextField(
                    value = text,
                    onValueChange = {
                        text = it.take(SEARCH_QUERY_MAX)
                        onQueryChange(text)
                    },
                    modifier = Modifier.weight(1f).heightIn(min = Layout.touchTarget)
                        .focusRequester(focusRequester)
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
                        Box(
                                Modifier.fillMaxWidth().padding(vertical = Layout.controlInset),
                                contentAlignment = Alignment.CenterStart,
                            ) {
                            if (text.isEmpty()) {
                                Text(
                                    tr("settings-search"),
                                    style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.Medium),
                                    color = colors.onSurfaceVariant,
                                )
                            }
                            innerTextField()
                        }
                    },
                )
                if (text.isNotEmpty()) {
                    IconButton(onClick = onClear, modifier = Modifier.size(Layout.touchTarget)) {
                        Icon(VersoIcons.Close, contentDescription = tr("settings-search-clear"), tint = colors.primary)
                    }
                } else {
                    Spacer(Modifier.width(Space.m))
                }
            }
        }
    }
}

@Composable
private fun SearchResultRow(entry: SettingsSearchEntry, tokens: List<String>, actions: SettingsActions) {
    val primary = MaterialTheme.colorScheme.primary
    val title = remember(entry.name, tokens, primary) {
        buildAnnotatedString {
            for (part in searchHighlight(entry.name, tokens)) {
                if (part.matched) {
                    withStyle(SpanStyle(color = primary)) { append(part.text) }
                } else {
                    append(part.text)
                }
            }
        }
    }
    val hint = entry.subtitle.ifBlank { null }
    val icon = entry.icon?.vector()
    if (entry.toggle) {
        VersoToggle(
            title = title,
            checked = entry.checked,
            hint = hint,
            icon = icon,
            enabled = entry.enabled,
            onChange = { actions.onToggle(entry.rowId, it) },
        )
    } else {
        VersoRow(
            title = title,
            hint = hint,
            icon = icon,
            onClick = { actions.onOpenResult(entry) },
        )
    }
}

@Composable
private fun SearchEmptyState(query: String) {
    Column(
        modifier = Modifier.fillMaxWidth().padding(vertical = Space.xl),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = tr("settings-search-empty", mapOf("query" to isolateBidi(query))),
            style = MaterialTheme.typography.bodyMedium,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(Space.xs))
        Text(
            text = tr("settings-search-try"),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
    }
}
