package app.versoreader.shared.core

import kotlin.math.roundToInt
import kotlinx.coroutines.flow.StateFlow

/** The saved phone settings. Logins and keys are in [Credentials], never here. */
interface Settings {
    /** The settings as loaded or saved last; null before that. */
    val current: StateFlow<PhoneSettings?>

    /** The saved settings, resolved and normalized; null if unavailable. */
    suspend fun load(): PhoneSettings?

    /** Saves [settings] and returns the normalized result; null when it failed. */
    suspend fun update(settings: PhoneSettings): PhoneSettings?

    /** The engine's ranges, steps and fresh-install defaults for the phone's text settings. */
    suspend fun textLimits(): TextSettingsLimits?

    /** Ranges, steps and defaults for fixed-page (PDF and comic) controls. */
    suspend fun fixedPageLimits(): FixedPageLimits? = null

    /**
     * Resets the reading settings to the fresh-install defaults in one save:
     * Text, both reading papers, brightness, Page layout and the reader's turn
     * and screen choices. App appearance, language, library, sync and goal
     * settings stay, and so do a book's own choices. Null when it failed.
     */
    suspend fun resetReading(): ReadingReset?

    /** Undoes a reset: true when anything was restored. */
    suspend fun undoReadingReset(reset: ReadingReset): Boolean
}

/** A phone reader's colour theme. */
enum class Theme {
    Light,
    Sepia,
    Dark,
    Black,
    NordLight,
    Nord,
    DraculaAlucard,
    Dracula,
    GitHubLight,
    GitHubDark,
    TokyoNightLight,
    TokyoNight,
}

/** The app interface's colour palette. */
enum class AppearancePalette { Modern, Warm, Nord, Dracula, GitHub, TokyoNight }

/** How group previews draw their sample covers. */
enum class CollectionPreviews { Mosaics, Stacks }

/** The app interface's light or dark appearance. */
enum class AppearanceMode { System, Light, Dark, Black }

/** Whether the app's own movement follows the phone's animation setting. */
enum class Animations { FollowPhone, Off }

/** How the page is divided into tap zones. Book direction is separate. */
enum class TapZone { Standard, Mirrored, Halves, SwipeOnly }

/** How a readaloud marks the sentence being spoken; `Text` colors its letters, `Dim` fades the rest of the page. */
enum class ReadaloudHighlight { Tint, Text, Underline, Dim }

/** How the reader's screen turns while reading. */
enum class Rotation { FollowPhone, Portrait, Landscape }

/** The first-launch screens a new install goes through, in this order. */
enum class FirstLaunchStep { Welcome, Look, Reading, Lookup, Readaloud, Guide }

/** How paragraphs are set apart. */
enum class ParagraphsMode { Book, Indented, Spaced }

/** Text alignment. */
enum class TextAlignment { Book, Left, Justify }

/** Which bar edge shows the reading progress line. */
enum class ProgressLineMode { Off, Top, Bottom }

/** Whether the phone progress line fills with the whole book or the current chapter. */
enum class ProgressScope { Book, Chapter }

/** How a fixed-page book (PDF or comic) fits the screen. */
enum class FixedFit { Page, Width, Zoom }

/** How a fixed-page book trims its margins. */
enum class FixedCrop { Off, Auto, Manual }

/** How pages of a fixed-page book flow. */
enum class FixedLayout { Single, Continuous }

/** Shared defaults or one book's view settings for PDFs and comics. */
data class FixedPageView(
    val fit: FixedFit = FixedFit.Page,
    val layout: FixedLayout = FixedLayout.Single,
    val crop: FixedCrop = FixedCrop.Off,
    val cropLeft: Int = 4,
    val cropTop: Int = 4,
    val cropRight: Int = 4,
    val cropBottom: Int = 4,
    /** Contrast percentage (60..180, 100 = unchanged). */
    val contrast: Int = 100,
    val invert: Boolean = false,
    /** Zoom percentage relative to Page fit (100..500, default 180). */
    val zoom: Int = 180,
)

/** Ranges, steps and defaults for fixed-page controls. */
data class FixedPageLimits(
    val trim: SettingLimits,
    val contrast: SettingLimits,
    val zoom: SettingLimits,
)

/** What page numbers the phone shows outside its bars. */
enum class PageNumberSource { Screen, Book }

/** What one of a bar's three slots can show. */
enum class BarItem {
    ChapterTitle,
    ChapterPagesLeft,
    BookTitle,
    Author,
    PagesLeft,
    PageInChapter,
    TimeLeftChapter,
    Percent,
    Page,
    PageTotal,
    BookPage,
    TimeLeftBook,
    Clock24h,
    Clock12h,
    Battery,
}

