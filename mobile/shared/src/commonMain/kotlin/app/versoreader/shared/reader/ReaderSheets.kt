package app.versoreader.shared.reader

import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Surface
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.SHORT_MS
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.design.HighlightColorDots
import app.versoreader.shared.design.Layout
import app.versoreader.shared.core.AnnotationItem
import app.versoreader.shared.core.ContentsEntry
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ReaderContents
import app.versoreader.shared.core.ReaderLayout
import app.versoreader.shared.core.ReaderPage
import app.versoreader.shared.core.ReaderPageWords
import app.versoreader.shared.core.ReadingDirection
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.VersoIcons as DesignIcons
import app.versoreader.shared.design.VersoControlLabel
import app.versoreader.shared.design.VersoRange
import app.versoreader.shared.design.VersoRow
import app.versoreader.shared.design.VersoSwap
import app.versoreader.shared.design.VersoToggle
import app.versoreader.shared.design.motionMillis
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.settings.SettingAction
import app.versoreader.shared.settings.SettingChoice
import app.versoreader.shared.settings.SettingIds
import app.versoreader.shared.settings.SettingNote
import app.versoreader.shared.settings.SettingRange
import app.versoreader.shared.settings.SettingSwitch
import app.versoreader.shared.settings.fixedCropFromSettingValue
import app.versoreader.shared.settings.fixedFitFromSettingValue
import app.versoreader.shared.settings.fixedLayoutFromSettingValue
import app.versoreader.shared.settings.fixedViewRows
import app.versoreader.shared.settings.resolve
import app.versoreader.shared.ui.VersoIcons

