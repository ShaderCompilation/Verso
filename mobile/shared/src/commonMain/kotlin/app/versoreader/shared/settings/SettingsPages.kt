package app.versoreader.shared.settings

import app.versoreader.shared.core.AppLanguageState
import app.versoreader.shared.core.Animations
import app.versoreader.shared.core.AppearanceMode
import app.versoreader.shared.core.AppearancePalette
import app.versoreader.shared.core.BookFont
import app.versoreader.shared.core.CollectionPreviews
import app.versoreader.shared.core.FOLLOW_PHONE
import app.versoreader.shared.core.FixedCrop
import app.versoreader.shared.core.FixedFit
import app.versoreader.shared.core.FixedLayout
import app.versoreader.shared.core.FixedPageView
import app.versoreader.shared.core.HighlightColor
import app.versoreader.shared.core.HighlightStyle
import app.versoreader.shared.core.LinkedFolder
import app.versoreader.shared.core.LinkedFolderScan
import app.versoreader.shared.core.LinkedProblem
import app.versoreader.shared.core.LinkedScan
import app.versoreader.shared.core.LinkedStep
import app.versoreader.shared.core.ParagraphsMode
import app.versoreader.shared.core.PhoneSettings
import app.versoreader.shared.core.ReadaloudHighlight
import app.versoreader.shared.core.ReadestSignIn
import app.versoreader.shared.core.ReadingDirection
import app.versoreader.shared.core.Rotation
import app.versoreader.shared.core.StatsGoal
import app.versoreader.shared.core.StorytellerBrowserSignIn
import app.versoreader.shared.core.StorytellerProblem
import app.versoreader.shared.core.StorytellerSetup
import app.versoreader.shared.core.StorytellerSyncOffer
import app.versoreader.shared.core.StorytellerSyncStatus
import app.versoreader.shared.core.SyncMatching
import app.versoreader.shared.core.SyncOffer
import app.versoreader.shared.core.SyncProblem
import app.versoreader.shared.core.SyncServer
import app.versoreader.shared.core.SyncSetup
import app.versoreader.shared.core.SyncStatus
import app.versoreader.shared.core.StatsGoalKind
import app.versoreader.shared.core.Strings
import app.versoreader.shared.core.TapZone
import app.versoreader.shared.core.TextAlignment
import app.versoreader.shared.core.TextSettingsLimits
import app.versoreader.shared.core.Theme
import app.versoreader.shared.core.TypographySettings
import app.versoreader.shared.core.fontSizeText
import app.versoreader.shared.core.toFontSizeHalfPt
import app.versoreader.shared.i18n.isolateBidi
import app.versoreader.shared.i18n.safeDisplayName
import app.versoreader.shared.design.nowSeconds
import app.versoreader.shared.imports.importErrorSpec
import app.versoreader.shared.playback.speedText
import kotlin.math.roundToInt

/** Stable page ids; navigation and settings search address pages by these. */
enum class SettingsPage(val id: String) {
    Root("settings"),
    Reading("reading"),
    Text("text"),
    ReadingTheme("reading-theme"),
    Typeface("typeface"),
    PageLayout("layout"),
    Turns("turns"),
    Screen("screen"),
    FixedDefaults("fixed-defaults"),
    ReadingDirection("reading-direction"),
    Appearance("appearance"),
    Language("language"),
    HelpAndAbout("about"),
    Feedback("feedback"),
    Guide("guide"),
    License("license"),
    Credits("credits"),
    Search("search"),
    HomeAndLibrary("home-library"),
    FilesAndDiscovery("storage"),
    SkippedFiles("skipped"),
    Highlights("highlights"),
    Sync("sync"),
    SyncServer("sync-server"),
    Storyteller("storyteller"),
    Audio("audio"),
    Advanced("advanced"),
}

enum class SettingKind { Page, Switch, Choice, Select, Preview, Range, Stepper, Heading, Note, Paragraph, Info, Link, Action, Folder, Field }

/** How a choice is drawn. */
enum class ChoiceLook { Chips, List, ThemeCards, PaperPreviews, TapZones, HighlightColors }

enum class SettingIcon {
    BookOpen, Typeface, BookText, BookA, Palette, Languages, HelpCircle, Info, ScrollText, Heart,
    Sun, Moon, Smartphone, Monitor, ExternalLink, Library, Folder, File, Refresh, Trash, Close, Chart,
    ArrowRight, ArrowDownUp, Highlighter, Goal, Cloud, Globe, CircleCheck, Headphones, Settings, Message,
}

/** A localized message, or a proper name such as a font family that is not translated. */
sealed interface SettingText {
    data class Key(val id: String, val args: Map<String, String> = emptyMap()) : SettingText
    data class Raw(val value: String) : SettingText
    data class Combine(val parts: List<SettingText>, val separator: String = " · ") : SettingText
    /** A localized plural message selected by its count. */
    data class Count(val id: String, val count: Int) : SettingText
    /** Text that depends on the clock or other live state; resolved when shown. */
    data class Computed(val value: (Strings) -> String) : SettingText
}

internal fun SettingText.resolve(strings: Strings): String = when (this) {
    is SettingText.Key -> if (args.isEmpty()) strings.t(id) else strings.fmt(id, args)
    is SettingText.Raw -> value
    is SettingText.Combine -> parts.joinToString(separator) { it.resolve(strings) }
    is SettingText.Count -> strings.count(id, count.toLong())
    is SettingText.Computed -> value(strings)
}

/**
 * Where Settings was opened from. Rows for an open book appear when it came
 * from the reader; [readingDirection] and [automaticRtl] describe that book,
 * and [publisherFonts] says whether it carries fonts of its own.
 */
data class SettingsOrigin(
    val fromReader: Boolean = false,
    val fixedPage: Boolean = false,
    val readingDirection: ReadingDirection = ReadingDirection.Automatic,
    val automaticRtl: Boolean = false,
    val publisherFonts: Boolean = false,
    /** Whether Android turns the screen when the reader asks; without it Rotation is left out. */
    val rotates: Boolean = true,
)

sealed interface SettingsTarget {
    data class Page(val page: SettingsPage) : SettingsTarget
    data object Dictionaries : SettingsTarget
}

/** One row of a settings page, built from the current settings for rendering and search. */
sealed interface SettingRow {
    val id: String
    val kind: SettingKind
    val name: SettingText
    val hint: SettingText?
    val words: String?
}

data class SettingPageRow(
    override val id: String,
    override val name: SettingText,
    val target: SettingsTarget,
    val icon: SettingIcon? = null,
    val value: SettingText? = null,
    override val hint: SettingText? = null,
    override val words: String? = null,
    /** A shortcut to a page that lives elsewhere, which search doesn't file under this one. */
    val shortcut: Boolean = false,
    /** Something needs attention: the value is drawn as a warning. */
    val alert: Boolean = false,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Page
}

data class SettingSwitch(
    override val id: String,
    override val name: SettingText,
    val checked: Boolean,
    override val hint: SettingText? = null,
    override val words: String? = null,
    val icon: SettingIcon? = null,
    /** False when the setting does nothing now: the row is dimmed and can't be toggled. */
    val enabled: Boolean = true,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Switch
}

data class SettingChoiceOption(
    val value: String,
    val name: SettingText,
    val hint: SettingText? = null,
    val icon: SettingIcon? = null,
    val themeSample: AppearancePalette? = null,
    /** A highlight colour's dot, for `ChoiceLook.HighlightColors`; the option without one is the app's accent. */
    val swatch: HighlightColor? = null,
)

data class SettingChoice(
    override val id: String,
    override val name: SettingText,
    val options: List<SettingChoiceOption>,
    val selected: String,
    val look: ChoiceLook = ChoiceLook.Chips,
    /** True for a list that shows no heading above its options. */
    val bare: Boolean = false,
    override val hint: SettingText? = null,
    override val words: String? = null,
    /** What the value reads as when it is none of [options]; null if it always is one. */
    val unmatched: SettingText? = null,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Choice

    /** The chip that shows as picked; none when the value is between them. */
    val picked: SettingChoiceOption?
        get() = options.firstOrNull { it.value == selected } ?: options.firstOrNull().takeIf { unmatched == null }
}

/** A compact label-and-field dropdown, like the prototype's selects. */
data class SettingSelect(
    override val id: String,
    override val name: SettingText,
    val options: List<SettingChoiceOption>,
    val selected: String,
    override val hint: SettingText? = null,
    override val words: String? = null,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Select
}

/** A live page preview drawn by the screen instead of a standard row. */
data class SettingPreview(
    override val id: String,
    override val name: SettingText = SettingText.Raw(""),
    override val hint: SettingText? = null,
    override val words: String? = null,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Preview
}

data class SettingRange(
    override val id: String,
    override val name: SettingText,
    val value: Int,
    val min: Int,
    val max: Int,
    val step: Int,
    val valueKey: String,
    val valueArg: String,
    override val hint: SettingText? = null,
    override val words: String? = null,
    /** False when the setting does nothing now: the row is dimmed and can't be dragged. */
    val enabled: Boolean = true,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Range

    fun snap(value: Float): Int {
        if (step <= 0) return value.roundToInt().coerceIn(min, max)
        val clamped = value.coerceIn(min.toFloat(), max.toFloat())
        return (min + ((clamped - min) / step).roundToInt() * step).coerceIn(min, max)
    }
}

data class SettingStepper(
    override val id: String,
    override val name: SettingText,
    val value: Int,
    val min: Int,
    val max: Int,
    val step: Int,
    val valueKey: String,
    val valueArg: String,
    override val hint: SettingText? = null,
    override val words: String? = null,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Stepper

    /** [current] as shown; the text size counts in half points. */
    fun shown(current: Int): String =
        if (id == SettingIds.TextSize) current.fontSizeText() else current.toString()
}

data class SettingHeading(
    override val id: String,
    override val name: SettingText,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Heading
    override val hint: SettingText? = null
    override val words: String? = null
}

data class SettingNote(
    override val id: String,
    override val name: SettingText,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Note
    override val hint: SettingText? = null
    override val words: String? = null
}

data class SettingParagraph(
    override val id: String,
    override val name: SettingText,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Paragraph
    override val hint: SettingText? = null
    override val words: String? = null
}

data class SettingInfo(
    override val id: String,
    override val name: SettingText,
    val value: SettingText,
    val icon: SettingIcon? = null,
    override val hint: SettingText? = null,
    override val words: String? = null,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Info
}

data class SettingLink(
    override val id: String,
    override val name: SettingText,
    val url: String,
    val icon: SettingIcon? = null,
    override val hint: SettingText? = null,
    override val words: String? = null,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Link
}

/** A button-like settings row. [id] is the action key sent to the screen's actions. */
data class SettingAction(
    override val id: String,
    override val name: SettingText,
    val icon: SettingIcon? = null,
    val value: SettingText? = null,
    override val hint: SettingText? = null,
    override val words: String? = null,
    val primary: Boolean = false,
    val enabled: Boolean = true,
    val destructive: Boolean = false,
    /** Something needs attention: the hint is drawn as a warning. */
    val alert: Boolean = false,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Action
}

/** A labelled text field for a value that is typed rather than chosen. */
data class SettingField(
    override val id: String,
    override val name: SettingText,
    val value: String,
    val placeholder: SettingText? = null,
    /** A live note under the field, such as what is wrong with a typed address. */
    override val hint: SettingText? = null,
    /** The value is a secret: drawn masked, and kept only in the screen, never saved. */
    val secret: Boolean = false,
    override val words: String? = null,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Field
}

/** One chosen folder with its scan state; tapping opens reconnect and unlink actions. */
data class SettingFolder(
    override val id: String,
    override val name: SettingText,
    val folder: LinkedFolder,
    override val hint: SettingText? = null,
    val canReconnect: Boolean = false,
    override val words: String? = null,
) : SettingRow {
    override val kind: SettingKind = SettingKind.Folder
}

/** The current sync state for building and searching the Sync and Server pages. */
data class SyncPageData(
    /** Null until the saved logins were read. */
    val setup: SyncSetup? = null,
    val status: SyncStatus = SyncStatus(),
    /** The newer positions waiting, for how many books have one. */
    val offers: List<SyncOffer> = emptyList(),
    /** The Server page's typed address; null keeps the saved one. */
    val address: String? = null,
    /** The Server page's typed username; null keeps the saved one. */
    val username: String? = null,
    /** The last Test connection result; null until it is tried. */
    val tested: SyncTestResult? = null,
    /** A request is on its way: Test connection and Sync now wait. */
    val busy: Boolean = false,
    /** The Readest sign-in sheet is open. */
    val readestSheet: Boolean = false,
)

/** The field a Test connection problem names, so the screen can focus it. */
enum class SyncField { Address, Username, Password }

/** What Test connection last answered; [problem] null means it worked or a local check refused. */
data class SyncTestResult(
    val problem: SyncProblem?,
    val server: SyncServer,
    val field: SyncField? = null,
    /** A local problem in the reader's words, taking the place of [problem]. */
    val message: SettingText? = null,
) {
    val failed: Boolean get() = problem != null || message != null
}

/** How the user signs in to Storyteller. */
enum class StorytellerAuthMode(val value: String) {
    Browser("browser"),
    Token("token"),
    Password("password"),
}

internal fun storytellerAuthModeFromValue(value: String): StorytellerAuthMode? =
    StorytellerAuthMode.entries.firstOrNull { it.value == value }

/** The field a Storyteller form or connection error names, so the screen can focus it. */
enum class StorytellerField { Address, Token, Username, Password }

/** Which action produced a [StorytellerTestResult], so Test connection and inline Sign in stay separate. */
enum class StorytellerTestSource { Test, SignIn }

/** What the last Storyteller sign-in or connection test answered; null [problem] and [message] means it worked. */
data class StorytellerTestResult(
    val problem: StorytellerProblem?,
    val field: StorytellerField? = null,
    val message: SettingText? = null,
    val source: StorytellerTestSource = StorytellerTestSource.SignIn,
) {
    val failed: Boolean get() = problem != null || message != null
}

/** The current Storyteller state for building and searching the Storyteller settings page. */
data class StorytellerPageData(
    /** Null until saved credentials were read. */
    val setup: StorytellerSetup? = null,
    val status: StorytellerSyncStatus = StorytellerSyncStatus(),
    val offers: List<StorytellerSyncOffer> = emptyList(),
    val authMode: StorytellerAuthMode = StorytellerAuthMode.Browser,
    /** Typed server address; null keeps the saved one. */
    val address: String? = null,
    /** Typed username for password sign-in. */
    val username: String = "",
    val tested: StorytellerTestResult? = null,
    val busy: Boolean = false,
    /** Set when the reader opened Settings from a "Sign in again" prompt. */
    val reauthRequested: Boolean = false,
    /** The browser sign-in that waits for the user's approval. */
    val browserSignIn: StorytellerBrowserSignIn? = null,
)

