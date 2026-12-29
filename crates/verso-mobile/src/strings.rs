//! Phone interface strings: this crate's `locales/<code>.ftl` files embedded
//! in the shared core i18n machinery and served by [`Strings`].

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use fluent_bundle::FluentValue;
use verso_core::i18n::{L10n, Part, RawLocales, Registry};

/// Saved language choice meaning the phone's languages decide.
pub(crate) const FOLLOW_PHONE: &str = "phone";

const RAW_LOCALES: RawLocales = include!(concat!(env!("OUT_DIR"), "/locales.rs"));

static REGISTRY: Registry = Registry::new(RAW_LOCALES);

pub(crate) fn locale(code: &str) -> L10n {
    REGISTRY.locale(code)
}

pub(crate) fn normalize_code(code: &str) -> &'static str {
    REGISTRY.normalize_code(code)
}

pub(crate) fn locales() -> &'static [L10n] {
    static HANDLES: OnceLock<Vec<L10n>> = OnceLock::new();
    HANDLES.get_or_init(|| REGISTRY.locales().to_vec()).as_slice()
}

/// One language the app has interface messages for.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LocaleInfo {
    pub code: String,
    pub name: String,
}

/// What a saved language choice resolves to in this build.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LanguageResolution {
    /// The supported locale code the interface uses.
    pub code: String,
    /// That locale's own name, such as "English" or "Español".
    pub name: String,
    /// False when the choice wasn't translated and English was used instead.
    pub matched: bool,
}

/// Every language compiled into the app, English first.
#[uniffi::export]
pub fn supported_locales() -> Vec<LocaleInfo> {
    locales().iter().map(|l10n| LocaleInfo { code: l10n.code().to_owned(), name: l10n.name().to_owned() }).collect()
}

/// Resolves an explicit language code or `phone` against the phone's languages
/// in order, falling back to English.
#[uniffi::export]
pub fn resolve_language(choice: String, phone_locales: Vec<String>) -> LanguageResolution {
    resolve_in(&REGISTRY, &choice, &phone_locales)
}

fn resolve_in(registry: &'static Registry, choice: &str, phone_locales: &[String]) -> LanguageResolution {
    let text =
        |l10n: L10n| LanguageResolution { code: l10n.code().to_owned(), name: l10n.name().to_owned(), matched: true };
    let english = || {
        let l10n = registry.english();
        LanguageResolution { code: l10n.code().to_owned(), name: l10n.name().to_owned(), matched: false }
    };
    let trimmed = choice.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(FOLLOW_PHONE) {
        for tag in phone_locales {
            if let Some(l10n) = registry.find(tag) {
                return text(l10n);
            }
        }
        return english();
    }
    registry.find(trimmed).map(text).unwrap_or_else(english)
}

/// One piece of a message Kotlin fills itself.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MessagePart {
    Text { text: String },
    Argument { name: String },
}

/// The interface messages in one language, backed by Fluent.
#[derive(uniffi::Object)]
pub struct Strings {
    l10n: L10n,
}

#[uniffi::export]
impl Strings {
    #[uniffi::constructor]
    pub fn new(language: String) -> Arc<Self> {
        Arc::new(Self { l10n: locale(&language) })
    }

    /// The resolved language code (`"en"` for an unknown language).
    pub fn code(&self) -> String {
        self.l10n.code().to_owned()
    }

    /// The language's own name, as its `locale-name` message gives it.
    pub fn name(&self) -> String {
        self.l10n.name().to_owned()
    }

    /// Formats a message with no arguments, falling back to English.
    pub fn t(&self, id: String) -> String {
        self.l10n.t(&id).into_owned()
    }

