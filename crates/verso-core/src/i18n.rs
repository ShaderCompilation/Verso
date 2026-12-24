//! Extensible interface localization backed by Fluent (`.ftl`) locale files.
//!
//! Each app keeps its own `locales/<code>.ftl` folder. Its `build.rs` embeds
//! the files through the shared helper in `verso-core/i18n_build.rs` and
//! builds a static [`Registry`] from the generated table; adding a language is
//! adding a `<code>.ftl` file with a `locale-name` message.
//!
//! A locale's `.ftl` parses into its bundle on first message lookup, so unused
//! languages cost nothing at startup. Bundles are immutable once parsed, and
//! [`L10n`] is a `Copy` handle passed explicitly through the view layer with
//! zero global mutable state.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, OnceLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast;
use fluent_syntax::unicode::unescape_unicode_to_string;
use unic_langid::LanguageIdentifier;

/// The language used when a requested locale isn't compiled in.
pub const DEFAULT_CODE: &str = "en";

/// The `(code, locale-name, .ftl source)` table an app's `build.rs` embeds,
/// English first and the rest in code order.
pub type RawLocales = &'static [(&'static str, &'static str, &'static str)];

pub struct LocaleData {
    code: &'static str,
    name: &'static str,
    src: &'static str,
    loaded: OnceLock<LoadedLocale>,
}

struct LoadedLocale {
    bundle: FluentBundle<Arc<FluentResource>>,
    resource: Arc<FluentResource>,
}

impl LocaleData {
    pub const fn new(code: &'static str, name: &'static str, src: &'static str) -> Self {
        Self { code, name, src, loaded: OnceLock::new() }
    }

    /// Parses the `.ftl` on first use. `build.rs` already rejected what would
    /// panic here.
    fn loaded(&self) -> &LoadedLocale {
        self.loaded.get_or_init(|| {
            let code = self.code;
            let langid: LanguageIdentifier =
                code.parse().unwrap_or_else(|e| panic!("invalid locale tag {code:?}: {e}"));
            let resource = Arc::new(
                FluentResource::try_new(self.src.to_owned())
                    .unwrap_or_else(|(_, errs)| panic!("failed to parse {code}.ftl: {errs:?}")),
            );
            let mut bundle = FluentBundle::new_concurrent(vec![langid]);
            // Verso runs its own explicit `verso_core::gfx::isolate_bidi` wrapping around
            // untrusted metadata so plain ASCII/LTR strings do not gain FSI/PDI bytes.
            bundle.set_use_isolating(false);
            bundle
                .add_resource(Arc::clone(&resource))
                .unwrap_or_else(|errs| panic!("duplicate entries in {code}.ftl: {errs:?}"));
            LoadedLocale { bundle, resource }
        })
    }
}

/// A piece of a message a caller can fill itself; see [`L10n::template`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Argument(String),
}

/// One app's compiled-in locales.
pub struct Registry {
    raw: RawLocales,
    entries: OnceLock<Vec<LocaleData>>,
    handles: OnceLock<Vec<L10n>>,
}

impl Registry {
    pub const fn new(raw: RawLocales) -> Self {
        Self { raw, entries: OnceLock::new(), handles: OnceLock::new() }
    }

