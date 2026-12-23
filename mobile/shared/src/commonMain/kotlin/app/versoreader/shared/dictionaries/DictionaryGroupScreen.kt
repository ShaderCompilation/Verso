package app.versoreader.shared.dictionaries

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.DictionaryLanguage
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoActionChip
import app.versoreader.shared.design.VersoConfirmation
import app.versoreader.shared.design.VersoHeader
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.VersoSheet
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoSection
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr

/**
 * One group's editor, pushed over the management list: its dictionaries in
 * order, whether it follows the main list, and renaming or deleting it.
 */
@Composable
fun DictionaryGroupScreen(state: DictionariesUiState, actions: DictionariesActions) {
    val group = state.groups.firstOrNull { it.id == state.editingGroupId } ?: return
    var renaming by rememberSaveable { mutableStateOf(false) }
    var deleting by rememberSaveable { mutableStateOf(false) }
    var choosingLanguages by rememberSaveable { mutableStateOf(false) }
    Scaffold(
        contentWindowInsets = WindowInsets(0, 0, 0, 0),
    ) { padding ->
        BoxWithConstraints(Modifier.fillMaxSize().padding(padding).statusBarsPadding()) {
            val gutter = Layout.gutter(maxWidth)
            Column(Modifier.fillMaxSize()) {
                VersoHeader(group.name, tr("library-back"), actions.onCloseGroup)
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().weight(1f),
                    contentPadding = PaddingValues(start = gutter, end = gutter, bottom = Space.xl),
                ) {
                    item(key = "note") { Note(tr("dictionaries-group-use-note")) }
                    item(key = "rename") {
                        VersoRow(
                            title = tr("dictionaries-group-rename"),
                            icon = VersoIcons.Pencil,
                            showArrow = false,
                        ) { renaming = true }
                    }
                    item(key = "languages") {
                        GroupLanguages(group, state, actions) { choosingLanguages = true }
                    }
                    item(key = "dictionaries-header") { VersoSection(tr("dictionaries-title")) }
                    item(key = "dictionaries") {
                        GroupDictionaryList(group, state.installed, actions)
                    }
                    item(key = "order-note") {
                        Note(
                            tr(
                                if (group.customOrder) "dictionaries-group-own-order"
                                else "dictionaries-group-main-order",
                            ),
                        )
                    }
                    if (group.customOrder) {
                        item(key = "reset") {
                            VersoRow(
                                title = tr("dictionaries-group-reset"),
                                icon = VersoIcons.Undo,
                                showArrow = false,
                            ) { actions.onResetGroupOrder(group.id) }
                        }
                    }
                    if (group.id != MAIN_DICTIONARY_SET) {
                        item(key = "delete") {
                            VersoRow(
                                title = tr("dictionaries-group-delete"),
                                icon = VersoIcons.Trash,
                                showArrow = false,
                            ) { deleting = true }
                        }
                    }
                }
            }
        }
    }
    if (choosingLanguages) {
        GroupLanguagesSheet(
            group = group,
            state = state,
            onSet = { code, chosen -> actions.onSetGroupLanguage(group.id, code, chosen) },
            onDismiss = { choosingLanguages = false },
        )
    }
    if (renaming) {
        GroupNameSheet(
            title = tr("dictionaries-group-rename"),
            placeholder = tr("dictionaries-group-name"),
            confirmLabel = tr("dictionaries-group-rename-save"),
            initial = group.name,
            taken = { name -> state.groups.any { it.id != group.id && it.name.equals(name, ignoreCase = true) } },
            onConfirm = {
                renaming = false
                actions.onRenameGroup(group.id, it)
            },
            onDismiss = { renaming = false },
        )
    }
    if (deleting) {
        VersoConfirmation(
            title = tr("dictionaries-group-delete-title"),
            message = tr("dictionaries-group-delete-body", mapOf("name" to isolateBidi(group.name))),
            confirmLabel = tr("library-action-delete"),
            cancelLabel = tr("common-cancel"),
            onDismiss = { deleting = false },
            onConfirm = {
                deleting = false
                actions.onDeleteGroup(group.id)
            },
        )
    }
}

