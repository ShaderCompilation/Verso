package app.versoreader.shared.reader

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalDensity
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

/** The answer's place in the list, after the languages, the text and the button. */
private const val ANSWER_ITEM = 3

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
    // At the normal height a new answer would be below the fold.
    val reducedMotion = LocalReducedMotion.current
    val result = translation.asked?.result
    val seen = remember { result }
    LaunchedEffect(result) {
        if (result == null || result === seen) return@LaunchedEffect
        if (reducedMotion) list.scrollToItem(ANSWER_ITEM) else list.animateScrollToItem(ANSWER_ITEM)
    }
    LazyColumn(state = list, modifier = Modifier.fillMaxWidth()) {
        item(key = "languages") { LanguageButtons(translation) { picking = it } }
        item(key = "text") {
            var value by remember(translation.replaced) {
                mutableStateOf(TextFieldValue(translation.text, TextRange(translation.text.length)))
            }
            val label = tr("translate-text")
            OutlinedTextField(
                value = value,
                onValueChange = {
                    value = it
                    actions.onText(it.text)
                },
                modifier = Modifier.fillMaxWidth().padding(top = 12.dp).semantics { contentDescription = label },
                // A passage scrolls inside, leaving room for the answer.
                maxLines = 5,
                shape = MaterialTheme.shapes.medium,
                textStyle = style,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                keyboardActions = KeyboardActions(onGo = { send() }),
            )
        }
        item(key = "send") {
            FlowRow(
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                if (translation.text != translation.selected) {
                    TextButton(shape = Sizes.controlShape, onClick = actions.onRestore) { Text(tr("lookup-restore")) }
                }
                Column(Modifier.weight(1f), horizontalAlignment = Alignment.End) {
                    Button(shape = Sizes.controlShape, onClick = send, enabled = translation.canTranslate) { Text(tr("translate-go")) }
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
                    Modifier.padding(top = 16.dp, bottom = 8.dp),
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
            TextButton(shape = Sizes.controlShape, onClick = actions.onSettings, modifier = Modifier.padding(top = 8.dp)) {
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

/** From and Into, side by side unless large text needs a line each. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun LanguageButtons(translation: TranslationUi, onPick: (Picking) -> Unit) {
    val detected = translation.asked?.takeIf { it.source == null && translation.source == null }
        ?.let { (it.result as? TranslationResult.Done)?.translation?.detected }
        ?.let(translation::languageName)
    val from = translation.source?.let { translation.languageName(it) ?: it }
        ?: detected?.let { tr("translate-auto-detected", mapOf("language" to it)) }
        ?: tr("translate-auto")
    val into = translation.target?.let { translation.languageName(it) ?: it } ?: "…"
    val loaded = translation.languages.isNotEmpty()
    val large = LocalDensity.current.fontScale > 1.3f
    FlowRow(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        val share = if (large) Modifier.fillMaxWidth() else Modifier.weight(1f)
        listOf(
            Triple(tr("translate-from"), from, Picking.Source),
            Triple(tr("translate-into"), into, Picking.Target),
        ).forEach { (label, value, which) ->
            Column(share) {
                Text(label, style = MaterialTheme.typography.labelLarge)
                FilledTonalButton(
                    shape = Sizes.controlShape,
                    onClick = { onPick(which) },
                    enabled = loaded,
                    modifier = Modifier.fillMaxWidth(),
                ) { Text(value) }
            }
        }
    }
}

/** The translation, the service that made it and why it wasn't the one chosen. */
@Composable
private fun Answer(
    translation: TranslationUi,
    answer: OnlineTranslation,
    modifier: Modifier,
    style: TextStyle,
) {
    Column(modifier.padding(top = 8.dp)) {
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
                    modifier = Modifier.fillMaxWidth().padding(16.dp),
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
