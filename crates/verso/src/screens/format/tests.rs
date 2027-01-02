//! The English wording of each formatter, byte for byte, and Russian where
//! its grammar differs: plurals, dates and the decimal comma.

use super::*;
use crate::i18n::locale;
use verso_core::clock::LocalTime;
use verso_core::library::language::DETECTOR_VERSION;

fn en() -> L10n {
    L10n::english()
}

fn ru() -> L10n {
    locale("ru")
}

fn at(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> LocalDateTime {
    LocalDateTime { year, month, day, time: LocalTime { hour, minute }, second: 0 }
}

#[test]
fn says_when_relative_to_now() {
    let now = at(2026, 3, 1, 10, 0);
    let new_year = at(2026, 1, 1, 0, 1);
    for (l10n, dt, now, since_text, ago_text) in [
        (en(), at(2026, 3, 1, 9, 5), now, "today at 09:05", "today"),
        (en(), at(2026, 2, 28, 23, 59), now, "yesterday at 23:59", "yesterday"),
        (en(), at(2026, 2, 27, 8, 0), now, "on 27 Feb", "2 days ago"),
        (en(), at(2026, 2, 26, 8, 0), now, "on 26 Feb", "3 days ago"),
        (en(), at(2025, 12, 31, 8, 0), new_year, "yesterday at 08:00", "yesterday"),
        (en(), at(2026, 2, 22, 8, 0), now, "on 22 Feb", "7 days ago"),
        (en(), at(2026, 2, 21, 8, 0), now, "on 21 Feb", "21 Feb"),
        (en(), at(2025, 11, 3, 8, 0), now, "on 3 Nov 2025", "3 Nov 2025"),
        // A time ahead of the clock (it was set back) shows its date.
        (en(), at(2026, 3, 4, 8, 0), now, "on 4 Mar", "4 Mar"),
        (ru(), at(2026, 3, 1, 9, 5), now, "сегодня в 09:05", "сегодня"),
        (ru(), at(2026, 2, 26, 8, 0), now, "26 фев", "3 дня назад"),
        (ru(), at(2025, 11, 3, 8, 0), now, "3 ноя 2025", "3 ноя 2025"),
    ] {
        assert_eq!(since(dt, now, l10n), since_text, "{l10n:?} {dt:?}");
        assert_eq!(ago(dt, now, l10n), ago_text, "{l10n:?} {dt:?}");
    }
    assert_eq!(date(at(2026, 11, 23, 8, 0), en()), "23 Nov 2026");
    assert_eq!(date(at(2026, 5, 1, 8, 0), ru()), "1 мая 2026");
}

#[test]
fn counts_take_each_plural_form() {
    let authors = |n| browse_counted(Browse::Authors, n, ru());
    let days = |n| ru().count("clock-ago-days", n);
    let pages = |n| ru().count("reader-bar-pages-left", n);
    for (n, author, day, page) in [
        (1, "1 автор", "1 день назад", "1 страница до конца"),
        (2, "2 автора", "2 дня назад", "2 страницы до конца"),
        (5, "5 авторов", "5 дней назад", "5 страниц до конца"),
        (11, "11 авторов", "11 дней назад", "11 страниц до конца"),
        (21, "21 автор", "21 день назад", "21 страница до конца"),
    ] {
        assert_eq!((authors(n), days(n), pages(n)), (author.to_owned(), day.to_owned(), page.to_owned()), "{n}");
    }
    assert_eq!(browse_counted(Browse::Authors, 3, en()), "3 authors");
    assert_eq!(browse_counted(Browse::Series, 1, en()), "1 series");
}

#[test]
fn decimals_use_the_languages_separator() {
    for (bytes, english, russian) in
        [(6_095_497, "6.1 MB", "6,1 МБ"), (94, "0.1 MB", "0,1 МБ"), (2_400_000_000, "2.4 GB", "2,4 ГБ")]
    {
        assert_eq!((file_size(bytes, en()), file_size(bytes, ru())), (english.to_owned(), russian.to_owned()));
    }
    assert_eq!(decimal(12.345, 2, ru()), "12,35");
    assert_eq!(
        (font_size(14.0, en()), font_size(10.5, en()), font_size(10.5, ru())),
        ("14".to_owned(), "10.5".to_owned(), "10,5".to_owned())
    );
}

#[test]
fn durations_read_naturally() {
    for (seconds, english) in [
        (0.0, "< 1 min"),
        (29.0, "< 1 min"),
        (31.0, "1 min"),
        (12.0 * 60.0, "12 min"),
        (59.0 * 60.0 + 40.0, "1 h"),
        (65.0 * 60.0, "1 h 5 min"),
        (320.0 * 60.0, "5 h 20 min"),
    ] {
        assert_eq!(duration(seconds, en()), english, "{seconds}");
    }
    assert_eq!(duration(65.0 * 60.0, ru()), "1 ч 5 мин");
}

#[test]
fn an_update_from_a_file_says_so_instead_of_its_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut status = crate::app_store::Store::at(dir.path().join("data")).updates().status();
    status.file = Some(crate::screens::update::sample_file(&[], &[], &[]));
    let device = crate::platform::device_name();
    assert_eq!(
        update_status_note(&status, |_| String::new(), en()),
        format!("Verso 10.12.3 is ready to install from a file on your {device}.")
    );
    status.file = Some(crate::screens::update::sample_file(&[], &[("fonts", "fonts.tar.gz")], &[]));
    assert_eq!(
        update_status_note(&status, |_| String::new(), en()),
        format!("Verso 10.12.3 is on your {device}, but needs more files before it can install.")
    );
}

