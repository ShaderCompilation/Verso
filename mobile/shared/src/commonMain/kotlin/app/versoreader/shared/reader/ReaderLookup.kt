package app.versoreader.shared.reader

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.SHORT_MS
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.core.DictionaryLanguage
import app.versoreader.shared.core.LookupBlock
import app.versoreader.shared.core.LookupBlockKind
import app.versoreader.shared.core.LookupDictionary
import app.versoreader.shared.core.LookupError
import app.versoreader.shared.core.LookupGroup
import app.versoreader.shared.core.LookupResult
import app.versoreader.shared.core.LookupSet
import app.versoreader.shared.core.LookupState
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.VersoFilterChip
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.motionMillis
import app.versoreader.shared.design.readingFont
import app.versoreader.shared.dictionaries.BookGroupDialog
import app.versoreader.shared.dictionaries.BookGroupOption
import app.versoreader.shared.dictionaries.groupName
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.ui.VersoIcons
import app.versoreader.shared.design.VersoIcons as DesignIcons

/** One entry of the card's history: the text looked up, the dictionary picked for it and its answer. */
data class LookupVisit(
    val query: String,
    /** The dictionary the user picked; null shows the first that has the word. */
    val dictionaryId: String? = null,
    /** The latest answer; null while the first one is on its way. */
    val result: LookupResult? = null,
) {
    /**
     * Whether [next] replaces the answer. A definition shown before stays until
     * the new answer is complete, and a picked dictionary that has the word is
     * waited for instead of showing the first dictionary's entry again.
     */
    fun accepts(next: LookupResult): Boolean {
        if (result?.state == LookupState.Found && !next.complete) return false
        val picked = dictionaryId ?: return true
        return next.state != LookupState.Found || next.dictionary?.id == picked ||
            next.matches.none { it.dictionaryId == picked }
    }
}

/**
 * The definition card over the page. [visits] starts with the held word;
 * following an entry or typing another word adds to it and never changes the
 * selection, which Highlight and Note act on.
 */
data class ReaderLookupUi(
    val visits: List<LookupVisit>,
    val tab: LookupTool = LookupTool.Dictionary,
    /** The word is being typed over on the card. */
    val editing: Boolean = false,
    /** What is typed in the shown tab's field and not looked up yet. */
    val draft: String? = null,
    val carry: LookupCarry = LookupCarry(entered = visits.first().query),
    /** The card has its full height, which shows the full entry. */
    val full: Boolean = false,
    /** The group chosen for this book; null while its language decides. */
    val groupId: String? = null,
    /** The text selected when the card opened, kept because a new layout drops the selection. */
    val selectedText: String = visits.first().query,
) {
    val current: LookupVisit get() = visits.last()

    /**
     * What the card opened on: the held word, or once the answer is in, the text
     * that matched around it (*gave up* for a held *gave*).
     */
    val opening: String get() = visits.first().let { matchedQuery(it.query, it.result) }

    /**
     * The text shown now, which every tool on the card starts from: [opening]
     * on the first visit, later what was typed or followed. A lookup is still
     * asked with the visit's own query.
     */
    val query: String get() = if (visits.size == 1) opening else current.query
    val result: LookupResult? get() = current.result

    /** Whether the card moved on from what it opened on. */
    val changed: Boolean get() = visits.size > 1 && current.query != opening

    /** With [text] looked up next; blank text and the word already shown only close the field. */
    fun visit(text: String): ReaderLookupUi {
        val next = lookupQuery(text)
        if (next.isEmpty() || next.equals(query, ignoreCase = true)) return copy(editing = false, draft = null)
        val kept = if (visits.size < MAX_LOOKUP_VISITS) visits else visits.take(1) + visits.drop(2)
        return copy(visits = kept + LookupVisit(next), editing = false, draft = null)
    }

    fun restored(): ReaderLookupUi = copy(visits = visits.take(1), editing = false, draft = null)

    /**
     * One Back: to the entry before, to the normal height;
     * null closes the card. Another tab goes through its own history first.
     */
    fun back(): ReaderLookupUi? = when {
        // The system's Back closed the keyboard, so an open field doesn't take one of its own.
        tab == LookupTool.Dictionary && visits.size > 1 ->
            copy(visits = visits.dropLast(1), editing = false, draft = null)
        full -> copy(full = false)
        else -> null
    }

    fun updateCurrent(change: (LookupVisit) -> LookupVisit): ReaderLookupUi =
        copy(visits = visits.dropLast(1) + change(current))
}