    fn entries(&'static self) -> &'static [LocaleData] {
        self.entries
            .get_or_init(|| self.raw.iter().map(|&(code, name, src)| LocaleData::new(code, name, src)).collect())
    }

    fn english_data(&'static self) -> &'static LocaleData {
        let entries = self.entries();
        entries.iter().find(|data| data.code == DEFAULT_CODE).unwrap_or(&entries[0])
    }

    /// Every locale compiled into the app, English first and the remaining
    /// locales in code order.
    pub fn locales(&'static self) -> &'static [L10n] {
        self.handles.get_or_init(|| {
            let english = self.english_data();
            self.entries().iter().map(|data| L10n { data, english }).collect()
        })
    }

    pub fn english(&'static self) -> L10n {
        L10n { data: self.english_data(), english: self.english_data() }
    }

    /// Finds a compiled locale matching `code` (exact case-insensitive match
    /// or base language subtag), or None when it isn't translated here.
    pub fn find(&'static self, code: &str) -> Option<L10n> {
        let all = self.locales();
        let trimmed = code.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(&exact) = all.iter().find(|l| l.code().eq_ignore_ascii_case(trimmed)) {
            return Some(exact);
        }
        let base = trimmed.split(['-', '_']).next().unwrap_or(trimmed);
        all.iter().find(|l| l.code().eq_ignore_ascii_case(base)).copied()
    }

    /// Resolves `code` (exact case-insensitive match or base language subtag)
    /// to a loaded [`L10n`], falling back to English.
    pub fn locale(&'static self, code: &str) -> L10n {
        self.find(code).unwrap_or_else(|| self.english())
    }

    /// Normalizes a saved language code to a supported locale code or English.
    pub fn normalize_code(&'static self, code: &str) -> &'static str {
        self.locale(code).code()
    }
}

/// Immutable handle to a loaded Fluent locale bundle (`Copy`, thread-safe).
#[derive(Clone, Copy)]
pub struct L10n {
    data: &'static LocaleData,
    english: &'static LocaleData,
}

impl PartialEq for L10n {
    fn eq(&self, other: &Self) -> bool {
        self.data.code == other.data.code
    }
}

impl Eq for L10n {}

impl fmt::Debug for L10n {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("L10n").field(&self.data.code).finish()
    }
}

fn format_bundle<'b>(
    bundle: &'b FluentBundle<Arc<FluentResource>>,
    id: &str,
    args: Option<&FluentArgs<'_>>,
) -> Option<Cow<'b, str>> {
    let msg = bundle.get_message(id)?;
    let pattern = msg.value()?;
    let mut errors = Vec::new();
    let out = bundle.format_pattern(pattern, args, &mut errors);
    if !errors.is_empty() {
        log::warn!("i18n format error in {id:?}: {errors:?}");
        return None;
    }
    Some(out)
}

fn find_message<'a>(res: &'a FluentResource, id: &str) -> Option<&'a ast::Message<&'a str>> {
    res.entries().find_map(|entry| match entry {
        ast::Entry::Message(m) if m.id.name == id => Some(m),
        _ => None,
    })
}

fn collect_vars<'a>(pattern: &ast::Pattern<&'a str>, out: &mut HashSet<&'a str>) {
    for el in &pattern.elements {
        if let ast::PatternElement::Placeable { expression } = el {
            collect_expr_vars(expression, out);
        }
    }
}

fn collect_expr_vars<'a>(expr: &ast::Expression<&'a str>, out: &mut HashSet<&'a str>) {
    match expr {
        ast::Expression::Inline(ast::InlineExpression::VariableReference { id }) => {
            out.insert(id.name);
        }
        ast::Expression::Select { selector, variants } => {
            if let ast::InlineExpression::VariableReference { id } = selector {
                out.insert(id.name);
            }
            for v in variants {
                collect_vars(&v.value, out);
            }
        }
        ast::Expression::Inline(ast::InlineExpression::FunctionReference { arguments, .. }) => {
            for arg in &arguments.positional {
                if let ast::InlineExpression::VariableReference { id } = arg {
                    out.insert(id.name);
                }
            }
            for named in &arguments.named {
                if let ast::InlineExpression::VariableReference { id } = &named.value {
                    out.insert(id.name);
                }
            }
        }
        _ => {}
    }
}

fn placeholder_args<'a>(pattern: &ast::Pattern<&'a str>, device: &'a str) -> FluentArgs<'a> {
    let mut vars = HashSet::new();
    collect_vars(pattern, &mut vars);
    let mut args = FluentArgs::new();
    for var in vars {
        if var == "device" {
            args.set(var, device);
        } else {
            args.set(var, format!("{{{var}}}"));
        }
    }
    args
}

