package app.versoreader.shared.core

import uniffi.verso_mobile.AppearanceMode as RustAppearanceMode
import uniffi.verso_mobile.AppearancePalette as RustAppearancePalette
import uniffi.verso_mobile.BarItem as RustBarItem
import uniffi.verso_mobile.BarSettings as RustBarSettings
import uniffi.verso_mobile.CollectionPreviews as RustCollectionPreviews
import uniffi.verso_mobile.DefinitionPosition as RustDefinitionPosition
import uniffi.verso_mobile.FixedCrop as RustFixedCrop
import uniffi.verso_mobile.FixedFit as RustFixedFit
import uniffi.verso_mobile.FixedLayout as RustFixedLayout
import uniffi.verso_mobile.FixedPageLimits as RustFixedPageLimits
import uniffi.verso_mobile.FixedPageView as RustFixedPageView
import uniffi.verso_mobile.HighlightMark as RustHighlightMark
import uniffi.verso_mobile.PageLayoutSettings as RustPageLayoutSettings
import uniffi.verso_mobile.PageNumberSource as RustPageNumberSource
import uniffi.verso_mobile.ParagraphsMode as RustParagraphsMode
import uniffi.verso_mobile.PhoneSettings as RustPhoneSettings
import uniffi.verso_mobile.ProgressLineMode as RustProgressLineMode
import uniffi.verso_mobile.ProgressScope as RustProgressScope
import uniffi.verso_mobile.ReadingReset as RustReadingReset
import uniffi.verso_mobile.ReadingSettings as RustReadingSettings
import uniffi.verso_mobile.Rotation as RustRotation
import uniffi.verso_mobile.SettingLimits as RustSettingLimits
import uniffi.verso_mobile.TapZone as RustTapZone
import uniffi.verso_mobile.TextAlignment as RustTextAlignment
import uniffi.verso_mobile.TextSettingsLimits as RustTextSettingsLimits
import uniffi.verso_mobile.Theme as RustTheme
import uniffi.verso_mobile.TypographySettings as RustTypographySettings

internal fun RustPhoneSettings.toModel() = PhoneSettings(
    typography = typography.toModel(),
    pageLayout = pageLayout.toModel(),
    tapZones = tapZones.toModel(),
    theme = theme.toModel(),
    themeDark = themeDark.toModel(),
    appPalette = appPalette.toModel(),
    appMode = appMode.toModel(),
    language = language,
    firstLaunchDone = firstLaunchDone,
    showReadingStats = showReadingStats,
    collectionPreviews = collectionPreviews.toModel(),
    stretchCovers = stretchCovers,
    seriesBadges = seriesBadges,
    formatBadges = formatBadges,
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation.toModel(),
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope.toModel(),
    pageNumbers = pageNumbers.toModel(),
    brightness = brightness.toInt(),
    fixedView = fixedView.toModel(),
    highlight = highlight.toModel(),
    definitionPosition = definitionPosition.toModel(),
    largeDefinitions = largeDefinitions,
    translateLanguage = translateLanguage,
    translateProvider = translateProvider.toModel(),
    syncAuto = syncAuto,
)

internal fun PhoneSettings.toRust() = RustPhoneSettings(
    typography = typography.toRust(),
    pageLayout = pageLayout.toRust(),
    tapZones = tapZones.toRust(),
    theme = theme.toRust(),
    themeDark = themeDark.toRust(),
    appPalette = appPalette.toRust(),
    appMode = appMode.toRust(),
    language = language,
    firstLaunchDone = firstLaunchDone,
    showReadingStats = showReadingStats,
    collectionPreviews = collectionPreviews.toRust(),
    stretchCovers = stretchCovers,
    seriesBadges = seriesBadges,
    formatBadges = formatBadges,
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation.toRust(),
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope.toRust(),
    pageNumbers = pageNumbers.toRust(),
    brightness = brightness.coerceAtLeast(0).toUInt(),
    fixedView = fixedView.toRust(),
    highlight = highlight.toRust(),
    definitionPosition = definitionPosition.toRust(),
    largeDefinitions = largeDefinitions,
    translateLanguage = translateLanguage,
    translateProvider = translateProvider.toRust(),
    syncAuto = syncAuto,
)

