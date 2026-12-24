// Shared build-script helper for app localization.
// Included by an app's build.rs with:
//   #[path = "../verso-core/i18n_build.rs"]
//   mod i18n_build;
//   ...
//   i18n_build::embed_locales();
//
// It validates <manifest>/locales/*.ftl at build time and writes
// $OUT_DIR/locales.rs as (code, locale-name, source) triples for the app's
// verso_core::i18n::Registry.

use std::path::{Path, PathBuf};

/// Embeds and validates this crate's `locales/<code>.ftl` files into
/// `$OUT_DIR/locales.rs`.
pub fn embed_locales() {
    embed_locales_with(&[]);
}

/// Like [`embed_locales`], plus extra `(code, path)` locale files a non-release
/// build feature adds (such as test fixture translations).
pub fn embed_locales_with(extra: &[(&str, PathBuf)]) {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("locales");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut locales: Vec<(String, PathBuf)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter_map(|p| Some((p.file_name()?.to_str()?.strip_suffix(".ftl")?.to_owned(), p.clone())))
        // macOS copies leave `._en.ftl` resource forks beside the real files.
        .filter(|(code, _)| !code.starts_with("._"))
        .collect();
    assert!(locales.iter().any(|(code, _)| code == "en"), "{} is missing", dir.join("en.ftl").display());
    for &(code, ref path) in extra {
        println!("cargo:rerun-if-changed={}", path.display());
        assert!(!locales.iter().any(|(existing, _)| existing == code), "locale {code} is defined twice");
        locales.push((code.to_owned(), path.clone()));
    }
    let mut locales: Vec<(String, PathBuf, String)> = locales
        .into_iter()
        .map(|(code, path)| {
            let name = check_locale(&code, &path);
            (code, path, name)
        })
        .collect();
    locales.sort_by(|(a, ..), (b, ..)| (a != "en", a.as_str()).cmp(&(b != "en", b.as_str())));
    let mut out = String::from("&[\n");
    for (code, path, name) in locales {
        let path = path.canonicalize().expect("a locale file");
        println!("cargo:rerun-if-changed={}", path.display());
        out.push_str(&format!("    ({code:?}, {name:?}, include_str!({:?})),\n", path.display().to_string()));
    }
    out.push_str("]\n");
    let target = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("locales.rs");
    std::fs::write(target, out).expect("writing locales.rs");
}

/// Fails the build on what `i18n::Registry` would panic on: a file name that
/// isn't a language tag (`pt-BR.ftl`, not `pt_BR.ftl`), Fluent syntax errors,
/// and a message or term defined twice. Returns the `locale-name` text, which
/// must be plain text (no placeables) so `i18n` can list languages without
/// parsing them.
fn check_locale(code: &str, path: &Path) -> String {
    use fluent_syntax::ast::Entry;
    let file = path.display();
    // The tag must already be in canonical form: settings and `i18n::locale`
    // match on the file name, and `unic_langid` also accepts `pt_BR`.
    match code.parse::<unic_langid::LanguageIdentifier>() {
        Ok(tag) if tag == code => {}
        Ok(tag) => panic!("{file}: write the language tag as {tag}.ftl"),
        Err(e) => panic!("{file}: {code:?} isn't a language tag ({e}); name the file like pt-BR.ftl"),
    }
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{file}: {e}"));
    let line = |offset: usize| src[..offset].matches('\n').count() + 1;
    let resource = match fluent_syntax::parser::parse(src.as_str()) {
        Ok(resource) => resource,
        Err((_, errors)) => {
            let errors: Vec<String> =
                errors.iter().map(|e| format!("line {}: {}", line(e.pos.start), e.kind)).collect();
            panic!("{file} has Fluent syntax errors:\n  {}", errors.join("\n  "));
        }
    };
    let mut name = None;
    let mut seen = std::collections::HashSet::new();
    for entry in &resource.body {
        if let Entry::Message(m) = entry
            && m.id.name == "locale-name"
        {
            let Some(pattern) = &m.value else { panic!("{file}: locale-name has no value") };
            let mut text = String::new();
            for el in &pattern.elements {
                match el {
                    fluent_syntax::ast::PatternElement::TextElement { value } => text.push_str(value),
                    _ => panic!("{file}: locale-name must be plain text, without {{ placeables }}"),
                }
            }
            name = Some(text);
        }
        let id = match entry {
            Entry::Message(m) => m.id.name.to_owned(),
            Entry::Term(t) => format!("-{}", t.id.name),
            _ => continue,
        };
        assert!(seen.insert(id.clone()), "{file}: {id} is defined twice");
    }
    name.unwrap_or_else(|| panic!("{file}: locale-name is missing"))
}