/** The contents, go-to and reading settings sheets over the reader page. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ReaderSheetsHost(
    sheet: ReaderSheet,
    state: ReaderUiState,
    annotations: ReaderAnnotationUi,
    /** The engine's ranges, steps and defaults for the quick sheet's size stepper. */
    limits: TextSettingsLimits?,
    quick: QuickSheetActions,
    onDismiss: () -> Unit,
    onGoTo: () -> Unit,
    onContentsEntry: (ContentsEntry) -> Unit,
    onContentsGroup: (Int) -> Unit,
    onContentsLeftOut: (ContentsEntry, Boolean) -> Unit,
    onContentsHideNotes: (Boolean) -> Unit,
    onGoToPage: (String) -> Boolean,
    onGoToPercent: (String) -> Boolean,
    onAllSettings: () -> Unit,
    onAppSettings: () -> Unit,
    onFixedViewChange: (FixedPageView) -> Unit,
    onFixedViewReset: () -> Unit,
    onOpenDirection: () -> Unit,
    onReadingDirection: (ReadingDirection) -> Unit,
    onOpenPageText: () -> Unit = {},
    onCopyPageText: () -> Unit = {},
    onSharePageText: () -> Unit = {},
    onOpenSelectText: () -> Unit = {},
    onSelectPageWord: (Int) -> Unit = {},
    onPaletteStyle: (HighlightStyle) -> Unit = {},
    onPaletteColor: (HighlightColor) -> Unit = {},
    onPaletteSave: () -> Unit = {},
    onAnnotationsExport: () -> Unit,
    onAnnotationSelect: (AnnotationItem) -> Unit,
    onAnnotationEditNote: (AnnotationItem) -> Unit,
    onAnnotationShare: (AnnotationItem) -> Unit,
    onAnnotationDelete: (AnnotationItem) -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    // The quick sheets leave the page above them readable, so a change can be judged.
    val quickSheet = sheet == ReaderSheet.Settings || sheet == ReaderSheet.View
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        scrimColor = if (quickSheet) {
            MaterialTheme.colorScheme.scrim.copy(alpha = .12f)
        } else {
            BottomSheetDefaults.ScrimColor
        },
        dragHandle = {
            if (quickSheet) {
                Surface(
                    Modifier.padding(vertical = Space.s).size(36.dp, 4.dp), shape = Layout.itemShape,
                    color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = .45f),
                ) {}
            } else {
                BottomSheetDefaults.DragHandle()
            }
        },
    ) {
        // A sheet's page opening from another (Go to, a reading setting) slides in
        // from the end, the sheet's height following it instead of stepping; the
        // same page again — state settling — never replays. Back takes the whole
        // sheet away the other way, as it did.
        val previous = remember { Previous(sheet) }
        val direction = remember(sheet) { sheetPageStep(previous.value, sheet) }
        SideEffect { previous.value = sheet }
        VersoSwap(
            target = sheet,
            modifier = Modifier.fillMaxWidth(),
            direction = direction,
        ) { page ->
            when (page) {
                ReaderSheet.Contents -> ContentsSheet(
                    contents = state.contents,
                    page = state.page?.page,
                    expanded = state.contentsExpanded,
                    exclusionError = state.exclusionError,
                    fixed = state.layout?.fixed == true,
                    annotations = annotations,
                    initialTab = ContentsTab.Contents,
                    onGoTo = onGoTo,
                    onEntry = onContentsEntry,
                    onGroup = onContentsGroup,
                    onLeftOut = onContentsLeftOut,
                    onHideNotes = onContentsHideNotes,
                    onAnnotationsExport = onAnnotationsExport,
                    onAnnotationSelect = onAnnotationSelect,
                    onAnnotationEditNote = onAnnotationEditNote,
                    onAnnotationShare = onAnnotationShare,
                    onAnnotationDelete = onAnnotationDelete,
                    onDismiss = onDismiss,
                )
                ReaderSheet.Annotations -> ContentsSheet(
                    contents = state.contents,
                    page = state.page?.page,
                    expanded = state.contentsExpanded,
                    exclusionError = state.exclusionError,
                    fixed = state.layout?.fixed == true,
                    annotations = annotations,
                    initialTab = ContentsTab.Annotations,
                    onGoTo = onGoTo,
                    onEntry = onContentsEntry,
                    onGroup = onContentsGroup,
                    onLeftOut = onContentsLeftOut,
                    onHideNotes = onContentsHideNotes,
                    onAnnotationsExport = onAnnotationsExport,
                    onAnnotationSelect = onAnnotationSelect,
                    onAnnotationEditNote = onAnnotationEditNote,
                    onAnnotationShare = onAnnotationShare,
                    onAnnotationDelete = onAnnotationDelete,
                    onDismiss = onDismiss,
                )
                ReaderSheet.GoTo -> GoToSheet(
                    layout = state.layout,
                    onGoToPage = onGoToPage,
                    onGoToPercent = onGoToPercent,
                    onDismiss = onDismiss,
                )
                ReaderSheet.Settings -> QuickSheet(
                    settings = state.settings,
                    appDark = state.appDark,
                    fixed = state.layout?.fixed == true,
                    limits = limits,
                    fonts = state.fonts,
                    publisherFonts = state.layout?.publisherFonts == true,
                    actions = quick,
                )
                ReaderSheet.View -> ViewSheet(
                    view = state.layout?.fixedView ?: state.settings?.fixedView ?: FixedPageView(),
                    customized = state.layout?.fixedCustomized == true,
                    settings = state.settings,
                    limits = limits,
                    onBrightnessChange = quick.onBrightnessChange,
                    onBrightnessPreview = quick.onBrightnessPreview,
                    onChange = onFixedViewChange,
                    onReset = onFixedViewReset,
                    onDismiss = onDismiss,
                )
                ReaderSheet.More -> MoreSheet(
                    layout = state.layout,
                    pageTextStatus = resolveAccessiblePageContent(
                        page = state.page?.page,
                        pageText = state.pageText,
                        fallbackRtl = state.layout?.rtl == true,
                    ).status,
                    onSelectText = onOpenSelectText,
                    onDirection = onOpenDirection,
                    onPageText = onOpenPageText,
                    onReadingSettings = onAllSettings,
                    onAppSettings = onAppSettings,
                    onDismiss = onDismiss,
                )
                ReaderSheet.Direction -> DirectionSheet(
                    layout = state.layout,
                    onChoose = onReadingDirection,
                    onDismiss = onDismiss,
                )
                ReaderSheet.PageText -> PageTextSheet(
                    content = resolveAccessiblePageContent(
                        page = state.page?.page,
                        pageText = state.pageText,
                        fallbackRtl = state.layout?.rtl == true,
                    ),
                    pageLabel = state.page?.page?.label.orEmpty(),
                    onCopy = onCopyPageText,
                    onShare = onSharePageText,
                    onDismiss = onDismiss,
                )
                ReaderSheet.SelectText -> SelectTextSheet(
                    page = state.page?.page,
                    pageWords = state.pageWords,
                    rtl = state.layout?.rtl == true,
                    onSelectWord = onSelectPageWord,
                    onDismiss = onDismiss,
                )
                ReaderSheet.HighlightPalette -> HighlightPaletteSheet(
                    palette = annotations.palette,
                    canSave = annotations.selection?.canSave == true,
                    onStyle = onPaletteStyle,
                    onColor = onPaletteColor,
                    onSave = onPaletteSave,
                    onDismiss = onDismiss,
                )
            }
        }
    }
}

/** The sheet's page as it sits in the stack: a page opened from another is one deeper. */
private fun sheetPageDepth(sheet: ReaderSheet): Int = when (sheet) {
    ReaderSheet.GoTo, ReaderSheet.Direction, ReaderSheet.PageText,
    ReaderSheet.SelectText -> 1
    else -> 0
}

/** Which side a new page comes in from: +1 for a deeper page, -1 back, 0 for the same depth. */
internal fun sheetPageStep(from: ReaderSheet, to: ReaderSheet): Int =
    (sheetPageDepth(to) - sheetPageDepth(from)).coerceIn(-1, 1)

/** The value a swap last showed, so a new one can come in from its own side. */
private class Previous<T>(var value: T)