private fun RustTypographySettings.toModel() = TypographySettings(
    font = font,
    sizePt = sizePt,
    weight = weight,
    contrast = contrast,
    lineSpacing = lineSpacing,
    wordSpacing = wordSpacing,
    paragraphs = paragraphs.toModel(),
    spacedIndent = spacedIndent,
    paragraphSpacing = paragraphSpacing,
    alignment = alignment.toModel(),
    hyphenate = hyphenate,
    bookStyles = bookStyles,
    bookMargins = bookMargins,
)

internal fun TypographySettings.toRust() = RustTypographySettings(
    font = font,
    sizePt = sizePt,
    weight = weight,
    contrast = contrast,
    lineSpacing = lineSpacing,
    wordSpacing = wordSpacing,
    paragraphs = paragraphs.toRust(),
    spacedIndent = spacedIndent,
    paragraphSpacing = paragraphSpacing,
    alignment = alignment.toRust(),
    hyphenate = hyphenate,
    bookStyles = bookStyles,
    bookMargins = bookMargins,
)

private fun RustPageLayoutSettings.toModel() = PageLayoutSettings(
    top = top.toModel(),
    bottom = bottom.toModel(),
    progress = progress.toModel(),
    chapterMarks = chapterMarks,
    twoPages = twoPages,
    marginsSides = marginsSides.toInt(),
    marginsTop = marginsTop.toInt(),
    marginsBottom = marginsBottom.toInt(),
)

private fun PageLayoutSettings.toRust() = RustPageLayoutSettings(
    top = top.toRust(),
    bottom = bottom.toRust(),
    progress = progress.toRust(),
    chapterMarks = chapterMarks,
    twoPages = twoPages,
    marginsSides = marginsSides.coerceAtLeast(0).toUInt(),
    marginsTop = marginsTop.coerceAtLeast(0).toUInt(),
    marginsBottom = marginsBottom.coerceAtLeast(0).toUInt(),
)

private fun RustSettingLimits.toModel() = SettingLimits(
    min = min,
    max = max,
    step = step,
    coarseFrom = coarseFrom,
    coarseStep = coarseStep,
    default = default,
)

internal fun RustTextSettingsLimits.toModel() = TextSettingsLimits(
    size = size.toModel(),
    weight = weight.toModel(),
    lineSpacing = lineSpacing.toModel(),
    wordSpacing = wordSpacing.toModel(),
    paragraphSpacing = paragraphSpacing.toModel(),
    brightness = brightness.toModel(),
    defaultFont = defaultFont,
)

internal fun RustReadingReset.toModel() = ReadingReset(
    id = id.toLong(),
    before = before.toModel(),
)

internal fun ReadingReset.toRust() = RustReadingReset(
    id = id.coerceAtLeast(0L).toULong(),
    before = before.toRust(),
)

private fun RustReadingSettings.toModel() = ReadingSettings(
    typography = typography.toModel(),
    pageLayout = pageLayout.toModel(),
    theme = theme.toModel(),
    themeDark = themeDark.toModel(),
    brightness = brightness.toInt(),
    tapZones = tapZones.toModel(),
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation.toModel(),
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope.toModel(),
    pageNumbers = pageNumbers.toModel(),
    fixedView = fixedView.toModel(),
    highlight = highlight.toModel(),
)

private fun ReadingSettings.toRust() = RustReadingSettings(
    typography = typography.toRust(),
    pageLayout = pageLayout.toRust(),
    theme = theme.toRust(),
    themeDark = themeDark.toRust(),
    brightness = brightness.coerceAtLeast(0).toUInt(),
    tapZones = tapZones.toRust(),
    bookmarkCorner = bookmarkCorner,
    pageAnimation = pageAnimation,
    rotation = rotation.toRust(),
    keepScreenOn = keepScreenOn,
    volumeButtons = volumeButtons,
    hideNotes = hideNotes,
    skipHidden = skipHidden,
    progressScope = progressScope.toRust(),
    pageNumbers = pageNumbers.toRust(),
    fixedView = fixedView.toRust(),
    highlight = highlight.toRust(),
)