/** Each visit keeps its definition, so the history is bounded; the selected text always stays. */
internal const val MAX_LOOKUP_VISITS = 30

internal fun lookupQuery(text: String): String =
    text.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")

/** The text the shown dictionary matched, which can be a phrase around [query]; [query] until then. */
private fun matchedQuery(query: String, result: LookupResult?): String {
    val shown = result?.dictionary?.id ?: return query
    return result.matches.firstOrNull { it.dictionaryId == shown }?.query?.ifBlank { null } ?: query
}

/** The entry's headword, and the text looked up when it is another form: "go" for "went". */
internal fun lookupTitle(query: String, result: LookupResult?): Pair<String, String?> {
    val dictionary = result?.dictionary ?: return query to null
    val asked = matchedQuery(query, result)
    val word = dictionary.entries.firstOrNull()?.headword.orEmpty()
    if (word.isBlank() || dictionary.baseForms?.parts == true) return asked to null
    return word to asked.takeUnless { it.equals(word, ignoreCase = true) }
}

/** What the card and its online tools ask of the reader. */
class LookupActions(
    val onDictionary: (String) -> Unit,
    val onLookup: (String) -> Unit,
    val onEdit: (Boolean) -> Unit,
    /** The text in the shown tab's field, before it is looked up. */
    val onDraft: (String) -> Unit,
    val onRestore: () -> Unit,
    val onBack: () -> Unit,
    val onFull: (Boolean) -> Unit,
    val onGroup: (String?) -> Unit,
    val onOpenDictionaries: () -> Unit,
    /** Opens them on the downloads for one language. */
    val onGetDictionaries: (DictionaryLanguage) -> Unit,
    val onClose: () -> Unit,
    val onTab: (LookupTool) -> Unit,
    val wikipedia: WikipediaActions,
    val translation: TranslationActions,
)

/** What the card shows, kept while it slides away after the reader's state dropped it. */
private data class HeldLookup(
    val lookup: ReaderLookupUi,
    val annotations: ReaderAnnotationUi,
    val wikipedia: WikipediaUi?,
    val translation: TranslationUi?,
)

/** Counts the times the card was opened, so each gets a card of its own. */
private class LookupOpenings(var open: Boolean) {
    var count = 0
}

/** Slides the card in when a lookup opens and out when it closes; a new one comes up from wherever the last one got to. */
@Composable
internal fun ReaderLookupHost(
    lookup: ReaderLookupUi?,
    annotations: ReaderAnnotationUi,
    viewport: ReaderViewport,
    large: Boolean,
    lookupActions: LookupActions,
    actions: ReaderActions,
    wikipedia: WikipediaUi?,
    translation: TranslationUi?,
) {
    val open = lookup != null
    val reducedMotion = LocalReducedMotion.current
    // One that is open already, as after a rotation, doesn't slide in again.
    val slide = remember { LookupSlide(open) }
    val openings = remember { LookupOpenings(open) }
    if (open && !openings.open) openings.count++
    openings.open = open
    var held by remember { mutableStateOf<HeldLookup?>(null) }
    if (lookup != null) held = HeldLookup(lookup, annotations, wikipedia, translation)
    val focus = LocalFocusManager.current
    var focused by remember { mutableStateOf(false) }
    LaunchedEffect(open) {
        if (open) {
            slide.enter(motionMillis(reducedMotion, STANDARD_MS))
        } else {
            // The keyboard goes with the card, unless what opened next has it.
            if (focused) focus.clearFocus()
            slide.exit(motionMillis(reducedMotion, SHORT_MS))
            held = null
        }
    }
    val shown = held ?: return
    key(openings.count) {
        Box(Modifier.onFocusChanged { focused = it.hasFocus }.drawnOnly(!open)) {
            ReaderLookupCard(
                lookup = shown.lookup,
                annotations = shown.annotations,
                viewport = viewport,
                large = large,
                slide = slide,
                lookupActions = lookupActions,
                actions = actions,
                wikipedia = shown.wikipedia,
                translation = shown.translation,
            )
        }
    }
}

