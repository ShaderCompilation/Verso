package app.versoreader.shared.settings

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.versoreader.shared.core.PageLayoutSettings
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.core.AppLanguageState
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.LinkedFailure
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ReadestSignIn
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.SyncServer
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.design.AccentDot
import app.versoreader.shared.design.AccessibilityAnnouncement
import app.versoreader.shared.design.DropdownMenuItem
import app.versoreader.shared.design.HighlightColorDots
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Layout
import app.versoreader.shared.core.Theme
import app.versoreader.shared.design.PaperPreviewRow
import app.versoreader.shared.design.PressSurface
import app.versoreader.shared.design.RowAction
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.TapZonePreviewChoices
import app.versoreader.shared.design.VersoButton
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.design.VersoControlLabel
import app.versoreader.shared.design.VersoHeader
import app.versoreader.shared.design.VersoIcons
import app.versoreader.shared.design.VersoRange
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoScene
import app.versoreader.shared.design.VersoSection
import app.versoreader.shared.design.VersoStepper
import app.versoreader.shared.design.VersoSheet
import app.versoreader.shared.design.VersoToggle
import app.versoreader.shared.design.controlTarget
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.safeDisplayName
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.imports.importErrorSpec
import app.versoreader.shared.reader.ReaderDisplay
import kotlinx.coroutines.delay

/** What the Settings screen asks of its view model. */
class SettingsActions(
    val onBack: () -> Unit,
    val onOpenPage: (SettingsPage) -> Unit,
    val onOpenDictionaries: () -> Unit,
    val onChoice: (String, String) -> Unit,
    val onRange: (String, Int) -> Unit,
    /** A range being dragged: show it in the Text page's preview without saving. */
    val onRangePreview: (String, Int) -> Unit = { _, _ -> },
    /** A dragged range left the screen before the drag ended. */
    val onRangeDropped: () -> Unit = {},
    val onStep: (String, Int) -> Unit,
    val onOpenSearch: () -> Unit,
    val onSearchChange: (String) -> Unit,
    val onSearchClear: () -> Unit,
    val onOpenResult: (SettingsSearchEntry) -> Unit,
    val onToggle: (String, Boolean) -> Unit,
    val onOpenLink: (String) -> Unit,
    val onMarkFinished: (SettingsMark) -> Unit,
    val onAction: (String) -> Unit = {},
    /** A typed field changed; the password field sends no text, only that it changed. */
    val onField: (String, String) -> Unit = { _, _ -> },
    /** Test connection, with the password from its field. */
    val onSyncTest: (String) -> Unit = {},
    /** Storyteller sign-in, with the API token or password from its field. */
    val onStorytellerSignIn: (String) -> Unit = {},
    val onReconnectFolder: (LinkedFolder) -> Unit = {},
    val onUnlinkFolder: (LinkedFolder) -> Unit = {},
)

