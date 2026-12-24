//! Verso's phone apps: the UniFFI API, phone settings, interface strings and
//! library and reader orchestration over `verso-core`.
//!
//! Kotlin and Swift see flat records and enums; core types never cross the
//! bridge. Every object that does work takes a [`Waker`] callback and exposes
//! `drain()` events; panics in calls become typed errors and close the object.

mod app;
mod bridge;
mod credentials;
mod dictionary;
mod error;
mod fonts;
mod import;
mod jobs;
mod library;
mod logging;
mod notes;
mod online;
mod reader;
mod settings;
#[cfg(test)]
mod settings_tests;
mod source;
mod stats;
mod strings;
mod sync;

pub use app::{App, AppConfig, NetworkLink};
pub use bridge::Waker;
pub use credentials::{Credentials, CredentialsEvent, DeepLKeyError, DeepLTier, SecretCipher, Unsealed};
pub use dictionary::{
    BatteryReading, Dictionary, DictionaryEvent, DictionaryLanguage, DictionaryManageError, DictionarySet,
    DictionaryWarning, InstalledDictionary, LookupBaseForms, LookupBlock, LookupBlockKind, LookupDictionary,
    LookupEntry, LookupError, LookupGroup, LookupMatch, LookupPreparing, LookupResult, LookupSet, LookupSpan,
    LookupState, PackCatalog, PackCategory, PackError, PackFailure, PackInfo, PackKind, PackStep, PackVariant,
    PackWorking, PacksSnapshot, SetDictionary, dictionary_languages,
};
pub use error::{ImportError, MobileError, SizeLimit};
pub use fonts::BookFont;
pub use library::{
    BookAction, BookActionError, BookDetails, BookFolder, BookItem, BookLink, BookStatus, CollectionAction,
    CollectionChange, CollectionError, CollectionSummary, DetailsConsumer, HomeBook, HomeSnapshot, Library,
    LibraryBrowse, LibraryEvent, LibraryGroup, LibraryGroupCover, LibraryGroupSort, LibraryListing, LibraryQuery,
    LibraryQuerySource, LibrarySnapshot, LibrarySort, LibraryWorker, LinkedBookCheck, NextBook, NextBookKind,
};
pub use notes::{
    NoteEntry, Notes, NotesBook, NotesBookLine, NotesBookSort, NotesBooks, NotesCounts, NotesEditFailure, NotesEntries,
    NotesEvent, NotesExport, NotesExportFormat, NotesQuery, NotesScope, NotesShow, NotesSkipped, NotesSort,
};
pub use online::{
    Online, OnlineError, OnlineEvent, OnlineLanguage, OnlineTool, OnlineTranslation, TranslationFallback,
    TranslationProvider, TranslationResult, WikiArticle, WikiBlock, WikiHit, WikipediaResult, translation_languages,
    wikipedia_editions,
};
pub use reader::{
    AnnotationItem, AnnotationKind, AnnotationsSnapshot, BookmarkToggle, ContentsEntry, ExclusionChange, FinishUndo,
    FixedArea, FixedAreaPage, FixedViewport, HighlightColor, HighlightStyle, LentPixels, PagePixels, ReaderChrome,
    ReaderContents, ReaderEvent, ReaderFailure, ReaderFootnote, ReaderImage, ReaderJump, ReaderLayout,
    ReaderOnlineLanguages, ReaderPage, ReaderPageText, ReaderPageWords, ReaderScreen, ReaderSelection, ReaderSession,
    ReaderSyncOffer, ReaderTap, ReadingDirection, ReturnHistory, SearchHitMark, SearchMatch, SearchSnapshot,
    SelectionAdjust, SelectionHandle, SelectionHandleGeometry, SelectionRect, SyncOfferForm, note_limit,
};
pub use settings::{
    Animations, AppearanceMode, AppearancePalette, BarItem, BarSettings, CollectionPreviews, FirstLaunchStep,
    FixedCrop, FixedFit, FixedLayout, FixedPageLimits, FixedPageView, HighlightMark, PageLayoutSettings,
    PageNumberSource, ParagraphsMode, PhoneSettings, ProgressLineMode, ProgressScope, ReadingReset, ReadingSettings,
    Rotation, SettingLimits, TapZone, TextAlignment, TextSettingsLimits, Theme, TypographySettings, fixed_page_limits,
    text_settings_limits,
};
pub use source::{
    BookSource, DocumentCapabilities, LinkFailure, LinkedDeletePreview, LinkedDocument, LinkedFileChange,
    LinkedFileEdit, LinkedFileError, LinkedFileFailure, LinkedFileTarget, LinkedFolder, LinkedListing,
    ProviderDocument, ProviderDocumentReply, ProviderListing, ProviderMutation, ProviderProblem,
};
pub use stats::{
    Stats, StatsBar, StatsBook, StatsBookDetail, StatsBookStatus, StatsCalendar, StatsCalendarDay, StatsCalendarKind,
    StatsDay, StatsDayBook, StatsEvent, StatsGoal, StatsGoalKind, StatsHabits, StatsHome, StatsOverview, StatsRead,
    StatsSession, StatsSpan, StatsTotals,
};
pub use strings::{LanguageResolution, LocaleInfo, MessagePart, Strings, resolve_language, supported_locales};
pub use sync::{
    ProgressSync, SyncChange, SyncEvent, SyncMatching, SyncOffer, SyncProblem, SyncResult, SyncServer, SyncSetup,
    SyncSignIn, SyncStatus,
};

uniffi::setup_scaffolding!();
