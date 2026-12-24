package app.versoreader.shared.core

import kotlin.coroutines.resume
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import uniffi.verso_mobile.App
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.Online as RustOnline
import uniffi.verso_mobile.OnlineError as RustOnlineError
import uniffi.verso_mobile.OnlineEvent as RustOnlineEvent
import uniffi.verso_mobile.OnlineLanguage as RustOnlineLanguage
import uniffi.verso_mobile.OnlineTool as RustOnlineTool
import uniffi.verso_mobile.TranslationFallback as RustTranslationFallback
import uniffi.verso_mobile.TranslationProvider as RustTranslationProvider
import uniffi.verso_mobile.TranslationResult as RustTranslationResult
import uniffi.verso_mobile.WikiArticle as RustWikiArticle
import uniffi.verso_mobile.WikiBlock as RustWikiBlock
import uniffi.verso_mobile.WikiHit as RustWikiHit
import uniffi.verso_mobile.WikipediaResult as RustWikipediaResult

/**
 * [OnlineLookups] over the UniFFI object, which is made on first use and only
 * touched on the bridge dispatcher. [AndroidVersoCore] drains and closes it.
 * A panic in Rust closes the object for good, so the next call makes a new one.
 */
internal class AndroidOnline(
    private val dispatcher: BridgeDispatcher,
    private val app: () -> App?,
) : OnlineLookups {
    private var handle: RustOnline? = null

    /** Each tool's request that hasn't been answered; on the dispatcher. */
    private val waiting = mutableMapOf<OnlineTool, Long>()
    private val flow = MutableSharedFlow<OnlineEvent>(extraBufferCapacity = 16)
    override val events: SharedFlow<OnlineEvent> = flow.asSharedFlow()

    override suspend fun wikipedia(query: String, edition: String): Long? =
        request(OnlineTool.Wikipedia) { it.wikipedia(query, edition) }

    override suspend fun article(title: String, edition: String): Long? =
        request(OnlineTool.Wikipedia) { it.article(title, edition) }

    override suspend fun translate(
        text: String,
        source: String?,
        target: String,
        provider: TranslationProvider,
    ): Long? = request(OnlineTool.Translation) { it.translate(text, source, target, provider.toRust()) }

    override suspend fun cancel(tool: OnlineTool) {
        // Only an existing object has something to cancel.
        onDispatcher {
            waiting.remove(tool)
            handle?.let { online -> use(online) { it.cancel(tool.toRust()) } }
        }
    }

    override suspend fun shorten(text: String, tool: OnlineTool): String? =
        ask { it.shorten(text, tool.toRust()) }

    override suspend fun wikipediaEditions(): List<OnlineLanguage> =
        onDispatcher { uniffi.verso_mobile.wikipediaEditions().map { it.toModel() } }.orEmpty()

    override suspend fun translationLanguages(): List<OnlineLanguage> =
        onDispatcher { uniffi.verso_mobile.translationLanguages().map { it.toModel() } }.orEmpty()

    /** Publishes the answers that are ready; on the dispatcher. */
    fun drain() {
        val online = handle ?: return
        try {
            drain(online)
        } catch (t: Throwable) {
            VersoLog.e("Online", "drain failed: $t")
            // The answers taken with it are lost.
            lose()
        }
    }

    private fun drain(online: RustOnline) {
        for (event in online.drain()) {
            when (event) {
                is RustOnlineEvent.Wikipedia -> {
                    waiting.remove(OnlineTool.Wikipedia, event.requestId.toLong())
                    publish(OnlineEvent.Wikipedia(event.requestId.toLong(), event.result.toModel()))
                }
                is RustOnlineEvent.Translation -> {
                    waiting.remove(OnlineTool.Translation, event.requestId.toLong())
                    publish(OnlineEvent.Translation(event.requestId.toLong(), event.result.toModel()))
                }
            }
        }
    }

    private fun publish(event: OnlineEvent) {
        if (!flow.tryEmit(event)) VersoLog.w("Online", "answer dropped: a collector is behind")
    }

    /** Lets go of the object; on the dispatcher. */
    fun close() {
        try {
            handle?.close()
        } catch (_: Exception) {
        }
        handle = null
        waiting.clear()
    }

    private suspend fun request(tool: OnlineTool, block: (RustOnline) -> ULong): Long? =
        ask { online -> block(online).toLong().also { waiting[tool] = it } }

    private suspend fun <T> ask(block: (RustOnline) -> T): T? = onDispatcher {
        val online = handle ?: app()?.online()?.also { handle = it }
        online?.let { use(it, block) }
    }

    /** Calls [block], and drops an object that a panic closed: its requests never answer. */
    private fun <T> use(online: RustOnline, block: (RustOnline) -> T): T = try {
        block(online)
    } catch (e: MobileException) {
        if (e is MobileException.Panicked || e is MobileException.Closed) lose()
        throw e
    }

    private fun lose() {
        val unanswered = waiting.toMap()
        close()
        for ((tool, id) in unanswered) {
            publish(
                when (tool) {
                    OnlineTool.Wikipedia ->
                        OnlineEvent.Wikipedia(id, WikipediaResult.Failed(OnlineError.Unreadable, retryable = true))
                    OnlineTool.Translation ->
                        OnlineEvent.Translation(id, TranslationResult.Failed(OnlineError.Unreadable, retryable = true))
                },
            )
        }
    }

    private suspend fun <T> onDispatcher(block: () -> T): T? = suspendCancellableCoroutine { continuation ->
        val posted = dispatcher.post {
            if (continuation.isActive) {
                // A caller left waiting would hang its screen.
                val result = try {
                    block()
                } catch (t: Throwable) {
                    VersoLog.e("Online", "bridge call failed: $t")
                    null
                }
                continuation.resume(result)
            }
        }
        if (!posted && continuation.isActive) continuation.resume(null)
    }
}