/** Renders any settings page from its plain row data. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun SettingsScreen(
    page: SettingsPage,
    settings: PhoneSettings?,
    fonts: List<BookFont>,
    actions: SettingsActions,
    origin: SettingsOrigin = SettingsOrigin(),
    language: AppLanguageState = AppLanguageState(),
    version: String = "",
    mark: SettingsMark? = null,
    discovery: DiscoverySettings = DiscoverySettings(),
    preview: PageLayoutPreviewData? = null,
    display: ReaderDisplay? = null,
    appDark: Boolean = false,
    limits: TextSettingsLimits? = null,
    textDraft: TextDraft? = null,
    textPreview: TextPreviewData? = null,
    marginDraft: PageLayoutSettings? = null,
    goal: StatsGoal? = null,
    sync: SyncPageData = SyncPageData(),
    focus: Pair<SyncField, Long>? = null,
    onFocusShown: (Long) -> Unit = {},
    storyteller: StorytellerPageData = StorytellerPageData(),
    storytellerFocus: Pair<StorytellerField, Long>? = null,
    onStorytellerFocusShown: (Long) -> Unit = {},
) {
    val strings = LocalStrings.current
    val data = remember(page, settings, fonts, origin, language, version, strings, discovery, limits, goal, sync, storyteller) {
        settingsPage(page, settings, fonts, origin, language, version, discovery, limits, goal, sync, storyteller)
    }
    val listState = rememberLazyListState()
    val reducedMotion = LocalReducedMotion.current
    val tintColor = MaterialTheme.colorScheme.primaryContainer
    val tintAlpha = remember { Animatable(0f) }
    var tintRowId by remember { mutableStateOf<String?>(null) }
    var announcement by remember { mutableStateOf<String?>(null) }
    var folderMenu by remember { mutableStateOf<SettingFolder?>(null) }
    // Which of the Reading theme page's two rows was tapped last: its preview shows that paper.
    var tappedPaperDark by rememberSaveable { mutableStateOf<Boolean?>(null) }
    // The typed sync password lives only here, never in the view model or a
    // saved state, so it can't survive the process or reach a log. It belongs
    // to one server and one attempt: switching the server or signing out clears it, and so
    // does a test that worked (the login is saved by then).
    var syncPassword by remember { mutableStateOf("") }
    LaunchedEffect(sync.setup?.server) { syncPassword = "" }
    LaunchedEffect(sync.setup?.username == null) {
        if (sync.setup?.username == null) syncPassword = ""
    }
    LaunchedEffect(sync.tested) {
        if (sync.tested?.failed == false) syncPassword = ""
    }
    // Same rule for Storyteller's API token / password: kept only in screen state.
    var storytellerSecret by remember { mutableStateOf("") }
    LaunchedEffect(storyteller.authMode) { storytellerSecret = "" }
    LaunchedEffect(storyteller.setup?.signedIn) { storytellerSecret = "" }
    LaunchedEffect(storyteller.tested) {
        if (storyteller.tested?.failed == false) storytellerSecret = ""
    }

    LaunchedEffect(mark?.token) {
        val active = mark ?: return@LaunchedEffect
        val index = data.rows.indexOfFirst { it.id == active.rowId }
        if (index < 0) {
            actions.onMarkFinished(active)
            return@LaunchedEffect
        }
        val leading = if (page == SettingsPage.Root) 1 else 0
        listState.scrollToItem(index + leading)
        // A pinned preview covers the top of the list; bring the row out from under it.
        data.rows.take(index).lastOrNull { it is SettingPreview }?.let { pinned ->
            listState.layoutInfo.visibleItemsInfo.firstOrNull { it.key == pinned.id }
                ?.let { listState.scrollBy(-it.size.toFloat()) }
        }
        val row = data.rows[index]
        val value = row.searchValue(strings)
        announcement = listOf(row.name.resolve(strings), value).filter { it.isNotBlank() }.joinToString(", ")
        tintRowId = active.rowId
        withFrameNanos { }
        if (reducedMotion) {
            tintAlpha.snapTo(1f)
            delay(MARK_MS.toLong())
            tintAlpha.snapTo(0f)
        } else {
            tintAlpha.snapTo(1f)
            tintAlpha.animateTo(0f, tween(MARK_MS, easing = CubicBezierEasing(0f, 0f, 0.58f, 1f)))
        }
        tintRowId = null
        actions.onMarkFinished(active)
    }
    AccessibilityAnnouncement(announcement)

    BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding(), contentAlignment = Alignment.TopCenter) {
        val gutter = Layout.gutter(maxWidth.coerceAtMost(640.dp))
        val pinPaperPreview = maxHeight >= 360.dp
        Column(Modifier.widthIn(max = 640.dp).fillMaxSize()) {
            VersoHeader(data.title.resolve(strings), tr("library-back"), actions.onBack) {
                if (page != SettingsPage.Root) {
                    IconButton(onClick = actions.onOpenSearch, modifier = controlTarget) {
                        Icon(VersoIcons.Search, contentDescription = tr("settings-search"))
                    }
                }
            }
            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxWidth().weight(1f),
                contentPadding = PaddingValues(start = gutter, end = gutter, bottom = Space.xl),
            ) {
                if (page == SettingsPage.SkippedFiles) {
                    val failures = discovery.scan.failures
                    val failed = discovery.scan.failed
                    if (failures.isEmpty()) {
                        item(key = "skipped-empty", contentType = "skipped-empty") {
                            Text(
                                text = tr("discovery-skipped-none"),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(top = Space.l),
                            )
                        }
                    } else {
                        if (failed > failures.size) {
                            item(key = "skipped-more", contentType = "skipped-more") {
                                Text(
                                    text = tr(
                                        "discovery-skipped-more",
                                        mapOf(
                                            "shown" to failures.size.toString(),
                                            "total" to failed.toString(),
                                        ),
                                    ),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.padding(top = Space.m, bottom = Space.xs),
                                )
                            }
                        }
                        items(failures, key = { "${it.authority}/${it.id}" }, contentType = { "failure" }) { failure ->
                            SkippedFailureRow(failure)
                        }
                    }
                } else if ((settings == null || (page == SettingsPage.Text && limits == null)) && data.rows.isEmpty()) {
                    item(key = "loading", contentType = "loading") {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(top = Space.l),
                            verticalArrangement = Arrangement.spacedBy(Space.m),
                        ) {
                            Text(
                                text = tr("reader-settings-loading"),
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                        }
                    }
                } else {
                    if (page == SettingsPage.Root) {
                        item(key = "search-opener", contentType = "search-opener") {
                            SettingsSearchOpener(
                                Modifier.padding(top = 2.dp, bottom = Space.s),
                                onClick = actions.onOpenSearch,
                            )
                        }
                    }
                    data.rows.forEachIndexed { index, row ->
                        if (row is SettingPreview) {
                            if (settings != null) {
                                val fields = listOf(settings.headerField, settings.footerLeftField, settings.footerRightField)
                                val previewContent: @Composable () -> Unit = {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .background(MaterialTheme.colorScheme.background),
                                    ) {
                                        if (row.id == SettingIds.TextPreview) {
                                            TextPreview(
                                                settings = settings,
                                                draft = textDraft,
                                                preview = textPreview,
                                                fonts = fonts,
                                                appDark = appDark,
                                            )
                                        } else if (row.id == SettingIds.PaperPreview) {
                                            val paper = settings.readingTheme(tappedPaperDark ?: appDark)
                                            Column {
                                                TextPreview(
                                                    settings = settings,
                                                    draft = null,
                                                    preview = null,
                                                    fonts = fonts,
                                                    appDark = appDark,
                                                    paper = paper,
                                                    scrollSample = pinPaperPreview,
                                                )
                                                Text(
                                                    text = tr("settings-paper-preview", mapOf("name" to tr(paper.nameKey()))),
                                                    style = MaterialTheme.typography.bodySmall,
                                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                    modifier = Modifier.padding(bottom = Space.xs),
                                                )
                                            }
                                        } else if (row.id == SettingIds.HighlightPreview) {
                                            HighlightsPreview(settings = settings, fonts = fonts, appDark = appDark)
                                        } else {
                                            PageLayoutPreview(
                                                settings = settings,
                                                draft = marginDraft,
                                                preview = preview,
                                                fonts = fonts,
                                                appDark = appDark,
                                                viewport = display?.viewport(),
                                                clockText = if (ReaderBarField.Clock in fields) display?.clockText().orEmpty() else "",
                                                batteryPercent = if (ReaderBarField.Battery in fields) display?.batteryPercent() else null,
                                            )
                                        }
                                    }
                                }
                                // Leave room below the header and sample for a row of papers in split screen.
                                if (row.id == SettingIds.PaperPreview && !pinPaperPreview) {
                                    item(key = row.id, contentType = row::class) { previewContent() }
                                } else {
                                    stickyHeader(key = row.id, contentType = row::class) { previewContent() }
                                }
                            }
                        } else {
                            item(key = row.id, contentType = row::class) {
                                val tinted = row.id == tintRowId
                                val tint = if (tinted) Modifier.drawBehind {
                                    drawRoundRect(
                                        color = tintColor.copy(alpha = tintAlpha.value),
                                        topLeft = Offset(-10.dp.toPx(), 0f),
                                        size = Size(size.width + 20.dp.toPx(), size.height),
                                        cornerRadius = CornerRadius(Layout.controlCorner.toPx()),
                                    )
                                } else Modifier
                                Column {
                                    Column(Modifier.fillMaxWidth().then(tint)) {
                                        if (row is SettingChoice && row.look == ChoiceLook.PaperPreviews) {
                                            val dark = row.id == SettingIds.PaperDark
                                            PaperSection(row, inUse = dark == appDark, gutter = gutter) {
                                                tappedPaperDark = dark
                                                actions.onChoice(row.id, it.settingValue())
                                            }
                                        } else SettingRowView(
                                            row = row,
                                            actions = actions,
                                            onFolderMenu = { folderMenu = it },
                                            password = syncPassword,
                                            onPassword = {
                                                syncPassword = it
                                                actions.onField(SettingIds.SyncPassword, "")
                                            },
                                            focus = focus,
                                            onFocusShown = onFocusShown,
                                            storytellerSecret = storytellerSecret,
                                            onStorytellerSecret = { id, value ->
                                                storytellerSecret = value
                                                actions.onField(id, "")
                                            },
                                            storytellerFocus = storytellerFocus,
                                            onStorytellerFocusShown = onStorytellerFocusShown,
                                        )
                                    }
                                    if (row is SettingPageRow && index != data.rows.lastIndex) {
                                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if (sync.readestSheet) ReadestSignInSheet(sync.status.readest, actions)
    folderMenu?.let { row ->
        VersoSheet(
            title = row.name.resolve(strings),
            closeLabel = tr("common-close"),
            onDismiss = { folderMenu = null },
        ) {
            if (row.canReconnect) {
                VersoRow(
                    title = tr("discovery-folder-reconnect"),
                    icon = VersoIcons.Refresh,
                    showArrow = false,
                    onClick = {
                        folderMenu = null
                        actions.onReconnectFolder(row.folder)
                    },
                )
            }
            VersoRow(
                title = tr("discovery-folder-unlink"),
                icon = VersoIcons.Trash,
                showArrow = false,
                onClick = {
                    folderMenu = null
                    actions.onUnlinkFolder(row.folder)
                },
            )
        }
    }
}

/** The Readest device-code sign-in: the code, where to enter it, and the wait. */
@Composable
private fun ReadestSignInSheet(readest: ReadestSignIn, actions: SettingsActions) {
    val strings = LocalStrings.current
    VersoSheet(
        title = tr("sync-readest-sheet-title"),
        closeLabel = tr("common-close"),
        onDismiss = { actions.onAction(SettingIds.SyncReadestDismiss) },
    ) {
        when (readest) {
            is ReadestSignIn.Code -> {
                Text(tr("sync-readest-sheet-body", mapOf("link" to readest.link)))
                Text(
                    text = readest.code,
                    style = MaterialTheme.typography.headlineMedium.copy(
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 0.08.em,
                    ),
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(vertical = Space.s),
                )
                Text(
                    text = tr("sync-readest-waiting"),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                VersoButton(
                    label = tr("sync-readest-open"),
                    icon = VersoIcons.ExternalLink,
                    onClick = { actions.onOpenLink(readest.link) },
                )
            }
            is ReadestSignIn.Failed -> Text(syncProblemText(readest.problem, SyncServer.Readest).resolve(strings))
            else -> Text(tr("sync-readest-asking"))
        }
    }
}

/**
 * Tracks local text edits for a non-secret field backed by an asynchronous
 * StateFlow so rapid input doesn't lose characters to stale echoes, while
 * genuine external changes (saved setup load, server switch, sign-out) apply.
 */
internal class FieldTextSync(initial: String) {
    var text: String = initial
        private set
    private var lastExternal: String = initial
    private val pending = ArrayDeque<String>()

    fun onLocalEdit(newValue: String): String {
        text = newValue
        pending.addLast(newValue)
        return newValue
    }

    fun onExternalValue(external: String): String {
        if (external == lastExternal) return text
        lastExternal = external
        val index = pending.indexOf(external)
        if (index >= 0) {
            repeat(index + 1) { pending.removeFirst() }
            return text
        }
        pending.clear()
        text = external
        return text
    }
}

/** The typed fields of the Server and Storyteller pages; secrets live in the screen's own state. */
@Composable
private fun SyncFieldRow(
    row: SettingField,
    password: String,
    onPassword: (String) -> Unit,
    focus: Pair<SyncField, Long>?,
    onFocusShown: (Long) -> Unit,
    storytellerSecret: String,
    onStorytellerSecret: (String, String) -> Unit,
    storytellerFocus: Pair<StorytellerField, Long>?,
    onStorytellerFocusShown: (Long) -> Unit,
    actions: SettingsActions,
) {
    val strings = LocalStrings.current
    val isStoryteller = row.id == SettingIds.StorytellerAddress ||
        row.id == SettingIds.StorytellerUsername ||
        row.id == SettingIds.StorytellerToken ||
        row.id == SettingIds.StorytellerPassword
    val fieldSync = if (!row.secret) remember(row.id) { FieldTextSync(row.value) } else null
    var localValue by remember(row.id) { mutableStateOf(row.value) }
    if (fieldSync != null) {
        val synced = fieldSync.onExternalValue(row.value)
        if (synced != localValue) localValue = synced
    }
    val requester = remember { FocusRequester() }
    if (isStoryteller) {
        val field = when (row.id) {
            SettingIds.StorytellerAddress -> StorytellerField.Address
            SettingIds.StorytellerUsername -> StorytellerField.Username
            SettingIds.StorytellerToken -> StorytellerField.Token
            else -> StorytellerField.Password
        }
        val token = storytellerFocus?.takeIf { it.first == field }?.second
        LaunchedEffect(token) {
            if (token != null) {
                requester.requestFocus()
                onStorytellerFocusShown(token)
            }
        }
    } else {
        val field = when (row.id) {
            SettingIds.SyncAddress -> SyncField.Address
            SettingIds.SyncUsername -> SyncField.Username
            else -> SyncField.Password
        }
        val token = focus?.takeIf { it.first == field }?.second
        LaunchedEffect(token) {
            if (token != null) {
                requester.requestFocus()
                onFocusShown(token)
            }
        }
    }
    OutlinedTextField(
        value = when {
            !row.secret -> localValue
            isStoryteller -> storytellerSecret
            else -> password
        },
        onValueChange = {
            when {
                !row.secret -> {
                    localValue = fieldSync!!.onLocalEdit(it)
                    actions.onField(row.id, it)
                }
                isStoryteller -> onStorytellerSecret(row.id, it)
                else -> onPassword(it)
            }
        },
        modifier = Modifier.fillMaxWidth().padding(top = Space.s).focusRequester(requester),
        singleLine = true,
        label = { Text(row.name.resolve(strings)) },
        placeholder = row.placeholder?.let { text -> { Text(text.resolve(strings)) } },
        visualTransformation = if (row.secret) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(
            keyboardType = when {
                row.secret -> KeyboardType.Password
                row.id == SettingIds.SyncAddress || row.id == SettingIds.StorytellerAddress -> KeyboardType.Uri
                else -> KeyboardType.Text
            },
            autoCorrectEnabled = false,
            capitalization = KeyboardCapitalization.None,
            imeAction = ImeAction.Done,
        ),
        keyboardActions = KeyboardActions(
            onDone = {
                if (isStoryteller) {
                    actions.onStorytellerSignIn(storytellerSecret)
                } else {
                    actions.onSyncTest(password)
                }
            },
        ),
        supportingText = row.hint?.let { text -> { Text(text.resolve(strings)) } },
        shape = Layout.controlShape,
    )
}

@Composable
private fun SkippedFailureRow(failure: LinkedFailure) {
    val strings = LocalStrings.current
    val name = safeDisplayName(failure.name).ifBlank { strings.t("discovery-unnamed-file") }
    val spec = importErrorSpec(failure.error)
    val reason = if (spec.args.isEmpty()) strings.t(spec.id) else strings.fmt(spec.id, spec.args)
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.rowHeight(true)).padding(vertical = Space.s),
        horizontalArrangement = Arrangement.spacedBy(Layout.gap),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(VersoIcons.File, null, tint = MaterialTheme.colorScheme.primary)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = isolateBidi(name),
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = reason,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
}