impl L10n {
    pub fn code(self) -> &'static str {
        self.data.code
    }

    pub fn name(self) -> &'static str {
        self.data.name
    }

    /// Formats a message with no arguments, borrowing `'static` text when literal
    /// and falling back to English when a key is absent or invalid in `self`.
    pub fn t(self, id: &str) -> Cow<'static, str> {
        self.t_in(L10n { data: self.english, english: self.english }, id)
    }

    fn t_in(self, en: Self, id: &str) -> Cow<'static, str> {
        if let Some(s) = format_bundle(&self.data.loaded().bundle, id, None) {
            return s;
        }
        if self.data.code != en.data.code
            && let Some(s) = format_bundle(&en.data.loaded().bundle, id, None)
        {
            return s;
        }
        log::warn!("missing i18n message {id:?}");
        Cow::Owned(id.to_owned())
    }

    /// A message with no arguments, or None when neither this language nor
    /// English has it. For ids built from data, where a miss is expected and
    /// the caller has its own fallback.
    pub fn get(self, id: &str) -> Option<Cow<'static, str>> {
        format_bundle(&self.data.loaded().bundle, id, None)
            .or_else(|| format_bundle(&self.english.loaded().bundle, id, None))
    }

    /// Formats a message with Fluent arguments, falling back to English when
    /// needed.
    pub fn fmt<'a>(self, id: &str, pairs: &[(&'a str, FluentValue<'a>)]) -> String {
        let mut args = FluentArgs::with_capacity(pairs.len());
        for (k, v) in pairs {
            args.set(*k, v.clone());
        }
        if let Some(s) = format_bundle(&self.data.loaded().bundle, id, Some(&args)) {
            return s.into_owned();
        }
        if self.data.code != self.english.code
            && let Some(s) = format_bundle(&self.english.loaded().bundle, id, Some(&args))
        {
            return s.into_owned();
        }
        log::warn!("missing i18n message {id:?}");
        id.to_owned()
    }

    /// The message as literal text and argument names, or None unless that is
    /// all it holds. Joined, with each argument's string in its place, they are
    /// what [`L10n::fmt`] returns for string arguments, as bundles add no
    /// isolation marks and have no transform. With an argument missing, ask
    /// `fmt` instead.
    pub fn template(self, id: &str) -> Option<Vec<Part>> {
        // The resolver gives up on a pattern with more.
        const MAX_PLACEABLES: usize = 100;
        let value = |data: &'static LocaleData| data.loaded().bundle.get_message(id).and_then(|m| m.value());
        let pattern = value(self.data).or_else(|| value(self.english))?;
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut placeables = 0;
        for element in &pattern.elements {
            match element {
                ast::PatternElement::TextElement { value } => text.push_str(value),
                ast::PatternElement::Placeable { expression } => {
                    placeables += 1;
                    match expression {
                        ast::Expression::Inline(ast::InlineExpression::StringLiteral { value }) => {
                            text.push_str(&unescape_unicode_to_string(value));
                        }
                        ast::Expression::Inline(ast::InlineExpression::VariableReference { id }) => {
                            if !text.is_empty() {
                                parts.push(Part::Text(std::mem::take(&mut text)));
                            }
                            parts.push(Part::Argument(id.name.to_owned()));
                        }
                        _ => return None,
                    }
                }
            }
        }
        if !text.is_empty() {
            parts.push(Part::Text(text));
        }
        (placeables <= MAX_PLACEABLES).then_some(parts)
    }

    /// Formats a message parameterized by `count` (used for pluralized labels).
    pub fn count(self, id: &str, count: usize) -> String {
        L10n::fmt(self, id, &[("count", count.into())])
    }

    /// Reads comma-separated search keywords for a locale message.
    pub fn keywords(self, id: &str) -> Vec<String> {
        L10n::t(self, id).split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect()
    }

    /// Exports every `web-*` message for `page.html`, expanding `$count` plural
    /// selectors into `{ one, few, many, other, ... }` variant templates driven
    /// by the active `.ftl` file.
    pub fn web_json(self, device: &str) -> String {
        let en = L10n { data: self.english, english: self.english };
        let (en_loaded, loaded) = (en.data.loaded(), self.data.loaded());
        let mut out = serde_json::Map::new();
        for entry in en_loaded.resource.entries() {
            let ast::Entry::Message(en_msg) = entry else { continue };
            let id = en_msg.id.name;
            if !id.starts_with("web-") {
                continue;
            }
            let (msg, bundle) = find_message(&loaded.resource, id)
                .filter(|m| m.value.is_some())
                .map_or((en_msg, &en_loaded.bundle), |m| (m, &loaded.bundle));
            let Some(pattern) = msg.value.as_ref() else { continue };
            if let [ast::PatternElement::Placeable { expression: ast::Expression::Select { variants, .. } }] =
                pattern.elements.as_slice()
            {
                let mut map = serde_json::Map::new();
                for variant in variants {
                    let args = placeholder_args(&variant.value, device);
                    let mut errs = Vec::new();
                    let text = bundle.format_pattern(&variant.value, Some(&args), &mut errs).into_owned();
                    let key = match &variant.key {
                        ast::VariantKey::Identifier { name } => name.to_string(),
                        ast::VariantKey::NumberLiteral { value } => format!("={value}"),
                    };
                    map.insert(key, serde_json::Value::String(text.clone()));
                    if variant.default {
                        map.entry("other".to_owned()).or_insert_with(|| serde_json::Value::String(text));
                    }
                }
                out.insert(id.to_owned(), serde_json::Value::Object(map));
            } else {
                let args = placeholder_args(pattern, device);
                let mut errs = Vec::new();
                let text = bundle.format_pattern(pattern, Some(&args), &mut errs).into_owned();
                out.insert(id.to_owned(), serde_json::Value::String(text));
            }
        }
        serde_json::to_string(&out).expect("serializing web i18n JSON")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_RAW: RawLocales = &[
        (
            "en",
            "English",
            "locale-name = English
hello = Hello
only-en = English only
",
        ),
        (
            "ru",
            "Русский",
            "locale-name = Русский
hello = Привет
",
        ),
    ];
    static TEST_REGISTRY: Registry = Registry::new(TEST_RAW);

    #[test]
    fn locales_parse_cleanly_and_expose_names() {
        let all = TEST_REGISTRY.locales();
        assert_eq!((all[0].code(), all[0].name()), ("en", "English"));
        assert_eq!(TEST_REGISTRY.locale("ru").code(), "ru");
        assert_eq!(TEST_REGISTRY.locale("xx").code(), "en");
        assert_eq!(TEST_REGISTRY.locale("ru-RU").code(), "ru");
        assert_eq!(TEST_REGISTRY.normalize_code("unknown"), "en");
        for &l in all {
            assert_eq!(l.name(), L10n::t(l, "locale-name"), "{}: generated name differs from the message", l.code());
        }
    }

    fn leaked(code: &'static str, name: &'static str, src: &'static str) -> &'static LocaleData {
        Box::leak(Box::new(LocaleData::new(code, name, src)))
    }

    /// Fresh entries, so tests sharing a registry can't interfere.
    #[test]
    fn locales_parse_only_on_message_lookup() {
        let en = leaked(
            "en",
            "English",
            "hello = Hello
only-en = English only
",
        );
        let fr = leaked(
            "fr",
            "Français",
            "hello = Bonjour
",
        );
        let xx = leaked(
            "xx",
            "Xx",
            "hello = Xx
",
        );
        let fr_l10n = L10n { data: fr, english: en };
        let xx_l10n = L10n { data: xx, english: en };
        let (code, name) = (fr_l10n.code(), fr_l10n.name());
        assert_eq!((code, name), ("fr", "Français"));
        assert!(en.loaded.get().is_none() && fr.loaded.get().is_none() && xx.loaded.get().is_none());
        assert_eq!(L10n::t(fr_l10n, "hello"), "Bonjour");
        assert!(fr.loaded.get().is_some() && en.loaded.get().is_none());
        // A message missing in `fr` falls back to English, which loads too.
        assert_eq!(L10n::t(fr_l10n, "only-en"), "English only");
        assert!(en.loaded.get().is_some());
        assert!(xx.loaded.get().is_none());
        assert_eq!(L10n::t(xx_l10n, "only-en"), "English only");
    }

    #[test]
    fn parallel_locales_never_interfere() {
        let en = TEST_REGISTRY.locale("en");
        let ru = TEST_REGISTRY.locale("ru");
        std::thread::scope(|s| {
            for i in 0..8 {
                let l = if i % 2 == 0 { en } else { ru };
                let want = if i % 2 == 0 { "English" } else { "Русский" };
                s.spawn(move || {
                    for _ in 0..200 {
                        assert_eq!(L10n::t(l, "locale-name"), want);
                    }
                });
            }
        });
    }

    #[test]
    fn only_text_and_variables_make_a_template() {
        let en = leaked(
            "en",
            "English",
            r#"-brand = Verso
plain = Hello
filled = { $a }, { " {" }{ $b }{ "\U000041" }
lines =
    One { $a }
      two
select = { $a ->
   *[other] x
}
message = See { plain }
term = By { -brand }
function = { NUMBER($a) }
number = { 5 }
nested = { { $a } }
only-en = English { $a }
attribute-only =
    .title = x
"#,
        );
        let fr = leaked("fr", "Français", "plain = { $a ->\n   *[other] x\n }\nfilled = Oui\n");
        let english = L10n { data: en, english: en };
        let french = L10n { data: fr, english: en };
        let text = |t: &str| Part::Text(t.to_owned());
        let argument = |a: &str| Part::Argument(a.to_owned());
        for (id, parts) in [
            ("plain", vec![text("Hello")]),
            ("filled", vec![argument("a"), text(",  {"), argument("b"), text("A")]),
            ("lines", vec![text("One "), argument("a"), text("\n  two")]),
        ] {
            assert_eq!(english.template(id), Some(parts.clone()), "{id}");
            let args = [("a", "1".into()), ("b", "{ $a }".into())];
            let joined: String = parts
                .into_iter()
                .map(|part| match part {
                    Part::Text(t) => t,
                    Part::Argument(a) => if a == "a" { "1" } else { "{ $a }" }.to_owned(),
                })
                .collect();
            assert_eq!(joined, L10n::fmt(english, id, &args), "{id}");
        }
        for id in ["select", "message", "term", "function", "number", "nested", "attribute-only", "missing"] {
            assert_eq!(english.template(id), None, "{id}");
        }
        assert_eq!(french.template("filled"), Some(vec![text("Oui")]));
        assert_eq!(french.template("only-en"), Some(vec![text("English "), argument("a")]));
        assert_eq!(french.template("plain"), None, "the translation's own message decides");
    }

    #[test]
    fn missing_message_returns_the_id_and_english_is_the_fallback() {
        let en = leaked(
            "en",
            "English",
            "locale-name = English
hello = Hello
",
        );
        let ru = leaked(
            "ru",
            "Русский",
            "locale-name = Русский
",
        );
        let l10n = L10n { data: ru, english: en };
        assert_eq!(L10n::t(l10n, "hello"), "Hello");
        assert_eq!(L10n::t(l10n, "missing-id"), "missing-id");
        assert_eq!(L10n::get(l10n, "missing-id"), None);
        assert_eq!(L10n::keywords(l10n, "locale-name"), vec!["Русский".to_owned()]);
    }
}