/** The current chosen-folder and discovery state for building and searching its rows. */
data class DiscoverySettings(
    val folders: List<LinkedFolder> = emptyList(),
    val scan: LinkedScan = LinkedScan(),
    val bookCount: Int? = null,
    val linkedBooks: Int? = null,
    val managedBooks: Int? = null,
    val busy: Boolean = false,
)

data class SettingsPageData(
    val page: SettingsPage,
    val title: SettingText,
    val rows: List<SettingRow>,
)

/** Stable row ids used by the pages, actions and tests. */
internal object SettingIds {
    const val Dictionaries = "dictionaries"
    const val CrashReports = "crash-reports"
    const val TextSize = "text-size"
    const val Paper = "paper"
    const val PaperDark = "paper-dark"
    const val PaperPreview = "paper-preview"
    const val PaperNote = "paper-note"
    const val Brightness = "brightness"
    const val Typeface = "typeface"
    const val Weight = "weight"
    const val Alignment = "alignment"
    const val WordSpacing = "word-spacing"
    const val Hyphenation = "hyphenation"
    const val ParagraphStyle = "paragraph-style"
    const val ParagraphSpacing = "paragraph-spacing"
    const val BookStyles = "book-styles"
    const val BookMargins = "book-margins"
    const val DailyGoal = "daily-goal"
    const val CountListening = "count-listening"
    const val PlaybackSpeed = "playback-speed"
    const val SkipSilence = "skip-silence"
    const val VolumeBoost = "volume-boost"
    const val AudioOffload = "audio-offload"
    const val AutoRewind = "auto-rewind"
    const val SkipBack = "skip-back"
    const val SkipForward = "skip-forward"
    const val ShakeExtend = "shake-extend"
    const val PlayerCoverColor = "player-cover-color"
    const val ReadaloudHighlight = "readaloud-highlight"
    const val ReadaloudColor = "readaloud-color"
    const val ReadaloudMotion = "readaloud-motion"
    const val ReadaloudMotionTime = "readaloud-motion-time"
    const val ReadaloudDoubleTap = "readaloud-double-tap"
    const val ResetReading = "reset-reading"
    const val TapZones = "tap-zones"
    const val TurnsNote = "turns-note"
    const val BookmarkCorner = "bookmark-corner"
    const val VolumeButtons = "volume-buttons"
    const val PageAnimation = "page-animation"
    const val KeepScreenOn = "keep-screen-on"
    const val Rotation = "rotation"
    const val FixedFit = "fixed-fit"
    const val FixedZoom = "fixed-zoom"
    const val FixedLayout = "fixed-layout"
    const val FixedTrim = "fixed-trim"
    const val FixedTrimLeft = "fixed-left"
    const val FixedTrimRight = "fixed-right"
    const val FixedTrimTop = "fixed-top"
    const val FixedTrimBottom = "fixed-bottom"
    const val FixedContrast = "fixed-contrast"
    const val FixedInvert = "fixed-invert"
    const val FixedReset = "fixed-reset"
    const val FixedDefaultsNote = "fixed-defaults-note"
    const val ReadingDirection = "reading-direction"
    const val ReadingDirectionNote = "reading-direction-note"
    const val LineSpacing = "line-spacing"
    const val MarginSides = "margin-sides"
    const val MarginTop = "margin-top"
    const val MarginBottom = "margin-bottom"
    const val AppTheme = "theme"
    const val AppMode = "mode"
    const val Animations = "animations"
    const val AppLanguage = "app-language"
    const val Version = "version"
    const val Source = "source"
    const val TextPreview = "text-preview"
    const val HighlightPreview = "highlight-preview"
    const val HighlightColor = "highlight-color"
    const val HighlightStyle = "highlight-style"
    const val HighlightNote = "highlight-note"
    const val TextSectionPage = "text-section-page"
    const val TextSectionLetters = "text-section-letters"
    const val TextSectionLines = "text-section-lines"
    const val TextSectionParagraphs = "text-section-paragraphs"
    const val TextSectionBookFormatting = "text-section-book-formatting"
    const val LayoutPreview = "layout-preview"
    const val LayoutSectionHeaderFooter = "layout-section-header-footer"
    const val LayoutHeader = "field-header"
    const val LayoutFooterLeft = "field-left"
    const val LayoutFooterRight = "field-right"
    const val LayoutHeaderFooterNote = "layout-header-footer-note"
    const val LayoutSectionProgress = "layout-section-progress"
    const val ProgressBar = "progress-bar"
    const val ProgressScope = "progress-scope"
    const val LayoutProgressMarksNote = "layout-progress-marks-note"
    const val NotesProgress = "notes-progress"
    const val SkipHidden = "skip-hidden"
    const val LayoutSectionPages = "layout-section-pages"
    const val PageNumbers = "page-numbers"
    const val LayoutPageNumbersNote = "layout-page-numbers-note"
    const val TwoPages = "two-pages"
    const val LayoutSectionMargins = "layout-section-margins"
    const val TextNote = "text-note"
    const val LayoutNote = "layout-note"
    const val LanguageNote = "language-note"
    const val DiscoveryAddFolder = "discovery-add-folder"
    const val DiscoveryRescan = "discovery-rescan"
    const val DiscoveryStop = "discovery-stop"
    const val DiscoverySkipped = "discovery-skipped"
    const val DiscoveryOriginals = "discovery-originals"
    const val DiscoveryCopies = "discovery-copies"
    const val DiscoveryScanError = "discovery-scan-error"
    const val DiscoveryWaiting = "discovery-waiting"
    const val DiscoveryNoFolders = "discovery-no-folders"
    const val ShowReadingStats = "show-reading-stats"
    const val CollectionPreviews = "collection-previews"
    const val StretchCovers = "stretch-covers"
    const val SeriesBadges = "series-badges"
    const val FormatBadges = "format-badges"
    const val SyncOn = "sync-on"
    const val SyncAuto = "sync-auto"
    const val SyncNow = "sync-now"
    const val SyncService = "sync-service"
    const val SyncAddress = "sync-address"
    const val SyncUsername = "sync-user"
    const val SyncPassword = "sync-password"
    const val SyncTest = "sync-test"
    const val SyncMatch = "sync-match"
    const val SyncDetails = "sync-details"
    const val SyncHighlights = "sync-highlights"
    const val SyncSignOut = "sync-sign-out"
    const val SyncReadestSignIn = "sync-readest-sign-in"
    const val SyncReadestSignOut = "sync-readest-sign-out"
    const val SyncReadestForget = "sync-readest-sign-out-anyway"
    const val SyncReadestDismiss = "sync-readest-dismiss"
    const val SyncServerNote = "sync-server-note"
    const val StorytellerNote = "storyteller-note"
    const val StorytellerAuthPaused = "storyteller-auth-paused"
    const val StorytellerAuthMode = "storyteller-auth-mode"
    const val StorytellerAddress = "storyteller-address"
    const val StorytellerToken = "storyteller-token"
    const val StorytellerUsername = "storyteller-username"
    const val StorytellerPassword = "storyteller-password"
    const val StorytellerSignIn = "storyteller-sign-in"
    const val StorytellerWebCode = "storyteller-web-code"
    const val StorytellerWebOpen = "storyteller-web-open"
    const val StorytellerWebCancel = "storyteller-web-cancel"
    const val StorytellerServerInfo = "storyteller-server-info"
    const val StorytellerTest = "storyteller-test"
    const val StorytellerSyncOn = "storyteller-sync-on"
    const val StorytellerSyncNow = "storyteller-sync-now"
    const val StorytellerSignOut = "storyteller-sign-out"
}

internal const val SOURCE_URL = "https://github.com/ShaderCompilation/Verso"

internal fun Theme.settingValue(): String = when (this) {
    Theme.Light -> "light"
    Theme.Sepia -> "sepia"
    Theme.Dark -> "dark"
    Theme.Black -> "black"
    Theme.NordLight -> "nord_light"
    Theme.Nord -> "nord"
    Theme.DraculaAlucard -> "dracula_alucard"
    Theme.Dracula -> "dracula"
    Theme.GitHubLight -> "github_light"
    Theme.GitHubDark -> "github_dark"
    Theme.TokyoNightLight -> "tokyo_night_light"
    Theme.TokyoNight -> "tokyo_night"
}

internal fun themeFromSettingValue(value: String): Theme? = when (value) {
    "light" -> Theme.Light
    "sepia" -> Theme.Sepia
    "dark" -> Theme.Dark
    "black" -> Theme.Black
    "nord_light" -> Theme.NordLight
    "nord" -> Theme.Nord
    "dracula_alucard" -> Theme.DraculaAlucard
    "dracula" -> Theme.Dracula
    "github_light" -> Theme.GitHubLight
    "github_dark" -> Theme.GitHubDark
    "tokyo_night_light" -> Theme.TokyoNightLight
    "tokyo_night" -> Theme.TokyoNight
    else -> null
}

internal fun AppearancePalette.settingValue(): String = when (this) {
    AppearancePalette.Modern -> "modern"
    AppearancePalette.Warm -> "warm"
    AppearancePalette.Nord -> "nord"
    AppearancePalette.Dracula -> "dracula"
    AppearancePalette.GitHub -> "github"
    AppearancePalette.TokyoNight -> "tokyo_night"
}

internal fun appPaletteFromSettingValue(value: String): AppearancePalette? = when (value) {
    "modern" -> AppearancePalette.Modern
    "warm" -> AppearancePalette.Warm
    "nord" -> AppearancePalette.Nord
    "dracula" -> AppearancePalette.Dracula
    "github" -> AppearancePalette.GitHub
    "tokyo_night" -> AppearancePalette.TokyoNight
    else -> null
}

internal fun AppearanceMode.settingValue(): String = when (this) {
    AppearanceMode.System -> "system"
    AppearanceMode.Light -> "light"
    AppearanceMode.Dark -> "dark"
    AppearanceMode.Black -> "black"
}

internal fun appModeFromSettingValue(value: String): AppearanceMode? = when (value) {
    "system" -> AppearanceMode.System
    "light" -> AppearanceMode.Light
    "dark" -> AppearanceMode.Dark
    "black" -> AppearanceMode.Black
    else -> null
}

internal fun CollectionPreviews.settingValue(): String = when (this) {
    CollectionPreviews.Mosaics -> "mosaics"
    CollectionPreviews.Stacks -> "stacks"
}

internal fun collectionPreviewsFromSettingValue(value: String): CollectionPreviews? = when (value) {
    "mosaics" -> CollectionPreviews.Mosaics
    "stacks" -> CollectionPreviews.Stacks
    else -> null
}

internal fun Animations.settingValue(): String = when (this) {
    Animations.FollowPhone -> "follow_phone"
    Animations.Off -> "off"
}

internal fun animationsFromSettingValue(value: String): Animations? = when (value) {
    "follow_phone" -> Animations.FollowPhone
    "off" -> Animations.Off
    else -> null
}

internal fun Animations.nameKey(): String = when (this) {
    Animations.FollowPhone -> "settings-animations-follow-phone"
    Animations.Off -> "settings-animations-off"
}

internal fun AppearancePalette.nameKey(): String = when (this) {
    AppearancePalette.Modern -> "settings-theme-modern"
    AppearancePalette.Warm -> "settings-theme-warm"
    AppearancePalette.Nord -> "settings-theme-nord"
    AppearancePalette.Dracula -> "settings-theme-dracula"
    AppearancePalette.GitHub -> "settings-theme-github"
    AppearancePalette.TokyoNight -> "settings-theme-tokyo-night"
}

internal fun Theme.nameKey(): String = when (this) {
    Theme.Light -> "reader-theme-light"
    Theme.Sepia -> "reader-theme-sepia"
    Theme.Dark -> "reader-theme-dark"
    Theme.Black -> "reader-theme-black"
    Theme.NordLight -> "reader-theme-nord-light"
    Theme.Nord -> "reader-theme-nord"
    Theme.DraculaAlucard -> "reader-theme-dracula-alucard"
    Theme.Dracula -> "reader-theme-dracula"
    Theme.GitHubLight -> "reader-theme-github-light"
    Theme.GitHubDark -> "reader-theme-github-dark"
    Theme.TokyoNightLight -> "reader-theme-tokyo-night-light"
    Theme.TokyoNight -> "reader-theme-tokyo-night"
}

internal fun AppearanceMode.nameKey(): String = when (this) {
    AppearanceMode.System -> "settings-mode-system"
    AppearanceMode.Light -> "settings-mode-light"
    AppearanceMode.Dark -> "settings-mode-dark"
    AppearanceMode.Black -> "settings-mode-black"
}

internal fun TapZone.settingValue(): String = when (this) {
    TapZone.Standard -> "standard"
    TapZone.Mirrored -> "mirrored"
    TapZone.Halves -> "halves"
    TapZone.SwipeOnly -> "swipe_only"
}

internal fun tapZoneFromSettingValue(value: String): TapZone? = when (value) {
    "standard" -> TapZone.Standard
    "mirrored", "reversed" -> TapZone.Mirrored
    "halves" -> TapZone.Halves
    "swipe_only" -> TapZone.SwipeOnly
    else -> null
}

internal fun TapZone.nameKey(): String = when (this) {
    TapZone.Standard -> "settings-tap-zones-edges"
    TapZone.Mirrored -> "settings-tap-zones-left-handed"
    TapZone.Halves -> "settings-tap-zones-halves"
    TapZone.SwipeOnly -> "settings-tap-zones-swipe-only"
}

internal fun Rotation.settingValue(): String = when (this) {
    Rotation.FollowPhone -> "follow_phone"
    Rotation.Portrait -> "portrait"
    Rotation.Landscape -> "landscape"
}

internal fun rotationFromSettingValue(value: String): Rotation? = when (value) {
    "follow_phone" -> Rotation.FollowPhone
    "portrait" -> Rotation.Portrait
    "landscape" -> Rotation.Landscape
    else -> null
}

private fun Rotation.nameKey(): String = when (this) {
    Rotation.FollowPhone -> "settings-rotation-follow-phone"
    Rotation.Portrait -> "settings-rotation-portrait"
    Rotation.Landscape -> "settings-rotation-landscape"
}

internal fun FixedFit.settingValue(): String = when (this) {
    FixedFit.Page -> "page"
    FixedFit.Width -> "width"
    FixedFit.Zoom -> "zoom"
}