/**
 * The highlight palette (a hold on Highlight): five colours and three
 * styles, the remembered pick; the button saves the selection with it.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun HighlightPaletteSheet(
    palette: ReaderHighlightPalette?,
    canSave: Boolean,
    onStyle: (HighlightStyle) -> Unit,
    onColor: (HighlightColor) -> Unit,
    onSave: () -> Unit,
    onDismiss: () -> Unit,
) {
    if (palette == null) return
    val labels = HighlightColor.entries.associateWith { tr(colorLabel(it)) }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = Space.xl)
            .padding(bottom = Space.xl),
        verticalArrangement = Arrangement.spacedBy(Space.m),
    ) {
        SheetHeader(tr("reader-highlight-palette-title"), onDismiss)
        HighlightColorDots(
            selected = palette.color,
            labels = { labels.getValue(it) },
            onPick = onColor,
        )
        FlowRow(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(Space.s),
            verticalArrangement = Arrangement.spacedBy(Space.xs),
        ) {
            HighlightStyle.entries.forEach { style ->
                FilterChip(
                    shape = Layout.controlShape,
                    modifier = Modifier.heightIn(min = Layout.controlHeight),
                    selected = palette.style == style,
                    onClick = { onStyle(style) },
                    label = { Text(tr(styleLabel(style)), maxLines = 1) },
                )
            }
        }
        Button(shape = Layout.controlShape, onClick = onSave, enabled = canSave, modifier = Modifier.fillMaxWidth().padding(top = Space.xs)) {
            Text(tr("reader-selection-highlight"))
        }
    }
}

@Composable
private fun SheetHeader(title: String, onDismiss: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(bottom = Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.weight(1f),
        )
        IconButton(onClick = onDismiss) {
            Icon(VersoIcons.Close, contentDescription = tr("common-close"))
        }
    }
}

private enum class ContentsTab { Contents, Annotations }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ContentsSheet(
    contents: ReaderContents?,
    page: ReaderPage?,
    expanded: Set<Int>,
    exclusionError: ReaderExclusionError?,
    fixed: Boolean,
    annotations: ReaderAnnotationUi,
    initialTab: ContentsTab,
    onGoTo: () -> Unit,
    onEntry: (ContentsEntry) -> Unit,
    onGroup: (Int) -> Unit,
    onLeftOut: (ContentsEntry, Boolean) -> Unit,
    onHideNotes: (Boolean) -> Unit,
    onAnnotationsExport: () -> Unit,
    onAnnotationSelect: (AnnotationItem) -> Unit,
    onAnnotationEditNote: (AnnotationItem) -> Unit,
    onAnnotationShare: (AnnotationItem) -> Unit,
    onAnnotationDelete: (AnnotationItem) -> Unit,
    onDismiss: () -> Unit,
) {
    var tab by remember(initialTab) { mutableStateOf(initialTab) }
    // Each tab's list keeps its place across a pick; the sheet's height follows
    // the swap below instead of stepping between the two pages.
    // Keyed so a list that loads after the sheet opens still starts at the entry being read.
    val contentsList = key(contents?.entries.isNullOrEmpty()) {
        rememberLazyListState(
            initialFirstVisibleItemIndex = contentsStartRow(
                contents?.entries.orEmpty(),
                expanded,
                contentsCurrentIndex(contents, page),
            ),
        )
    }
    val annotationsList = rememberLazyListState()
    // A picked tab comes in from its own side: the tab to the end slides in from
    // the end, the one to the start from the start.
    val previous = remember { Previous(tab) }
    val direction = remember(tab) { (tab.ordinal - previous.value.ordinal).coerceIn(-1, 1) }
    SideEffect { previous.value = tab }
    val canExport = annotations.annotations?.canExport == true && !annotations.exporting
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = Space.xl)
            .padding(bottom = Space.xl),
    ) {
        // At large text a long name shrinks rather than lose letters.
        val tabName: @Composable (String) -> Unit = { name ->
            val style = LocalTextStyle.current
            Text(
                name,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                autoSize = TextAutoSize.StepBased(minFontSize = 10.sp, maxFontSize = style.fontSize),
            )
        }
        val tabs: @Composable (Modifier) -> Unit = { modifier ->
            PrimaryTabRow(
                selectedTabIndex = tab.ordinal,
                modifier = modifier,
                containerColor = Color.Transparent,
            ) {
                Tab(
                    selected = tab == ContentsTab.Contents,
                    onClick = { tab = ContentsTab.Contents },
                    text = { tabName(tr("reader-contents")) },
                )
                Tab(
                    selected = tab == ContentsTab.Annotations,
                    onClick = { tab = ContentsTab.Annotations },
                    text = { tabName(tr("reader-annotations")) },
                )
            }
        }
        // Beside the buttons, large text would cut both tab names to a few letters.
        val tabsBelow = LocalDensity.current.fontScale > 1.3f
        Row(
            modifier = Modifier.fillMaxWidth().padding(bottom = Space.s),
            horizontalArrangement = Arrangement.End,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (!tabsBelow) tabs(Modifier.weight(1f))
            if (tab == ContentsTab.Contents) {
                IconButton(onClick = onGoTo) {
                    Icon(VersoIcons.GoTo, contentDescription = tr("reader-go-to"))
                }
            }
            if (tab == ContentsTab.Annotations) {
                TextButton(shape = Layout.controlShape, onClick = onAnnotationsExport, enabled = canExport) {
                    Text(tr("reader-annotations-export"))
                }
            }
            IconButton(onClick = onDismiss) {
                Icon(VersoIcons.Close, contentDescription = tr("common-close"))
            }
        }
        if (tabsBelow) tabs(Modifier.fillMaxWidth().padding(bottom = Space.s))
        VersoSwap(
            target = tab,
            modifier = Modifier.fillMaxWidth(),
            direction = direction,
        ) { shown ->
            when (shown) {
                ContentsTab.Contents -> ContentsTabContent(
                    contents = contents,
                    page = page,
                    expanded = expanded,
                    exclusionError = exclusionError,
                    fixed = fixed,
                    listState = contentsList,
                    onEntry = onEntry,
                    onGroup = onGroup,
                    onLeftOut = onLeftOut,
                    onHideNotes = onHideNotes,
                )
                ContentsTab.Annotations -> AnnotationsTabContent(
                    ui = annotations,
                    listState = annotationsList,
                    onSelect = onAnnotationSelect,
                    onEditNote = onAnnotationEditNote,
                    onShare = onAnnotationShare,
                    onDelete = onAnnotationDelete,
                )
            }
        }
    }
}

@Composable
private fun ContentsTabContent(
    contents: ReaderContents?,
    page: ReaderPage?,
    expanded: Set<Int>,
    exclusionError: ReaderExclusionError?,
    fixed: Boolean,
    /** The list's place, held by the sheet so picking the other tab doesn't drop it. */
    listState: LazyListState,
    onEntry: (ContentsEntry) -> Unit,
    onGroup: (Int) -> Unit,
    onLeftOut: (ContentsEntry, Boolean) -> Unit,
    onHideNotes: (Boolean) -> Unit,
) {
    val entries = contents?.entries.orEmpty()
    val currentIndex = remember(contents, page) { contentsCurrentIndex(contents, page) }
    // A fold or unfold fades the rows it adds or drops and shifts the ones below.
    // Reduced motion leaves them off entirely: a zero-length spec still keeps the
    // dropped row drawn while its fade runs.
    val reducedMotion = LocalReducedMotion.current
    val rowMotion = motionMillis(reducedMotion, STANDARD_MS) > 0
    val fadeMs = motionMillis(reducedMotion, SHORT_MS)
    val shiftMs = motionMillis(reducedMotion, STANDARD_MS)
    val pending = contents == null || contents.pending
    // One root: the swap stacks what it is given, and a notice would cover the rows.
    Column(modifier = Modifier.fillMaxWidth()) {
        if (exclusionError != null) {
            val spec = readerExclusionSpec(exclusionError)
            Text(
                text = if (spec.args.isEmpty()) tr(spec.id) else tr(spec.id, spec.args),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(bottom = Space.s),
            )
        }
        if (pending) {
            Text(
                text = tr("reader-contents-loading"),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(bottom = Space.s),
            )
            LinearProgressIndicator(modifier = Modifier.fillMaxWidth().padding(bottom = Space.s))
        }
        if (entries.isEmpty()) {
            if (!pending) {
                Text(
                    text = tr("reader-contents-empty"),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(vertical = Space.xl),
                )
            }
        } else {
            // Every row takes it, or the ones without would jump ahead of the rest.
            fun LazyItemScope.moving(): Modifier = if (rowMotion) {
                Modifier.animateItem(
                    fadeInSpec = tween(fadeMs),
                    placementSpec = tween(shiftMs),
                    fadeOutSpec = tween(fadeMs),
                )
            } else {
                Modifier
            }
            LazyColumn(
                state = listState,
                // The sheet's height follows a fold, and the leaving rows are clipped
                // to it rather than drawn over the note below.
                modifier = Modifier.fillMaxWidth()
                    .then(if (rowMotion) Modifier.animateContentSize(tween(shiftMs)) else Modifier)
                    .heightIn(max = 480.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                items(visibleContentsRows(entries, expanded), key = { it }) { index ->
                    val entry = entries[index]
                    Column(modifier = moving()) {
                        if (entry.parent == null) {
                            HorizontalDivider(
                                color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f),
                            )
                        }
                        ContentsEntryRow(
                            entry = entry,
                            depth = contentsDepth(entries, index),
                            open = index in expanded,
                            current = index == currentIndex,
                            currentInside = currentIndex != null && contentsInside(entries, index, currentIndex),
                            muted = !contentsRowCounted(entries, index),
                            canExclude = contentsOffersExclusions(contents, fixed),
                            onEntry = onEntry,
                            onGroup = { onGroup(index) },
                            onLeftOut = onLeftOut,
                        )
                    }
                }
                if (contentsShowsNotesSwitch(contents, fixed)) {
                    item(key = "notes-switch") {
                        Box(moving()) {
                            ContentsNotesSwitch(
                                checked = contents?.hideNotes == true,
                                onCheckedChange = onHideNotes,
                            )
                        }
                    }
                }
                if (!fixed) {
                    item(key = "counted") {
                        Text(
                            text = tr("reader-contents-counted", (contents?.mainPages ?: 0).toLong()),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = moving().padding(start = Space.s, end = Space.s, top = Space.m, bottom = Space.s),
                        )
                    }
                }
            }
        }
    }
}