private const val MARK_MS = 1500

@Composable
private fun SettingRowView(
    row: SettingRow,
    actions: SettingsActions,
    onFolderMenu: (SettingFolder) -> Unit,
    password: String,
    onPassword: (String) -> Unit,
    focus: Pair<SyncField, Long>?,
    onFocusShown: (Long) -> Unit,
    storytellerSecret: String,
    onStorytellerSecret: (String, String) -> Unit,
    storytellerFocus: Pair<StorytellerField, Long>?,
    onStorytellerFocusShown: (Long) -> Unit,
) {
    val strings = LocalStrings.current
    when (row) {
        is SettingPageRow -> {
            VersoRow(
                title = row.name.resolve(strings),
                hint = (row.value ?: row.hint)?.resolve(strings),
                icon = row.icon?.vector(),
                alert = row.alert,
                onClick = {
                    when (val target = row.target) {
                        is SettingsTarget.Page -> actions.onOpenPage(target.page)
                        SettingsTarget.Dictionaries -> actions.onOpenDictionaries()
                    }
                },
            )
        }
        is SettingField -> SyncFieldRow(
            row = row,
            password = password,
            onPassword = onPassword,
            focus = focus,
            onFocusShown = onFocusShown,
            storytellerSecret = storytellerSecret,
            onStorytellerSecret = onStorytellerSecret,
            storytellerFocus = storytellerFocus,
            onStorytellerFocusShown = onStorytellerFocusShown,
            actions = actions,
        )
        is SettingSwitch -> {
            VersoToggle(
                title = row.name.resolve(strings),
                checked = row.checked,
                hint = row.hint?.resolve(strings),
                icon = row.icon?.vector(),
                enabled = row.enabled,
                onChange = { actions.onToggle(row.id, it) },
            )
        }
        is SettingChoice -> ChoiceRow(row, strings, actions)
        is SettingSelect -> SelectRow(row, strings, actions)
        is SettingPreview -> Unit
        is SettingRange -> RangeRow(row, actions.onRange, actions.onRangePreview, actions.onRangeDropped)
        is SettingStepper -> {
            VersoStepper(
                label = row.name.resolve(strings),
                value = row.value,
                range = row.min..row.max,
                valueText = { current ->
                    tr(row.valueKey, mapOf(row.valueArg to row.shown(current)))
                },
                shownValue = row::shown,
                decreaseLabel = tr("reader-settings-smaller"),
                increaseLabel = tr("reader-settings-larger"),
                onStep = { delta -> actions.onStep(row.id, delta * row.step) },
                modifier = Modifier.padding(top = Space.s, bottom = Space.xs),
            )
        }
        is SettingHeading -> VersoSection(row.name.resolve(strings))
        is SettingNote -> Text(
            text = row.name.resolve(strings),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(vertical = Space.s),
        )
        is SettingParagraph -> Text(
            text = row.name.resolve(strings),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.fillMaxWidth().padding(top = Space.s, bottom = Space.m),
        )
        is SettingInfo -> {
            Row(
                modifier = Modifier.fillMaxWidth().heightIn(min = Layout.rowHeight(true)).padding(vertical = Space.s),
                horizontalArrangement = Arrangement.spacedBy(Layout.gap),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                row.icon?.let { Icon(it.vector(), null, tint = MaterialTheme.colorScheme.primary) }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(row.name.resolve(strings), style = MaterialTheme.typography.titleMedium)
                    Text(
                        row.value.resolve(strings),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    row.hint?.let {
                        Text(
                            it.resolve(strings),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
        is SettingLink -> VersoRow(
            title = row.name.resolve(strings),
            hint = row.hint?.resolve(strings),
            icon = row.icon?.vector(),
            onClick = { actions.onOpenLink(row.url) },
        )
        is SettingAction -> if (row.primary) {
            VersoButton(
                label = row.name.resolve(strings),
                enabled = row.enabled,
                icon = row.icon?.vector(),
                onClick = { actions.onAction(row.id) },
            )
        } else {
            VersoRow(
                title = row.name.resolve(strings),
                hint = (row.value ?: row.hint)?.resolve(strings),
                icon = row.icon?.vector(),
                enabled = row.enabled,
                showArrow = false,
                alert = row.alert,
                onClick = {
                    // Secret fields are kept only in screen state.
                    when (row.id) {
                        SettingIds.SyncTest -> actions.onSyncTest(password)
                        SettingIds.StorytellerSignIn -> actions.onStorytellerSignIn(storytellerSecret)
                        else -> actions.onAction(row.id)
                    }
                },
            )
        }
        is SettingFolder -> VersoRow(
            title = row.name.resolve(strings),
            hint = row.hint?.resolve(strings),
            icon = VersoIcons.Folder,
            action = RowAction(tr("discovery-folder-actions")) { onFolderMenu(row) },
            onClick = { onFolderMenu(row) },
        )
    }
}

@Composable
private fun SelectRow(row: SettingSelect, strings: Strings, actions: SettingsActions) {
    var open by remember { mutableStateOf(false) }
    val selectedText = row.options.firstOrNull { it.value == row.selected }?.name?.resolve(strings) ?: row.selected
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.rowHeight(false)).padding(vertical = 2.dp),
        horizontalArrangement = Arrangement.spacedBy(Space.m),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = row.name.resolve(strings),
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.weight(1f),
        )
        Box {
            PressSurface(
                onClick = { open = true },
                shape = Layout.controlShape,
                color = MaterialTheme.colorScheme.secondaryContainer,
                contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                modifier = Modifier.heightIn(min = Layout.controlHeight).widthIn(max = 220.dp),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = Space.m),
                    horizontalArrangement = Arrangement.spacedBy(Space.s),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = selectedText,
                        style = MaterialTheme.typography.bodyMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    Icon(
                        imageVector = VersoIcons.ChevronRight,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp).graphicsLayer { rotationZ = 90f },
                    )
                }
            }
            DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                row.options.forEach { option ->
                    val selected = option.value == row.selected
                    DropdownMenuItem(
                        text = { Text(option.name.resolve(strings)) },
                        leadingIcon = if (selected) {
                            { Icon(VersoIcons.Check, contentDescription = null) }
                        } else {
                            null
                        },
                        onClick = {
                            open = false
                            actions.onChoice(row.id, option.value)
                        },
                    )
                }
            }
        }
    }
}

