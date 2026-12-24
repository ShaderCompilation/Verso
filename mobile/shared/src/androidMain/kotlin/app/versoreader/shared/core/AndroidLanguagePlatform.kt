package app.versoreader.shared.core

import android.app.LocaleManager
import android.content.Context
import android.content.res.Resources
import android.os.Build
import android.os.LocaleList
import java.util.Locale
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Platform languages on Android. Android 13+ keeps an app's explicit language
 * in LocaleManager (the same choice as Android Settings); older versions leave
 * the choice to Verso's settings and follow the phone's languages.
 */
class AndroidLanguagePlatform(context: Context) : LanguagePlatform {
    private val appContext = context.applicationContext
    private val manager: LocaleManager? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            appContext.getSystemService(LocaleManager::class.java)
        } else {
            null
        }
    private val revisions = MutableStateFlow(0)

    override val storesChoice: Boolean get() = manager != null
    override val changes: StateFlow<Int> = revisions.asStateFlow()

    override fun appLocale(): String? {
        val localeManager = manager ?: return null
        val locales = localeManager.applicationLocales
        if (locales.isEmpty) return null
        return locales[0].toLanguageTag().takeIf { it.isNotBlank() && it != "und" }
    }

    override fun phoneLocales(): List<String> {
        val locales = if (Build.VERSION.SDK_INT >= 34) {
            manager?.systemLocales
        } else {
            null
        } ?: Resources.getSystem().configuration.locales
        return (0 until locales.size()).map { locales[it].toLanguageTag() }
            .filter { it.isNotBlank() && it != "und" }
    }

    override fun setAppLocale(tag: String?) {
        val localeManager = manager ?: return
        try {
            val locales = if (tag.isNullOrBlank()) {
                LocaleList.getEmptyLocaleList()
            } else {
                LocaleList.forLanguageTags(tag)
            }
            localeManager.setApplicationLocales(locales)
        } catch (e: Exception) {
            VersoLog.e("Language", "setting the app language failed: $e")
        }
    }

    override fun languageName(tag: String): String {
        val base = tag.trim().substringBefore('-').substringBefore('_')
        val locale = Locale.forLanguageTag(base.ifBlank { tag.trim() })
        val name = locale.getDisplayName(locale)
        if (name.isBlank()) return tag
        return name.replaceFirstChar { if (it.isLowerCase()) it.titlecase(locale) else it.toString() }
    }

    override fun refresh() {
        revisions.value += 1
    }
}
