//! Formatting for the types the core modules return: dictionary errors,
//! intake refusals, catalogue presets and downloads, and the 12-hour clock.

use std::path::Path;

use crate::i18n::L10n;
use crate::update::CheckError;
use crate::update::download::MIN_BATTERY;
use verso_core::clock::LocalTime;
use verso_core::dictionary::downloads::{InstallError, NetworkError as DictionaryNetworkError};
use verso_core::dictionary::sets::EditError;
use verso_core::dictionary::worker::{ChangeError, DeleteError, FlushError, PrefsError, Warning};
use verso_core::library::format::BookFormat;
use verso_core::library::intake;
use verso_core::net::FetchError;
use verso_core::opds::downloads::{DownloadError as CatalogDownloadError, NetworkError as CatalogNetworkError};
use verso_core::opds::presets::{PRESETS, is_other, preset_index};
use verso_update::Error as ReleaseError;

/// A dictionary source or configuration warning, worded for the screen.
pub fn dictionary_warning_text(warning: &Warning, l10n: L10n) -> String {
    let folder = |path: &Path| path.display().to_string();
    match warning {
        Warning::FolderSettings(e) => l10n.fmt("dicts-warn-folder-settings", &[("error", e.as_str().into())]),
        Warning::FolderAbsent(path) => l10n.fmt("dicts-warn-folder-absent", &[("folder", folder(path).into())]),
        Warning::FolderLimit(path) => l10n.fmt("dicts-warn-folder-limit", &[("folder", folder(path).into())]),
        Warning::SetsNotAdded(e) => {
            l10n.fmt("dicts-warn-sets-not-added", &[("error", dictionary_prefs_error_text(e, l10n).into())])
        }
        Warning::PrefsUnreadable(e) => l10n.fmt("dicts-warn-prefs-unreadable", &[("error", e.as_str().into())]),
        Warning::Plain(text) => text.clone(),
    }
}

/// Why saving dictionary preferences failed, worded for the screen.
pub fn dictionary_prefs_error_text(error: &PrefsError, l10n: L10n) -> String {
    match error {
        PrefsError::TooBig => l10n.t("dicts-err-prefs-too-big").into_owned(),
        PrefsError::Other(e) => e.clone(),
    }
}

/// Why deleting a native dictionary failed, worded for the screen.
pub fn dictionary_delete_error_text(error: &DeleteError, l10n: L10n) -> String {
    match error {
        DeleteError::NotFound => l10n.t("dicts-err-delete-missing").into_owned(),
        DeleteError::NotNative => l10n.t("dicts-err-delete-not-native").into_owned(),
        DeleteError::Unreadable => {
            l10n.fmt("dicts-err-delete-failed", &[("error", l10n.t("dicts-err-delete-read-detail").into())])
        }
        DeleteError::Stopped => l10n.t("dicts-err-delete-stopped").into_owned(),
        DeleteError::Failed(error) => l10n.fmt("dicts-err-delete-failed", &[("error", error.as_str().into())]),
    }
}

/// Why a dictionary set or language edit was refused. The editor words
/// InvalidLanguageTag in the interface language itself.
pub fn dictionary_edit_error_text(error: EditError) -> &'static str {
    match error {
        EditError::InvalidLanguageTag => "Invalid language tag",
        EditError::SetIdTakenOrEmpty => "Set ID already exists or is empty",
        EditError::EmptySetName => "Set name is empty",
        EditError::DeleteDefault => "Default cannot be deleted",
        EditError::UnknownSet => "Unknown dictionary set",
        EditError::DefaultHasLanguages => "Default has no languages",
        EditError::UnknownDictionary => "Unknown dictionary",
    }
}

/// Why a dictionary edit sent to the worker didn't change the saved
/// preferences, worded for the screen.
pub fn dictionary_change_error_text(error: &ChangeError, l10n: L10n) -> String {
    match error {
        ChangeError::ForgetPresent => l10n.t("dicts-err-forget-present").into_owned(),
        ChangeError::Reread => l10n.t("dicts-err-prefs-reread").into_owned(),
        ChangeError::Save(e) => dictionary_prefs_error_text(e, l10n),
        ChangeError::Edit(e) => dictionary_edit_error_text(*e).to_owned(),
        ChangeError::Delete(e) => dictionary_delete_error_text(e, l10n),
    }
}

/// Why waiting for dictionary preference saves failed, worded for the exit
/// toast.
pub fn dictionary_flush_error(error: &FlushError, l10n: L10n) -> String {
    match error {
        FlushError::Reread => format!("Couldn't save dictionary preferences: {}", l10n.t("dicts-err-prefs-reread")),
        FlushError::Save(e) => {
            format!("Couldn't save dictionary preferences: {}", dictionary_prefs_error_text(e, l10n))
        }
        FlushError::Stopped => "dictionary worker stopped before saving".into(),
    }
}

/// A catalogue preset's shown name; *Other* is translated, the rest are
/// the servers' own names.
pub fn catalog_preset_name(key: &str, l10n: L10n) -> String {
    if is_other(key) { l10n.t("catalog-preset-other").into_owned() } else { PRESETS[preset_index(key)].name.to_owned() }
}

