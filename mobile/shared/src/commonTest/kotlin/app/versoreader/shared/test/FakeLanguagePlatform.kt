package app.versoreader.shared.test

import app.versoreader.shared.core.LanguagePlatform
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** In-memory [LanguagePlatform] for common tests. */
class FakeLanguagePlatform(
    override val storesChoice: Boolean = false,
    var appLocaleTag: String? = null,
    var phoneTags: List<String> = listOf("en"),
) : LanguagePlatform {
    private val revisions = MutableStateFlow(0)
    override val changes: StateFlow<Int> = revisions.asStateFlow()
    var localeWrites = mutableListOf<String?>()

    override fun appLocale(): String? = appLocaleTag

    override fun phoneLocales(): List<String> = phoneTags

    override fun setAppLocale(tag: String?) {
        localeWrites += tag
        appLocaleTag = tag
    }

    override fun languageName(tag: String): String = when (tag.substringBefore('-').lowercase()) {
        "de" -> "Deutsch"
        "es" -> "Español"
        "fr" -> "Français"
        else -> tag
    }

    override fun refresh() {
        revisions.value += 1
    }
}
