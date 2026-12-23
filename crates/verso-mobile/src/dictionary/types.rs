//! Flat bridge types for the dictionary object: lookups, catalog packs,
//! download progress, typed failures and installed dictionaries.

use crate::online::OnlineLanguage;

/// A battery reading passed with each pack install.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BatteryReading {
    /// Percent from 0 to 100.
    pub percent: u8,
    pub charging: bool,
}

/// Why a pack catalog fetch, install or removal failed.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum PackError {
    LowBattery {
        percent: u8,
        minimum: u8,
    },
    NotEnoughSpace {
        needed: u64,
        free: u64,
    },
    DiskFull,
    /// The phone is offline or its network has not joined yet.
    NoNetwork,
    Timeout,
    Unreachable,
    Tls,
    HttpStatus {
        status: u16,
    },
    /// A response was too large or wasn't HTTPS.
    BadResponse,
    /// The catalog signature or key was refused.
    Signature,
    /// The archive hash or unpacked contents don't match the catalog.
    Damaged,
    /// The catalog is from a newer Verso.
    CatalogTooNew,
    CatalogInvalid {
        detail: String,
    },
    StaleCatalog,
    UpdateApp {
        version: String,
    },
    NotOffered,
    NotInstalled,
    /// Undoing a removal that isn't set aside any more.
    NotSetAside,
    Storage {
        detail: String,
    },
    Cancelled,
    Other {
        detail: String,
    },
}

/// What a dictionary lookup shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LookupState {
    Found,
    NotFound,
    /// No dictionaries are installed at all.
    NoDictionaries,
    /// Every installed dictionary is disabled.
    Disabled,
    /// Searching dictionaries, before any definition or index preparation.
    Searching,
    /// Building a dictionary's index; `preparing` names it.
    Indexing,
    Error,
}

/// Why a lookup failed before or while reading dictionaries.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LookupError {
    QueryTooLong { max_chars: u32 },
    ReadFailed,
}

/// A lookup result for one request. Progressive replies arrive with the same
/// `request_id` until `complete` is true.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupResult {
    pub request_id: u64,
    /// The query after trimming and joining whitespace.
    pub query: String,
    pub state: LookupState,
    pub complete: bool,
    /// The dictionary whose index is being built, if any.
    pub preparing: Option<LookupPreparing>,
    /// The selected dictionary's definition, when one was found.
    pub dictionary: Option<LookupDictionary>,
    /// Every dictionary that matched, in lookup order.
    pub matches: Vec<LookupMatch>,
    /// Every dictionary group, for choosing the book's from the card.
    pub sets: Vec<LookupSet>,
    /// The group this lookup searched; None for a query refused before it.
    pub group: Option<LookupGroup>,
    /// Set when nothing was found and the card may say there is no dictionary
    /// for this language, the book's.
    pub missing_language: Option<OnlineLanguage>,
    pub warnings: Vec<DictionaryWarning>,
    pub error: Option<LookupError>,
}

/// The dictionary whose index is being prepared.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupPreparing {
    pub dictionary_id: String,
    pub dictionary_name: String,
}

/// The definition from the selected dictionary.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupDictionary {
    pub id: String,
    pub name: String,
    /// Present when the definition is for base forms or compound parts.
    pub base_forms: Option<LookupBaseForms>,
    pub entries: Vec<LookupEntry>,
}

/// How the query was inflected to find the definition.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupBaseForms {
    pub query: String,
    /// Distinct base forms shown, one to three, or the two compound parts.
    pub count: u32,
    /// The entries are the parts of a compound query, modifier first.
    pub parts: bool,
}

/// One dictionary entry: its headword and structured definition blocks.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupEntry {
    pub headword: String,
    pub blocks: Vec<LookupBlock>,
}

/// A structured definition block, already parsed from StarDict markup.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupBlock {
    pub kind: LookupBlockKind,
    /// Indentation depth for nested senses.
    pub depth: u8,
    pub text: String,
    pub spans: Vec<LookupSpan>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LookupBlockKind {
    Text,
    Heading,
    Gap,
    Rule,
    /// The entry has no supported text definition.
    NoticeNoText,
    /// The lookup's size cap left out more content.
    NoticeOmitted,
}

/// A styled run inside a block. `start` and `end` are UTF-16 code unit
/// offsets into the block's `text`, ready for Kotlin strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupSpan {
    pub start: u32,
    pub end: u32,
    pub bold: bool,
    pub italic: bool,
    pub muted: bool,
    pub phonetic: bool,
    pub link: bool,
}

/// A dictionary group a lookup can use instead of the one the book's
/// language chooses.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupSet {
    pub id: String,
    pub name: String,
}

/// The group a lookup searched, and the language that led to it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupGroup {
    pub set_id: String,
    /// The book's or the word's language among the group's; None for the main
    /// list and for a group picked by hand in another language.
    pub language: Option<OnlineLanguage>,
}

/// A language a dictionary group can be for.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct DictionaryLanguage {
    pub code: String,
    /// Its English name.
    pub name: String,
    /// What its speakers call it, where that differs, for search.
    pub native_name: Option<String>,
}

