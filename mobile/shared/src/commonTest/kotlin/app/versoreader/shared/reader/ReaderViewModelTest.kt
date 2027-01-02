package app.versoreader.shared.reader

import androidx.compose.ui.graphics.ImageBitmap
import androidx.lifecycle.viewModelScope
import app.versoreader.shared.core.AudioKind
import app.versoreader.shared.core.AudioPoint
import app.versoreader.shared.core.CueGeometry
import app.versoreader.shared.core.OpenAudioResult
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.PlaybackProblem
import app.versoreader.shared.core.ReaderCue
import app.versoreader.shared.playback.SessionAudioPlayer
import app.versoreader.shared.test.FakeAudioBackend
import app.versoreader.shared.test.FakeAudioSession
import app.versoreader.shared.test.FakeLanguagePlatform
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import app.versoreader.shared.core.BookItem
import app.versoreader.shared.core.LibrarySnapshot
import app.versoreader.shared.core.AnnotationItem
import app.versoreader.shared.core.AnnotationKind
import app.versoreader.shared.core.AnnotationsSnapshot
import app.versoreader.shared.core.ContentsEntry
import app.versoreader.shared.core.FinishUndo
import app.versoreader.shared.core.FixedCrop
import app.versoreader.shared.core.FixedFit
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightMark
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.LookupDictionary
import app.versoreader.shared.core.LookupEntry
import app.versoreader.shared.core.LookupMatch
import app.versoreader.shared.core.LookupResult
import app.versoreader.shared.core.LookupState
import app.versoreader.shared.core.OpenReaderResult
import app.versoreader.shared.core.PagePixels
import app.versoreader.shared.core.ReaderChrome
import app.versoreader.shared.core.ReaderContents
import app.versoreader.shared.core.ReaderNarration
import app.versoreader.shared.core.ReaderEvent
import app.versoreader.shared.core.ReaderFailure
import app.versoreader.shared.core.ReaderFootnote
import app.versoreader.shared.core.ReaderImage
import app.versoreader.shared.core.ReaderJump
import app.versoreader.shared.core.ReaderScreen
import app.versoreader.shared.core.ReaderSelection
import app.versoreader.shared.core.CompanionPair
import app.versoreader.shared.core.HandoffMatch
import app.versoreader.shared.core.ReaderHandoff
import app.versoreader.shared.core.ReaderSyncOffer
import app.versoreader.shared.core.ReaderTap
import app.versoreader.shared.core.ReadingDirection
import app.versoreader.shared.core.ReturnHistory
import app.versoreader.shared.core.SearchHitMark
import app.versoreader.shared.core.SearchMatch
import app.versoreader.shared.core.SearchSnapshot
import app.versoreader.shared.core.SelectionHandle
import app.versoreader.shared.core.SelectionHandleGeometry
import app.versoreader.shared.core.SelectionRect
import app.versoreader.shared.core.StatsRead
import app.versoreader.shared.core.StatsTotals
import app.versoreader.shared.core.SyncOfferForm
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.Theme
import app.versoreader.shared.core.WHOLE_CUE
import app.versoreader.shared.settings.SettingsStore
import app.versoreader.shared.settings.footerLeftField
import app.versoreader.shared.settings.footerRightField
import app.versoreader.shared.test.AddHighlightCall
import app.versoreader.shared.test.FakeImageBitmap
import app.versoreader.shared.test.FakeLinkOpener
import app.versoreader.shared.test.FakePageDecoder
import app.versoreader.shared.test.FakeReaderSession
import app.versoreader.shared.test.FakeSharing
import app.versoreader.shared.test.FakeVersoCore
import app.versoreader.shared.test.HighlightSelectionCall
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue

@OptIn(ExperimentalCoroutinesApi::class)
class ReaderViewModelTest {
    private val dispatcher = StandardTestDispatcher()
    private val screen = ReaderScreen(width = 400, height = 600, dpi = 160)

    @BeforeTest
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @AfterTest
    fun tearDown() {
        Dispatchers.resetMain()
    }

    private fun TestScope.open(
        core: FakeVersoCore,
        viewModel: ReaderViewModel,
        bookId: String = "book",
    ): FakeReaderSession {
        viewModel.open(bookId, screen)
        advanceUntilIdle()
        return core.reader.value as FakeReaderSession
    }