/** The tabs beside the selection, with the actions on the selected text under them. */
@Composable
private fun ReaderLookupCard(
    lookup: ReaderLookupUi,
    annotations: ReaderAnnotationUi,
    viewport: ReaderViewport,
    large: Boolean,
    slide: LookupSlide,
    lookupActions: LookupActions,
    actions: ReaderActions,
    wikipedia: WikipediaUi?,
    translation: TranslationUi?,
) {
    val density = LocalDensity.current
    val height = viewport.top + viewport.screen.height + viewport.bottom
    val limit = with(density) {
        lookupLimit(height, minHeight = (300 * density.fontScale.coerceIn(1f, 1.5f)).dp.roundToPx())
    }
    // Kept here, so a tab returned to is where it was left.
    val definition = lookupListState(lookup)
    val pages = remember { HashMap<Long, LazyListState>() }
    val translated = rememberLazyListState()
    val onAdjust = actions.onSelectionAdjustMenu.takeIf { annotations.selection != null }
    LookupSurface(
        limit = limit,
        slide = slide,
        viewport = viewport,
        title = tr(lookup.tab.label),
        full = lookup.full,
        keepsHeight = wikipedia != null || translation != null,
        onFull = lookupActions.onFull,
        onClose = lookupActions.onClose,
        top = { LookupTabs(lookup.tab, lookupActions.onTab, lookupActions) },
        body = {
            when (lookup.tab) {
                LookupTool.Dictionary -> LookupDefinition(lookup, definition, large, lookupActions)
                LookupTool.Wikipedia -> if (wikipedia != null) {
                    ReaderWikipediaTab(
                        wikipedia,
                        pages,
                        large,
                        lookupActions.wikipedia,
                        editing = lookup.editing,
                        draft = lookup.draft,
                        full = lookup.full,
                        onEdit = lookupActions.onEdit,
                        onDraft = lookupActions.onDraft,
                        onAdjustSelection = onAdjust,
                    )
                }
                LookupTool.Translate -> if (translation != null) {
                    ReaderTranslationTab(translation, translated, large, lookupActions.translation, onAdjust)
                }
            }
        },
        bottom = { SelectionActions(annotations, actions) },
    )
}

/** The entry: its word, and at the full height every dictionary that has it, the book's group and Manage. */
@Composable
private fun LookupDefinition(lookup: ReaderLookupUi, list: LazyListState, large: Boolean, actions: LookupActions) {
    var choosingGroup by rememberSaveable { mutableStateOf(false) }
    val sets = lookup.result?.sets.orEmpty()
    val used = lookup.result?.group
    val style = definitionStyle(MaterialTheme.typography.bodyMedium, large)
    Column {
        if (lookup.editing) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                // An answer still on its way can turn the word into a phrase; what is being typed stays.
                val opened = rememberSaveable { lookup.draft ?: lookup.query }
                LookupField(opened, actions.onLookup, actions.onDraft, Modifier.weight(1f), focused = true)
                IconButton(onClick = { actions.onEdit(false) }) {
                    Icon(VersoIcons.Close, contentDescription = tr("common-cancel"))
                }
            }
        } else {
            LookupHeader(lookup, actions)
        }
        if (lookup.full) {
            if (lookup.visits.size > 1) {
                TextButton(onClick = actions.onBack, shape = Sizes.controlShape) {
                    Icon(DesignIcons.Back, contentDescription = null, modifier = Modifier.size(18.dp))
                    Text(tr("lookup-previous"), Modifier.padding(start = 8.dp))
                }
            }
            LookupDictionaries(lookup, actions.onDictionary)
        }
        LazyColumn(
            state = list,
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f, fill = false)
                .padding(vertical = 4.dp)
                .semantics { liveRegion = LiveRegionMode.Polite },
        ) {
            lookupItems(
                lookup,
                style,
                actions.onLookup,
                // At the full height the row below opens them.
                actions.onOpenDictionaries.takeUnless { lookup.full },
                actions.onGetDictionaries,
            )
            if (lookup.full) {
                // With only the main list there is nothing to choose.
                if (sets.size > 1) {
                    item(key = "group") {
                        VersoRow(
                            title = tr("dictionaries-book-group"),
                            hint = bookGroupHint(lookup.groupId, sets, used),
                        ) { choosingGroup = true }
                    }
                }
                item(key = "manage") {
                    VersoRow(
                        title = tr("lookup-manage-dictionaries"),
                        icon = DesignIcons.Settings,
                        onClick = actions.onOpenDictionaries,
                    )
                }
            }
        }
    }
    if (choosingGroup) {
        BookGroupDialog(
            groups = sets.map { BookGroupOption(it.id, groupName(it.id, it.name)) },
            automaticHint = if (lookup.groupId == null) usedGroup(sets, used).orEmpty() else "",
            chosen = lookup.groupId,
            onChoose = {
                choosingGroup = false
                actions.onGroup(it)
            },
            onDismiss = { choosingGroup = false },
        )
    }
}