/// The 12-hour clock time with the language's `AM`/`PM` wording.
pub fn clock_h12(time: LocalTime, l10n: L10n) -> String {
    let hour = match time.hour % 12 {
        0 => 12,
        h => h,
    };
    let clock = format!("{hour}:{:02}", time.minute);
    l10n.fmt(if time.hour < 12 { "clock-am" } else { "clock-pm" }, &[("time", clock.into())])
}

/// The English sentence shown for an intake failure. These errors have
/// always been English-only; the app words them here for every screen that
/// shows them.
pub fn intake_error_plain(error: &intake::Error) -> String {
    match error {
        intake::Error::DestinationMissing => "no destination folder".into(),
        intake::Error::DestinationOutside => "destination outside the library".into(),
        intake::Error::DestinationHidden => "destination hidden or a sidecar folder".into(),
        intake::Error::DestinationNotFolder => "destination is not a folder".into(),
        intake::Error::DestinationNotFound => "destination folder does not exist".into(),
        intake::Error::DestinationUnreadable => "destination folder could not be opened".into(),
        intake::Error::DestinationAlias => "destination not spelled as listed".into(),
        intake::Error::Name(problem) => match problem {
            intake::NameProblem::Invalid => "Invalid file name.",
            intake::NameProblem::UnsupportedFormat => {
                "Only EPUB, PDF, FB2, comic (CBZ, CBT), Markdown and text (TXT) books can be added here. Use the Files tab for other files."
            }
            intake::NameProblem::TooLong => "That file name is too long.",
        }
        .into(),
        intake::Error::SpaceFull => "not enough free space".into(),
        intake::Error::SpaceUnreadable(e) => format!("could not check free space: {e}"),
        intake::Error::Invalid(format) => match format {
            intake::InvalidFormat::Epub => "This file isn't a valid EPUB. Use the Files tab for other files.",
            intake::InvalidFormat::Pdf => "This file isn't a valid PDF. Use the Files tab for other files.",
            intake::InvalidFormat::Comic => "This file isn't a valid comic. Use the Files tab for other files.",
            intake::InvalidFormat::Fb2 => "This file isn't a valid FB2 book. Use the Files tab for other files.",
            intake::InvalidFormat::NotText => "This file isn't a text file. Use the Files tab for other files.",
            intake::InvalidFormat::NotMarkdown => {
                "This file isn't valid UTF-8 Markdown. Use the Files tab for other files."
            }
        }
        .into(),
        intake::Error::Metadata { format, detail } => {
            let label = match format {
                BookFormat::Epub => "Not a valid EPUB",
                BookFormat::Pdf => "Not a valid PDF",
                BookFormat::Comic => "Not a valid comic",
                BookFormat::Fb2 => "Not a valid FB2 book",
                BookFormat::Text => "Not a valid text file",
                BookFormat::Markdown => "Not a valid Markdown file",
            };
            format!("{label}: {detail}")
        }
        intake::Error::TooLarge(limit) => match limit {
            intake::SizeLimit::Markdown => "Markdown files can be at most 16 MB.",
            intake::SizeLimit::Fb2OrText => "FB2 and text files can be at most 256 MB.",
        }
        .into(),
        intake::Error::HiddenText(hidden) => match hidden {
            intake::HiddenText::Off => "Text files are hidden. Change this in Settings → Library → Text files.",
            intake::HiddenText::Name => "Text files named README, LICENSE and similar are always hidden.",
            intake::HiddenText::UnderMinimum { min_kb } => {
                return format!(
                    "Text files under {min_kb} KB are hidden. Change this in Settings → Library → Text files."
                );
            }
        }
        .into(),
        intake::Error::Io { context, error } => {
            let context = match context {
                intake::IoContext::SavedBook => "Couldn't read the saved book.",
            };
            format!("{context}: {error}")
        }
        intake::Error::WorkerStopped => "the library worker stopped".into(),
    }
}