internal fun RustHighlightMark.toModel() = HighlightMark(
    style = style.toModel(),
    color = color.toModel(),
)

internal fun HighlightMark.toRust() = RustHighlightMark(
    style = style.toRust(),
    color = color.toRust(),
)

internal fun RustFixedPageView.toModel() = FixedPageView(
    fit = when (fit) {
        RustFixedFit.PAGE -> FixedFit.Page
        RustFixedFit.WIDTH -> FixedFit.Width
        RustFixedFit.ZOOM -> FixedFit.Zoom
    },
    layout = when (layout) {
        RustFixedLayout.SINGLE -> FixedLayout.Single
        RustFixedLayout.CONTINUOUS -> FixedLayout.Continuous
    },
    crop = when (crop) {
        RustFixedCrop.OFF -> FixedCrop.Off
        RustFixedCrop.AUTO -> FixedCrop.Auto
        RustFixedCrop.MANUAL -> FixedCrop.Manual
    },
    cropLeft = cropLeft.toInt(),
    cropTop = cropTop.toInt(),
    cropRight = cropRight.toInt(),
    cropBottom = cropBottom.toInt(),
    contrast = contrast.toInt(),
    invert = invert,
    zoom = zoom.toInt(),
)

internal fun FixedPageView.toRust() = RustFixedPageView(
    fit = when (fit) {
        FixedFit.Page -> RustFixedFit.PAGE
        FixedFit.Width -> RustFixedFit.WIDTH
        FixedFit.Zoom -> RustFixedFit.ZOOM
    },
    layout = when (layout) {
        FixedLayout.Single -> RustFixedLayout.SINGLE
        FixedLayout.Continuous -> RustFixedLayout.CONTINUOUS
    },
    crop = when (crop) {
        FixedCrop.Off -> RustFixedCrop.OFF
        FixedCrop.Auto -> RustFixedCrop.AUTO
        FixedCrop.Manual -> RustFixedCrop.MANUAL
    },
    cropLeft = cropLeft.coerceAtLeast(0).toUInt(),
    cropTop = cropTop.coerceAtLeast(0).toUInt(),
    cropRight = cropRight.coerceAtLeast(0).toUInt(),
    cropBottom = cropBottom.coerceAtLeast(0).toUInt(),
    contrast = contrast.coerceAtLeast(0).toUInt(),
    invert = invert,
    zoom = zoom.coerceAtLeast(0).toUInt(),
)

internal fun RustFixedPageLimits.toModel() = FixedPageLimits(
    trim = trim.toModel(),
    contrast = contrast.toModel(),
    zoom = zoom.toModel(),
)

private fun RustBarSettings.toModel() = BarSettings(
    on = on,
    left = left?.toModel(),
    center = center?.toModel(),
    right = right?.toModel(),
)

private fun BarSettings.toRust() = RustBarSettings(
    on = on,
    left = left?.toRust(),
    center = center?.toRust(),
    right = right?.toRust(),
)

private fun RustBarItem.toModel(): BarItem = when (this) {
    RustBarItem.CHAPTER_TITLE -> BarItem.ChapterTitle
    RustBarItem.CHAPTER_PAGES_LEFT -> BarItem.ChapterPagesLeft
    RustBarItem.BOOK_TITLE -> BarItem.BookTitle
    RustBarItem.AUTHOR -> BarItem.Author
    RustBarItem.PAGES_LEFT -> BarItem.PagesLeft
    RustBarItem.PAGE_IN_CHAPTER -> BarItem.PageInChapter
    RustBarItem.TIME_LEFT_CHAPTER -> BarItem.TimeLeftChapter
    RustBarItem.PERCENT -> BarItem.Percent
    RustBarItem.PAGE -> BarItem.Page
    RustBarItem.PAGE_TOTAL -> BarItem.PageTotal
    RustBarItem.BOOK_PAGE -> BarItem.BookPage
    RustBarItem.TIME_LEFT_BOOK -> BarItem.TimeLeftBook
    RustBarItem.CLOCK24H -> BarItem.Clock24h
    RustBarItem.CLOCK12H -> BarItem.Clock12h
    RustBarItem.BATTERY -> BarItem.Battery
}