/** The group [used] names, with the language that led to it unless the name already says it. */
@Composable
private fun usedGroup(sets: List<LookupSet>, used: LookupGroup?): String? {
    val set = sets.firstOrNull { it.id == used?.setId } ?: return null
    val name = isolateBidi(groupName(set.id, set.name))
    val language = used?.language?.name?.takeUnless { it.equals(set.name, ignoreCase = true) } ?: return name
    return tr("dictionaries-group-with-language", mapOf("group" to name, "language" to language))
}

/**
 * The book's group choice: the one picked by hand, and the other one a word in
 * another script searched instead, or Automatic and what it searched.
 */
@Composable
private fun bookGroupHint(chosenId: String?, sets: List<LookupSet>, used: LookupGroup?): String {
    val chosen = sets.firstOrNull { it.id == chosenId }
    val searched = usedGroup(sets, used)
    if (chosen == null) {
        return searched?.let { tr("dictionaries-group-automatic-used", mapOf("group" to it)) }
            ?: tr("dictionaries-group-automatic")
    }
    val name = groupName(chosen.id, chosen.name)
    if (searched == null || used?.setId == chosen.id) return name
    return tr("dictionaries-group-this-word", mapOf("group" to isolateBidi(name), "used" to searched))
}

/** A chip for each dictionary that has the word. */
@Composable
private fun LookupDictionaries(lookup: ReaderLookupUi, onDictionary: (String) -> Unit) {
    val matches = lookup.result?.matches.orEmpty()
    if (matches.size < 2) return
    val shown = lookup.result?.dictionary?.id ?: lookup.current.dictionaryId
    Row(
        modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        matches.forEach { match ->
            val selected = match.dictionaryId == shown
            val reveal = remember { BringIntoViewRequester() }
            LaunchedEffect(selected) { if (selected) reveal.bringIntoView() }
            VersoFilterChip(
                label = match.dictionaryName,
                selected = selected,
                modifier = Modifier.bringIntoViewRequester(reveal),
            ) { onDictionary(match.dictionaryId) }
        }
    }
}

/** What can be done with the text selected on the page, under every tab. */
@Composable
private fun SelectionActions(annotations: ReaderAnnotationUi, actions: ReaderActions) {
    HorizontalDivider(Modifier.padding(top = Space.xs), color = MaterialTheme.colorScheme.outlineVariant)
    SelectionActionRow(
        first = SelectionAction(
            label = tr("reader-selection-select-more"),
            icon = DesignIcons.TextSelect,
            enabled = annotations.selection != null,
            onClick = actions.onSelectionAdjustMenu,
        ),
        canSave = annotations.selection?.canSave == true,
        onHighlight = actions.onLookupHighlight,
        onHighlightHold = actions.onSelectionHighlightHold,
        onNote = actions.onLookupNote,
        onCopy = actions.onSelectionCopy,
        onSearch = actions.onSelectionSearch,
        onShare = actions.onSelectionShare,
        modifier = Modifier.fillMaxWidth().padding(top = Space.xs),
    )
}

/** The word, which opens for typing, the way back to the selected text, and how many dictionaries have it. */
@Composable
private fun LookupHeader(lookup: ReaderLookupUi, actions: LookupActions) {
    val (word, asked) = lookupTitle(lookup.query, lookup.result)
    val label = tr("lookup-edit", mapOf("query" to isolateBidi(lookup.query)))
    Row(verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
            Row(
                modifier = Modifier
                    .weight(1f, fill = false)
                    .heightIn(min = 48.dp)
                    .clip(Sizes.itemShape)
                    .clickable(onClickLabel = label, role = Role.Button) { actions.onEdit(true) },
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = if (asked == null) word else isolateBidi(word) + " · " + isolateBidi(asked),
                    style = MaterialTheme.typography.titleLarge.copy(
                        fontFamily = readingFont(),
                        fontWeight = FontWeight.SemiBold,
                        // Tracking breaks up joined scripts such as Arabic.
                        letterSpacing = 0.sp,
                        textDirection = TextDirection.Content,
                    ),
                    maxLines = if (lookup.full) 4 else 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                Icon(
                    DesignIcons.Pencil,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(16.dp),
                )
            }
            if (lookup.changed) {
                IconButton(onClick = actions.onRestore) {
                    Icon(
                        DesignIcons.Undo,
                        contentDescription = tr("lookup-restore"),
                        tint = MaterialTheme.colorScheme.primary,
                    )
                }
            }
        }
        val matches = lookup.result?.matches?.size ?: 0
        // Large text needs the room for the word; a drag does the same.
        if (matches > 1 && !lookup.full && LocalDensity.current.fontScale <= 1.3f) {
            TextButton(onClick = { actions.onFull(true) }, shape = Sizes.controlShape) { Text(tr("lookup-details-count", matches.toLong())) }
        }
    }
}

