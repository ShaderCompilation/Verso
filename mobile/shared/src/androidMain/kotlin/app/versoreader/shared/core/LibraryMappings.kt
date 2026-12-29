package app.versoreader.shared.core

import uniffi.verso_mobile.AudioLimit as RustAudioLimit
import uniffi.verso_mobile.ImportException
import uniffi.verso_mobile.AudioKind as RustAudioKind
import uniffi.verso_mobile.BookAudio as RustBookAudio
import uniffi.verso_mobile.LibraryMediaFilter as RustLibraryMediaFilter
import uniffi.verso_mobile.BookDetails as RustBookDetails
import uniffi.verso_mobile.BookFolder as RustBookFolder
import uniffi.verso_mobile.BookItem as RustBookItem
import uniffi.verso_mobile.BookLink as RustBookLink
import uniffi.verso_mobile.BookStatus as RustBookStatus
import uniffi.verso_mobile.BookStoryteller as RustBookStoryteller
import uniffi.verso_mobile.CollectionAction as RustCollectionAction
import uniffi.verso_mobile.CollectionChange as RustCollectionChange
import uniffi.verso_mobile.CollectionError as RustCollectionError
import uniffi.verso_mobile.CollectionSummary as RustCollectionSummary
import uniffi.verso_mobile.DetailsConsumer as RustDetailsConsumer
import uniffi.verso_mobile.HomeBook as RustHomeBook
import uniffi.verso_mobile.HomeSnapshot as RustHomeSnapshot
import uniffi.verso_mobile.LibraryBrowse as RustLibraryBrowse
import uniffi.verso_mobile.LibraryEvent as RustLibraryEvent
import uniffi.verso_mobile.LibraryGroup as RustLibraryGroup
import uniffi.verso_mobile.LibraryGroupCover as RustLibraryGroupCover
import uniffi.verso_mobile.LibraryGroupSort as RustLibraryGroupSort
import uniffi.verso_mobile.LibraryListing as RustLibraryListing
import uniffi.verso_mobile.LibraryQuery as RustLibraryQuery
import uniffi.verso_mobile.LibraryQuerySource as RustLibraryQuerySource
import uniffi.verso_mobile.LibrarySnapshot as RustLibrarySnapshot
import uniffi.verso_mobile.LibrarySort as RustLibrarySort
import uniffi.verso_mobile.NextBook as RustNextBook
import uniffi.verso_mobile.NextBookKind as RustNextBookKind
import uniffi.verso_mobile.SizeLimit as RustSizeLimit

internal fun RustBookItem.toModel() = BookItem(
    id = id,
    title = title,
    authors = authors,
    series = series,
    seriesIndex = seriesIndex,
    seriesNumber = seriesNumber,
    format = format,
    coverKey = coverKey,
    available = available,
    status = status.toModel(),
    progress = progress.toInt(),
    linked = linked,
    pinned = pinned,
    hidden = hidden,
    audio = audio?.toModel(),
    storyteller = storyteller?.toModel(),
)

private fun RustBookStoryteller.toModel() = BookStoryteller(
    serverId = serverId,
    bookUuid = bookUuid,
    edition = edition.toModel(),
)

internal fun RustAudioKind.toModel() = when (this) {
    RustAudioKind.AUDIOBOOK -> AudioKind.Audiobook
    RustAudioKind.READALOUD -> AudioKind.Readaloud
}

private fun RustBookAudio.toModel() = BookAudio(
    kind = kind.toModel(),
    narrator = narrator,
    durationMs = durationMs.toLong(),
    squareCover = squareCover,
    colors = colors?.let { CoverColors(it.dominant.toInt(), it.muted.toInt()) },
    timeLeftMs = timeLeftMs?.toLong(),
    folder = folder,
)

internal fun LibraryMediaFilter.toRust(): RustLibraryMediaFilter = when (this) {
    LibraryMediaFilter.All -> RustLibraryMediaFilter.ALL
    LibraryMediaFilter.Books -> RustLibraryMediaFilter.BOOKS
    LibraryMediaFilter.Audiobooks -> RustLibraryMediaFilter.AUDIOBOOKS
}

internal fun RustLibraryMediaFilter.toModel(): LibraryMediaFilter = when (this) {
    RustLibraryMediaFilter.ALL -> LibraryMediaFilter.All
    RustLibraryMediaFilter.BOOKS -> LibraryMediaFilter.Books
    RustLibraryMediaFilter.AUDIOBOOKS -> LibraryMediaFilter.Audiobooks
}

internal fun RustNextBook.toModel() = NextBook(
    book = book?.toModel(),
    kind = kind?.toModel(),
    ended = ended,
    series = series,
    folder = folder,
)

private fun RustNextBookKind.toModel(): NextBookKind = when (this) {
    RustNextBookKind.SERIES -> NextBookKind.Series
    RustNextBookKind.FOLDER -> NextBookKind.Folder
}