#[test]
fn update_failures_have_a_heading_and_plain_words() {
    use FetchError as F;
    use verso_update::check::Refusal;
    let v = |s: &str| s.parse::<verso_update::Version>().unwrap();
    let stale = Refusal::Stale { offered: v("0.1.0"), seen: v("0.2.0") };
    for (error, title, plain) in [
        (
            DownloadError::Check(CheckError::WifiOff),
            "Wi-Fi is off",
            "Turn on Wi-Fi in Settings → Wi-Fi & transfer, then try again.",
        ),
        (
            DownloadError::Check(CheckError::NotConnected),
            "Wi-Fi isn’t connected",
            "Wi-Fi is on but hasn’t joined a network yet. Try again in a moment.",
        ),
        (
            DownloadError::Check(CheckError::NoConnection),
            "Couldn’t connect to Wi-Fi",
            "Couldn’t connect to Wi-Fi. Check that a saved network is in range.",
        ),
        (
            DownloadError::Check(CheckError::Fetch(F::Tls("expired".into()))),
            "Couldn’t connect securely",
            "Couldn’t connect securely. Check the Kindle’s date and time.",
        ),
        (
            DownloadError::Check(CheckError::Fetch(F::Timeout)),
            "Couldn’t reach the update server",
            "The update server took too long to answer.",
        ),
        (
            DownloadError::Check(CheckError::Release(ReleaseError::Manifest("bad".into()))),
            "The update failed verification",
            "The release information was damaged, so nothing was downloaded. Try again later.",
        ),
        (
            DownloadError::Check(CheckError::Release(ReleaseError::BadSignature)),
            "The update failed verification",
            "The release isn’t signed by Verso, so nothing was downloaded.",
        ),
        (
            DownloadError::Check(CheckError::Refused(stale)),
            "This update can’t be installed",
            "The server offered an older release than before, so it was ignored.",
        ),
        (
            DownloadError::Check(CheckError::Unread),
            "Couldn’t read the update records",
            "Couldn’t read Verso’s update records. Try again in a minute.",
        ),
        (
            DownloadError::LowBattery(12),
            "The battery is low",
            "The battery is at 12%. Charge it to 20% or plug in a charger to update.",
        ),
        (
            DownloadError::NotEnoughSpace { needed: 2_000_000, free: 1_999_999 },
            "Not enough space",
            "The update needs 0.1 MB more space on the Kindle. Remove some books and try again.",
        ),
        (
            DownloadError::DiskFull,
            "Not enough space",
            "The Kindle’s storage filled up during the download. Remove some books and try again.",
        ),
        (DownloadError::UpToDate, "Already up to date", "Verso is already up to date."),
        (
            DownloadError::ReleaseChanged(v("0.5.0")),
            "A newer version came out",
            "Verso 0.5.0 came out in the meantime. Update again to get it.",
        ),
        (
            DownloadError::Module(ModuleRefusal::UpdateFirst),
            "Update Verso first",
            "This download needs the newest Verso. Update Verso, then try again.",
        ),
        (DownloadError::Module(ModuleRefusal::Installed), "Already installed", "This download is already installed."),
        (DownloadError::Module(ModuleRefusal::Unknown), "Not available", "This download isn’t offered any more."),
        (DownloadError::NotInstalled, "Already removed", "This download isn’t installed."),
        (
            DownloadError::Network(F::Timeout),
            "The download stopped",
            "The download was interrupted. Try again to continue it.",
        ),
        (
            DownloadError::Damaged("hash".into()),
            "The update failed verification",
            "The downloaded update was damaged, so nothing was changed. Try again later.",
        ),
        (
            DownloadError::Storage("io".into()),
            "Couldn’t save the update",
            "Couldn’t save the update on the Kindle’s storage.",
        ),
        (DownloadError::Cancelled, "Update cancelled", "Update cancelled."),
    ] {
        assert_eq!(
            (download_error_title(&error, en()), download_error_plain(&error, en())),
            (title.into(), plain.into())
        );
    }
    // What a check saved, under Updates.
    for (failure, plain) in [
        (CheckFailure::WifiOff, "Wi-Fi is off. Turn it on to check."),
        (CheckFailure::NotConnected, "Wi-Fi hasn’t connected to a network yet."),
        (CheckFailure::NoConnection, "Couldn’t connect to Wi-Fi. Check that a saved network is in range."),
        (CheckFailure::Timeout, "The update server took too long to answer."),
        (CheckFailure::Unreachable, "Couldn’t reach the update server. Is the network online?"),
        (CheckFailure::Tls, "Couldn’t connect securely. Check the Kindle’s date and time."),
        (CheckFailure::NotFound, "No release was found on the update server."),
        (CheckFailure::Status(503), "The update server had a problem (error 503)."),
        (CheckFailure::TooLarge, "The update server sent an unexpectedly large file."),
        (CheckFailure::Insecure, "The update address isn’t secure (HTTPS)."),
        (CheckFailure::Download, "Couldn’t download the release information."),
        (CheckFailure::NoKeys, "This build has no release keys, so it can’t check."),
        (CheckFailure::NeedsNewer, "This release needs a newer Verso. Install it by hand."),
        (CheckFailure::Manifest, "The release information is damaged."),
        (CheckFailure::Unsigned, "The release isn’t signed by Verso, so it was ignored."),
        (CheckFailure::Stale, "The server offered an older release than before, so it was ignored."),
        (CheckFailure::Unread, "Couldn’t read Verso’s update records. Try again in a minute."),
        (CheckFailure::Unknown, "The last check failed."),
    ] {
        assert_eq!(check_failure(failure, en()), plain, "{failure:?}");
    }
    for (reason, text) in [
        (Reason::Requested, None),
        (Reason::Exit(3), Some("It stopped with error 3 while starting.")),
        (Reason::Signal(6), Some("It stopped on an internal error while starting.")),
        (Reason::Signal(11), Some("It crashed while starting (signal 11).")),
        (Reason::Hang, Some("It didn’t open within two minutes.")),
        (Reason::Interrupted, Some("It was interrupted twice while starting, for example by a restart.")),
        (Reason::Install, Some("Its files couldn’t be put in place.")),
        (Reason::Other("odd".into()), Some("The launcher gave the reason “odd”.")),
    ] {
        assert_eq!(rollback_reason(&reason, en()).as_deref(), text);
    }
}