/** Typing another word to look up; the text selected on the page doesn't change. */
@Composable
internal fun LookupField(
    query: String,
    onLookup: (String) -> Unit,
    onDraft: (String) -> Unit,
    modifier: Modifier = Modifier,
    focused: Boolean = false,
    label: String = tr("lookup-search"),
) {
    var text by rememberSaveable(query, stateSaver = TextFieldValue.Saver) {
        mutableStateOf(TextFieldValue(query, TextRange(if (focused) 0 else query.length, query.length)))
    }
    val focus = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    // The keyboard would cover the answer.
    val submit = {
        focusManager.clearFocus()
        onLookup(text.text)
    }
    OutlinedTextField(
        value = text,
        onValueChange = {
            text = it
            onDraft(it.text)
        },
        modifier = modifier.focusRequester(focus).semantics { contentDescription = label },
        singleLine = true,
        shape = MaterialTheme.shapes.medium,
        textStyle = MaterialTheme.typography.bodyLarge.copy(textDirection = TextDirection.Content),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { submit() }),
        trailingIcon = {
            IconButton(onClick = submit, enabled = text.text.isNotBlank()) {
                Icon(VersoIcons.Search, contentDescription = label)
            }
        },
    )
    if (focused) LaunchedEffect(focus) { focus.requestFocus() }
}

/** A fresh scroll position for each entry shown. */
@Composable
internal fun lookupListState(lookup: ReaderLookupUi): LazyListState =
    remember(lookup.visits.size, lookup.current.query, lookup.result?.dictionary?.id) { LazyListState() }

/** Definitions follow their own text's direction, whatever the interface's is. */
internal fun definitionStyle(base: TextStyle, large: Boolean): TextStyle = base.copy(
    fontSize = if (large) base.fontSize * LARGE_DEFINITION else base.fontSize,
    lineHeight = if (large) base.lineHeight * LARGE_DEFINITION else base.lineHeight,
    letterSpacing = 0.sp,
    textDirection = TextDirection.Content,
)

private const val LARGE_DEFINITION = 1.33f

/** The answer for the entry shown, or what stands in the way of one. */
internal fun LazyListScope.lookupItems(
    lookup: ReaderLookupUi,
    style: TextStyle,
    onLookup: (String) -> Unit,
    onOpenDictionaries: (() -> Unit)?,
    onGetDictionaries: (DictionaryLanguage) -> Unit,
) {
    val result = lookup.result
    if (result == null) {
        item { LookupProgress(tr("lookup-searching")) }
        return
    }
    when (result.state) {
        LookupState.Found -> result.dictionary?.let {
            lookupDefinitionItems(it, lookupTitle(lookup.query, result).first, style, onLookup)
        }
        LookupState.Searching -> item { LookupProgress(tr("lookup-searching")) }
        LookupState.Indexing -> item {
            LookupProgress(
                result.preparing?.let { tr("lookup-preparing", mapOf("name" to isolateBidi(it.dictionaryName))) }
                    ?: tr("lookup-searching"),
            )
        }
        LookupState.NotFound, LookupState.NoDictionaries, LookupState.Disabled -> item {
            LookupMiss(result, onOpenDictionaries, onGetDictionaries)
        }
        LookupState.Error -> item {
            LookupMessage(
                when (result.error) {
                    is LookupError.QueryTooLong -> tr("lookup-error-too-long")
                    else -> tr("lookup-error-read")
                },
            )
        }
    }
}