/** The languages [codes] would leave, with the group each is in now. */
internal fun languageMoves(
    codes: List<String>,
    groupId: String,
    groups: List<GroupEntry>,
): List<Pair<String, GroupEntry>> = codes.mapNotNull { code ->
    groups.firstOrNull { it.id != groupId && code in it.languages }?.let { code to it }
}

/**
 * The group's languages as chips: the chosen ones, which a tap removes, for a group without any
 * the ones its dictionaries explain, and Add for the rest.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun GroupLanguages(
    group: GroupEntry,
    state: DictionariesUiState,
    actions: DictionariesActions,
    onChoose: () -> Unit,
) {
    val suggested = if (state.languages.isEmpty()) emptyList() else group.suggestedLanguages
    Column(Modifier.fillMaxWidth()) {
        VersoSection(tr("dictionaries-group-languages"))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(Space.s)) {
            group.languages.forEach { code ->
                val name = languageNames(listOf(code), state.languages)
                VersoActionChip(
                    label = name,
                    icon = VersoIcons.Close,
                    description = tr("dictionaries-group-language-remove", mapOf("language" to isolateBidi(name))),
                    filled = true,
                ) { actions.onSetGroupLanguage(group.id, code, false) }
            }
            if (suggested.isNotEmpty()) {
                VersoActionChip(
                    label = tr(
                        "dictionaries-group-suggest-chip",
                        mapOf("languages" to languageNames(suggested, state.languages)),
                    ),
                    icon = VersoIcons.Plus,
                ) { suggested.forEach { actions.onSetGroupLanguage(group.id, it, true) } }
            }
            VersoActionChip(label = tr("dictionaries-group-language-add"), icon = VersoIcons.Plus, onClick = onChoose)
        }
        languageMoves(suggested, group.id, state.groups).forEach { (code, holder) ->
            Note(
                tr(
                    "dictionaries-group-suggest-moves",
                    mapOf(
                        "language" to languageNames(listOf(code), state.languages),
                        "group" to isolateBidi(holder.name),
                    ),
                ),
            )
        }
    }
}

/** The names of [codes], in their order; a code Verso doesn't know stays as it is. */
internal fun languageNames(codes: List<String>, languages: List<DictionaryLanguage>): String =
    codes.joinToString(", ") { code -> languages.firstOrNull { it.code == code }?.name ?: code }

/** Those whose name, own name or code has [query]. */
internal fun searchLanguages(languages: List<DictionaryLanguage>, query: String): List<DictionaryLanguage> {
    val needle = query.trim()
    return languages.filter {
        needle.isEmpty() || it.name.contains(needle, ignoreCase = true) ||
            it.nativeName?.contains(needle, ignoreCase = true) == true ||
            it.code.equals(needle, ignoreCase = true)
    }
}

/**
 * Several languages out of all of them, the group's own first. Each choice is
 * saved at once; one another group has says so and moves here when chosen.
 */