#[test]
fn online_errors_name_the_service() {
    use FetchError as F;
    for (error, title, plain) in [
        (OnlineError::WifiOff, "Wi-Fi is off", "Turn it on from the top drawer or Kindle settings, then retry."),
        (OnlineError::Connecting, "Wi-Fi is still connecting", "Try again in a moment."),
        (OnlineError::NoConnection, "Couldn’t connect to Wi-Fi", "Check that a saved network is in range, then retry."),
        (
            OnlineError::Fetch(F::Tls("expired".into())),
            "Couldn’t make a secure connection",
            "Check that the Kindle’s date and time are right, then retry.",
        ),
        (OnlineError::Fetch(F::Timeout), "Wikipedia took too long to answer", "The connection may be slow."),
        (
            OnlineError::Fetch(F::Unreachable("dns".into())),
            "Couldn’t reach Wikipedia",
            "This network may have no internet access.",
        ),
        (
            OnlineError::Fetch(F::Status(429)),
            "Wikipedia is busy",
            "Too many requests from this network. Wait a minute, then retry.",
        ),
        (OnlineError::Fetch(F::Status(503)), "Wikipedia had a problem", "It answered with error 503. Try again later."),
        (OnlineError::Fetch(F::TooLarge(1)), "Wikipedia had a problem", "The answer is too large to show."),
        (OnlineError::Refused("bad".into()), "Wikipedia had a problem", "It answered “bad”. Try again later."),
        (OnlineError::Unreadable, "Wikipedia had a problem", "The answer couldn’t be read."),
        (
            OnlineError::Unauthorized,
            "Wikipedia rejected the API key",
            "Check your DeepL API key in Settings → Dictionaries & translation → Translate, or paste it in Wi-Fi transfer.",
        ),
        (
            OnlineError::QuotaExceeded,
            "Wikipedia quota exceeded",
            "You’ve reached your monthly character limit. Switch to Google in Settings, or try again later.",
        ),
        (OnlineError::NoArticle, "No article found", "It may have been moved or deleted."),
        (OnlineError::QueryTooLong, "Too long to look up", "Look up a few words at a time."),
        (OnlineError::TextTooLong, "Too long to translate", "Select up to 4,000 characters at a time."),
        (OnlineError::SameLanguage, "Both languages are the same", "Choose another language."),
    ] {
        assert_eq!(online_error_title(&error, "Wikipedia", en()), title, "{error:?}");
        assert_eq!(online_error_plain(&error, en()), plain, "{error:?}");
    }
}

