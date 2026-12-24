//! Downloaded dictionary packs: snapshots of the core's downloads status and
//! installed dictionaries, and typed conversion of their errors.

use verso_core::device::Battery;
use verso_core::dictionary::Dictionary;
use verso_core::dictionary::downloads::{InstallError, Installed, NetworkError, Status, Step};
use verso_core::dictionary::languages::{language_name, normalize_language, unexplained_language};
use verso_core::dictionary::sets::{DEFAULT, EditError};
use verso_core::dictionary::worker::{ChangeError, DeleteError, PrefsError, Reply};
use verso_core::download::MIN_BATTERY;
use verso_core::net::FetchError;
use verso_core::network::Unreached;
use verso_update::Error as ReleaseError;
use verso_update::{MAX_PACKS, Pack};

use crate::online::OnlineLanguage;

use super::lookup::{MAX_DETAIL_CHARS, MAX_ID_CHARS, MAX_NAME_CHARS, MAX_SETS, clip_chars, warnings_from_reply};
use super::types::{
    BatteryReading, DictionaryManageError, DictionarySet, DictionaryWarning, InstalledDictionary, PackCatalog,
    PackCategory, PackError, PackFailure, PackInfo, PackKind, PackStep, PackVariant, PackWorking, PacksSnapshot,
    SetDictionary,
};

const MAX_DICTIONARIES: usize = 1024;
/// Far above what the language list offers, so no chosen language is cut.
const MAX_LANGUAGES: usize = 1024;
const MAX_DESCRIPTION_CHARS: usize = 512;
const MAX_URL_CHARS: usize = 1024;
const MAX_DICTIONARY_ID_CHARS: usize = 4096;

pub(super) fn battery(reading: BatteryReading) -> Battery {
    Battery { percent: reading.percent, charging: reading.charging }
}

pub(super) fn installed_signature(installed: &Installed) -> Vec<(String, String)> {
    installed.packs.iter().take(MAX_PACKS).map(|p| (p.id.clone(), p.version.clone())).collect()
}

/// The downloaded pack a dictionary came from, when it did.
fn pack_of<'a>(reply: &Reply, dictionary: &'a Dictionary) -> Option<&'a str> {
    reply
        .sources
        .get(dictionary.source)
        .filter(|source| source.downloads)
        .and_then(|_| dictionary.relative.components().next())
        .and_then(|part| part.as_os_str().to_str())
}

/// The language the card may say there is no dictionary for, after a lookup
/// that found nothing. Every installed dictionary counts, on or off.
pub(super) fn missing_language(
    reply: &Reply,
    book_language: &str,
    query: &str,
    status: &Status,
) -> Option<OnlineLanguage> {
    // Only Verso's downloads say what they explain, and a thesaurus doesn't.
    let installed =
        reply.dictionaries.iter().filter_map(|d| match pack_of(reply, d).and_then(|id| status.installed.pack(id)) {
            Some(pack) if pack.kind == "thesaurus" => None,
            pack => Some(pack.map(|pack| pack.languages.from.as_str())),
        });
    let offered = |language: &str| {
        status.catalog.as_ref().is_some_and(|catalog| {
            catalog.packs.iter().any(|p| p.kind != "thesaurus" && normalize_language(&p.languages.from) == language)
        })
    };
    let code = unexplained_language(book_language, query, installed, offered)?;
    let name = language_name(&code).into();
    Some(OnlineLanguage { code, name })
}

pub(super) fn manage_reply_parts(
    reply: &Reply,
) -> (Vec<InstalledDictionary>, Vec<DictionarySet>, Vec<DictionaryWarning>) {
    let mut dictionaries: Vec<InstalledDictionary> = reply
        .dictionaries
        .iter()
        .take(MAX_DICTIONARIES)
        .map(|dictionary| {
            let pack_id = pack_of(reply, dictionary).map(|id| clip_chars(id, MAX_ID_CHARS));
            InstalledDictionary {
                id: clip_chars(&dictionary.id, MAX_DICTIONARY_ID_CHARS),
                name: clip_chars(&dictionary.name, MAX_NAME_CHARS),
                pack_id,
                word_count: dictionary.word_count,
                enabled: !dictionary.disabled,
                error: dictionary.error.as_ref().map(|e| clip_chars(e, MAX_DETAIL_CHARS)),
            }
        })
        .collect();
    // The manage worker applies the set that was edited to the catalog; the
    // phone's main list is Default, so apply it again here, or editing a group
    // would show that group's flags and order as the main list's.
    if let Some(default) = reply.sets.iter().find(|set| set.id == DEFAULT) {
        dictionaries.sort_by_key(|dictionary| {
            default.dictionaries.iter().position(|preference| preference.id == dictionary.id).unwrap_or(usize::MAX)
        });
        for dictionary in &mut dictionaries {
            dictionary.enabled = default
                .dictionaries
                .iter()
                .find(|preference| preference.id == dictionary.id)
                .is_some_and(|preference| !preference.disabled);
        }
    }
    let sets = reply
        .sets
        .iter()
        .take(MAX_SETS)
        .map(|set| DictionarySet {
            id: clip_chars(&set.id, MAX_ID_CHARS),
            name: clip_chars(&set.name, MAX_NAME_CHARS),
            languages: set.languages.iter().take(MAX_LANGUAGES).map(|l| clip_chars(l, 32)).collect(),
            custom_order: set.custom_order,
            dictionaries: set
                .dictionaries
                .iter()
                .take(MAX_DICTIONARIES)
                .map(|d| SetDictionary { id: clip_chars(&d.id, MAX_DICTIONARY_ID_CHARS), enabled: !d.disabled })
                .collect(),
        })
        .collect();
    (dictionaries, sets, warnings_from_reply(reply))
}