@Composable
private fun GroupLanguagesSheet(
    group: GroupEntry,
    state: DictionariesUiState,
    onSet: (String, Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    var query by rememberSaveable { mutableStateOf("") }
    // Ordered as the group stood on opening, so a tapped row doesn't jump away.
    val first = remember(state.languages) { group.languages.toSet() }
    val ordered = remember(state.languages) { state.languages.sortedBy { it.code !in first } }
    val shown = searchLanguages(ordered, query)
    VersoSheet(
        title = tr("dictionaries-group-languages"),
        closeLabel = tr("common-close"),
        onDismiss = onDismiss,
        scrolls = false,
    ) {
        OutlinedTextField(
            shape = Layout.controlShape,
            value = query,
            onValueChange = { query = it },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true,
            placeholder = { Text(tr("dictionaries-group-languages-search")) },
            leadingIcon = { Icon(VersoIcons.Search, contentDescription = null) },
        )
        if (shown.isEmpty() && state.languages.isNotEmpty()) {
            Note(tr("dictionaries-group-languages-none-match", mapOf("query" to isolateBidi(query.trim()))))
        }
        LazyColumn(Modifier.fillMaxWidth()) {
            items(shown, key = { it.code }) { language ->
                val chosen = language.code in group.languages
                val holder = state.groups.firstOrNull { it.id != group.id && language.code in it.languages }
                val hint = listOfNotNull(
                    language.nativeName?.let(::isolateBidi),
                    holder?.let { tr("dictionaries-group-language-held", mapOf("group" to isolateBidi(it.name))) },
                ).joinToString(" · ")
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = Layout.rowHeight(hint.isNotEmpty()))
                        .toggleable(chosen, role = Role.Checkbox) { onSet(language.code, it) },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(checked = chosen, onCheckedChange = null)
                    Column(Modifier.weight(1f).padding(start = Space.m, top = Space.s, bottom = Space.s)) {
                        Text(language.name, style = MaterialTheme.typography.titleMedium)
                        if (hint.isNotEmpty()) {
                            Text(
                                hint,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        }
    }
}

/** The group's dictionaries: the included ones first, movable while included. */
@Composable
private fun GroupDictionaryList(
    group: GroupEntry,
    installed: List<InstalledEntry>,
    actions: DictionariesActions,
) {
    val drag = remember { DragReorder() }
    val included = group.dictionaries.takeWhile { it.enabled }.size
    val bounds = 0 until included
    val enabledById = installed.associateBy { it.dictionaryId }
    Column(Modifier.fillMaxWidth()) {
        group.dictionaries.forEachIndexed { index, dictionary ->
            GroupDictionaryRow(
                group = group,
                dictionary = dictionary,
                mainEntry = enabledById[dictionary.dictionaryId],
                drag = drag,
                index = index,
                bounds = bounds,
                onMove = { from, to ->
                    actions.onMoveGroup(group.id, group.dictionaries[from].dictionaryId, to)
                },
                actions = actions,
            )
        }
    }
}

@Composable
private fun GroupDictionaryRow(
    group: GroupEntry,
    dictionary: GroupDictionary,
    mainEntry: InstalledEntry?,
    drag: DragReorder,
    index: Int,
    bounds: IntRange,
    onMove: (Int, Int) -> Unit,
    actions: DictionariesActions,
) {
    Row(
        modifier = Modifier.fillMaxWidth().reorderRow(drag, index).heightIn(min = Layout.rowHeight(true)),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (index in bounds) {
            ReorderHandle(
                drag = drag,
                index = index,
                bounds = bounds,
                label = tr("dictionaries-reorder", mapOf("name" to isolateBidi(dictionary.name))),
                moveUpLabel = tr("dictionaries-move-up"),
                moveDownLabel = tr("dictionaries-move-down"),
                onMove = onMove,
                modifier = Modifier.size(Layout.touchTarget),
            )
        } else {
            Spacer(Modifier.size(Layout.touchTarget))
        }
        Row(
            modifier = Modifier.weight(1f).heightIn(min = Layout.rowHeight(true))
                .toggleable(dictionary.enabled, role = Role.Switch) {
                    actions.onSetGroupEnabled(group.id, dictionary.dictionaryId, it)
                },
            verticalAlignment = Alignment.CenterVertically,
        ) {
        Column(Modifier.weight(1f).padding(end = Space.s)) {
            Text(
                dictionary.name,
                style = MaterialTheme.typography.titleMedium,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            val hint = when {
                dictionary.installed == null -> tr("dictionaries-group-not-downloaded")
                !dictionary.installed || dictionary.unreadable -> tr("dictionaries-unreadable")
                mainEntry?.wordCount != null -> tr("dictionaries-words", mainEntry.wordCount.toLong())
                else -> null
            }
            if (hint != null) {
                Text(hint, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Switch(checked = dictionary.enabled, onCheckedChange = null)
        }
    }
}