private fun LibrarySort.toRust(): RustLibrarySort = when (this) {
    LibrarySort.Title -> RustLibrarySort.TITLE
    LibrarySort.Author -> RustLibrarySort.AUTHOR
    LibrarySort.Series -> RustLibrarySort.SERIES
    LibrarySort.RecentlyRead -> RustLibrarySort.RECENTLY_READ
    LibrarySort.RecentlyAdded -> RustLibrarySort.RECENTLY_ADDED
}

private fun LibraryBrowse.toRust(): RustLibraryBrowse = when (this) {
    LibraryBrowse.AllBooks -> RustLibraryBrowse.ALL_BOOKS
    LibraryBrowse.Folders -> RustLibraryBrowse.FOLDERS
    LibraryBrowse.Authors -> RustLibraryBrowse.AUTHORS
    LibraryBrowse.Series -> RustLibraryBrowse.SERIES
    LibraryBrowse.Genres -> RustLibraryBrowse.GENRES
    LibraryBrowse.Status -> RustLibraryBrowse.STATUS
    LibraryBrowse.Collections -> RustLibraryBrowse.COLLECTIONS
}

private fun LibraryGroupSort.toRust(): RustLibraryGroupSort = when (this) {
    LibraryGroupSort.Name -> RustLibraryGroupSort.NAME
    LibraryGroupSort.RecentlyRead -> RustLibraryGroupSort.RECENTLY_READ
    LibraryGroupSort.RecentlyAdded -> RustLibraryGroupSort.RECENTLY_ADDED
    LibraryGroupSort.MostBooks -> RustLibraryGroupSort.MOST_BOOKS
}

internal fun LibraryQuerySource.toRust(): RustLibraryQuerySource = when (this) {
    LibraryQuerySource.Library -> RustLibraryQuerySource.LIBRARY
    LibraryQuerySource.Home -> RustLibraryQuerySource.HOME
    LibraryQuerySource.Files -> RustLibraryQuerySource.FILES
    LibraryQuerySource.Player -> RustLibraryQuerySource.PLAYER
}

internal fun DetailsConsumer.toRust(): RustDetailsConsumer = when (this) {
    DetailsConsumer.Library -> RustDetailsConsumer.LIBRARY
    DetailsConsumer.Import -> RustDetailsConsumer.IMPORT
    DetailsConsumer.Reader -> RustDetailsConsumer.READER
}

internal fun LibraryQuery.toRust() = RustLibraryQuery(
    query = query,
    sort = sort.toRust(),
    groupSort = groupSort.toRust(),
    browse = browse.toRust(),
    folder = folder,
    group = group,
    series = series,
    media = media.toRust(),
)

private fun RustLibraryGroupCover.toModel() = LibraryGroupCover(
    coverKey = coverKey,
    title = title,
    square = square,
)

private fun RustLibraryGroup.toModel() = LibraryGroup(
    key = key,
    name = name,
    bookCount = bookCount.toInt(),
    covers = covers.map { it.toModel() },
    linked = linked,
)

internal fun RustLibraryListing.toModel() = LibraryListing(
    books = books.map { it.toModel() },
    groups = groups.map { it.toModel() },
    seriesOrder = seriesOrder,
    folder = folder,
)

private fun RustBookStatus.toModel() = when (this) {
    RustBookStatus.READING -> BookStatus.Reading
    RustBookStatus.UNREAD -> BookStatus.Unread
    RustBookStatus.FINISHED -> BookStatus.Finished
    RustBookStatus.DID_NOT_FINISH -> BookStatus.DidNotFinish
}

private fun RustBookLink.toModel() = BookLink(key = key, name = name)

private fun RustBookFolder.toModel() = BookFolder(
    name = name,
    segments = segments.map { it.toModel() },
)

internal fun RustBookDetails.toModel() = BookDetails(
    book = book.toModel(),
    status = status.toModel(),
    progress = progress.toInt(),
    lastOpened = lastOpened.toLong(),
    finished = finished,
    pinned = pinned,
    hidden = hidden,
    synopsis = synopsis,
    annotations = annotations.toInt(),
    authors = authors.map { it.toModel() },
    series = series?.toModel(),
    genres = genres.map { it.toModel() },
    folder = folder?.toModel(),
    fileName = fileName,
    fileSize = fileSize.toLong(),
    language = language,
    addedDay = addedDay,
)

internal fun RustLibrarySnapshot.toModel() = LibrarySnapshot(
    revision = revision.toLong(),
    partial = partial,
    cached = cached,
    books = books.map { it.toModel() },
)

private fun RustHomeBook.toModel() = HomeBook(
    book = book.toModel(),
    progress = progress.toInt(),
    lastOpened = lastOpened.toLong(),
    pinned = pinned,
    finished = finished,
    started = started,
)

private fun RustHomeSnapshot.toModel() = HomeSnapshot(
    current = current?.toModel(),
    others = others.map { it.toModel() },
)