private fun BarItem.toRust(): RustBarItem = when (this) {
    BarItem.ChapterTitle -> RustBarItem.CHAPTER_TITLE
    BarItem.ChapterPagesLeft -> RustBarItem.CHAPTER_PAGES_LEFT
    BarItem.BookTitle -> RustBarItem.BOOK_TITLE
    BarItem.Author -> RustBarItem.AUTHOR
    BarItem.PagesLeft -> RustBarItem.PAGES_LEFT
    BarItem.PageInChapter -> RustBarItem.PAGE_IN_CHAPTER
    BarItem.TimeLeftChapter -> RustBarItem.TIME_LEFT_CHAPTER
    BarItem.Percent -> RustBarItem.PERCENT
    BarItem.Page -> RustBarItem.PAGE
    BarItem.PageTotal -> RustBarItem.PAGE_TOTAL
    BarItem.BookPage -> RustBarItem.BOOK_PAGE
    BarItem.TimeLeftBook -> RustBarItem.TIME_LEFT_BOOK
    BarItem.Clock24h -> RustBarItem.CLOCK24H
    BarItem.Clock12h -> RustBarItem.CLOCK12H
    BarItem.Battery -> RustBarItem.BATTERY
}

private fun RustTheme.toModel(): Theme = when (this) {
    RustTheme.LIGHT -> Theme.Light
    RustTheme.SEPIA -> Theme.Sepia
    RustTheme.DARK -> Theme.Dark
    RustTheme.BLACK -> Theme.Black
    RustTheme.SOLARIZED_LIGHT -> Theme.SolarizedLight
    RustTheme.SOLARIZED_DARK -> Theme.SolarizedDark
    RustTheme.GRUVBOX_LIGHT -> Theme.GruvboxLight
    RustTheme.GRUVBOX_DARK -> Theme.GruvboxDark
    RustTheme.NORD_LIGHT -> Theme.NordLight
    RustTheme.NORD -> Theme.Nord
    RustTheme.DRACULA_ALUCARD -> Theme.DraculaAlucard
    RustTheme.DRACULA -> Theme.Dracula
    RustTheme.CATPPUCCIN_LATTE -> Theme.CatppuccinLatte
    RustTheme.CATPPUCCIN_MOCHA -> Theme.CatppuccinMocha
    RustTheme.GITHUB_LIGHT -> Theme.GitHubLight
    RustTheme.GITHUB_DARK -> Theme.GitHubDark
    RustTheme.TOKYO_NIGHT_LIGHT -> Theme.TokyoNightLight
    RustTheme.TOKYO_NIGHT -> Theme.TokyoNight
}

private fun Theme.toRust(): RustTheme = when (this) {
    Theme.Light -> RustTheme.LIGHT
    Theme.Sepia -> RustTheme.SEPIA
    Theme.Dark -> RustTheme.DARK
    Theme.Black -> RustTheme.BLACK
    Theme.SolarizedLight -> RustTheme.SOLARIZED_LIGHT
    Theme.SolarizedDark -> RustTheme.SOLARIZED_DARK
    Theme.GruvboxLight -> RustTheme.GRUVBOX_LIGHT
    Theme.GruvboxDark -> RustTheme.GRUVBOX_DARK
    Theme.NordLight -> RustTheme.NORD_LIGHT
    Theme.Nord -> RustTheme.NORD
    Theme.DraculaAlucard -> RustTheme.DRACULA_ALUCARD
    Theme.Dracula -> RustTheme.DRACULA
    Theme.CatppuccinLatte -> RustTheme.CATPPUCCIN_LATTE
    Theme.CatppuccinMocha -> RustTheme.CATPPUCCIN_MOCHA
    Theme.GitHubLight -> RustTheme.GITHUB_LIGHT
    Theme.GitHubDark -> RustTheme.GITHUB_DARK
    Theme.TokyoNightLight -> RustTheme.TOKYO_NIGHT_LIGHT
    Theme.TokyoNight -> RustTheme.TOKYO_NIGHT
}

