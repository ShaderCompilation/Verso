package app.versoreader.shared.dictionaries

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.core.DeepLKeyResult
import app.versoreader.shared.core.DeepLTier
import app.versoreader.shared.core.DefinitionPosition
import app.versoreader.shared.core.OnlineLanguage
import app.versoreader.shared.core.PackCategory
import app.versoreader.shared.core.PackError
import app.versoreader.shared.core.PackInfo
import app.versoreader.shared.core.PackKind
import app.versoreader.shared.core.PackStep
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.design.VersoConfirmation
import app.versoreader.shared.design.VersoControlLabel
import app.versoreader.shared.design.VersoHeader
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoSection
import app.versoreader.shared.design.VersoSheet
import app.versoreader.shared.design.showUndo
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.imports.MessageSpec

/** What the Dictionaries screens ask of their view model. */
class DictionariesActions(
    val onBack: () -> Unit,
    val onRefresh: () -> Unit,
    val onInstall: (String) -> Unit,
    val onCancel: (String) -> Unit,
    val onAskRemove: (String) -> Unit,
    val onConfirmRemove: () -> Unit,
    val onDismissRemove: () -> Unit,
    val onUndoRemove: () -> Unit,
    val onUndoDismissed: () -> Unit,
    val onSetEnabled: (String, Boolean) -> Unit,
    val onMove: (String, Int) -> Unit,
    val onSearchDownloads: (String) -> Unit,
    val onClearDownloadLanguage: () -> Unit,
    /** The group the open book should look up in. */
    val onChooseBookSet: (String?) -> Unit,
    val onOpenGroup: (String) -> Unit,
    val onCloseGroup: () -> Unit,
    val onCreateGroup: (String) -> Unit,
    val onRenameGroup: (String, String) -> Unit,
    val onDeleteGroup: (String) -> Unit,
    val onSetGroupEnabled: (String, String, Boolean) -> Unit,
    val onSetGroupLanguage: (String, String, Boolean) -> Unit,
    val onMoveGroup: (String, String, Int) -> Unit,
    val onResetGroupOrder: (String) -> Unit,
    val onDefinitionPosition: (DefinitionPosition) -> Unit,
    val onLargeDefinitions: (Boolean) -> Unit,
    /** The language translation goes into; the core validates it on the way to the service. */
    val onTranslateLanguage: (String) -> Unit,
    val onTranslateProvider: (TranslationProvider) -> Unit,
    val onAddKey: () -> Unit,
    val onSaveKey: (String) -> Unit,
    val onCloseKeySheet: () -> Unit,
    val onAskRemoveKey: () -> Unit,
    val onConfirmRemoveKey: () -> Unit,
    val onDismissRemoveKey: () -> Unit,
    val onKeyRemoveFailedShown: () -> Unit,
)

/** How the reader's definition card looks, a phone setting. */
data class DefinitionOptions(val position: DefinitionPosition, val large: Boolean)

/** The translation choices the page shows, and the app's own language for the default target. */
data class TranslationOptions(
    /** The saved target language; null while the reader hasn't chosen one. */
    val language: String?,
    val provider: TranslationProvider,
    /** The app's interface language, used only to show a default target. */
    val appLanguage: String,
)

/** A group the open book can look up in; [hint] names its dictionaries. */
internal data class BookGroupOption(val id: String, val name: String, val hint: String = "")

/** The dictionary id of the core's main list, which is not a group to edit. */
internal const val MAIN_DICTIONARY_SET = "default"

/** A group's name to show; the main list's saved one isn't translated. */
@Composable
internal fun groupName(id: String, name: String): String =
    if (id == MAIN_DICTIONARY_SET) tr("dictionaries-group-main") else name

/**
 * The management page: the book's group when opened from the reader, the
 * installed dictionaries in their one order, the groups, and the catalog's
 * downloads, searchable and grouped by what they explain.
 */