/** Whether the sheet shows the book's marked-notes switch: the book has marked notes and no fixed pages. */
internal fun contentsShowsNotesSwitch(contents: ReaderContents?, fixed: Boolean): Boolean =
    !fixed && contents?.hideNotesAvailable == true

/** Whether the sheet offers Leave out / Count in: fixed pages have no exclusions. */
internal fun contentsOffersExclusions(contents: ReaderContents?, fixed: Boolean): Boolean =
    !fixed && !contents?.entries.isNullOrEmpty()

/** The entry indices a contents list shows: each entry whose ancestors are all unfolded. */
internal fun visibleContentsRows(entries: List<ContentsEntry>, expanded: Set<Int>): List<Int> {
    val shown = mutableListOf<Int>()
    for ((index, entry) in entries.withIndex()) {
        var parent = entry.parent
        var visible = true
        while (parent != null) {
            if (parent !in expanded || parent !in entries.indices) {
                visible = false
                break
            }
            parent = entries[parent].parent
        }
        if (visible) shown += index
    }
    return shown
}

/** The entry being read in [contents], or null when they don't match [page]'s layout. */
internal fun contentsCurrentIndex(contents: ReaderContents?, page: ReaderPage?): Int? {
    if (contents == null || page == null || contents.generation != page.generation) return null
    return contents.entries.indexOfLast { it.page <= page.page }.takeIf { it >= 0 }
}