internal fun fixedFitFromSettingValue(value: String): FixedFit? = when (value) {
    "page" -> FixedFit.Page
    "width" -> FixedFit.Width
    "zoom" -> FixedFit.Zoom
    else -> null
}

internal fun FixedFit.nameKey(): String = when (this) {
    FixedFit.Page -> "settings-fixed-fit-page"
    FixedFit.Width -> "settings-fixed-fit-width"
    FixedFit.Zoom -> "settings-fixed-fit-zoom"
}

internal fun FixedCrop.settingValue(): String = when (this) {
    FixedCrop.Off -> "off"
    FixedCrop.Auto -> "auto"
    FixedCrop.Manual -> "manual"
}

internal fun fixedCropFromSettingValue(value: String): FixedCrop? = when (value) {
    "off" -> FixedCrop.Off
    "auto" -> FixedCrop.Auto
    "manual" -> FixedCrop.Manual
    else -> null
}

internal fun FixedCrop.nameKey(): String = when (this) {
    FixedCrop.Off -> "settings-fixed-trim-off"
    FixedCrop.Auto -> "settings-fixed-trim-auto"
    FixedCrop.Manual -> "settings-fixed-trim-manual"
}

internal fun FixedLayout.settingValue(): String = when (this) {
    FixedLayout.Single -> "single"
    FixedLayout.Continuous -> "continuous"
}

internal fun fixedLayoutFromSettingValue(value: String): FixedLayout? = when (value) {
    "single" -> FixedLayout.Single
    "continuous" -> FixedLayout.Continuous
    else -> null
}

internal fun FixedLayout.nameKey(): String = when (this) {
    FixedLayout.Single -> "settings-fixed-layout-single"
    FixedLayout.Continuous -> "settings-fixed-layout-continuous"
}

/** Shared rows for PDF/comic defaults (Settings) and per-book View (reader sheet). */
fun fixedViewRows(
    view: FixedPageView,
    defaults: Boolean,
    resetEnabled: Boolean = true,
): List<SettingRow> = buildList {
    add(
        SettingChoice(
            id = SettingIds.FixedFit,
            name = key("settings-fixed-fit"),
            options = FixedFit.entries.map { SettingChoiceOption(it.settingValue(), key(it.nameKey())) },
            selected = view.fit.settingValue(),
            words = "settings-words-fixed-fit",
        ),
    )
    if (view.fit == FixedFit.Zoom) {
        add(
            SettingRange(
                id = SettingIds.FixedZoom,
                name = key("settings-fixed-zoom"),
                value = view.zoom,
                min = 100,
                max = 500,
                step = 1,
                valueKey = "settings-fixed-zoom-value",
                valueArg = "percent",
                words = "settings-words-fixed-zoom",
            ),
        )
        add(SettingNote(id = "fixed-zoom-note", name = key("settings-fixed-zoom-note")))
    }
    add(
        SettingChoice(
            id = SettingIds.FixedLayout,
            name = key("settings-fixed-layout"),
            options = FixedLayout.entries.map { SettingChoiceOption(it.settingValue(), key(it.nameKey())) },
            selected = view.layout.settingValue(),
            words = "settings-words-fixed-layout",
        ),
    )
    add(
        SettingChoice(
            id = SettingIds.FixedTrim,
            name = key("settings-fixed-trim"),
            options = FixedCrop.entries.map { SettingChoiceOption(it.settingValue(), key(it.nameKey())) },
            selected = view.crop.settingValue(),
            words = "settings-words-fixed-trim",
        ),
    )
    if (view.crop == FixedCrop.Manual) {
        val trims = listOf(
            Triple(SettingIds.FixedTrimLeft, "settings-fixed-trim-left", view.cropLeft),
            Triple(SettingIds.FixedTrimRight, "settings-fixed-trim-right", view.cropRight),
            Triple(SettingIds.FixedTrimTop, "settings-fixed-trim-top", view.cropTop),
            Triple(SettingIds.FixedTrimBottom, "settings-fixed-trim-bottom", view.cropBottom),
        )
        for ((id, nameKey, value) in trims) {
            add(
                SettingRange(
                    id = id,
                    name = key(nameKey),
                    value = value,
                    min = 0,
                    max = 24,
                    step = 1,
                    valueKey = "settings-fixed-trim-value",
                    valueArg = "percent",
                    words = "settings-words-fixed-trim",
                ),
            )
        }
    }
    add(
        SettingRange(
            id = SettingIds.FixedContrast,
            name = key("settings-fixed-contrast"),
            value = view.contrast,
            min = 60,
            max = 180,
            step = 1,
            valueKey = "settings-fixed-contrast-value",
            valueArg = "percent",
            words = "settings-words-fixed-contrast",
        ),
    )
    add(
        SettingSwitch(
            id = SettingIds.FixedInvert,
            name = key("settings-fixed-invert"),
            checked = view.invert,
            words = "settings-words-fixed-invert",
        ),
    )
    add(
        SettingAction(
            id = SettingIds.FixedReset,
            name = key(if (defaults) "settings-fixed-reset-defaults" else "settings-fixed-reset-book"),
            icon = SettingIcon.Refresh,
            words = "settings-words-fixed-reset",
            enabled = resetEnabled,
        ),
    )
}

internal fun TextAlignment.settingValue(): String = when (this) {
    TextAlignment.Book -> "book"
    TextAlignment.Left -> "left"
    TextAlignment.Justify -> "justify"
}

internal fun textAlignmentFromSettingValue(value: String): TextAlignment? = when (value) {
    "book" -> TextAlignment.Book
    "left" -> TextAlignment.Left
    "justify" -> TextAlignment.Justify
    else -> null
}

private fun TextAlignment.nameKey(): String = when (this) {
    TextAlignment.Book -> "settings-alignment-book"
    TextAlignment.Left -> "settings-alignment-left"
    TextAlignment.Justify -> "settings-alignment-both-margins"
}

/**
 * The four paragraph choices, from the bridge's [ParagraphsMode] plus
 * [TypographySettings.spacedIndent], which separates Space between from Both.
 */
internal fun paragraphStyleValue(paragraphs: ParagraphsMode, spacedIndent: Boolean): String = when {
    paragraphs == ParagraphsMode.Book -> "book"
    paragraphs == ParagraphsMode.Indented -> "indent"
    paragraphs == ParagraphsMode.Spaced && spacedIndent -> "both"
    else -> "spaced"
}

internal fun paragraphsFromSettingValue(value: String): Pair<ParagraphsMode, Boolean>? = when (value) {
    "book" -> ParagraphsMode.Book to false
    "indent" -> ParagraphsMode.Indented to false
    "spaced" -> ParagraphsMode.Spaced to false
    "both" -> ParagraphsMode.Spaced to true
    else -> null
}

private fun paragraphStyleNameKey(value: String): String = when (value) {
    "indent" -> "settings-paragraphs-indent"
    "spaced" -> "settings-paragraphs-space-between"
    "both" -> "settings-paragraphs-both"
    else -> "settings-paragraphs-book"
}

internal fun TapZone.noteKey(): String = when (this) {
    TapZone.Standard -> "settings-tap-zones-edges-note"
    TapZone.Mirrored -> "settings-tap-zones-left-handed-note"
    TapZone.Halves -> "settings-tap-zones-halves-note"
    TapZone.SwipeOnly -> "settings-tap-zones-swipe-only-note"
}

internal fun ReadingDirection.settingValue(): String = when (this) {
    ReadingDirection.Automatic -> "automatic"
    ReadingDirection.LeftToRight -> "ltr"
    ReadingDirection.RightToLeft -> "rtl"
}

internal fun readingDirectionFromSettingValue(value: String): ReadingDirection? = when (value) {
    "automatic" -> ReadingDirection.Automatic
    "ltr" -> ReadingDirection.LeftToRight
    "rtl" -> ReadingDirection.RightToLeft
    else -> null
}

private fun ReadingDirection.nameKey(): String = when (this) {
    ReadingDirection.Automatic -> "settings-direction-automatic"
    ReadingDirection.LeftToRight -> "settings-direction-left-to-right"
    ReadingDirection.RightToLeft -> "settings-direction-right-to-left"
}

private fun readingDirectionValue(direction: ReadingDirection, automaticRtl: Boolean): SettingText =
    if (direction != ReadingDirection.Automatic) {
        key(direction.nameKey())
    } else {
        SettingText.Combine(
            listOf(
                key("settings-direction-automatic"),
                key(if (automaticRtl) "settings-direction-right-to-left" else "settings-direction-left-to-right"),
            ),
        )
    }

internal fun key(id: String, vararg args: Pair<String, String>): SettingText.Key =
    SettingText.Key(id, if (args.isEmpty()) emptyMap() else mapOf(*args))

/**
 * Builds a page's rows from the current settings; null settings leaves data
 * pages empty. The Text page's rows need [limits], the engine's ranges,
 * steps and defaults; without them it stays empty until they are read.
 */
fun settingsPage(
    page: SettingsPage,
    settings: PhoneSettings?,
    fonts: List<BookFont> = emptyList(),
    origin: SettingsOrigin = SettingsOrigin(),
    language: AppLanguageState = AppLanguageState(),
    version: String = "",
    discovery: DiscoverySettings = DiscoverySettings(),
    limits: TextSettingsLimits? = null,
    /** The saved daily goal, for the Home and Library page's row; null while it isn't read yet. */
    goal: StatsGoal? = null,
    /** Progress sync's setup and last result, for the Sync pages. */
    sync: SyncPageData = SyncPageData(),
    /** Storyteller's setup and sync status, for the Storyteller page. */
    storyteller: StorytellerPageData = StorytellerPageData(),
): SettingsPageData =
    when (page) {
        SettingsPage.Root -> SettingsPageData(
            page,
            key("settings-title"),
            rootRows(settings, language, discovery, sync, storyteller),
        )
        SettingsPage.HomeAndLibrary -> SettingsPageData(
            page, key("settings-home-library"), homeAndLibraryRows(settings, discovery, goal),
        )
        SettingsPage.FilesAndDiscovery -> SettingsPageData(
            page, key("discovery-title"), filesAndDiscoveryRows(discovery),
        )
        SettingsPage.SkippedFiles -> SettingsPageData(page, key("discovery-skipped-title"), emptyList())
        SettingsPage.Reading -> SettingsPageData(
            page, key("settings-reading"), settings?.let { readingRows(it, origin, limits) }.orEmpty(),
        )
        SettingsPage.Highlights -> SettingsPageData(
            page, key("settings-highlights"), settings?.let(::highlightsRows).orEmpty(),
        )
        SettingsPage.Turns -> SettingsPageData(
            page, key("settings-page-turns"), settings?.let(::turnsRows).orEmpty(),
        )
        SettingsPage.Screen -> SettingsPageData(
            page, key("settings-page-screen"), settings?.let { screenRows(it, origin) }.orEmpty(),
        )
        SettingsPage.FixedDefaults -> SettingsPageData(
            page,
            key("settings-fixed-defaults"),
            settings?.let {
                fixedViewRows(it.fixedView, defaults = true) +
                    SettingNote(SettingIds.FixedDefaultsNote, key("settings-fixed-defaults-note"))
            }.orEmpty(),
        )
        SettingsPage.ReadingDirection -> SettingsPageData(
            page, key("settings-reading-direction"), readingDirectionRows(origin),
        )
        SettingsPage.Text -> SettingsPageData(
            page,
            key("settings-text"),
            if (settings != null && limits != null) textRows(settings, limits, origin) else emptyList(),
        )
        SettingsPage.ReadingTheme -> SettingsPageData(
            page, key("settings-reading-theme"), settings?.let { readingThemeRows(it, origin) }.orEmpty(),
        )
        SettingsPage.Typeface -> SettingsPageData(page, key("reader-settings-font"), emptyList())
        SettingsPage.PageLayout -> SettingsPageData(
            page, key("settings-page-layout"), settings?.let { layoutRows(it, origin) }.orEmpty(),
        )
        SettingsPage.Appearance -> SettingsPageData(
            page, key("settings-appearance"), settings?.let { appearanceRows(it, language) }.orEmpty(),
        )
        SettingsPage.Language -> SettingsPageData(page, key("settings-language"), languageRows(language))
        SettingsPage.HelpAndAbout -> SettingsPageData(page, key("settings-help-about"), helpRows(version, settings))
        // Drawn by FeedbackScreen: its draft is no setting.
        SettingsPage.Feedback -> SettingsPageData(page, key("settings-feedback"), emptyList())
        SettingsPage.Guide -> SettingsPageData(page, key("settings-guide"), guideRows())
        SettingsPage.License -> SettingsPageData(page, key("settings-license"), licenseRows())
        SettingsPage.Credits -> SettingsPageData(page, key("settings-credits"), creditsRows())
        SettingsPage.Search -> SettingsPageData(page, key("settings-search"), emptyList())
        SettingsPage.Sync -> SettingsPageData(page, key("sync-title"), syncRows(sync, settings))
        SettingsPage.SyncServer -> SettingsPageData(page, key("sync-server"), syncServerRows(sync))
        SettingsPage.Storyteller -> SettingsPageData(page, key("storyteller-title"), storytellerRows(storyteller))
        SettingsPage.Audio -> SettingsPageData(page, key("settings-audio"), settings?.let(::audioRows).orEmpty())
        SettingsPage.Advanced -> SettingsPageData(page, key("settings-advanced"), settings?.let(::advancedRows).orEmpty())
    }

