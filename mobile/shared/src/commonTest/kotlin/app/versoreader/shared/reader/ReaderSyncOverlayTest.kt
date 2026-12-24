package app.versoreader.shared.reader

import app.versoreader.shared.core.ReaderSyncOffer
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.SyncOfferForm
import app.versoreader.shared.design.nowSeconds
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ReaderSyncOverlayTest {
    private class CopyStrings : Strings {
        override val code = "en"
        override val name = "English"
        override fun t(id: String): String = when (id) {
            "sync-offer-newer" -> "Newer position"
            "sync-offer-go" -> "Go there"
            "sync-offer-stay" -> "Stay here"
            "sync-offer-back" -> "Go back"
            "sync-offer-moved" -> "Moved"
            else -> id
        }
        override fun fmt(id: String, args: Map<String, String>): String {
            val template = when (id) {
                "sync-offer-page" -> "page { \$page }"
                "sync-offer-here" -> "This phone is on { \$page }."
                "sync-offer-pill-both" -> "{ \$device } is on { \$page }"
                "sync-offer-pill-page" -> "Newer position on { \$page }"
                "sync-offer-pill-device" -> "{ \$device } has a newer position"
                "sync-offer-moved-to-from" -> "Moved to { \$page } from { \$device }"
                "sync-offer-moved-to" -> "Moved to { \$page }"
                "sync-offer-moved-from" -> "Moved from { \$device }"
                "sync-offer-from" -> "from { \$device }"
                else -> id
            }
            return args.entries.fold(template) { text, (key, value) -> text.replace("{ \$$key }", value) }
        }
        override fun count(id: String, count: Long): String = when (id) {
            "sync-ago-minutes" -> "$count min ago"
            "sync-ago-hours" -> "$count hours ago"
            "sync-ago-days" -> "$count days ago"
            else -> id
        }
    }

    private val strings = CopyStrings()
    private val ago = nowSeconds() - 300

    private fun offer(
        form: SyncOfferForm = SyncOfferForm.Card,
        device: String = "Kindle",
        label: String? = "62",
        leftAt: Long = ago,
        fromLabel: String? = "43",
    ) = ReaderSyncOffer(form, device, leftAt, 5_000, label, fromLabel)

    private fun isolated(name: String) = "\u2068$name\u2069"

    @Test
    fun theCardSaysOnlyWhatIsKnownWithoutHoles() {
        val kindle = isolated("Kindle")
        val full = syncCardCopy(strings, offer())
        assertEquals(kindle, full.device)
        assertEquals("page 62 · 5 min ago", full.details)
        assertEquals("This phone is on page 43.", full.here)
        assertEquals("$kindle · page 62 · 5 min ago", full.title)
        assertEquals("$kindle · page 62 · 5 min ago. This phone is on page 43.", full.announcement)

        val nothing = syncCardCopy(strings, offer(device = "  ", label = null, leftAt = 0, fromLabel = null))
        assertNull(nothing.device)
        assertNull(nothing.details)
        assertNull(nothing.here)
        assertEquals("Newer position", nothing.title)
        assertEquals("Newer position", nothing.announcement)

        val deviceAndTime = syncCardCopy(strings, offer(label = null, fromLabel = null))
        assertEquals(kindle, deviceAndTime.device)
        assertEquals("5 min ago", deviceAndTime.details)
        assertEquals("$kindle · 5 min ago", deviceAndTime.title)
        assertNull(deviceAndTime.here)

        val pageOnly = syncCardCopy(strings, offer(device = "", label = "62", leftAt = 0, fromLabel = "43"))
        assertNull(pageOnly.device)
        assertEquals("page 62", pageOnly.details)
        assertEquals("page 62", pageOnly.title)
        assertEquals("This phone is on page 43.", pageOnly.here)
    }

    @Test
    fun thePillAndMoveNoticeLeaveOutWhatIsUnknown() {
        val kindle = isolated("Kindle")
        val both = syncPillCopy(strings, offer(form = SyncOfferForm.Pill))
        assertEquals("$kindle is on page 62", both.prefix)
        assertEquals("$kindle is on page 62 · Go there", both.text)
        assertEquals("$kindle is on page 62. Go there", both.announcement)
        assertEquals("Newer position on page 62", syncPillCopy(strings, offer(device = "")).prefix)
        assertEquals("$kindle has a newer position", syncPillCopy(strings, offer(label = null)).prefix)
        assertEquals("Newer position", syncPillCopy(strings, offer(device = "", label = null)).prefix)

        val moved = syncMovedCopy(strings, offer(form = SyncOfferForm.Moved))
        assertEquals("Moved to page 62 from $kindle", moved.title)
        assertEquals("from $kindle", moved.fromLine)
        assertEquals("Moved to page 62", syncMovedCopy(strings, offer(form = SyncOfferForm.Moved, device = "")).title)
        assertEquals("Moved from $kindle", syncMovedCopy(strings, offer(form = SyncOfferForm.Moved, label = null)).title)
        assertEquals("Moved", syncMovedCopy(strings, offer(form = SyncOfferForm.Moved, device = "", label = null)).title)
    }

    @Test
    fun theDeviceNameIsPlainTextIsolatedForBidi() {
        assertEquals("\u2068Kindle\u2069", syncDeviceName(" Kindle "))
        assertEquals("\u2068Kindle\u2069", syncDeviceName("Kin\u202Edle"))
        assertNull(syncDeviceName("   "))
    }

    @Test
    fun oneThingAtTheEdgeAtATime() {
        val card = offer()
        val state = ReaderUiState(syncOffer = card)
        val empty = ReaderAnnotationUi()
        assertTrue(syncOfferLayerShown(state, empty))
        assertTrue(syncOfferHidesReturn(card), "the question takes Return's place")
        assertTrue(syncOfferHidesReturn(card.copy(form = SyncOfferForm.Moved)), "so does the move notice")
        assertFalse(syncOfferHidesReturn(card.copy(form = SyncOfferForm.Pill)), "the late pill shares the edge")

        assertFalse(syncOfferLayerShown(state.copy(finish = ReaderFinish(notesFollow = false)), empty))
        assertFalse(syncOfferLayerShown(state.copy(search = ReaderSearchUi()), empty))
        assertFalse(syncOfferLayerShown(state.copy(sheet = ReaderSheet.Contents), empty))
        assertFalse(syncOfferLayerShown(state, ReaderAnnotationUi(selectionMenu = true)))
    }
}
