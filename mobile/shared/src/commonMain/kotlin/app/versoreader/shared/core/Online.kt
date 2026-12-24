package app.versoreader.shared.core

import kotlinx.coroutines.flow.SharedFlow

/** The two online tools. A new request replaces the older one of the same tool. */
enum class OnlineTool { Wikipedia, Translation }

enum class TranslationProvider { Google, DeepL }

/** A language for a picker, with its English name. */
data class OnlineLanguage(val code: String, val name: String)

/** The open book's languages for the online tools. */
data class ReaderOnlineLanguages(
    /** The Wikipedia to ask: chosen for this book, else its language's, else English. */
    val wikipedia: String,
    /** The Wikipedia in the book's language, if there is one. */
    val bookWikipedia: String?,
    /** The book's language, if it can be translated. */
    val written: String?,
)

sealed interface WikiBlock {
    /** Level 2 is a section, 3 a subsection and so on. */
    data class Heading(val level: Int, val text: String) : WikiBlock
    data class Paragraph(val text: String) : WikiBlock
}

data class WikiArticle(
    val edition: String,
    val title: String,
    val redirectedFrom: String?,
    val url: String,
    /** A list of the title's meanings rather than an article. */
    val disambiguation: Boolean,
    val blocks: List<WikiBlock>,
)

data class WikiHit(val title: String, val redirect: String?, val snippet: String)

sealed interface WikipediaResult {
    /** The best match, or the article asked for by title (no [others]). */
    data class Article(val article: WikiArticle, val others: List<WikiHit>) : WikipediaResult

    /** No clear best match; [suggestion] is another spelling to search for. */
    data class Matches(val hits: List<WikiHit>, val suggestion: String?) : WikipediaResult
    data class NoResult(val suggestion: String?) : WikipediaResult
    data class Failed(val error: OnlineError, val retryable: Boolean) : WikipediaResult
}

/** Why Google answered although DeepL was asked for. */
sealed interface TranslationFallback {
    data object NoKey : TranslationFallback
    data class Into(val language: String) : TranslationFallback
    data class From(val language: String) : TranslationFallback
}

data class OnlineTranslation(
    val text: String,
    val detected: String?,
    /** The source was detected and is the target, so another one is needed. */
    val alreadyInTarget: Boolean,
    /** The service that answered. */
    val provider: TranslationProvider,
    val fallback: TranslationFallback?,
)

sealed interface TranslationResult {
    data class Done(val translation: OnlineTranslation) : TranslationResult
    data class Failed(val error: OnlineError, val retryable: Boolean) : TranslationResult
}

sealed interface OnlineError {
    data object Offline : OnlineError

    /** On a network that isn't usable yet. */
    data object Connecting : OnlineError
    data object Timeout : OnlineError
    data object Unreachable : OnlineError

    /** The secure connection failed: the phone's clock may be wrong. */
    data object Tls : OnlineError
    data class ServerStatus(val code: Int) : OnlineError
    data class ServerRefused(val code: String) : OnlineError
    data object TooLarge : OnlineError
    data object Unreadable : OnlineError
    data object NoArticle : OnlineError

    /** Refused before sending; counted in Unicode code points. */
    data class TooLong(val length: Int, val limit: Int) : OnlineError
    data object SameLanguage : OnlineError
    data class UnsupportedLanguage(val language: String) : OnlineError
    data object KeyRejected : OnlineError

    /** The saved DeepL key couldn't be read for now, so nothing was sent. */
    data object KeyUnreadable : OnlineError
    data object QuotaExceeded : OnlineError

    /** Nothing to send. */
    data object Empty : OnlineError
}

sealed interface OnlineEvent {
    val requestId: Long

    data class Wikipedia(override val requestId: Long, val result: WikipediaResult) : OnlineEvent
    data class Translation(override val requestId: Long, val result: TranslationResult) : OnlineEvent
}

/**
 * Wikipedia and translation. Nothing is sent except by [wikipedia], [article] and
 * [translate]; each returns its request id, or null when lookups aren't available,
 * and answers in [events]. A replaced or cancelled request never answers.
 */
interface OnlineLookups {
    val events: SharedFlow<OnlineEvent>

    /** Searches the Wikipedia in [edition]; over 300 code points is refused, never cut. */
    suspend fun wikipedia(query: String, edition: String): Long?

    /** Opens another article by a hit's title; replaces a search. */
    suspend fun article(title: String, edition: String): Long?

    /** Translates, detecting the language when [source] is null; over 4,000 code points is refused. */
    suspend fun translate(text: String, source: String?, target: String, provider: TranslationProvider): Long?

    suspend fun cancel(tool: OnlineTool)

    /**
     * [text] cut to what [tool] takes, for the reader to choose: the first sentence if
     * it fits, else up to a word boundary. Null when unavailable.
     */
    suspend fun shorten(text: String, tool: OnlineTool): String?

    suspend fun wikipediaEditions(): List<OnlineLanguage>

    suspend fun translationLanguages(): List<OnlineLanguage>
}
