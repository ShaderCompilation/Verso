package app.versoreader.shared.core

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Saved language choice meaning the phone's languages decide. */
const val FOLLOW_PHONE = "phone"

/** One language the app has interface messages for. */
data class LocaleInfo(val code: String, val name: String)

/** What a language choice resolves to in this build. */
data class LanguageResolution(
    val code: String,
    val name: String,
    /** False when the choice wasn't translated and English was used instead. */
    val matched: Boolean,
)

/**
 * How the phone stores and reports app languages. Android 13+ keeps an
 * explicit per-app language in the system; older phones use Verso's setting.
 */
interface LanguagePlatform {
    /** True when the system's per-app language store decides the explicit choice. */
    val storesChoice: Boolean

    /** The system's explicit app language tag, or null when following the phone. */
    fun appLocale(): String?

    /** The phone's languages in order, as BCP 47 tags. */
    fun phoneLocales(): List<String>

    /** Sets the system's explicit app language, or null to follow the phone. */
    fun setAppLocale(tag: String?)

    /** A language's own name for a tag the app doesn't translate. */
    fun languageName(tag: String): String

    /** Changes when the platform's language state may have changed. */
    val changes: StateFlow<Int>

    /** Asks listeners to resolve the platform languages again. */
    fun refresh()
}

/** The resolved app language state the Appearance and Language pages show. */
data class AppLanguageState(
    val choice: String = FOLLOW_PHONE,
    val effective: String = "en",
    val resolvedName: String = "English",
    /** The language Follow phone resolves to, or the unsupported phone language's name. */
    val phoneName: String = "English",
    val phoneUnsupported: Boolean = false,
    val supported: List<LocaleInfo> = listOf(LocaleInfo("en", "English")),
    /** True once the language has been resolved against supported locales. */
    val ready: Boolean = false,
)

/** A no-op platform for tests that don't exercise phone languages. */
object EnglishLanguagePlatform : LanguagePlatform {
    private val revisions = MutableStateFlow(0)
    override val storesChoice: Boolean = false
    override fun appLocale(): String? = null
    override fun phoneLocales(): List<String> = listOf("en")
    override fun setAppLocale(tag: String?) = Unit
    override fun languageName(tag: String): String = tag
    override val changes: StateFlow<Int> = revisions.asStateFlow()
    override fun refresh() {
        revisions.value += 1
    }
}

/**
 * Resolves the language choice against the phone's languages and switches the
 * core's strings, returning what the pages show. The rule lives in Rust.
 */
suspend fun resolveAppLanguage(
    core: VersoCore,
    platform: LanguagePlatform,
    savedChoice: String?,
): AppLanguageState {
    val supported = core.interfaceLocales()
    val phoneTags = platform.phoneLocales().map { it.trim() }.filter { it.isNotEmpty() }
    val stored = if (platform.storesChoice) platform.appLocale() else savedChoice
    val requested = stored?.trim()?.takeIf { it.isNotEmpty() } ?: FOLLOW_PHONE
    val effective = core.applyAppLanguage(requested, phoneTags)
    val phone = core.resolveLanguage(FOLLOW_PHONE, phoneTags)
    val followingPhone = requested.equals(FOLLOW_PHONE, ignoreCase = true)
    val choice = when {
        followingPhone -> FOLLOW_PHONE
        effective.matched -> effective.code
        else -> supported.firstOrNull { it.code == "en" }?.code ?: "en"
    }
    val phoneUnsupported = !phone.matched && phoneTags.isNotEmpty()
    val phoneName = if (phoneUnsupported) platform.languageName(phoneTags.first()) else phone.name
    return AppLanguageState(
        choice = choice,
        effective = effective.code,
        resolvedName = effective.name,
        phoneName = phoneName,
        phoneUnsupported = phoneUnsupported,
        supported = supported,
        ready = true,
    )
}
