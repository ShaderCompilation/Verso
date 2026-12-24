package app.versoreader.shared.reader

import app.versoreader.shared.core.OnlineError
import app.versoreader.shared.core.OnlineEvent
import app.versoreader.shared.core.OnlineLanguage
import app.versoreader.shared.core.OnlineTool
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ReaderSession
import app.versoreader.shared.core.TranslationProvider
import app.versoreader.shared.core.TranslationResult
import app.versoreader.shared.core.VersoCore
import app.versoreader.shared.dictionaries.translationTarget
import app.versoreader.shared.settings.SettingsStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The text last sent and what came back. */
data class TranslationAsked(
    val text: String,
    /** The source chosen by hand when it was sent; null detected it. */
    val source: String?,
    /** Null while the answer is on its way. */
    val result: TranslationResult? = null,
    /** The request couldn't be made at all. */
    val unavailable: Boolean = false,
    /** For a text over the limit: what the reader can choose to translate instead. */
    val shortened: String? = null,
) {
    val waiting: Boolean get() = result == null && !unavailable
}

/** The card's Translate tab. */
data class TranslationUi(
    /** The text in the field. */
    val text: String,
    /** What the card opened on: the selected text or the phrase matched around it. */
    val selected: String,
    /** The text the other tabs take over: the whole one when [text] is shortened. */
    val whole: String = text,
    /** Grows when something other than typing replaces [text]. */
    val replaced: Int = 0,
    /** The language chosen by hand for this selection; null detects it. */
    val source: String? = null,
    /** Null until the languages are read. */
    val target: String? = null,
    val languages: List<OnlineLanguage> = emptyList(),
    /** The book's language, listed first among the sources. */
    val bookLanguage: String? = null,
    val provider: TranslationProvider = TranslationProvider.Google,
    /** A DeepL key is saved, so the service can be chosen. */
    val hasKey: Boolean = false,
    val asked: TranslationAsked? = null,
) {
    /** Whether to offer sending by hand: [canTranslate], and no answer or button for this text covers it. */
    val offersSend: Boolean
        get() {
            val result = asked?.result
            val refused = result is TranslationResult.Failed && !result.retryable && result.error !is OnlineError.TooLong
            return canTranslate && (asked == null || stale || refused)
        }

    /** Whether Translate would send something new. */
    val canTranslate: Boolean
        get() = target != null && text.isNotBlank() &&
            !(asked?.text == text && (asked.waiting || asked.result is TranslationResult.Done))

    /** The field moved on from what the answer below it is for. */
    val stale: Boolean get() = asked != null && asked.text != text

    fun languageName(code: String): String? = languages.firstOrNull { it.code == code }?.name
}

/**
 * The Translate tab of the lookup card. A text that arrives in the field (the
 * tab opening, [take], [restore]) is sent once, when the languages and settings
 * are loaded and [shown] says the tab is still there. Typed text is sent only by
 * [translate]. [translateShortened] and [retry] send too, as does choosing a
 * language or the service for a text already sent.
 */