@Composable
fun DictionariesScreen(
    state: DictionariesUiState,
    definitions: DefinitionOptions,
    translation: TranslationOptions,
    actions: DictionariesActions,
) {
    val strings = LocalStrings.current
    val snackbar = remember { SnackbarHostState() }
    LaunchedEffect(state.removed?.id) {
        val removed = state.removed ?: return@LaunchedEffect
        val message = strings.fmt("dictionaries-removed", mapOf("name" to isolateBidi(removed.name)))
        if (snackbar.showUndo(message, strings.t("common-undo"))) {
            actions.onUndoRemove()
        } else {
            actions.onUndoDismissed()
        }
    }
    LaunchedEffect(state.keyRemoveFailed) {
        if (!state.keyRemoveFailed) return@LaunchedEffect
        snackbar.showSnackbar(strings.t("dictionaries-translation-remove-failed"))
        actions.onKeyRemoveFailedShown()
    }
    var creatingGroup by rememberSaveable { mutableStateOf(false) }
    var choosingBookGroup by rememberSaveable { mutableStateOf(false) }
    Scaffold(
        modifier = Modifier.imePadding(),
        contentWindowInsets = WindowInsets(0, 0, 0, 0),
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        BoxWithConstraints(Modifier.fillMaxSize().padding(padding).statusBarsPadding()) {
            val gutter = Layout.gutter(maxWidth)
            Column(Modifier.fillMaxSize()) {
                VersoHeader(tr("dictionaries-page-title"), tr("library-back"), actions.onBack)
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().weight(1f),
                    contentPadding = PaddingValues(start = gutter, end = gutter, bottom = Space.xl),
                ) {
                    // Opened to get one language: its downloads come first.
                    if (state.downloadLanguage != null) downloads(state, actions)
                    val book = state.bookId
                    if (book != null) {
                        item(key = "book-group") {
                            val current = state.groups.firstOrNull { it.id == state.bookSetId }
                                ?.let { groupName(it.id, it.name) }
                                ?: tr("dictionaries-group-automatic")
                            VersoRow(
                                title = tr("dictionaries-book-group"),
                                hint = current,
                                showArrow = true,
                            ) { choosingBookGroup = true }
                        }
                    }
                    item(key = "installed-header") { VersoSection(tr("dictionaries-installed")) }
                    if (state.installed.isEmpty()) {
                        item(key = "installed-empty") { Note(tr("dictionaries-none-installed")) }
                    } else {
                        item(key = "installed") { InstalledList(state.installed, actions) }
                        item(key = "installed-note") { Note(tr("dictionaries-order-note")) }
                    }
                    item(key = "groups-header") { VersoSection(tr("dictionaries-groups")) }
                    val groups = state.groups.filter { it.id != MAIN_DICTIONARY_SET }
                    items(groups, key = { "group:" + it.id }) { group ->
                        VersoRow(
                            title = group.name,
                            hint = listOf(
                                languageNames(group.languages, state.languages),
                                groupSummary(group).ifEmpty { tr("dictionaries-group-empty") },
                            ).filter { it.isNotEmpty() }.joinToString(" · "),
                            icon = VersoIcons.BookA,
                        ) { actions.onOpenGroup(group.id) }
                    }
                    item(key = "group-new") {
                        VersoRow(
                            title = tr("dictionaries-group-new"),
                            icon = VersoIcons.Plus,
                            showArrow = true,
                        ) { creatingGroup = true }
                    }
                    item(key = "definitions-header") { VersoSection(tr("dictionaries-definitions")) }
                    item(key = "definitions") { DefinitionSettings(definitions, actions) }
                    item(key = "translation-header") { VersoSection(tr("dictionaries-translation")) }
                    item(key = "translation") { TranslationSettings(state, translation, actions) }
                    if (state.downloadLanguage == null) downloads(state, actions)
                }
            }
        }
    }
    state.confirmRemove?.let { pack ->
        VersoConfirmation(
            title = tr("dictionaries-remove-title"),
            message = tr("dictionaries-remove-body", mapOf("name" to isolateBidi(pack.name))),
            confirmLabel = tr("dictionaries-remove"),
            cancelLabel = tr("common-cancel"),
            onDismiss = actions.onDismissRemove,
            onConfirm = actions.onConfirmRemove,
        )
    }
    if (state.confirmRemoveKey) {
        VersoConfirmation(
            title = tr("dictionaries-translation-remove-title"),
            message = tr("dictionaries-translation-remove-body"),
            confirmLabel = tr("dictionaries-translation-remove"),
            cancelLabel = tr("common-cancel"),
            onDismiss = actions.onDismissRemoveKey,
            onConfirm = actions.onConfirmRemoveKey,
        )
    }
    if (state.keySheetOpen) {
        DeepLKeySheet(
            replacing = state.deepL?.tier != null,
            oldWorks = state.deepL?.tier != DeepLTier.Unknown,
            error = state.keyError,
            onSave = actions.onSaveKey,
            onDismiss = actions.onCloseKeySheet,
        )
    }
    if (choosingBookGroup) {
        BookGroupDialog(
            groups = state.groups.map { BookGroupOption(it.id, groupName(it.id, it.name), groupSummary(it)) },
            chosen = state.bookSetId,
            onChoose = {
                choosingBookGroup = false
                actions.onChooseBookSet(it)
            },
            onDismiss = { choosingBookGroup = false },
        )
    }
    if (creatingGroup) {
        GroupNameSheet(
            title = tr("dictionaries-group-new"),
            placeholder = tr("dictionaries-group-name"),
            confirmLabel = tr("dictionaries-group-create"),
            taken = { name -> state.groups.any { it.name.equals(name, ignoreCase = true) } },
            onConfirm = {
                creatingGroup = false
                actions.onCreateGroup(it)
            },
            onDismiss = { creatingGroup = false },
        )
    }
}

