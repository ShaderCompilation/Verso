package app.versoreader.shared.reader

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.isTraversalGroup
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.SHORT_MS
import app.versoreader.shared.STANDARD_MS
import app.versoreader.shared.core.ReaderSyncOffer
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.SyncOfferForm
import app.versoreader.shared.design.AccessibilityAnnouncement
import app.versoreader.shared.design.Layout
import app.versoreader.shared.design.Space
import app.versoreader.shared.design.motionMillis
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.safeDisplayName
import app.versoreader.shared.i18n.tr
import app.versoreader.shared.settings.syncAgo

/** Whether the open book shows the offered position, over the page, right now. */
internal fun syncOfferLayerShown(state: ReaderUiState, annotations: ReaderAnnotationUi): Boolean {
    if (state.syncOffer == null) return false
    if (state.finish != null || state.search != null) return false
    return !coversPage(state, annotations)
}

/** A question card and an automatic move's notice take the Return button's place; a pill sits beside it. */
internal fun syncOfferHidesReturn(offer: ReaderSyncOffer?): Boolean =
    offer != null && offer.form != SyncOfferForm.Pill

/** The card's reading-paper surface: a ninth of the ink mixed into the paper. */
internal fun syncCardSurface(paper: Color, ink: Color): Color = lerp(paper, ink, 0.09f)

/** A server's device name, safe to show as plain text on one line, isolated for bidi. */
internal fun syncDeviceName(device: String): String? {
    val safe = safeDisplayName(device.trim())
    return safe.takeIf { it.isNotBlank() }?.let(::isolateBidi)
}

/** The offered page as a localized page phrase. */
internal fun syncOfferPage(strings: Strings, label: String?): String? =
    label?.trim()?.takeIf { it.isNotEmpty() }?.let { strings.fmt("sync-offer-page", mapOf("page" to it)) }

/** When the other device left its place, or null when the time isn't known. */
internal fun syncOfferAgo(strings: Strings, leftAt: Long): String? =
    leftAt.takeIf { it > 0 }?.let { syncAgo(strings, it) }

internal data class SyncCardCopy(
    /** Isolated device name, null when the server sent none. */
    val device: String?,
    /** "page 62 · 5 min ago", the parts that are known. */
    val details: String?,
    /** "This phone is on page 43.", when the phone's page is known. */
    val here: String?,
    /** The whole title, also for TalkBack. */
    val title: String,
    val announcement: String,
)

/** The card's text with what isn't known left out. */
internal fun syncCardCopy(strings: Strings, offer: ReaderSyncOffer): SyncCardCopy {
    val device = syncDeviceName(offer.device)
    val page = syncOfferPage(strings, offer.label)
    val ago = syncOfferAgo(strings, offer.leftAt)
    val details = listOfNotNull(page, ago).joinToString(" · ").ifEmpty { null }
    val title = listOfNotNull(device, details).joinToString(" · ").ifEmpty { strings.t("sync-offer-newer") }
    val here = syncOfferPage(strings, offer.fromLabel)?.let {
        strings.fmt("sync-offer-here", mapOf("page" to it))
    }
    val announcement = listOfNotNull(title, here).joinToString(". ")
    return SyncCardCopy(device, details, here, title, announcement)
}

internal data class SyncPillCopy(
    val prefix: String,
    val action: String,
    /** What the pill shows, with a dot before its action. */
    val text: String,
    val announcement: String,
)

/** The late pill's text with what isn't known left out. */
internal fun syncPillCopy(strings: Strings, offer: ReaderSyncOffer): SyncPillCopy {
    val device = syncDeviceName(offer.device)
    val page = syncOfferPage(strings, offer.label)
    val prefix = when {
        device != null && page != null -> strings.fmt("sync-offer-pill-both", mapOf("device" to device, "page" to page))
        page != null -> strings.fmt("sync-offer-pill-page", mapOf("page" to page))
        device != null -> strings.fmt("sync-offer-pill-device", mapOf("device" to device))
        else -> strings.t("sync-offer-newer")
    }
    val action = strings.t("sync-offer-go")
    return SyncPillCopy(prefix, action, "$prefix · $action", "$prefix. $action")
}