/** The row the list opens at: the entry being read, with two rows above it for context. */
internal fun contentsStartRow(entries: List<ContentsEntry>, expanded: Set<Int>, current: Int?): Int {
    if (current == null) return 0
    return (visibleContentsRows(entries, expanded).indexOfLast { it <= current } - 2).coerceAtLeast(0)
}

/** How many ancestors [index] has; entries are indented one step per level. */
internal fun contentsDepth(entries: List<ContentsEntry>, index: Int): Int {
    var depth = 0
    var parent = entries.getOrNull(index)?.parent
    while (parent != null && depth <= entries.size) {
        depth += 1
        parent = entries.getOrNull(parent)?.parent
    }
    return depth
}

/** Whether [ancestor] holds [index] or one of its ancestors. */
internal fun contentsInside(entries: List<ContentsEntry>, ancestor: Int, index: Int): Boolean {
    var parent: Int? = index
    var steps = 0
    while (parent != null && steps <= entries.size) {
        if (parent == ancestor) return true
        parent = entries.getOrNull(parent)?.parent
        steps += 1
    }
    return false
}

/**
 * Whether a row is muted: a chapter is muted when its page is left out, a
 * part when none of the entries under it counts (the prototype's rule).
 */
internal fun contentsRowCounted(entries: List<ContentsEntry>, index: Int): Boolean {
    val entry = entries[index]
    if (!entry.hasChildren) return entry.counted
    for (i in entries.indices) {
        if (i != index && contentsInside(entries, index, i) && entries[i].counted) return true
    }
    return false
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ContentsEntryRow(
    entry: ContentsEntry,
    depth: Int,
    open: Boolean,
    current: Boolean,
    currentInside: Boolean,
    muted: Boolean,
    canExclude: Boolean,
    onEntry: (ContentsEntry) -> Unit,
    onGroup: () -> Unit,
    onLeftOut: (ContentsEntry, Boolean) -> Unit,
) {
    var menuOpen by remember { mutableStateOf(false) }
    val indent = depth.coerceIn(0, 5) * 28
    val ink = if (muted) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface
    val actionLabel = tr(if (entry.leftOut) "reader-contents-count-in" else "reader-contents-leave-out")
    val leftOutLabel = tr("reader-contents-left-out")
    Box {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = Layout.touchTarget)
                .clip(Layout.itemShape)
                .background(
                    if (current) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent,
                )
                .combinedClickable(
                    onClick = { onEntry(entry) },
                    onLongClick = if (canExclude) ({ menuOpen = true }) else null,
                    onLongClickLabel = if (canExclude) actionLabel else null,
                )
                .semantics {
                    if (muted) stateDescription = leftOutLabel
                    if (canExclude) {
                        customActions = listOf(
                            CustomAccessibilityAction(actionLabel) {
                                onLeftOut(entry, !entry.leftOut)
                                true
                            },
                        )
                    }
                }
                // A chapter's title sits just inside its part's, past the arrow.
                .padding(
                    start = when {
                        entry.hasChildren -> indent
                        depth == 0 -> 8
                        else -> 28 + indent
                    }.dp,
                    end = Space.m,
                ),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // Only the arrow folds: a part can have pages of its own to go to.
            if (entry.hasChildren) {
                IconButton(onClick = onGroup, modifier = Modifier.size(Layout.touchTarget)) {
                    Icon(
                        imageVector = DesignIcons.ChevronRight,
                        contentDescription = tr(if (open) "reader-contents-fold" else "reader-contents-unfold"),
                        tint = ink,
                        modifier = Modifier.size(18.dp).rotate(if (open) 90f else 0f),
                    )
                }
            }
            Text(
                text = entry.title,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = if (current || entry.hasChildren) FontWeight.SemiBold else FontWeight.Normal,
                color = ink,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(vertical = Space.m),
            )
            if (!open && entry.hasChildren && currentInside) {
                Spacer(Modifier.width(Space.s))
                Text(
                    text = tr("reader-contents-reading-here"),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                )
            } else if (current) {
                Spacer(Modifier.width(Space.s))
                Icon(
                    imageVector = DesignIcons.Check,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(16.dp),
                )
            }
            Spacer(Modifier.width(Space.m))
            Text(
                text = entry.label,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
            )
        }
        if (menuOpen) {
            DropdownMenu(expanded = true, onDismissRequest = { menuOpen = false }) {
                DropdownMenuItem(
                    text = { Text(actionLabel) },
                    onClick = {
                        menuOpen = false
                        onLeftOut(entry, !entry.leftOut)
                    },
                )
            }
        }
    }
}