/** The one ordered list: enabled dictionaries first, each movable while it answers. */
@Composable
private fun InstalledList(entries: List<InstalledEntry>, actions: DictionariesActions) {
    val drag = remember { DragReorder() }
    // Only enabled, readable dictionaries can move; the core keeps them first.
    val movable = entries.takeWhile { it.enabled && it.dictionaryId != null }.size
    val bounds = 0 until movable
    Column(Modifier.fillMaxWidth()) {
        entries.forEachIndexed { index, entry ->
            InstalledRow(
                entry = entry,
                drag = drag,
                index = index,
                bounds = bounds,
                onMove = { from, to -> actions.onMove(requireNotNull(entries[from].dictionaryId), to) },
                actions = actions,
            )
        }
    }
}

@Composable
private fun InstalledRow(
    entry: InstalledEntry,
    drag: DragReorder,
    index: Int,
    bounds: IntRange,
    onMove: (Int, Int) -> Unit,
    actions: DictionariesActions,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .reorderRow(drag, index),
    ) {
        Row(Modifier.heightIn(min = Layout.rowHeight(true)), verticalAlignment = Alignment.CenterVertically) {
            if (index in bounds) {
                ReorderHandle(
                    drag = drag,
                    index = index,
                    bounds = bounds,
                    label = tr("dictionaries-reorder", mapOf("name" to isolateBidi(entry.name))),
                    moveUpLabel = tr("dictionaries-move-up"),
                    moveDownLabel = tr("dictionaries-move-down"),
                    onMove = onMove,
                    modifier = Modifier.size(Layout.touchTarget),
                )
            } else {
                Spacer(Modifier.size(Layout.touchTarget))
            }
            val dictionaryId = entry.dictionaryId?.takeUnless { entry.unreadable }
            val toggle = if (dictionaryId == null) {
                Modifier
            } else {
                Modifier.toggleable(entry.enabled, role = Role.Switch) { actions.onSetEnabled(dictionaryId, it) }
            }
            Row(
                modifier = Modifier.weight(1f).heightIn(min = Layout.rowHeight(true)).then(toggle),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f).padding(end = Space.s)) {
                    Text(
                        entry.name,
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val words = when {
                        entry.unreadable -> tr("dictionaries-unreadable")
                        entry.wordCount != null -> tr("dictionaries-words", entry.wordCount.toLong())
                        else -> null
                    }
                    val usedBy = entry.usedBy.takeIf { it.isNotEmpty() }?.let { groups ->
                        tr("dictionaries-used-by", mapOf("groups" to groups.joinToString(", ") { isolateBidi(it) }))
                    }
                    val detail = listOfNotNull(words, usedBy).joinToString(" · ")
                    if (detail.isNotEmpty()) {
                        Text(
                            detail,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                if (dictionaryId != null) {
                    Switch(checked = entry.enabled, onCheckedChange = null)
                }
            }
            val packId = entry.packId
            if (packId != null && entry.job == null) {
                IconButton(onClick = { actions.onAskRemove(packId) }) {
                    Icon(VersoIcons.Trash, contentDescription = tr("dictionaries-remove"))
                }
            }
        }
        val packId = entry.packId
        if (packId != null) {
            if (entry.updateAvailable && entry.job == null) {
                OutlinedButton(
                    shape = Layout.controlShape,
                    onClick = { actions.onInstall(packId) },
                    modifier = Modifier.padding(start = Layout.touchTarget),
                ) { Text(tr("dictionaries-update")) }
            }
            JobStatus(packId, entry.job, actions)
        }
    }
}

/** The catalog's packs that aren't installed, searched and maybe held to one language. */
private fun LazyListScope.downloads(state: DictionariesUiState, actions: DictionariesActions) {
    item(key = "downloads-header") { VersoSection(tr("dictionaries-available")) }
    state.downloadLanguage?.let { language ->
        item(key = "downloads-language") {
            val clear = tr("dictionaries-filter-clear")
            FilterChip(
                shape = Layout.controlShape,
                modifier = Modifier.heightIn(min = Layout.controlHeight),
                selected = true,
                onClick = actions.onClearDownloadLanguage,
                label = { Text(language.name, maxLines = 1) },
                trailingIcon = { Icon(VersoIcons.Close, contentDescription = clear, Modifier.size(18.dp)) },
            )
        }
    }
    item(key = "downloads-search") {
        DownloadSearchField(state.downloadQuery, actions.onSearchDownloads)
    }
    catalogStatus(state, actions)
    state.downloads.forEach { group ->
        item(key = "category:" + group.category.name) { CategoryHeading(group.category) }
        items(group.packs, key = { "pack:" + it.pack.id }) { offered ->
            AvailableRow(offered.pack, offered.job, actions)
        }
    }
}

/** One offered pack: its download action at the start, like the prototype, and its state beside it. */
@Composable
private fun AvailableRow(pack: PackInfo, job: PackJob?, actions: DictionariesActions) {
    val working = job is PackJob.Working || job == PackJob.Queued
    val download = tr(if (job is PackJob.Failed) "dictionaries-retry" else "dictionaries-download")
    // The whole row downloads; while it does, only Cancel answers.
    val tap = if (working) {
        Modifier
    } else {
        Modifier.clickable(onClickLabel = download, role = Role.Button) { actions.onInstall(pack.id) }
    }
    Row(
        modifier = Modifier.fillMaxWidth().then(tap).heightIn(min = Layout.rowHeight(true)).padding(vertical = Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(Layout.touchTarget), contentAlignment = Alignment.Center) {
            if (working) {
                CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp)
            } else {
                Icon(VersoIcons.Download, contentDescription = download)
            }
        }
        Column(
            modifier = Modifier.weight(1f).padding(start = Space.xs, end = Space.xs),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(pack.name, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (pack.description.isNotBlank()) {
                Text(
                    pack.description,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            when {
                job is PackJob.Failed -> {
                    ErrorText(packErrorSpec(job.error))
                    if (job.error !is PackError.Cancelled) {
                        Text(
                            tr("dictionaries-failed-note"),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                job is PackJob.Working -> {
                    Text(
                        jobLabel(job.step),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    val step = job.step
                    if (step is PackStep.Downloading && step.total > 0) {
                        LinearProgressIndicator(
                            progress = { (step.done.toFloat() / step.total).coerceIn(0f, 1f) },
                            modifier = Modifier.fillMaxWidth().padding(top = 2.dp),
                        )
                    }
                }
                job == PackJob.Queued -> Text(
                    tr("dictionaries-queued"),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                else -> Text(
                    text = packFacts(pack),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        if (working) {
            TextButton(shape = Layout.controlShape, onClick = { actions.onCancel(pack.id) }) { Text(tr("common-cancel")) }
        }
    }
}

/** What a pack holds: its kind, languages and download size. */
@Composable
private fun packFacts(pack: PackInfo): String {
    val languages = tr(
        "dictionaries-languages",
        mapOf("from" to pack.languageFrom, "to" to pack.languageTo),
    )
    val kind = if (pack.kind == PackKind.Thesaurus) tr("dictionaries-thesaurus") + " · " else ""
    return kind + languages + " · " + formatSize(pack.downloadBytes)
}

/** What a running job is doing, in one line. */
@Composable
private fun jobLabel(step: PackStep): String = when (step) {
    PackStep.Preparing -> tr("dictionaries-preparing")
    is PackStep.Downloading -> tr(
        "dictionaries-downloading",
        mapOf("done" to formatSize(step.done), "total" to formatSize(step.total)),
    )
    PackStep.Unpacking -> tr("dictionaries-unpacking")
    PackStep.Installing -> tr("dictionaries-installing")
    PackStep.Removing -> tr("dictionaries-removing")
}

/** Progress with a Cancel button for a queued or running job, or why the last one failed. */
@Composable
private fun JobStatus(packId: String, job: PackJob?, actions: DictionariesActions) {
    when (job) {
        null -> {}
        is PackJob.Failed -> Column {
            ErrorText(packErrorSpec(job.error))
            if (job.error !is PackError.Cancelled) {
                Text(
                    tr("dictionaries-failed-note"),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        PackJob.Queued -> ProgressRow(tr("dictionaries-queued"), null, packId, actions)
        is PackJob.Working -> when (val step = job.step) {
            PackStep.Preparing -> ProgressRow(tr("dictionaries-preparing"), null, packId, actions)
            is PackStep.Downloading -> ProgressRow(
                tr(
                    "dictionaries-downloading",
                    mapOf("done" to formatSize(step.done), "total" to formatSize(step.total)),
                ),
                if (step.total > 0) (step.done.toFloat() / step.total).coerceIn(0f, 1f) else null,
                packId,
                actions,
            )
            PackStep.Unpacking -> ProgressRow(tr("dictionaries-unpacking"), null, packId, null)
            PackStep.Installing -> ProgressRow(tr("dictionaries-installing"), null, packId, null)
            PackStep.Removing -> ProgressRow(tr("dictionaries-removing"), null, packId, null)
        }
    }
}

@Composable
private fun ProgressRow(label: String, fraction: Float?, packId: String, actions: DictionariesActions?) {
    Column(modifier = Modifier.fillMaxWidth().padding(top = Space.xs)) {
        if (fraction == null) {
            LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        } else {
            LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth())
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                label,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.weight(1f),
            )
            if (actions != null) {
                TextButton(shape = Layout.controlShape, onClick = { actions.onCancel(packId) }) { Text(tr("common-cancel")) }
            }
        }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.catalogStatus(
    state: DictionariesUiState,
    actions: DictionariesActions,
) {
    if (!state.catalogLoaded && state.fetching) {
        item(key = "catalog-loading") {
            Row(
                modifier = Modifier.padding(vertical = Space.m),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.m),
            ) {
                CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                Text(tr("dictionaries-loading"), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
    val error = state.catalogError
    if (error != null && !state.fetching) {
        item(key = "catalog-error") {
            Column(modifier = Modifier.padding(vertical = Space.s)) {
                ErrorText(packErrorSpec(error))
                TextButton(shape = Layout.controlShape, onClick = actions.onRefresh) { Text(tr("dictionaries-retry")) }
            }
        }
    } else if (state.catalogLoaded && state.downloads.isEmpty()) {
        item(key = "downloads-empty") {
            val query = state.downloadQuery.trim()
            val language = state.downloadLanguage
            Note(
                when {
                    query.isNotEmpty() -> tr("dictionaries-none-match", mapOf("query" to isolateBidi(query)))
                    language != null -> tr("dictionaries-none-for-language", mapOf("language" to language.name))
                    else -> tr("dictionaries-none-available")
                },
            )
        }
    }
}

@Composable
private fun DownloadSearchField(query: String, onQuery: (String) -> Unit) {
    OutlinedTextField(
        shape = Layout.controlShape,
        value = query,
        onValueChange = onQuery,
        modifier = Modifier.fillMaxWidth().padding(vertical = Space.xs),
        singleLine = true,
        placeholder = { Text(tr("dictionaries-search-placeholder")) },
        leadingIcon = { Icon(VersoIcons.Search, contentDescription = null) },
        trailingIcon = {
            if (query.isNotEmpty()) {
                IconButton(onClick = { onQuery("") }) {
                    Icon(VersoIcons.Close, contentDescription = tr("library-search-clear"))
                }
            }
        },
    )
}

@Composable
private fun DefinitionSettings(options: DefinitionOptions, actions: DictionariesActions) {
    val positions = DefinitionPosition.entries.associateWith {
        tr(
            when (it) {
                DefinitionPosition.Automatic -> "dictionaries-definition-automatic"
                DefinitionPosition.Above -> "dictionaries-definition-above"
                DefinitionPosition.Below -> "dictionaries-definition-below"
            },
        )
    }
    val standard = tr("dictionaries-definition-standard")
    val large = tr("dictionaries-definition-large")
    Column(verticalArrangement = Arrangement.spacedBy(Space.s)) {
        VersoControlLabel(tr("dictionaries-definition-position"))
        VersoChoices(
            options = DefinitionPosition.entries,
            selected = options.position,
            label = { positions.getValue(it) },
            onSelect = actions.onDefinitionPosition,
        )
        VersoControlLabel(tr("dictionaries-definition-size"), Modifier.padding(top = Space.xs))
        VersoChoices(
            options = listOf(false, true),
            selected = options.large,
            label = { if (it) large else standard },
            onSelect = actions.onLargeDefinitions,
        )
    }
}

/**
 * Where translation goes and which service answers it. The DeepL rows appear
 * only once the saved secrets are read, so a key is never offered over one that
 * is still loading.
 */
@Composable
private fun TranslationSettings(
    state: DictionariesUiState,
    options: TranslationOptions,
    actions: DictionariesActions,
) {
    var picking by remember { mutableStateOf(false) }
    val languages = state.translationLanguages
    val target = translationTarget(options.language, languages, options.appLanguage)
    val providerLabels = TranslationProvider.entries.associateWith {
        tr(if (it == TranslationProvider.DeepL) "dictionaries-translation-deepl" else "dictionaries-translation-google")
    }
    Column(verticalArrangement = Arrangement.spacedBy(Space.s)) {
        VersoRow(
            title = tr("dictionaries-translation-into"),
            hint = languages.firstOrNull { it.code == target }?.name,
            showArrow = true,
        ) { picking = true }
        val deepL = state.deepL
        when {
            // Still loading: treat it as no DeepL and don't offer Add yet.
            deepL == null -> Unit
            deepL.tier == null -> VersoRow(
                title = tr("dictionaries-translation-add"),
                icon = VersoIcons.Languages,
                showArrow = false,
            ) { actions.onAddKey() }
            else -> {
                VersoControlLabel(tr("dictionaries-translation-service"), Modifier.padding(top = Space.xs))
                VersoChoices(
                    options = TranslationProvider.entries,
                    selected = options.provider,
                    label = { providerLabels.getValue(it) },
                    onSelect = actions.onTranslateProvider,
                )
                Note(
                    tr(
                        when (deepL.tier) {
                            DeepLTier.Free -> "dictionaries-translation-plan-free"
                            DeepLTier.Pro -> "dictionaries-translation-plan-pro"
                            DeepLTier.Unknown -> "dictionaries-translation-plan-unknown"
                        },
                    ),
                )
                VersoRow(
                    title = tr("dictionaries-translation-replace"),
                    icon = VersoIcons.Refresh,
                    showArrow = false,
                ) { actions.onAddKey() }
                VersoRow(
                    title = tr("dictionaries-translation-remove"),
                    icon = VersoIcons.Trash,
                    showArrow = false,
                ) { actions.onAskRemoveKey() }
            }
        }
    }
    if (picking) {
        LanguagePickerSheet(
            title = tr("dictionaries-translation-into"),
            languages = languages.map { it.code to it.name },
            selected = target,
            onSelect = {
                picking = false
                it?.let(actions.onTranslateLanguage)
            },
            onDismiss = { picking = false },
        )
    }
}

/** A language to pick, as a scrollable list so a long catalog stays usable. A null code is automatic. */
@Composable
internal fun LanguagePickerSheet(
    title: String,
    languages: List<Pair<String?, String>>,
    selected: String?,
    onSelect: (String?) -> Unit,
    onDismiss: () -> Unit,
) {
    VersoSheet(
        title = title,
        closeLabel = tr("common-close"),
        onDismiss = onDismiss,
        scrolls = false,
    ) {
        val chosenAt = languages.indexOfFirst { it.first == selected }
        LazyColumn(Modifier.fillMaxWidth(), state = rememberLazyListState((chosenAt - 2).coerceAtLeast(0))) {
            items(languages) { (code, name) ->
                val chosen = code == selected
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = Layout.touchTarget)
                        .selectable(selected = chosen, role = Role.RadioButton, onClick = { onSelect(code) }),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = chosen, onClick = null)
                    Text(
                        name,
                        style = MaterialTheme.typography.titleMedium,
                        modifier = Modifier.padding(start = Space.s, top = Space.m, bottom = Space.m),
                    )
                }
            }
        }
    }
}

/**
 * The masked field for a first or replacement DeepL key. The typed text lives
 * only here, in plain state, so it never reaches the view model or saved state.
 */
@Composable
private fun DeepLKeySheet(
    replacing: Boolean,
    oldWorks: Boolean,
    error: DeepLKeyResult?,
    onSave: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var key by remember { mutableStateOf("") }
    // The reason was about the text as it was saved, not what is typed since.
    var edited by remember { mutableStateOf(false) }
    val shown = error.takeUnless { edited }
    val submit = {
        if (key.isNotBlank()) {
            edited = false
            onSave(key)
        }
    }
    VersoSheet(
        title = tr(if (replacing) "dictionaries-translation-replace" else "dictionaries-translation-add"),
        closeLabel = tr("common-close"),
        onDismiss = onDismiss,
    ) {
        OutlinedTextField(
            shape = Layout.controlShape,
            value = key,
            onValueChange = {
                edited = edited || it != key
                key = it
            },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true,
            placeholder = { Text(tr("dictionaries-translation-key")) },
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(
                keyboardType = KeyboardType.Password,
                autoCorrectEnabled = false,
                imeAction = ImeAction.Done,
            ),
            keyboardActions = KeyboardActions(onDone = { submit() }),
            isError = shown != null,
            supportingText = shown?.let { refused -> { Text(deepLKeyErrorText(refused)) } },
        )
        Text(
            text = tr("dictionaries-translation-privacy"),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (shown != null && replacing && oldWorks) {
            Text(
                text = tr("dictionaries-translation-error-keeps-old"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        VersoButton(
            label = tr("dictionaries-translation-save"),
            enabled = key.isNotBlank(),
            onClick = { submit() },
        )
    }
}

/** Why a typed DeepL key wasn't taken, in plain words. */
@Composable
private fun deepLKeyErrorText(error: DeepLKeyResult): String = tr(
    when (error) {
        DeepLKeyResult.Empty -> "dictionaries-translation-error-empty"
        DeepLKeyResult.TooLong -> "dictionaries-translation-error-too-long"
        DeepLKeyResult.Invalid -> "dictionaries-translation-error-invalid"
        DeepLKeyResult.Saved, DeepLKeyResult.Failed -> "dictionaries-translation-error-failed"
    },
)

@Composable
private fun CategoryHeading(category: PackCategory) {
    Text(
        text = tr(
            when (category) {
                PackCategory.EnglishExplanations -> "dictionaries-category-english"
                PackCategory.ToEnglish -> "dictionaries-category-to-english"
                PackCategory.Thesaurus -> "dictionaries-category-thesaurus"
                PackCategory.Monolingual -> "dictionaries-category-monolingual"
            },
        ),
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(top = Layout.sectionSpace, bottom = Space.xs),
    )
}

@Composable
internal fun BookGroupDialog(
    groups: List<BookGroupOption>,
    chosen: String?,
    onChoose: (String?) -> Unit,
    onDismiss: () -> Unit,
    /** What Automatic searched for the word at hand. */
    automaticHint: String = "",
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(tr("dictionaries-book-group")) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                val automatic = chosen == null
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = Layout.touchTarget)
                        .selectable(selected = automatic, onClick = { onChoose(null) }),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = automatic, onClick = { onChoose(null) })
                    Column(Modifier.padding(start = Space.s, top = Space.m, bottom = Space.m)) {
                        Text(tr("dictionaries-group-automatic"), style = MaterialTheme.typography.titleMedium)
                        if (automaticHint.isNotEmpty()) {
                            Text(
                                automaticHint,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
                groups.forEach { group ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = Layout.touchTarget)
                            .selectable(
                                selected = group.id == chosen,
                                onClick = { onChoose(group.id) },
                            ),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = group.id == chosen, onClick = { onChoose(group.id) })
                        Column(Modifier.padding(start = Space.s, top = Space.m, bottom = Space.m)) {
                            Text(group.name, style = MaterialTheme.typography.titleMedium)
                            if (group.hint.isNotEmpty()) {
                                Text(
                                    group.hint,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(shape = Layout.controlShape, onClick = onDismiss) { Text(tr("common-done")) } },
    )
}

/** The name sheet shared by New group and Rename group, with its own checks. */
@Composable
internal fun GroupNameSheet(
    title: String,
    placeholder: String,
    confirmLabel: String,
    initial: String = "",
    taken: (String) -> Boolean,
    onConfirm: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var name by rememberSaveable(title) { mutableStateOf(initial) }
    var attempted by rememberSaveable(title) { mutableStateOf(false) }
    val trimmed = name.trim()
    val error = when {
        trimmed.isEmpty() -> "dictionaries-group-error-empty"
        taken(trimmed) -> "dictionaries-group-name-taken"
        else -> null
    }
    // An empty name only complains once the user has tried to make one.
    val shown = error?.takeIf { attempted || trimmed.isNotEmpty() }
    val submit = {
        if (error == null) onConfirm(trimmed) else attempted = true
    }
    VersoSheet(title = title, closeLabel = tr("common-close"), onDismiss = onDismiss) {
        OutlinedTextField(
            shape = Layout.controlShape,
            value = name,
            onValueChange = { name = it },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true,
            placeholder = { Text(placeholder) },
            isError = shown != null,
            supportingText = shown?.let { id -> { Text(tr(id)) } },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { submit() }),
        )
        VersoButton(label = confirmLabel, onClick = { submit() })
    }
}

/** The names of the dictionaries a group includes, or that it is empty. */
internal fun groupSummary(group: GroupEntry): String {
    val names = group.dictionaries.filter { it.enabled }.map { it.name }
    return if (names.isEmpty()) "" else names.joinToString(", ")
}

@Composable
internal fun Note(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(vertical = Space.s),
    )
}

@Composable
private fun ErrorText(spec: MessageSpec?) {
    if (spec == null) return
    Text(
        text = if (spec.args.isEmpty()) tr(spec.id) else tr(spec.id, spec.args),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.error,
    )
}