internal data class SyncMovedCopy(
    val device: String?,
    val to: String?,
    val from: String?,
    /** The whole notice, also for TalkBack. */
    val title: String,
    /** A large-text second line, "from Kindle", with the device isolated. */
    val fromLine: String?,
)

/** The automatic move's notice with what isn't known left out. */
internal fun syncMovedCopy(strings: Strings, offer: ReaderSyncOffer): SyncMovedCopy {
    val device = syncDeviceName(offer.device)
    val page = syncOfferPage(strings, offer.label)
    val to = page?.let { strings.fmt("sync-offer-moved-to", mapOf("page" to it)) }
    val from = device?.let { strings.fmt("sync-offer-moved-from", mapOf("device" to it)) }
    val fromLine = device?.let { strings.fmt("sync-offer-from", mapOf("device" to it)) }
    val title = when {
        page != null && device != null ->
            strings.fmt("sync-offer-moved-to-from", mapOf("page" to page, "device" to device))
        to != null -> to
        from != null -> from
        else -> strings.t("sync-offer-moved")
    }
    return SyncMovedCopy(device, to, from, title, fromLine)
}

/**
 * The bottom-edge host for the sync overlay. [returnPage] is the ordinary
 * Return button shown above the pill; card and move notices hide it. Only the
 * resident offer is interactive once its entrance is over, so a fast tap or a
 * page turn while it slides in reaches the page and never a button that wasn't
 * there yet.
 */
@Composable
internal fun SyncOfferHost(
    offer: ReaderSyncOffer?,
    returnPage: String?,
    onReturn: () -> Unit,
    onClearReturn: () -> Unit,
    onAccept: () -> Unit,
    onStay: () -> Unit,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val reducedMotion = LocalReducedMotion.current
    val enterMs = motionMillis(reducedMotion, STANDARD_MS)
    val exitMs = motionMillis(reducedMotion, SHORT_MS)
    val visible = remember { MutableTransitionState(false) }
    visible.targetState = offer != null
    var held by remember { mutableStateOf<ReaderSyncOffer?>(null) }
    if (offer != null) held = offer
    val strings = LocalStrings.current
    // Say the offer once when it appears, without stopping at a missing label.
    // Its progress tells two apart from a server that gives no times.
    var announcement by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(offer?.form, offer?.device, offer?.leftAt, offer?.progress, offer?.fromLabel) {
        if (offer == null) {
            announcement = null
            return@LaunchedEffect
        }
        announcement = when (offer.form) {
            SyncOfferForm.Card -> syncCardCopy(strings, offer).announcement
            SyncOfferForm.Pill -> syncPillCopy(strings, offer).announcement
            SyncOfferForm.Moved -> syncMovedCopy(strings, offer).title
        }
    }
    AccessibilityAnnouncement(announcement)
    Column(
        modifier = modifier,
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(Space.s),
    ) {
        if (returnPage != null) {
            ReaderReturnPill(page = returnPage, onReturn = onReturn, onClose = onClearReturn)
        }
        AnimatedVisibility(
            visibleState = visible,
            enter = slideInVertically(tween(enterMs, easing = StandardEasing)) { height -> height / 2 } +
                fadeIn(tween(enterMs, easing = StandardEasing)),
            exit = slideOutVertically(tween(exitMs, easing = StandardEasing)) { height -> height / 2 } +
                fadeOut(tween(exitMs, easing = StandardEasing)),
        ) {
            val current = held
            if (current != null) {
                val interactive = visible.currentState && visible.targetState
                when (current.form) {
                    SyncOfferForm.Card -> SyncQuestionCard(
                        offer = current,
                        interactive = interactive,
                        onStay = onStay,
                        onGo = onAccept,
                    )
                    SyncOfferForm.Moved -> SyncMovedNotice(
                        offer = current,
                        interactive = interactive,
                        onBack = onBack,
                    )
                    SyncOfferForm.Pill -> SyncPill(
                        offer = current,
                        interactive = interactive,
                        onGo = onAccept,
                    )
                }
            }
        }
    }
}