private fun rootRows(
    settings: PhoneSettings?,
    language: AppLanguageState,
    discovery: DiscoverySettings,
    sync: SyncPageData,
    storyteller: StorytellerPageData,
): List<SettingRow> = listOf(
    SettingPageRow(
        id = SettingsPage.Reading.id,
        name = key("settings-reading"),
        hint = key("settings-reading-hint"),
        icon = SettingIcon.BookOpen,
        words = "settings-words-reading",
        target = SettingsTarget.Page(SettingsPage.Reading),
    ),
    SettingPageRow(
        id = SettingsPage.Appearance.id,
        name = key("settings-appearance"),
        value = settings?.let {
            SettingText.Combine(
                listOf(
                    key(it.appPalette.nameKey()),
                    key(it.appMode.nameKey()),
                    SettingText.Raw(language.resolvedName),
                ),
            )
        },
        icon = SettingIcon.Palette,
        words = "settings-words-appearance",
        target = SettingsTarget.Page(SettingsPage.Appearance),
    ),
    SettingPageRow(
        id = SettingsPage.Audio.id,
        name = key("settings-audio"),
        hint = key("settings-audio-hint"),
        icon = SettingIcon.Headphones,
        words = "settings-words-audio",
        target = SettingsTarget.Page(SettingsPage.Audio),
    ),
    SettingPageRow(
        id = SettingsPage.HomeAndLibrary.id,
        name = key("settings-home-library"),
        hint = key("settings-home-library-hint"),
        icon = SettingIcon.Library,
        words = "settings-words-home-library",
        target = SettingsTarget.Page(SettingsPage.HomeAndLibrary),
    ),
    SettingPageRow(
        id = SettingIds.Dictionaries,
        name = key("dictionaries-page-title"),
        hint = key("settings-dictionaries-hint"),
        icon = SettingIcon.BookA,
        words = "settings-words-dictionaries",
        target = SettingsTarget.Dictionaries,
    ),
    SettingPageRow(
        id = SettingsPage.Sync.id,
        name = key("sync-title"),
        value = syncRootValue(sync),
        icon = SettingIcon.Cloud,
        alert = sync.setup?.username != null && sync.status.loginRejected,
        words = "settings-words-sync",
        target = SettingsTarget.Page(SettingsPage.Sync),
    ),
    SettingPageRow(
        id = SettingsPage.Storyteller.id,
        name = key("storyteller-title"),
        value = storytellerRootValue(storyteller),
        icon = SettingIcon.Globe,
        alert = storyteller.setup?.signedIn == true && storyteller.status.authPaused,
        words = "settings-words-storyteller",
        target = SettingsTarget.Page(SettingsPage.Storyteller),
    ),
    SettingPageRow(
        id = SettingsPage.Advanced.id,
        name = key("settings-advanced"),
        hint = key("settings-advanced-hint"),
        icon = SettingIcon.Settings,
        words = "settings-words-advanced",
        target = SettingsTarget.Page(SettingsPage.Advanced),
    ),
    SettingPageRow(
        id = SettingsPage.HelpAndAbout.id,
        name = key("settings-help-about"),
        hint = key("settings-help-about-hint"),
        icon = SettingIcon.HelpCircle,
        words = "settings-words-help-about",
        target = SettingsTarget.Page(SettingsPage.HelpAndAbout),
    ),
)

private fun countText(id: String, count: Int): SettingText = SettingText.Count(id, count)

/** The speeds the page offers; the player's sheet reaches every one between. */
private val PAGE_SPEEDS = listOf(0.5f, 0.75f, 1f, 1.1f, 1.25f, 1.5f, 1.75f, 2f, 2.5f, 3f)

/** A resume's longest rewinds offered; 0 is off. */
private val PAGE_REWINDS = listOf(0, 5, 10, 15)

private val readaloudHighlights = listOf(
    ReadaloudHighlight.Tint to "settings-readaloud-highlight-tint",
    ReadaloudHighlight.Text to "settings-readaloud-highlight-text",
    ReadaloudHighlight.Underline to "settings-readaloud-highlight-underline",
    ReadaloudHighlight.Dim to "settings-readaloud-highlight-dim",
)

private val readaloudMotionPresets = listOf(
    0 to "settings-readaloud-motion-off",
    300 to "settings-readaloud-motion-fast",
    700 to "settings-readaloud-motion-normal",
    1000 to "settings-readaloud-motion-slow",
)

private fun motionMs(ms: Int) = key("settings-readaloud-motion-value", "ms" to ms.toString())

/** A readaloud's own settings, for Settings and the reader's Readaloud sheet. */
internal fun readaloudRows(settings: PhoneSettings): List<SettingRow> = readaloudMarkRows(settings) + SettingChoice(
    id = SettingIds.ReadaloudMotion,
    name = key("settings-readaloud-motion"),
    options = readaloudMotionPresets.map { (ms, name) -> SettingChoiceOption(ms.toString(), key(name)) },
    selected = settings.readaloudMotionMs.toString(),
    words = "settings-words-readaloud-motion",
    unmatched = motionMs(settings.readaloudMotionMs),
) + SettingRange(
    id = SettingIds.ReadaloudMotionTime,
    name = key("settings-readaloud-motion-time"),
    hint = key("settings-readaloud-motion-hint"),
    value = settings.readaloudMotionMs,
    min = 0,
    max = 1500,
    step = 10,
    valueKey = "settings-readaloud-motion-value",
    valueArg = "ms",
    words = "settings-words-readaloud-motion",
) + SettingSwitch(
    id = SettingIds.ReadaloudDoubleTap,
    name = key("settings-readaloud-double-tap"),
    checked = settings.readaloudDoubleTap,
    hint = key("settings-readaloud-double-tap-description"),
    words = "settings-words-readaloud-double-tap",
)

/** How the spoken sentence is marked. Dimming the rest has no colour. */
internal fun readaloudMarkRows(settings: PhoneSettings): List<SettingChoice> = listOfNotNull(
    SettingChoice(
        id = SettingIds.ReadaloudHighlight,
        name = key("settings-readaloud-highlight"),
        options = readaloudHighlights.map { (style, name) -> SettingChoiceOption(style.name, key(name)) },
        selected = settings.readaloudHighlight.name,
        hint = key("settings-readaloud-highlight-hint"),
        words = "settings-words-readaloud-highlight",
    ),
    SettingChoice(
        id = SettingIds.ReadaloudColor,
        name = key("settings-readaloud-color"),
        options = listOf(SettingChoiceOption(ACCENT_COLOR, key("settings-readaloud-color-accent"))) +
            highlightColorOptions(),
        selected = settings.readaloudColor?.settingValue() ?: ACCENT_COLOR,
        look = ChoiceLook.HighlightColors,
        words = "settings-words-readaloud-color",
    ).takeIf { settings.readaloudHighlight != ReadaloudHighlight.Dim },
)

/** These settings with [value] picked in the row [id] of [readaloudMarkRows]. */
internal fun PhoneSettings.withReadaloudMark(id: String, value: String): PhoneSettings = when (id) {
    SettingIds.ReadaloudHighlight ->
        copy(readaloudHighlight = ReadaloudHighlight.entries.firstOrNull { it.name == value } ?: readaloudHighlight)
    SettingIds.ReadaloudColor -> copy(readaloudColor = highlightColorFromSettingValue(value))
    else -> this
}

/** The value of a colour choice that isn't a highlight colour: the app's accent. */
private const val ACCENT_COLOR = "accent"

private fun highlightColorOptions() = HighlightColor.entries.map { color ->
    SettingChoiceOption(color.settingValue(), key(highlightColorKey(color)), swatch = color)
}

private fun audioRows(settings: PhoneSettings): List<SettingRow> {
    // A value set elsewhere stays selectable beside the offered ones.
    val speeds = (PAGE_SPEEDS + settings.playbackSpeed).distinct().sorted()
    val rewinds = (PAGE_REWINDS + settings.autoRewindSecs).distinct().sorted()
    fun step(id: String, name: String, value: Int) = SettingRange(
        id = id,
        name = key(name),
        value = value,
        min = 5,
        max = 60,
        step = 5,
        valueKey = "settings-audio-seconds",
        valueArg = "seconds",
        words = "settings-words-audio-skip",
    )
    return listOf(
        SettingHeading("audio-playback-heading", key("settings-audio-playback")),
        SettingSelect(
            id = SettingIds.PlaybackSpeed,
            name = key("settings-audio-speed"),
            options = speeds.map {
                SettingChoiceOption(it.toString(), key("player-speed-value", "speed" to speedText(it)))
            },
            selected = settings.playbackSpeed.toString(),
            hint = key("settings-audio-speed-hint"),
            words = "settings-words-audio-speed",
        ),
        SettingSwitch(
            id = SettingIds.SkipSilence,
            name = key("settings-audio-skip-silence"),
            checked = settings.skipSilence,
            hint = key("settings-audio-skip-silence-hint"),
            words = "settings-words-audio-skip-silence",
        ),
        SettingSwitch(
            id = SettingIds.VolumeBoost,
            name = key("settings-audio-volume-boost"),
            checked = settings.volumeBoost,
            hint = key("settings-audio-volume-boost-hint"),
            words = "settings-words-audio-volume-boost",
        ),
        SettingSelect(
            id = SettingIds.AutoRewind,
            name = key("settings-audio-rewind"),
            options = rewinds.map {
                val name = if (it == 0) key("settings-audio-rewind-off") else countText("settings-audio-rewind-up-to", it)
                SettingChoiceOption(it.toString(), name)
            },
            selected = settings.autoRewindSecs.toString(),
            hint = key("settings-audio-rewind-hint"),
            words = "settings-words-audio-rewind",
        ),
        step(SettingIds.SkipBack, "settings-audio-skip-back", settings.skipBackSecs),
        step(SettingIds.SkipForward, "settings-audio-skip-forward", settings.skipForwardSecs),
        SettingHeading("audio-sleep-heading", key("player-sleep-timer")),
        SettingSwitch(
            id = SettingIds.ShakeExtend,
            name = key("settings-audio-shake"),
            checked = settings.sleepShakeExtend,
            hint = key("settings-audio-shake-hint"),
            words = "settings-words-audio-shake",
        ),
        SettingHeading("audio-player-heading", key("settings-audio-player")),
        SettingSwitch(
            id = SettingIds.PlayerCoverColor,
            name = key("player-cover-colors"),
            checked = settings.playerCoverColor,
            words = "settings-words-audio-colors",
        ),
        SettingHeading("audio-readaloud-heading", key("settings-readaloud")),
    ) + readaloudRows(settings)
}

private fun advancedRows(settings: PhoneSettings): List<SettingRow> = listOf(
    SettingSwitch(
        id = SettingIds.AudioOffload,
        name = key("settings-advanced-audio-offload"),
        checked = settings.audioOffload,
        hint = key("settings-advanced-audio-offload-hint"),
        words = "settings-words-audio-offload",
    ),
)

/** What the Settings root shows for Sync. */
private fun syncRootValue(sync: SyncPageData): SettingText {
    val setup = sync.setup
    if (setup?.username == null) return key("sync-not-set")
    if (!setup.on) return key("sync-off")
    if (sync.status.loginRejected) return setup.server.wrongLogin()
    return SettingText.Combine(listOf(key("sync-on"), SettingText.Raw(setup.server.displayName)))
}

/** A rejected login in a row's few words; Readest has no username or password to fix. */
private fun SyncServer.wrongLogin(): SettingText =
    key(if (this == SyncServer.Readest) "sync-wrong-login-readest" else "sync-wrong-login")

/** The saved login covers what the fields show; null is an untouched field. */
internal fun SyncSetup.hasLoginFor(typedAddress: String?, typedUsername: String?): Boolean =
    username != null &&
        (typedAddress == null || typedAddress.trim() == address.orEmpty()) &&
        (typedUsername == null || typedUsername.trim() == username)

/** The server's own name: a proper noun, never translated. */
internal val SyncServer.displayName: String
    get() = when (this) {
        SyncServer.BookOrbit -> "BookOrbit"
        SyncServer.KoReader -> "KOReader"
        SyncServer.CrossPoint -> "CrossPoint"
        SyncServer.Readest -> "Readest"
        SyncServer.Other -> "Other"
    }

internal fun SyncServer.settingValue(): String = when (this) {
    SyncServer.BookOrbit -> "bookorbit"
    SyncServer.KoReader -> "koreader"
    SyncServer.CrossPoint -> "crosspoint"
    SyncServer.Readest -> "readest"
    SyncServer.Other -> "other"
}

internal fun syncServerFromValue(value: String): SyncServer? =
    SyncServer.entries.firstOrNull { it.settingValue() == value }

/** The servers whose address is typed; the others build it in. */
internal val SyncServer.hasAddress: Boolean
    get() = this == SyncServer.BookOrbit || this == SyncServer.Other

internal fun SyncMatching.settingValue(): String = when (this) {
    SyncMatching.Contents -> "contents"
    SyncMatching.FileName -> "filename"
}

internal fun syncMatchingFromValue(value: String): SyncMatching? =
    SyncMatching.entries.firstOrNull { it.settingValue() == value }

/** The Sync page: one switch, the Server row, the automatic move and Sync now. */
private fun syncRows(sync: SyncPageData, settings: PhoneSettings?): List<SettingRow> {
    val setup = sync.setup
    val server = SettingPageRow(
        id = SettingsPage.SyncServer.id,
        name = key("sync-server"),
        icon = SettingIcon.Globe,
        value = when {
            setup?.username == null -> key("sync-not-set")
            sync.status.loginRejected -> setup.server.wrongLogin()
            else -> SettingText.Combine(
                listOf(SettingText.Raw(setup.server.displayName), SettingText.Raw(isolateBidi(setup.username))),
            )
        },
        alert = setup?.username != null && sync.status.loginRejected,
        words = "settings-words-sync-server",
        target = SettingsTarget.Page(SettingsPage.SyncServer),
    )
    if (setup?.username == null) {
        return listOf(SettingNote(SettingIds.SyncServerNote, key("sync-note-not-set")), server)
    }
    val on = SettingSwitch(
        id = SettingIds.SyncOn,
        name = key("sync-label"),
        checked = setup.on,
        hint = key(if (setup.on) "sync-on-hint" else "sync-off-hint"),
        icon = SettingIcon.Cloud,
        words = "settings-words-sync-on",
    )
    // The Server row stays: a login mistyped at first leaves sync off.
    if (!setup.on) return listOf(on, server)
    return listOf(
        on,
        server,
        SettingSwitch(
            id = SettingIds.SyncAuto,
            name = key("sync-auto"),
            checked = settings?.syncAuto == true,
            hint = key(if (setup.canMove) "sync-auto-hint" else "sync-auto-hint-asks"),
            icon = SettingIcon.BookOpen,
            words = "settings-words-sync-auto",
        ),
        SettingAction(
            id = SettingIds.SyncNow,
            name = key("sync-now"),
            icon = SettingIcon.Refresh,
            value = syncLastText(sync),
            enabled = !sync.busy,
            alert = sync.status.loginRejected,
            words = "settings-words-sync-now",
        ),
    )
}

