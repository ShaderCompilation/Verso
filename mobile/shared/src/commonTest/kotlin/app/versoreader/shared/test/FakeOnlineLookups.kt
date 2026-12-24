package app.versoreader.shared.test

import app.versoreader.shared.core.OnlineEvent
import app.versoreader.shared.core.OnlineLanguage
import app.versoreader.shared.core.OnlineLookups
import app.versoreader.shared.core.OnlineTool
import app.versoreader.shared.core.TranslationProvider
import kotlinx.coroutines.flow.MutableSharedFlow

/** Records what was asked; a test answers by emitting into [events]. */
class FakeOnlineLookups : OnlineLookups {
    data class Translation(
        val text: String,
        val source: String?,
        val target: String,
        val provider: TranslationProvider,
    )

    override val events = MutableSharedFlow<OnlineEvent>(extraBufferCapacity = 16)

    /** Query or title to edition. */
    val searches = mutableListOf<Pair<String, String>>()
    val articles = mutableListOf<Pair<String, String>>()
    val translations = mutableListOf<Translation>()
    val cancelled = mutableListOf<OnlineTool>()
    var available = true
    var shortened: String? = null
    var editions = listOf(OnlineLanguage("en", "English"), OnlineLanguage("fr", "French"))
    var languages = editions
    private var lastId = 0L

    private fun issue(record: () -> Unit): Long? {
        if (!available) return null
        record()
        return ++lastId
    }

    override suspend fun wikipedia(query: String, edition: String) = issue { searches += query to edition }

    override suspend fun article(title: String, edition: String) = issue { articles += title to edition }

    override suspend fun translate(text: String, source: String?, target: String, provider: TranslationProvider) =
        issue { translations += Translation(text, source, target, provider) }

    override suspend fun cancel(tool: OnlineTool) {
        cancelled += tool
    }

    override suspend fun shorten(text: String, tool: OnlineTool) = shortened ?: text

    override suspend fun wikipediaEditions() = editions

    override suspend fun translationLanguages() = languages
}