/** One bar's settings. */
data class BarSettings(
    val on: Boolean,
    val left: BarItem?,
    val center: BarItem?,
    val right: BarItem?,
)

/** Typography settings as the UI edits them. */
data class TypographySettings(
    val font: String,
    val sizePt: Float,
    val weight: Int,
    val contrast: Int,
    val lineSpacing: Int,
    val wordSpacing: Int,
    val paragraphs: ParagraphsMode,
    val spacedIndent: Boolean,
    val paragraphSpacing: Int,
    val alignment: TextAlignment,
    val hyphenate: Boolean,
    val bookStyles: Boolean,
    val bookMargins: Boolean,
)

/** Page layout settings as the UI edits them. */
data class PageLayoutSettings(
    val top: BarSettings,
    val bottom: BarSettings,
    val progress: ProgressLineMode,
    val chapterMarks: Boolean,
    val twoPages: Boolean,
    val marginsSides: Int,
    val marginsTop: Int,
    val marginsBottom: Int,
)

/** One setting's range, step and fresh-install default, from the engine. */
data class SettingLimits(
    val min: Int,
    val max: Int,
    val step: Int,
    /** From [coarseFrom] up, steps of [coarseStep] instead. */
    val coarseFrom: Int,
    val coarseStep: Int,
    val default: Int,
)

/** One step from [value], the coarse one once the value is high (the engine's rule). */
internal fun SettingLimits.next(value: Int, more: Boolean): Int {
    val coarse = if (more) value >= coarseFrom else value > coarseFrom
    val amount = if (coarse) coarseStep else step
    return (value + if (more) amount else -amount).coerceIn(min, max)
}

/** A book font size in points ([TypographySettings.sizePt]) as half points, the unit of [TextSettingsLimits.size]. */
internal fun Float.toFontSizeHalfPt(): Int = (this * 2).roundToInt()

/** Half points ([TextSettingsLimits.size]) as a book font size in points. */
internal fun Int.toFontSizePt(): Float = this / 2f

/** Half points as shown: `14` whole, `10.5` in halves. */
internal fun Int.fontSizeText(): String = if (this % 2 == 0) "${this / 2}" else "${this / 2}.5"

/**
 * The engine's ranges, steps and fresh-install defaults for the phone's text
 * settings: the typography the reader uses, plus the phone's own brightness.
 * [size] is in half points; the other limits are in their whole units.
 */
data class TextSettingsLimits(
    /** In half points (12..96 = 6..48 pt); see [toFontSizeHalfPt]. */
    val size: SettingLimits,
    val weight: SettingLimits,
    val lineSpacing: SettingLimits,
    val wordSpacing: SettingLimits,
    val paragraphSpacing: SettingLimits,
    val brightness: SettingLimits,
    /** The fresh install's typeface. */
    val defaultFont: String,
)

/**
 * The reading settings a Reset covers, as they were before it: the Text
 * settings, the reading paper for both the app's light and dark modes,
 * brightness, Page layout and the reader's turn and screen choices.
 */
data class ReadingSettings(
    val typography: TypographySettings,
    val pageLayout: PageLayoutSettings,
    val theme: Theme,
    val themeDark: Theme,
    val brightness: Int,
    val tapZones: TapZone,
    val bookmarkCorner: Boolean,
    val pageAnimation: Boolean,
    val rotation: Rotation,
    val keepScreenOn: Boolean,
    val volumeButtons: Boolean,
    val hideNotes: Boolean,
    val skipHidden: Boolean,
    val progressScope: ProgressScope,
    val pageNumbers: PageNumberSource,
    val fixedView: FixedPageView = FixedPageView(),
    val highlight: HighlightMark = HighlightMark(),
)

/** The style and colour a new highlight saves with; the reader's palette and Settings → Reading → Highlights share it. */
data class HighlightMark(
    val style: HighlightStyle = HighlightStyle.Highlight,
    val color: HighlightColor = HighlightColor.Yellow,
)

/**
 * What a reading-settings reset changed, for Undo: hand it back to
 * [Settings.undoReadingReset]. Undo restores only fields the reset changed
 * whose current value nothing has changed since.
 */
data class ReadingReset(val id: Long, val before: ReadingSettings)