/** A slider row, also in the reader's Readaloud sheet. */
@Composable
internal fun RangeRow(
    row: SettingRange,
    onRange: (String, Int) -> Unit,
    onPreview: (String, Int) -> Unit = { _, _ -> },
    onDropped: () -> Unit = {},
) {
    val strings = LocalStrings.current
    VersoRange(
        label = row.name.resolve(strings),
        value = row.value.toFloat(),
        valueRange = row.min.toFloat()..row.max.toFloat(),
        step = row.step,
        valueText = { current -> tr(row.valueKey, mapOf(row.valueArg to row.snap(current).toString())) },
        onChange = { current -> onRange(row.id, row.snap(current)) },
        onDragging = { current -> onPreview(row.id, row.snap(current)) },
        onDropped = onDropped,
        enabled = row.enabled,
        hint = row.hint?.resolve(strings),
        modifier = Modifier.padding(top = Space.s, bottom = Space.xs),
    )
}

@Composable
private fun ChoiceRow(row: SettingChoice, strings: Strings, actions: SettingsActions) {
    val labels = row.options.associateWith { it.name.resolve(strings) }
    val select = { option: SettingChoiceOption -> actions.onChoice(row.id, option.value) }
    when {
        row.look == ChoiceLook.List -> {
            if (!row.bare) VersoSection(row.name.resolve(strings))
            Column(Modifier.fillMaxWidth().selectableGroup()) {
                row.options.forEachIndexed { index, option ->
                    val selected = option.value == row.selected
                    Row(
                        modifier = Modifier.fillMaxWidth().heightIn(min = Layout.rowHeight(option.hint != null))
                            .selectable(selected, role = Role.RadioButton, onClick = { select(option) })
                            .padding(vertical = Space.s),
                        horizontalArrangement = Arrangement.spacedBy(Layout.gap),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        option.icon?.let { Icon(it.vector(), null, tint = MaterialTheme.colorScheme.primary) }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(labels.getValue(option), style = MaterialTheme.typography.bodyLarge)
                            option.hint?.let {
                                Text(
                                    it.resolve(strings),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                        if (selected) {
                            Icon(VersoIcons.Check, null, tint = MaterialTheme.colorScheme.primary)
                        }
                    }
                    if (index != row.options.lastIndex) {
                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    }
                }
            }
        }
        row.look == ChoiceLook.ThemeCards -> {
            if (!row.bare) VersoSection(row.name.resolve(strings))
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val columns = if (maxWidth > 560.dp) 3 else 2
                val cellWidth = (maxWidth - 12.dp * (columns - 1)) / columns.toFloat()
                val sceneHeight = (cellWidth * 0.31f).coerceIn(90.dp, 156.dp)
                Column(
                    modifier = Modifier.fillMaxWidth().padding(top = Space.xs, bottom = Space.s).selectableGroup(),
                    verticalArrangement = Arrangement.spacedBy(Space.m),
                ) {
                    row.options.chunked(columns).forEach { rowOptions ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(Space.m),
                        ) {
                            rowOptions.forEach { option ->
                                val selected = option.value == row.selected
                                val palette = option.themeSample ?: AppearancePalette.Modern
                                val shape = Layout.cardShape
                                Column(
                                    modifier = Modifier.weight(1f).clip(shape)
                                        .background(
                                            if (selected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
                                            shape,
                                        )
                                        .border(
                                            if (selected) 2.dp else 1.dp,
                                            if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant,
                                            shape,
                                        )
                                        .selectable(selected, role = Role.RadioButton, onClick = { select(option) })
                                        .padding(start = Space.s, end = Space.s, top = Space.s, bottom = Space.m),
                                    horizontalAlignment = Alignment.CenterHorizontally,
                                ) {
                                    Box(
                                        modifier = Modifier.fillMaxWidth().heightIn(min = sceneHeight, max = sceneHeight)
                                            .clip(Layout.controlShape),
                                    ) {
                                        VersoScene(palette, Modifier.fillMaxSize())
                                        Text(
                                            text = "Verso",
                                            color = Color.White,
                                            style = MaterialTheme.typography.headlineSmall.copy(
                                                fontSize = 23.sp,
                                                lineHeight = 26.sp,
                                                letterSpacing = (-0.05).em,
                                                fontWeight = FontWeight.ExtraBold,
                                            ),
                                            modifier = Modifier.align(Alignment.BottomStart).padding(start = Space.m, bottom = Space.m),
                                        )
                                    }
                                    Text(
                                        labels.getValue(option),
                                        style = MaterialTheme.typography.bodySmall,
                                        color = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                                        textAlign = TextAlign.Center,
                                        modifier = Modifier.fillMaxWidth().padding(top = Space.m, start = 2.dp, end = 2.dp),
                                    )
                                }
                            }
                            repeat(columns - rowOptions.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                }
            }
        }
        row.look == ChoiceLook.TapZones -> {
            VersoSection(row.name.resolve(strings))
            val zoneLabels = row.options.associate { option ->
                val zone = tapZoneFromSettingValue(option.value) ?: TapZone.Standard
                zone to labels.getValue(option)
            }
            val selectedZone = tapZoneFromSettingValue(row.selected) ?: TapZone.Standard
            TapZonePreviewChoices(
                selected = selectedZone,
                label = { zone -> zoneLabels[zone].orEmpty() },
                onSelect = { zone -> actions.onChoice(row.id, zone.settingValue()) },
            )
        }
        row.look == ChoiceLook.HighlightColors -> {
            VersoControlLabel(row.name.resolve(strings), Modifier.padding(top = Space.s, bottom = Space.xs))
            ColorChoiceDots(row, { actions.onChoice(row.id, it) }, Modifier.padding(horizontal = Space.xs))
        }
        else -> {
            if (row.options.isEmpty()) return
            if (!row.bare) {
                VersoControlLabel(row.name.resolve(strings), Modifier.padding(top = Space.s, bottom = Space.xs))
            } else {
                Spacer(Modifier.padding(top = Space.xs))
            }
            VersoChoices(row.options, row.picked, labels::getValue, select)
        }
    }
}

/** A `ChoiceLook.PaperPreviews` row; [inUse] marks the one that applies while the app looks as it does now. */
@Composable
private fun PaperSection(row: SettingChoice, inUse: Boolean, gutter: Dp, onSelect: (Theme) -> Unit) {
    val strings = LocalStrings.current
    Row(
        modifier = Modifier.semantics(mergeDescendants = true) { heading() },
        horizontalArrangement = Arrangement.spacedBy(Space.s),
    ) {
        Box(Modifier.weight(1f, fill = false).alignByBaseline()) { VersoSection(row.name.resolve(strings)) }
        if (inUse) {
            Text(
                text = tr("settings-paper-in-use"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.alignByBaseline(),
            )
        }
    }
    PaperPreviewRow(
        selected = themeFromSettingValue(row.selected) ?: Theme.Light,
        darkFirst = row.id == SettingIds.PaperDark,
        label = { theme -> strings.t(theme.nameKey()) },
        onSelect = onSelect,
        gutter = gutter,
        modifier = Modifier.padding(bottom = Space.s),
    )
}

/** The dots of a `ChoiceLook.HighlightColors` row. */
@Composable
internal fun ColorChoiceDots(row: SettingChoice, onChoice: (String) -> Unit, modifier: Modifier = Modifier) {
    val strings = LocalStrings.current
    HighlightColorDots(
        selected = highlightColorFromSettingValue(row.selected),
        labels = { color -> row.options.firstOrNull { it.swatch == color }?.name?.resolve(strings).orEmpty() },
        onPick = { onChoice(it.settingValue()) },
        modifier = modifier,
        accent = row.options.firstOrNull { it.swatch == null }?.let { option ->
            AccentDot(option.name.resolve(strings)) { onChoice(option.value) }
        },
    )
}

internal fun SettingIcon.vector(): ImageVector = when (this) {
    SettingIcon.BookOpen -> VersoIcons.BookOpen
    SettingIcon.Typeface -> VersoIcons.Typeface
    SettingIcon.BookText -> VersoIcons.BookText
    SettingIcon.BookA -> VersoIcons.BookA
    SettingIcon.Palette -> VersoIcons.Palette
    SettingIcon.Languages -> VersoIcons.Languages
    SettingIcon.HelpCircle -> VersoIcons.HelpCircle
    SettingIcon.Info -> VersoIcons.Info
    SettingIcon.ScrollText -> VersoIcons.ScrollText
    SettingIcon.Heart -> VersoIcons.Heart
    SettingIcon.Sun -> VersoIcons.Sun
    SettingIcon.Moon -> VersoIcons.Moon
    SettingIcon.Smartphone -> VersoIcons.Smartphone
    SettingIcon.Monitor -> VersoIcons.Monitor
    SettingIcon.ExternalLink -> VersoIcons.ExternalLink
    SettingIcon.Library -> VersoIcons.Library
    SettingIcon.Folder -> VersoIcons.Folder
    SettingIcon.File -> VersoIcons.File
    SettingIcon.Refresh -> VersoIcons.Refresh
    SettingIcon.Trash -> VersoIcons.Trash
    SettingIcon.Close -> VersoIcons.Close
    SettingIcon.Chart -> VersoIcons.Chart
    SettingIcon.ArrowRight -> VersoIcons.ArrowRight
    SettingIcon.ArrowDownUp -> VersoIcons.ArrowDownUp
    SettingIcon.Highlighter -> VersoIcons.Highlighter
    SettingIcon.Goal -> VersoIcons.Goal
    SettingIcon.Cloud -> VersoIcons.Cloud
    SettingIcon.Message -> VersoIcons.Message
    SettingIcon.Globe -> VersoIcons.Globe
    SettingIcon.CircleCheck -> VersoIcons.CircleCheck
    SettingIcon.Headphones -> VersoIcons.Headphones
    SettingIcon.Settings -> VersoIcons.Settings
}