@Composable
private fun ContentsNotesSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = Layout.touchTarget)
            .clip(Layout.itemShape)
            .toggleable(value = checked, role = Role.Switch, onValueChange = onCheckedChange)
            .padding(start = Space.s, end = Space.m, top = Space.m, bottom = Space.m),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = tr("reader-contents-leave-notes-out"),
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(Space.m))
        Text(
            text = tr(if (checked) "settings-switch-on" else "settings-switch-off"),
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
/** What the Go to sheet's single input field parses to. */
internal sealed interface GoToTarget {
    data class Page(val page: Int) : GoToTarget
    data class Percent(val percent: Int) : GoToTarget
}

/** Parses `"48"` as a 1-based page (`1..maxPage`) or `"65%"` as a percentage (`0..100`). */
internal fun parseGoToInput(input: String, maxPage: Int): GoToTarget? {
    val trimmed = input.trim()
    if (trimmed.isEmpty()) return null
    if (trimmed.endsWith('%')) {
        val raw = trimmed.dropLast(1)
        if (raw.isEmpty() || !raw.all(Char::isDigit)) return null
        val percent = raw.toIntOrNull() ?: return null
        return if (percent in 0..100) GoToTarget.Percent(percent) else null
    }
    if (!trimmed.all(Char::isDigit)) return null
    val page = trimmed.toIntOrNull() ?: return null
    return if (maxPage > 0 && page in 1..maxPage) GoToTarget.Page(page) else null
}

@Composable
private fun GoToSheet(
    layout: ReaderLayout?,
    onGoToPage: (String) -> Boolean,
    onGoToPercent: (String) -> Boolean,
    onDismiss: () -> Unit,
) {
    val pages = layout?.numberedPages ?: 0
    val hasLayout = layout != null && layout.pages > 0
    var input by remember { mutableStateOf("") }
    var invalid by remember { mutableStateOf(false) }
    val submit: () -> Unit = {
        when (val target = parseGoToInput(input, pages)) {
            is GoToTarget.Page -> if (!onGoToPage(target.page.toString())) invalid = true
            is GoToTarget.Percent -> if (!hasLayout || !onGoToPercent(target.percent.toString())) invalid = true
            null -> invalid = true
        }
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = Space.xl)
            .padding(bottom = Space.xl),
        verticalArrangement = Arrangement.spacedBy(Space.m),
    ) {
        SheetHeader(tr("reader-go-to-title"), onDismiss)
        OutlinedTextField(
            shape = Layout.controlShape,
            value = input,
            onValueChange = { next ->
                input = next.filter { it.isDigit() || it == '%' }
                invalid = false
            },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true,
            label = { Text(tr("reader-go-to-input")) },
            placeholder = { Text(tr("reader-go-to-placeholder")) },
            isError = invalid,
            supportingText = {
                Text(
                    tr(
                        if (invalid) "reader-go-to-invalid" else "reader-go-to-hint",
                        mapOf("pages" to pages.coerceAtLeast(1).toString()),
                    ),
                )
            },
            keyboardOptions = KeyboardOptions(
                keyboardType = KeyboardType.Text,
                imeAction = androidx.compose.ui.text.input.ImeAction.Go,
            ),
            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onGo = { submit() }),
        )
        Button(
            shape = Layout.controlShape,
            onClick = submit,
            enabled = hasLayout,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(tr("reader-go-to-go"))
        }
    }
}