/** The phone settings crossing the bridge. */
data class PhoneSettings(
    val typography: TypographySettings,
    val pageLayout: PageLayoutSettings,
    val tapZones: TapZone,
    /** Reading theme used while the app is in light mode. */
    val theme: Theme,
    /** Reading theme used while the app is in dark or black mode. */
    val themeDark: Theme,
    val appPalette: AppearancePalette,
    val appMode: AppearanceMode,
    /** Turns the app's movement off, page turns included, or leaves it to the phone. */
    val animations: Animations = Animations.FollowPhone,
    val language: String,
    val crashReports: Boolean = false,
    /** Whether the first-launch screen was completed or skipped. */
    val firstLaunchDone: Boolean = false,
    /** Where a new install stopped; null outside first launch and on installs from before the steps. */
    val firstLaunchStep: FirstLaunchStep? = null,
    /** Show Home's weekly statistics card. Hiding it keeps history and the goal. */
    val showReadingStats: Boolean = true,
    /** Library group previews: a mosaic of covers or a stack. */
    val collectionPreviews: CollectionPreviews = CollectionPreviews.Mosaics,
    /** Stretch covers to fill their frame, without margins. */
    val stretchCovers: Boolean = true,
    /** Show series numbers from metadata on Library covers and lists. */
    val seriesBadges: Boolean = true,
    /** Show non-EPUB formats on Library covers and lists. */
    val formatBadges: Boolean = true,
    /** Tap the top-right corner of a page to add or remove a bookmark. */
    val bookmarkCorner: Boolean = true,
    /** Slide the page in the reading direction when turning. */
    val pageAnimation: Boolean = true,
    /** How the screen turns while reading. */
    val rotation: Rotation = Rotation.FollowPhone,
    /** Keep the screen awake while reading. */
    val keepScreenOn: Boolean = true,
    /** Turn pages with the volume buttons while reading. */
    val volumeButtons: Boolean = false,
    /** Leave marked non-linear notes out of progress for books without their own choice. */
    val hideNotes: Boolean = false,
    /** Page turns jump over sections left out of progress. */
    val skipHidden: Boolean = false,
    /** Whether the phone progress line fills with the whole book or the chapter. */
    val progressScope: ProgressScope = ProgressScope.Book,
    /** Screen pages or publisher/generated book pages on the phone. */
    val pageNumbers: PageNumberSource = PageNumberSource.Screen,
    /** Reading brightness in percent (25–100): the dimmer over the page. */
    val brightness: Int = 100,
    /** Shared view defaults for PDFs and comics not customized per book. */
    val fixedView: FixedPageView = FixedPageView(),
    /** What a new highlight saves with. */
    val highlight: HighlightMark = HighlightMark(),
    /** Show definitions in larger text. */
    val largeDefinitions: Boolean = false,
    /** The language to translate into; null until the reader chooses one. */
    val translateLanguage: String? = null,
    /** The translation service chosen. Without a DeepL key Google answers. */
    val translateProvider: TranslationProvider = TranslationProvider.Google,
    /** Move to the newest position on another device by itself, when the server can say which one. */
    val syncAuto: Boolean = false,
    val storytellerSync: Boolean = true,
    /** Count listening time toward a time goal. */
    val countListeningInGoal: Boolean = true,
    /** The speed of books without their own, 0.5 to 3.0. */
    val playbackSpeed: Float = 1f,
    /** Skip over silences while playing. */
    val skipSilence: Boolean = false,
    /** Play louder than the phone's volume allows. */
    val volumeBoost: Boolean = false,
    /** Let the phone's audio chip decode audiobooks while the screen is off. */
    val audioOffload: Boolean = false,
    /** The most a resume after a pause rewinds, 2 to 15 seconds; 0 is off. */
    val autoRewindSecs: Int = 15,
    /** The skip buttons' steps, 5 to 60 seconds. */
    val skipBackSecs: Int = 10,
    val skipForwardSecs: Int = 10,
    /** Shaking the phone extends the sleep timer as it runs out. */
    val sleepShakeExtend: Boolean = false,
    /** Color the player after the book's cover. */
    val playerCoverColor: Boolean = false,
    /** Double-tap a sentence of a readaloud to play from there, while the player has the book. */
    val readaloudDoubleTap: Boolean = true,
    /** How a readaloud marks the spoken sentence. */
    val readaloudHighlight: ReadaloudHighlight = ReadaloudHighlight.Tint,
    /** The colour of that mark; null is the app's accent. */
    val readaloudColor: HighlightColor? = null,
    /** How fast it slides to the next sentence. */
    val readaloudMotionMs: Int = 700,
    /** The kind of book the Library shows. */
    val libraryMedia: LibraryMediaFilter = LibraryMediaFilter.All,
)
