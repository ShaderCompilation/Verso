package app.versoreader.shared.reader

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Icon
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.stateDescription
import app.versoreader.shared.design.VersoIcons as DesignIcons
import app.versoreader.shared.design.IconButton
import app.versoreader.shared.design.Space
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.core.OnlineError
import app.versoreader.shared.core.OnlineTranslation
import app.versoreader.shared.core.TranslationFallback
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.core.TranslationResult
import app.versoreader.shared.design.Layout as Sizes
import app.versoreader.shared.design.Button
import app.versoreader.shared.design.FilledTonalButton
import app.versoreader.shared.design.TextButton
import app.versoreader.shared.design.VersoChoices
import app.versoreader.shared.design.VersoControlLabel
import app.versoreader.shared.design.readingFont
import app.versoreader.shared.dictionaries.LanguagePickerSheet
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.tr

/** What the Translate tab asks of the reader. */
class TranslationActions(
    val onText: (String) -> Unit,
    val onTranslate: () -> Unit,
    val onTranslateShortened: () -> Unit,
    val onRetry: () -> Unit,
    val onRestore: () -> Unit,
    /** Null detects the source. */
    val onSource: (String?) -> Unit,
    val onTarget: (String) -> Unit,
    val onProvider: (TranslationProvider) -> Unit,
    val onSettings: () -> Unit,
)

private enum class Picking { Source, Target }

/** The answer's place in the list, after the languages and the text. */
private const val ANSWER_ITEM = 2