/** The Server page: the service, its sign-in and what it takes. */
private fun syncServerRows(sync: SyncPageData): List<SettingRow> {
    val setup = sync.setup
    val server = setup?.server ?: SyncServer.BookOrbit
    val readest = server == SyncServer.Readest
    val rows = mutableListOf<SettingRow>(
        SettingChoice(
            id = SettingIds.SyncService,
            name = key("sync-server"),
            options = SyncServer.entries.map { option ->
                SettingChoiceOption(option.settingValue(), SettingText.Raw(option.displayName), hint = key(option.hintKey()))
            },
            selected = server.settingValue(),
            look = ChoiceLook.List,
            bare = true,
            words = "settings-words-sync-service",
        ),
    )
    if (setup == null) return rows
    rows += SettingHeading("sync-heading-account", key(if (readest) "sync-heading-account" else "sync-heading-sign-in"))
    server.noteKey()?.let { rows += SettingNote("sync-note-server", key(it)) }
    if (readest) {
        if (setup.username != null) {
            rows += SettingNote(
                "sync-readest-signed-in",
                key("sync-readest-signed-in", "user" to isolateBidi(setup.username)),
            )
            rows += syncTestAction(sync, readest = true)
            val signOutFailed = sync.status.readest as? ReadestSignIn.SignOutFailed
            rows += SettingAction(
                id = SettingIds.SyncReadestSignOut,
                name = key("sync-readest-sign-out"),
                icon = SettingIcon.Close,
                value = signOutFailed?.let { syncProblemText(it.problem, server) },
                enabled = !sync.busy,
                alert = signOutFailed != null,
                words = "settings-words-sync-readest-sign-out",
            )
            if (signOutFailed != null) {
                rows += SettingAction(
                    id = SettingIds.SyncReadestForget,
                    name = key("sync-readest-sign-out-anyway"),
                    icon = SettingIcon.Close,
                    enabled = !sync.busy,
                    words = "settings-words-sync-readest-sign-out",
                )
            }
        } else {
            rows += SettingAction(
                id = SettingIds.SyncReadestSignIn,
                name = key("sync-readest-sign-in"),
                icon = SettingIcon.ExternalLink,
                enabled = !sync.busy,
                words = "settings-words-sync-readest-sign-in",
            )
        }
    } else {
        if (server.hasAddress) {
            val address = sync.address ?: setup.address.orEmpty()
            rows += SettingField(
                id = SettingIds.SyncAddress,
                name = key("sync-address"),
                value = address,
                placeholder = SettingText.Raw("https://"),
                hint = syncAddressHint(address),
                words = "settings-words-sync-address",
            )
        }
        rows += SettingField(
            id = SettingIds.SyncUsername,
            name = key("sync-username"),
            value = sync.username ?: setup.username.orEmpty(),
            words = "settings-words-sync-username",
        )
        rows += SettingField(
            id = SettingIds.SyncPassword,
            name = key("sync-password"),
            value = "",
            placeholder = if (setup.hasLoginFor(sync.address, sync.username)) key("sync-password-saved") else null,
            secret = true,
            words = "settings-words-sync-password",
        )
        rows += syncTestAction(sync, readest = false)
        if (setup.username != null) {
            rows += SettingAction(
                id = SettingIds.SyncSignOut,
                name = key("sync-sign-out"),
                icon = SettingIcon.Close,
                enabled = !sync.busy,
                words = "settings-words-sync-sign-out",
            )
        }
    }
    if (setup.sendDetails != null) {
        rows += SettingHeading("sync-heading-send", key("sync-heading-send"))
        rows += SettingSwitch(
            id = SettingIds.SyncDetails,
            name = key("sync-send-details"),
            checked = setup.sendDetails == true,
            hint = key("sync-send-details-hint"),
            icon = SettingIcon.BookText,
            words = "settings-words-sync-details",
        )
        rows += SettingSwitch(
            id = SettingIds.SyncHighlights,
            name = key("sync-send-highlights"),
            checked = setup.sendHighlights == true,
            hint = key(
                when {
                    sync.status.highlightsUnsupported -> "sync-send-highlights-hint-unsupported"
                    readest -> "sync-send-highlights-hint-readest"
                    else -> "sync-send-highlights-hint"
                },
            ),
            icon = SettingIcon.Highlighter,
            words = "settings-words-sync-highlights",
        )
    }
    rows += SettingHeading("sync-heading-matching", key("sync-heading-matching"))
    rows += SettingChoice(
        id = SettingIds.SyncMatch,
        name = key("sync-match"),
        options = listOf(
            SettingChoiceOption(SyncMatching.Contents.settingValue(), key("sync-match-contents")),
            SettingChoiceOption(SyncMatching.FileName.settingValue(), key("sync-match-filename")),
        ),
        selected = setup.matching.settingValue(),
        words = "settings-words-sync-match",
    )
    rows += SettingNote("sync-match-note", key("sync-match-note"))
    return rows
}

private fun SyncServer.hintKey(): String = when (this) {
    SyncServer.BookOrbit -> "sync-service-bookorbit-hint"
    SyncServer.KoReader -> "sync-service-koreader-hint"
    SyncServer.CrossPoint -> "sync-service-crosspoint-hint"
    SyncServer.Readest -> "sync-service-readest-hint"
    SyncServer.Other -> "sync-service-other-hint"
}

private fun SyncServer.noteKey(): String? = when (this) {
    SyncServer.BookOrbit -> "sync-bookorbit-note"
    SyncServer.KoReader -> "sync-koreader-note"
    SyncServer.CrossPoint -> "sync-crosspoint-note"
    SyncServer.Readest -> "sync-readest-note"
    SyncServer.Other -> null
}

private fun syncTestAction(sync: SyncPageData, readest: Boolean): SettingRow = SettingAction(
    id = SettingIds.SyncTest,
    name = key("sync-test"),
    icon = SettingIcon.CircleCheck,
    value = sync.tested?.let(::syncTestText)
        ?: key(if (readest) "sync-test-hint-readest" else "sync-test-hint"),
    enabled = !sync.busy,
    alert = sync.tested?.failed == true,
    words = "settings-words-sync-test",
)

/** What Test connection says it found. */
internal fun syncTestText(result: SyncTestResult): SettingText = result.message
    ?: result.problem?.let { syncProblemText(it, result.server) }
    ?: key(if (result.server.hasAddress) "sync-test-connected" else "sync-test-connected-login")

/** A problem in the reader's words; never more than the answer supports. */
internal fun syncProblemText(problem: SyncProblem, server: SyncServer?): SettingText = when (problem) {
    SyncProblem.LoginRejected -> key(if (server == SyncServer.Readest) "sync-problem-login-readest" else "sync-problem-login")
    SyncProblem.Refused -> key("sync-problem-refused")
    is SyncProblem.Busy -> key("sync-problem-busy")
    is SyncProblem.ServerStatus -> key("sync-problem-status", "code" to problem.code.toString())
    SyncProblem.Offline -> key("sync-problem-offline")
    SyncProblem.Unreachable -> key("sync-problem-unreachable")
    SyncProblem.LocalNetworkDenied -> key("sync-problem-local-network")
    SyncProblem.Unreadable -> key("sync-problem-unreadable")
    SyncProblem.NotSyncServer -> key("sync-problem-not-server")
    SyncProblem.NotKept -> key("sync-problem-not-kept")
    SyncProblem.NewerElsewhere -> key("sync-problem-newer")
    SyncProblem.Off -> key("sync-problem-off")
    SyncProblem.NoLogin -> key("sync-problem-no-login")
    SyncProblem.Storage -> key("sync-problem-storage")
    SyncProblem.Expired -> key("sync-problem-expired")
}

/** The Sync now row's line: the last result and how many books wait. */
private fun syncLastText(sync: SyncPageData): SettingText = SettingText.Computed { strings ->
    val status = sync.status
    val last = status.lastAt
    val problem = status.lastProblem
    val newer = when {
        sync.offers.isEmpty() -> null
        sync.offers.size == 1 -> key("sync-last-newer-one").resolve(strings)
        else -> strings.count("sync-last-newer-many", sync.offers.size.toLong())
    }
    val server = sync.setup?.server
    val base = when {
        status.loginRejected ->
            key(if (server == SyncServer.Readest) "sync-last-wrong-login-readest" else "sync-last-wrong-login").resolve(strings)
        problem == SyncProblem.Offline -> key("sync-last-offline").resolve(strings)
        last == null -> key("sync-last-not-synced").resolve(strings)
        // It worked; [newer] says what was found.
        problem == null || problem == SyncProblem.NewerElsewhere ->
            key("sync-last-synced", "ago" to syncAgo(strings, last)).resolve(strings)
        // Test connection has accepted the login since.
        problem == SyncProblem.LoginRejected ->
            key("sync-last-tried", "ago" to syncAgo(strings, last)).resolve(strings)
        else -> syncProblemText(problem, server).resolve(strings) +
            " " + key("sync-last-tried", "ago" to syncAgo(strings, last)).resolve(strings)
    }
    listOfNotNull(base, newer).joinToString(" ")
}

/** "just now", "5 min ago", "3 hours ago" or "2 days ago". */
internal fun syncAgo(strings: Strings, at: Long): String {
    val minutes = ((nowSeconds() - at).coerceAtLeast(0)) / 60
    val hours = minutes / 60
    return when {
        minutes < 1 -> key("sync-ago-just-now").resolve(strings)
        hours < 1 -> strings.count("sync-ago-minutes", minutes)
        hours < 24 -> strings.count("sync-ago-hours", hours)
        else -> strings.count("sync-ago-days", hours / 24)
    }
}

/** A live note about a typed address, before it is saved. */
internal fun syncAddressHint(address: String): SettingText? {
    val trimmed = address.trim()
    if (trimmed.isEmpty()) return null
    if (trimmed.any { it.isWhitespace() || it.isISOControl() }) return key("sync-address-spaces")
    val rest = when {
        trimmed.startsWith("https://", ignoreCase = true) -> trimmed.drop(8)
        trimmed.startsWith("http://", ignoreCase = true) -> trimmed.drop(7)
        else -> return key("sync-address-scheme")
    }
    if (rest.isEmpty()) return key("sync-address-scheme")
    if (trimmed.startsWith("http:", ignoreCase = true)) return key("sync-address-http")
    return null
}

/** What the Settings root shows for Storyteller. */
private fun storytellerRootValue(storyteller: StorytellerPageData): SettingText {
    val setup = storyteller.setup
    if (setup == null || !setup.signedIn) return key("storyteller-not-set")
    if (storyteller.status.authPaused) return key("storyteller-auth-paused-short")
    return key(if (setup.syncEnabled) "storyteller-connected" else "storyteller-connected-sync-off")
}

/** The Storyteller page: server setup, browser, API token or password sign-in, test, sync and sign-out. */
private fun storytellerRows(storyteller: StorytellerPageData): List<SettingRow> {
    val setup = storyteller.setup
    if (setup == null) {
        return listOf(SettingNote(SettingIds.StorytellerNote, key("storyteller-note-not-set")))
    }
    val rows = mutableListOf<SettingRow>()
    if (!setup.signedIn) {
        rows += SettingNote(SettingIds.StorytellerNote, key("storyteller-note-not-set"))
        rows += SettingHeading("storyteller-heading-sign-in", key("sync-heading-sign-in"))
        rows += storytellerSignInRows(storyteller, setup.address)
        return rows
    }
    if (storyteller.status.authPaused) {
        rows += SettingNote(SettingIds.StorytellerAuthPaused, key("storyteller-auth-paused-note"))
    }
    rows += SettingHeading("storyteller-heading-account", key("sync-heading-account"))
    val displayAddress = isolateBidi(safeDisplayName(setup.address))
    rows += SettingInfo(
        id = SettingIds.StorytellerServerInfo,
        name = key("storyteller-address"),
        value = SettingText.Raw(displayAddress),
        icon = SettingIcon.Globe,
        words = "settings-words-storyteller-address",
    )
    val testResult = storyteller.tested?.takeIf { it.source == StorytellerTestSource.Test }
    rows += SettingAction(
        id = SettingIds.StorytellerTest,
        name = key("sync-test"),
        icon = SettingIcon.CircleCheck,
        value = testResult?.let(::storytellerTestText) ?: key("storyteller-test-hint"),
        enabled = !storyteller.busy,
        alert = testResult?.failed == true,
        words = "settings-words-storyteller-test",
    )
    rows += SettingAction(
        id = SettingIds.StorytellerSignOut,
        name = key("sync-sign-out"),
        icon = SettingIcon.Close,
        enabled = !storyteller.busy,
        words = "settings-words-storyteller-sign-out",
    )
    rows += SettingHeading("storyteller-heading-sync", key("storyteller-heading-sync"))
    rows += SettingSwitch(
        id = SettingIds.StorytellerSyncOn,
        name = key("storyteller-sync-label"),
        checked = setup.syncEnabled,
        hint = key(if (setup.syncEnabled) "storyteller-sync-on-hint" else "storyteller-sync-off-hint"),
        icon = SettingIcon.Cloud,
        enabled = !storyteller.busy,
        words = "settings-words-storyteller-sync",
    )
    if (setup.syncEnabled) {
        rows += SettingAction(
            id = SettingIds.StorytellerSyncNow,
            name = key("sync-now"),
            icon = SettingIcon.Refresh,
            value = storytellerSyncStatusText(storyteller),
            enabled = !storyteller.busy,
            alert = storyteller.status.authPaused || storyteller.status.lastProblem != null,
            words = "settings-words-sync-now",
        )
    }
    val showReauth = storyteller.status.authPaused ||
        storyteller.reauthRequested ||
        storyteller.tested?.problem == StorytellerProblem.LoginRejected ||
        storyteller.tested?.problem == StorytellerProblem.NotAllowed
    if (showReauth) {
        rows += SettingHeading("storyteller-heading-reauth", key("storyteller-heading-reauth"))
        rows += storytellerSignInRows(storyteller, setup.address)
    }
    return rows
}

private fun storytellerSignInRows(storyteller: StorytellerPageData, savedAddress: String): List<SettingRow> {
    storyteller.browserSignIn?.let { return storytellerWaitingRows(it) }
    val address = storyteller.address ?: savedAddress
    val rows = mutableListOf<SettingRow>(
        SettingChoice(
            id = SettingIds.StorytellerAuthMode,
            name = key("storyteller-auth-mode"),
            options = listOf(
                SettingChoiceOption(StorytellerAuthMode.Browser.value, key("storyteller-auth-browser")),
                SettingChoiceOption(StorytellerAuthMode.Token.value, key("storyteller-auth-token")),
                SettingChoiceOption(StorytellerAuthMode.Password.value, key("storyteller-auth-password")),
            ),
            selected = storyteller.authMode.value,
            words = "settings-words-storyteller-auth",
        ),
        SettingField(
            id = SettingIds.StorytellerAddress,
            name = key("storyteller-address"),
            value = address,
            placeholder = SettingText.Raw("https://"),
            hint = syncAddressHint(address),
            words = "settings-words-storyteller-address",
        ),
    )
    val browser = storyteller.authMode == StorytellerAuthMode.Browser
    when (storyteller.authMode) {
        StorytellerAuthMode.Browser -> Unit
        StorytellerAuthMode.Token -> {
            rows += SettingField(
                id = SettingIds.StorytellerToken,
                name = key("storyteller-token"),
                value = "",
                hint = key("storyteller-token-hint"),
                secret = true,
                words = "settings-words-storyteller-token",
            )
        }
        StorytellerAuthMode.Password -> {
            rows += SettingField(
                id = SettingIds.StorytellerUsername,
                name = key("sync-username"),
                value = storyteller.username,
                words = "settings-words-sync-username",
            )
            rows += SettingField(
                id = SettingIds.StorytellerPassword,
                name = key("sync-password"),
                value = "",
                secret = true,
                words = "settings-words-sync-password",
            )
        }
    }
    val signInResult = storyteller.tested?.takeIf { it.source == StorytellerTestSource.SignIn }
    rows += SettingAction(
        id = SettingIds.StorytellerSignIn,
        name = key(if (browser) "storyteller-web-sign-in" else "storyteller-sign-in"),
        icon = if (browser) SettingIcon.Globe else SettingIcon.CircleCheck,
        value = signInResult?.let(::storytellerTestText)
            ?: key(if (browser) "storyteller-web-sign-in-hint" else "storyteller-sign-in-hint"),
        enabled = !storyteller.busy,
        alert = signInResult?.failed == true,
        words = "settings-words-storyteller-auth",
    )
    return rows
}