@Composable
private fun LookupProgress(text: String) {
    Row(
        modifier = Modifier.padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
        Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Why there is no definition, with the way to the dictionary that may have one. */
@Composable
private fun LookupMiss(
    result: LookupResult,
    onOpenDictionaries: (() -> Unit)?,
    onGetDictionaries: (DictionaryLanguage) -> Unit,
) {
    val missing = result.missingLanguage
    val language = mapOf("language" to missing?.name.orEmpty())
    Column {
        LookupMessage(
            when {
                // Turned off isn't missing: one of them may be for this language.
                result.state == LookupState.Disabled -> tr("lookup-disabled")
                missing != null -> tr("lookup-no-language-dictionary", language)
                result.state == LookupState.NoDictionaries -> tr("lookup-missing")
                else -> tr("lookup-not-found", mapOf("query" to isolateBidi(result.query)))
            },
        )
        if (missing != null) {
            TextButton(onClick = { onGetDictionaries(missing) }, shape = Sizes.controlShape) {
                Text(tr("lookup-get-language-dictionary", language))
            }
        } else if (onOpenDictionaries != null) {
            val label =
                if (result.state == LookupState.NoDictionaries) "lookup-download-dictionary"
                else "lookup-manage-dictionaries"
            TextButton(onClick = onOpenDictionaries, shape = Sizes.controlShape) { Text(tr(label)) }
        }
    }
}

@Composable
private fun LookupMessage(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(vertical = 8.dp),
    )
}

/** One lazy item per block, so only the blocks on screen are composed. */
private fun LazyListScope.lookupDefinitionItems(
    dictionary: LookupDictionary,
    title: String,
    style: TextStyle,
    onLookup: (String) -> Unit,
) {
    val forms = dictionary.baseForms
    if (forms != null) {
        item {
            val id = if (forms.parts) "lookup-parts-of" else "lookup-base-form-of"
            Text(
                text = tr(id, mapOf("query" to isolateBidi(forms.query))),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(bottom = 4.dp),
            )
        }
    }
    dictionary.entries.forEachIndexed { index, entry ->
        if (index > 0) item { HorizontalDivider(modifier = Modifier.padding(vertical = 10.dp)) }
        // The title already names the first entry.
        if (entry.headword.isNotBlank() && (index > 0 || entry.headword != title)) {
            item {
                Text(
                    text = entry.headword,
                    style = MaterialTheme.typography.titleMedium.copy(textDirection = TextDirection.Content),
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(bottom = 4.dp),
                )
            }
        }
        items(entry.blocks) { block -> LookupBlockView(block, style, onLookup) }
    }
    item {
        Text(
            text = dictionary.name,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 10.dp),
        )
    }
}

@Composable
private fun LookupBlockView(block: LookupBlock, style: TextStyle, onLookup: (String) -> Unit) {
    val indent = (block.depth.coerceIn(0, 6) * 12).dp
    when (block.kind) {
        LookupBlockKind.Gap -> Spacer(Modifier.height(8.dp))
        LookupBlockKind.Rule -> HorizontalDivider(modifier = Modifier.padding(vertical = 6.dp))
        LookupBlockKind.NoticeNoText -> LookupMessage(tr("lookup-entry-no-text"))
        LookupBlockKind.NoticeOmitted -> LookupMessage(tr("lookup-entries-omitted"))
        LookupBlockKind.Heading, LookupBlockKind.Text -> {
            val muted = MaterialTheme.colorScheme.onSurfaceVariant
            val link = MaterialTheme.colorScheme.primary
            val heading = block.kind == LookupBlockKind.Heading
            val text = remember(block, muted, link) { styledBlock(block, muted, link, onLookup) }
            Text(
                text = text,
                style = if (heading) style.copy(fontWeight = FontWeight.Bold) else style,
                modifier = Modifier.fillMaxWidth().padding(start = indent, bottom = 4.dp),
            )
        }
    }
}

/** The block's text with its spans; a link span looks its own text up. */
private fun styledBlock(
    block: LookupBlock,
    muted: Color,
    link: Color,
    onLookup: (String) -> Unit,
): AnnotatedString = buildAnnotatedString {
    val text = block.text
    val spans = block.spans
        .filter { it.start in 0 until it.end && it.end <= text.length }
        .sortedBy { it.start }
    var at = 0
    for (span in spans) {
        if (span.start < at) continue
        append(text.substring(at, span.start))
        val style = SpanStyle(
            fontWeight = if (span.bold) FontWeight.Bold else null,
            fontStyle = if (span.italic) FontStyle.Italic else null,
            color = if (span.muted) muted else Color.Unspecified,
            fontFamily = if (span.phonetic) FontFamily.SansSerif else null,
        )
        val piece = text.substring(span.start, span.end)
        if (span.link) {
            val action = LinkAnnotation.Clickable(
                tag = piece,
                styles = TextLinkStyles(style = style.merge(SpanStyle(color = link, textDecoration = TextDecoration.Underline))),
            ) { onLookup(piece) }
            withLink(action) { append(piece) }
        } else {
            pushStyle(style)
            append(piece)
            pop()
        }
        at = span.end
    }
    append(text.substring(at))
}