private fun OnlineTool.toRust() = when (this) {
    OnlineTool.Wikipedia -> RustOnlineTool.WIKIPEDIA
    OnlineTool.Translation -> RustOnlineTool.TRANSLATION
}

internal fun TranslationProvider.toRust() = when (this) {
    TranslationProvider.Google -> RustTranslationProvider.GOOGLE
    TranslationProvider.DeepL -> RustTranslationProvider.DEEP_L
}

internal fun RustTranslationProvider.toModel() = when (this) {
    RustTranslationProvider.GOOGLE -> TranslationProvider.Google
    RustTranslationProvider.DEEP_L -> TranslationProvider.DeepL
}

private fun RustOnlineLanguage.toModel() = OnlineLanguage(code, name)

private fun RustWikiHit.toModel() = WikiHit(title, redirect, snippet)

private fun RustWikiArticle.toModel() = WikiArticle(
    edition = edition,
    title = title,
    redirectedFrom = redirectedFrom,
    url = url,
    disambiguation = disambiguation,
    blocks = blocks.map {
        when (it) {
            is RustWikiBlock.Heading -> WikiBlock.Heading(it.level.toInt(), it.text)
            is RustWikiBlock.Paragraph -> WikiBlock.Paragraph(it.text)
        }
    },
)

private fun RustWikipediaResult.toModel(): WikipediaResult = when (this) {
    is RustWikipediaResult.Article -> WikipediaResult.Article(article.toModel(), others.map { it.toModel() })
    is RustWikipediaResult.Matches -> WikipediaResult.Matches(hits.map { it.toModel() }, suggestion)
    is RustWikipediaResult.NoResult -> WikipediaResult.NoResult(suggestion)
    is RustWikipediaResult.Failed -> WikipediaResult.Failed(error.toModel(), retryable)
}

private fun RustTranslationResult.toModel(): TranslationResult = when (this) {
    is RustTranslationResult.Done -> TranslationResult.Done(
        OnlineTranslation(
            text = translation.text,
            detected = translation.detected,
            alreadyInTarget = translation.alreadyInTarget,
            provider = translation.provider.toModel(),
            fallback = translation.fallback?.let {
                when (it) {
                    RustTranslationFallback.NoKey -> TranslationFallback.NoKey
                    is RustTranslationFallback.Into -> TranslationFallback.Into(it.language)
                    is RustTranslationFallback.From -> TranslationFallback.From(it.language)
                }
            },
        ),
    )
    is RustTranslationResult.Failed -> TranslationResult.Failed(error.toModel(), retryable)
}

private fun RustOnlineError.toModel(): OnlineError = when (this) {
    RustOnlineError.Offline -> OnlineError.Offline
    RustOnlineError.Connecting -> OnlineError.Connecting
    RustOnlineError.Timeout -> OnlineError.Timeout
    RustOnlineError.Unreachable -> OnlineError.Unreachable
    RustOnlineError.Tls -> OnlineError.Tls
    is RustOnlineError.ServerStatus -> OnlineError.ServerStatus(code.toInt())
    is RustOnlineError.ServerRefused -> OnlineError.ServerRefused(code)
    RustOnlineError.TooLarge -> OnlineError.TooLarge
    RustOnlineError.Unreadable -> OnlineError.Unreadable
    RustOnlineError.NoArticle -> OnlineError.NoArticle
    is RustOnlineError.TooLong -> OnlineError.TooLong(length.toInt(), limit.toInt())
    RustOnlineError.SameLanguage -> OnlineError.SameLanguage
    is RustOnlineError.UnsupportedLanguage -> OnlineError.UnsupportedLanguage(language)
    RustOnlineError.KeyRejected -> OnlineError.KeyRejected
    RustOnlineError.KeyUnreadable -> OnlineError.KeyUnreadable
    RustOnlineError.QuotaExceeded -> OnlineError.QuotaExceeded
    RustOnlineError.Empty -> OnlineError.Empty
}