/** In place of the form while the user approves the sign-in in the browser. */
private fun storytellerWaitingRows(signIn: StorytellerBrowserSignIn): List<SettingRow> = listOf(
    SettingInfo(
        id = SettingIds.StorytellerWebCode,
        name = key("storyteller-web-waiting"),
        value = key("storyteller-web-code", "code" to signIn.code),
        icon = SettingIcon.Globe,
    ),
    SettingLink(
        id = SettingIds.StorytellerWebOpen,
        name = key("storyteller-web-open"),
        url = signIn.link,
        icon = SettingIcon.Refresh,
    ),
    SettingAction(
        id = SettingIds.StorytellerWebCancel,
        name = key("storyteller-web-cancel"),
        icon = SettingIcon.Close,
    ),
)

/** What the last Storyteller sign-in or connection test answered. */
internal fun storytellerTestText(result: StorytellerTestResult): SettingText = result.message
    ?: result.problem?.let(::storytellerProblemText)
    ?: key("storyteller-test-connected")

/** A Storyteller problem in the reader's words. */
internal fun storytellerProblemText(problem: StorytellerProblem): SettingText = when (problem) {
    StorytellerProblem.NoAddress -> key("sync-address-required")
    StorytellerProblem.AddressSpaces -> key("sync-address-spaces")
    StorytellerProblem.AddressScheme -> key("sync-address-scheme")
    StorytellerProblem.AddressHasLogin -> key("sync-address-login")
    StorytellerProblem.AddressInvalid -> key("storyteller-address-invalid")
    StorytellerProblem.BadLogin -> key("storyteller-problem-bad-login")
    StorytellerProblem.SignedOut -> key("storyteller-problem-signed-out")
    StorytellerProblem.LoginRejected -> key("storyteller-problem-login")
    StorytellerProblem.NoBrowserSignIn -> key("storyteller-problem-no-browser")
    StorytellerProblem.SignInDenied -> key("storyteller-problem-denied")
    StorytellerProblem.SignInExpired -> key("storyteller-problem-expired")
    StorytellerProblem.NotAllowed -> key("storyteller-problem-not-allowed")
    StorytellerProblem.SyncNotAllowed -> key("storyteller-problem-sync-not-allowed")
    StorytellerProblem.SyncOff -> key("storyteller-problem-sync-off")
    is StorytellerProblem.Busy -> key("sync-problem-busy")
    StorytellerProblem.Offline -> key("sync-problem-offline")
    StorytellerProblem.Unreachable -> key("sync-problem-unreachable")
    StorytellerProblem.LocalNetworkDenied -> key("sync-problem-local-network")
    StorytellerProblem.NotSecure -> key("storyteller-problem-not-secure")
    StorytellerProblem.Redirected -> key("storyteller-problem-redirected")
    StorytellerProblem.NotStoryteller -> key("storyteller-problem-not-server")
    StorytellerProblem.NotFound -> key("storyteller-problem-not-found")
    is StorytellerProblem.ServerStatus -> key("sync-problem-status", "code" to problem.code.toString())
    StorytellerProblem.TooLarge -> key("storyteller-problem-too-large")
    StorytellerProblem.NoSpace -> key("storyteller-problem-no-space")
    StorytellerProblem.BadFile -> key("storyteller-problem-bad-file")
    StorytellerProblem.Unsupported -> key("storyteller-problem-unsupported")
    StorytellerProblem.Storage -> key("storyteller-problem-storage")
    StorytellerProblem.Cancelled -> key("storyteller-problem-cancelled")
}

/** The Storyteller Sync now row's live status summary. */
private fun storytellerSyncStatusText(storyteller: StorytellerPageData): SettingText = SettingText.Computed { strings ->
    val status = storyteller.status
    val newer = when {
        storyteller.offers.isEmpty() -> null
        storyteller.offers.size == 1 -> key("sync-last-newer-one").resolve(strings)
        else -> strings.count("sync-last-newer-many", storyteller.offers.size.toLong())
    }
    val pending = status.pendingCount.takeIf { it > 0 }?.let {
        strings.count("storyteller-sync-pending", it.toLong())
    }
    val base = when {
        status.authPaused -> key("storyteller-sync-auth-paused").resolve(strings)
        status.lastProblem != null -> storytellerProblemText(status.lastProblem).resolve(strings)
        pending != null -> pending
        else -> key("storyteller-sync-ready").resolve(strings)
    }
    val parts = buildList {
        add(base)
        if (pending != null && base != pending && !status.authPaused) add(pending)
        if (newer != null) add(newer)
    }
    parts.joinToString(" ")
}


private fun homeAndLibraryRows(
    settings: PhoneSettings?,
    discovery: DiscoverySettings,
    goal: StatsGoal?,
): List<SettingRow> = listOf(
    SettingHeading("home-library-statistics-heading", key("settings-home-statistics")),
    SettingSwitch(
        id = SettingIds.ShowReadingStats,
        name = key("settings-show-reading-stats"),
        checked = settings?.showReadingStats ?: true,
        hint = key("settings-show-reading-stats-hint"),
        words = "settings-words-show-reading-stats",
        icon = SettingIcon.Chart,
    ),
    SettingAction(
        id = SettingIds.DailyGoal,
        name = key("stats-daily-goal"),
        value = goalValue(goal),
        icon = SettingIcon.Goal,
        words = "settings-words-daily-goal",
    ),
    SettingSwitch(
        id = SettingIds.CountListening,
        name = key("stats-count-listening"),
        checked = settings?.countListeningInGoal ?: true,
        hint = key("stats-count-listening-hint"),
        words = "settings-words-count-listening",
        icon = SettingIcon.Headphones,
        // Only a time goal takes listening in.
        enabled = goal == null || (goal.kind == StatsGoalKind.Time && goal.target > 0),
    ),
    SettingChoice(
        id = SettingIds.CollectionPreviews,
        name = key("covers-collection-previews"),
        options = listOf(
            SettingChoiceOption(CollectionPreviews.Mosaics.settingValue(), key("covers-mosaics")),
            SettingChoiceOption(CollectionPreviews.Stacks.settingValue(), key("covers-stacked")),
        ),
        selected = (settings?.collectionPreviews ?: CollectionPreviews.Mosaics).settingValue(),
        words = "settings-words-collection-previews",
    ),
    SettingHeading("home-library-covers-heading", key("settings-covers-heading")),
    SettingSwitch(
        id = SettingIds.StretchCovers,
        name = key("covers-stretch"),
        checked = settings?.stretchCovers ?: true,
        hint = key("covers-stretch-hint"),
        words = "settings-words-stretch-covers",
        icon = SettingIcon.Library,
    ),
    SettingSwitch(
        id = SettingIds.SeriesBadges,
        name = key("covers-series-badges"),
        checked = settings?.seriesBadges ?: true,
        hint = key("covers-series-badges-hint"),
        words = "settings-words-series-badges",
        icon = SettingIcon.Library,
    ),
    SettingSwitch(
        id = SettingIds.FormatBadges,
        name = key("covers-format-badges"),
        checked = settings?.formatBadges ?: true,
        hint = key("covers-format-badges-hint"),
        words = "settings-words-format-badges",
        icon = SettingIcon.File,
    ),
    SettingHeading("home-library-books-heading", key("discovery-section-books")),
    SettingPageRow(
        id = SettingsPage.FilesAndDiscovery.id,
        name = key("discovery-title"),
        value = countText("discovery-books", discovery.bookCount ?: 0),
        icon = SettingIcon.Folder,
        words = "settings-words-files-discovery",
        target = SettingsTarget.Page(SettingsPage.FilesAndDiscovery),
    ),
)

/** The daily goal as the row's value: Off, "30 min", "1 h" or "50 pages". */
private fun goalValue(goal: StatsGoal?): SettingText? = when {
    goal == null -> null
    goal.target == 0 -> key("stats-goal-off")
    goal.kind == StatsGoalKind.Time -> when {
        goal.minutes < 60 -> key("stats-duration-min", "minutes" to goal.minutes.toString())
        goal.minutes % 60 == 0 -> key("stats-duration-hours", "hours" to (goal.minutes / 60).toString())
        else -> key(
            "stats-duration-hours-min",
            "hours" to (goal.minutes / 60).toString(),
            "minutes" to (goal.minutes % 60).toString(),
        )
    }
    else -> SettingText.Count("stats-pages", goal.pages)
}

private fun folderName(folder: LinkedFolder): SettingText {
    val safe = safeDisplayName(folder.label)
    return if (safe.isBlank()) key("discovery-folder-unnamed") else SettingText.Raw(isolateBidi(safe))
}

private fun folderStatus(scan: LinkedFolderScan?): SettingText = when {
    scan == null -> key("discovery-folder-not-scanned")
    scan.step == LinkedStep.Waiting -> key("discovery-folder-waiting")
    scan.step == LinkedStep.Listing -> key("discovery-folder-listing", "count" to scan.files.toString())
    scan.step == LinkedStep.Stopped -> key("discovery-folder-stopped")
    scan.problem != null -> when (scan.problem) {
        LinkedProblem.Access -> key("discovery-folder-access")
        LinkedProblem.Missing -> key("discovery-folder-missing")
        LinkedProblem.Unavailable -> key("discovery-folder-unavailable")
        LinkedProblem.TimedOut -> key("discovery-folder-timed-out")
        LinkedProblem.Loading -> key("discovery-folder-loading")
        LinkedProblem.Partial -> key("discovery-folder-partial")
        LinkedProblem.NotSaved -> key("discovery-folder-not-saved")
    }
    else -> key("discovery-folder-done")
}

private fun filesAndDiscoveryRows(discovery: DiscoverySettings): List<SettingRow> = buildList {
    val scan = discovery.scan
    val active = scan.running || scan.unread > 0
    val heading = when {
        scan.running -> key("discovery-finding", "count" to scan.total.toString())
        scan.unread > 0 -> key("discovery-reading", "count" to scan.unread.toString())
        else -> countText("discovery-books", discovery.bookCount ?: 0)
    }
    add(SettingHeading("discovery-status", heading))
    if (scan.error != null) {
        add(SettingNote(SettingIds.DiscoveryScanError, key("discovery-scan-error")))
    }
    if (scan.waiting > 0) {
        add(SettingNote(SettingIds.DiscoveryWaiting, countText("discovery-waiting", scan.waiting)))
    }
    if (active) {
        add(
            SettingAction(
                id = SettingIds.DiscoveryStop,
                name = key("discovery-stop"),
                icon = SettingIcon.Close,
                words = "discovery-words-stop",
            ),
        )
    } else if (discovery.folders.isNotEmpty()) {
        add(
            SettingAction(
                id = SettingIds.DiscoveryRescan,
                name = key("discovery-rescan"),
                icon = SettingIcon.Refresh,
                words = "discovery-words-rescan",
                enabled = !discovery.busy,
            ),
        )
    }
    add(
        SettingAction(
            id = SettingIds.DiscoveryAddFolder,
            name = key("discovery-add-folder"),
            icon = SettingIcon.Folder,
            words = "discovery-words-add-folder",
            primary = discovery.folders.isEmpty(),
            enabled = !discovery.busy,
        ),
    )
    if (scan.failed > 0 || scan.failures.isNotEmpty()) {
        add(
            SettingPageRow(
                id = SettingIds.DiscoverySkipped,
                name = key("discovery-skipped-title"),
                value = countText("discovery-skipped-count", scan.failed),
                icon = SettingIcon.File,
                words = "discovery-words-skipped",
                target = SettingsTarget.Page(SettingsPage.SkippedFiles),
            ),
        )
    }
    add(SettingHeading("discovery-folders-heading", key("discovery-section-folders")))
    if (discovery.folders.isEmpty()) {
        add(SettingNote(SettingIds.DiscoveryNoFolders, key("discovery-no-folders")))
    } else {
        val scans = scan.folders.associateBy { it.folder.uri }
        for (folder in discovery.folders) {
            val info = scans[folder.uri]
            add(
                SettingFolder(
                    id = "discovery-folder:${folder.uri}",
                    name = folderName(folder),
                    folder = folder,
                    hint = folderStatus(info),
                    canReconnect = info?.problem?.passing == false,
                    words = "discovery-words-folder",
                ),
            )
        }
    }
    add(SettingHeading("discovery-books-heading", key("discovery-section-books")))
    add(
        SettingInfo(
            id = SettingIds.DiscoveryOriginals,
            name = key("discovery-originals"),
            value = countText("discovery-books", discovery.linkedBooks ?: 0),
            icon = SettingIcon.Folder,
            hint = key("discovery-originals-file-actions"),
            words = "discovery-words-originals",
        ),
    )
    add(
        SettingInfo(
            id = SettingIds.DiscoveryCopies,
            name = key("discovery-copies"),
            value = countText("discovery-books", discovery.managedBooks ?: 0),
            icon = SettingIcon.File,
            hint = key("discovery-copies-hint"),
            words = "discovery-words-copies",
        ),
    )
}