@Composable
private fun SyncQuestionCard(
    offer: ReaderSyncOffer,
    interactive: Boolean,
    onStay: () -> Unit,
    onGo: () -> Unit,
) {
    val copy = syncCardCopy(LocalStrings.current, offer)
    SyncCardFrame(interactive = interactive) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val large = LocalDensity.current.fontScale > 1.3f
            val wide = maxWidth >= 480.dp && !large
            if (wide) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(Space.l),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CardText(copy, large = false, modifier = Modifier.weight(1f))
                    CardButtons(
                        large = false,
                        interactive = interactive,
                        onStay = onStay,
                        onGo = onGo,
                        modifier = Modifier.weight(1f).widthIn(max = 340.dp),
                    )
                }
            } else {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.m)) {
                    CardText(copy, large = large)
                    CardButtons(
                        large = large,
                        interactive = interactive,
                        onStay = onStay,
                        onGo = onGo,
                    )
                }
            }
        }
    }
}

@Composable
private fun SyncMovedNotice(
    offer: ReaderSyncOffer,
    interactive: Boolean,
    onBack: () -> Unit,
) {
    val copy = syncMovedCopy(LocalStrings.current, offer)
    val back = tr("sync-offer-back")
    SyncCardFrame(interactive = interactive) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val large = LocalDensity.current.fontScale > 1.3f
            val sideBySide = !large && maxWidth >= 300.dp
            if (sideBySide) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(Space.l),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    MovedTitle(copy, large = false, modifier = Modifier.weight(1f))
                    SyncCardButton(
                        label = back,
                        primary = false,
                        interactive = interactive,
                        onClick = onBack,
                        modifier = Modifier.widthIn(min = 96.dp),
                    )
                }
            } else {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.m)) {
                    MovedTitle(copy, large = large)
                    SyncCardButton(
                        label = back,
                        primary = false,
                        interactive = interactive,
                        onClick = onBack,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
    }
}

@Composable
private fun SyncCardFrame(interactive: Boolean, content: @Composable () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val paper = scheme.background
    val ink = scheme.onBackground
    Surface(
        modifier = Modifier
            .widthIn(max = 680.dp)
            .fillMaxWidth()
            .then(if (interactive) Modifier.blockPointerInput() else Modifier)
            .semantics { isTraversalGroup = true },
        shape = Layout.cardShape,
        color = syncCardSurface(paper, ink),
        contentColor = ink,
        border = BorderStroke(1.dp, ink.copy(alpha = 0.14f)),
    ) {
        Box(Modifier.padding(start = Space.l, end = Space.m, top = Space.m, bottom = Space.m)) {
            content()
        }
    }
}

