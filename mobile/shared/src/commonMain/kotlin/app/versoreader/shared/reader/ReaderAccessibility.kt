package app.versoreader.shared.reader

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.absolutePadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.LayoutDirection
import app.versoreader.shared.core.ReaderPage
import app.versoreader.shared.core.ReaderPageText
import app.versoreader.shared.core.Strings

/** Maximum separate semantic paragraph nodes exposed on one page so tall pages remain usable. */
private const val MAX_PARAGRAPH_NODES = 200

/** Availability of extractable text for the currently displayed page. */
internal enum class PageTextStatus { Loading, Available, ImageOnly, NoText }

/** Resolved accessible text state for the displayed page, fresh for its `(generation, page, part)`. */
internal data class AccessiblePageContent(
    val status: PageTextStatus,
    val paragraphs: List<String>,
    val rtl: Boolean,
    val truncated: Boolean,
    val text: String,
)

/** Whether [this] page text belongs to [page] (`generation`, `page`, and `part` all match). */
internal fun ReaderPageText.matches(page: ReaderPage?): Boolean =
    page != null && generation == page.generation && this.page == page.page && part == page.part

/** Splits extracted page text into trimmed paragraphs preserving exact logical reading order. */
internal fun pageTextParagraphs(text: String): List<String> =
    text.replace("\r\n", "\n")
        .replace('\r', '\n')
        .split('\n')
        .map(String::trim)
        .filter(String::isNotEmpty)

/** Resolves the accessible page content, rejecting any stale [pageText] that does not match [page]. */
internal fun resolveAccessiblePageContent(
    page: ReaderPage?,
    pageText: ReaderPageText?,
    fallbackRtl: Boolean,
): AccessiblePageContent {
    val fresh = pageText?.takeIf { it.matches(page) }
        ?: return AccessiblePageContent(
            status = PageTextStatus.Loading,
            paragraphs = emptyList(),
            rtl = fallbackRtl,
            truncated = false,
            text = "",
        )
    val paragraphs = pageTextParagraphs(fresh.text)
    val status = when {
        paragraphs.isNotEmpty() -> PageTextStatus.Available
        fresh.hasImages || fresh.fixed -> PageTextStatus.ImageOnly
        else -> PageTextStatus.NoText
    }
    return AccessiblePageContent(
        status = status,
        paragraphs = paragraphs,
        rtl = fresh.rtl,
        truncated = fresh.truncated,
        text = fresh.text,
    )
}

/** Whether an overlay, sheet, popup, dialog, viewer, or full-screen search covers the book content. */
internal fun pageContentExcluded(state: ReaderUiState, annotations: ReaderAnnotationUi): Boolean =
    coversPage(state, annotations) || state.search?.view == ReaderSearchView.Results

/** Keeps covered reader content out of keyboard focus and TalkBack reach. */
internal fun Modifier.readerContentActive(active: Boolean): Modifier =
    if (active) {
        this
    } else {
        this.focusProperties {
            canFocus = false
            onEnter = { cancelFocusChange() }
        }.clearAndSetSemantics {
            hideFromAccessibility()
        }
    }

/** Concise page-surface description combining page position and any text-availability limit. */
internal fun accessiblePageDescription(
    pageLabel: String,
    status: PageTextStatus,
    strings: Strings,
): String {
    val base = if (pageLabel.isNotBlank()) {
        strings.fmt("reader-position-page", mapOf("label" to pageLabel))
    } else {
        strings.t("reader-loading")
    }
    return when (status) {
        PageTextStatus.ImageOnly -> "$base. ${strings.t("reader-page-text-image-only")}"
        PageTextStatus.NoText -> "$base. ${strings.t("reader-page-text-empty")}"
        PageTextStatus.Loading, PageTextStatus.Available -> base
    }
}

/** Bounds paragraph nodes for very dense pages while preserving logical reading order. */
internal fun groupedParagraphs(paragraphs: List<String>, maxNodes: Int = MAX_PARAGRAPH_NODES): List<String> {
    if (paragraphs.size <= maxNodes || maxNodes <= 1) return paragraphs
    val head = paragraphs.take(maxNodes - 1)
    val tail = paragraphs.drop(maxNodes - 1).joinToString("\n")
    return head + tail
}

/**
 * Exposes the displayed page's extractable paragraphs to screen readers inside the page viewport without drawing or
 * intercepting pointer input. Logical Unicode order is preserved and
 * [LocalLayoutDirection] matches the page progression. An image-only or empty
 * page adds nothing: the page's own description says so.
 */
@Composable
internal fun PageTextSemanticsOverlay(
    content: AccessiblePageContent,
    viewport: ReaderViewport,
    strings: Strings,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    val leftDp = with(density) { viewport.left.toDp() }
    val topDp = with(density) { viewport.top.toDp() }
    val rightDp = with(density) { viewport.right.toDp() }
    val bottomDp = with(density) { viewport.bottom.toDp() }
    val layoutDirection = if (content.rtl) LayoutDirection.Rtl else LayoutDirection.Ltr
    CompositionLocalProvider(LocalLayoutDirection provides layoutDirection) {
        Column(
            modifier = modifier
                .fillMaxSize()
                // The insets are the screen's, whatever way the book reads.
                .absolutePadding(left = leftDp, top = topDp, right = rightDp, bottom = bottomDp)
                .semantics { isTraversalGroup = true },
        ) {
            when (content.status) {
                PageTextStatus.Loading, PageTextStatus.ImageOnly, PageTextStatus.NoText -> Unit
                PageTextStatus.Available -> {
                    val nodes = groupedParagraphs(content.paragraphs)
                    for (paragraph in nodes) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .weight(1f)
                                .semantics { contentDescription = paragraph },
                        )
                    }
                    if (content.truncated) {
                        val truncatedNote = strings.t("reader-page-text-truncated")
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .weight(1f)
                                .semantics { contentDescription = truncatedNote },
                        )
                    }
                }
            }
        }
    }
}