private fun readingRows(
    settings: PhoneSettings,
    origin: SettingsOrigin,
    limits: TextSettingsLimits?,
): List<SettingRow> {
    val font = effectiveTypeface(settings.typography.font, origin.publisherFonts, limits?.defaultFont)
    val size = settings.typography.sizePt.toFontSizeHalfPt().fontSizeText()
    return buildList {
        add(
            SettingPageRow(
                id = SettingsPage.Text.id,
                name = key("settings-text"),
                value = key("settings-reading-text-value", "font" to font, "size" to size),
                icon = SettingIcon.Typeface,
                words = "settings-words-text",
                target = SettingsTarget.Page(SettingsPage.Text),
            ),
        )
        add(readingThemeLink(settings))
        add(
            SettingPageRow(
                id = SettingsPage.PageLayout.id,
                name = key("settings-page-layout"),
                value = settings.footerSummaryKeys()
                    .takeIf { it.isNotEmpty() }
                    ?.let { keys -> SettingText.Combine(keys.map { key(it) }) }
                    ?: key("settings-layout-no-footer"),
                icon = SettingIcon.BookText,
                words = "settings-words-layout",
                target = SettingsTarget.Page(SettingsPage.PageLayout),
            ),
        )
        add(
            SettingPageRow(
                id = SettingsPage.Turns.id,
                name = key("settings-page-turns"),
                value = key(settings.tapZones.nameKey()),
                icon = SettingIcon.ArrowRight,
                words = "settings-words-page-turns",
                target = SettingsTarget.Page(SettingsPage.Turns),
            ),
        )
        add(
            SettingPageRow(
                id = SettingsPage.Highlights.id,
                name = key("settings-highlights"),
                value = SettingText.Combine(
                    listOf(
                        key(highlightStyleKey(settings.highlight.style)),
                        key(highlightColorKey(settings.highlight.color)),
                    ),
                ),
                icon = SettingIcon.Highlighter,
                words = "settings-words-highlights",
                target = SettingsTarget.Page(SettingsPage.Highlights),
            ),
        )
        add(
            SettingPageRow(
                id = SettingsPage.Screen.id,
                name = key("settings-page-screen"),
                value = readingScreenValue(settings, origin),
                icon = SettingIcon.Smartphone,
                words = "settings-words-screen",
                target = SettingsTarget.Page(SettingsPage.Screen),
            ),
        )
        add(
            SettingPageRow(
                id = SettingsPage.FixedDefaults.id,
                name = key("settings-fixed-defaults"),
                value = SettingText.Combine(
                    listOf(key(settings.fixedView.fit.nameKey()), key(settings.fixedView.crop.nameKey())),
                ),
                icon = SettingIcon.File,
                words = "settings-words-fixed",
                target = SettingsTarget.Page(SettingsPage.FixedDefaults),
            ),
        )
        if (origin.fromReader) {
            add(
                SettingPageRow(
                    id = SettingIds.ReadingDirection,
                    name = key("settings-reading-direction"),
                    value = readingDirectionValue(origin.readingDirection, origin.automaticRtl),
                    icon = SettingIcon.ArrowDownUp,
                    words = "settings-words-reading-direction",
                    target = SettingsTarget.Page(SettingsPage.ReadingDirection),
                ),
            )
        }
        add(
            SettingAction(
                id = SettingIds.ResetReading,
                name = key("settings-reset-reading"),
                hint = key("settings-reset-reading-hint"),
                icon = SettingIcon.Refresh,
                words = "settings-words-reset-reading",
            ),
        )
    }
}

private fun turnsRows(settings: PhoneSettings): List<SettingRow> = listOf(
    SettingChoice(
        id = SettingIds.TapZones,
        name = key("settings-tap-zones"),
        options = TapZone.entries.map { zone ->
            SettingChoiceOption(zone.settingValue(), key(zone.nameKey()))
        },
        selected = settings.tapZones.settingValue(),
        look = ChoiceLook.TapZones,
        words = "settings-words-tap-zones",
    ),
    SettingNote(SettingIds.TurnsNote, key(settings.tapZones.noteKey())),
    SettingSwitch(
        id = SettingIds.BookmarkCorner,
        name = key("settings-bookmark-corner"),
        checked = settings.bookmarkCorner,
        words = "settings-words-bookmark-corner",
    ),
    SettingSwitch(
        id = SettingIds.VolumeButtons,
        name = key("settings-volume-buttons"),
        checked = settings.volumeButtons,
        words = "settings-words-volume-buttons",
    ),
    SettingSwitch(
        id = SettingIds.PageAnimation,
        name = key("settings-page-animation"),
        hint = key("settings-page-animation-hint"),
        checked = settings.pageAnimation,
        words = "settings-words-page-animation",
    ),
)


private fun highlightsRows(settings: PhoneSettings): List<SettingRow> = listOf(
    SettingPreview(SettingIds.HighlightPreview),
    SettingChoice(
        id = SettingIds.HighlightColor,
        name = key("settings-highlight-color"),
        options = highlightColorOptions(),
        selected = settings.highlight.color.settingValue(),
        look = ChoiceLook.HighlightColors,
        words = "settings-words-highlight-color",
    ),
    SettingChoice(
        id = SettingIds.HighlightStyle,
        name = key("settings-highlight-style"),
        options = HighlightStyle.entries.map { style ->
            SettingChoiceOption(style.settingValue(), key(highlightStyleKey(style)))
        },
        selected = settings.highlight.style.settingValue(),
        words = "settings-words-highlight-style",
    ),
    SettingNote(SettingIds.HighlightNote, key("settings-highlight-note")),
)

internal fun HighlightStyle.settingValue(): String = when (this) {
    HighlightStyle.Highlight -> "highlight"
    HighlightStyle.Underline -> "underline"
    HighlightStyle.Strikethrough -> "strikethrough"
}

internal fun highlightStyleFromSettingValue(value: String): HighlightStyle? = when (value) {
    "highlight" -> HighlightStyle.Highlight
    "underline" -> HighlightStyle.Underline
    "strikethrough" -> HighlightStyle.Strikethrough
    else -> null
}

internal fun HighlightColor.settingValue(): String = when (this) {
    HighlightColor.Yellow -> "yellow"
    HighlightColor.Orange -> "orange"
    HighlightColor.Blue -> "blue"
    HighlightColor.Pink -> "pink"
    HighlightColor.Green -> "green"
}

internal fun highlightColorFromSettingValue(value: String): HighlightColor? = when (value) {
    "yellow" -> HighlightColor.Yellow
    "orange" -> HighlightColor.Orange
    "blue" -> HighlightColor.Blue
    "pink" -> HighlightColor.Pink
    "green" -> HighlightColor.Green
    else -> null
}

private fun highlightStyleKey(style: HighlightStyle): String = when (style) {
    HighlightStyle.Highlight -> "reader-highlight-style-highlight"
    HighlightStyle.Underline -> "reader-highlight-style-underline"
    HighlightStyle.Strikethrough -> "reader-highlight-style-strikethrough"
}

private fun highlightColorKey(color: HighlightColor): String = when (color) {
    HighlightColor.Yellow -> "reader-highlight-color-yellow"
    HighlightColor.Orange -> "reader-highlight-color-orange"
    HighlightColor.Blue -> "reader-highlight-color-blue"
    HighlightColor.Pink -> "reader-highlight-color-pink"
    HighlightColor.Green -> "reader-highlight-color-green"
}

private fun readingScreenValue(settings: PhoneSettings, origin: SettingsOrigin): SettingText? {
    val parts = listOfNotNull(
        key(settings.rotation.nameKey()).takeIf { origin.rotates },
        key("settings-screen-stays-on").takeIf { settings.keepScreenOn },
    )
    return if (parts.size > 1) SettingText.Combine(parts) else parts.firstOrNull()
}

private fun screenRows(settings: PhoneSettings, origin: SettingsOrigin): List<SettingRow> = listOfNotNull(
    SettingSwitch(
        id = SettingIds.KeepScreenOn,
        name = key("settings-keep-screen-on"),
        checked = settings.keepScreenOn,
        words = "settings-words-keep-screen-on",
    ),
    SettingChoice(
        id = SettingIds.Rotation,
        name = key("settings-rotation"),
        options = Rotation.entries.map { rotation ->
            SettingChoiceOption(rotation.settingValue(), key(rotation.nameKey()))
        },
        selected = settings.rotation.settingValue(),
        words = "settings-words-rotation",
    ).takeIf { origin.rotates },
)

private fun readingDirectionRows(origin: SettingsOrigin): List<SettingRow> = listOf(
    SettingChoice(
        id = SettingIds.ReadingDirection,
        name = key("settings-reading-direction"),
        options = listOf(
            SettingChoiceOption(
                ReadingDirection.Automatic.settingValue(),
                key(ReadingDirection.Automatic.nameKey()),
                hint = key(
                    if (origin.automaticRtl) {
                        "settings-direction-automatic-rtl"
                    } else {
                        "settings-direction-automatic-ltr"
                    },
                ),
            ),
            SettingChoiceOption(
                ReadingDirection.LeftToRight.settingValue(),
                key(ReadingDirection.LeftToRight.nameKey()),
            ),
            SettingChoiceOption(
                ReadingDirection.RightToLeft.settingValue(),
                key(ReadingDirection.RightToLeft.nameKey()),
            ),
        ),
        selected = origin.readingDirection.settingValue(),
        look = ChoiceLook.List,
        bare = true,
        words = "settings-words-reading-direction",
    ),
    SettingNote(SettingIds.ReadingDirectionNote, key("settings-direction-note")),
)

private fun themeOptions(): List<SettingChoiceOption> =
    Theme.entries.map { SettingChoiceOption(it.settingValue(), key(it.nameKey())) }

private fun appearanceRows(settings: PhoneSettings, language: AppLanguageState): List<SettingRow> {
    val languageName = language.supported.firstOrNull { it.code == language.choice }?.name ?: language.resolvedName
    val languageValue = if (language.choice == FOLLOW_PHONE) {
        SettingText.Combine(listOf(key("settings-language-follow"), SettingText.Raw(language.resolvedName)))
    } else {
        SettingText.Raw(languageName)
    }
    return listOf(
        SettingChoice(
            id = SettingIds.AppMode,
            name = key("settings-mode"),
            look = ChoiceLook.List,
            options = listOf(
                SettingChoiceOption(AppearanceMode.Light.settingValue(), key("settings-mode-light"), icon = SettingIcon.Sun),
                SettingChoiceOption(AppearanceMode.Dark.settingValue(), key("settings-mode-dark"), icon = SettingIcon.Moon),
                SettingChoiceOption(AppearanceMode.Black.settingValue(), key("settings-mode-black"), icon = SettingIcon.Smartphone),
                SettingChoiceOption(AppearanceMode.System.settingValue(), key("settings-mode-system"), icon = SettingIcon.Monitor),
            ),
            selected = settings.appMode.settingValue(),
            words = "settings-words-mode",
        ),
        readingThemeLink(settings, shortcut = true),
        SettingChoice(
            id = SettingIds.AppTheme,
            name = key("settings-theme"),
            look = ChoiceLook.ThemeCards,
            options = AppearancePalette.entries.map {
                SettingChoiceOption(it.settingValue(), key(it.nameKey()), themeSample = it)
            },
            selected = settings.appPalette.settingValue(),
            words = "settings-words-app-theme",
        ),
        SettingChoice(
            id = SettingIds.Animations,
            name = key("settings-animations"),
            options = Animations.entries.map { SettingChoiceOption(it.settingValue(), key(it.nameKey())) },
            selected = settings.animations.settingValue(),
            words = "settings-words-animations",
        ),
        SettingPageRow(
            id = SettingsPage.Language.id,
            name = key("settings-language"),
            value = languageValue,
            icon = SettingIcon.Languages,
            words = "settings-words-language",
            target = SettingsTarget.Page(SettingsPage.Language),
        ),
    )
}

private fun readingThemeLink(settings: PhoneSettings, shortcut: Boolean = false) = SettingPageRow(
    id = SettingsPage.ReadingTheme.id,
    name = key("settings-reading-theme"),
    value = SettingText.Combine(listOf(key(settings.theme.nameKey()), key(settings.themeDark.nameKey()))),
    icon = SettingIcon.Sun,
    words = "settings-words-reading-theme",
    target = SettingsTarget.Page(SettingsPage.ReadingTheme),
    shortcut = shortcut,
)

/** Reading theme: the paper for light and dark, and the way to the app's own theme. */
private fun readingThemeRows(settings: PhoneSettings, origin: SettingsOrigin): List<SettingRow> = buildList {
    // PDFs and comics keep their own look.
    if (origin.fixedPage) {
        add(SettingNote(SettingIds.TextNote, key("reader-settings-fixed")))
    } else {
        add(SettingPreview(SettingIds.PaperPreview))
        add(SettingNote(SettingIds.PaperNote, key("settings-paper-note")))
        add(paperChoice(SettingIds.Paper, "settings-paper-when-light", settings.theme))
        add(paperChoice(SettingIds.PaperDark, "settings-paper-when-dark", settings.themeDark))
    }
    add(
        SettingPageRow(
            id = SettingsPage.Appearance.id,
            name = key("settings-app-theme"),
            value = SettingText.Combine(listOf(key(settings.appPalette.nameKey()), key(settings.appMode.nameKey()))),
            icon = SettingIcon.Palette,
            words = "settings-words-app-theme",
            target = SettingsTarget.Page(SettingsPage.Appearance),
            shortcut = true,
        ),
    )
}

private fun paperChoice(id: String, nameKey: String, selected: Theme) = SettingChoice(
    id = id,
    name = key(nameKey),
    options = themeOptions(),
    selected = selected.settingValue(),
    look = ChoiceLook.PaperPreviews,
    words = "settings-words-paper",
)

private fun languageRows(language: AppLanguageState): List<SettingRow> {
    val followHint = if (language.phoneUnsupported) {
        key("settings-language-unsupported", "name" to language.phoneName)
    } else {
        SettingText.Raw(language.phoneName)
    }
    val options = buildList {
        add(SettingChoiceOption(FOLLOW_PHONE, key("settings-language-follow"), hint = followHint))
        language.supported.forEach { locale -> add(SettingChoiceOption(locale.code, SettingText.Raw(locale.name))) }
    }
    return listOf(
        SettingNote(SettingIds.LanguageNote, key("settings-language-note")),
        SettingChoice(
            id = SettingIds.AppLanguage,
            name = key("settings-language"),
            options = options,
            selected = language.choice,
            look = ChoiceLook.List,
            bare = true,
            words = "settings-words-language",
        ),
    )
}