/** What is offered, and under it where this phone is. */
@Composable
private fun CardText(copy: SyncCardCopy, large: Boolean, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        CardTitle(copy, large = large)
        copy.here?.let { here ->
            Text(
                text = here,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.8f),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun CardTitle(copy: SyncCardCopy, large: Boolean) {
    val style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold)
    if (large) {
        Column(
            modifier = Modifier.clearAndSetSemantics { contentDescription = copy.title },
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            if (copy.device != null) {
                Text(
                    text = copy.device,
                    style = style,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (copy.details != null) {
                Text(
                    text = copy.details,
                    style = style,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (copy.device == null && copy.details == null) {
                Text(copy.title, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    } else {
        Row(
            modifier = Modifier.clearAndSetSemantics { contentDescription = copy.title },
            verticalAlignment = Alignment.Top,
        ) {
            if (copy.device != null) {
                Text(
                    text = copy.device,
                    style = style,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = if (copy.details != null) Modifier.weight(1f, fill = false) else Modifier,
                )
            }
            if (copy.details != null) {
                Text(
                    text = if (copy.device != null) " · ${copy.details}" else copy.details,
                    style = style,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (copy.device == null && copy.details == null) {
                Text(copy.title, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

@Composable
private fun MovedTitle(copy: SyncMovedCopy, large: Boolean, modifier: Modifier = Modifier) {
    val style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold)
    if (large && copy.to != null && copy.fromLine != null) {
        Column(
            modifier = modifier.clearAndSetSemantics { contentDescription = copy.title },
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = copy.to,
                style = style,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = copy.fromLine,
                style = style,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    } else {
        Text(
            text = copy.title,
            style = style,
            maxLines = if (large && copy.to != null) 2 else 1,
            overflow = TextOverflow.Ellipsis,
            modifier = modifier.clearAndSetSemantics { contentDescription = copy.title },
        )
    }
}

@Composable
private fun CardButtons(
    large: Boolean,
    interactive: Boolean,
    onStay: () -> Unit,
    onGo: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val stay = tr("sync-offer-stay")
    val go = tr("sync-offer-go")
    if (large) {
        Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.s)) {
            SyncCardButton(stay, primary = false, interactive = interactive, onClick = onStay, modifier = Modifier.fillMaxWidth())
            SyncCardButton(go, primary = true, interactive = interactive, onClick = onGo, modifier = Modifier.fillMaxWidth())
        }
    } else {
        Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Space.s)) {
            SyncCardButton(stay, primary = false, interactive = interactive, onClick = onStay, modifier = Modifier.weight(1f))
            SyncCardButton(go, primary = true, interactive = interactive, onClick = onGo, modifier = Modifier.weight(1f))
        }
    }
}

@Composable
private fun SyncCardButton(
    label: String,
    primary: Boolean,
    interactive: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    val paper = scheme.background
    val ink = scheme.onBackground
    val shape = Layout.controlShape
    val click = if (interactive) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier
    Surface(
        // Drawn as high as any control; the touch area stays a finger high.
        modifier = modifier.minimumInteractiveComponentSize().heightIn(min = Layout.controlHeight)
            .clip(shape).then(click),
        shape = shape,
        color = if (primary) ink else Color.Transparent,
        contentColor = if (primary) paper else ink,
        border = if (primary) null else BorderStroke(1.dp, ink.copy(alpha = 0.35f)),
    ) {
        Box(
            modifier = Modifier.heightIn(min = Layout.controlHeight).padding(horizontal = Space.l, vertical = Space.s),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = label,
                style = MaterialTheme.typography.labelLarge,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun SyncPill(
    offer: ReaderSyncOffer,
    interactive: Boolean,
    onGo: () -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val paper = scheme.background
    val ink = scheme.onBackground
    val copy = syncPillCopy(LocalStrings.current, offer)
    val large = LocalDensity.current.fontScale > 1.3f
    val shape = Layout.controlShape
    val click = if (interactive) Modifier.clickable(role = Role.Button, onClick = onGo) else Modifier
    Surface(
        modifier = Modifier
            .widthIn(max = 680.dp)
            .minimumInteractiveComponentSize()
            .then(if (interactive) Modifier.blockPointerInput() else Modifier),
        shape = shape,
        color = ink,
        contentColor = paper,
        shadowElevation = 2.dp,
    ) {
        Row(
            modifier = Modifier
                .heightIn(min = Layout.controlHeight)
                .clip(shape)
                .then(click)
                .padding(horizontal = Space.l, vertical = Space.s)
                .semantics(mergeDescendants = true) { contentDescription = copy.text },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = copy.prefix,
                style = MaterialTheme.typography.bodyMedium,
                maxLines = if (large) 2 else 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            Text(text = " · ", style = MaterialTheme.typography.bodyMedium)
            Text(
                text = copy.action,
                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Bold),
                maxLines = 1,
            )
        }
    }
}