/// A dictionary that matched a lookup, with its compact index hits.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LookupMatch {
    pub dictionary_id: String,
    pub dictionary_name: String,
    /// The text this dictionary matched (the query or a longer span).
    pub query: String,
    pub headwords: Vec<String>,
    pub entry_count: u32,
    /// Base-form or compound-part count when the match was inflected.
    pub base_forms: Option<u32>,
    pub parts: bool,
}

/// A source, preference or dictionary problem for the UI to word.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DictionaryWarning {
    FolderSettings { detail: String },
    FolderAbsent { path: String },
    FolderLimit { path: String },
    SetsNotAdded { detail: String },
    PreferencesUnreadable { detail: String },
    DictionaryUnreadable { dictionary: String, detail: String },
    Other { detail: String },
}

/// A pack offered by the catalog.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PackInfo {
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: String,
    pub kind: PackKind,
    pub category: PackCategory,
    pub language_from: String,
    pub language_to: String,
    pub variant: PackVariant,
    pub download_bytes: u64,
    pub unpacked_bytes: u64,
    pub licence: String,
    pub attribution: String,
    pub source_url: String,
    pub min_app: String,
    /// The installed version when this pack is installed.
    pub installed_version: Option<String>,
    /// A newer catalog version is offered than the installed one.
    pub update_available: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum PackKind {
    Dictionary,
    Thesaurus,
}

/// What a pack explains, for grouping the download list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum PackCategory {
    /// English words explained in English (or another language).
    EnglishExplanations,
    /// Another language's words explained in English.
    ToEnglish,
    /// Synonyms for English words.
    Thesaurus,
    /// A language's words explained in that language.
    Monolingual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum PackVariant {
    Full,
    Compact,
}

/// The signed pack catalog last loaded or fetched.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PackCatalog {
    /// The day the catalog was generated, `YYYY-MM-DD`.
    pub generated: String,
    pub packs: Vec<PackInfo>,
}

/// How far a pack job has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum PackStep {
    Preparing,
    Downloading { done: u64, total: u64 },
    Unpacking,
    Installing,
    Removing,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PackWorking {
    pub id: String,
    pub step: PackStep,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PackFailure {
    pub id: String,
    pub error: PackError,
}

/// One dictionary's place in a group: its order and whether it answers.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SetDictionary {
    pub id: String,
    pub enabled: bool,
}

/// A group of dictionaries (a core dictionary set): its language set,
/// whether it keeps its own order or follows the main list, and its
/// dictionaries in order.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct DictionarySet {
    pub id: String,
    pub name: String,
    pub languages: Vec<String>,
    /// False while the group follows the main list's order.
    pub custom_order: bool,
    pub dictionaries: Vec<SetDictionary>,
}

/// An installed StarDict dictionary from a pack or the native folder.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct InstalledDictionary {
    /// The worker's dictionary id, for enabling and ordering it.
    pub id: String,
    pub name: String,
    /// The downloaded pack this dictionary came from, when it did.
    pub pack_id: Option<String>,
    pub word_count: Option<u32>,
    pub enabled: bool,
    /// Technical read error for logs; the UI words the presence of it.
    pub error: Option<String>,
}

/// The pack catalog, installed packs, installed dictionaries and jobs.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PacksSnapshot {
    pub revision: u64,
    pub catalog: Option<PackCatalog>,
    pub catalog_fresh: bool,
    pub fetching: bool,
    pub catalog_error: Option<PackError>,
    pub installed: Vec<PackInfo>,
    pub dictionaries: Vec<InstalledDictionary>,
    pub sets: Vec<DictionarySet>,
    pub warnings: Vec<DictionaryWarning>,
    pub working: Option<PackWorking>,
    pub queued: Vec<String>,
    pub failed: Vec<PackFailure>,
}

/// Why changing dictionary preferences failed.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DictionaryManageError {
    UnknownDictionary,
    UnknownSet,
    PreferencesReread,
    PreferencesTooBig,
    PreferencesSave { detail: String },
    Other { detail: String },
}

/// Events the dictionary object hands out from `drain`.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DictionaryEvent {
    Lookup {
        result: LookupResult,
    },
    Packs {
        packs: PacksSnapshot,
    },
    /// Edit `request_id` is made, in set `set`. With a `save_error` it counts
    /// in the app, but the file doesn't have it until a later save works.
    Edited {
        request_id: u64,
        set: String,
        save_error: Option<DictionaryManageError>,
    },
    /// Edit `request_id` changed nothing.
    EditRefused {
        request_id: u64,
        error: DictionaryManageError,
    },
    /// Saving a change that no edit asked for failed, such as a new pack's
    /// place in the lists. Not repeated until a save has worked.
    SaveFailed {
        error: DictionaryManageError,
    },
    /// The dictionary thread died; requests that weren't answered never will
    /// be. The object is closed: `App.dictionary` opens another.
    WorkerGone,
}
