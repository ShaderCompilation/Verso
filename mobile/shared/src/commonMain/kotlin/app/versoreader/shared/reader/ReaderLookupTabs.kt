package app.versoreader.shared.reader

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.PressIndication
import app.versoreader.shared.design.Space
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.ui.VersoIcons

/** The tabs of the lookup card. Each keeps its content while the card is open. */
enum class LookupTool(internal val label: String) {
    Dictionary("lookup-title"),
    Wikipedia("wikipedia-title"),
    Translate("translate-title"),
}

/** Carries the text typed on one tab to the others, each taking it when it is next shown. */
data class LookupCarry(
    /** What the shown tab was on when it was shown; a tab left on anything else was typed on. */
    val entered: String,
    /** The newest text typed; null while no tab was typed on. */
    val text: String? = null,
    /** The tabs that haven't taken [text] yet. */
    val behind: Set<LookupTool> = emptySet(),
    /** Whether [entered] came from another tab. */
    val brought: Boolean = false,
) {
    /**
     * Leaves [tab], which is on [mark] and hands on [text], the same unless a
     * longer phrase matched. A [draft] still in its field counts as typed, and
     * the tab looks it up itself when the reader returns.
     */
    fun leave(tab: LookupTool, mark: String, text: String, draft: String?): LookupCarry {
        val typed = draft?.let(::lookupQuery).orEmpty()
        return when {
            typed.isNotEmpty() && typed != lookupQuery(text) -> copy(text = typed, behind = LookupTool.entries.toSet())
            mark != entered && text.isNotBlank() -> copy(text = text, behind = LookupTool.entries.toSet() - tab)
            else -> this
        }
    }

    /** The text [tab] has to take; null when it stays on its own. */
    fun forTab(tab: LookupTool): String? = text.takeIf { tab in behind }

    /** [tab] is shown, on [mark] now. */
    fun enter(tab: LookupTool, mark: String): LookupCarry =
        copy(entered = mark, behind = behind - tab, brought = tab in behind)

    /** Back went from [mark] to [previous]. Leaving a text another tab brought isn't typing: that tab keeps it. */
    fun back(mark: String, previous: String): LookupCarry =
        if (brought && mark == entered && previous != mark) copy(entered = previous, brought = false) else this
}

/** The card's tabs, with its close button. */
@Composable
internal fun LookupTabs(
    selected: LookupTool,
    onTab: (LookupTool) -> Unit,
    actions: LookupActions,
) {
    // The close button's own room ends the row closer to the side.
    Row(Modifier.padding(start = Space.m, end = Space.xs), verticalAlignment = Alignment.CenterVertically) {
        // Large text scrolls sideways: a second line would cost the body its height.
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()).selectableGroup()) {
            LookupTool.entries.forEach { tool ->
                LookupTab(tr(tool.label), tool == selected) { onTab(tool) }
            }
        }
        IconButton(onClick = actions.onClose) {
            Icon(VersoIcons.Close, contentDescription = tr("common-close"))
        }
    }
}

@Composable
private fun LookupTab(label: String, selected: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val reveal = remember { BringIntoViewRequester() }
    val source = remember { MutableInteractionSource() }
    LaunchedEffect(selected) { if (selected) reveal.bringIntoView() }
    Box(
        modifier = Modifier
            .bringIntoViewRequester(reveal)
            .heightIn(min = Sizes.touchTarget)
            .selectable(selected, source, indication = null, role = Role.Tab, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .heightIn(min = Sizes.controlHeight)
                .clip(Sizes.controlShape)
                .background(if (selected) colors.primaryContainer else Color.Transparent)
                .indication(source, PressIndication)
                .padding(horizontal = Space.s),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                label,
                style = MaterialTheme.typography.labelMedium,
                color = if (selected) colors.primary else colors.onSurface,
                maxLines = 1,
            )
        }
    }
}