pub(super) fn build_snapshot(
    status: &Status,
    dictionaries: &[InstalledDictionary],
    sets: &[DictionarySet],
    warnings: &[DictionaryWarning],
    revision: u64,
) -> PacksSnapshot {
    let catalog = status.catalog.as_ref().map(|catalog| PackCatalog {
        generated: clip_chars(&catalog.generated, 32),
        packs: catalog
            .packs
            .iter()
            .take(MAX_PACKS)
            .map(|pack| {
                let installed = status.installed.pack(&pack.id);
                let update = installed.is_some_and(|i| i.version != pack.version);
                pack_info(pack, installed.map(|i| i.version.clone()), update)
            })
            .collect(),
    });
    let installed = status
        .installed
        .packs
        .iter()
        .take(MAX_PACKS)
        .map(|pack| {
            let offered = status.catalog.as_ref().and_then(|c| c.pack(&pack.id));
            let update = offered.is_some_and(|o| o.version != pack.version);
            pack_info(pack, Some(pack.version.clone()), update)
        })
        .collect();
    let working = status
        .working
        .as_ref()
        .map(|(id, step)| PackWorking { id: clip_chars(id, MAX_ID_CHARS), step: pack_step(step) });
    let queued = status
        .queued
        .iter()
        .take(MAX_PACKS)
        .filter_map(|job| job.pack().map(|id| clip_chars(id, MAX_ID_CHARS)))
        .collect();
    let failed = status
        .failed
        .iter()
        .take(MAX_PACKS)
        .map(|(id, error)| PackFailure { id: clip_chars(id, MAX_ID_CHARS), error: map_install_error(error) })
        .collect();
    PacksSnapshot {
        revision,
        catalog,
        catalog_fresh: status.fresh,
        fetching: status.fetching,
        catalog_error: status.catalog_error.as_ref().map(map_install_error),
        installed,
        dictionaries: dictionaries.to_vec(),
        sets: sets.to_vec(),
        warnings: warnings.to_vec(),
        working,
        queued,
        failed,
    }
}

fn pack_info(pack: &Pack, installed_version: Option<String>, update_available: bool) -> PackInfo {
    PackInfo {
        id: clip_chars(&pack.id, MAX_ID_CHARS),
        version: clip_chars(&pack.version, MAX_ID_CHARS),
        name: clip_chars(&pack.name, MAX_NAME_CHARS),
        description: clip_chars(&pack.description, MAX_DESCRIPTION_CHARS),
        kind: if pack.kind == "thesaurus" { PackKind::Thesaurus } else { PackKind::Dictionary },
        category: pack_category(pack),
        language_from: clip_chars(&pack.languages.from, 32),
        language_to: clip_chars(&pack.languages.to, 32),
        variant: if pack.variant == "compact" { PackVariant::Compact } else { PackVariant::Full },
        download_bytes: pack.download,
        unpacked_bytes: pack.unpacked,
        licence: clip_chars(&pack.licence, MAX_NAME_CHARS),
        attribution: clip_chars(&pack.attribution, MAX_DETAIL_CHARS),
        source_url: clip_chars(&pack.source_url, MAX_URL_CHARS),
        min_app: clip_chars(&pack.min_app.to_string(), 32),
        installed_version: installed_version.map(|v| clip_chars(&v, MAX_ID_CHARS)),
        update_available,
    }
}

/// What a pack explains, for grouping the download list: English words in
/// English, another language's words in English, synonyms, or a language's
/// own words in that language.
fn pack_category(pack: &Pack) -> PackCategory {
    if pack.kind == "thesaurus" {
        return PackCategory::Thesaurus;
    }
    let (from, to) = (pack.languages.from.as_str(), pack.languages.to.as_str());
    if from == "en" {
        PackCategory::EnglishExplanations
    } else if to == "en" {
        PackCategory::ToEnglish
    } else {
        PackCategory::Monolingual
    }
}

