//! Script names for language tags.

use unicode_script::Script;

/// Chinese written in traditional characters: `zh-Hant`, or Taiwan, Hong Kong
/// or Macau (`zh-TW`, `zh_HK`).
pub fn is_traditional_chinese(locale: &str) -> bool {
    let lower = locale.to_ascii_lowercase().replace('_', "-");
    lower.contains("hant") || lower.ends_with("-tw") || lower.ends_with("-hk") || lower.ends_with("-mo")
}

/// The script a language tag is written in: its script subtag when it has
/// one (`ku-Arab`, `sr-Latn`; `Hans` and `Hant` are `Han`), else the
/// language's usual script. Chinese is `Han`, Japanese `Hiragana` (its kana
/// set it apart from Chinese), Korean `Hangul`. Case, `_` and three-letter
/// codes are accepted. None for an empty or unknown language.
pub fn script_for_language(tag: &str) -> Option<Script> {
    use crate::dictionary::languages::{self as languages, normalize_language};
    let mut subtags = tag.trim().split(['-', '_']);
    let primary = normalize_language(subtags.next()?);
    let subtag = subtags.find(|s| s.len() == 4 && s.chars().all(|c| c.is_ascii_alphabetic()));
    if let Some(subtag) = subtag {
        let lower = subtag.to_ascii_lowercase();
        let named = match lower.as_str() {
            "hans" | "hant" | "hani" => Some(Script::Han),
            "jpan" | "hira" | "kana" => Some(Script::Hiragana),
            "kore" | "hang" => Some(Script::Hangul),
            _ => Script::from_short_name(&format!("{}{}", lower[..1].to_ascii_uppercase(), &lower[1..])),
        };
        if named.is_some() {
            return named;
        }
    }
    // Languages the dictionary table doesn't know, and ones it lumps together.
    let script = match primary.as_str() {
        "" => return None,
        "ja" => Script::Hiragana,
        "zh" | "yue" | "wuu" | "hak" | "nan" | "gan" | "lzh" => Script::Han,
        "ps" | "pus" | "ckb" | "sd" | "snd" | "ug" | "uig" | "ks" | "kas" | "pnb" | "azb" | "prs" | "bal" | "glk"
        | "mzn" | "lrc" | "skr" => Script::Arabic,
        // Kurdish without a subtag is Kurmanji, written in Latin.
        "ku" | "kur" | "kmr" => Script::Latin,
        "lad" => Script::Hebrew,
        "syr" | "aii" | "cld" => Script::Syriac,
        "dv" | "div" => Script::Thaana,
        "sa" | "san" | "mai" | "bho" | "kok" | "new" | "awa" | "mag" | "doi" => Script::Devanagari,
        "as" | "asm" => Script::Bengali,
        "bo" | "bod" | "tib" | "dz" | "dzo" => Script::Tibetan,
        "shn" => Script::Myanmar,
        "ti" | "tir" => Script::Ethiopic,
        code => {
            use languages::Script as L;
            match languages::language_scripts(code).first()? {
                L::Latin => Script::Latin,
                L::Cyrillic => Script::Cyrillic,
                L::Greek => Script::Greek,
                L::Armenian => Script::Armenian,
                L::Georgian => Script::Georgian,
                L::Arabic => Script::Arabic,
                L::Hebrew => Script::Hebrew,
                L::Devanagari => Script::Devanagari,
                L::Bengali => Script::Bengali,
                L::Gurmukhi => Script::Gurmukhi,
                L::Gujarati => Script::Gujarati,
                L::Oriya => Script::Oriya,
                L::Tamil => Script::Tamil,
                L::Telugu => Script::Telugu,
                L::Kannada => Script::Kannada,
                L::Malayalam => Script::Malayalam,
                L::Sinhala => Script::Sinhala,
                L::Thai => Script::Thai,
                L::Lao => Script::Lao,
                L::Khmer => Script::Khmer,
                L::Myanmar => Script::Myanmar,
                L::Ethiopic => Script::Ethiopic,
                L::Cjk => Script::Han,
                L::Hangul => Script::Hangul,
            }
        }
    };
    Some(script)
}

/// Whether `script` is written right-to-left.
pub fn is_rtl_script(script: Script) -> bool {
    matches!(script, Script::Arabic | Script::Hebrew | Script::Syriac | Script::Thaana)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_for_language_reads_subtags_aliases_and_the_language_table() {
        for (tag, script) in [
            ("ar", Some(Script::Arabic)),
            ("fa-IR", Some(Script::Arabic)),
            ("per", Some(Script::Arabic)),
            ("ckb", Some(Script::Arabic)),
            ("ku", Some(Script::Latin)),
            ("ku-Arab", Some(Script::Arabic)),
            ("ku_arab_IQ", Some(Script::Arabic)),
            ("sr-Latn", Some(Script::Latin)),
            ("sr", Some(Script::Cyrillic)),
            ("iw", Some(Script::Hebrew)),
            ("YI", Some(Script::Hebrew)),
            ("syr", Some(Script::Syriac)),
            ("dv", Some(Script::Thaana)),
            ("hi-IN", Some(Script::Devanagari)),
            ("sa", Some(Script::Devanagari)),
            ("as", Some(Script::Bengali)),
            ("pa", Some(Script::Gurmukhi)),
            ("or", Some(Script::Oriya)),
            ("si", Some(Script::Sinhala)),
            ("th", Some(Script::Thai)),
            ("lo", Some(Script::Lao)),
            ("km", Some(Script::Khmer)),
            ("my", Some(Script::Myanmar)),
            ("hy", Some(Script::Armenian)),
            ("ka", Some(Script::Georgian)),
            ("am", Some(Script::Ethiopic)),
            ("ti", Some(Script::Ethiopic)),
            ("bo", Some(Script::Tibetan)),
            ("zh-Hant-TW", Some(Script::Han)),
            ("cmn", Some(Script::Han)),
            ("ja", Some(Script::Hiragana)),
            ("ko-KR", Some(Script::Hangul)),
            ("en-US", Some(Script::Latin)),
            ("ru", Some(Script::Cyrillic)),
            ("", None),
            ("x-klingon", None),
        ] {
            assert_eq!(script_for_language(tag), script, "{tag}");
        }
        assert!(
            is_traditional_chinese("zh_TW") && is_traditional_chinese("zh-Hant") && !is_traditional_chinese("zh-CN")
        );
    }
}