@Composable
private fun ViewSheet(
    view: FixedPageView,
    customized: Boolean,
    settings: PhoneSettings?,
    limits: TextSettingsLimits?,
    onBrightnessChange: (Int) -> Unit,
    onBrightnessPreview: (Int) -> Unit,
    onChange: (FixedPageView) -> Unit,
    onReset: () -> Unit,
    onDismiss: () -> Unit,
) {
    val strings = LocalStrings.current
    // What changes the look comes first: it shows above the sheet without scrolling.
    val rows = remember(view, customized) {
        fixedViewRows(view, defaults = false, resetEnabled = customized)
            .sortedBy { if (it.id == SettingIds.FixedContrast || it.id == SettingIds.FixedInvert) 0 else 1 }
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(max = quickSheetMaxHeight())
            .verticalScroll(rememberScrollState())
            .padding(horizontal = Space.xl)
            .padding(bottom = Space.xl),
        verticalArrangement = Arrangement.spacedBy(Space.s),
    ) {
        SheetHeader(tr("settings-fixed-view"), onDismiss)
        if (settings != null && limits != null) {
            QuickBrightness(settings, limits, onBrightnessChange, onBrightnessPreview)
        }
        rows.forEach { row ->
            when (row) {
                is SettingChoice -> {
                    val selected = row.options.firstOrNull { it.value == row.selected } ?: row.options.first()
                    VersoControlLabel(row.name.resolve(strings), Modifier.padding(top = Space.s))
                    VersoChoices(
                        options = row.options,
                        selected = selected,
                        label = { it.name.resolve(strings) },
                        onSelect = { option ->
                            when (row.id) {
                                SettingIds.FixedFit -> fixedFitFromSettingValue(option.value)
                                    ?.let { onChange(view.copy(fit = it)) }
                                SettingIds.FixedLayout -> fixedLayoutFromSettingValue(option.value)
                                    ?.let { onChange(view.copy(layout = it)) }
                                SettingIds.FixedTrim -> fixedCropFromSettingValue(option.value)
                                    ?.let { onChange(view.copy(crop = it)) }
                            }
                        },
                    )
                }
                is SettingRange -> {
                    VersoRange(
                        label = row.name.resolve(strings),
                        value = row.value.toFloat(),
                        valueRange = row.min.toFloat()..row.max.toFloat(),
                        step = row.step,
                        valueText = { current ->
                            tr(row.valueKey, mapOf(row.valueArg to row.snap(current).toString()))
                        },
                        onChange = { current ->
                            val snapped = row.snap(current)
                            when (row.id) {
                                SettingIds.FixedZoom -> onChange(view.copy(zoom = snapped))
                                SettingIds.FixedTrimLeft -> onChange(view.copy(cropLeft = snapped))
                                SettingIds.FixedTrimRight -> onChange(view.copy(cropRight = snapped))
                                SettingIds.FixedTrimTop -> onChange(view.copy(cropTop = snapped))
                                SettingIds.FixedTrimBottom -> onChange(view.copy(cropBottom = snapped))
                                SettingIds.FixedContrast -> onChange(view.copy(contrast = snapped))
                            }
                        },
                    )
                }
                is SettingSwitch -> {
                    VersoToggle(
                        title = row.name.resolve(strings),
                        checked = row.checked,
                        onChange = { checked ->
                            if (row.id == SettingIds.FixedInvert) {
                                onChange(view.copy(invert = checked))
                            }
                        },
                    )
                }
                is SettingAction -> {
                    VersoRow(
                        title = row.name.resolve(strings),
                        icon = DesignIcons.Refresh,
                        enabled = row.enabled,
                        showArrow = false,
                        onClick = onReset,
                    )
                }
                is SettingNote -> {
                    Text(
                        text = row.name.resolve(strings),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                else -> Unit
            }
        }
    }
}

@Composable
private fun MoreSheet(
    layout: ReaderLayout?,
    pageTextStatus: PageTextStatus,
    onSelectText: () -> Unit,
    onDirection: () -> Unit,
    onPageText: () -> Unit,
    onReadingSettings: () -> Unit,
    onAppSettings: () -> Unit,
    onDismiss: () -> Unit,
) {
    val pageTextHint = when (pageTextStatus) {
        PageTextStatus.ImageOnly -> tr("reader-page-text-image-only")
        PageTextStatus.NoText -> tr("reader-page-text-empty")
        PageTextStatus.Loading, PageTextStatus.Available -> tr("reader-page-text-hint")
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = Space.xl)
            .padding(bottom = Space.xl),
        verticalArrangement = Arrangement.spacedBy(Space.xs),
    ) {
        SheetHeader(tr("reader-more"), onDismiss)
        if (layout?.fixed != true) {
            VersoRow(
                title = tr("reader-selection-select-text"),
                hint = tr("reader-selection-select-text-hint"),
                icon = DesignIcons.Pencil,
                onClick = onSelectText,
            )
        }
        VersoRow(
            title = tr("reader-page-text"),
            hint = pageTextHint,
            icon = DesignIcons.Notes,
            onClick = onPageText,
        )
        VersoRow(
            title = tr("settings-reading-direction"),
            hint = readingDirectionSummary(layout),
            icon = DesignIcons.ArrowDownUp,
            onClick = onDirection,
        )
        VersoRow(
            title = tr("reader-settings"),
            icon = DesignIcons.Typeface,
            onClick = onReadingSettings,
        )
        VersoRow(
            title = tr("reader-app-settings"),
            icon = DesignIcons.Settings,
            onClick = onAppSettings,
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SelectTextSheet(
    page: ReaderPage?,
    pageWords: ReaderPageWords?,
    rtl: Boolean,
    onSelectWord: (Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val fresh = pageWords?.takeIf { page != null && it.generation == page.generation && it.page == page.page }
    val direction = if (rtl) {
        androidx.compose.ui.unit.LayoutDirection.Rtl
    } else {
        androidx.compose.ui.unit.LayoutDirection.Ltr
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = Space.xl)
            .padding(bottom = Space.xl),
        verticalArrangement = Arrangement.spacedBy(Space.m),
    ) {
        SheetHeader(tr("reader-selection-select-text"), onDismiss)
        Text(
            text = tr("reader-selection-select-text-hint"),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        when {
            fresh == null -> {
                Text(
                    text = tr("reader-selection-select-text-loading"),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }
            fresh.words.isEmpty() -> {
                Text(
                    text = tr("reader-selection-select-text-empty"),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            else -> {
                androidx.compose.runtime.CompositionLocalProvider(
                    androidx.compose.ui.platform.LocalLayoutDirection provides direction,
                ) {
                    FlowRow(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 360.dp)
                            .verticalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(Space.s),
                        verticalArrangement = Arrangement.spacedBy(Space.xs),
                    ) {
                        fresh.words.forEachIndexed { index, word ->
                            FilterChip(
                                shape = Layout.controlShape,
                                modifier = Modifier.heightIn(min = Layout.controlHeight),
                                selected = false,
                                onClick = { onSelectWord(index) },
                                label = { Text(word, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PageTextSheet(
    content: AccessiblePageContent,
    pageLabel: String,
    onCopy: () -> Unit,
    onShare: () -> Unit,
    onDismiss: () -> Unit,
) {
    val title = if (pageLabel.isNotBlank()) {
        "${tr("reader-page-text")} · ${tr("reader-position-page", mapOf("label" to pageLabel))}"
    } else {
        tr("reader-page-text")
    }
    val textDirection = if (content.rtl) {
        androidx.compose.ui.unit.LayoutDirection.Rtl
    } else {
        androidx.compose.ui.unit.LayoutDirection.Ltr
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = Space.xl)
            .padding(bottom = Space.xl),
        verticalArrangement = Arrangement.spacedBy(Space.m),
    ) {
        SheetHeader(title, onDismiss)
        when (content.status) {
            PageTextStatus.Loading -> {
                Text(
                    text = tr("reader-page-text-loading"),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }
            PageTextStatus.ImageOnly -> {
                Text(
                    text = tr("reader-page-text-image-only"),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            PageTextStatus.NoText -> {
                Text(
                    text = tr("reader-page-text-empty"),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            PageTextStatus.Available -> {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(Space.s),
                ) {
                    TextButton(shape = Layout.controlShape, onClick = onCopy) {
                        Text(tr("reader-page-text-copy"))
                    }
                    TextButton(shape = Layout.controlShape, onClick = onShare) {
                        Text(tr("reader-page-text-share"))
                    }
                }
                androidx.compose.runtime.CompositionLocalProvider(
                    androidx.compose.ui.platform.LocalLayoutDirection provides textDirection,
                ) {
                    SelectionContainer {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(max = 420.dp)
                                .verticalScroll(rememberScrollState()),
                            verticalArrangement = Arrangement.spacedBy(Space.m),
                        ) {
                            for (paragraph in content.paragraphs) {
                                Text(
                                    text = paragraph,
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = MaterialTheme.colorScheme.onSurface,
                                    modifier = Modifier.fillMaxWidth(),
                                )
                            }
                            if (content.truncated) {
                                Text(
                                    text = tr("reader-page-text-truncated"),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.fillMaxWidth(),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun DirectionSheet(
    layout: ReaderLayout?,
    onChoose: (ReadingDirection) -> Unit,
    onDismiss: () -> Unit,
) {
    val direction = layout?.direction ?: ReadingDirection.Automatic
    val autoRtl = layout?.autoRtl == true
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = Space.xl)
            .padding(bottom = Space.xl),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        SheetHeader(tr("settings-reading-direction"), onDismiss)
        DirectionChoice(
            name = tr("settings-direction-automatic"),
            hint = tr(if (autoRtl) "settings-direction-automatic-rtl" else "settings-direction-automatic-ltr"),
            selected = direction == ReadingDirection.Automatic,
            onClick = { onChoose(ReadingDirection.Automatic) },
        )
        DirectionChoice(
            name = tr("settings-direction-left-to-right"),
            selected = direction == ReadingDirection.LeftToRight,
            onClick = { onChoose(ReadingDirection.LeftToRight) },
        )
        DirectionChoice(
            name = tr("settings-direction-right-to-left"),
            selected = direction == ReadingDirection.RightToLeft,
            onClick = { onChoose(ReadingDirection.RightToLeft) },
        )
        Text(
            text = tr("settings-direction-note"),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = Space.m),
        )
    }
}

@Composable
private fun DirectionChoice(
    name: String,
    hint: String? = null,
    selected: Boolean,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = Layout.rowHeight(hint != null))
            .selectable(selected, role = Role.RadioButton, onClick = onClick)
            .padding(vertical = Space.s),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                text = name,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            )
            if (hint != null) {
                Text(
                    text = hint,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        if (selected) {
            Icon(DesignIcons.Check, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
        }
    }
}

@Composable
internal fun readingDirectionSummary(layout: ReaderLayout?): String {
    val direction = layout?.direction ?: ReadingDirection.Automatic
    return when (direction) {
        ReadingDirection.LeftToRight -> tr("settings-direction-left-to-right")
        ReadingDirection.RightToLeft -> tr("settings-direction-right-to-left")
        ReadingDirection.Automatic -> tr("settings-direction-automatic") + " · " + tr(
            if (layout?.autoRtl == true) "settings-direction-right-to-left" else "settings-direction-left-to-right",
        )
    }
}