/// Why a dictionary catalog fetch, install or removal failed.
pub fn install_error_plain(error: &InstallError, l10n: L10n) -> String {
    use FetchError as F;
    match error {
        InstallError::Network(DictionaryNetworkError::Fetch(F::Status(404))) => {
            l10n.t("dict-dl-err-not-found").into_owned()
        }
        InstallError::Network(DictionaryNetworkError::Fetch(F::Status(code))) => {
            l10n.fmt("dict-dl-err-http-status", &[("code", (*code).into())])
        }
        InstallError::Network(DictionaryNetworkError::Fetch(F::Timeout | F::Unreachable(_))) => {
            l10n.t("dict-dl-err-unreachable").into_owned()
        }
        InstallError::Network(DictionaryNetworkError::Release(ReleaseError::UnsupportedFormat(_))) => {
            l10n.t("dict-dl-err-catalog-newer").into_owned()
        }
        InstallError::Network(DictionaryNetworkError::Release(ReleaseError::Catalog(_))) => {
            l10n.t("dict-dl-err-catalog-damaged").into_owned()
        }
        InstallError::Network(DictionaryNetworkError::Release(_)) => {
            l10n.t("dict-dl-err-catalog-unsigned").into_owned()
        }
        InstallError::Network(e) => super::check_error_plain(&CheckError::from(e), l10n),
        InstallError::Stale(..) => l10n.t("dict-dl-err-stale").into_owned(),
        InstallError::NotOffered => l10n.t("dict-dl-err-not-offered").into_owned(),
        InstallError::UpdateVerso(version) => {
            l10n.fmt("dict-dl-err-update-verso", &[("version", version.to_string().into())])
        }
        InstallError::LowBattery(percent) => {
            l10n.fmt("dict-dl-err-low-battery", &[("percent", (*percent).into()), ("min", MIN_BATTERY.into())])
        }
        InstallError::NotEnoughSpace { needed, free } => l10n.fmt(
            "dict-dl-err-no-space",
            &[("needed", super::file_size(*needed, l10n).into()), ("free", super::file_size(*free, l10n).into())],
        ),
        InstallError::DiskFull => l10n.t("dict-dl-err-disk-full").into_owned(),
        InstallError::Download(_) => l10n.t("dict-dl-err-download").into_owned(),
        InstallError::Damaged(_) => l10n.t("dict-dl-err-damaged").into_owned(),
        InstallError::Storage(e) => l10n.fmt("dict-dl-err-storage", &[("error", e.as_str().into())]),
        InstallError::NotInstalled => l10n.t("dict-dl-err-not-installed").into_owned(),
        InstallError::NotSetAside => l10n.t("dict-dl-err-not-set-aside").into_owned(),
        InstallError::Cancelled => l10n.t("dict-dl-err-cancelled").into_owned(),
    }
}

/// A catalogue download failure as the book sheet's line.
pub fn catalog_download_error_line(error: &CatalogDownloadError, l10n: L10n) -> String {
    use FetchError as F;
    match error {
        CatalogDownloadError::Network(error) => match CheckError::from(error) {
            CheckError::WifiOff => l10n.t("catalog-err-wifi-off").into_owned(),
            CheckError::NotConnected => l10n.t("catalog-err-not-connected").into_owned(),
            CheckError::Fetch(F::Timeout) => l10n.t("catalog-err-timeout").into_owned(),
            CheckError::Fetch(F::Status(429)) => l10n.t("catalog-err-busy").into_owned(),
            CheckError::Fetch(F::Status(code)) => l10n.fmt("catalog-err-status", &[("code", code.into())]),
            CheckError::Fetch(F::TooLarge(_)) => l10n.t("catalog-err-too-large").into_owned(),
            CheckError::Fetch(_) => l10n.t("catalog-err-unreachable").into_owned(),
            _ => l10n.t("catalog-err-no-connection").into_owned(),
        },
        CatalogDownloadError::Login => l10n.t("catalog-err-login").into_owned(),
        CatalogDownloadError::Forbidden => l10n.t("catalog-err-forbidden").into_owned(),
        CatalogDownloadError::NotFound => l10n.t("catalog-err-not-found").into_owned(),
        CatalogDownloadError::Status(code) => l10n.fmt("catalog-err-status", &[("code", (*code).into())]),
        CatalogDownloadError::TooLarge => l10n.t("catalog-err-too-large").into_owned(),
        CatalogDownloadError::SpaceFull => {
            l10n.fmt("catalog-err-space", &[("device", crate::platform::device_name().into())])
        }
        CatalogDownloadError::Invalid(error) => l10n
            .fmt("catalog-sheet-error", &[("error", intake_error_plain(&intake::Error::from(error.clone())).into())]),
        CatalogDownloadError::HiddenText(error) => {
            l10n.fmt("catalog-sheet-error", &[("error", intake_error_plain(&intake::Error::HiddenText(*error)).into())])
        }
        CatalogDownloadError::Io(_) => l10n.t("catalog-err-disk").into_owned(),
        CatalogDownloadError::LiveDataEdited => l10n.t("catalog-err-live-edited").into_owned(),
        CatalogDownloadError::UnsupportedFormat => l10n.t("catalog-err-unsupported").into_owned(),
        CatalogDownloadError::UnknownCatalog => l10n.t("catalog-err-unknown-catalog").into_owned(),
        CatalogDownloadError::Cancelled => l10n.t("common-cancel").into_owned(),
    }
}

impl From<&DictionaryNetworkError> for CheckError {
    fn from(error: &DictionaryNetworkError) -> Self {
        match error {
            DictionaryNetworkError::Unreached(e) => (*e).into(),
            DictionaryNetworkError::Fetch(e) => Self::Fetch(e.clone()),
            DictionaryNetworkError::Release(e) => Self::Release(e.clone()),
        }
    }
}

impl From<&CatalogNetworkError> for CheckError {
    fn from(error: &CatalogNetworkError) -> Self {
        match error {
            CatalogNetworkError::Unreached(e) => (*e).into(),
            CatalogNetworkError::Fetch(e) => Self::Fetch(e.clone()),
        }
    }
}