private fun RustAppearancePalette.toModel(): AppearancePalette = when (this) {
    RustAppearancePalette.MODERN -> AppearancePalette.Modern
    RustAppearancePalette.WARM -> AppearancePalette.Warm
    RustAppearancePalette.SOLARIZED -> AppearancePalette.Solarized
    RustAppearancePalette.GRUVBOX -> AppearancePalette.Gruvbox
    RustAppearancePalette.NORD -> AppearancePalette.Nord
    RustAppearancePalette.DRACULA -> AppearancePalette.Dracula
    RustAppearancePalette.CATPPUCCIN -> AppearancePalette.Catppuccin
    RustAppearancePalette.GITHUB -> AppearancePalette.GitHub
    RustAppearancePalette.TOKYO_NIGHT -> AppearancePalette.TokyoNight
}

private fun AppearancePalette.toRust(): RustAppearancePalette = when (this) {
    AppearancePalette.Modern -> RustAppearancePalette.MODERN
    AppearancePalette.Warm -> RustAppearancePalette.WARM
    AppearancePalette.Solarized -> RustAppearancePalette.SOLARIZED
    AppearancePalette.Gruvbox -> RustAppearancePalette.GRUVBOX
    AppearancePalette.Nord -> RustAppearancePalette.NORD
    AppearancePalette.Dracula -> RustAppearancePalette.DRACULA
    AppearancePalette.Catppuccin -> RustAppearancePalette.CATPPUCCIN
    AppearancePalette.GitHub -> RustAppearancePalette.GITHUB
    AppearancePalette.TokyoNight -> RustAppearancePalette.TOKYO_NIGHT
}

private fun RustDefinitionPosition.toModel(): DefinitionPosition = when (this) {
    RustDefinitionPosition.AUTOMATIC -> DefinitionPosition.Automatic
    RustDefinitionPosition.ABOVE -> DefinitionPosition.Above
    RustDefinitionPosition.BELOW -> DefinitionPosition.Below
}

private fun DefinitionPosition.toRust(): RustDefinitionPosition = when (this) {
    DefinitionPosition.Automatic -> RustDefinitionPosition.AUTOMATIC
    DefinitionPosition.Above -> RustDefinitionPosition.ABOVE
    DefinitionPosition.Below -> RustDefinitionPosition.BELOW
}

private fun RustCollectionPreviews.toModel(): CollectionPreviews = when (this) {
    RustCollectionPreviews.MOSAICS -> CollectionPreviews.Mosaics
    RustCollectionPreviews.STACKS -> CollectionPreviews.Stacks
}

private fun CollectionPreviews.toRust(): RustCollectionPreviews = when (this) {
    CollectionPreviews.Mosaics -> RustCollectionPreviews.MOSAICS
    CollectionPreviews.Stacks -> RustCollectionPreviews.STACKS
}

private fun RustAppearanceMode.toModel(): AppearanceMode = when (this) {
    RustAppearanceMode.SYSTEM -> AppearanceMode.System
    RustAppearanceMode.LIGHT -> AppearanceMode.Light
    RustAppearanceMode.DARK -> AppearanceMode.Dark
    RustAppearanceMode.BLACK -> AppearanceMode.Black
}

private fun AppearanceMode.toRust(): RustAppearanceMode = when (this) {
    AppearanceMode.System -> RustAppearanceMode.SYSTEM
    AppearanceMode.Light -> RustAppearanceMode.LIGHT
    AppearanceMode.Dark -> RustAppearanceMode.DARK
    AppearanceMode.Black -> RustAppearanceMode.BLACK
}

