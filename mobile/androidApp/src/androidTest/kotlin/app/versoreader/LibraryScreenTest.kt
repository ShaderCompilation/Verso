package app.versoreader

import androidx.activity.compose.setContent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import app.versoreader.shared.LocalReducedMotion
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.design.VersoTheme
import app.versoreader.shared.i18n.LocalStrings
import app.versoreader.shared.imports.ImportStatus
import app.versoreader.shared.library.LibraryPosition
import app.versoreader.shared.library.LibraryScreen
import app.versoreader.shared.library.LibraryUiState
import app.versoreader.shared.library.LibraryViewMode
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/** Library's real layout around its list. */
@RunWith(AndroidJUnit4::class)
class LibraryScreenTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    @Test
    fun theStatusLineComesAndGoesWithoutMovingTheScrollPlace() {
        val books = (0 until 60).map { index ->
            BookItem(
                id = "book-$index", title = "Book $index", authors = "An Author", series = "", seriesIndex = "",
                seriesNumber = "", format = "EPUB", coverKey = null, available = true,
            )
        }
        for (mode in LibraryViewMode.entries) {
            val start = LibraryPosition(index = 24, offset = 37)
            var status by mutableStateOf<ImportStatus?>(null)
            var place = LibraryPosition()
            ActivityScenario.launch(GalleryActivity::class.java).use { scenario ->
                scenario.onActivity { activity ->
                    val app = activity.application as VersoApplication
                    val strings = runBlocking { app.core.strings.filterNotNull().first() }
                    activity.setContent {
                        CompositionLocalProvider(LocalStrings provides strings, LocalReducedMotion provides false) {
                            VersoTheme {
                                LibraryScreen(
                                    state = LibraryUiState(books = books, bookLayout = mode),
                                    importStatus = status,
                                    imageLoader = app.imageLoader,
                                    onViewModeChange = {}, onSortChange = {}, onBrowseChange = {}, onOpenGroup = {},
                                    onCloseGroup = {}, onOpenSearch = {}, onCloseSearch = {}, onQueryChange = {},
                                    onOpenBook = {}, onBookActions = {}, onImport = {},
                                    savedPosition = { start },
                                    onPositionChange = { key, position -> if (key.startsWith("AllBooks")) place = position },
                                )
                            }
                        }
                    }
                }
                val unreadable = "3 books couldn't be read yet"
                await("first layout") { place == start }
                instrumentation.runOnMainSync { status = ImportStatus.Done(ready = 60, failed = 3) }
                await("line shown") { shown(unreadable) }
                SystemClock.sleep(SETTLE_MS)
                assertEquals("$mode with the line", start, place)
                instrumentation.runOnMainSync { status = null }
                await("line gone") { !shown(unreadable) }
                SystemClock.sleep(SETTLE_MS)
                assertEquals("$mode without the line", start, place)
            }
        }
    }

    private fun shown(text: String): Boolean {
        fun find(node: AccessibilityNodeInfo?): Boolean = node != null &&
            (node.text?.toString() == text || (0 until node.childCount).any { find(node.getChild(it)) })
        return find(instrumentation.uiAutomation.rootInActiveWindow)
    }

    private fun await(what: String, done: () -> Boolean) {
        val deadline = SystemClock.uptimeMillis() + 10_000
        while (!done()) {
            check(SystemClock.uptimeMillis() < deadline) { "timed out: $what" }
            SystemClock.sleep(50)
        }
    }

    private companion object {
        /** Longer than the line's slide. */
        const val SETTLE_MS = 500L
    }
}
