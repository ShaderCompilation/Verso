package app.versoreader

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.versoreader.shared.core.AndroidLanguagePlatform
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class LanguagePlatformTest {
    @Test
    fun systemPerAppLocaleChoiceRoundTripsAcrossPlatformInstances() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val platform = AndroidLanguagePlatform(context)
        assertTrue("this test needs Android 13+ LocaleManager", platform.storesChoice)
        val original = platform.appLocale()
        try {
            platform.setAppLocale("en")
            assertEquals("en", platform.appLocale())
            assertEquals("the system keeps the choice", "en", AndroidLanguagePlatform(context).appLocale())

            platform.setAppLocale(null)
            assertNull(platform.appLocale())
            assertNull("empty app locales mean Follow phone", AndroidLanguagePlatform(context).appLocale())
        } finally {
            platform.setAppLocale(original)
        }
    }

    @Test
    fun phoneLanguagesAreOrderedAndDisplaysUseTheirOwnLanguage() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val platform = AndroidLanguagePlatform(context)
        assertTrue(platform.phoneLocales().isNotEmpty())
        assertEquals("Deutsch", platform.languageName("de-DE"))
        assertTrue(platform.languageName("fr").contains("fran", ignoreCase = true))
    }
}