private fun RustTapZone.toModel(): TapZone = when (this) {
    RustTapZone.STANDARD -> TapZone.Standard
    RustTapZone.MIRRORED -> TapZone.Mirrored
    RustTapZone.HALVES -> TapZone.Halves
    RustTapZone.SWIPE_ONLY -> TapZone.SwipeOnly
}

private fun TapZone.toRust(): RustTapZone = when (this) {
    TapZone.Standard -> RustTapZone.STANDARD
    TapZone.Mirrored -> RustTapZone.MIRRORED
    TapZone.Halves -> RustTapZone.HALVES
    TapZone.SwipeOnly -> RustTapZone.SWIPE_ONLY
}

private fun RustRotation.toModel(): Rotation = when (this) {
    RustRotation.FOLLOW_PHONE -> Rotation.FollowPhone
    RustRotation.PORTRAIT -> Rotation.Portrait
    RustRotation.LANDSCAPE -> Rotation.Landscape
}

private fun Rotation.toRust(): RustRotation = when (this) {
    Rotation.FollowPhone -> RustRotation.FOLLOW_PHONE
    Rotation.Portrait -> RustRotation.PORTRAIT
    Rotation.Landscape -> RustRotation.LANDSCAPE
}

private fun RustParagraphsMode.toModel(): ParagraphsMode = when (this) {
    RustParagraphsMode.BOOK -> ParagraphsMode.Book
    RustParagraphsMode.INDENTED -> ParagraphsMode.Indented
    RustParagraphsMode.SPACED -> ParagraphsMode.Spaced
}

private fun ParagraphsMode.toRust(): RustParagraphsMode = when (this) {
    ParagraphsMode.Book -> RustParagraphsMode.BOOK
    ParagraphsMode.Indented -> RustParagraphsMode.INDENTED
    ParagraphsMode.Spaced -> RustParagraphsMode.SPACED
}

private fun RustTextAlignment.toModel(): TextAlignment = when (this) {
    RustTextAlignment.BOOK -> TextAlignment.Book
    RustTextAlignment.LEFT -> TextAlignment.Left
    RustTextAlignment.JUSTIFY -> TextAlignment.Justify
}

private fun TextAlignment.toRust(): RustTextAlignment = when (this) {
    TextAlignment.Book -> RustTextAlignment.BOOK
    TextAlignment.Left -> RustTextAlignment.LEFT
    TextAlignment.Justify -> RustTextAlignment.JUSTIFY
}

private fun RustProgressLineMode.toModel(): ProgressLineMode = when (this) {
    RustProgressLineMode.OFF -> ProgressLineMode.Off
    RustProgressLineMode.TOP -> ProgressLineMode.Top
    RustProgressLineMode.BOTTOM -> ProgressLineMode.Bottom
}

private fun ProgressLineMode.toRust(): RustProgressLineMode = when (this) {
    ProgressLineMode.Off -> RustProgressLineMode.OFF
    ProgressLineMode.Top -> RustProgressLineMode.TOP
    ProgressLineMode.Bottom -> RustProgressLineMode.BOTTOM
}

private fun RustProgressScope.toModel(): ProgressScope = when (this) {
    RustProgressScope.BOOK -> ProgressScope.Book
    RustProgressScope.CHAPTER -> ProgressScope.Chapter
}

private fun ProgressScope.toRust(): RustProgressScope = when (this) {
    ProgressScope.Book -> RustProgressScope.BOOK
    ProgressScope.Chapter -> RustProgressScope.CHAPTER
}

private fun RustPageNumberSource.toModel(): PageNumberSource = when (this) {
    RustPageNumberSource.SCREEN -> PageNumberSource.Screen
    RustPageNumberSource.BOOK -> PageNumberSource.Book
}

private fun PageNumberSource.toRust(): RustPageNumberSource = when (this) {
    PageNumberSource.Screen -> RustPageNumberSource.SCREEN
    PageNumberSource.Book -> RustPageNumberSource.BOOK
}