fn pack_step(step: &Step) -> PackStep {
    match step {
        Step::Preparing => PackStep::Preparing,
        Step::Downloading { done, total } => PackStep::Downloading { done: *done, total: *total },
        Step::Unpacking => PackStep::Unpacking,
        Step::Installing => PackStep::Installing,
        Step::Removing => PackStep::Removing,
    }
}

pub(super) fn map_install_error(error: &InstallError) -> PackError {
    match error {
        InstallError::Network(error) => map_network_error(error),
        InstallError::Stale(..) => PackError::StaleCatalog,
        InstallError::NotOffered => PackError::NotOffered,
        InstallError::UpdateVerso(version) => PackError::UpdateApp { version: version.to_string() },
        InstallError::LowBattery(percent) => PackError::LowBattery { percent: *percent, minimum: MIN_BATTERY },
        InstallError::NotEnoughSpace { needed, free } => PackError::NotEnoughSpace { needed: *needed, free: *free },
        InstallError::DiskFull => PackError::DiskFull,
        InstallError::Download(error) => map_fetch_error(error),
        InstallError::Damaged(_) => PackError::Damaged,
        InstallError::Storage(detail) => PackError::Storage { detail: clip_chars(detail, MAX_DETAIL_CHARS) },
        InstallError::NotInstalled => PackError::NotInstalled,
        InstallError::NotSetAside => PackError::NotSetAside,
        InstallError::Cancelled => PackError::Cancelled,
    }
}

fn map_network_error(error: &NetworkError) -> PackError {
    match error {
        NetworkError::Unreached(Unreached::Cancelled) => PackError::Cancelled,
        NetworkError::Unreached(Unreached::Off | Unreached::Connecting | Unreached::NoConnection) => {
            PackError::NoNetwork
        }
        NetworkError::Fetch(error) => map_fetch_error(error),
        NetworkError::Release(error) => map_release_error(error),
    }
}

fn map_fetch_error(error: &FetchError) -> PackError {
    match error {
        FetchError::Timeout => PackError::Timeout,
        FetchError::Unreachable(_) => PackError::Unreachable,
        FetchError::Tls(_) => PackError::Tls,
        FetchError::Status(status) => PackError::HttpStatus { status: *status },
        FetchError::TooLarge(_) | FetchError::Insecure(_) => PackError::BadResponse,
        FetchError::Other(detail) => PackError::Other { detail: clip_chars(detail, MAX_DETAIL_CHARS) },
    }
}

fn map_release_error(error: &ReleaseError) -> PackError {
    match error {
        ReleaseError::NoKeys
        | ReleaseError::BadKey
        | ReleaseError::BadSignatureFile
        | ReleaseError::UnknownKey
        | ReleaseError::BadSignature
        | ReleaseError::TrustedComment { .. } => PackError::Signature,
        ReleaseError::UnsupportedFormat(_) => PackError::CatalogTooNew,
        ReleaseError::Manifest(detail) | ReleaseError::Catalog(detail) => {
            PackError::CatalogInvalid { detail: clip_chars(detail, MAX_DETAIL_CHARS) }
        }
    }
}

pub(super) fn manage_error_from_change(error: &ChangeError) -> DictionaryManageError {
    match error {
        ChangeError::Reread => DictionaryManageError::PreferencesReread,
        ChangeError::Save(error) => manage_error_from_prefs(error),
        ChangeError::Edit(EditError::UnknownDictionary) => DictionaryManageError::UnknownDictionary,
        ChangeError::Edit(EditError::UnknownSet) => DictionaryManageError::UnknownSet,
        ChangeError::Edit(error) => DictionaryManageError::Other { detail: error.to_string() },
        ChangeError::ForgetPresent => DictionaryManageError::Other { detail: "dictionary is still present".into() },
        ChangeError::Delete(error) => DictionaryManageError::Other { detail: delete_error_detail(error) },
    }
}

pub(super) fn manage_error_from_prefs(error: &PrefsError) -> DictionaryManageError {
    match error {
        PrefsError::TooBig => DictionaryManageError::PreferencesTooBig,
        PrefsError::Other(detail) => {
            DictionaryManageError::PreferencesSave { detail: clip_chars(detail, MAX_DETAIL_CHARS) }
        }
    }
}

fn delete_error_detail(error: &DeleteError) -> String {
    match error {
        DeleteError::NotFound => "dictionary not found".into(),
        DeleteError::NotNative => "dictionary not in Verso's folder".into(),
        DeleteError::Unreadable => "installed dictionaries unreadable".into(),
        DeleteError::Stopped => "dictionary service stopped".into(),
        DeleteError::Failed(detail) => clip_chars(detail, MAX_DETAIL_CHARS),
    }
}