    /// Formats a message with arguments, falling back to English.
    pub fn fmt(&self, id: String, args: HashMap<String, String>) -> String {
        let pairs: Vec<(&str, FluentValue<'_>)> =
            args.iter().map(|(key, value)| (key.as_str(), value.as_str().into())).collect();
        self.l10n.fmt(&id, &pairs)
    }

    /// The message's pieces, or None when it needs more than filling in, such
    /// as a plural or another message; then ask [`Strings::fmt`].
    pub fn template(&self, id: String) -> Option<Vec<MessagePart>> {
        let parts = self.l10n.template(&id)?;
        Some(
            parts
                .into_iter()
                .map(|part| match part {
                    Part::Text(text) => MessagePart::Text { text },
                    Part::Argument(name) => MessagePart::Argument { name },
                })
                .collect(),
        )
    }

    /// Formats a plural message with `count`.
    pub fn count(&self, id: String, count: u64) -> String {
        self.l10n.count(&id, count as usize)
    }

    /// Every language compiled into the app, English first.
    pub fn locales(&self) -> Vec<LocaleInfo> {
        supported_locales()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_resolve_locales_and_fall_back_to_english() {
        let english = Strings::new("en".into());
        assert_eq!(english.code(), "en");
        assert_eq!(english.name(), "English");
        assert_eq!(english.t("locale-name".into()), "English");
        assert_eq!(english.count("locale-name".into(), 2), "English");
        assert_eq!(english.fmt("locale-name".into(), HashMap::new()), "English");
        let unknown = Strings::new("xx-YY".into());
        assert_eq!(unknown.code(), "en");
        assert_eq!(unknown.name(), "English");
        assert_eq!(
            english.locales().first(),
            Some(&LocaleInfo { code: "en".into(), name: "English".into() }),
            "English is always the first supported locale"
        );
        let unsupported = resolve_language("xx-YY".into(), Vec::new());
        assert_eq!(unsupported, LanguageResolution { code: "en".into(), name: "English".into(), matched: false });
    }

    const FIXTURE_RAW: RawLocales = &[
        ("en", "English", include_str!("../locales/en.ftl")),
        ("es", "Español", include_str!("../tests/fixtures/es.ftl")),
    ];
    static FIXTURE_REGISTRY: Registry = Registry::new(FIXTURE_RAW);

    #[test]
    fn fixture_spanish_messages_and_missing_message_fallback() {
        let spanish = FIXTURE_REGISTRY.locale("es");
        assert_eq!(spanish.code(), "es");
        assert_eq!(spanish.name(), "Español");
        assert_eq!(spanish.t("nav-home"), "Inicio");
        assert_eq!(spanish.t("settings-mode-light"), "Claro");
        assert_eq!(spanish.count("stats-days", 1), "1 día");
        assert_eq!(spanish.count("stats-days", 2), "2 días");
        // Messages the fixture doesn't translate show English.
        let english = REGISTRY.english();
        assert_eq!(spanish.t("settings-license-agpl"), english.t("settings-license-agpl"));
        assert_eq!(
            spanish.t("settings-license-agpl"),
            "Verso is free software under the GNU Affero General Public License 3.0 or later."
        );
    }

    #[test]
    fn every_template_filled_matches_fmt_in_every_locale() {
        // Text that would show any second look at an argument, or any added mark.
        const VALUES: [&str; 3] = ["", " { $x } \u{2068}אב\u{2069}\nsecond ", "1234567.50"];
        let ids = english_message_ids();
        for l10n in REGISTRY.locales().iter().chain(FIXTURE_REGISTRY.locales()) {
            let strings = Strings { l10n: *l10n };
            let mut filled = 0;
            for &id in &ids {
                let Some(parts) = strings.template(id.to_owned()) else { continue };
                filled += 1;
                for first in 0..VALUES.len() {
                    let mut args = HashMap::new();
                    for part in &parts {
                        if let MessagePart::Argument { name } = part {
                            let value = VALUES[(first + args.len()) % VALUES.len()];
                            args.entry(name.clone()).or_insert_with(|| value.to_owned());
                        }
                    }
                    // Kotlin passes what the caller gave, so extra arguments too.
                    args.insert("unused".into(), "x".into());
                    let joined: String = parts
                        .iter()
                        .map(|part| match part {
                            MessagePart::Text { text } => text.as_str(),
                            MessagePart::Argument { name } => args[name].as_str(),
                        })
                        .collect();
                    assert_eq!(joined, strings.fmt(id.to_owned(), args.clone()), "{}: {id}", l10n.code());
                }
            }
            assert!(filled > ids.len() / 2, "{}: only {filled} templates", l10n.code());
        }
    }

    #[test]
    fn language_choice_prefers_explicit_then_phone_order_then_english() {
        let resolve = |choice: &str, phone: &[&str]| {
            let phone: Vec<String> = phone.iter().map(|tag| (*tag).to_owned()).collect();
            resolve_in(&FIXTURE_REGISTRY, choice, &phone)
        };
        assert_eq!(resolve("es", &[]).code, "es");
        assert!(resolve("es-MX", &[]).matched, "a regional tag matches its base language");
        assert!(!resolve("", &[]).matched);
        assert_eq!(resolve("phone", &["de", "es"]).code, "es");
        assert_eq!(resolve("phone", &["de", "es"]).name, "Español");
        assert_eq!(resolve("phone", &["de"]).code, "en");
        assert!(!resolve("phone", &["de"]).matched);
        assert_eq!(resolve("phone", &[]).code, "en");
        assert_eq!(resolve("fr", &["es"]).code, "en", "an unsupported explicit choice doesn't fall through to phone");
        assert!(!resolve("fr", &["es"]).matched);
        assert!(resolve("en", &[]).matched);
    }

    #[test]
    fn books_found_reads_right_for_none_one_and_many() {
        let en = Strings::new("en".into());
        for (count, scanning, done) in [
            (0, "No books found yet", "No books found"),
            (1, "1 book found so far", "1 book found"),
            (12, "12 books found so far", "12 books found"),
        ] {
            assert_eq!(en.count("first-launch-books".into(), count), scanning);
            assert_eq!(en.count("first-launch-books-done".into(), count), done);
        }
    }

    #[test]
    fn import_messages_name_the_size_limits_and_plurals() {
        let en = Strings::new("en".into());
        let limit =
            |value: &str| en.fmt("import-error-too-large".into(), HashMap::from([("limit".into(), value.into())]));
        assert!(limit("markdown").contains("16 MB"));
        assert!(limit("fb2-or-text").contains("256 MB"));
        assert!(limit("epub-or-audio").contains("16 GB"));
        assert!(limit("comic").contains("16 GB"));
        assert!(limit("book").contains("2 GB"));
        assert_eq!(en.count("import-summary-imported".into(), 1), "1 book was imported.");
        assert_eq!(en.count("import-summary-imported".into(), 2), "2 books were imported.");
        assert_eq!(en.count("import-summary-failed".into(), 2), "2 files couldn't be imported:");
        assert_eq!(en.count("import-summary-skipped".into(), 1), "1 file was skipped.");
        assert_eq!(en.count("import-summary-skipped".into(), 3), "3 files were skipped.");
        assert_eq!(
            en.fmt(
                "import-progress-count".into(),
                HashMap::from([("done".into(), "1".into()), ("total".into(), "3".into())])
            ),
            "1 of 3 files done"
        );
    }

    fn collect_kotlin_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_kotlin_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "kt") {
                out.push(path);
            }
        }
    }

    /// Literal message ids in `tr(...)`, `MessageSpec(...)` and the settings
    /// rows' `key(...)`, including the `if`/`when` forms that pick between literals.
    fn scan_message_ids(src: &str, out: &mut std::collections::BTreeSet<String>) {
        let bytes = src.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                continue;
            }
            if bytes[i] == b'"' {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' && bytes[i] != b'\n' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i = (i + 1).min(bytes.len());
                continue;
            }
            let matched = ["tr", "MessageSpec", "key"].into_iter().find(|name| {
                bytes[i..].starts_with(name.as_bytes())
                    && !(i > 0
                        && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_' || bytes[i - 1] == b'.'))
            });
            if let Some(name) = matched {
                let mut j = i + name.len();
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if bytes.get(j) == Some(&b'(') {
                    let mut depth = 1i32;
                    j += 1;
                    while j < bytes.len() && depth > 0 {
                        match bytes[j] {
                            b'"' => {
                                let start = j + 1;
                                let mut k = start;
                                while k < bytes.len() && bytes[k] != b'"' && bytes[k] != b'\n' {
                                    if bytes[k] == b'\\' {
                                        k += 1;
                                    }
                                    k += 1;
                                }
                                if bytes.get(k) == Some(&b'"') && k > start {
                                    let literal = &src[start..k];
                                    if !literal.contains('\\') {
                                        out.insert(literal.to_owned());
                                    }
                                }
                                j = (k + 1).min(bytes.len());
                            }
                            b'(' => {
                                depth += 1;
                                j += 1;
                            }
                            b')' => {
                                depth -= 1;
                                j += 1;
                            }
                            b',' if depth == 1 => break,
                            _ => j += 1,
                        }
                    }
                    i = j;
                    continue;
                }
            }
            i += 1;
        }
    }

    fn english_message_ids() -> std::collections::BTreeSet<&'static str> {
        include_str!("../locales/en.ftl")
            .lines()
            .filter(|line| !line.starts_with('#') && !line.as_bytes().first().is_some_and(u8::is_ascii_whitespace))
            .filter_map(|line| line.split_once('=').map(|(id, _)| id.trim()))
            .filter(|id| {
                !id.is_empty()
                    && !id.starts_with('-')
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            })
            .collect()
    }

    #[test]
    fn kotlin_message_ids_exist_in_english() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mobile/shared/src");
        assert!(root.is_dir(), "expected the Android shared sources at {}", root.display());
        let mut files = Vec::new();
        collect_kotlin_files(&root, &mut files);
        assert!(!files.is_empty(), "no Kotlin sources found under {}", root.display());
        let mut referenced = std::collections::BTreeSet::new();
        for path in &files {
            let content = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
            scan_message_ids(&content, &mut referenced);
            // Search-words ids are held as plain values, with no call around
            // them, and any page may name them.
            referenced.extend(content.split('"').filter(|text| text.contains("-words-")).map(str::to_owned));
        }
        assert!(!referenced.is_empty(), "expected literal message ids in mobile/shared/src");
        let en = english_message_ids();
        let missing: Vec<&str> = referenced.iter().map(String::as_str).filter(|id| !en.contains(id)).collect();
        assert!(missing.is_empty(), "locales/en.ftl is missing Kotlin message ids: {missing:?}");
    }
}