private fun helpRows(version: String, settings: PhoneSettings?): List<SettingRow> = listOfNotNull(
    SettingPageRow(
        id = SettingsPage.Guide.id,
        name = key("settings-guide"),
        hint = key("settings-guide-hint"),
        icon = SettingIcon.BookOpen,
        words = "settings-words-guide",
        target = SettingsTarget.Page(SettingsPage.Guide),
    ),
    SettingInfo(
        id = SettingIds.Version,
        name = key("settings-version"),
        value = SettingText.Raw(version),
        icon = SettingIcon.Info,
        words = "settings-words-version",
    ),
    SettingPageRow(
        id = SettingsPage.Feedback.id,
        name = key("settings-feedback"),
        hint = key("settings-feedback-hint"),
        icon = SettingIcon.Message,
        words = "settings-words-feedback",
        target = SettingsTarget.Page(SettingsPage.Feedback),
    ),
    settings?.let {
        SettingSwitch(
            id = SettingIds.CrashReports,
            name = key("settings-crash-reports"),
            checked = it.crashReports,
            hint = key("settings-crash-reports-hint"),
            icon = SettingIcon.Cloud,
            words = "settings-words-crash-reports",
        )
    },
    SettingPageRow(
        id = SettingsPage.License.id,
        name = key("settings-license"),
        icon = SettingIcon.ScrollText,
        words = "settings-words-license",
        target = SettingsTarget.Page(SettingsPage.License),
    ),
    SettingPageRow(
        id = SettingsPage.Credits.id,
        name = key("settings-credits"),
        icon = SettingIcon.Heart,
        words = "settings-words-credits",
        target = SettingsTarget.Page(SettingsPage.Credits),
    ),
)

private fun guideRows(): List<SettingRow> = listOf(
    SettingHeading("guide-reading-title", key("settings-guide-reading-title")),
    SettingParagraph("guide-reading", key("settings-guide-reading")),
    SettingHeading("guide-library-title", key("settings-guide-library-title")),
    SettingParagraph("guide-library", key("settings-guide-library")),
    SettingHeading("guide-settings-title", key("settings-guide-settings-title")),
    SettingParagraph("guide-settings", key("settings-guide-settings")),
    SettingHeading("guide-highlights-title", key("settings-guide-highlights-title")),
    SettingParagraph("guide-highlights", key("settings-guide-highlights")),
    SettingHeading("guide-dictionaries-title", key("settings-guide-dictionaries-title")),
    SettingParagraph("guide-dictionaries", key("settings-guide-dictionaries")),
    SettingHeading("guide-appearance-title", key("settings-guide-appearance-title")),
    SettingParagraph("guide-appearance", key("settings-guide-appearance")),
)

private fun sourceLink() = SettingLink(
    id = SettingIds.Source,
    name = key("settings-license-source"),
    url = SOURCE_URL,
    icon = SettingIcon.ExternalLink,
    hint = SettingText.Raw(SOURCE_URL),
    words = "settings-words-source",
)

private fun licenseRows(): List<SettingRow> = listOf(
    SettingParagraph("license-agpl", key("settings-license-agpl")),
    sourceLink(),
    SettingParagraph("license-fonts", key("settings-license-fonts")),
    SettingParagraph("license-icons", key("settings-license-icons")),
    SettingParagraph("license-themes", key("settings-license-color-themes")),
    SettingParagraph("license-engines", key("settings-license-engines")),
    SettingParagraph("license-libraries", key("settings-license-libraries")),
    SettingParagraph("license-data", key("settings-license-data")),
    SettingParagraph("license-wordforms", key("settings-license-wordforms")),
    SettingParagraph("license-deps", key("settings-license-deps")),
)

private fun creditsRows(): List<SettingRow> = listOf(
    SettingParagraph("credits-fonts", key("settings-credits-fonts")),
    SettingParagraph("credits-icons", key("settings-credits-icons")),
    SettingParagraph("credits-wordforms", key("settings-credits-wordforms")),
    SettingParagraph("credits-themes", key("settings-credits-color-themes")),
    SettingParagraph("credits-readaloud", key("settings-credits-readaloud")),
    SettingParagraph("credits-source", key("settings-credits-source")),
    sourceLink(),
)

/**
 * The Text page, in the prototype's order: the pinned preview first, then
 * Page, Letters, Lines, Paragraphs and the book's own formatting. Every
 * range, step and default comes from [limits].
 */
private fun textRows(
    settings: PhoneSettings,
    limits: TextSettingsLimits,
    origin: SettingsOrigin,
): List<SettingRow> {
    val t = settings.typography
    val currentFont = effectiveTypeface(t.font, origin.publisherFonts, limits.defaultFont)
    val spaced = t.paragraphs == ParagraphsMode.Spaced
    val brightness = SettingRange(
        id = SettingIds.Brightness,
        name = key("settings-brightness"),
        value = settings.brightness,
        min = limits.brightness.min,
        max = limits.brightness.max,
        step = limits.brightness.step,
        valueKey = "settings-brightness-value",
        valueArg = "percent",
        words = "settings-words-brightness",
    )
    // PDFs and comics keep their own look: of these settings only brightness reaches them.
    if (origin.fixedPage) return listOf(brightness, SettingNote(SettingIds.TextNote, key("reader-settings-fixed")))
    return buildList {
        add(SettingPreview(SettingIds.TextPreview))
        add(SettingHeading(SettingIds.TextSectionPage, key("settings-section-page")))
        add(
            SettingStepper(
                id = SettingIds.TextSize,
                name = key("reader-settings-size"),
                value = t.sizePt.toFontSizeHalfPt(),
                min = limits.size.min,
                max = limits.size.max,
                step = limits.size.step,
                valueKey = "reader-settings-size-value",
                valueArg = "size",
                words = "settings-words-size",
            ),
        )
        add(brightness)
        add(SettingHeading(SettingIds.TextSectionLetters, key("settings-section-letters")))
        add(
            SettingPageRow(
                id = SettingIds.Typeface,
                name = key("reader-settings-font"),
                value = if (currentFont == PUBLISHER_FONT) {
                    key("reader-settings-publisher-font")
                } else {
                    SettingText.Raw(currentFont)
                },
                target = SettingsTarget.Page(SettingsPage.Typeface),
                words = "settings-words-typeface",
            ),
        )
        add(
            SettingRange(
                id = SettingIds.Weight,
                name = key("settings-weight"),
                value = t.weight,
                min = limits.weight.min,
                max = limits.weight.max,
                step = limits.weight.step,
                valueKey = "settings-weight-value",
                valueArg = "weight",
                words = "settings-words-weight",
            ),
        )
        add(SettingHeading(SettingIds.TextSectionLines, key("settings-section-lines")))
        add(
            SettingChoice(
                id = SettingIds.Alignment,
                name = key("settings-alignment"),
                options = TextAlignment.entries.map { alignment ->
                    SettingChoiceOption(alignment.settingValue(), key(alignment.nameKey()))
                },
                selected = t.alignment.settingValue(),
                words = "settings-words-alignment",
            ),
        )
        add(
            SettingRange(
                id = SettingIds.LineSpacing,
                name = key("reader-settings-line-spacing"),
                value = t.lineSpacing,
                min = limits.lineSpacing.min,
                max = limits.lineSpacing.max,
                step = limits.lineSpacing.step,
                valueKey = "reader-settings-line-spacing-value",
                valueArg = "percent",
                words = "settings-words-line-spacing",
            ),
        )
        add(
            SettingRange(
                id = SettingIds.WordSpacing,
                name = key("settings-word-spacing"),
                value = t.wordSpacing,
                min = limits.wordSpacing.min,
                max = limits.wordSpacing.max,
                step = limits.wordSpacing.step,
                valueKey = "settings-word-spacing-value",
                valueArg = "percent",
                words = "settings-words-word-spacing",
            ),
        )
        add(
            SettingSwitch(
                id = SettingIds.Hyphenation,
                name = key("settings-hyphenation"),
                hint = key("settings-hyphenation-hint"),
                checked = t.hyphenate,
                words = "settings-words-hyphenation",
            ),
        )
        add(SettingHeading(SettingIds.TextSectionParagraphs, key("settings-section-paragraphs")))
        add(
            SettingChoice(
                id = SettingIds.ParagraphStyle,
                name = key("settings-paragraph-style"),
                options = listOf("book", "indent", "spaced", "both").map { value ->
                    SettingChoiceOption(value, key(paragraphStyleNameKey(value)))
                },
                selected = paragraphStyleValue(t.paragraphs, t.spacedIndent),
                words = "settings-words-paragraphs",
            ),
        )
        add(
            SettingRange(
                id = SettingIds.ParagraphSpacing,
                name = key("settings-paragraph-spacing"),
                value = t.paragraphSpacing,
                min = limits.paragraphSpacing.min,
                max = limits.paragraphSpacing.max,
                step = limits.paragraphSpacing.step,
                valueKey = "settings-paragraph-spacing-value",
                valueArg = "percent",
                words = "settings-words-paragraph-spacing",
                enabled = spaced,
            ),
        )
        add(SettingHeading(SettingIds.TextSectionBookFormatting, key("settings-section-book-formatting")))
        add(
            SettingSwitch(
                id = SettingIds.BookStyles,
                name = key("settings-book-styles"),
                hint = key("settings-book-styles-hint"),
                checked = t.bookStyles,
                words = "settings-words-book-styles",
            ),
        )
        add(
            SettingSwitch(
                id = SettingIds.BookMargins,
                name = key("settings-book-margins"),
                hint = key(if (t.bookStyles) "settings-book-margins-hint" else "settings-book-margins-disabled"),
                checked = t.bookMargins && t.bookStyles,
                words = "settings-words-book-margins",
                enabled = t.bookStyles,
            ),
        )
        add(SettingNote(SettingIds.TextNote, key("settings-text-note")))
    }
}

private fun barFieldSelect(id: String, nameKey: String, selected: ReaderBarField, words: String) = SettingSelect(
    id = id,
    name = key(nameKey),
    options = ReaderBarField.entries.map { field -> SettingChoiceOption(field.settingValue, key(field.nameKey)) },
    selected = selected.settingValue,
    words = words,
)

private fun marginRange(id: String, nameKey: String, value: Int, words: String, hintKey: String? = null) = SettingRange(
    id = id,
    name = key(nameKey),
    value = value,
    min = MARGIN_RANGE_MM.first,
    max = MARGIN_RANGE_MM.last,
    step = 1,
    valueKey = "settings-layout-margin-value",
    valueArg = "mm",
    hint = hintKey?.let { key(it) },
    words = words,
)

private fun layoutRows(settings: PhoneSettings, origin: SettingsOrigin): List<SettingRow> = buildList {
    add(SettingPreview(SettingIds.LayoutPreview))
    add(SettingHeading(SettingIds.LayoutSectionHeaderFooter, key("settings-section-header-footer")))
    add(barFieldSelect(SettingIds.LayoutHeader, "settings-layout-header", settings.headerField, "settings-words-layout-header"))
    add(barFieldSelect(SettingIds.LayoutFooterLeft, "settings-layout-footer-left", settings.footerLeftField, "settings-words-layout-footer-left"))
    add(barFieldSelect(SettingIds.LayoutFooterRight, "settings-layout-footer-right", settings.footerRightField, "settings-words-layout-footer-right"))
    add(SettingNote(SettingIds.LayoutHeaderFooterNote, key("settings-layout-fields-note")))

    add(SettingHeading(SettingIds.LayoutSectionProgress, key("settings-section-progress")))
    val progressStyle = settings.progressBarStyle
    add(
        SettingChoice(
            id = SettingIds.ProgressBar,
            name = key("settings-layout-progress-bar"),
            options = ProgressBarStyle.entries.map { style -> SettingChoiceOption(style.settingValue, key(style.nameKey)) },
            selected = progressStyle.settingValue,
            words = "settings-words-layout-progress-bar",
        ),
    )
    if (progressStyle != ProgressBarStyle.Off) {
        add(
            SettingChoice(
                id = SettingIds.ProgressScope,
                name = key("settings-layout-progress-scope"),
                options = listOf(
                    SettingChoiceOption("book", key("settings-layout-scope-book")),
                    SettingChoiceOption("chapter", key("settings-layout-scope-chapter")),
                ),
                selected = if (settings.progressScope == app.versoreader.shared.core.ProgressScope.Chapter) "chapter" else "book",
                words = "settings-words-layout-progress-scope",
            ),
        )
    }
    if (progressStyle == ProgressBarStyle.Chapters) {
        add(SettingNote(SettingIds.LayoutProgressMarksNote, key("settings-layout-marks-note")))
    }
    // Leave notes out of progress and Skip left-out sections (Phase 29); fixed
    // pages have no exclusions, so the rows stay out of their page.
    if (!origin.fixedPage) {
        add(
            SettingSwitch(
                id = SettingIds.NotesProgress,
                name = key("settings-layout-notes-progress"),
                hint = key("settings-layout-notes-progress-hint"),
                checked = settings.hideNotes,
                words = "settings-words-layout-notes-progress",
            ),
        )
        add(
            SettingSwitch(
                id = SettingIds.SkipHidden,
                name = key("settings-layout-skip-hidden"),
                hint = key("settings-layout-skip-hidden-hint"),
                checked = settings.skipHidden,
                words = "settings-words-layout-skip-hidden",
            ),
        )
    }

    if (!origin.fixedPage) {
        add(SettingHeading(SettingIds.LayoutSectionPages, key("settings-section-pages")))
        add(
            SettingChoice(
                id = SettingIds.PageNumbers,
                name = key("settings-layout-page-numbers"),
                options = listOf(
                    SettingChoiceOption("screen", key("settings-layout-page-numbers-screen")),
                    SettingChoiceOption("book", key("settings-layout-page-numbers-book")),
                ),
                selected = if (settings.pageNumbers == app.versoreader.shared.core.PageNumberSource.Book) "book" else "screen",
                words = "settings-words-layout-page-numbers",
            ),
        )
        add(SettingNote(SettingIds.LayoutPageNumbersNote, key("settings-layout-page-numbers-note")))
        add(
            SettingSwitch(
                id = SettingIds.TwoPages,
                name = key("settings-layout-two-pages"),
                hint = key("settings-layout-two-pages-hint"),
                checked = settings.pageLayout.twoPages,
                words = "settings-words-layout-two-pages",
            ),
        )

        add(SettingHeading(SettingIds.LayoutSectionMargins, key("settings-section-margins")))
        val margins = settings.pageLayout
        add(
            marginRange(
                SettingIds.MarginSides, "settings-layout-margin-sides", margins.marginsSides,
                words = "settings-words-layout-margin-sides",
            ),
        )
        add(
            marginRange(
                SettingIds.MarginTop, "settings-layout-margin-top", margins.marginsTop,
                words = "settings-words-layout-margin-top", hintKey = "settings-layout-margin-top-hint",
            ),
        )
        add(
            marginRange(
                SettingIds.MarginBottom, "settings-layout-margin-bottom", margins.marginsBottom,
                words = "settings-words-layout-margin-bottom", hintKey = "settings-layout-margin-bottom-hint",
            ),
        )
        add(SettingNote(SettingIds.LayoutNote, key("settings-layout-note")))
    }
}