private fun RustCollectionAction.toModel(): CollectionAction = when (this) {
    RustCollectionAction.CREATE -> CollectionAction.Create
    RustCollectionAction.RENAME -> CollectionAction.Rename
    RustCollectionAction.DELETE -> CollectionAction.Delete
    RustCollectionAction.ADD_BOOKS -> CollectionAction.AddBooks
    RustCollectionAction.REMOVE_BOOKS -> CollectionAction.RemoveBooks
    RustCollectionAction.UNDO -> CollectionAction.Undo
}

internal fun RustCollectionError.toModel(): CollectionError = when (this) {
    is RustCollectionError.InvalidName -> CollectionError.InvalidName
    is RustCollectionError.DuplicateName -> CollectionError.DuplicateName
    is RustCollectionError.NotFound -> CollectionError.NotFound
    is RustCollectionError.TooManyCollections -> CollectionError.TooManyCollections
    is RustCollectionError.TooManyBooks -> CollectionError.TooManyBooks
    is RustCollectionError.Failed -> CollectionError.Failed(message)
}

internal fun RustCollectionSummary.toModel() = CollectionSummary(
    id = id,
    name = name,
    availableCount = availableCount.toInt(),
    coverKeys = coverKeys,
)

internal fun RustCollectionChange.toModel() = CollectionChange(
    action = action.toModel(),
    id = id,
    name = name,
    books = books,
    collections = collections.map { it.toModel() },
)

private fun RustSizeLimit.toModel() = when (this) {
    RustSizeLimit.MARKDOWN -> SizeLimit.Markdown
    RustSizeLimit.FB2_OR_TEXT -> SizeLimit.Fb2OrText
    RustSizeLimit.EPUB_OR_AUDIO -> SizeLimit.EpubOrAudio
    RustSizeLimit.COMIC -> SizeLimit.Comic
    RustSizeLimit.BOOK -> SizeLimit.Book
}

private fun RustAudioLimit.toModel() = when (this) {
    RustAudioLimit.FILES -> AudioLimit.Files
    RustAudioLimit.NAMES -> AudioLimit.Names
}

internal fun ImportException.toModel(): ImportError = when (this) {
    is ImportException.InvalidName -> ImportError.InvalidName
    is ImportException.UnsupportedFormat -> ImportError.UnsupportedFormat
    is ImportException.NameTooLong -> ImportError.NameTooLong
    is ImportException.InvalidBook -> ImportError.InvalidBook(detail)
    is ImportException.TooLarge -> ImportError.TooLarge(limit.toModel())
    is ImportException.HiddenText -> ImportError.HiddenText
    is ImportException.Drm -> ImportError.Drm
    is ImportException.Video -> ImportError.Video
    is ImportException.AudioLeftOut -> ImportError.AudioLeftOut(limit.toModel())
    is ImportException.Duplicate -> ImportError.Duplicate(bookId)
    is ImportException.NoSpace -> ImportError.NoSpace
    is ImportException.Io -> ImportError.Io(detail)
    is ImportException.WorkerGone -> ImportError.WorkerGone
}

internal fun RustLibraryEvent.toModel(): LibraryEvent = when (this) {
    is RustLibraryEvent.Snapshot -> LibraryEvent.Snapshot(snapshot.toModel())
    is RustLibraryEvent.Home -> LibraryEvent.Home(home.toModel())
    RustLibraryEvent.LinkedRescan, is RustLibraryEvent.Linked, is RustLibraryEvent.LinkedRead, is RustLibraryEvent.Imported,
    is RustLibraryEvent.ImportFailed, is RustLibraryEvent.Unlinked, is RustLibraryEvent.LinkedBook,
    is RustLibraryEvent.LinkedCheck, is RustLibraryEvent.LinkedFolderSaved, is RustLibraryEvent.LinkedFileEdited,
    -> error("import replies are handled directly")
    is RustLibraryEvent.Listing, is RustLibraryEvent.ScopeBooks, is RustLibraryEvent.Details,
    is RustLibraryEvent.Collections, is RustLibraryEvent.CollectionsHolding,
    -> error("query replies are handled directly")
    is RustLibraryEvent.Cover -> error("cover replies are handled directly")
    is RustLibraryEvent.NextBook -> error("next book replies are handled directly")
    is RustLibraryEvent.BookAction, is RustLibraryEvent.Undo -> error("book action replies are handled directly")
    is RustLibraryEvent.Deleted, is RustLibraryEvent.CollectionEdited, is RustLibraryEvent.CollectionUndo,
    -> error("delete and collection edit replies are handled directly")
    is RustLibraryEvent.Companions, is RustLibraryEvent.CompanionRead, is RustLibraryEvent.CompanionCandidates,
    is RustLibraryEvent.CompanionEdited,
    -> error("companions are handled directly")
    is RustLibraryEvent.WorkerGone -> error("a lost thread is handled directly")
}