/** The card's Translate tab: the languages, the text to send and the answer. */
@Composable
internal fun ReaderTranslationTab(
    translation: TranslationUi,
    list: LazyListState,
    large: Boolean,
    actions: TranslationActions,
    onAdjustSelection: (() -> Unit)?,
) {
    var picking by rememberSaveable { mutableStateOf<Picking?>(null) }
    val style = definitionStyle(
        MaterialTheme.typography.bodyLarge.copy(
            fontFamily = readingFont(),
            fontWeight = FontWeight.Normal,
            fontSize = 17.sp,
            lineHeight = 27.sp,
        ),
        large,
    )
    val focusManager = LocalFocusManager.current
    // The keyboard would cover the answer.
    val send = {
        focusManager.clearFocus()
        actions.onTranslate()
    }
    // At the normal height a new answer can be below the fold.
    val reducedMotion = LocalReducedMotion.current
    val result = translation.asked?.result
    val seen = remember { result }
    LaunchedEffect(result) {
        if (result == null || result === seen) return@LaunchedEffect
        // Once laid out: an answer that fits leaves the languages and the text in place.
        withFrameNanos {}
        val layout = list.layoutInfo
        val answer = layout.visibleItemsInfo.firstOrNull { it.index == ANSWER_ITEM }
        if (answer != null && answer.offset + answer.size <= layout.viewportEndOffset) return@LaunchedEffect
        if (reducedMotion) list.scrollToItem(ANSWER_ITEM) else list.animateScrollToItem(ANSWER_ITEM)
    }
    LazyColumn(state = list, modifier = Modifier.fillMaxWidth()) {
        item(key = "languages") { LanguageLine(translation) { picking = it } }
        item(key = "text") {
            Row(verticalAlignment = Alignment.CenterVertically) {
                var value by remember(translation.replaced) {
                    mutableStateOf(TextFieldValue(translation.text, TextRange(translation.text.length)))
                }
                val label = tr("translate-text")
                BasicTextField(
                    value = value,
                    onValueChange = {
                        value = it
                        actions.onText(it.text)
                    },
                    modifier = Modifier.weight(1f).padding(vertical = Space.xs).semantics { contentDescription = label },
                    // A passage scrolls inside, leaving room for the answer.
                    maxLines = 5,
                    textStyle = style.copy(color = MaterialTheme.colorScheme.onSurface),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                    keyboardActions = KeyboardActions(onGo = { send() }),
                )
                if (translation.text != translation.selected) {
                    IconButton(onClick = actions.onRestore) {
                        Icon(
                            DesignIcons.Undo,
                            contentDescription = tr("lookup-restore"),
                            tint = MaterialTheme.colorScheme.primary,
                        )
                    }
                }
                if (translation.offersSend) {
                    IconButton(onClick = send) {
                        Icon(
                            DesignIcons.ArrowRight,
                            contentDescription = tr("translate-go"),
                            tint = MaterialTheme.colorScheme.primary,
                        )
                    }
                }
            }
        }
        val asked = translation.asked
        if (asked != null) {
            item(key = "answer") {
                when {
                    asked.unavailable -> OnlineProblem(tr("translate-unavailable"), actions.onRetry)
                    result == null -> OnlineProgress(tr("translate-working"))
                    result is TranslationResult.Done -> Answer(
                        translation,
                        result.translation,
                        Modifier.alpha(if (translation.stale) .45f else 1f),
                        style,
                    )
                    result is TranslationResult.Failed -> {
                        val error = result.error
                        if (error is OnlineError.TooLong) {
                            OnlineTooLong(
                                message = tr(
                                    "translate-too-long",
                                    mapOf("length" to error.length.toString(), "limit" to error.limit.toString()),
                                ),
                                // It would replace what was typed since.
                                shortened = asked.shortened.takeIf { !translation.stale },
                                useLabel = tr("translate-shortened"),
                                onUseShortened = actions.onTranslateShortened,
                                onAdjustSelection = onAdjustSelection,
                            )
                        } else {
                            OnlineProblem(
                                translationError(translation, error),
                                actions.onRetry.takeIf { result.retryable && !translation.stale },
                            )
                        }
                    }
                }
            }
        }
        if (translation.hasKey) {
            item(key = "service") {
                val labels = TranslationProvider.entries.associateWith { providerName(it) }
                VersoControlLabel(
                    tr("dictionaries-translation-service"),
                    Modifier.padding(top = Space.s, bottom = Space.xs),
                )
                VersoChoices(
                    options = TranslationProvider.entries,
                    selected = translation.provider,
                    label = { labels.getValue(it) },
                    onSelect = actions.onProvider,
                )
            }
        }
        item(key = "settings") {
            TextButton(shape = Sizes.controlShape, onClick = actions.onSettings, modifier = Modifier.padding(top = Space.xs)) {
                Text(tr("translate-settings"))
            }
        }
    }
    when (picking) {
        Picking.Source -> {
            val auto = tr("translate-auto")
            val languages = remember(translation.languages, translation.bookLanguage, auto) {
                listOf(null to auto) +
                    translation.languages.sortedBy { it.code != translation.bookLanguage }.map { it.code to it.name }
            }
            LanguagePickerSheet(
                title = tr("translate-from"),
                languages = languages,
                selected = translation.source,
                onSelect = {
                    picking = null
                    actions.onSource(it)
                },
                onDismiss = { picking = null },
            )
        }
        Picking.Target -> LanguagePickerSheet(
            title = tr("translate-into"),
            languages = translation.languages.map { it.code to it.name },
            selected = translation.target,
            onSelect = {
                picking = null
                it?.let(actions.onTarget)
            },
            onDismiss = { picking = null },
        )
        null -> Unit
    }
}

/** `English → Russian`: each name opens its picker. A name too long wraps to a second line. */
@Composable
private fun LanguageLine(translation: TranslationUi, onPick: (Picking) -> Unit) {
    val detected = translation.asked?.takeIf { it.source == null && translation.source == null }
        ?.let { (it.result as? TranslationResult.Done)?.translation?.detected }
        ?.let(translation::languageName)
    val from = translation.source?.let { translation.languageName(it) ?: it }
        ?: detected?.let { tr("translate-auto-detected", mapOf("language" to it)) }
        ?: tr("translate-auto")
    val into = translation.target?.let { translation.languageName(it) ?: it } ?: "…"
    val loaded = translation.languages.isNotEmpty()
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(Space.xs),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        LanguageButton(tr("translate-from"), from, loaded) { onPick(Picking.Source) }
        Icon(DesignIcons.ArrowRight, contentDescription = null, modifier = Modifier.size(16.dp))
        LanguageButton(tr("translate-into"), into, loaded) { onPick(Picking.Target) }
    }
}