internal class ReaderTranslationController(
    private val core: VersoCore,
    private val scope: CoroutineScope,
    private val settings: SettingsStore,
    /** Whether the reader has the tab in front of them. */
    private val shown: () -> Boolean,
    logDebug: (String) -> Unit,
) {
    private val _ui = MutableStateFlow<TranslationUi?>(null)

    /** Null until the tab is first shown. */
    val ui: StateFlow<TranslationUi?> = _ui.asStateFlow()

    private val requests =
        ReaderOnlineRequests<TranslationResult>(core, scope, OnlineTool.Translation, logDebug)
    private var appLanguage = ""

    /** Own choices still being saved, which the settings don't show yet. */
    private var saving = 0

    /** The text in the field arrived by itself and hasn't been sent. */
    private var pending = false
    private var languagesLoaded = false

    init {
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            core.online.events.collect {
                if (it is OnlineEvent.Translation) requests.answer(it.requestId, it.result)
            }
        }
        scope.launch { core.credentials.deepLKey.collect { key -> onKey(key?.tier != null) } }
        scope.launch {
            settings.settings.collect {
                if (it != null && saving == 0) {
                    adopt(it)
                    sendPending()
                }
            }
        }
    }

    /** First shows the tab, with [text] in the field, and sends it once it can. */
    fun open(text: String, selected: String, session: ReaderSession, appLanguage: String) {
        if (_ui.value != null) return
        this.appLanguage = appLanguage
        pending = true
        languagesLoaded = false
        _ui.value = TranslationUi(text, selected, hasKey = core.credentials.deepLKey.value?.tier != null)
        scope.launch {
            requests.attempt("reading the languages") {
                val book = session.onlineLanguages()?.written
                val languages = core.online.translationLanguages()
                val saved = settings.load()
                _ui.update { it?.copy(languages = languages, bookLanguage = book) }
                languagesLoaded = true
                if (saved != null) adopt(saved)
                sendPending()
            }
        }
    }

    fun edit(text: String) {
        val ui = _ui.value ?: return
        if (ui.text == text) return
        pending = false
        _ui.value = ui.copy(text = text, whole = text)
    }

    /** Puts a text typed on another tab in the field and sends it. */
    fun take(text: String) {
        _ui.update { it?.copy(text = text, whole = text, replaced = it.replaced + 1) }
        pending = true
        sendPending()
    }

    /** Sends a text that arrived and still waits, if the tab is there to show the answer. */
    fun sendPending() {
        val ui = _ui.value ?: return
        if (!pending || !shown() || !languagesLoaded || settings.settings.value == null || ui.target == null) return
        pending = false
        if (ui.canTranslate) send(ui.text)
    }

    /** Drops the send still waiting; the reader can send by hand. */
    fun dropPending() {
        pending = false
    }

    fun translate() {
        val ui = _ui.value ?: return
        if (ui.canTranslate) send(ui.text)
    }

    fun retry() {
        val asked = _ui.value?.asked ?: return
        if (!asked.waiting) send(asked.text)
    }

    /** Sends the shortened text the reader was shown. It stays out of the other tabs. */
    fun translateShortened() {
        val ui = _ui.value ?: return
        val shortened = ui.asked?.shortened ?: return
        _ui.value = ui.copy(text = shortened, replaced = ui.replaced + 1)
        send(shortened)
    }

    /** Puts the selected text back and sends it. */
    fun restore() {
        take(_ui.value?.selected ?: return)
    }

    fun chooseSource(code: String?) = choose { it.copy(source = code) }

    /** Saved for the phone. */
    fun chooseTarget(code: String) {
        choose { it.copy(target = code) }
        save { it.copy(translateLanguage = code) }
    }

    /** Saved for the phone. */
    fun chooseProvider(provider: TranslationProvider) {
        choose { it.copy(provider = provider) }
        save { it.copy(translateProvider = provider) }
    }

    /** The card closed. */
    fun close() {
        if (_ui.value == null) return
        requests.stop()
        _ui.value = null
    }

    /** A choice asks again for a text already sent, never for one still being written. */
    private fun choose(change: (TranslationUi) -> TranslationUi) {
        val ui = _ui.value ?: return
        val next = change(ui)
        if (next == ui) return
        _ui.value = next
        val asked = next.asked ?: return
        if (next.stale) drop() else send(asked.text)
    }

    private fun save(change: (PhoneSettings) -> PhoneSettings) {
        saving++
        scope.launch {
            try {
                requests.attempt("saving a choice") { settings.edit(change) }
            } finally {
                saving--
            }
        }
    }

    /** Takes the saved choices, which the Dictionaries page also changes. */
    private fun adopt(saved: PhoneSettings) {
        val ui = _ui.value ?: return
        val target = translationTarget(saved.translateLanguage, ui.languages, appLanguage)
        // The answer shown is in the old language.
        if (ui.target != null && ui.target != target) drop()
        _ui.update { it?.copy(target = target, provider = saved.translateProvider) }
    }

    private fun onKey(hasKey: Boolean) {
        val ui = _ui.value ?: return
        val error = (ui.asked?.result as? TranslationResult.Failed)?.error
        // Those were about the key that is gone.
        if (!hasKey && (error == OnlineError.KeyRejected || error == OnlineError.QuotaExceeded)) drop()
        _ui.update { it?.copy(hasKey = hasKey) }
    }

    private fun drop() {
        if (_ui.value?.asked == null) return
        requests.stop()
        _ui.update { it?.copy(asked = null) }
    }

    private fun send(text: String) {
        val ui = _ui.value ?: return
        val target = ui.target ?: return
        pending = false
        _ui.value = ui.copy(asked = TranslationAsked(text, ui.source))
        requests.send(
            ask = { core.online.translate(text, ui.source, target, ui.provider) },
            unavailable = { updateAsked { it.copy(unavailable = true) } },
            answered = ::show,
        )
    }

    private fun show(result: TranslationResult) {
        updateAsked { it.copy(result = result) }
        val error = (result as? TranslationResult.Failed)?.error as? OnlineError.TooLong ?: return
        val asked = _ui.value?.asked ?: return
        scope.launch {
            val shortened = requests.attempt("shortening ${error.length} characters") {
                core.online.shorten(asked.text, OnlineTool.Translation)
            } ?: return@launch
            updateAsked { if (it == asked) it.copy(shortened = shortened) else it }
        }
    }

    private fun updateAsked(change: (TranslationAsked) -> TranslationAsked) {
        _ui.update { ui -> ui?.copy(asked = ui.asked?.let(change)) }
    }
}