#[test]
fn book_details_show_the_detected_and_tagged_language() {
    let german = DetectedLanguage { code: "de".into(), reliable: true, version: DETECTOR_VERSION };
    let unsure = DetectedLanguage { reliable: false, ..german.clone() };
    for (tag, detected, expected) in [
        ("en", Some(&german), "German (detected; tagged English)"),
        ("", Some(&german), "German (detected)"),
        ("de-DE", Some(&german), "German"),
        ("en", Some(&unsure), "English"),
        ("x-klingon", Some(&german), "German (detected; tagged x-klingon)"),
        ("x-klingon", None, "x-klingon"),
        ("", None, "Unknown"),
    ] {
        assert_eq!(language_describe(tag, detected, en()), expected, "{tag} {detected:?}");
    }
    assert_eq!(language_describe("en", Some(&german), ru()), "немецкий (определён; в тегах: английский)");
}

#[test]
fn language_names_read_inside_a_sentence_and_labels_start_with_a_capital() {
    // en.ftl names every language as the table does, so English is unchanged.
    for (code, name) in verso_core::dictionary::languages::all_languages() {
        assert_eq!(language_name(code, en()), name, "{code}");
    }
    assert_eq!((language_name("de", ru()), language_label("de", ru())), ("немецкий".into(), "Немецкий".into()));
    assert_eq!(language_label("x-klingon", ru()), "x-klingon", "an unknown code stays itself");
}

#[test]
fn series_label_isolates_rtl_series() {
    let m = |series: &str, index: &str| Metadata {
        series: series.into(),
        series_index: index.into(),
        ..Default::default()
    };
    for (meta, expected) in [
        (m("Mistborn", "3"), Some("Mistborn · Book 3")),
        (m("Mistborn", "3.0"), Some("Mistborn · Book 3")),
        (m("The Bound and the Broken", "1.5"), Some("The Bound and the Broken · Book 1.5")),
        (m("Harbour Lights", "3"), Some("Harbour Lights · Book 3")),
        (m("Dune", ""), Some("Dune")),
        (m("الثلاثية", ""), Some("الثلاثية")),
        (m("الثلاثية", "1"), Some("\u{2068}الثلاثية\u{2069} · Book 1")),
        (m("", "1"), None),
    ] {
        assert_eq!(series_label(&meta, en()).as_deref(), expected);
    }
}

#[test]
fn every_page_bar_item_and_sort_has_its_own_name() {
    let labels: std::collections::HashSet<_> = BarItem::ALL.iter().map(|&i| bar_item_label(i, en())).collect();
    assert_eq!(labels.len(), BarItem::ALL.len());
    for (sort, label) in [
        (Sort::Title, "Title"),
        (Sort::Author, "Author"),
        (Sort::Series, "Series"),
        (Sort::RecentlyRead, "Recently read"),
        (Sort::RecentlyAdded, "Recently added"),
    ] {
        assert_eq!(sort_label(sort, en()), label);
    }
}