    @Test
    fun narrationFollowsLiveClipsAcrossLayoutsAndBackgroundChapters() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val backend = FakeAudioBackend()
        val player = SessionAudioPlayer(core, backend, FakeLanguagePlatform(), backgroundScope) { currentTime }
        val audio = FakeAudioSession("book")
        val opened = audio.opened.value!!
        val saved = AudioPoint(0, 22_500)
        audio.opened.value = opened.copy(kind = AudioKind.Readaloud, tracks = List(3) { opened.tracks.single() }, place = saved)
        core.openAudioResult = OpenAudioResult.Opened(audio)
        val vm = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), audioPlayer = player)
        val first = open(core, vm)
        val narration = ReaderNarration(
            listOf(
                ReaderCue(0, 22_000, 23_000), ReaderCue(0, 23_000, 39_000), ReaderCue(0, 39_000, null),
                ReaderCue(1, 0, null), ReaderCue(2, 0, 12_000), ReaderCue(2, 12_000, null),
            ),
            saved,
            listened = true,
        )
        val shape = CueGeometry(listOf(0), listOf(SelectionRect(2, 4, 40, 20)), listOf(null))
        first.page.value = first.page.value!!.copy(revision = 1, cueRects = listOf(shape))
        first.sentences[2] = listOf(shape.copy(cues = listOf(1)))
        first.narration.value = narration
        player.play("book")
        runCurrent()
        assertEquals(saved, backend.at)
        assertEquals(shape, vm.readaloud.state.value?.geometry)
        assertNull(first.cueLookup, "visible cues need no engine request")
        backend.playTo(23_000)
        advanceTimeBy(501)
        val ask = assertNotNull(first.cueLookup)
        assertEquals(1, ask.cue)
        first.emit(ask.copy(page = 2))
        runCurrent()
        assertEquals(listOf(2), first.pageJumps)

        vm.previewTypography(core.settings.phoneSettings.typography)
        backend.playTo(41_000)
        advanceTimeBy(1_001)
        assertEquals(ask, first.cueLookup)
        vm.endPreview()
        runCurrent()
        val beforeRotation = assertNotNull(first.cueLookup)
        assertEquals(2, beforeRotation.cue)
        first.layout.value = first.layout.value!!.copy(generation = 2)
        first.page.value = first.pageAt(1)
        runCurrent()
        val relocated = assertNotNull(first.cueLookup)
        assertEquals(2L, relocated.generation)
        first.emit(beforeRotation.copy(page = 9))
        first.emit(relocated.copy(page = 3))
        runCurrent()
        assertEquals(listOf(2, 3), first.pageJumps)
        assertEquals(AudioPoint(0, 41_000), backend.at)
        assertTrue(backend.seeks.isEmpty())

        vm.turn(true)
        runCurrent()
        assertTrue(vm.readaloud.state.value!!.freeRoam)
        vm.readaloud.syncToAudio()
        first.emit(first.cueLookup!!.copy(page = 3))
        runCurrent()
        assertFalse(vm.readaloud.state.value!!.freeRoam)
        player.pause()
        vm.readaloud.playFromHere("/text")
        assertEquals("/text", first.cuePosition)
        first.emit(first.cueLookup!!.copy(cue = 1))
        runCurrent()
        assertEquals(AudioPoint(0, 23_000), backend.at)

        vm.readaloud.foreground(false)
        val pending = first.cueLookup
        backend.nextTrack()
        advanceTimeBy(501)
        assertEquals(pending, first.cueLookup)
        vm.leave()
        runCurrent()
        assertTrue(backend.sounding)
        backend.nextTrack()
        backend.playTo(12_345)
        vm.readaloud.foreground(true)
        vm.open("book", screen)
        runCurrent()
        val reopened = core.reader.value as FakeReaderSession
        reopened.narration.value = narration
        runCurrent()
        assertEquals(5, reopened.cueLookup?.cue, "the live sentence wins over the saved place")
        assertEquals(AudioPoint(2, 12_345), backend.at)
        vm.viewModelScope.cancel()
    }

    /** A readaloud with two sentences on the first page, open in the reader over [backend]. */
    private class Narrated(
        val core: FakeVersoCore,
        val backend: FakeAudioBackend,
        val player: SessionAudioPlayer,
        val vm: ReaderViewModel,
        val session: FakeReaderSession,
        val store: SettingsStore,
    )

    private val narrating = mutableListOf<ReaderViewModel>()

    /** A reader that follows playing audio never idles, so a failed test would hang with one left open. */
    private fun readaloudTest(test: suspend TestScope.() -> Unit) = runTest(dispatcher) {
        try {
            test()
        } finally {
            narrating.forEach { it.viewModelScope.cancel() }
        }
    }

    private fun narration(listened: Boolean) = ReaderNarration(
        listOf(ReaderCue(0, 0, 10_000), ReaderCue(0, 10_000, 20_000), ReaderCue(0, 20_000, 30_000)),
        AudioPoint(0, 500),
        listened,
    )

    private fun TestScope.openReadaloud(settings: (PhoneSettings) -> PhoneSettings = { it }): Narrated {
        val core = FakeVersoCore()
        core.settings.phoneSettings = settings(core.settings.phoneSettings.copy(pageAnimation = false))
        val backend = FakeAudioBackend()
        val player = SessionAudioPlayer(core, backend, FakeLanguagePlatform(), backgroundScope) { currentTime }
        val audio = FakeAudioSession("book")
        audio.opened.value = audio.opened.value!!.copy(kind = AudioKind.Readaloud, place = AudioPoint(0, 500))
        core.openAudioResult = OpenAudioResult.Opened(audio)
        val store = SettingsStore(core)
        val vm = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = store, audioPlayer = player,
        )
        narrating += vm
        vm.open("book", screen)
        runCurrent()
        val session = core.reader.value as FakeReaderSession
        session.page.value = session.page.value!!.copy(
            revision = 1,
            cueRects = listOf(
                CueGeometry(listOf(0), listOf(SelectionRect(0, 0, 400, 100)), listOf(null)),
                CueGeometry(listOf(1), listOf(SelectionRect(0, 200, 400, 200)), listOf(null)),
            ),
        )
        session.narration.value = narration(listened = true)
        runCurrent()
        return Narrated(core, backend, player, vm, session, store)
    }

    @Test
    fun narrationIsMarkedOnlyWhileThePlayerHasTheBook() = readaloudTest {
        val read = openReadaloud()
        val vm = read.vm
        assertNotNull(vm.readaloud.state.value?.geometry)
        assertNull(vm.readaloud.state.value?.marked, "nothing is marked for who only reads")

        vm.readaloud.playOrPause()
        runCurrent()
        assertTrue(read.backend.sounding)
        assertEquals(listOf(0), vm.readaloud.state.value?.marked?.cues)
        assertTrue(read.session.sizes.isEmpty(), "the page keeps its size")

        // A saved highlight on the sentence that plays still opens its menu.
        read.session.updateAnnotations(snapshot(listOf(highlight())))
        read.session.annotationAtResult = "h1"
        runCurrent()
        vm.onTap(0.5f, 0.1f, 200, 50)
        runCurrent()
        assertEquals("h1", vm.annotations.value.highlightMenu?.id)
        assertNotNull(vm.readaloud.state.value?.marked)

        // The page stays under the open menu, and goes on once it closes.
        read.backend.playTo(21_000)
        advanceTimeBy(1_001)
        assertNull(read.session.cueLookup)
        vm.dismissHighlightMenu()
        runCurrent()
        assertEquals(2, read.session.cueLookup?.cue)

        vm.readaloud.stop()
        runCurrent()
        assertNull(read.player.state.value)
        assertNull(vm.readaloud.state.value?.marked)
    }

    @Test
    fun aNarrationProblemShowsTheControlsOnceThePageIsBare() = readaloudTest {
        val read = openReadaloud()
        val vm = read.vm
        vm.readaloud.play()
        runCurrent()
        assertFalse(vm.state.value.barsVisible)
        read.session.updateAnnotations(snapshot(listOf(highlight())))
        read.session.annotationAtResult = "h1"
        runCurrent()
        vm.onTap(0.5f, 0.1f, 200, 50)
        runCurrent()
        read.backend.fail(PlaybackProblem.Damaged)
        runCurrent()
        assertFalse(vm.state.value.barsVisible, "a menu is open")
        vm.dismissHighlightMenu()
        runCurrent()
        assertTrue(vm.state.value.barsVisible)
        // Put away, they stay away.
        vm.toggleBars()
        advanceTimeBy(1_000)
        assertFalse(vm.state.value.barsVisible)
    }

    @Test
    fun aDoubleTapPlaysItsSentenceEvenBeforeTheFirstPlay() = readaloudTest {
        for ((on, narrating) in listOf(false to true, true to false, true to true)) {
            val read = openReadaloud { it.copy(readaloudDoubleTap = on) }
            val vm = read.vm
            val session = if (narrating) {
                vm.readaloud.play()
                runCurrent()
                read.session
            } else {
                val bare = reopenBare(read)
                assertTrue(bare.narrationWanted)
                bare.narration.value = narration(listened = false)
                runCurrent()
                bare.emit(ReaderEvent.PageCues(bare.page.value!!.generation, 0, sentences))
                runCurrent()
                assertNull(read.player.state.value)
                bare
            }
            // The middle of the second sentence: the zone that shows the controls.
            vm.onTap(0.5f, 0.5f, 200, 300)
            runCurrent()
            assertEquals(!on, vm.state.value.barsVisible, "on $on, narrating $narrating")
            if (!on) continue
            vm.onTap(0.5f, 0.5f, 210, 310)
            runCurrent()
            assertFalse(vm.state.value.barsVisible)
            assertEquals(AudioPoint(0, 10_000), read.backend.at)
            assertTrue(read.backend.sounding)

            // A single tap keeps its zone, after the wait; beside the text there is none.
            vm.onTap(0.9f, 0.5f, 360, 300)
            runCurrent()
            assertTrue(session.turnCalls.isEmpty())
            advanceTimeBy(301)
            runCurrent()
            assertEquals(listOf(true), session.turnCalls)
            vm.onTap(0.5f, 0.5f, 200, 500)
            runCurrent()
            assertTrue(vm.state.value.barsVisible)
        }
    }

    @Test
    fun browsingOffersTheWayBackAndPlayStartsFromTheVisiblePage() = readaloudTest {
        val read = openReadaloud()
        val vm = read.vm
        vm.turn(true)
        runCurrent()
        assertFalse(vm.readaloud.state.value!!.offersSync, "nothing plays to go back to")
        vm.goToPage(0)
        runCurrent()
        vm.readaloud.play()
        read.session.emit(assertNotNull(read.session.cueLookup).copy(cue = 0))
        runCurrent()
        vm.turn(true)
        runCurrent()
        val away = vm.readaloud.state.value!!
        assertTrue(away.offersSync)
        assertTrue(showsSyncPill(vm.state.value, vm.annotations.value))
        vm.openContents()
        runCurrent()
        assertFalse(showsSyncPill(vm.state.value, vm.annotations.value), "a sheet covers it")
        vm.dismissSheet()
        runCurrent()

        vm.readaloud.syncToAudio()
        runCurrent()
        assertFalse(vm.readaloud.state.value!!.offersSync)
        read.session.emit(assertNotNull(read.session.cueLookup).copy(page = 0))
        runCurrent()
        assertEquals(0, read.session.pageJumps.last())

        // Paused and browsed, Play starts from the page on screen.
        vm.readaloud.playOrPause()
        vm.turn(true)
        runCurrent()
        vm.readaloud.playOrPause()
        assertNull(read.session.cuePosition)
        read.session.emit(read.session.cueLookup!!.copy(cue = 2))
        runCurrent()
        assertEquals(AudioPoint(0, 20_000), read.backend.at)
        assertTrue(read.backend.sounding)

        // From a selection it starts there, and the selection goes.
        vm.startSelection(120, 200)
        runCurrent()
        val from = assertNotNull(vm.annotations.value.selection).startPosition
        vm.playSelection()
        runCurrent()
        assertNull(vm.annotations.value.selection)
        assertEquals(from, read.session.cuePosition)
        read.session.emit(read.session.cueLookup!!.copy(cue = 1))
        runCurrent()
        assertEquals(AudioPoint(0, 10_000), read.backend.at)
    }

    @Test
    fun browsingEndsWhereThePageAndTheAudioMeet() = readaloudTest {
        for (animated in listOf(false, true)) {
            val read = openReadaloud { it.copy(pageAnimation = animated) }
            val vm = read.vm
            val session = read.session
            session.splitFirstSentence()
            session.sentences[3] = listOf(sentences[1])
            fun away() = vm.readaloud.state.value!!.offersSync
            fun settle() {
                runCurrent()
                vm.state.value.slide?.let { vm.onSlideFinished(it.id) }
                runCurrent()
            }
            fun turn(forward: Boolean) {
                vm.turn(forward)
                settle()
            }
            vm.readaloud.play()
            runCurrent()

            // The other part of the sentence isn't the audio's place; going back to it is.
            turn(true)
            assertTrue(away())
            turn(false)
            assertFalse(away())

            // Quick turns past the audio's page don't stop there.
            turn(true)
            read.player.seekTo(AudioPoint(0, 6_000))
            runCurrent()
            assertTrue(away())
            vm.turn(true)
            vm.turn(true)
            settle()
            assertEquals(3, session.page.value?.page)
            assertTrue(away())
            assertNull(session.cueLookup)

            // The audio comes to the page, and takes it along from there.
            read.backend.playTo(10_000)
            advanceTimeBy(1_001)
            assertFalse(away())
            read.backend.playTo(20_000)
            advanceTimeBy(1_001)
            assertEquals(2, session.cueLookup?.cue)

            // Paused, Play goes on from where it stood.
            read.player.pause()
            read.player.seekTo(AudioPoint(0, 12_000))
            runCurrent()
            turn(false)
            assertTrue(away())
            turn(true)
            assertFalse(away())
            vm.readaloud.play()
            runCurrent()
            assertEquals(AudioPoint(0, 12_000), read.backend.at)
        }
    }

    @Test
    fun aPausedPlayerMovesTheReaderOnlyToWhatWasHeardLastOrWhenAsked() = readaloudTest {
        // Opened again after reading on, after listening on, and from the player.
        // The last page has only the end of the sentence, which the audio hasn't reached.
        val end = part(2, 500_000, WHOLE_CUE)
        for ((listened, along, shown) in listOf(
            Triple(false, false, null), Triple(true, false, null), Triple(false, true, null), Triple(false, false, end),
        )) {
            val read = openReadaloud()
            val vm = read.vm
            vm.readaloud.play()
            runCurrent()
            read.backend.playTo(21_000)
            read.player.pause()
            vm.leave()
            runCurrent()
            vm.open("book", screen, alongAudio = along)
            runCurrent()
            val again = read.core.reader.value as FakeReaderSession
            shown?.let { again.page.value = again.page.value!!.copy(revision = 1, cueRects = listOf(it)) }
            again.narration.value = narration(listened)
            runCurrent()
            val stays = !listened && !along
            assertEquals(if (stays) null else 2, again.cueLookup?.cue, "$listened $along")
            assertEquals(stays, vm.readaloud.state.value!!.offersSync)
        }
    }

    private fun part(cue: Int, from: Int, to: Int) =
        CueGeometry(listOf(cue), listOf(SelectionRect(0, 0, 400, 100)), listOf(null), from = from, to = to)

    /** Pages 0 to 2 have the first sentence, read in 10 s: a quarter, a quarter and a half of it. */
    private fun FakeReaderSession.splitFirstSentence() {
        sentences[0] = listOf(part(0, 0, 250_000))
        sentences[1] = listOf(part(0, 250_000, 500_000))
        sentences[2] = listOf(part(0, 500_000, WHOLE_CUE))
        page.value = pageAt(0)!!.copy(revision = 1)
    }

    @Test
    fun aSentenceOverSeveralPagesIsFollowedFromPageToPage() = readaloudTest {
        val read = openReadaloud()
        val session = read.session
        session.splitFirstSentence()
        read.vm.readaloud.play()
        runCurrent()
        fun located(progress: Int, page: Int) {
            val ask = assertNotNull(session.cueLookup)
            assertEquals(0 to progress, ask.cue to session.cueProgress)
            session.emit(ask.copy(page = page))
            runCurrent()
            assertEquals(page, session.pageJumps.last())
        }

        read.player.seekTo(AudioPoint(0, 2_000))
        runCurrent()
        read.backend.playTo(2_500)
        advanceTimeBy(499)
        assertNull(session.cueLookup, "its part of the page is still read")
        advanceTimeBy(2)
        located(progress = 250_000, page = 1)

        read.player.seekTo(AudioPoint(0, 4_600))
        runCurrent()
        read.backend.playTo(5_000)
        advanceTimeBy(401)
        located(progress = 500_000, page = 2)

        read.player.seekTo(AudioPoint(0, 1_000))
        runCurrent()
        located(progress = 100_000, page = 0)

        // The answer to an earlier place comes after another seek.
        read.player.seekTo(AudioPoint(0, 6_000))
        runCurrent()
        val late = assertNotNull(session.cueLookup)
        read.player.seekTo(AudioPoint(0, 4_600))
        runCurrent()
        session.emit(late.copy(page = 2))
        runCurrent()
        located(progress = 460_000, page = 1)
        // The page that came has little left to read.
        read.backend.playTo(5_000)
        advanceTimeBy(401)
        located(progress = 500_000, page = 2)
        assertEquals(listOf(1, 2, 0, 2, 1, 2), session.pageJumps)
    }

    @Test
    fun aSentenceStartedFromItsSecondPageStaysThereUntilItsPartIsRead() = readaloudTest {
        val read = openReadaloud()
        val session = read.session
        session.splitFirstSentence()
        read.vm.turn(true)
        runCurrent()
        read.vm.readaloud.playFromHere()
        val ask = assertNotNull(session.cueLookup)
        session.emit(ask.copy(cue = 0))
        runCurrent()
        assertEquals(AudioPoint(0, 0), read.backend.at)
        for (at in listOf(1_000L, 3_000L)) {
            read.backend.playTo(at)
            advanceTimeBy(1_001)
            assertEquals(ask, session.cueLookup, "at $at")
        }
        read.backend.playTo(5_000)
        advanceTimeBy(1_001)
        assertEquals(500_000, session.cueProgress)
    }

    @Test
    fun betweenClipsTheAudiosPlaceIsTheSentenceBefore() = readaloudTest {
        val read = openReadaloud()
        val vm = read.vm
        vm.readaloud.play()
        runCurrent()
        // Past the last clip, where nothing is marked.
        read.backend.playTo(31_000)
        vm.turn(true)
        read.player.pause()
        runCurrent()
        vm.readaloud.syncToAudio()
        assertNull(vm.readaloud.state.value?.marked)
        read.session.emit(assertNotNull(read.session.cueLookup).also { assertEquals(2, it.cue) }.copy(page = 3))
        runCurrent()
        assertEquals(listOf(3), read.session.pageJumps)
    }

    @Test
    fun aSentenceStaysMarkedThroughAShortSilenceOnly() = readaloudTest {
        for ((next, held) in listOf(10_800L to listOf(0), 15_000L to null)) {
            val read = openReadaloud()
            read.session.narration.value = ReaderNarration(
                listOf(ReaderCue(0, 0, 10_000), ReaderCue(0, next, 20_000)), AudioPoint(0, 500), listened = true,
            )
            read.vm.readaloud.play()
            runCurrent()
            read.backend.playTo(10_400)
            advanceTimeBy(1_001)
            assertEquals(held, read.vm.readaloud.state.value?.marked?.cues, "next at $next")
        }
    }

    @Test
    fun aPlayingReadaloudIsLookedAtWhereAClipChangesAndAtOnceAfterAChange() = readaloudTest {
        val read = openReadaloud()
        read.session.narration.value = ReaderNarration(
            listOf(ReaderCue(0, 0, 10_000), ReaderCue(0, 10_800, 20_000)), AudioPoint(0, 500), listened = true,
        )
        read.vm.readaloud.play()
        runCurrent()
        fun marked() = read.vm.readaloud.state.value?.marked?.cues
        fun cue() = read.vm.readaloud.state.value?.cue

        // A jump is seen at once, and the next look is where the clip ends: the short gap keeps its mark.
        read.player.seekTo(AudioPoint(0, 9_700))
        runCurrent()
        read.backend.playTo(10_000)
        advanceTimeBy(299)
        assertEquals(0, cue())
        advanceTimeBy(2)
        assertNull(cue())
        assertEquals(listOf(0), marked())
        // Then where the next one begins.
        read.backend.playTo(10_800)
        advanceTimeBy(800)
        assertEquals(1, cue())

        // The player's reports, twice a second, don't wake it.
        read.player.seekTo(AudioPoint(0, 1_000))
        runCurrent()
        read.backend.playTo(12_000)
        advanceTimeBy(600)
        assertEquals(12_000, read.player.state.value?.at?.positionMs)
        assertEquals(0, cue())
        advanceTimeBy(401)
        assertEquals(1, cue())

        // Skipped silence takes it on by more than the time that passed.
        val settings = read.core.settings.phoneSettings
        read.player.seekTo(AudioPoint(0, 1_000))
        read.core.settings.update(settings.copy(skipSilence = true))
        runCurrent()
        read.backend.playTo(12_000)
        advanceTimeBy(101)
        assertEquals(1, cue())
        read.core.settings.update(settings)
        runCurrent()

        // A new speed does, and shortens the sleep with it.
        read.player.seekTo(AudioPoint(0, 9_600))
        runCurrent()
        read.player.setSpeed(2f)
        runCurrent()
        read.backend.playTo(10_000)
        advanceTimeBy(201)
        assertNull(cue())

        // As do a pause and the next track.
        read.backend.playTo(12_000)
        read.player.pause()
        runCurrent()
        assertEquals(1, cue())
        read.player.play()
        runCurrent()
        read.backend.nextTrack()
        runCurrent()
        assertNull(cue())
    }

    @Test
    fun listenOnlyOpensThePlayerAtTheReadersPlace() = readaloudTest {
        // Playing: the audio isn't touched.
        val playing = openReadaloud()
        playing.vm.readaloud.play()
        runCurrent()
        playing.backend.playTo(12_345)
        var shown = 0
        playing.vm.readaloud.listen { shown++ }
        runCurrent()
        assertEquals(1, shown)
        assertEquals(AudioPoint(0, 12_345), playing.backend.at)
        assertTrue(playing.backend.sounding)
        assertTrue(playing.backend.seeks.isEmpty())

        // Only read: the player opens paused at the place, or at the page browsed to.
        for (browsed in listOf(false, true)) {
            val read = openReadaloud()
            if (browsed) read.vm.turn(true)
            runCurrent()
            read.vm.readaloud.listen { shown++ }
            if (browsed) read.session.emit(assertNotNull(read.session.cueLookup).copy(cue = 2))
            runCurrent()
            assertEquals(if (browsed) 3 else 2, shown)
            assertEquals(AudioPoint(0, if (browsed) 20_000 else 500), read.backend.at)
            assertFalse(read.backend.sounding)
        }
    }

    private val sentences = listOf(
        CueGeometry(listOf(0), listOf(SelectionRect(0, 0, 400, 100)), listOf(null)),
        CueGeometry(listOf(1), listOf(SelectionRect(0, 200, 400, 200)), listOf(null)),
    )

    /** Closes the reader of [read] and opens it again as Rust does: the page is there before its narration. */
    private fun TestScope.reopenBare(read: Narrated): FakeReaderSession {
        read.vm.leave()
        runCurrent()
        read.vm.open("book", screen)
        runCurrent()
        val session = read.core.reader.value as FakeReaderSession
        session.page.value = session.page.value!!.copy(revision = 1, cueRects = null)
        session.narration.value = ReaderNarration(cues = null, place = null)
        runCurrent()
        return session
    }

    @Test
    fun playWaitsForTheNarrationWhicheverPartOfItIsMissing() = readaloudTest {
        // Play tapped before the clips came, and between them and the page's sentences.
        for (early in listOf(true, false)) {
            val read = openReadaloud { it.copy(readaloudDoubleTap = false) }
            val vm = read.vm
            val session = reopenBare(read)
            val narrated = vm.readaloud.state.value != null
            assertTrue(narrated)
            assertFalse(volumeButtonsTurn(vm.state.value, vm.annotations.value, narrated))
            assertFalse(session.narrationWanted, "who only reads needs no clips")

            if (early) vm.readaloud.play()
            runCurrent()
            assertEquals(early, session.narrationWanted)
            session.narration.value = narration(listened = false).copy(place = AudioPoint(0, 12_000))
            runCurrent()
            if (!early) vm.readaloud.play()
            runCurrent()
            assertNull(read.player.state.value, "the page may show the sentence heard last")
            assertNull(session.cueLookup)
            session.emit(ReaderEvent.PageCues(session.page.value!!.generation, 0, sentences))
            runCurrent()
            assertTrue(read.backend.sounding, "early $early")
            assertEquals(AudioPoint(0, 12_000), read.backend.at)
            assertEquals(listOf(1), vm.readaloud.state.value?.marked?.cues)
        }
    }

    @Test
    fun aTurnPastEitherEndLeavesNarrationFollowing() = readaloudTest {
        val read = openReadaloud()
        val vm = read.vm
        vm.readaloud.play()
        runCurrent()
        vm.turn(false)
        runCurrent()
        assertFalse(vm.readaloud.state.value!!.offersSync, "no page before the first")

        val last = read.session.layout.value!!.pages - 1
        read.session.page.value = read.session.pageAt(last)!!.copy(atEnd = true)
        runCurrent()
        vm.turn(true)
        runCurrent()
        assertFalse(vm.readaloud.state.value!!.offersSync, "no page after the last")

        vm.turn(false)
        runCurrent()
        assertTrue(vm.readaloud.state.value!!.offersSync, "a page that moves is browsing")
    }

    @Test
    fun aSecondPressInTimeHoldsTheFirstTapUntilItEnds() = readaloudTest {
        val read = openReadaloud { it.copy(readaloudDoubleTap = true) }
        val vm = read.vm
        val turns = read.session.turnCalls
        vm.readaloud.play()
        runCurrent()
        val narrated = read.session.page.value!!
        fun press(x: Int, y: Int, tap: Boolean = true, heldMs: Long = 100) {
            vm.onPress(x, y)
            advanceTimeBy(heldMs)
            if (tap) vm.onTap(x / 400f, y / 600f, x, y)
            vm.onPressEnd()
            runCurrent()
        }
        // Down in time, up after it. The first is just below the sentence, the second further off.
        press(360, 406)
        advanceTimeBy(250)
        press(360, 430, heldMs = 200)
        assertEquals(AudioPoint(0, 10_000), read.backend.at)
        advanceTimeBy(1_000)
        assertTrue(turns.isEmpty())

        // A second press that comes to nothing leaves a single tap, as does one elsewhere.
        press(360, 300)
        press(360, 300, tap = false, heldMs = 400)
        assertEquals(listOf(true), turns)
        press(360, 300)
        vm.onPress(100, 300)
        advanceTimeBy(301)
        assertEquals(listOf(true, true), turns)
        vm.onPressEnd()

        // Beyond the slack nothing waits.
        press(360, 420)
        assertEquals(listOf(true, true, true), turns)

        // Only the link or highlight a second tap lands on acts, not the first tap as well.
        read.session.page.value = narrated
        read.session.updateAnnotations(snapshot(listOf(highlight())))
        runCurrent()
        for (hit in listOf(ReaderTap.Link, ReaderTap.Highlight("h1"))) {
            read.session.tapResult = ReaderTap.None
            press(360, 300)
            read.session.tapResult = hit
            press(365, 310)
            advanceTimeBy(1_000)
            assertEquals(listOf(true, true, true), turns, "$hit")
        }
    }

    @Test
    fun aPausedPlayersBookGetsItsSentencesAsItOpens() = readaloudTest {
        // The place paused at, on the page and after it.
        for ((at, onPage) in listOf(12_000L to true, 21_000L to false)) {
            val read = openReadaloud { it.copy(readaloudDoubleTap = true) }
            val vm = read.vm
            vm.readaloud.play()
            runCurrent()
            read.backend.playTo(at)
            read.player.pause()
            val session = reopenBare(read)
            assertTrue(session.narrationWanted, "the player has the book")
            session.narration.value = narration(listened = false)
            runCurrent()
            assertFalse(vm.readaloud.state.value!!.offersSync, "not told yet")
            // Another layout's page is not this one.
            session.emit(ReaderEvent.PageCues(session.page.value!!.generation - 1, 0, emptyList()))
            session.emit(ReaderEvent.PageCues(session.page.value!!.generation, 0, sentences))
            runCurrent()
            assertEquals(!onPage, vm.readaloud.state.value!!.offersSync)
            assertEquals(if (onPage) listOf(1) else null, vm.readaloud.state.value?.marked?.cues)
            assertNull(session.cueLookup, "the page stays")
            repeat(2) {
                vm.onTap(0.5f, 0.1f, 200, 50)
                runCurrent()
            }
            assertTrue(read.backend.sounding)
            assertEquals(AudioPoint(0, 0), read.backend.at)
        }
    }

    @Test
    fun narrationThatCantBeReadGoesWithItsControls() = readaloudTest {
        val read = openReadaloud()
        val session = reopenBare(read)
        read.vm.readaloud.play()
        session.narration.value = null
        runCurrent()
        assertNull(read.vm.readaloud.state.value)
        assertFalse(read.backend.sounding)
    }

    @Test
    fun aReopenedPageKeepsTheSentenceHeardLast() = runTest(dispatcher) {
        // Read, not listened to, since: the place counts only while its sentence is on the page.
        for ((onPage, kept) in listOf(0 to true, 1 to false)) {
            val core = FakeVersoCore()
            val backend = FakeAudioBackend()
            val player = SessionAudioPlayer(core, backend, FakeLanguagePlatform(), backgroundScope) { currentTime }
            core.openAudioResult = OpenAudioResult.Opened(FakeAudioSession("book"))
            val vm = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), audioPlayer = player)
            val session = open(core, vm)
            val shape = CueGeometry(listOf(onPage), listOf(SelectionRect(2, 4, 40, 20)), listOf(null))
            session.page.value = session.page.value!!.copy(revision = 1, cueRects = listOf(shape))
            val heard = AudioPoint(0, 22_500)
            session.narration.value =
                ReaderNarration(listOf(ReaderCue(0, 22_000, 23_000), ReaderCue(0, 23_000, null)), heard)
            runCurrent()
            assertEquals(if (kept) 0 else null, vm.readaloud.state.value?.cue)
            assertNull(session.cueLookup, "nothing to follow yet")
            vm.readaloud.play()
            runCurrent()
            if (kept) {
                assertEquals(heard, backend.at)
            } else {
                session.emit(assertNotNull(session.cueLookup).copy(cue = 1))
                runCurrent()
                assertEquals(AudioPoint(0, 23_000), backend.at)
            }
            vm.viewModelScope.cancel()
        }
    }

    @Test
    fun aTurnRequestsThePrefetchedNeighbours() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        assertEquals(listOf(0), session.presented.map { it.page })

        session.neighbourCalls.clear()
        session.pixelRequests.clear()
        viewModel.turn(forward = true)
        advanceUntilIdle()

        val slide = viewModel.state.value.slide
        assertNotNull(slide)
        assertEquals(1, slide.to.page.page)
        assertTrue(session.neighbourCalls.contains(false), "the previous neighbour is requested")
        assertTrue(session.neighbourCalls.contains(true), "the next neighbour is requested")
        assertEquals(2, viewModel.neighbours.next?.page?.page)
        assertTrue(session.pixelRequests.none { it.page == 2 }, "nothing is copied during the slide")
        viewModel.endSlide()
        viewModel.rest()
        advanceUntilIdle()
        assertTrue(session.pixelRequests.any { it.page == 2 }, "the page after the new page is prefetched")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun lentPagesAreClosedOnceHoweverTheirCopiesEnd() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        val session = open(core, viewModel)
        val endings = listOf<Pair<String, suspend () -> PageBitmap?>>(
            "copied" to { PageBitmap(null) },
            "out of memory" to { null },
            "failed" to { error("no bitmap") },
        )
        for ((ending, copy) in endings) {
            decoder.pageCopy = copy
            decoder.pageCopies = 0
            viewModel.turn(forward = true)
            advanceUntilIdle()
            assertTrue(decoder.pageCopies > 0, ending)
            assertEquals(0, session.pixelsLent, ending)
        }

        // The reader goes away during a copy.
        decoder.pageCopy = { awaitCancellation() }
        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertTrue(session.pixelsLent > 0, "still being copied")
        viewModel.viewModelScope.cancel()
        advanceUntilIdle()
        assertEquals(0, session.pixelsLent)
    }

    @Test
    fun aTurnWaitsForAPageThatIsDrawnAgainAndOnlyAFailureSaysSo() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        session.pixelsGone += 1
        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertEquals(1, session.pixelRequests.count { it.page == 1 }, "asked for once")
        assertNull(viewModel.state.value.slide)
        assertEquals(0, viewModel.state.value.page?.page?.page)
        assertNull(viewModel.state.value.notice)
        session.drawnAgain(1)
        advanceUntilIdle()
        assertEquals(1, viewModel.state.value.slide?.to?.page?.page, "the turn goes on")
        viewModel.endSlide()
        assertNull(viewModel.state.value.notice)

        // It can't be drawn again.
        session.pixelsGone += 2
        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertNull(viewModel.state.value.notice)
        session.emit(ReaderEvent.PageFailed(page = 2, detail = "render failed"))
        advanceUntilIdle()
        assertEquals(ReaderMessage.PageFailed, viewModel.state.value.notice?.message)
        viewModel.noticeShown(viewModel.state.value.notice!!.id)

        // The pixels came, but no picture could be made of them.
        decoder.pageCopy = { null }
        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertEquals(ReaderMessage.PageFailed, viewModel.state.value.notice?.message)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSlideKeepsGoingWhenItsPageUpdatesAndABookmarkMarksThePageComingIn() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        session.updateAnnotations(snapshot(emptyList()))
        viewModel.turn(forward = true)
        advanceUntilIdle()
        val slide = assertNotNull(viewModel.state.value.slide)

        session.page.value = session.page.value!!.copy(label = "ii")
        advanceUntilIdle()
        assertEquals(slide.id, viewModel.state.value.slide?.id)
        assertEquals("ii", viewModel.state.value.slide?.to?.page?.label)
        assertEquals(0, viewModel.state.value.page?.page?.page)

        viewModel.toggleBookmark()
        advanceUntilIdle()
        assertEquals(listOf(1), viewModel.annotations.value.annotations?.bookmarkedPages)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun presentedIsOnlyCalledForTheSettledPage() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        assertEquals(listOf(0), session.presented.map { it.page })

        viewModel.turn(forward = true)
        advanceUntilIdle()
        val slide = viewModel.state.value.slide
        assertNotNull(slide)
        assertEquals(1, slide.to.page.page)
        assertEquals(listOf(0), session.presented.map { it.page }, "not presented mid-slide")

        viewModel.onSlideFinished(slide.id)
        advanceUntilIdle()
        assertEquals(listOf(0, 1), session.presented.map { it.page })

        // Finishing the same slide again, or a stale slide id, saves nothing new.
        viewModel.onSlideFinished(slide.id)
        viewModel.onSlideFinished(slide.id - 1)
        advanceUntilIdle()
        assertEquals(listOf(0, 1), session.presented.map { it.page })

        // A relayout's new generation is presented once its first page is ready.
        val oldGeneration = session.layout.value!!.generation
        val nextGeneration = oldGeneration + 1
        session.layout.value = session.layout.value!!.copy(generation = nextGeneration)
        session.page.value = session.pageAt(0)
        advanceUntilIdle()
        val last = session.presented.last()
        assertEquals(nextGeneration, last.generation)
        assertEquals(0, last.page)
        assertEquals(listOf(0, 1, 0), session.presented.map { it.page })
        assertTrue(session.presented.all { it.generation == oldGeneration || it.generation == nextGeneration })
        assertFalse(session.presented.dropLast(1).any { it.generation == nextGeneration })
        viewModel.viewModelScope.cancel()
    }

    /** Reports the shown page as drawn at rest, as the screen does after such a frame. */
    private fun ReaderViewModel.rest() = onPageRested(state.value.page!!)

    private fun ReaderViewModel.endSlide() = onSlideFinished(state.value.slide!!.id)

    /** Reports rest until both neighbours are copied, one for each frame. */
    private fun TestScope.restUntilCopied(viewModel: ReaderViewModel) = repeat(2) {
        viewModel.rest()
        advanceUntilIdle()
    }

    @Test
    fun aNeighbourIsCopiedOnceAndOnlyWhileThePageRests() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        decoder.pageCopy = { PageBitmap(FakeImageBitmap()) }
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        open(core, viewModel)
        fun next() = viewModel.neighbours.next!!
        assertNull(next().bitmap, "no frame at rest was drawn yet")
        assertEquals(1, decoder.pageCopies)
        val shown = viewModel.state.value
        restUntilCopied(viewModel)
        assertNotNull(next().bitmap)
        assertEquals(2, decoder.pageCopies, "once")
        assertSame(shown, viewModel.state.value, "what the reader composes from stays")

        // The next page is known during the slide, and copied after it.
        viewModel.turn(forward = true)
        advanceUntilIdle()
        val left = viewModel.state.value.page!!
        assertEquals(2, next().page.page)
        viewModel.rest()
        viewModel.onNeighbourDragged(forward = true)
        viewModel.endSlide()
        viewModel.onPageRested(left)
        advanceUntilIdle()
        assertNull(next().bitmap, "during the slide, or for the page before it")
        assertEquals(2, decoder.pageCopies)

        // A copy that failed is tried again, and a turn during one doesn't lose it.
        decoder.pageCopy = { null }
        restUntilCopied(viewModel)
        assertNull(next().bitmap)
        val copied = CompletableDeferred<Unit>()
        decoder.pageCopy = {
            copied.await()
            PageBitmap(FakeImageBitmap())
        }
        decoder.pageCopies = 0
        repeat(2) { restUntilCopied(viewModel) }
        assertEquals(1, decoder.pageCopies, "while one is being copied")
        copied.complete(Unit)
        advanceUntilIdle()
        assertNotNull(next().bitmap)

        val drops = decoder.keptDrops
        viewModel.leave()
        advanceUntilIdle()
        assertTrue(decoder.keptDrops > drops, "what copies pages goes with the book")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTapDuringASlideCopiesOnlyThePageItGoesTo() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        decoder.pageCopy = { PageBitmap(FakeImageBitmap()) }
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        open(core, viewModel)
        viewModel.turn(forward = true)
        advanceUntilIdle()
        decoder.pageCopies = 0

        // The slide cut short leaves its page still until the next turn's page is there.
        viewModel.turn(forward = true)
        assertNull(viewModel.state.value.slide)
        viewModel.rest()
        advanceUntilIdle()
        assertEquals(1, decoder.pageCopies)
        assertNotNull(viewModel.state.value.slide?.to?.bitmap)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theWayLastTurnedIsCopiedFirstAndTheWayAFingerDragsAtOnce() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        decoder.pageCopy = { PageBitmap(FakeImageBitmap()) }
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        val session = open(core, viewModel)
        fun copied() = viewModel.neighbours.run { listOf(previous?.bitmap != null, next?.bitmap != null) }

        viewModel.goToProgress(5_000)
        advanceUntilIdle()
        assertEquals(listOf(false, false), copied())
        viewModel.rest()
        advanceUntilIdle()
        assertEquals(listOf(false, true), copied())
        viewModel.rest()
        advanceUntilIdle()
        assertEquals(listOf(true, true), copied())

        viewModel.turn(forward = false)
        advanceUntilIdle()
        viewModel.endSlide()
        assertEquals(listOf(false, true), copied(), "the page it left is still there")

        // A new layout has other pages.
        session.layout.value = session.layout.value!!.copy(generation = session.layout.value!!.generation + 1)
        advanceUntilIdle()
        viewModel.rest()
        advanceUntilIdle()
        assertEquals(listOf(false, false), copied())
        session.page.value = session.pageAt(4)
        advanceUntilIdle()
        viewModel.onNeighbourDragged(forward = true)
        advanceUntilIdle()
        assertEquals(listOf(false, true), copied(), "the finger's way")
        viewModel.rest()
        advanceUntilIdle()
        assertEquals(listOf(true, true), copied())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun outOfSightOnlyTheShownPageStaysUntilItWasDrawnAgain() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        decoder.pageCopy = { PageBitmap(FakeImageBitmap()) }
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        val session = open(core, viewModel)
        fun neighbours() = viewModel.neighbours.run { listOf(previous, next) }
        fun copied() = neighbours().map { it?.bitmap != null }
        viewModel.goToProgress(5_000)
        advanceUntilIdle()
        restUntilCopied(viewModel)
        assertEquals(listOf(true, true), copied())

        val shown = viewModel.state.value.page!!
        decoder.hidden.value = true
        advanceUntilIdle()
        assertEquals(shown, viewModel.state.value.page)
        assertEquals(listOf(null, null), neighbours())
        assertFalse(session.keepsNeighbours)

        // Sync or a changed setting replaces the page, and a frame drawn before is only reported now.
        session.neighbourCalls.clear()
        session.page.value = session.pageAt(3)
        advanceUntilIdle()
        session.layout.value = session.layout.value!!.copy(generation = session.layout.value!!.generation + 1)
        session.page.value = session.pageAt(2)
        advanceUntilIdle()
        viewModel.rest()
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.page?.bitmap)
        assertEquals(2, viewModel.state.value.page?.page?.page)
        assertEquals(listOf(null, null), neighbours())
        assertEquals(emptyList(), session.neighbourCalls)

        // Back: first the page, then its neighbours, one copied for each frame.
        decoder.pageCopies = 0
        decoder.hidden.value = false
        advanceUntilIdle()
        assertFalse(session.keepsNeighbours, "the page isn't drawn yet")
        viewModel.rest()
        advanceUntilIdle()
        assertEquals(listOf<Int?>(1, 3), neighbours().map { it?.page?.page })
        assertEquals(0, decoder.pageCopies)
        restUntilCopied(viewModel)
        assertEquals(listOf(true, true), copied())

        // A book opened by a screen that was hidden before it was there.
        viewModel.leave()
        advanceUntilIdle()
        decoder.hidden.value = true
        advanceUntilIdle()
        assertFalse(open(core, viewModel).keepsNeighbours)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSlideOutlivesLowMemoryAndTheAppLeavingTheScreen() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        decoder.pageCopy = { PageBitmap(FakeImageBitmap()) }
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        open(core, viewModel)
        restUntilCopied(viewModel)
        viewModel.turn(forward = true)
        advanceUntilIdle()
        val slide = assertNotNull(viewModel.state.value.slide)
        val next = assertNotNull(viewModel.neighbours.next)

        // In front, a neighbour that went would be fetched again at once: it stays.
        decoder.memoryLow.emit(Unit)
        advanceUntilIdle()
        assertEquals(slide, viewModel.state.value.slide)
        assertEquals(next, viewModel.neighbours.next)

        decoder.hidden.value = true
        advanceUntilIdle()
        assertEquals(slide, viewModel.state.value.slide)
        decoder.hidden.value = false
        viewModel.endSlide()
        assertEquals(slide.to, viewModel.state.value.page)
        repeat(2) { restUntilCopied(viewModel) }
        assertNotNull(viewModel.neighbours.previous?.bitmap)
        assertNotNull(viewModel.neighbours.next?.bitmap)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aNeighbourDrawnLaterCostsTheOtherNeitherItsPictureNorItsCopy() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        decoder.pageCopy = { PageBitmap(FakeImageBitmap()) }
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        val session = open(core, viewModel)
        fun picture() = viewModel.neighbours.next?.bitmap
        viewModel.goToProgress(5_000)
        advanceUntilIdle()
        val previous = viewModel.neighbours.previous!!.page

        // The other one arrives while this one is copied: that copy counts.
        val copied = CompletableDeferred<Unit>()
        decoder.pageCopy = {
            copied.await()
            PageBitmap(FakeImageBitmap())
        }
        decoder.pageCopies = 0
        viewModel.rest()
        advanceUntilIdle()
        session.emit(ReaderEvent.NeighbourReady(previous.copy(revision = previous.revision + 1)))
        advanceUntilIdle()
        copied.complete(Unit)
        advanceUntilIdle()
        val next = assertNotNull(picture())

        // And once it is copied, as when a finger already drags it in.
        session.emit(ReaderEvent.NeighbourReady(previous.copy(revision = previous.revision + 2)))
        runCurrent()
        assertEquals(next, picture())
        advanceUntilIdle()
        assertEquals(next, picture())
        restUntilCopied(viewModel)
        assertEquals(2, decoder.pageCopies, "one for each")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTurnToAPageBeingCopiedDoesNotCopyItAgain() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        decoder.pageCopy = { PageBitmap(FakeImageBitmap()) }
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        open(core, viewModel)
        val copied = CompletableDeferred<Unit>()
        decoder.pageCopy = {
            copied.await()
            PageBitmap(FakeImageBitmap())
        }
        decoder.pageCopies = 0
        viewModel.rest()
        advanceUntilIdle()
        viewModel.turn(forward = true)
        advanceUntilIdle()
        copied.complete(Unit)
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.slide?.to?.bitmap)
        assertEquals(1, decoder.pageCopies)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun withPageAnimationOffANeighbourIsCopiedAfterTheTurnedPageWasDrawn() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.settings.phoneSettings = core.settings.phoneSettings.copy(pageAnimation = false)
        val decoder = FakePageDecoder()
        decoder.pageCopy = { PageBitmap(FakeImageBitmap()) }
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        open(core, viewModel)
        val left = viewModel.state.value.page!!
        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertNull(viewModel.state.value.slide)
        assertNotNull(viewModel.neighbours.previous?.bitmap, "the page it left is still there")
        viewModel.onPageRested(left)
        advanceUntilIdle()
        assertNull(viewModel.neighbours.next?.bitmap, "the turned page isn't drawn yet")
        viewModel.rest()
        advanceUntilIdle()
        assertNotNull(viewModel.neighbours.next?.bitmap)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aJumpToTheNextPageKeepsThePictureOfTheOneItLeft() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        decoder.pageCopy = { PageBitmap(FakeImageBitmap()) }
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        val session = open(core, viewModel)
        // As a readaloud follows its text, also while a turn slides.
        for (page in listOf(1, 2, 4)) {
            restUntilCopied(viewModel)
            if (page == 4) {
                viewModel.turn(forward = true)
                advanceUntilIdle()
                assertEquals(3, viewModel.state.value.slide?.to?.page?.page)
            }
            session.followCue(session.layout.value!!.generation, page)
            advanceUntilIdle()
            assertNull(viewModel.state.value.slide)
            assertNotNull(viewModel.neighbours.previous?.bitmap)
        }
        restUntilCopied(viewModel)
        assertEquals((0..5).toList(), session.pixelRequests.map { it.page }.sorted(), "each once")

        // Out of sight, only the page shown is kept.
        decoder.hidden.value = true
        session.followCue(session.layout.value!!.generation, 5)
        advanceUntilIdle()
        assertNull(viewModel.neighbours.previous)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aJumpBackToThePageASlideLeavesEndsTheSlideThere() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        val first = session.page.value!!
        // As "Sync to audio" does; the second time the page was also drawn again.
        for (back in listOf(first, first.copy(revision = first.revision + 1))) {
            viewModel.turn(forward = true)
            advanceUntilIdle()
            assertEquals(1, viewModel.state.value.slide?.to?.page?.page)
            session.page.value = back
            advanceUntilIdle()
            assertNull(viewModel.state.value.slide)
            assertEquals(back, viewModel.state.value.page?.page)
            assertEquals(back, session.presented.last())
        }
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun ofAPageDrawnAgainAndAgainTheNewestIsCopiedAndAFailedCopyEndsTheTurn() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        val session = open(core, viewModel)
        val first = session.page.value!!
        val copied = CompletableDeferred<Unit>()
        decoder.pageCopy = {
            copied.await()
            PageBitmap(null)
        }
        session.pixelRequests.clear()
        for (revision in 1L..3L) {
            session.page.value = first.copy(revision = revision)
            runCurrent()
        }
        copied.complete(Unit)
        advanceUntilIdle()
        assertEquals(listOf(1L, 3L), session.pixelRequests.map { it.revision })
        assertEquals(3L, viewModel.state.value.page?.page?.revision)

        // A step within a zoomed page.
        session.failNextTurn = ReaderEvent.FixedViewStep(page = 1, view = 2, views = 2)
        viewModel.turn(forward = true)
        advanceUntilIdle()
        decoder.pageCopy = { null }
        session.page.value = first.copy(revision = 4)
        advanceUntilIdle()
        assertEquals(ReaderMessage.PageFailed, viewModel.state.value.notice?.message)
        decoder.pageCopy = { PageBitmap(null) }
        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertEquals(1, viewModel.state.value.slide?.to?.page?.page, "the next turn isn't held up")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFastSecondTurnIsNotLost() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        viewModel.turn(forward = true)
        advanceUntilIdle()
        val first = viewModel.state.value.slide
        assertNotNull(first)
        assertEquals(1, first.to.page.page)

        viewModel.turn(forward = true)
        advanceUntilIdle()
        val second = viewModel.state.value.slide
        assertNotNull(second)
        assertEquals(2, second.to.page.page)
        assertEquals(listOf(0), session.presented.map { it.page }, "the snapped page was not settled")

        viewModel.onSlideFinished(second.id)
        advanceUntilIdle()
        assertEquals(listOf(0, 2), session.presented.map { it.page })
        assertEquals(2, viewModel.state.value.page?.page?.page)
        assertNull(viewModel.state.value.slide)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun tapZonesFollowBookDirectionAndLeftHandedSeparately() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val store = SettingsStore(core)
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = store)
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.tapResult = ReaderTap.None
        fun settle() {
            viewModel.state.value.slide?.let { viewModel.onSlideFinished(it.id) }
            advanceUntilIdle()
        }

        // The middle box shows controls; outside it the x middle turns forward.
        viewModel.onTap(0.5f, 0.5f, 200, 300)
        advanceUntilIdle()
        assertTrue(viewModel.state.value.barsVisible)
        viewModel.onTap(0.5f, 0.5f, 200, 300)
        advanceUntilIdle()
        assertFalse(viewModel.state.value.barsVisible)
        viewModel.onTap(0.5f, 0.1f, 200, 60)
        advanceUntilIdle()
        assertEquals(1, viewModel.state.value.slide?.to?.page?.page)
        settle()
        assertEquals(1, viewModel.state.value.page?.page?.page)

        // Standard left-to-right: the left edge goes back.
        viewModel.onTap(0.1f, 0.5f, 40, 300)
        advanceUntilIdle()
        assertEquals(0, viewModel.state.value.slide?.to?.page?.page)
        settle()

        // Right-to-left for this book: the right edge goes back, the left forward.
        viewModel.setReadingDirection(ReadingDirection.RightToLeft)
        advanceUntilIdle()
        assertEquals(listOf(ReadingDirection.RightToLeft), session.directionCalls)
        assertEquals(true, viewModel.state.value.layout?.rtl)
        viewModel.onTap(0.9f, 0.5f, 360, 300)
        advanceUntilIdle()
        assertNull(viewModel.state.value.slide, "back at the first page does not turn")
        viewModel.onTap(0.1f, 0.5f, 40, 300)
        advanceUntilIdle()
        assertEquals(1, viewModel.state.value.slide?.to?.page?.page)
        settle()

        // Left-handed mirrors the book's direction: right goes forward in the RTL book.
        store.edit { it.copy(tapZones = TapZone.Mirrored) }
        advanceUntilIdle()
        assertEquals(TapZone.Mirrored, viewModel.state.value.settings?.tapZones)
        viewModel.onTap(0.9f, 0.5f, 360, 300)
        advanceUntilIdle()
        assertEquals(2, viewModel.state.value.slide?.to?.page?.page)
        settle()

        // Swipe only turns no tap, even on an edge; the middle still shows controls.
        store.edit { it.copy(tapZones = TapZone.SwipeOnly) }
        advanceUntilIdle()
        viewModel.onTap(0.1f, 0.5f, 40, 300)
        advanceUntilIdle()
        assertNull(viewModel.state.value.slide)
        assertTrue(viewModel.state.value.barsVisible)
        viewModel.onTap(0.5f, 0.5f, 200, 300)
        advanceUntilIdle()
        assertFalse(viewModel.state.value.barsVisible)
        assertEquals(2, viewModel.state.value.page?.page?.page)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun pageAnimationOffSettlesTurnsAtOnceWithoutASlideOrDuplicateSettlement() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.settings.phoneSettings = core.settings.phoneSettings.copy(pageAnimation = false)
        val viewModel = ReaderViewModel(
            core, FakePageDecoder(), FakeSharing(), settingsStore = SettingsStore(core),
        )
        val session = open(core, viewModel)
        advanceUntilIdle()
        assertEquals(false, viewModel.state.value.settings?.pageAnimation)

        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertNull(viewModel.state.value.slide, "no slide is started with animation off")
        assertEquals(1, viewModel.state.value.page?.page?.page)
        assertEquals(listOf(0, 1), session.presented.map { it.page })

        // A stale slide id cannot settle or save the page again.
        viewModel.onSlideFinished(1L)
        viewModel.onSlideFinished(99L)
        advanceUntilIdle()
        assertEquals(listOf(0, 1), session.presented.map { it.page })

        // Rapid turns off still settle once per page and end on the last page.
        viewModel.turn(forward = true)
        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertNull(viewModel.state.value.slide)
        assertEquals(3, viewModel.state.value.page?.page?.page)
        assertEquals(listOf(0, 1, 2, 3), session.presented.map { it.page })
        assertEquals(session.presented.size, session.presented.map { it.page }.distinct().size, "no page settled twice")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSwitchedOffPageAnimationStopsFurtherSlides() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val store = SettingsStore(core)
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = store)
        val session = open(core, viewModel)
        advanceUntilIdle()
        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.slide, "animation defaults on")
        viewModel.onSlideFinished(viewModel.state.value.slide!!.id)
        advanceUntilIdle()

        store.edit { it.copy(pageAnimation = false) }
        advanceUntilIdle()
        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertNull(viewModel.state.value.slide)
        assertEquals(2, viewModel.state.value.page?.page?.page)
        assertEquals(listOf(0, 1, 2), session.presented.map { it.page })
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aJumpInterruptsATurnAndOnlyTheLandedPageIsPresented() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        viewModel.turn(forward = true)
        advanceUntilIdle()
        val slide = viewModel.state.value.slide
        assertNotNull(slide)
        assertEquals(1, slide.to.page.page)
        assertEquals(listOf(0), session.presented.map { it.page }, "the turn is still mid-slide")

        viewModel.goToProgress(5_000)
        advanceUntilIdle()
        assertNull(viewModel.state.value.slide)
        assertEquals(5, viewModel.state.value.page?.page?.page)
        assertEquals(listOf(5_000), session.progressJumps)
        assertEquals(listOf(0, 5), session.presented.map { it.page }, "the cancelled turn is not saved")

        // A stale slide finish or a cover change cannot settle anything again.
        viewModel.onSlideFinished(slide.id)
        viewModel.setAppScreenCovered(true)
        viewModel.setAppScreenCovered(false)
        advanceUntilIdle()
        assertEquals(listOf(0, 5), session.presented.map { it.page })
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun openWithAnotherBookClosesTheFirst() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val first = open(core, viewModel, "first")
        advanceUntilIdle()

        viewModel.open("second", screen)
        advanceUntilIdle()
        assertTrue(first.closed, "the open book is closed before the next opens")
        val second = core.reader.value as FakeReaderSession
        assertEquals("second", second.bookId)
        assertFalse(second.closed)
        assertTrue(viewModel.state.value.visible)
        assertEquals(listOf(0), second.presented.map { it.page })

        // Open with on the book already open just shows it.
        viewModel.open("second", screen)
        advanceUntilIdle()
        assertSame(second, core.reader.value)
        assertFalse(second.closed)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun openingAtAPassageJumpsBeforeTheFirstPageAndInPlaceWhenItIsAlreadyOpen() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        viewModel.open("book", screen, startPosition = "/p[3]")
        advanceUntilIdle()
        val session = core.reader.value as FakeReaderSession
        assertEquals(listOf("/p[3]" to ReaderJump.Passage), session.jumps)
        assertTrue(viewModel.state.value.visible)

        // The book is already open: the same book jumps in place, without reopening.
        session.jumps.clear()
        viewModel.open("book", screen, startPosition = "/p[5]")
        advanceUntilIdle()
        assertSame(session, core.reader.value)
        assertEquals(listOf("/p[5]" to ReaderJump.Passage), session.jumps)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun jumpingToAPassageClosesTheSheetAndUsesThePassageKind() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        viewModel.openContents()
        advanceUntilIdle()

        viewModel.jumpToPassage("/p[7]")
        advanceUntilIdle()
        assertEquals(listOf("/p[7]" to ReaderJump.Passage), session.jumps)
        assertNull(viewModel.state.value.sheet)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun barsCoverTheReadingTimeAndTurnsHideThemButTheSliderDoesNot() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        viewModel.onTap(0.5f, 0.5f, 200, 300)
        advanceUntilIdle()
        assertEquals(listOf(true), session.covered)
        assertTrue(viewModel.state.value.barsVisible)

        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertEquals(listOf(true, false), session.covered)
        assertFalse(viewModel.state.value.barsVisible)
        val slide = viewModel.state.value.slide
        assertNotNull(slide)
        viewModel.onSlideFinished(slide.id)
        advanceUntilIdle()

        viewModel.onTap(0.5f, 0.5f, 200, 300)
        advanceUntilIdle()
        assertTrue(viewModel.state.value.barsVisible)
        val coveredBefore = session.covered.size
        viewModel.goToProgress(5_000)
        advanceUntilIdle()
        assertTrue(viewModel.state.value.barsVisible)
        assertEquals(coveredBefore, session.covered.size)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTurnAfterAFailedPageStillTurns() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        session.failNextTurn = ReaderEvent.PageFailed(page = 1, detail = "render failed")
        viewModel.turn(forward = true)
        advanceUntilIdle()

        assertNull(viewModel.state.value.slide)
        assertEquals(0, viewModel.state.value.page?.page?.page)
        assertEquals(ReaderMessage.PageFailed, viewModel.state.value.notice?.message)
        assertEquals(listOf(0), session.presented.map { it.page })

        viewModel.noticeShown(viewModel.state.value.notice!!.id)
        viewModel.turn(forward = true)
        advanceUntilIdle()
        val slide = viewModel.state.value.slide
        assertNotNull(slide)
        assertEquals(1, slide.to.page.page)
        viewModel.onSlideFinished(slide.id)
        advanceUntilIdle()
        assertEquals(listOf(0, 1), session.presented.map { it.page })
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun processRestoreReopensOnlyAnActiveBookAndRecreationKeepsTheSession() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val model = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        model.restore("book", screen)
        advanceUntilIdle()
        val session = assertNotNull(core.reader.value)
        model.restore("stale", screen)
        advanceUntilIdle()
        assertSame(session, core.reader.value)
        model.leave()
        val saved = model.requestedBookId
        advanceUntilIdle()
        model.restore(saved, screen)
        advanceUntilIdle()
        assertNull(core.reader.value)
        model.viewModelScope.cancel()
    }

    @Test
    fun backDuringOpenCancelsRestoreAndClosesTheLateSession() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val gate = CompletableDeferred<Unit>()
        core.openGate = gate
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        viewModel.open("first", screen)
        advanceUntilIdle()
        viewModel.open("second", screen)
        assertEquals("second", viewModel.requestedBookId)
        viewModel.onSystemBack()
        assertNull(viewModel.requestedBookId)
        gate.complete(Unit)
        advanceUntilIdle()
        assertNull(core.reader.value)
        assertFalse(viewModel.state.value.visible)
        assertNull(viewModel.state.value.failure)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aRotationWhileOpeningResizesOnceTheSessionBinds() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val gate = CompletableDeferred<Unit>()
        core.openGate = gate
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val portrait = ReaderScreen(width = 400, height = 600, dpi = 160)
        val landscape = ReaderScreen(width = 600, height = 400, dpi = 160)

        viewModel.open("book", portrait)
        advanceUntilIdle()
        viewModel.resize(landscape)
        viewModel.setAppScreenCovered(true)
        gate.complete(Unit)
        advanceUntilIdle()

        val session = core.reader.value as FakeReaderSession
        assertEquals(listOf(landscape), session.sizes)
        assertEquals(listOf(true), session.covered)
        assertEquals("book", viewModel.requestedBookId)
        assertTrue(session.presented.isEmpty(), "a covered page has not reached the reader")
        viewModel.setAppScreenCovered(false)
        assertSame(session, core.reader.value)
        assertEquals(listOf(0), session.presented.map { it.page })
        assertEquals(listOf(true, false), session.covered)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun rotationMidTurnSettlesTheRelayoutOnceAtTheSamePlace() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        assertEquals(listOf(1L to 0), session.presented.map { it.generation to it.page })

        viewModel.turn(forward = true)
        advanceUntilIdle()
        val oldSlide = assertNotNull(viewModel.state.value.slide)
        assertEquals(1, oldSlide.to.page.page)
        assertEquals(listOf(1L to 0), session.presented.map { it.generation to it.page }, "mid-slide stays unsettled")

        val landscape = ReaderScreen(width = 600, height = 400, dpi = 160)
        viewModel.resize(landscape)
        advanceUntilIdle()
        assertEquals(listOf(landscape), session.sizes)

        // The relayout keeps the reading place at page 1 in the new generation.
        val nextGeneration = session.layout.value!!.generation + 1
        session.layout.value = session.layout.value!!.copy(generation = nextGeneration, pages = 7)
        session.page.value = session.pageAt(1)
        advanceUntilIdle()

        assertEquals(
            listOf(1L to 0, nextGeneration to 1),
            session.presented.map { it.generation to it.page },
            "the outgoing generation's turn is not settled and the relayout settles once",
        )
        assertEquals(nextGeneration, viewModel.state.value.layout?.generation)
        assertEquals(1, viewModel.state.value.page?.page?.page)
        assertNull(viewModel.state.value.slide)

        // A late finish from before the rotation cannot settle or save anything.
        viewModel.onSlideFinished(oldSlide.id)
        viewModel.onSlideFinished(oldSlide.id)
        advanceUntilIdle()
        assertEquals(
            listOf(1L to 0, nextGeneration to 1),
            session.presented.map { it.generation to it.page },
        )

        // Turning again after the rotation still settles the next page once.
        viewModel.turn(forward = true)
        advanceUntilIdle()
        val nextSlide = assertNotNull(viewModel.state.value.slide)
        assertEquals(2, nextSlide.to.page.page)
        viewModel.onSlideFinished(nextSlide.id)
        viewModel.onSlideFinished(nextSlide.id)
        advanceUntilIdle()
        assertEquals(
            listOf(1L to 0, nextGeneration to 1, nextGeneration to 2),
            session.presented.map { it.generation to it.page },
        )
        assertEquals(session.presented.size, session.presented.map { it.generation to it.page }.distinct().size)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSettingsChangeSavesAndRelayoutsOnce() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.settings)

        var expected = 0
        viewModel.setTheme(Theme.Dark)
        advanceUntilIdle()
        expected += 1
        assertEquals(Theme.Dark, core.settings.phoneSettings.theme)
        assertEquals(Theme.Dark, viewModel.state.value.settings?.theme)
        assertEquals(expected, session.settingsChanges)

        viewModel.setFont("Noto Serif")
        advanceUntilIdle()
        expected += 1
        assertEquals("Noto Serif", core.settings.phoneSettings.typography.font)
        assertEquals(expected, session.settingsChanges)

        viewModel.setFontSize(14f)
        advanceUntilIdle()
        expected += 1
        assertEquals(14f, core.settings.phoneSettings.typography.sizePt)
        assertEquals(expected, session.settingsChanges)

        viewModel.setBrightness(60)
        advanceUntilIdle()
        expected += 1
        assertEquals(60, core.settings.phoneSettings.brightness)
        assertEquals(expected, session.settingsChanges)

        viewModel.stepFontSize(1)
        advanceUntilIdle()
        expected += 1
        assertEquals(14.5f, core.settings.phoneSettings.typography.sizePt, "below the coarse step the engine steps by half a point")
        assertEquals(expected, session.settingsChanges)

        viewModel.setFontSize(24f)
        advanceUntilIdle()
        expected += 1
        viewModel.stepFontSize(1)
        advanceUntilIdle()
        expected += 1
        assertEquals(25f, core.settings.phoneSettings.typography.sizePt, "from 24 up the engine steps by 1")
        assertEquals(expected, session.settingsChanges)
        assertEquals(expected, core.settings.updates.size)
        assertEquals("phone", core.settings.phoneSettings.language, "other settings stay as they were")

        // A setting already at that value saves nothing and lays out nothing.
        viewModel.setTheme(Theme.Dark)
        advanceUntilIdle()
        assertEquals(expected, session.settingsChanges)
        assertEquals(expected, core.settings.updates.size)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun textPreviewsNeverGoBackToAnOlderImageAndDropWithTheLayout() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        fun pixels() = PagePixels(1, 1, byteArrayOf(0, 0, 0, -1))

        val first = assertNotNull(viewModel.previewTypography(core.settings.phoneSettings.typography))
        session.emit(ReaderEvent.Preview(first, pixels()))
        advanceUntilIdle()
        assertEquals(first, viewModel.state.value.textPreview?.requestId)

        // An older image arriving late is ignored.
        val second = assertNotNull(viewModel.previewTypography(core.settings.phoneSettings.typography.copy(weight = 600)))
        session.emit(ReaderEvent.Preview(first, pixels()))
        advanceUntilIdle()
        assertEquals(first, viewModel.state.value.textPreview?.requestId, "an older image is ignored")
        session.emit(ReaderEvent.Preview(second, pixels()))
        advanceUntilIdle()
        assertEquals(second, viewModel.state.value.textPreview?.requestId)

        // Ending a preview drops the image and ignores anything still in flight.
        viewModel.endPreview()
        advanceUntilIdle()
        assertEquals(1, session.endPreviewCalls)
        assertNull(viewModel.state.value.textPreview)
        session.emit(ReaderEvent.Preview(second, pixels()))
        advanceUntilIdle()
        assertNull(viewModel.state.value.textPreview, "an image after the end is ignored")

        // A real layout (a save, a cancel, or Rust ending it on leave) drops it.
        val third = assertNotNull(viewModel.previewTypography(core.settings.phoneSettings.typography))
        session.emit(ReaderEvent.Preview(third, pixels()))
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.textPreview)
        session.layout.value = session.layout.value?.copy(generation = 2)
        advanceUntilIdle()
        assertNull(viewModel.state.value.textPreview)

        // A saved one stays until the new layout's page is there, so the old text doesn't flash.
        val fourth = assertNotNull(viewModel.previewTypography(core.settings.phoneSettings.typography))
        session.emit(ReaderEvent.Preview(fourth, pixels()))
        advanceUntilIdle()
        viewModel.endPreview(saved = true)
        session.layout.value = session.layout.value?.copy(generation = 3)
        advanceUntilIdle()
        assertEquals(fourth, viewModel.state.value.textPreview?.requestId)
        session.page.value = session.pageAt(1)!!.copy(generation = 3)
        advanceUntilIdle()
        assertNull(viewModel.state.value.textPreview)

        // A fixed book has no text preview; the caller then saves without one.
        session.layout.value = session.layout.value?.copy(fixed = true)
        advanceUntilIdle()
        assertNull(viewModel.previewTypography(core.settings.phoneSettings.typography))
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun fixedBooksIgnoreReadingSettings() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.layout.value = session.layout.value!!.copy(fixed = true)
        advanceUntilIdle()

        viewModel.setTheme(Theme.Dark)
        viewModel.setFontSize(18f)
        advanceUntilIdle()
        assertEquals(0, session.settingsChanges)
        assertTrue(core.settings.updates.isEmpty())
        assertEquals(Theme.Light, viewModel.state.value.settings?.theme)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun contentsNavigateByPositionOrPageAndCloseTheSheet() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        val generation = session.layout.value!!.generation
        val contents = ReaderContents(
            generation = generation,
            pending = false,
            entries = listOf(
                ContentsEntry("Chapter 1", 1, 0, "/body/DocFragment[1]"),
                ContentsEntry("Chapter 2", 2, 4, ""),
            ),
        )
        session.contents.value = contents
        advanceUntilIdle()
        assertEquals(contents, viewModel.state.value.contents)

        viewModel.openContents()
        assertEquals(ReaderSheet.Contents, viewModel.state.value.sheet)
        assertTrue(viewModel.state.value.barsVisible)
        assertEquals(listOf(true), session.covered)

        viewModel.selectContentsEntry(contents.entries[0])
        advanceUntilIdle()
        assertEquals(listOf("/body/DocFragment[1]"), session.positions)
        assertTrue(session.pageJumps.isEmpty())
        assertNull(viewModel.state.value.sheet)
        assertFalse(viewModel.state.value.barsVisible)
        assertEquals(listOf(true, false), session.covered)

        viewModel.openContents()
        viewModel.selectContentsEntry(contents.entries[1])
        advanceUntilIdle()
        assertEquals(listOf(4), session.pageJumps, "an entry without a position jumps to its page")
        assertEquals(4, session.page.value?.page)
        assertNull(viewModel.state.value.sheet)
        assertFalse(viewModel.state.value.barsVisible)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun goToValidatesAndDelegatesPageAndPercent() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        viewModel.openGoTo()
        assertEquals(ReaderSheet.GoTo, viewModel.state.value.sheet)
        assertFalse(viewModel.goToPage("0"))
        assertFalse(viewModel.goToPage("11"))
        assertFalse(viewModel.goToPage("abc"))
        assertFalse(viewModel.goToPage(" "))
        assertFalse(viewModel.goToPercent("-1"))
        assertFalse(viewModel.goToPercent("101"))
        assertFalse(viewModel.goToPercent("abc"))
        assertTrue(session.pageJumps.isEmpty())
        assertTrue(session.progressJumps.isEmpty())
        assertEquals(ReaderSheet.GoTo, viewModel.state.value.sheet, "invalid input keeps the sheet open")

        assertTrue(viewModel.goToPage("3"))
        advanceUntilIdle()
        assertEquals(listOf(3), session.numberedJumps, "Go to passes the 1-based page in the active numbering")
        assertEquals(2, session.page.value?.page)
        assertNull(viewModel.state.value.sheet)
        assertFalse(viewModel.state.value.barsVisible)

        viewModel.openGoTo()
        assertTrue(viewModel.goToPercent("50"))
        advanceUntilIdle()
        assertEquals(listOf(5000), session.progressJumps)
        assertEquals(5, session.page.value?.page)
        assertNull(viewModel.state.value.sheet)
        assertFalse(viewModel.state.value.barsVisible)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFailedSaveIsSaidOnceUntilItRecovers() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        session.emit(ReaderEvent.SaveFailed("denied"))
        advanceUntilIdle()
        val first = viewModel.state.value.notice
        assertNotNull(first)
        assertEquals(ReaderMessage.SaveFailed, first.message)
        viewModel.noticeShown(first.id)
        session.emit(ReaderEvent.SaveFailed("denied again"))
        advanceUntilIdle()
        assertNull(viewModel.state.value.notice)

        session.emit(ReaderEvent.SaveRecovered)
        session.emit(ReaderEvent.SaveFailed("denied later"))
        advanceUntilIdle()
        assertEquals(ReaderMessage.SaveFailed, viewModel.state.value.notice?.message)
        viewModel.viewModelScope.cancel()
    }

    private fun selection(text: String = "word", canSave: Boolean = true): ReaderSelection {
        val rect = SelectionRect(x = 40, y = 60, width = 80, height = 24)
        return ReaderSelection(
            generation = 1,
            page = 0,
            text = text,
            rects = listOf(rect),
            startVisible = true,
            endVisible = true,
            startRtl = false,
            endRtl = false,
            startPosition = "/p/1",
            endPosition = "/p/5",
            startPage = 0,
            startHandle = SelectionHandleGeometry(
                anchorX = 41,
                anchorY = 72,
                edgeX = 40,
                edgeY = 60,
                above = true,
                visible = true,
                rtl = false,
            ),
            endHandle = SelectionHandleGeometry(
                anchorX = 119,
                anchorY = 72,
                edgeX = 120,
                edgeY = 84,
                above = false,
                visible = true,
                rtl = false,
            ),
            canSave = canSave,
        )
    }

    private fun highlight(
        id: String = "h1",
        note: String? = null,
        style: HighlightStyle = HighlightStyle.Highlight,
        color: HighlightColor = HighlightColor.Yellow,
        quotation: String = "quoted",
        start: String = "/p/1",
        end: String = "/p/5",
    ) = AnnotationItem(
        id = id,
        kind = AnnotationKind.Highlight,
        style = style,
        color = color,
        quotation = quotation,
        note = note,
        chapter = "",
        created = "",
        page = 0,
        lastPage = 0,
        startPosition = start,
        endPosition = end,
    )

    private fun bookmark(
        id: String = "b1",
        note: String? = null,
        page: Int = 0,
        quotation: String = "chapter start",
    ) = AnnotationItem(
        id = id,
        kind = AnnotationKind.Bookmark,
        style = HighlightStyle.Highlight,
        color = HighlightColor.Yellow,
        quotation = quotation,
        note = note,
        chapter = "Chapter 1",
        created = "2026-01-01 10:00",
        page = page,
        lastPage = page,
        startPosition = "/b/1",
        endPosition = "/b/2",
    )

    private fun snapshot(
        items: List<AnnotationItem>,
        bookmarkedPages: List<Int> = emptyList(),
        canExport: Boolean = items.isNotEmpty(),
    ) = AnnotationsSnapshot(
        generation = 1,
        ready = true,
        resolving = false,
        items = items,
        bookmarkedPages = bookmarkedPages,
        canExport = canExport,
    )

    @Test
    fun editingANoteUpdatesTheAnnotationsWithoutAReload() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(listOf(highlight(note = "old note"))))
        advanceUntilIdle()
        session.annotationAtResult = "h1"
        viewModel.onTap(0.5f, 0.5f, 100, 100)
        advanceUntilIdle()
        assertEquals("h1", viewModel.annotations.value.highlightMenu?.id)

        viewModel.openHighlightNote()
        assertEquals("old note", viewModel.annotations.value.noteEditor?.text)
        assertEquals(listOf(true), session.covered, "the note editor covers the page")
        viewModel.updateNoteDraft("new note")
        viewModel.saveNote()
        advanceUntilIdle()

        assertEquals(listOf<Pair<String, String?>>("h1" to "new note"), session.noteUpdates)
        assertNull(viewModel.annotations.value.noteEditor)
        assertEquals(listOf("new note"), viewModel.annotations.value.annotations?.items?.map { it.note })
        assertEquals("h1-1", viewModel.annotations.value.highlightMenu?.id, "the menu follows the new record id")
        assertEquals(1, session.annotationAtCalls.size, "nothing reloaded the annotations")
        assertEquals(listOf(true, false), session.covered)

        // Editing the same note from the highlights list also updates the snapshot in place.
        viewModel.openContents()
        val listed = viewModel.annotations.value.annotations!!.items.single()
        viewModel.editAnnotationNote(listed)
        assertEquals("new note", viewModel.annotations.value.noteEditor?.text)
        viewModel.updateNoteDraft("list note")
        viewModel.saveNote()
        advanceUntilIdle()
        assertEquals(
            listOf<Pair<String, String?>>("h1" to "new note", "h1-1" to "list note"),
            session.noteUpdates,
        )
        assertNull(viewModel.annotations.value.noteEditor)
        assertEquals(listOf("list note"), viewModel.annotations.value.annotations?.items?.map { it.note })
        assertEquals(1, session.annotationAtCalls.size, "the list did not reload the annotations")
        assertEquals(ReaderSheet.Contents, viewModel.state.value.sheet, "the sheet stays open after editing")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTapDuringASelectionClearsItAndDoesNotTurnThePage() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.showSelection(selection())
        advanceUntilIdle()
        assertEquals("word", viewModel.annotations.value.selection?.text)
        session.neighbourCalls.clear()

        viewModel.onTap(0.1f, 0.5f, 100, 200)
        advanceUntilIdle()

        assertEquals(1, session.clearSelectionCalls)
        assertNull(viewModel.annotations.value.selection)
        assertFalse(viewModel.annotations.value.selectionMenu)
        assertEquals(0, viewModel.state.value.page?.page?.page, "the tap did not turn the page")
        assertTrue(session.neighbourCalls.isEmpty())
        assertNull(viewModel.state.value.slide)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFailedHighlightSaveShowsItsMessage() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        session.emit(ReaderEvent.AnnotationsSaveFailed("denied"))
        advanceUntilIdle()
        assertEquals(ReaderMessage.AnnotationsSaveFailed, viewModel.state.value.notice?.message)

        session.emit(ReaderEvent.BookmarkFailed("no page"))
        advanceUntilIdle()
        assertEquals(ReaderMessage.BookmarkFailed, viewModel.state.value.notice?.message)

        session.emit(ReaderEvent.AnnotationsLoadFailed("unreadable"))
        advanceUntilIdle()
        assertEquals(ReaderMessage.AnnotationsLoadFailed, viewModel.state.value.notice?.message)
        assertTrue(viewModel.annotations.value.annotationsLoadFailed)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun longPressDragReleaseShowsTheMenuAndHighlightSavesWithDefaults() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(emptyList()))
        advanceUntilIdle()

        viewModel.startSelection(120, 200)
        advanceUntilIdle()
        assertEquals(listOf(120 to 200), session.selectionStarts)
        assertEquals("word", viewModel.annotations.value.selection?.text)
        assertFalse(viewModel.annotations.value.selectionMenu, "the menu waits for the finger to lift")

        viewModel.dragSelection(160, 210)
        assertEquals(listOf(160 to 210), session.selectionDrags)
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        assertEquals(1, session.endHandleDrags)
        assertTrue(viewModel.annotations.value.selectionMenu)

        viewModel.highlightSelection()
        advanceUntilIdle()
        assertEquals(
            listOf(HighlightSelectionCall(HighlightStyle.Highlight, HighlightColor.Yellow, null)),
            session.highlightSelectionCalls,
        )
        assertNull(viewModel.annotations.value.selection)
        assertFalse(viewModel.annotations.value.selectionMenu)
        val saved = viewModel.annotations.value.annotations?.items?.single()
        assertEquals("word", saved?.quotation)
        assertEquals(HighlightStyle.Highlight, saved?.style)
        assertEquals(HighlightColor.Yellow, saved?.color)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun handleDragAndSelectionCopyShareUseThePlatform() = runTest(dispatcher) {
        val sharing = FakeSharing()
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), sharing)
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.showSelection(selection("passage"))
        advanceUntilIdle()

        viewModel.beginHandleDrag(SelectionHandle.End)
        viewModel.dragSelection(180, 220)
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        assertEquals(listOf(SelectionHandle.End), session.handleDragStarts)
        assertEquals(listOf(180 to 220), session.selectionDrags)
        assertEquals(1, session.endHandleDrags)
        assertTrue(viewModel.annotations.value.selectionMenu)

        viewModel.copySelection()
        assertEquals(listOf("passage"), sharing.copied)
        assertEquals(1, session.clearSelectionCalls)
        assertNull(viewModel.annotations.value.selection)
        assertFalse(viewModel.annotations.value.selectionMenu)

        session.showSelection(selection("more"))
        advanceUntilIdle()
        viewModel.shareSelection()
        assertEquals(listOf("more"), sharing.shared)
        assertEquals(2, session.clearSelectionCalls)
        assertNull(viewModel.annotations.value.selection)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun changingAStyleOrColourUpdatesTheHighlightAndKeepsTheMenuOpen() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val store = SettingsStore(core)
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = store)
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(listOf(highlight())))
        advanceUntilIdle()
        session.annotationAtResult = "h1"
        viewModel.onTap(0.5f, 0.5f, 100, 100)
        advanceUntilIdle()
        assertEquals("h1", viewModel.annotations.value.highlightMenu?.id)

        viewModel.changeHighlightStyle(HighlightStyle.Underline)
        advanceUntilIdle()
        assertEquals(Triple("h1", HighlightStyle.Underline, HighlightColor.Yellow), session.styleUpdates.last())
        val afterStyle = viewModel.annotations.value.annotations?.items?.single()
        assertEquals(HighlightStyle.Underline, afterStyle?.style)
        assertEquals(HighlightColor.Yellow, afterStyle?.color)
        assertEquals(afterStyle?.id, viewModel.annotations.value.highlightMenu?.id)
        assertEquals(
            HighlightMark(HighlightStyle.Underline, HighlightColor.Yellow),
            store.settings.value?.highlight,
            "changing a saved highlight also remembers the pick",
        )

        val styledId = afterStyle!!.id
        viewModel.changeHighlightColor(HighlightColor.Blue)
        advanceUntilIdle()
        assertEquals(Triple(styledId, HighlightStyle.Underline, HighlightColor.Blue), session.styleUpdates.last())
        val afterColor = viewModel.annotations.value.annotations?.items?.single()
        assertEquals(HighlightStyle.Underline, afterColor?.style)
        assertEquals(HighlightColor.Blue, afterColor?.color)
        assertEquals(afterColor?.id, viewModel.annotations.value.highlightMenu?.id)
        assertEquals(
            HighlightMark(HighlightStyle.Underline, HighlightColor.Blue),
            store.settings.value?.highlight,
        )
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun highlightMenuCopiesSharesAndDeletesPlainText() = runTest(dispatcher) {
        val sharing = FakeSharing()
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), sharing)
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(listOf(highlight(quotation = "quoted passage"))))
        advanceUntilIdle()
        session.annotationAtResult = "h1"

        viewModel.onTap(0.5f, 0.5f, 100, 100)
        advanceUntilIdle()
        viewModel.copyHighlight()
        assertEquals(listOf("quoted passage"), sharing.copied)
        assertNull(viewModel.annotations.value.highlightMenu)
        assertEquals(1, viewModel.annotations.value.annotations?.items?.size)

        viewModel.onTap(0.5f, 0.5f, 100, 100)
        advanceUntilIdle()
        viewModel.shareHighlight()
        assertEquals(listOf("quoted passage"), sharing.shared)
        assertNull(viewModel.annotations.value.highlightMenu)

        viewModel.onTap(0.5f, 0.5f, 100, 100)
        advanceUntilIdle()
        viewModel.deleteHighlight()
        advanceUntilIdle()
        assertEquals(listOf("h1"), session.deletedAnnotations)
        assertNull(viewModel.annotations.value.highlightMenu)
        assertTrue(viewModel.annotations.value.annotations?.items.isNullOrEmpty())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anUnsavedNoteSurvivesRotationAndSavesFromTheSnapshot() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(emptyList()))
        advanceUntilIdle()
        viewModel.startSelection(120, 200)
        advanceUntilIdle()
        viewModel.dragSelection(300, 200)
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        viewModel.openSelectionNote()
        assertEquals(listOf(true), session.covered, "the note editor covers the page")
        viewModel.updateNoteDraft("draft note")

        val landscape = ReaderScreen(width = 600, height = 400, dpi = 160)
        viewModel.resize(landscape)
        session.updateAnnotations(snapshot(emptyList()).copy(generation = 2))
        session.emit(ReaderEvent.Selection(null))
        advanceUntilIdle()
        assertEquals(listOf(landscape), session.sizes)
        assertNull(viewModel.annotations.value.selection)
        val editor = viewModel.annotations.value.noteEditor
        assertEquals("draft note", editor?.text)
        assertEquals(
            ReaderNoteTarget.NewHighlight("/p/1", "/p/5", "word", 0),
            editor?.target,
        )

        viewModel.saveNote()
        advanceUntilIdle()
        assertEquals(
            listOf(AddHighlightCall("/p/1", "/p/5", "word", 0, HighlightStyle.Highlight, HighlightColor.Yellow, "draft note")),
            session.addHighlightCalls,
        )
        assertTrue(session.highlightSelectionCalls.isEmpty())
        assertNull(viewModel.annotations.value.noteEditor)
        assertEquals(listOf("draft note"), viewModel.annotations.value.annotations?.items?.map { it.note })
        assertEquals(listOf(true, false), session.covered)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun selectingAListItemJumpsAndClosesTheSheet() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(listOf(bookmark())))
        advanceUntilIdle()
        viewModel.openContents()
        assertEquals(ReaderSheet.Contents, viewModel.state.value.sheet)

        viewModel.selectAnnotation(viewModel.annotations.value.annotations!!.items.single())
        advanceUntilIdle()
        assertEquals(listOf("/b/1"), session.positions)
        assertNull(viewModel.state.value.sheet)
        assertFalse(viewModel.state.value.barsVisible)

        val onPage = highlight(id = "h2", start = "", end = "").copy(page = 4, lastPage = 4)
        session.updateAnnotations(snapshot(listOf(onPage)))
        advanceUntilIdle()
        viewModel.openContents()
        viewModel.selectAnnotation(viewModel.annotations.value.annotations!!.items.single())
        advanceUntilIdle()
        assertEquals(listOf(4), session.pageJumps)
        assertNull(viewModel.state.value.sheet)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun readerMoreDirectionAndAnnotationsSheetsAndChapterStepsWork() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.contents.value = ReaderContents(
            generation = 1,
            pending = false,
            entries = listOf(
                ContentsEntry("One", 1, 0, ""),
                ContentsEntry("Two", 1, 4, ""),
                ContentsEntry("Three", 1, 8, ""),
            ),
        )
        advanceUntilIdle()

        viewModel.toggleBars()
        advanceUntilIdle()
        assertTrue(viewModel.state.value.barsVisible)
        viewModel.nextChapter()
        advanceUntilIdle()
        assertEquals(listOf(4), session.pageJumps)
        assertEquals(4, viewModel.state.value.page?.page?.page)
        assertTrue(viewModel.state.value.barsVisible, "chapter steps keep the controls open")
        viewModel.previousChapter()
        advanceUntilIdle()
        assertEquals(listOf(4, 0), session.pageJumps)
        assertEquals(0, viewModel.state.value.page?.page?.page)
        // A second tap before the first chapter's page arrives goes one further.
        viewModel.nextChapter()
        viewModel.nextChapter()
        advanceUntilIdle()
        assertEquals(listOf(4, 0, 4, 8), session.pageJumps)

        viewModel.openMore()
        advanceUntilIdle()
        assertEquals(ReaderSheet.More, viewModel.state.value.sheet)
        viewModel.openDirection()
        advanceUntilIdle()
        assertEquals(ReaderSheet.Direction, viewModel.state.value.sheet)
        viewModel.setReadingDirection(ReadingDirection.RightToLeft)
        advanceUntilIdle()
        assertEquals(listOf(ReadingDirection.RightToLeft), session.directionCalls)
        assertEquals(ReadingDirection.RightToLeft, viewModel.state.value.layout?.direction)
        viewModel.openAnnotations()
        advanceUntilIdle()
        assertEquals(ReaderSheet.Annotations, viewModel.state.value.sheet)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun cornerTapAddsAndRemovesABookmarkOnlyWhileTheSettingIsOn() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val store = SettingsStore(core)
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = store)
        val session = open(core, viewModel)
        advanceUntilIdle()
        assertTrue(viewModel.state.value.settings?.bookmarkCorner ?: false)
        session.updateAnnotations(snapshot(emptyList()))
        advanceUntilIdle()
        session.tapResult = ReaderTap.None

        // 400x600 px at 160 dpi: the top-right 48 px square is a 48 dp target.
        viewModel.onTap(0.95f, 0.05f, 380, 30)
        advanceUntilIdle()
        assertEquals(listOf<Pair<Int?, Boolean>>(0 to false), session.bookmarkRequests)
        assertEquals(listOf(0), viewModel.annotations.value.annotations?.bookmarkedPages)
        assertNull(viewModel.state.value.slide, "the bookmark corner does not turn the page")

        viewModel.onTap(0.95f, 0.05f, 380, 30)
        advanceUntilIdle()
        assertEquals(listOf<Pair<Int?, Boolean>>(0 to false, 0 to false), session.bookmarkRequests)
        assertTrue(viewModel.annotations.value.annotations?.bookmarkedPages.isNullOrEmpty())

        // Just outside the square is an ordinary tap zone, not a bookmark.
        viewModel.onTap(0.8f, 0.05f, 320, 30)
        advanceUntilIdle()
        assertEquals(2, session.bookmarkRequests.size)
        viewModel.state.value.slide?.let { viewModel.onSlideFinished(it.id) }
        advanceUntilIdle()

        // Turning the setting off turns the corner back into the tap zone.
        store.edit { it.copy(bookmarkCorner = false) }
        advanceUntilIdle()
        val pageBefore = viewModel.state.value.page?.page?.page
        viewModel.onTap(0.95f, 0.05f, 380, 30)
        advanceUntilIdle()
        assertEquals(2, session.bookmarkRequests.size)
        viewModel.state.value.slide?.let { viewModel.onSlideFinished(it.id) }
        advanceUntilIdle()
        assertEquals((pageBefore ?: 0) + 1, viewModel.state.value.page?.page?.page)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun removingABookmarkWithANoteAsksFirst() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(listOf(bookmark(note = "remember this")), bookmarkedPages = listOf(0)))
        advanceUntilIdle()

        viewModel.toggleBookmark()
        advanceUntilIdle()
        assertEquals(listOf<Pair<Int?, Boolean>>(0 to false), session.bookmarkRequests)
        assertTrue(viewModel.annotations.value.bookmarkConfirm, "a noted bookmark asks before removal")
        assertEquals(1, viewModel.annotations.value.annotations?.items?.size)

        viewModel.confirmBookmarkRemoval()
        advanceUntilIdle()
        assertEquals(listOf<Pair<Int?, Boolean>>(0 to false, 0 to true), session.bookmarkRequests)
        assertFalse(viewModel.annotations.value.bookmarkConfirm)
        assertTrue(viewModel.annotations.value.annotations?.items.isNullOrEmpty())
        assertTrue(viewModel.annotations.value.annotations?.bookmarkedPages.isNullOrEmpty())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theHighlightPaletteShowsAndRemembersTheSharedDefault() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.settings.phoneSettings = core.settings.phoneSettings.copy(
            highlight = HighlightMark(HighlightStyle.Underline, HighlightColor.Blue),
        )
        val store = SettingsStore(core)
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), settingsStore = store)
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(emptyList()))
        advanceUntilIdle()
        viewModel.startSelection(120, 200)
        viewModel.dragSelection(160, 210)
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        assertTrue(viewModel.annotations.value.selectionMenu)

        viewModel.openHighlightPalette()
        assertEquals(
            ReaderHighlightPalette(HighlightStyle.Underline, HighlightColor.Blue),
            viewModel.annotations.value.palette,
            "the palette opens with the remembered style and colour",
        )
        assertFalse(viewModel.annotations.value.selectionMenu)

        viewModel.pickPaletteStyle(HighlightStyle.Strikethrough)
        viewModel.pickPaletteColor(HighlightColor.Pink)
        advanceUntilIdle()
        assertEquals(
            HighlightMark(HighlightStyle.Strikethrough, HighlightColor.Pink),
            store.settings.value?.highlight,
            "each pick changes the remembered default at once",
        )

        viewModel.dismissSheet()
        assertNull(viewModel.annotations.value.palette)
        assertTrue(viewModel.annotations.value.selectionMenu, "closing the palette goes back to the selection's menu")
        viewModel.openHighlightPalette()
        session.showSelection(null)
        advanceUntilIdle()
        assertNull(viewModel.state.value.sheet, "a passage dropped by a new layout closes the palette")
        assertNull(viewModel.annotations.value.palette)
        session.showSelection(selection())
        advanceUntilIdle()
        viewModel.openHighlightPalette()

        viewModel.paletteHighlight()
        advanceUntilIdle()
        assertFalse(viewModel.annotations.value.selectionMenu)
        assertEquals(
            listOf(HighlightSelectionCall(HighlightStyle.Strikethrough, HighlightColor.Pink, null)),
            session.highlightSelectionCalls,
        )
        assertNull(viewModel.annotations.value.palette)

        // The plain Highlight button saves with the same remembered default.
        session.showSelection(selection())
        advanceUntilIdle()
        viewModel.highlightSelection()
        advanceUntilIdle()
        assertEquals(
            listOf(
                HighlightSelectionCall(HighlightStyle.Strikethrough, HighlightColor.Pink, null),
                HighlightSelectionCall(HighlightStyle.Strikethrough, HighlightColor.Pink, null),
            ),
            session.highlightSelectionCalls,
        )
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun adjustingASavedHighlightsTextGoesThroughTheSession() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(listOf(highlight())))
        advanceUntilIdle()
        session.annotationAtResult = "h1"

        viewModel.onTap(0.5f, 0.5f, 100, 100)
        advanceUntilIdle()
        assertEquals("h1", viewModel.annotations.value.highlightMenu?.id)
        viewModel.startHighlightAdjust()
        advanceUntilIdle()
        assertEquals(listOf("h1"), session.adjustStarts)
        assertEquals("h1", viewModel.annotations.value.adjusting)
        assertNull(viewModel.annotations.value.highlightMenu, "the menu hands over to the adjustment")

        // A save that can't start leaves the edit open, with its menu.
        session.showSelection(selection())
        advanceUntilIdle()
        session.saveAdjustResult = false
        viewModel.saveHighlightAdjust()
        advanceUntilIdle()
        assertEquals(ReaderMessage.HighlightNotSaved, viewModel.state.value.notice?.message)
        assertEquals("h1", viewModel.annotations.value.adjusting)
        assertTrue(viewModel.annotations.value.selectionMenu)

        session.saveAdjustResult = true
        viewModel.saveHighlightAdjust()
        advanceUntilIdle()
        assertEquals(2, session.adjustSaves)
        assertNull(viewModel.annotations.value.adjusting)
        assertEquals(ReaderMessage.HighlightUpdated, viewModel.state.value.notice?.message)

        // A highlight the engine refuses to adjust says so and stays as it was.
        session.beginAdjustResult = false
        viewModel.onTap(0.5f, 0.5f, 100, 100)
        advanceUntilIdle()
        viewModel.startHighlightAdjust()
        advanceUntilIdle()
        assertNull(viewModel.annotations.value.adjusting)
        assertEquals(ReaderMessage.HighlightNotAdjusted, viewModel.state.value.notice?.message)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aNewBookmarkOffersItsNoteAndAPlainRemovalOffersUndo() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(emptyList()))
        advanceUntilIdle()

        viewModel.toggleBookmark()
        advanceUntilIdle()
        assertEquals(ReaderMessage.BookmarkAdded, viewModel.state.value.notice?.message)
        val offer = viewModel.state.value.notice?.action as? ReaderNoticeAction.AddBookmarkNote
        assertEquals("/bm/start", offer?.startPosition)

        // A new text size moves the bookmark to another page before the tap.
        val added = viewModel.annotations.value.annotations!!
        session.updateAnnotations(added.copy(items = added.items.map { it.copy(page = 7, lastPage = 7) }))
        advanceUntilIdle()
        viewModel.addBookmarkNote("/bm/start")
        val target = viewModel.annotations.value.noteEditor?.target as? ReaderNoteTarget.Existing
        assertEquals("bookmark-1", target?.id)
        assertEquals(AnnotationKind.Bookmark, target?.kind)
        viewModel.cancelNote()
        assertNull(viewModel.annotations.value.noteEditor)
        session.updateAnnotations(added)
        advanceUntilIdle()

        viewModel.toggleBookmark()
        advanceUntilIdle()
        assertEquals(ReaderMessage.BookmarkRemoved, viewModel.state.value.notice?.message)
        assertEquals(ReaderNoticeAction.UndoBookmarkRemoval, viewModel.state.value.notice?.action)

        viewModel.restoreRemovedBookmark()
        advanceUntilIdle()
        assertEquals(1, session.restoreRemovedCalls)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aChangedNoteDraftAsksBeforeItIsDropped() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(emptyList()))
        advanceUntilIdle()
        viewModel.startSelection(120, 200)
        viewModel.dragSelection(160, 210)
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        viewModel.openSelectionNote()
        viewModel.updateNoteDraft("half-written")

        viewModel.cancelNote()
        assertTrue(viewModel.annotations.value.discardConfirm, "a changed draft asks first")
        assertEquals("half-written", viewModel.annotations.value.noteEditor?.text, "the draft is still there")

        viewModel.keepEditingNote()
        assertFalse(viewModel.annotations.value.discardConfirm)
        assertEquals("half-written", viewModel.annotations.value.noteEditor?.text)

        viewModel.cancelNote()
        viewModel.discardNote()
        assertNull(viewModel.annotations.value.noteEditor)
        assertEquals(listOf(true, false), session.covered, "the page is uncovered when the editor really goes")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun exportSharesTheFileAndReportsFailures() = runTest(dispatcher) {
        val sharing = FakeSharing()
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), sharing)
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(listOf(highlight())))
        advanceUntilIdle()

        viewModel.exportAnnotations()
        advanceUntilIdle()
        assertEquals(1, session.exportCalls)
        assertTrue(viewModel.annotations.value.exporting)
        session.emit(ReaderEvent.AnnotationsExported("/files/verso/exports/Book.md"))
        advanceUntilIdle()
        assertEquals(listOf("/files/verso/exports/Book.md"), sharing.sharedFiles)
        assertFalse(viewModel.annotations.value.exporting)

        session.emit(ReaderEvent.AnnotationsExportFailed("disk full"))
        advanceUntilIdle()
        assertEquals(ReaderMessage.ExportFailed, viewModel.state.value.notice?.message)
        assertTrue(viewModel.annotations.value.exportFailed)
        assertFalse(viewModel.annotations.value.exporting)

        session.updateAnnotations(snapshot(emptyList(), canExport = false))
        advanceUntilIdle()
        viewModel.exportAnnotations()
        advanceUntilIdle()
        assertEquals(1, session.exportCalls, "export is disabled when nothing can be exported")

        session.updateAnnotations(snapshot(listOf(highlight())))
        advanceUntilIdle()
        session.exportResult = false
        viewModel.exportAnnotations()
        advanceUntilIdle()
        assertEquals(2, session.exportCalls)
        assertEquals(ReaderMessage.ExportFailed, viewModel.state.value.notice?.message)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aNoteEditRetriesTheReplacedRecord() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(listOf(highlight(id = "h1", note = "old"))))
        advanceUntilIdle()
        session.annotationAtResult = "h1"
        viewModel.onTap(0.5f, 0.5f, 100, 100)
        advanceUntilIdle()
        viewModel.openHighlightNote()
        viewModel.updateNoteDraft("moved")

        session.updateAnnotations(snapshot(listOf(highlight(id = "h2", note = "old"))))
        advanceUntilIdle()
        viewModel.saveNote()
        advanceUntilIdle()
        assertNull(viewModel.annotations.value.noteEditor)
        assertEquals(
            listOf<Pair<String, String?>>("h1" to "moved", "h2" to "moved"),
            session.noteUpdates,
        )
        assertEquals("moved", viewModel.annotations.value.annotations?.items?.single()?.note)
        viewModel.viewModelScope.cancel()
    }

    private class RefusedSave(
        val name: String,
        val refuse: (FakeReaderSession) -> Unit,
        val arrange: suspend TestScope.(ReaderViewModel, FakeReaderSession) -> Unit,
        val save: (ReaderViewModel) -> Unit,
        val assertKept: (ReaderViewModel, FakeReaderSession) -> Unit,
        val retry: (suspend TestScope.(ReaderViewModel, FakeReaderSession) -> Unit)? = null,
    )

    /** A refused save shows its message and keeps what the user had: the text, the menu or the selection. */
    @Test
    fun aRefusedSaveKeepsTheUsersInputAndShowsAMessage() = runTest(dispatcher) {
        val cases = listOf(
            RefusedSave(
                name = "note edit",
                refuse = { it.noteFailuresRemaining = 10 },
                arrange = { viewModel, session ->
                    session.updateAnnotations(snapshot(listOf(highlight(note = "old"))))
                    advanceUntilIdle()
                    session.annotationAtResult = "h1"
                    viewModel.onTap(0.5f, 0.5f, 100, 100)
                    advanceUntilIdle()
                    assertEquals("h1", viewModel.annotations.value.highlightMenu?.id)
                    viewModel.openHighlightNote()
                    viewModel.updateNoteDraft("kept")
                },
                save = { it.saveNote() },
                assertKept = { viewModel, session ->
                    assertEquals("kept", viewModel.annotations.value.noteEditor?.text)
                    assertEquals(ReaderMessage.NoteNotSaved, viewModel.annotations.value.noteEditor?.error)
                    assertEquals("old", viewModel.annotations.value.annotations?.items?.single()?.note)
                    assertEquals(listOf(true), session.covered)
                },
                retry = { viewModel, session ->
                    session.noteFailuresRemaining = 0
                    viewModel.saveNote()
                    advanceUntilIdle()
                    assertNull(viewModel.annotations.value.noteEditor)
                    assertEquals("kept", viewModel.annotations.value.annotations?.items?.single()?.note)
                    assertEquals(listOf(true, false), session.covered)
                },
            ),
            RefusedSave(
                name = "new highlight",
                refuse = { it.highlightSaveFailuresRemaining = 10 },
                arrange = { viewModel, session ->
                    session.updateAnnotations(snapshot(emptyList()))
                    advanceUntilIdle()
                    viewModel.startSelection(120, 200)
                    advanceUntilIdle()
                    viewModel.dragSelection(300, 200)
                    viewModel.endSelectionTouch()
                    advanceUntilIdle()
                    viewModel.openSelectionNote()
                    viewModel.updateNoteDraft("keep me")
                },
                save = { it.saveNote() },
                assertKept = { viewModel, session ->
                    assertEquals("keep me", viewModel.annotations.value.noteEditor?.text)
                    assertEquals(ReaderMessage.HighlightNotSaved, viewModel.annotations.value.noteEditor?.error)
                    assertTrue(viewModel.annotations.value.annotations?.items.isNullOrEmpty())
                    assertNotNull(viewModel.annotations.value.selection)
                    assertEquals(listOf(true), session.covered)
                },
                retry = { viewModel, session ->
                    session.highlightSaveFailuresRemaining = 0
                    viewModel.saveNote()
                    advanceUntilIdle()
                    assertNull(viewModel.annotations.value.noteEditor)
                    assertEquals("keep me", viewModel.annotations.value.annotations?.items?.single()?.note)
                    assertEquals(listOf(true, false), session.covered)
                },
            ),
            RefusedSave(
                name = "style change",
                refuse = { it.styleFailuresRemaining = 10 },
                arrange = { viewModel, session ->
                    session.updateAnnotations(snapshot(listOf(highlight())))
                    advanceUntilIdle()
                    session.annotationAtResult = "h1"
                    viewModel.onTap(0.5f, 0.5f, 100, 100)
                    advanceUntilIdle()
                    assertNotNull(viewModel.annotations.value.highlightMenu)
                },
                save = { it.changeHighlightStyle(HighlightStyle.Underline) },
                assertKept = { viewModel, _ ->
                    assertEquals(ReaderMessage.StyleNotSaved, viewModel.state.value.notice?.message)
                    assertEquals(HighlightStyle.Highlight, viewModel.annotations.value.annotations?.items?.single()?.style)
                    assertNotNull(viewModel.annotations.value.highlightMenu)
                },
            ),
        )
        for (case in cases) {
            val core = FakeVersoCore()
            val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
            val session = open(core, viewModel)
            advanceUntilIdle()
            case.arrange(this, viewModel, session)
            case.refuse(session)
            case.save(viewModel)
            advanceUntilIdle()
            case.assertKept(viewModel, session)
            case.retry?.invoke(this, viewModel, session)
            viewModel.viewModelScope.cancel()
        }
    }
    private fun searchMatch(page: Int = 0, matched: String = "Ada", before: String = "", after: String = "") =
        SearchMatch(
            page = page,
            chapter = "Chapter",
            before = before,
            matched = matched,
            after = after,
            startPosition = "/p/$page",
            endPosition = "/p/$page/end",
        )

    private fun searchSnapshot(
        id: Long,
        query: String = "Ada",
        matches: List<SearchMatch> = emptyList(),
        searching: Boolean = false,
        done: Boolean = !searching,
        limited: Boolean = false,
        searchedPages: Int = 0,
        pages: Int = 0,
        error: String? = null,
    ) = SearchSnapshot(
        id = id,
        generation = 1,
        query = query,
        matches = matches,
        searching = searching,
        done = done,
        limited = limited,
        searchedPages = searchedPages,
        pages = pages,
        error = error,
    )

    @Test
    fun aNewSearchClearsTheOldResults() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        viewModel.openSearch()
        assertEquals(listOf(true), session.covered, "the search screen covers the page")
        viewModel.submitSearch("Ada")
        assertEquals(listOf("Ada"), session.searchQueries)
        session.emit(
            ReaderEvent.Search(
                searchSnapshot(id = 1, query = "Ada", matches = listOf(searchMatch(0), searchMatch(1))),
            ),
        )
        advanceUntilIdle()
        assertEquals(2, viewModel.state.value.search?.snapshot?.matches?.size)

        viewModel.submitSearch("   ")
        assertEquals(listOf("Ada"), session.searchQueries, "a blank query does nothing")
        assertEquals(2, viewModel.state.value.search?.snapshot?.matches?.size)

        viewModel.submitSearch("Lovelace")
        advanceUntilIdle()
        assertEquals(listOf("Ada", "Lovelace"), session.searchQueries)
        val pending = viewModel.state.value.search
        assertNotNull(pending)
        assertEquals("Lovelace", pending.query)
        assertNull(pending.snapshot, "the old results clear before the new snapshot arrives")
        assertNull(pending.current)

        viewModel.closeSearch()
        advanceUntilIdle()
        assertNull(viewModel.state.value.search)
        assertEquals(1, session.clearSearchCalls)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aLateSnapshotOfAnOlderSearchIsIgnored() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        viewModel.openSearch()
        viewModel.submitSearch("Ada")
        session.emit(
            ReaderEvent.Search(searchSnapshot(id = 2, query = "Ada", matches = listOf(searchMatch(0)))),
        )
        advanceUntilIdle()
        assertEquals(2L, viewModel.state.value.search?.snapshot?.id)

        session.emit(
            ReaderEvent.Search(
                searchSnapshot(id = 1, query = "Ada", matches = listOf(searchMatch(0), searchMatch(1))),
            ),
        )
        advanceUntilIdle()
        assertEquals(2L, viewModel.state.value.search?.snapshot?.id)
        assertEquals(1, viewModel.state.value.search?.snapshot?.matches?.size)

        viewModel.submitSearch("Lovelace")
        advanceUntilIdle()
        session.emit(
            ReaderEvent.Search(
                searchSnapshot(id = 2, query = "Ada", matches = listOf(searchMatch(0), searchMatch(1))),
            ),
        )
        advanceUntilIdle()
        assertNull(viewModel.state.value.search?.snapshot, "the old search's snapshot never comes back")
        session.emit(
            ReaderEvent.Search(searchSnapshot(id = 3, query = "Lovelace", matches = listOf(searchMatch(2)))),
        )
        advanceUntilIdle()
        assertEquals(3L, viewModel.state.value.search?.snapshot?.id)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun searchNextAndPreviousStopAtTheEnds() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        viewModel.openSearch()
        viewModel.submitSearch("Ada")
        session.emit(
            ReaderEvent.Search(
                searchSnapshot(
                    id = 1,
                    query = "Ada",
                    matches = listOf(searchMatch(0), searchMatch(1), searchMatch(2)),
                ),
            ),
        )
        advanceUntilIdle()
        viewModel.openSearchResult(0)
        advanceUntilIdle()
        assertEquals(ReaderSearchView.Bar, viewModel.state.value.search?.view)
        assertEquals(0, viewModel.state.value.search?.current)
        assertEquals(listOf(1L to 0), session.searchJumps)
        assertEquals(listOf(true), session.covered)

        val mark = SearchHitMark(
            searchId = 1,
            index = 0,
            generation = 1,
            page = 0,
            part = 0,
            rects = listOf(SelectionRect(10, 20, 30, 40)),
        )
        session.emit(ReaderEvent.SearchHit(mark))
        advanceUntilIdle()
        assertEquals(mark, viewModel.state.value.search?.mark)

        session.searchJumps.clear()
        viewModel.previousSearchHit()
        advanceUntilIdle()
        assertTrue(session.searchJumps.isEmpty(), "previous stops at the first hit")
        assertEquals(0, viewModel.state.value.search?.current)

        viewModel.nextSearchHit()
        advanceUntilIdle()
        assertEquals(listOf(1L to 1), session.searchJumps)
        assertEquals(1, viewModel.state.value.search?.current)
        assertNull(viewModel.state.value.search?.mark, "a new hit clears the old mark")

        session.searchJumps.clear()
        viewModel.previousSearchHit()
        advanceUntilIdle()
        assertEquals(listOf(1L to 0), session.searchJumps)

        session.searchJumps.clear()
        viewModel.nextSearchHit()
        advanceUntilIdle()
        viewModel.nextSearchHit()
        advanceUntilIdle()
        assertEquals(listOf(1L to 1, 1L to 2), session.searchJumps)
        assertEquals(2, viewModel.state.value.search?.current)

        session.searchJumps.clear()
        viewModel.nextSearchHit()
        advanceUntilIdle()
        assertTrue(session.searchJumps.isEmpty(), "next stops at the last hit")
        assertEquals(2, viewModel.state.value.search?.current)

        viewModel.closeSearch()
        advanceUntilIdle()
        assertNull(viewModel.state.value.search)
        assertEquals(1, session.clearSearchCalls)
        assertEquals(listOf(true, false), session.covered, "closing the slim bar uncovers the page")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSearchKeepsItsResultsThroughTheRelayoutItCaused() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        // Searching puts two columns into one, and the search already belongs to that layout.
        viewModel.openSearch()
        viewModel.submitSearch("Ada")
        val next = session.layout.value!!.generation + 1
        session.emit(ReaderEvent.Search(searchSnapshot(id = 1, searching = true).copy(generation = next)))
        advanceUntilIdle()
        session.layout.value = session.layout.value!!.copy(generation = next, columns = 1)
        session.page.value = session.pageAt(0)
        advanceUntilIdle()
        session.emit(
            ReaderEvent.Search(searchSnapshot(id = 1, matches = listOf(searchMatch(0))).copy(generation = next)),
        )
        advanceUntilIdle()
        assertEquals(1, viewModel.state.value.search?.snapshot?.matches?.size)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aRelayoutClearsTheSearchAndItsMark() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        viewModel.openSearch()
        viewModel.submitSearch("Ada")
        session.emit(
            ReaderEvent.Search(searchSnapshot(id = 1, query = "Ada", matches = listOf(searchMatch(0)))),
        )
        advanceUntilIdle()
        viewModel.openSearchResult(0)
        advanceUntilIdle()
        session.emit(ReaderEvent.SearchHit(SearchHitMark(1, 0, 1, 0, 0, listOf(SelectionRect(1, 2, 3, 4)))))
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.search?.mark)

        val nextGeneration = session.layout.value!!.generation + 1
        session.layout.value = session.layout.value!!.copy(generation = nextGeneration)
        session.page.value = session.pageAt(0)
        advanceUntilIdle()
        assertNull(viewModel.state.value.search, "a relayout clears the search and its mark")
        assertEquals(listOf(true, false), session.covered)

        session.emit(
            ReaderEvent.Search(searchSnapshot(id = 1, query = "Ada", matches = listOf(searchMatch(0)))),
        )
        advanceUntilIdle()
        assertNull(viewModel.state.value.search, "an old search never comes back")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun reopeningTheResultsListReturnsToTheBarAndKeepsTheSearch() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        viewModel.openSearch()
        viewModel.submitSearch("Ada")
        session.emit(
            ReaderEvent.Search(
                searchSnapshot(id = 1, query = "Ada", matches = listOf(searchMatch(0), searchMatch(1))),
            ),
        )
        advanceUntilIdle()
        viewModel.openSearchResult(1)
        advanceUntilIdle()
        assertEquals(ReaderSearchView.Bar, viewModel.state.value.search?.view)
        assertEquals(1, viewModel.state.value.search?.current)

        viewModel.showSearchResults()
        advanceUntilIdle()
        assertEquals(ReaderSearchView.Results, viewModel.state.value.search?.view)
        assertEquals(1, viewModel.state.value.search?.current, "the hit being visited stays marked")
        assertEquals(0, session.clearSearchCalls, "reopening keeps the search")
        assertEquals(listOf(true), session.covered)

        viewModel.closeSearch()
        advanceUntilIdle()
        assertEquals(ReaderSearchView.Bar, viewModel.state.value.search?.view, "Back returns to the bar")
        assertEquals(0, session.clearSearchCalls)
        assertEquals(listOf(true), session.covered, "the page stays covered")

        viewModel.closeSearch()
        advanceUntilIdle()
        assertNull(viewModel.state.value.search)
        assertEquals(1, session.clearSearchCalls)
        assertEquals(listOf(true, false), session.covered, "closing the slim bar uncovers the page")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun searchFromSelectionStartsWithTheTrimmedQuote() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        session.showSelection(selection(text = "“A gull”."))
        advanceUntilIdle()
        assertNotNull(viewModel.annotations.value.selection)

        viewModel.searchSelection()
        advanceUntilIdle()
        val search = viewModel.state.value.search
        assertNotNull(search)
        assertEquals("A gull", search.query)
        assertEquals(listOf("A gull"), session.searchQueries)
        assertEquals(1, session.clearSelectionCalls, "the selection gives way to the search screen")
        assertNull(viewModel.annotations.value.selection)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTapWhileTheSlimSearchBarShowsClosesTheSearchWithoutTurning() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.tapResult = ReaderTap.None

        viewModel.openSearch()
        viewModel.submitSearch("Ada")
        session.emit(
            ReaderEvent.Search(
                searchSnapshot(id = 1, query = "Ada", matches = listOf(searchMatch(0), searchMatch(1))),
            ),
        )
        advanceUntilIdle()
        viewModel.openSearchResult(0)
        advanceUntilIdle()
        assertEquals(ReaderSearchView.Bar, viewModel.state.value.search?.view)

        session.tapCalls.clear()
        viewModel.onTap(0.9f, 0.5f, 320, 240)
        advanceUntilIdle()
        assertEquals(listOf(320 to 240), session.tapCalls)
        assertNull(viewModel.state.value.search, "the tap closes the search")
        assertEquals(1, session.clearSearchCalls)
        assertTrue(session.turnCalls.isEmpty(), "the tap never turns")
        assertNull(viewModel.state.value.slide)

        // Following an in-book link while the slim search bar shows also closes it.
        viewModel.openSearch()
        viewModel.submitSearch("Ada")
        session.emit(
            ReaderEvent.Search(
                searchSnapshot(id = 2, query = "Ada", matches = listOf(searchMatch(0), searchMatch(1))),
            ),
        )
        advanceUntilIdle()
        viewModel.openSearchResult(0)
        advanceUntilIdle()
        assertEquals(ReaderSearchView.Bar, viewModel.state.value.search?.view)
        session.emit(ReaderEvent.LinkJump("/ch2"))
        advanceUntilIdle()
        assertNull(viewModel.state.value.search, "a link jump closes the slim search bar")
        assertEquals(2, session.clearSearchCalls)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTurnWhileTheSlimSearchBarShowsClosesTheSearch() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        viewModel.openSearch()
        viewModel.submitSearch("Ada")
        session.emit(
            ReaderEvent.Search(
                searchSnapshot(id = 1, query = "Ada", matches = listOf(searchMatch(0), searchMatch(1))),
            ),
        )
        advanceUntilIdle()
        viewModel.openSearchResult(0)
        advanceUntilIdle()
        assertEquals(ReaderSearchView.Bar, viewModel.state.value.search?.view)

        viewModel.turn(forward = true)
        advanceUntilIdle()
        assertNull(viewModel.state.value.search, "the turn closes the search")
        assertEquals(1, session.clearSearchCalls)
        assertEquals(listOf(true), session.turnCalls, "the turn still happens")
        val slide = viewModel.state.value.slide
        assertNotNull(slide)
        viewModel.onSlideFinished(slide.id)
        advanceUntilIdle()
        assertEquals(1, viewModel.state.value.page?.page?.page)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aTapThatHitsNoLinkTurnsThePage() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.tapResult = ReaderTap.None

        viewModel.onTap(0.9f, 0.5f, 320, 240)
        advanceUntilIdle()
        assertEquals(listOf(320 to 240), session.tapCalls)
        val slide = viewModel.state.value.slide
        assertNotNull(slide)
        assertEquals(1, slide.to.page.page)
        viewModel.onSlideFinished(slide.id)
        advanceUntilIdle()
        assertEquals(1, viewModel.state.value.page?.page?.page)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aQuickSecondTapIsNotLost() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.tapResult = ReaderTap.None

        viewModel.onTap(0.9f, 0.5f, 320, 240)
        viewModel.onTap(0.9f, 0.5f, 320, 240)
        advanceUntilIdle()
        assertEquals(2, session.tapCalls.size, "both taps were decided in order")
        val slide = viewModel.state.value.slide
        assertNotNull(slide)
        assertEquals(2, slide.to.page.page, "the second tap turned the page too")
        viewModel.onSlideFinished(slide.id)
        advanceUntilIdle()
        assertEquals(2, viewModel.state.value.page?.page?.page)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun backWhileAJumpCanBeUndoneReturnsInsteadOfLeaving() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.backAvailable = true
        session.returnHistoryState = ReturnHistory(places = 1, page = 0, label = "1", turns = 0)
        session.emit(ReaderEvent.Back(canGoBack = true))
        advanceUntilIdle()
        assertTrue(viewModel.state.value.canGoBack)

        viewModel.onSystemBack()
        advanceUntilIdle()
        assertEquals(1, session.goBackCalls)
        assertFalse(session.closed, "Back returned to the page it left instead of leaving the book")
        assertTrue(viewModel.state.value.visible)
        assertFalse(viewModel.state.value.canGoBack)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anotherDevicesPositionStaysOfferedUntilTheSessionSaysOtherwise() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        viewModel.goToSyncOffer()
        viewModel.dismissSyncOffer()
        advanceUntilIdle()
        assertTrue(session.syncAnswers.isEmpty(), "nothing is offered")

        val offer = ReaderSyncOffer(SyncOfferForm.Card, "Kindle", 1_700_000_000, 5_000, "62", "43")
        session.emit(ReaderEvent.SyncOffer(offer))
        advanceUntilIdle()
        assertEquals(offer, viewModel.state.value.syncOffer)
        viewModel.onTouched()
        viewModel.goToSyncOffer()
        viewModel.dismissSyncOffer()
        advanceUntilIdle()
        assertEquals(1, session.touches)
        assertEquals(listOf("accept", "dismiss"), session.syncAnswers)
        assertEquals(offer, viewModel.state.value.syncOffer, "the session decides when it is gone")

        viewModel.leave()
        advanceUntilIdle()
        assertNull(viewModel.state.value.syncOffer, "another book has its own")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun systemBackAnswersTheQuestionCardAndKeepsOrdinaryBackForTheOthers() = runTest(dispatcher) {
        val offer = ReaderSyncOffer(SyncOfferForm.Card, "Kindle", 1_700_000_000, 5_000, "62", "43")
        // The question card: Back is Stay here and the book stays open.
        run {
            val core = FakeVersoCore()
            val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
            val session = open(core, viewModel)
            advanceUntilIdle()
            session.emit(ReaderEvent.SyncOffer(offer))
            advanceUntilIdle()
            viewModel.onSystemBack()
            advanceUntilIdle()
            assertEquals(listOf("dismiss"), session.syncAnswers)
            assertFalse(session.closed)
            assertTrue(viewModel.state.value.visible)
            viewModel.viewModelScope.cancel()
        }
        // A pill and a move notice keep Back's ordinary meaning: Return when
        // there is somewhere to return to, never answering the offer.
        for (form in listOf(SyncOfferForm.Pill, SyncOfferForm.Moved)) {
            val core = FakeVersoCore()
            val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
            val session = open(core, viewModel)
            advanceUntilIdle()
            session.backAvailable = true
            session.returnHistoryState = ReturnHistory(places = 1, page = 0, label = "1", turns = 0)
            session.emit(ReaderEvent.Back(canGoBack = true))
            advanceUntilIdle()
            session.emit(ReaderEvent.SyncOffer(offer.copy(form = form)))
            advanceUntilIdle()
            viewModel.onSystemBack()
            advanceUntilIdle()
            assertEquals(1, session.goBackCalls, "$form: Back returned to the page before")
            assertTrue(session.syncAnswers.isEmpty(), "$form: ordinary Back doesn't answer")
            assertFalse(session.closed)
            viewModel.viewModelScope.cancel()
        }
        // Without a way back, Back on a pill leaves the book without answering.
        run {
            val core = FakeVersoCore()
            val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
            val session = open(core, viewModel)
            advanceUntilIdle()
            session.emit(ReaderEvent.SyncOffer(offer.copy(form = SyncOfferForm.Pill)))
            advanceUntilIdle()
            viewModel.onSystemBack()
            advanceUntilIdle()
            assertTrue(session.syncAnswers.isEmpty(), "leaving leaves the offer for the next open")
            assertTrue(session.closed)
            assertFalse(viewModel.state.value.visible)
            viewModel.viewModelScope.cancel()
        }
    }

    @Test
    fun aSyncOfferNeverChangesThePageLayoutOrPlace() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        val before = viewModel.state.value
        val offer = ReaderSyncOffer(SyncOfferForm.Card, "Kindle", 1_700_000_000, 5_000, "62", "43")
        session.emit(ReaderEvent.SyncOffer(offer))
        advanceUntilIdle()
        val after = viewModel.state.value
        assertEquals(offer, after.syncOffer)
        assertEquals(before.layout, after.layout)
        assertEquals(before.page?.page, after.page?.page)
        assertEquals(before.returnHistory, after.returnHistory)
        assertTrue(session.sizes.isEmpty(), "the overlay asked for no new layout")
        viewModel.viewModelScope.cancel()
    }

    private val heard = ReaderHandoff("audio", HandoffMatch.Chapter, "Two", 5_000, "3", "1")

    /** Opens a book whose audiobook is at [heard]. */
    private fun TestScope.openLinked(
        core: FakeVersoCore,
        viewModel: ReaderViewModel,
        startPosition: String? = null,
    ): FakeReaderSession {
        core.onReader = { it.handoffOffer = heard }
        viewModel.open("book", screen, startPosition = startPosition)
        advanceUntilIdle()
        return core.reader.value as FakeReaderSession
    }

    @Test
    fun theAudiobooksPlaceIsOfferedAndOnlyTakenWhenAsked() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openLinked(core, viewModel)
        assertEquals(listOf(false), session.handoffAsks)
        assertEquals(ReaderHandoffOffer(heard, SyncOfferForm.Card), viewModel.state.value.handoff)
        assertEquals(0 to 0, viewModel.state.value.page?.page?.page to session.handoffsAccepted, "nothing moved")
        viewModel.onSystemBack()
        advanceUntilIdle()
        assertNull(viewModel.state.value.handoff)
        assertTrue(!session.closed && session.handoffsAccepted == 0, "Back stays here")

        // Coming from the audiobook it is asked for again, over the same session.
        viewModel.open("book", screen, switching = true)
        advanceUntilIdle()
        assertEquals(listOf(false, true), session.handoffAsks)
        session.backAvailable = true
        session.returnHistoryState = ReturnHistory(places = 1, page = 0, label = "1", turns = 0)
        viewModel.goToHandoff()
        session.emit(ReaderEvent.Back(canGoBack = true))
        advanceUntilIdle()
        assertNull(viewModel.state.value.handoff)
        assertEquals(1, session.handoffsAccepted)
        assertEquals("1", viewModel.state.value.returnHistory.label, "the way back is offered")
        viewModel.goBack()
        advanceUntilIdle()
        assertEquals(1, session.goBackCalls)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun storytellerSyncOfferAcceptDismissAndSignOutCancellationWorkInReader() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.storyteller.setup.value = app.versoreader.shared.core.StorytellerSetup(
            address = "https://st.example",
            signedIn = true,
        )
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openLinked(core, viewModel)
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.handoff)

        // Incoming Storyteller sync offer defers companion handoff.
        val offer = ReaderSyncOffer(SyncOfferForm.Card, "Storyteller", 1_700_000_000, 5_000, "62", "43")
        session.emit(ReaderEvent.SyncOffer(offer))
        advanceUntilIdle()
        assertEquals(offer, viewModel.state.value.syncOffer)
        assertNull(viewModel.state.value.handoff, "sync offer takes priority over handoff")

        // Accepting asks the session to jump and offers Return pill once the session reports Back.
        session.backAvailable = true
        session.returnHistoryState = ReturnHistory(places = 1, page = 0, label = "43", turns = 0)
        viewModel.goToSyncOffer()
        session.emit(ReaderEvent.Back(canGoBack = true))
        session.emit(ReaderEvent.SyncOffer(null))
        advanceUntilIdle()
        assertEquals(listOf("accept"), session.syncAnswers)
        assertNull(viewModel.state.value.syncOffer)
        assertEquals("43", viewModel.state.value.returnHistory.label)

        // Dismissing sends false to the session.
        session.emit(ReaderEvent.SyncOffer(offer))
        advanceUntilIdle()
        viewModel.dismissSyncOffer()
        session.emit(ReaderEvent.SyncOffer(null))
        advanceUntilIdle()
        assertEquals(listOf("accept", "dismiss"), session.syncAnswers)

        // Storyteller sign-out cancels an in-flight Storyteller sync offer, but leaves KOSync offers intact.
        session.emit(ReaderEvent.SyncOffer(offer))
        advanceUntilIdle()
        assertEquals(offer, viewModel.state.value.syncOffer)
        core.storyteller.signOut()
        advanceUntilIdle()
        assertNull(viewModel.state.value.syncOffer)

        // Non-Storyteller (KOSync) offer is untouched by Storyteller sign-out.
        core.storyteller.setup.value = app.versoreader.shared.core.StorytellerSetup(
            address = "https://st.example",
            signedIn = true,
        )
        advanceUntilIdle()
        val kosync = ReaderSyncOffer(SyncOfferForm.Card, "Kindle", 1_700_000_000, 5_000, "62", "43")
        session.emit(ReaderEvent.SyncOffer(kosync))
        advanceUntilIdle()
        core.storyteller.signOut()
        advanceUntilIdle()
        assertEquals(kosync, viewModel.state.value.syncOffer)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aLateHandoffDoesNotInterruptReadingOn() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val gate = CompletableDeferred<Unit>()
        core.onReader = {
            it.handoffOffer = heard
            it.beforeHandoff = { gate.await() }
        }
        viewModel.open("book", screen)
        advanceUntilIdle()
        viewModel.turn(forward = true)
        advanceUntilIdle()
        viewModel.endSlide()
        advanceUntilIdle()
        gate.complete(Unit)
        advanceUntilIdle()
        assertNull(viewModel.state.value.handoff)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun readingOnAnswersTheAudiobooksPlaceAndAChosenPassageAsksForNone() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openLinked(core, viewModel)
        assertNotNull(viewModel.state.value.handoff)

        // A new layout only numbers the pages anew.
        val again = heard.copy(label = "5", fromLabel = "2")
        session.handoffOffer = again
        viewModel.onTouched()
        session.layout.value = session.layout.value!!.copy(generation = 2)
        session.page.value = session.pageAt(1)
        advanceUntilIdle()
        assertEquals(ReaderHandoffOffer(again, SyncOfferForm.Card), viewModel.state.value.handoff)

        viewModel.turn(forward = true)
        advanceUntilIdle()
        viewModel.endSlide()
        advanceUntilIdle()
        assertNull(viewModel.state.value.handoff)
        assertEquals(0, session.handoffsAccepted)
        viewModel.leave()
        advanceUntilIdle()

        val passage = openLinked(core, viewModel, startPosition = "/p[3]")
        assertTrue(passage.handoffAsks.isEmpty())
        viewModel.open("book", screen, switching = true)
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.handoff)
        viewModel.jumpToPassage("/p[3]")
        assertNull(viewModel.state.value.handoff)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anotherDevicesPositionIsAnsweredBeforeTheAudiobooksPlaceIsAskedFor() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = openLinked(core, viewModel)
        assertNotNull(viewModel.state.value.handoff)
        fun device(form: SyncOfferForm) = ReaderEvent.SyncOffer(ReaderSyncOffer(form, "Kindle", 0, 5_000, "62", "43"))
        session.emit(device(SyncOfferForm.Card))
        advanceUntilIdle()
        assertNull(viewModel.state.value.handoff, "it gives way")
        assertEquals(1, session.handoffAsks.size)

        viewModel.onTouched()
        viewModel.goToSyncOffer()
        session.emit(ReaderEvent.SyncOffer(null))
        advanceUntilIdle()
        assertEquals(listOf(false, false), session.handoffAsks, "against the place the reader has now")
        assertEquals(SyncOfferForm.Card, viewModel.state.value.handoff?.form)

        // Read past instead, it leaves a pill: no card comes over what is being read.
        session.emit(device(SyncOfferForm.Pill))
        advanceUntilIdle()
        viewModel.onTouched()
        session.emit(ReaderEvent.SyncOffer(null))
        advanceUntilIdle()
        assertEquals(SyncOfferForm.Pill, viewModel.state.value.handoff?.form)

        viewModel.dismissHandoff()
        session.emit(device(SyncOfferForm.Pill))
        session.emit(ReaderEvent.SyncOffer(null))
        advanceUntilIdle()
        assertNull(viewModel.state.value.handoff, "answered already")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theAudiobookToSwitchToFollowsTheLinkAndItsFile() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        openLinked(core, viewModel)
        assertNull(viewModel.state.value.audiobook)
        fun link(available: Boolean) {
            core.companions.books["audio"] = BookItem(
                id = "audio", title = "", authors = "", series = "", seriesIndex = "", seriesNumber = "",
                format = "M4B", coverKey = null, available = available,
            )
            core.companions.pairs.value = listOf(CompanionPair("book", "audio", auto = available))
        }
        link(available = true)
        advanceUntilIdle()
        assertEquals("audio", viewModel.state.value.audiobook)
        assertNotNull(viewModel.state.value.handoff)
        link(available = false)
        advanceUntilIdle()
        assertNull(viewModel.state.value.audiobook, "its file is missing")
        assertNull(viewModel.state.value.handoff)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anExternalLinkAsksBeforeOpening() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val opener = FakeLinkOpener()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), opener)
        val session = open(core, viewModel)
        advanceUntilIdle()

        session.emit(ReaderEvent.ExternalLink("https://example.com/"))
        advanceUntilIdle()
        assertEquals("https://example.com/", viewModel.state.value.externalLink)
        assertTrue(opener.opened.isEmpty(), "nothing opens before the reader confirms")
        assertEquals(listOf(true), session.covered)

        viewModel.openExternalLink()
        advanceUntilIdle()
        assertNull(viewModel.state.value.externalLink)
        assertEquals(listOf("https://example.com/"), opener.opened)
        assertEquals(listOf(true, false), session.covered)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun copyingTheLinkDoesNotOpenIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val opener = FakeLinkOpener()
        val sharing = FakeSharing()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), sharing, opener)
        val session = open(core, viewModel)
        advanceUntilIdle()

        session.emit(ReaderEvent.ExternalLink("https://example.com/"))
        advanceUntilIdle()
        viewModel.copyExternalLink()
        advanceUntilIdle()
        assertEquals(listOf("https://example.com/"), sharing.copied)
        assertTrue(opener.opened.isEmpty(), "copying never opens the link")
        assertNull(viewModel.state.value.externalLink)
        assertEquals(listOf(true, false), session.covered)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFootnoteOpensOverItsMarkerAndGoToNoteJumps() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.tapResult = ReaderTap.Link
        viewModel.onTap(0.5f, 0.5f, 150, 250)
        advanceUntilIdle()

        session.emit(
            ReaderEvent.Footnote(ReaderFootnote("1", listOf("First note."), "/notes/1")),
        )
        advanceUntilIdle()
        val footnote = viewModel.state.value.footnote
        assertNotNull(footnote)
        assertEquals(150, footnote.markerX)
        assertEquals(250, footnote.markerY)
        assertEquals("/notes/1", footnote.footnote.targetPosition)

        viewModel.goToFootnote()
        advanceUntilIdle()
        assertEquals(listOf("/notes/1"), session.positions)
        assertNull(viewModel.state.value.footnote)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun dismissingTheFootnoteDoesNotJumpOrLeaveAWayBack() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.tapResult = ReaderTap.Link
        viewModel.onTap(0.5f, 0.5f, 150, 250)
        advanceUntilIdle()
        session.emit(ReaderEvent.Footnote(ReaderFootnote("1", listOf("First note."), "/notes/1")))
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.footnote)

        // Back closes the popup without moving the page or leaving a way back.
        viewModel.onSystemBack()
        advanceUntilIdle()
        assertNull(viewModel.state.value.footnote)
        assertTrue(session.jumps.isEmpty(), "dismissing the note doesn't jump")
        assertEquals(0, session.goBackCalls)
        assertFalse(session.closed)
        assertFalse(viewModel.state.value.canGoBack, "a dismissed note adds no place to return to")

        // Nothing covers the page now, so Back leaves the book.
        viewModel.onSystemBack()
        advanceUntilIdle()
        assertTrue(session.closed)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun holdingAnImageOpensTheViewerAndClosingFreesIt() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val decoder = FakePageDecoder()
        decoder.imageDecodeResult = PageBitmap(FakeImageBitmap())
        val viewModel = ReaderViewModel(core, decoder, FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.inspectImageResult = true

        viewModel.startSelection(120, 200)
        advanceUntilIdle()
        assertEquals(listOf(120 to 200), session.imageInspections)
        assertTrue(session.selectionStarts.isEmpty(), "a long press on a picture doesn't select text")
        assertEquals(ReaderImageViewer.Loading, viewModel.state.value.viewer)
        assertEquals(listOf(true), session.covered)

        session.emit(ReaderEvent.Image(ReaderImage(1, 1, byteArrayOf(0, 0, 0, -1))))
        advanceUntilIdle()
        assertEquals(1, decoder.imageDecodes)
        val shown = viewModel.state.value.viewer
        assertTrue(shown is ReaderImageViewer.Shown)
        val bitmap = checkNotNull(shown.bitmap)

        // A rotation lays the book out again; the picture stays.
        val next = session.layout.value!!.generation + 1
        session.layout.value = session.layout.value!!.copy(generation = next)
        advanceUntilIdle()
        assertEquals(shown, viewModel.state.value.viewer)

        viewModel.closeViewer()
        advanceUntilIdle()
        assertNull(viewModel.state.value.viewer)
        // Compose may still draw the bitmap this frame: it is freed once the overlay leaves.
        assertEquals(0, decoder.releasedImages)
        viewModel.onViewerImageDisposed(bitmap)
        assertEquals(1, decoder.releasedImages)
        viewModel.onViewerImageDisposed(bitmap)
        assertEquals(1, decoder.releasedImages)
        assertEquals(listOf(true, false), session.covered)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anAppScreenOverTheReaderKeepsItCovered() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        viewModel.toggleBars()
        viewModel.setAppScreenCovered(true)
        viewModel.toggleBars()
        assertFalse(viewModel.state.value.barsVisible)
        assertEquals(listOf(true), session.covered, "the Dictionaries screen still covers the page")

        viewModel.setAppScreenCovered(false)
        assertEquals(listOf(true, false), session.covered)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aBookThatLeavesTheLibraryUnderAnAppScreenClosesTheReader() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val book = BookItem(
            id = "book", title = "Dune", authors = "", series = "", seriesIndex = "",
            seriesNumber = "", format = "epub", coverKey = null, available = true,
        )
        core.library.librarySnapshot.value = LibrarySnapshot(1, partial = false, cached = false, books = listOf(book))
        open(core, viewModel)
        advanceUntilIdle()

        viewModel.setAppScreenCovered(true)
        viewModel.setAppScreenCovered(false)
        advanceUntilIdle()
        assertTrue(viewModel.state.value.visible)

        viewModel.setAppScreenCovered(true)
        core.library.librarySnapshot.value =
            LibrarySnapshot(2, partial = false, cached = false, books = listOf(book.copy(available = false)))
        viewModel.setAppScreenCovered(false)
        advanceUntilIdle()
        assertFalse(viewModel.state.value.visible)
        assertNull(viewModel.requestedBookId)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun anExternalLinkWithoutAnAppShowsAMessage() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val opener = FakeLinkOpener(result = false)
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing(), opener)
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.emit(ReaderEvent.ExternalLink("mailto:reader@example.com"))
        advanceUntilIdle()
        viewModel.openExternalLink()
        advanceUntilIdle()
        assertEquals(listOf("mailto:reader@example.com"), opener.opened)
        assertEquals(ReaderMessage.ExternalLinkFailed, viewModel.state.value.notice?.message)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFailedImageClosesTheViewerWithAMessage() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.inspectImageResult = true
        viewModel.startSelection(120, 200)
        advanceUntilIdle()
        assertEquals(ReaderImageViewer.Loading, viewModel.state.value.viewer)

        session.emit(ReaderEvent.ImageFailed("bad picture"))
        advanceUntilIdle()
        assertNull(viewModel.state.value.viewer)
        assertEquals(ReaderMessage.ImageFailed, viewModel.state.value.notice?.message)
        viewModel.viewModelScope.cancel()
    }

    private fun lookupResult(id: Long, query: String, dictionary: String = "Alpha") = LookupResult(
        requestId = id,
        query = query,
        state = LookupState.Found,
        complete = true,
        preparing = null,
        dictionary = LookupDictionary(
            id = dictionary,
            name = dictionary,
            baseForms = null,
            entries = listOf(LookupEntry(query, emptyList())),
        ),
        matches = listOf(
            LookupMatch("Alpha", "Alpha", query, listOf(query)),
            LookupMatch("Beta", "Beta", query, listOf(query)),
        ),
        error = null,
    )

    @Test
    fun aLookupForANewWordDropsTheOldResult() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        session.showSelection(selection("cat"))
        advanceUntilIdle()
        viewModel.lookupSelection()
        advanceUntilIdle()
        assertEquals(listOf("cat"), core.dictionaries.lookups)
        assertEquals("cat", viewModel.annotations.value.selection?.text, "the selection stays under the card")
        assertNull(viewModel.state.value.lookup?.result, "searching until the core answers")
        core.dictionaries.lookupResults.emit(lookupResult(1, "cat"))
        advanceUntilIdle()
        assertEquals("cat", viewModel.state.value.lookup?.result?.query)

        session.showSelection(selection("dog"))
        advanceUntilIdle()
        viewModel.lookupSelection()
        advanceUntilIdle()
        assertEquals("dog", viewModel.state.value.lookup?.query)
        assertNull(viewModel.state.value.lookup?.result, "the old definition is gone at once")
        core.dictionaries.lookupResults.emit(lookupResult(1, "cat"))
        advanceUntilIdle()
        assertNull(viewModel.state.value.lookup?.result, "a late answer for the old word is ignored")
        core.dictionaries.lookupResults.emit(lookupResult(2, "dog"))
        advanceUntilIdle()
        assertEquals("dog", viewModel.state.value.lookup?.result?.query)

        viewModel.showLookupDictionary("Beta")
        advanceUntilIdle()
        assertEquals(listOf("Beta"), core.dictionaries.shownDictionaries)

        // The dictionaries stopped since: the word is looked up again, once, and then opened in Beta.
        core.dictionaries.lostShows = 1
        viewModel.showLookupDictionary("Beta")
        advanceUntilIdle()
        assertEquals(listOf("cat", "dog", "dog"), core.dictionaries.lookups)
        assertEquals(List(3) { "Beta" }, core.dictionaries.shownDictionaries)
        assertEquals(LookupState.Found, viewModel.state.value.lookup?.result?.state)
        core.dictionaries.lostShows = 2
        viewModel.showLookupDictionary("Beta")
        advanceUntilIdle()
        assertEquals(4, core.dictionaries.lookups.size)
        assertEquals(LookupState.Error, viewModel.state.value.lookup?.result?.state, "not tried for ever")

        viewModel.onSystemBack()
        assertNull(viewModel.state.value.lookup)
        assertNull(viewModel.annotations.value.selection, "closing the card clears the selection")
        advanceUntilIdle()
        assertEquals(1, core.dictionaries.lookupCancels, "closing the card cancels the core's lookup")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun followedEntriesAndTypedWordsGoBackOneByOneAndLeaveTheSelection() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.showSelection(selection("boats"))
        advanceUntilIdle()
        viewModel.lookupSelection()
        advanceUntilIdle()
        core.dictionaries.lookupResults.emit(lookupResult(1, "boats"))
        advanceUntilIdle()
        viewModel.showLookupDictionary("Beta")
        core.dictionaries.lookupResults.emit(lookupResult(1, "boats", "Beta"))
        advanceUntilIdle()
        viewModel.setLookupFull(true)
        viewModel.lookupText("water")
        advanceUntilIdle()
        viewModel.editLookup(true)
        viewModel.lookupText("  salt   water ")
        advanceUntilIdle()
        val lookup = { viewModel.state.value.lookup }
        assertEquals("salt water", lookup()?.query)
        assertFalse(lookup()!!.editing)
        assertEquals(listOf("boats"), core.dictionaries.selectedLookups, "only the held word brings its phrase")
        assertEquals("boats", viewModel.annotations.value.selection?.text)

        // The system closes the keyboard itself; what was typed stays on the card.
        viewModel.editLookup(true)
        viewModel.draftLookup("sal")
        viewModel.setLookupFull(false)
        viewModel.setLookupFull(true)
        assertEquals("sal", lookup()?.draft)
        viewModel.onSystemBack()
        assertEquals("water", lookup()?.query, "the next Back goes to the entry before")
        assertFalse(lookup()!!.editing)
        assertNull(lookup()?.draft)
        viewModel.onSystemBack()
        assertEquals("boats", lookup()?.query)
        assertEquals("Beta", lookup()?.result?.dictionary?.id, "its definition shows at once")
        core.dictionaries.shownDictionaries.clear()
        advanceUntilIdle()
        core.dictionaries.lookupResults.emit(lookupResult(core.dictionaries.nextLookupId, "boats"))
        advanceUntilIdle()
        assertEquals(listOf("Beta"), core.dictionaries.shownDictionaries, "and the dictionary picked for it opens again")
        assertEquals("Beta", lookup()?.result?.dictionary?.id)
        assertTrue(lookup()!!.full, "following, typing and going back keep the height")
        viewModel.onSystemBack()
        assertFalse(lookup()!!.full, "the full height goes before the card")

        viewModel.lookupText("boat")
        viewModel.lookupText("ship")
        assertTrue(lookup()!!.changed)
        viewModel.restoreLookup()
        assertEquals("boats", lookup()?.query)
        assertFalse(lookup()!!.changed)
        viewModel.lookupText("boat")
        viewModel.noteLookup()
        val target = viewModel.annotations.value.noteEditor?.target as ReaderNoteTarget.NewHighlight
        assertEquals("boats", target.quotation, "Note keeps the selected text")

        viewModel.cancelNote()
        session.showSelection(selection("gull"))
        advanceUntilIdle()
        viewModel.lookupSelection()
        viewModel.setLookupFull(true)
        session.showSelection(selection("tern"))
        advanceUntilIdle()
        viewModel.lookupSelection()
        assertFalse(lookup()!!.full, "a new word starts at the normal height")
        viewModel.onSystemBack()
        assertNull(lookup())
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theCardWaitsForTheDictionariesPageAndLooksItsWordUpAgain() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.showSelection(selection("cat"))
        advanceUntilIdle()
        viewModel.lookupSelection()
        advanceUntilIdle()
        val missing = lookupResult(1, "cat")
            .copy(state = LookupState.NoDictionaries, dictionary = null, matches = emptyList())
        core.dictionaries.lookupResults.emit(missing)
        advanceUntilIdle()

        viewModel.manageDictionaries()
        session.dictionarySetId = "at-sea"
        advanceUntilIdle()
        assertEquals(listOf("cat"), core.dictionaries.lookups, "nothing is looked up behind the page")
        viewModel.setAppScreenCovered(false)
        advanceUntilIdle()
        assertEquals(listOf("cat", "cat"), core.dictionaries.lookups)
        assertEquals("at-sea", viewModel.state.value.lookup?.groupId, "a group chosen there shows on the card")
        core.dictionaries.lookupResults.emit(lookupResult(2, "cat"))
        advanceUntilIdle()
        assertEquals(LookupState.Found, viewModel.state.value.lookup?.result?.state)
        assertEquals("cat", viewModel.annotations.value.selection?.text)

        viewModel.chooseLookupGroup(null)
        advanceUntilIdle()
        assertEquals(listOf<String?>(null), session.dictionarySetCalls)
        assertEquals(3, core.dictionaries.lookups.size, "another group is asked for the same word")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aSingleWordLongPressOpensTheCardAndADragStillGivesTheMenu() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        session.updateAnnotations(snapshot(emptyList()))
        advanceUntilIdle()

        viewModel.startSelection(120, 200)
        advanceUntilIdle()
        viewModel.dragSelection(124, 203)
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        assertEquals(listOf("word"), core.dictionaries.lookups)
        assertEquals(listOf("word"), core.dictionaries.selectedLookups, "a held word may match the phrase around it")
        assertFalse(viewModel.annotations.value.selectionMenu, "the card replaces the menu")
        assertEquals("word", viewModel.annotations.value.selection?.text)

        viewModel.highlightLookup()
        advanceUntilIdle()
        assertNull(viewModel.state.value.lookup, "Highlight closes the card")
        assertEquals(1, session.highlightSelectionCalls.size)

        core.dictionaries.lookups.clear()
        viewModel.startSelection(120, 200)
        advanceUntilIdle()
        viewModel.dragSelection(220, 200)
        viewModel.endSelectionTouch()
        advanceUntilIdle()
        assertTrue(core.dictionaries.lookups.isEmpty(), "a dragged passage waits for the menu")
        assertNull(viewModel.state.value.lookup)
        assertTrue(viewModel.annotations.value.selectionMenu)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun readerOpensInDarkModeAndChangesModeWithoutSavingSettings() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.settings.phoneSettings = core.settings.phoneSettings.copy(theme = Theme.Sepia, themeDark = Theme.Black)
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())

        viewModel.open("book", screen, appDark = true)
        advanceUntilIdle()
        val session = core.reader.value as FakeReaderSession
        assertTrue(session.openedAppDark)
        assertTrue(viewModel.state.value.appDark)
        assertEquals(Theme.Black, viewModel.state.value.paper)
        assertTrue(session.appDarkChanges.isEmpty())

        // Changing the theme in dark mode edits themeDark, not theme.
        viewModel.setTheme(Theme.Dark)
        advanceUntilIdle()
        assertEquals(Theme.Sepia, core.settings.phoneSettings.theme)
        assertEquals(Theme.Dark, core.settings.phoneSettings.themeDark)
        assertEquals(1, session.settingsChanges)
        val updatesAfterQuickControl = core.settings.updates.size

        // Switching to light mode passes the change without saving settings.
        viewModel.setAppDark(false)
        viewModel.setAppDark(false)
        advanceUntilIdle()
        assertEquals(listOf(false), session.appDarkChanges)
        assertFalse(viewModel.state.value.appDark)
        assertEquals(Theme.Sepia, viewModel.state.value.paper)
        assertEquals(updatesAfterQuickControl, core.settings.updates.size)
        viewModel.viewModelScope.cancel()

        // A recreated model adopting the live session waits for the app mode, then syncs it.
        val recreated = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        advanceUntilIdle()
        assertEquals(listOf(false), session.appDarkChanges, "adopting does not push a default light mode")
        recreated.setAppDark(true)
        advanceUntilIdle()
        assertEquals(listOf(false, true), session.appDarkChanges)
        assertTrue(recreated.state.value.appDark)
        assertEquals(Theme.Dark, recreated.state.value.paper)
        recreated.viewModelScope.cancel()
    }

    @Test
    fun appDarkChangeWaitsForSelectionNoteAndSearch() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.settings.phoneSettings = core.settings.phoneSettings.copy(theme = Theme.Light, themeDark = Theme.Dark)
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        // 1. Wait while a selection is open.
        viewModel.startSelection(120, 200)
        advanceUntilIdle()
        assertNotNull(viewModel.annotations.value.selection)
        viewModel.setAppDark(true)
        advanceUntilIdle()
        assertTrue(session.appDarkChanges.isEmpty(), "waits during selection")
        assertFalse(viewModel.state.value.appDark, "paper stays matched to the rendered page")
        viewModel.dismissSelection()
        advanceUntilIdle()
        assertEquals(listOf(true), session.appDarkChanges, "applies once selection closes")
        assertTrue(viewModel.state.value.appDark)

        // 2. Wait while a note editor is open; switching back before close skips the change.
        viewModel.startSelection(120, 200)
        advanceUntilIdle()
        viewModel.openSelectionNote()
        advanceUntilIdle()
        assertNotNull(viewModel.annotations.value.noteEditor)
        viewModel.setAppDark(false)
        advanceUntilIdle()
        assertEquals(listOf(true), session.appDarkChanges, "waits during note")
        viewModel.setAppDark(true)
        viewModel.cancelNote()
        advanceUntilIdle()
        assertEquals(listOf(true), session.appDarkChanges, "returning to current mode skips relayout")

        // 3. Wait while search is open.
        viewModel.openSearch()
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.search)
        viewModel.setAppDark(false)
        advanceUntilIdle()
        assertEquals(listOf(true), session.appDarkChanges, "waits during search")
        viewModel.closeSearch()
        advanceUntilIdle()
        assertEquals(listOf(true, false), session.appDarkChanges, "applies once search closes")
        assertFalse(viewModel.state.value.appDark)
        assertTrue(core.settings.updates.isEmpty(), "mode changes never save settings")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun footerCycleChangesOneSideAtATimeAndChromeEventsReachTheUi() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        assertEquals(app.versoreader.shared.settings.ReaderBarField.Chapter, viewModel.state.value.settings?.footerLeftField)
        assertEquals(app.versoreader.shared.settings.ReaderBarField.ChapterTime, viewModel.state.value.settings?.footerRightField)
        val before = session.settingsChanges

        viewModel.cycleFooter(left = true)
        advanceUntilIdle()
        assertEquals(
            app.versoreader.shared.settings.ReaderBarField.ChapterTime,
            core.settings.phoneSettings.footerLeftField,
        )
        assertEquals(
            app.versoreader.shared.settings.ReaderBarField.ChapterTime,
            core.settings.phoneSettings.footerRightField,
            "cycling the left side leaves the right alone",
        )
        assertTrue(session.settingsChanges > before)

        viewModel.cycleFooter(left = false)
        advanceUntilIdle()
        assertEquals(
            app.versoreader.shared.settings.ReaderBarField.ChapterTime,
            core.settings.phoneSettings.footerLeftField,
        )
        assertEquals(
            app.versoreader.shared.settings.ReaderBarField.PagesLeftInChapter,
            core.settings.phoneSettings.footerRightField,
        )

        val chrome = ReaderChrome(
            generation = 1,
            title = "Book",
            authors = "Author",
            chapter = "One",
            page = 0,
            pages = 10,
            pageLabel = "1",
            pageTotalLabel = "1 / 10",
            chapterPage = 1,
            chapterPages = 10,
            pagesLeftChapter = 9,
            pagesLeftBook = 9,
            chapterMinutes = 14,
            bookMinutes = 14,
            percent = 0,
            bookProgress = 0,
            chapterProgress = 0,
            ticks = emptyList(),
        )
        session.emit(ReaderEvent.Chrome(chrome))
        advanceUntilIdle()
        assertEquals(chrome, viewModel.state.value.chrome)
        // A chrome event for another layout generation is stale and dropped.
        val stale = chrome.copy(generation = 99, pageLabel = "stale")
        session.emit(ReaderEvent.Chrome(stale))
        advanceUntilIdle()
        assertEquals(chrome, viewModel.state.value.chrome)

        viewModel.showControls()
        assertTrue(viewModel.state.value.barsVisible)
        viewModel.toggleBars()
        assertFalse(viewModel.state.value.barsVisible)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun goToUsesTheLayoutsActiveNumberingTotal() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()
        val layout = assertNotNull(session.layout.value)
        session.layout.value = layout.copy(pages = 10, mainPages = 10, numberedPages = 12)
        advanceUntilIdle()
        assertEquals(12, viewModel.state.value.layout?.numberedPages)

        assertFalse(viewModel.goToPage("0"))
        assertFalse(viewModel.goToPage("13"), "validation uses the active numbering total")
        assertTrue(viewModel.goToPage("12"))
        advanceUntilIdle()
        assertEquals(listOf(12), session.numberedJumps)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun returnFiveTurnWindowAndJumpKinds() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        // Jump kinds: Contents and chapter arrows are Seek, passages are Passage, footnotes are Reference.
        val entry = ContentsEntry(title = "Two", level = 0, page = 4, position = "/ch2")
        session.contents.value = ReaderContents(generation = 1, pending = false, entries = listOf(entry))
        advanceUntilIdle()
        viewModel.selectContentsEntry(entry)
        viewModel.nextChapter()
        viewModel.selectAnnotation(highlight(id = "a1", start = "/hl1", end = "/hl1e"))
        session.emit(
            ReaderEvent.Footnote(
                ReaderFootnote(label = "1", paragraphs = listOf("note"), targetPosition = "/fn1"),
            ),
        )
        advanceUntilIdle()
        viewModel.goToFootnote()
        advanceUntilIdle()
        assertEquals(
            listOf(
                "/ch2" to ReaderJump.Seek,
                "/ch2" to ReaderJump.Seek,
                "/hl1" to ReaderJump.Passage,
                "/fn1" to ReaderJump.Reference,
            ),
            session.jumps,
        )

        // Back stays active through turn 5, then exits on turn 6.
        session.returnHistoryState = ReturnHistory(places = 2, page = 2, label = "3", turns = 5)
        session.emit(ReaderEvent.Back(canGoBack = true))
        advanceTimeBy(100)
        viewModel.onSystemBack()
        advanceUntilIdle()
        assertEquals(1, session.goBackCalls, "Back returns during the five-turn window")
        assertFalse(session.closed)

        // After five turns, Back exits even when controls reveal older history.
        session.returnHistoryState = ReturnHistory(places = 1, page = 0, label = "1", turns = 6)
        session.emit(ReaderEvent.Back(canGoBack = true))
        advanceTimeBy(100)
        viewModel.showControls()
        viewModel.onSystemBack()
        advanceUntilIdle()
        assertEquals(1, session.goBackCalls, "older history does not intercept Back")
        assertTrue(session.closed)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun closingReturnIsSilentAndSliderPreviewNeverSaves() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        advanceUntilIdle()

        session.returnHistoryState = ReturnHistory(places = 2, page = 4, label = "5", turns = 0)
        session.emit(ReaderEvent.Back(canGoBack = true))
        advanceTimeBy(100)
        assertEquals(2, viewModel.state.value.returnHistory.places)

        viewModel.clearReturnHistory()
        advanceTimeBy(100)
        assertEquals(1, session.clearReturnCalls)
        assertEquals(0, viewModel.state.value.returnHistory.places)
        assertNull(viewModel.state.value.notice)

        // Slider preview computes chapter/page/percent without touching the session or saving.
        val layout = assertNotNull(session.layout.value)
        val contents = ReaderContents(
            generation = layout.generation,
            pending = false,
            entries = listOf(
                ContentsEntry(title = "Opening", level = 0, page = 0, position = "/c1"),
                ContentsEntry(title = "Middle", level = 0, page = 5, position = "/c2"),
            ),
        )
        val presentedBefore = session.presented.size
        val jumpsBefore = session.progressJumps.size
        val preview = previewSliderPosition(6_000, layout, contents, chrome = null)
        assertEquals("Middle", preview.chapter)
        assertEquals(60, preview.percent)
        assertEquals(presentedBefore, session.presented.size)
        assertEquals(jumpsBefore, session.progressJumps.size)

        // Go to single-field parser accepts page or percentage and rejects out-of-range inputs.
        assertEquals(GoToTarget.Page(12), parseGoToInput("12", 50))
        assertEquals(GoToTarget.Percent(65), parseGoToInput("65%", 50))
        assertNull(parseGoToInput("0", 50))
        assertNull(parseGoToInput("51", 50))
        assertNull(parseGoToInput("101%", 50))
        assertNull(parseGoToInput("abc", 50))
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun fixedViewSheetOverridesResetsAndFollowsInvertPolarity() = runTest {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        viewModel.open("pdf-book", ReaderScreen(400, 800, 160))
        advanceUntilIdle()
        val session = assertNotNull(core.reader.value as? FakeReaderSession)
        val layout = assertNotNull(session.layout.value)
        session.layout.value = layout.copy(fixed = true, fixedView = FixedPageView())
        advanceUntilIdle()
        assertEquals(Theme.Light, viewModel.state.value.paper)

        viewModel.openViewSheet()
        assertEquals(ReaderSheet.View, viewModel.state.value.sheet)

        val inverted = FixedPageView(fit = FixedFit.Width, crop = FixedCrop.Manual, contrast = 140, invert = true)
        viewModel.setFixedView(inverted)
        advanceUntilIdle()
        assertEquals(listOf(inverted), session.fixedViewCalls)
        assertEquals(Theme.Black, viewModel.state.value.paper)
        assertTrue(viewModel.state.value.layout?.fixedCustomized == true)

        viewModel.resetFixedView()
        advanceUntilIdle()
        assertEquals(1, session.resetFixedCalls)
        assertEquals(Theme.Light, viewModel.state.value.paper)
        assertEquals(false, viewModel.state.value.layout?.fixedCustomized)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun fixedZoomEventsAndGesturesDelegateAndRejectStaleGeneration() = runTest {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        viewModel.open("pdf-book", ReaderScreen(400, 800, 160))
        advanceUntilIdle()
        val session = assertNotNull(core.reader.value as? FakeReaderSession)
        val layout = assertNotNull(session.layout.value)
        session.layout.value = layout.copy(fixed = true, fixedView = FixedPageView(fit = FixedFit.Zoom, zoom = 220))
        advanceUntilIdle()

        val stale = app.versoreader.shared.core.FixedViewport(
            generation = layout.generation - 1,
            page = 0,
            baseScale = 1f,
            scale = 2.2f,
            pageWidth = 880f,
            pageHeight = 1760f,
            travelX = 480f,
            travelY = 960f,
            panX = 0f,
            panY = 0f,
            cols = 2,
            rows = 3,
            viewIndex = 0,
            viewCount = 6,
            zoom = 220,
            canFitWidth = false,
            drawX = 0,
            drawY = 0,
            drawWidth = 400,
            drawHeight = 800,
        )
        session.emit(ReaderEvent.FixedViewport(stale))
        advanceUntilIdle()
        assertEquals(null, viewModel.state.value.fixedViewport)

        val current = stale.copy(generation = layout.generation, panX = 1f, viewIndex = 1)
        session.emit(ReaderEvent.FixedViewport(current))
        session.emit(ReaderEvent.FixedViewStep(page = 1, view = 2, views = 6))
        advanceUntilIdle()
        assertEquals(current, viewModel.state.value.fixedViewport)
        assertEquals(ReaderMessage.FixedViewStep, viewModel.state.value.notice?.message)
        assertEquals(
            mapOf("page" to "1", "view" to "2", "views" to "6"),
            viewModel.state.value.notice?.args,
        )

        viewModel.setFixedPan(0.5f, 0.25f)
        viewModel.doubleTapFixed(120f, 300f)
        viewModel.commitFixedPinch(100f, 200f, 110f, 210f, 1.5f)
        assertEquals(listOf(0.5f to 0.25f), session.fixedPanCalls)
        assertEquals(listOf(120f to 300f), session.fixedDoubleTapCalls)
        assertEquals(listOf(listOf(100f, 200f, 110f, 210f, 1.5f)), session.fixedPinchCalls)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun goingPastTheEndAsksForFinishUntilTheReaderMovesOn() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        session.emit(ReaderEvent.EndReached(notesFollow = true))
        advanceUntilIdle()
        val request = assertNotNull(core.stats.reads.pending.singleOrNull())
        request.complete(
            StatsRead(
                index = 1, firstDay = "2026-12-22", lastDay = "2026-12-22", finishDay = "2026-12-22",
                ended = true, totals = StatsTotals(secs = 120, minutes = 2, pages = 1, wordsPerMin = null),
                sessions = 1, daysRead = 1, longestSessionSecs = 120,
            ),
        )
        advanceUntilIdle()
        val finish = assertNotNull(viewModel.state.value.finish)
        assertTrue(finish.notesFollow)
        assertTrue(finish.readLoaded, "the figures request settled")
        assertTrue(finish.nextLoaded, "the next-book request settled")
        viewModel.continueToNotes()
        assertNull(viewModel.state.value.finish)
        assertEquals(1, session.notesContinued)

        session.emit(ReaderEvent.EndReached(notesFollow = false))
        advanceUntilIdle()
        viewModel.turn(forward = false)
        assertNull(viewModel.state.value.finish)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun theFinishPagesReadsWaitForTheReadersFlush() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        val gate = CompletableDeferred<Unit>()
        session.backgroundGate = gate
        session.emit(ReaderEvent.EndReached(notesFollow = false))
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.finish)
        assertTrue(core.stats.thisReadRequests.isEmpty(), "the figures wait for the flush")
        assertTrue(core.library.nextBookIds.isEmpty(), "the next book waits for the flush")

        gate.complete(Unit)
        advanceUntilIdle()
        assertTrue(session.inBackground, "the page flushed the reader")
        assertEquals(listOf("book"), core.stats.thisReadRequests)
        assertEquals(listOf("book"), core.library.nextBookIds)
        assertTrue(viewModel.state.value.finish?.nextLoaded == true)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aReadWithoutSessionsHasNoFiguresAndOnlyKnownDays() {
        val empty = StatsRead(
            index = 1, firstDay = null, lastDay = null, finishDay = null, ended = true,
            totals = StatsTotals(secs = 0, minutes = 0, pages = 0, wordsPerMin = null),
            sessions = 0, daysRead = 0, longestSessionSecs = 0,
        )
        val bare = finishRead(empty)
        assertNull(bare.figures, "no sessions means no figures")
        assertTrue(bare.days.isEmpty(), "no known day means no dates")
        val glance = empty.copy(totals = StatsTotals(secs = 20, minutes = 0, pages = 1, wordsPerMin = null), sessions = 1)
        assertNull(finishRead(glance).figures, "a read that shows as 0 minutes has none either")

        assertEquals(listOf("2026-12-22"), finishRead(empty.copy(finishDay = "2026-12-22")).days)

        val read = finishRead(
            empty.copy(
                index = 2,
                firstDay = "2026-12-20",
                lastDay = "2026-12-22",
                finishDay = "2026-12-22",
                totals = StatsTotals(secs = 3_600, minutes = 60, pages = 42, wordsPerMin = null),
                sessions = 2,
                daysRead = 2,
            ),
        )
        assertEquals(2, read.number)
        assertEquals(listOf("2026-12-20", "2026-12-22"), read.days)
        assertEquals(ReaderFinishFigures(minutes = 60, daysRead = 2, pages = 42, averageMinutes = 30), read.figures)
    }

    @Test
    fun aFinishAnswerForAnotherBookIsIgnored() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val first = open(core, viewModel, bookId = "dune")
        first.emit(ReaderEvent.EndReached(notesFollow = false))
        advanceUntilIdle()
        val firstRequest = assertNotNull(core.stats.reads.pending.singleOrNull())

        viewModel.open("messiah", screen)
        advanceUntilIdle()
        val second = core.reader.value as FakeReaderSession
        second.emit(ReaderEvent.EndReached(notesFollow = false))
        advanceUntilIdle()
        val secondRequest = assertNotNull(core.stats.reads.pending.getOrNull(1))
        val read = StatsRead(
            index = 2, firstDay = "2026-12-21", lastDay = "2026-12-21", finishDay = "2026-12-21",
            ended = true, totals = StatsTotals(secs = 600, minutes = 10, pages = 4, wordsPerMin = null),
            sessions = 1, daysRead = 1, longestSessionSecs = 600,
        )
        secondRequest.complete(read)
        advanceUntilIdle()
        assertEquals(listOf("2026-12-21"), viewModel.state.value.finish?.read?.days)

        // The first book's answer arrives late: it must not land on this book's page.
        firstRequest.complete(read.copy(firstDay = "2026-12-20", finishDay = "2026-12-20"))
        advanceUntilIdle()
        assertEquals(listOf("2026-12-21"), viewModel.state.value.finish?.read?.days)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun markUnfinishedTakesTheFinishBackAndSaysSo() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        session.emit(ReaderEvent.EndReached(notesFollow = false))
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.finish)

        viewModel.undoFinish()
        advanceUntilIdle()
        assertNull(viewModel.state.value.finish, "the last page is back")
        assertEquals(1, session.finishUndos)
        assertEquals(ReaderMessage.FinishUndone, viewModel.state.value.notice?.message)
        assertFalse(session.inBackground, "reading goes on at the last page")

        viewModel.noticeShown(viewModel.state.value.notice!!.id)
        session.finishUndoable = false
        viewModel.undoFinish()
        advanceUntilIdle()
        assertNull(viewModel.state.value.notice, "nothing was taken back, so nothing is said")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun backFromTheFinishPageReturnsToTheLastPageWithoutUndoing() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        session.emit(ReaderEvent.EndReached(notesFollow = false))
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.finish)

        viewModel.onSystemBack()
        advanceUntilIdle()
        assertNull(viewModel.state.value.finish, "the last page is back")
        assertTrue(viewModel.state.value.visible, "the reader never left")
        assertEquals(0, session.finishUndos, "Back alone doesn't take the finish back")
        assertFalse(session.inBackground, "reading goes on at the last page")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun openingTheNextBookReplacesTheSessionWithoutLeavingTheReader() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val first = open(core, viewModel, bookId = "dune")
        first.emit(ReaderEvent.EndReached(notesFollow = false))
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.finish)

        viewModel.open("messiah", screen)
        advanceUntilIdle()
        assertTrue(first.closed, "the finished book closed")
        assertTrue(viewModel.state.value.visible, "the reader never left, so Back leads to the first book's origin")
        assertEquals("messiah", viewModel.openBookId)
        assertNull(viewModel.state.value.finish)
        viewModel.leave()
        advanceUntilIdle()
        assertFalse(viewModel.state.value.visible)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun openingTheBookAgainDropsItsFinishNotice() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val undo = FinishUndo("book", finishedAt = 200, rereadSince = 100)
        val session = open(core, viewModel)
        session.unseenFinish.value = undo
        viewModel.leave()
        advanceUntilIdle()
        assertEquals(undo, viewModel.finishNotice.value)

        open(core, viewModel)
        advanceUntilIdle()
        assertNull(viewModel.finishNotice.value)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFinishLeftWithoutItsScreenIsOfferedOnceTheBookClosed() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val undo = FinishUndo("book", finishedAt = 200, rereadSince = 100)
        val session = open(core, viewModel)
        session.unseenFinish.value = undo
        advanceUntilIdle()
        assertNull(viewModel.finishNotice.value, "the book is still open")
        viewModel.leave()
        advanceUntilIdle()
        assertEquals(undo, viewModel.finishNotice.value)
        viewModel.dismissFinishNotice()

        // While the book is open its session takes the finish back, and nothing is left to offer.
        val again = open(core, viewModel)
        again.unseenFinish.value = undo
        viewModel.undoFinish()
        advanceUntilIdle()
        viewModel.leave()
        advanceUntilIdle()
        assertEquals(1, again.finishUndos)
        assertNull(viewModel.finishNotice.value)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun readAgainArmsTheOpenOrReusedSessionBeforeAnyPageIsPresented() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        viewModel.open("book", screen, reread = true)
        advanceUntilIdle()
        val session = assertNotNull(core.reader.value as? FakeReaderSession)
        assertEquals(1, session.startRereads, "the fresh session is told to read again")
        assertEquals(listOf(0), session.startRereadAt, "before any of its pages is presented")

        // The book is still open: the live session restarts in place.
        viewModel.open("book", screen, reread = true)
        advanceUntilIdle()
        assertEquals(2, session.startRereads)
        assertSame(session, core.reader.value)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun readAgainFromTheFinishScreenLeavesItAndRestartsTheBook() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        session.emit(ReaderEvent.EndReached(notesFollow = false))
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.finish)

        viewModel.open("book", screen, reread = true)
        advanceUntilIdle()
        assertNull(viewModel.state.value.finish, "the finish page is left behind")
        assertEquals(1, session.startRereads)
        assertSame(session, core.reader.value, "the live session is reused")
        assertFalse(session.inBackground, "reading goes on")
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aFailedOpenStartsNoRereadAndChangesNothing() = runTest(dispatcher) {
        val core = FakeVersoCore()
        core.openReaderResult = OpenReaderResult.UnknownBook
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        viewModel.open("missing", screen, reread = true)
        advanceUntilIdle()
        assertNull(core.reader.value)
        assertFalse(viewModel.state.value.visible)
        assertEquals(ReaderFailure.Missing, viewModel.state.value.failure)
        viewModel.viewModelScope.cancel()
    }

    @Test
    fun aResetRefreshesTheOpenFinishPagesFigures() = runTest(dispatcher) {
        val core = FakeVersoCore()
        val viewModel = ReaderViewModel(core, FakePageDecoder(), FakeSharing())
        val session = open(core, viewModel)
        session.emit(ReaderEvent.EndReached(notesFollow = false))
        advanceUntilIdle()
        val first = assertNotNull(core.stats.reads.pending.singleOrNull())
        first.complete(
            StatsRead(
                index = 1, firstDay = "2026-12-22", lastDay = "2026-12-22", finishDay = "2026-12-22",
                ended = true, totals = StatsTotals(secs = 120, minutes = 2, pages = 1, wordsPerMin = null),
                sessions = 1, daysRead = 1, longestSessionSecs = 120,
            ),
        )
        advanceUntilIdle()
        assertNotNull(viewModel.state.value.finish?.read?.figures)

        // A reset of this book: the page asks again, and its figures go.
        core.stats.changed("book")
        advanceUntilIdle()
        assertEquals(2, core.stats.thisReadRequests.size)
        core.stats.reads.pending.last().complete(
            StatsRead(
                index = 1, firstDay = null, lastDay = null, finishDay = "2026-12-22",
                ended = true, totals = StatsTotals(0, 0, 0, null),
                sessions = 0, daysRead = 0, longestSessionSecs = 0,
            ),
        )
        advanceUntilIdle()
        assertNull(viewModel.state.value.finish?.read?.figures)
        assertTrue(viewModel.state.value.finish?.readLoaded == true)

        // A reset of another book leaves it alone.
        core.stats.changed("elsewhere")
        advanceUntilIdle()
        assertEquals(2, core.stats.thisReadRequests.size, "another book's reset asks nothing")
        viewModel.viewModelScope.cancel()
    }
}