@Composable
private fun LanguageButton(label: String, value: String, enabled: Boolean, onClick: () -> Unit) {
    FilledTonalButton(
        onClick = onClick,
        enabled = enabled,
        shape = Sizes.controlShape,
        contentPadding = PaddingValues(horizontal = Space.s),
        modifier = Modifier.semantics {
            contentDescription = label
            stateDescription = value
        },
    ) { Text(value) }
}

/** The translation, the service that made it and why it wasn't the one chosen. */
@Composable
private fun Answer(
    translation: TranslationUi,
    answer: OnlineTranslation,
    modifier: Modifier,
    style: TextStyle,
) {
    Column(modifier.padding(top = Space.xs)) {
        if (answer.alreadyInTarget) {
            val target = translation.target.orEmpty()
            val language = translation.languageName(target) ?: target
            OnlineMessage(tr("translate-already", mapOf("language" to language)))
        } else {
            Surface(
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                shape = MaterialTheme.shapes.large,
            ) {
                Text(
                    answer.text,
                    style = style.copy(color = MaterialTheme.colorScheme.onSurface),
                    modifier = Modifier.fillMaxWidth().padding(Space.s),
                )
            }
        }
        val fallback = when (val why = answer.fallback) {
            null -> null
            TranslationFallback.NoKey -> tr("translate-fallback-no-key")
            is TranslationFallback.Into -> tr(
                "translate-fallback-into",
                mapOf("language" to isolateBidi(translation.languageName(why.language) ?: why.language)),
            )
            is TranslationFallback.From -> tr(
                "translate-fallback-from",
                mapOf("language" to isolateBidi(translation.languageName(why.language) ?: why.language)),
            )
        }
        // With nothing translated, only the reason for Google is worth saying.
        val by = tr("translate-answered-by", mapOf("service" to providerName(answer.provider)))
            .takeUnless { answer.alreadyInTarget }
        val line = listOfNotNull(by, fallback).joinToString("\n")
        if (line.isNotEmpty()) {
            Text(
                line,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(vertical = 8.dp),
            )
        }
    }
}

@Composable
private fun providerName(provider: TranslationProvider): String = tr(
    if (provider == TranslationProvider.DeepL) "dictionaries-translation-deepl" else "dictionaries-translation-google",
)

@Composable
private fun translationError(translation: TranslationUi, error: OnlineError): String {
    connectionError(error)?.let { return it }
    return when (error) {
        OnlineError.Timeout -> tr("translate-error-timeout")
        OnlineError.Unreachable -> tr("translate-error-unreachable")
        is OnlineError.ServerStatus -> tr("translate-error-status", mapOf("code" to error.code.toString()))
        is OnlineError.ServerRefused -> tr("translate-error-busy")
        OnlineError.TooLarge -> tr("translate-error-too-large")
        OnlineError.KeyRejected -> tr("translate-error-key")
        OnlineError.KeyUnreadable -> tr("translate-error-key-unreadable")
        OnlineError.QuotaExceeded -> tr("translate-error-quota")
        OnlineError.SameLanguage -> tr("translate-same")
        is OnlineError.UnsupportedLanguage -> tr(
            "translate-unsupported",
            mapOf("language" to isolateBidi(translation.languageName(error.language) ?: error.language)),
        )
        OnlineError.Empty -> tr("translate-error-empty")
        else -> tr("translate-error-unreadable")
    }
}
