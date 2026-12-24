package app.versoreader.shared.core

import kotlin.random.Random
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.runBlocking
import uniffi.verso_mobile.App
import uniffi.verso_mobile.NoHandle
import uniffi.verso_mobile.PhoneSettings as RustPhoneSettings
import uniffi.verso_mobile.ReadingReset as RustReadingReset

class AndroidSettingsTest {
    /** Gives back what it was given. */
    private class Echo : App(NoHandle) {
        private lateinit var reset: RustReadingReset
        override fun updateSettings(settings: RustPhoneSettings) = settings
        override fun undoReadingReset(reset: RustReadingReset) = true.also { this.reset = reset }
        override fun resetReadingSettings() = reset
    }

    private val dispatcher = BridgeDispatcher {}
    private val app = Echo()
    private val settings = AndroidSettings(dispatcher) { app }

    @AfterTest
    fun stop() = dispatcher.shutdown()

    /** Settings that differ for each [seed]; together the seeds use every value of every choice. */
    private class Sample(private val seed: Int) {
        private val random = Random(seed)
        private fun flag() = random.nextBoolean()
        private fun number() = random.nextInt(0, 1_000)
        private fun <T> pick(values: List<T>, offset: Int = 0) = values[(seed + offset) % values.size]
        private fun bar(offset: Int) = (BarItem.entries + null).let {
            BarSettings(flag(), pick(it, offset), pick(it, offset + 1), pick(it, offset + 2))
        }

        private val typography = TypographySettings(
            font = "font $seed",
            sizePt = number() / 2f,
            weight = number(),
            contrast = number(),
            lineSpacing = number(),
            wordSpacing = number(),
            paragraphs = pick(ParagraphsMode.entries),
            spacedIndent = flag(),
            paragraphSpacing = number(),
            alignment = pick(TextAlignment.entries),
            hyphenate = flag(),
            bookStyles = flag(),
            bookMargins = flag(),
        )
        private val pageLayout = PageLayoutSettings(
            top = bar(0),
            bottom = bar(3),
            progress = pick(ProgressLineMode.entries),
            chapterMarks = flag(),
            twoPages = flag(),
            marginsSides = number(),
            marginsTop = number(),
            marginsBottom = number(),
        )
        private val fixedView = FixedPageView(
            fit = pick(FixedFit.entries),
            layout = pick(FixedLayout.entries),
            crop = pick(FixedCrop.entries),
            cropLeft = number(),
            cropTop = number(),
            cropRight = number(),
            cropBottom = number(),
            contrast = number(),
            invert = flag(),
            zoom = number(),
        )
        private val highlight = HighlightMark(pick(HighlightStyle.entries), pick(HighlightColor.entries))

        val phone = PhoneSettings(
            typography = typography,
            pageLayout = pageLayout,
            tapZones = pick(TapZone.entries),
            theme = pick(Theme.entries),
            themeDark = pick(Theme.entries, 1),
            appPalette = pick(AppearancePalette.entries),
            appMode = pick(AppearanceMode.entries),
            animations = pick(Animations.entries),
            language = "language $seed",
            firstLaunchDone = flag(),
            firstLaunchStep = pick(FirstLaunchStep.entries),
            showReadingStats = flag(),
            collectionPreviews = pick(CollectionPreviews.entries),
            stretchCovers = flag(),
            seriesBadges = flag(),
            formatBadges = flag(),
            bookmarkCorner = flag(),
            pageAnimation = flag(),
            rotation = pick(Rotation.entries),
            keepScreenOn = flag(),
            volumeButtons = flag(),
            hideNotes = flag(),
            skipHidden = flag(),
            progressScope = pick(ProgressScope.entries),
            pageNumbers = pick(PageNumberSource.entries),
            brightness = number(),
            fixedView = fixedView,
            highlight = highlight,
            largeDefinitions = flag(),
            translateLanguage = pick(listOf(null, "de")),
            translateProvider = pick(TranslationProvider.entries),
            syncAuto = flag(),
        )

        val reset = ReadingReset(
            id = seed.toLong(),
            before = ReadingSettings(
                typography = typography,
                pageLayout = pageLayout,
                theme = pick(Theme.entries),
                themeDark = pick(Theme.entries, 1),
                brightness = number(),
                tapZones = pick(TapZone.entries),
                bookmarkCorner = flag(),
                pageAnimation = flag(),
                rotation = pick(Rotation.entries),
                keepScreenOn = flag(),
                volumeButtons = flag(),
                hideNotes = flag(),
                skipHidden = flag(),
                progressScope = pick(ProgressScope.entries),
                pageNumbers = pick(PageNumberSource.entries),
                fixedView = fixedView,
                highlight = highlight,
            ),
        )
    }

    @Test
    fun everySettingAndResetCrossesTheBridgeAndBackUnchanged() = runBlocking {
        for (sample in List(32, ::Sample)) {
            assertEquals(sample.phone, settings.update(sample.phone))
            settings.undoReadingReset(sample.reset)
            assertEquals(sample.reset, settings.resetReading())
        }
    }
}