#[test]
fn a_failed_switch_names_the_switch() {
    for (error, text) in [
        (NetError::WifiOff, "Couldn't turn Wi-Fi off"),
        (NetError::WifiOn, "Couldn't turn Wi-Fi on"),
        (NetError::BluetoothSwitch, "Couldn't switch Bluetooth"),
        (NetError::BluetoothOn, "Couldn't turn Bluetooth on"),
        (NetError::BluetoothOff, "Couldn't turn Bluetooth off"),
        (NetError::WifiOrSsh, "Couldn't switch Wi-Fi or SSH"),
        (NetError::SshStopWifiLeftOn, "Couldn't stop SSH. Wi-Fi left on."),
        (NetError::SshStart, "Couldn't start SSH"),
        (NetError::SshStop, "Couldn't stop SSH"),
    ] {
        assert_eq!(net_error(error, en()), text);
    }
}

#[test]
fn every_changed_error_type_words_every_variant_as_before() {
    use std::path::PathBuf;
    use verso_core::dictionary::downloads::{InstallError, NetworkError as DictNetwork};
    use verso_core::dictionary::sets::EditError;
    use verso_core::dictionary::worker::{ChangeError, DeleteError, FlushError, PrefsError, Warning};
    use verso_core::library::format::BookFormat;
    use verso_core::library::intake;
    use verso_core::net::FetchError as F;
    use verso_core::opds::downloads::{DownloadError as CatalogError, NetworkError as CatalogNetwork};

    let en = en();
    let folders = PathBuf::from("/mnt/us/ext");
    for (warning, expected) in [
        (
            Warning::FolderSettings("bad settings".into()),
            "Dictionary folder settings couldn't be read, so only Verso's folder is searched. bad settings",
        ),
        (Warning::FolderAbsent(folders.clone()), "/mnt/us/ext is not available."),
        (Warning::FolderLimit(folders), "/mnt/us/ext has too many files; some dictionaries may be missing."),
        (
            Warning::SetsNotAdded(PrefsError::TooBig),
            "New dictionaries couldn't be added to sets. Dictionary preferences exceed the 1 MiB limit. Remove unused sets or forget missing dictionaries first.",
        ),
        (
            Warning::SetsNotAdded(PrefsError::Other("detail".into())),
            "New dictionaries couldn't be added to sets. detail",
        ),
        (
            Warning::PrefsUnreadable("bad prefs".into()),
            "Dictionary preferences couldn't be read, so every dictionary is on, in the order found. Changing a dictionary replaces the saved preferences. bad prefs",
        ),
        (Warning::Plain("plain detail".into()), "plain detail"),
    ] {
        assert_eq!(dictionary_warning_text(&warning, en), expected, "{warning:?}");
    }
    for (error, expected) in [
        (
            PrefsError::TooBig,
            "Dictionary preferences exceed the 1 MiB limit. Remove unused sets or forget missing dictionaries first.",
        ),
        (PrefsError::Other("detail".into()), "detail"),
    ] {
        assert_eq!(dictionary_prefs_error_text(&error, en), expected, "{error:?}");
    }
    for (error, expected) in [
        (DeleteError::NotFound, "This dictionary is no longer installed."),
        (DeleteError::NotNative, "Only a dictionary in Verso's folder can be deleted here."),
        (DeleteError::Unreadable, "Couldn't delete the dictionary. The installed dictionaries couldn't be read."),
        (DeleteError::Stopped, "The dictionary service stopped. Try again."),
        (DeleteError::Failed("tech detail".into()), "Couldn't delete the dictionary. tech detail"),
    ] {
        assert_eq!(dictionary_delete_error_text(&error, en), expected, "{error:?}");
    }
    for (error, expected) in [
        (EditError::InvalidLanguageTag, "Invalid language tag"),
        (EditError::SetIdTakenOrEmpty, "Set ID already exists or is empty"),
        (EditError::EmptySetName, "Set name is empty"),
        (EditError::DeleteDefault, "Default cannot be deleted"),
        (EditError::UnknownSet, "Unknown dictionary set"),
        (EditError::DefaultHasLanguages, "Default has no languages"),
        (EditError::UnknownDictionary, "Unknown dictionary"),
    ] {
        assert_eq!(dictionary_edit_error_text(error), expected, "{error:?}");
    }
    for (error, expected) in [
        (ChangeError::ForgetPresent, "Only a missing dictionary can be forgotten. Rescan first."),
        (
            ChangeError::Reread,
            "Dictionary preferences could be read again, so nothing was changed. Make the change again.",
        ),
        (
            ChangeError::Save(PrefsError::TooBig),
            "Dictionary preferences exceed the 1 MiB limit. Remove unused sets or forget missing dictionaries first.",
        ),
        (ChangeError::Save(PrefsError::Other("detail".into())), "detail"),
        (ChangeError::Edit(EditError::UnknownDictionary), "Unknown dictionary"),
        (ChangeError::Delete(DeleteError::NotFound), "This dictionary is no longer installed."),
    ] {
        assert_eq!(dictionary_change_error_text(&error, en), expected, "{error:?}");
    }
    for (error, expected) in [
        (
            FlushError::Reread,
            "Couldn't save dictionary preferences: Dictionary preferences could be read again, so nothing was changed. Make the change again.",
        ),
        (
            FlushError::Save(PrefsError::TooBig),
            "Couldn't save dictionary preferences: Dictionary preferences exceed the 1 MiB limit. Remove unused sets or forget missing dictionaries first.",
        ),
        (FlushError::Save(PrefsError::Other("detail".into())), "Couldn't save dictionary preferences: detail"),
        (FlushError::Stopped, "dictionary worker stopped before saving"),
    ] {
        assert_eq!(dictionary_flush_error(&error, en), expected, "{error:?}");
    }
    let v = |s: &str| s.parse::<verso_update::Version>().unwrap();
    for (error, expected) in [
        (
            InstallError::Network(DictNetwork::Unreached(verso_core::network::Unreached::Off)),
            "Wi-Fi is off. Turn it on to check.",
        ),
        (
            InstallError::Network(DictNetwork::Unreached(verso_core::network::Unreached::Connecting)),
            "Wi-Fi hasn’t connected to a network yet.",
        ),
        (
            InstallError::Network(DictNetwork::Unreached(verso_core::network::Unreached::NoConnection)),
            "Couldn’t connect to Wi-Fi. Check that a saved network is in range.",
        ),
        (
            InstallError::Network(DictNetwork::Unreached(verso_core::network::Unreached::Cancelled)),
            "Couldn’t connect to Wi-Fi. Check that a saved network is in range.",
        ),
        (
            InstallError::Network(DictNetwork::Fetch(F::Timeout)),
            "Couldn’t reach the dictionary server. Is the network online?",
        ),
        (
            InstallError::Network(DictNetwork::Fetch(F::Unreachable("x".into()))),
            "Couldn’t reach the dictionary server. Is the network online?",
        ),
        (InstallError::Network(DictNetwork::Fetch(F::Status(404))), "The dictionary list wasn’t found on the server."),
        (InstallError::Network(DictNetwork::Fetch(F::Status(503))), "The dictionary server had a problem (error 503)."),
        (
            InstallError::Network(DictNetwork::Fetch(F::TooLarge(1))),
            "The update server sent an unexpectedly large file.",
        ),
        (
            InstallError::Network(DictNetwork::Fetch(F::Insecure("http://x".into()))),
            "The update address isn’t secure (HTTPS).",
        ),
        (InstallError::Network(DictNetwork::Fetch(F::Other("x".into()))), "Couldn’t download the release information."),
        (
            InstallError::Network(DictNetwork::Release(verso_update::Error::UnsupportedFormat(99))),
            "The dictionary list needs a newer Verso.",
        ),
        (
            InstallError::Network(DictNetwork::Release(verso_update::Error::Catalog("x".into()))),
            "The dictionary list is damaged.",
        ),
        (
            InstallError::Network(DictNetwork::Release(verso_update::Error::BadSignature)),
            "The dictionary list isn’t signed by Verso, so it was ignored.",
        ),
        (
            InstallError::Stale("2026-12-01".into(), "2026-12-02".into()),
            "The server sent an older dictionary list, so it was ignored.",
        ),
        (InstallError::NotOffered, "This dictionary is no longer offered."),
        (InstallError::UpdateVerso(v("1.2.3")), "This dictionary needs Verso 1.2.3 or newer."),
        (InstallError::LowBattery(19), "The battery is at 19%. Charge to 20% or connect a charger."),
        (
            InstallError::NotEnoughSpace { needed: 600_000_000, free: 200_000_000 },
            "This needs 600.0 MB free, and 200.0 MB is free. Remove some books or dictionaries first.",
        ),
        (InstallError::DiskFull, "The storage filled up. Free some space and try again."),
        (InstallError::Download(F::Timeout), "The download stopped. Try again to continue where it left off."),
        (InstallError::Damaged("why".into()), "The download was damaged, so nothing was installed. Try again."),
        (InstallError::Storage("why".into()), "Couldn’t save the dictionary: why"),
        (InstallError::NotInstalled, "This dictionary isn’t installed."),
        (InstallError::Cancelled, "Cancelled."),
    ] {
        assert_eq!(install_error_plain(&error, en), expected, "{error:?}");
    }
    let device = crate::platform::device_name();
    assert_eq!(
        install_error_plain(&InstallError::Network(DictNetwork::Fetch(F::Tls("expired".into()))), en),
        format!("Couldn’t connect securely. Check the {device}’s date and time.")
    );
    for (error, expected) in [
        (
            CatalogError::Network(CatalogNetwork::Unreached(verso_core::network::Unreached::Off)),
            "Turn Wi-Fi on to download this book",
        ),
        (
            CatalogError::Network(CatalogNetwork::Unreached(verso_core::network::Unreached::Connecting)),
            "Connecting to Wi-Fi…",
        ),
        (
            CatalogError::Network(CatalogNetwork::Unreached(verso_core::network::Unreached::NoConnection)),
            "Couldn't connect to Wi-Fi",
        ),
        (
            CatalogError::Network(CatalogNetwork::Unreached(verso_core::network::Unreached::Cancelled)),
            "Couldn't connect to Wi-Fi",
        ),
        (CatalogError::Network(CatalogNetwork::Fetch(F::Timeout)), "The catalogue took too long to answer"),
        (CatalogError::Network(CatalogNetwork::Fetch(F::Unreachable("x".into()))), "Couldn't reach the catalogue"),
        (CatalogError::Network(CatalogNetwork::Fetch(F::Tls("x".into()))), "Couldn't reach the catalogue"),
        (CatalogError::Network(CatalogNetwork::Fetch(F::Status(429))), "The catalogue is busy. Try again later"),
        (CatalogError::Network(CatalogNetwork::Fetch(F::Status(503))), "The server answered 503"),
        (CatalogError::Network(CatalogNetwork::Fetch(F::TooLarge(1))), "This book is too large to download"),
        (CatalogError::Network(CatalogNetwork::Fetch(F::Insecure("http://x".into()))), "Couldn't reach the catalogue"),
        (CatalogError::Network(CatalogNetwork::Fetch(F::Other("x".into()))), "Couldn't reach the catalogue"),
        (CatalogError::Login, "Wrong username or password"),
        (CatalogError::Forbidden, "The server refused this download"),
        (CatalogError::NotFound, "This book is no longer at the catalogue"),
        (CatalogError::Status(418), "The server answered 418"),
        (CatalogError::TooLarge, "This book is too large to download"),
        (CatalogError::Invalid(intake::Refusal::Name(intake::NameProblem::Invalid)), "Invalid file name."),
        (
            CatalogError::Invalid(intake::Refusal::Invalid(intake::InvalidFormat::Epub)),
            "This file isn't a valid EPUB. Use the Files tab for other files.",
        ),
        (
            CatalogError::Invalid(intake::Refusal::Metadata {
                format: BookFormat::Markdown,
                detail: "inner bad".into(),
            }),
            "Not a valid Markdown file: inner bad",
        ),
        (CatalogError::Io("disk".into()), "Couldn't save the book"),
        (CatalogError::LiveDataEdited, "Live data changed. Try downloading again"),
        (
            CatalogError::HiddenText(intake::HiddenText::Off),
            "Text files are hidden. Change this in Settings → Library → Text files.",
        ),
        (
            CatalogError::HiddenText(intake::HiddenText::Name),
            "Text files named README, LICENSE and similar are always hidden.",
        ),
        (
            CatalogError::HiddenText(intake::HiddenText::UnderMinimum { min_kb: 50 }),
            "Text files under 50 KB are hidden. Change this in Settings → Library → Text files.",
        ),
        (CatalogError::UnsupportedFormat, "Verso can't read this format"),
        (CatalogError::UnknownCatalog, "This catalogue is no longer saved"),
        (CatalogError::Cancelled, "Cancel"),
    ] {
        assert_eq!(catalog_download_error_line(&error, en), expected, "{error:?}");
    }
    assert_eq!(catalog_download_error_line(&CatalogError::SpaceFull, en), format!("Not enough space on the {device}"));
    for (error, expected) in [
        (intake::Error::DestinationMissing, "no destination folder"),
        (intake::Error::DestinationOutside, "destination outside the library"),
        (intake::Error::DestinationHidden, "destination hidden or a sidecar folder"),
        (intake::Error::DestinationNotFolder, "destination is not a folder"),
        (intake::Error::DestinationNotFound, "destination folder does not exist"),
        (intake::Error::DestinationUnreadable, "destination folder could not be opened"),
        (intake::Error::DestinationAlias, "destination not spelled as listed"),
        (intake::Error::Name(intake::NameProblem::Invalid), "Invalid file name."),
        (
            intake::Error::Name(intake::NameProblem::UnsupportedFormat),
            "Only EPUB, PDF, FB2, comic (CBZ, CBT), Markdown and text (TXT) books can be added here. Use the Files tab for other files.",
        ),
        (intake::Error::Name(intake::NameProblem::TooLong), "That file name is too long."),
        (intake::Error::SpaceFull, "not enough free space"),
        (intake::Error::SpaceUnreadable(std::io::Error::other("disk oops")), "could not check free space: disk oops"),
        (
            intake::Error::Invalid(intake::InvalidFormat::Epub),
            "This file isn't a valid EPUB. Use the Files tab for other files.",
        ),
        (
            intake::Error::Invalid(intake::InvalidFormat::Pdf),
            "This file isn't a valid PDF. Use the Files tab for other files.",
        ),
        (
            intake::Error::Invalid(intake::InvalidFormat::Comic),
            "This file isn't a valid comic. Use the Files tab for other files.",
        ),
        (
            intake::Error::Invalid(intake::InvalidFormat::Fb2),
            "This file isn't a valid FB2 book. Use the Files tab for other files.",
        ),
        (
            intake::Error::Invalid(intake::InvalidFormat::NotText),
            "This file isn't a text file. Use the Files tab for other files.",
        ),
        (
            intake::Error::Invalid(intake::InvalidFormat::NotMarkdown),
            "This file isn't valid UTF-8 Markdown. Use the Files tab for other files.",
        ),
        (
            intake::Error::Metadata { format: BookFormat::Epub, detail: "inner bad".into() },
            "Not a valid EPUB: inner bad",
        ),
        (intake::Error::Metadata { format: BookFormat::Pdf, detail: "inner bad".into() }, "Not a valid PDF: inner bad"),
        (
            intake::Error::Metadata { format: BookFormat::Comic, detail: "inner bad".into() },
            "Not a valid comic: inner bad",
        ),
        (
            intake::Error::Metadata { format: BookFormat::Fb2, detail: "inner bad".into() },
            "Not a valid FB2 book: inner bad",
        ),
        (
            intake::Error::Metadata { format: BookFormat::Text, detail: "inner bad".into() },
            "Not a valid text file: inner bad",
        ),
        (
            intake::Error::Metadata { format: BookFormat::Markdown, detail: "inner bad".into() },
            "Not a valid Markdown file: inner bad",
        ),
        (intake::Error::TooLarge(intake::SizeLimit::Markdown), "Markdown files can be at most 16 MB."),
        (intake::Error::TooLarge(intake::SizeLimit::Fb2OrText), "FB2 and text files can be at most 256 MB."),
        (
            intake::Error::HiddenText(intake::HiddenText::Off),
            "Text files are hidden. Change this in Settings → Library → Text files.",
        ),
        (
            intake::Error::HiddenText(intake::HiddenText::Name),
            "Text files named README, LICENSE and similar are always hidden.",
        ),
        (
            intake::Error::HiddenText(intake::HiddenText::UnderMinimum { min_kb: 50 }),
            "Text files under 50 KB are hidden. Change this in Settings → Library → Text files.",
        ),
        (
            intake::Error::Io { context: intake::IoContext::SavedBook, error: std::io::Error::other("io oops") },
            "Couldn't read the saved book.: io oops",
        ),
        (intake::Error::WorkerStopped, "the library worker stopped"),
    ] {
        assert_eq!(intake_error_plain(&error), expected, "{error:?}");
    }
}

#[test]
fn dictionary_warnings_follow_the_interface_language() {
    let warning = verso_core::dictionary::worker::Warning::FolderAbsent("/mnt/us/ext".into());
    let english = dictionary_warning_text(&warning, en());
    let russian = dictionary_warning_text(&warning, ru());
    assert!(russian.contains("/mnt/us/ext"));
    assert_ne!(russian, english);
}

#[test]
fn formats_the_twelve_hour_clock() {
    let at = |hour, minute| LocalTime { hour, minute };
    assert_eq!(clock_h12(at(14, 41), en()), "2:41 PM");
    assert_eq!(clock_h12(at(0, 5), en()), "12:05 AM");
    assert_eq!(clock_h12(at(12, 0), en()), "12:00 PM");
    assert_eq!(clock_h12(at(11, 59), en()), "11:59 AM");
    assert_eq!(clock_h12(at(23, 9), en()), "11:09 PM");
}
