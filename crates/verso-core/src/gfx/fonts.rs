//! Which fonts a font picker lists: a font outside the app's own font
//! folders is always listed, while a folder's table lists only its named
//! families for a matching book language; the chosen font always stays.

use std::path::Path;

use unicode_script::Script;

use super::{is_traditional_chinese, script_for_language};
use crate::document::FontFace;

/// Which books list a font in an app's table.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    Always,
    /// Books written in this script.
    Script(Script),
    /// Chinese books in simplified or in traditional characters.
    Simplified,
    Traditional,
}

/// crengine can register variants as separate families. Accept only complete
/// style words after a reading family, so a shared prefix cannot admit a
/// different font. Script entries stay exact (notably STBShusong-Bold).
fn reading_family(name: &str, family: &str) -> bool {
    const STYLES: &[&str] = &[
        "Display",
        "Text",
        "Italic",
        "Oblique",
        "Thin",
        "ExtraLight",
        "Light",
        "Regular",
        "Book",
        "Medium",
        "SemiBold",
        "DemiBold",
        "Bold",
        "ExtraBold",
        "Black",
        "Heavy",
        "Narrow",
        "Condensed",
        "Expanded",
        "SemiCondensed",
        "ExtraCondensed",
        "UltraCondensed",
        "SemiExpanded",
        "ExtraExpanded",
        "UltraExpanded",
    ];
    name == family
        || name
            .strip_prefix(family)
            .and_then(|rest| rest.strip_prefix([' ', '-']))
            .is_some_and(|style| style.split([' ', '-']).all(|word| STYLES.contains(&word)))
}

/// The fonts a list shows, sorted by name, one row per family: every font
/// outside the `folders` (bundled, other font packs, the user's own), the
/// fonts in a folder its table lists for a book in `language` (empty: no
/// book), and `current` whatever the rules say, so a chosen font stays visible.
pub fn listed_fonts(
    fonts: &[FontFace],
    folders: &[(&Path, &[(&str, Listed)])],
    language: &str,
    current: &str,
) -> Vec<FontFace> {
    let script = script_for_language(language);
    let chinese = |traditional| script == Some(Script::Han) && is_traditional_chinese(language) == traditional;
    let listed = |table: &[(&str, Listed)], name: &str| {
        table.iter().any(|&(family, listed)| match listed {
            Listed::Always => reading_family(name, family),
            _ if name != family => false,
            Listed::Script(s) => script == Some(s),
            Listed::Simplified => chinese(false),
            Listed::Traditional => chinese(true),
        })
    };
    let mut fonts: Vec<_> = fonts
        .iter()
        .filter(|f| {
            let file = f.file.as_deref();
            match folders.iter().find(|(dir, _)| file.is_some_and(|file| file.starts_with(dir))) {
                Some((_, table)) => f.name == current || listed(table, &f.name),
                None => true,
            }
        })
        .cloned()
        .collect();
    fonts.sort_by(|a, b| a.name.cmp(&b.name));
    fonts.dedup_by(|a, b| a.name == b.name);
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    const READING_FONTS: &[(&str, Listed)] = &[
        ("Amazon Ember", Listed::Always),
        ("Bookerly", Listed::Always),
        ("Futura", Listed::Always),
        ("Palatino", Listed::Always),
    ];

    const TABLE: &[(&str, Listed)] = &[
        ("Amazon Ember", Listed::Always),
        ("Bookerly", Listed::Always),
        ("Noto Naskh Arabic", Listed::Script(Script::Arabic)),
        ("STBShusong", Listed::Simplified),
        ("STSongTC", Listed::Traditional),
        ("TBMincho", Listed::Script(Script::Hiragana)),
    ];

    const SCRIPT_FONTS: &[(&str, Listed)] =
        &[("Noto Serif Thai", Listed::Script(Script::Thai)), ("Padauk", Listed::Script(Script::Myanmar))];

    #[test]
    fn reading_families_include_only_recognized_variants() {
        let dir = Path::new("/usr/java/lib/fonts");
        let names = [
            "Amazon Ember",
            "Amazon Ember Bold",
            "Amazon Ember Light",
            "Bookerly Display",
            "Futura Medium",
            "Palatino Condensed Italic",
            "Amazon Emberish",
            "Bookerly Display Symbols",
        ];
        let fonts = names.map(|name| FontFace { name: name.into(), file: Some(dir.join("f.ttf")), index: 0 });
        let listed = listed_fonts(&fonts, &[(dir, READING_FONTS)], "", "");
        assert_eq!(listed.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), &names[..6]);
    }

    #[test]
    fn listing_rule_filters_table_fonts_by_script_and_keeps_chosen_and_user_fonts() {
        let folders =
            [(Path::new("/usr/java/lib/fonts"), TABLE), (Path::new("/mnt/us/verso/fonts/scripts"), SCRIPT_FONTS)];
        let face =
            |name: &str, dir: &str| FontFace { name: name.into(), file: Some(Path::new(dir).join("f.ttf")), index: 0 };
        let device = |name: &str| face(name, "/usr/java/lib/fonts");
        let fonts = [
            device("Bookerly"),
            device("Amazon Ember"),
            device("Ankle Biter"),
            device("STBShusong-Bold"),
            device("Noto Naskh Arabic"),
            device("STBShusong"),
            device("STSongTC"),
            device("TBMincho"),
            face("Literata", "/mnt/us/verso/fonts"),
            face("Literata", "/mnt/us/fonts"),
            face("Charis", "/mnt/us/verso/fonts/serif"),
            face("Noto Serif Thai", "/mnt/us/verso/fonts/scripts"),
            face("Padauk", "/mnt/us/verso/fonts/scripts"),
        ];
        let names = |language: &str, current: &str| {
            let listed = listed_fonts(&fonts, &folders, language, current);
            listed.iter().map(|f| f.name.clone()).collect::<Vec<_>>().join(", ")
        };
        let common = "Amazon Ember, Bookerly, Charis, Literata";
        for (language, current, expected) in [
            ("", "Bookerly", common),
            ("en-US", "Bookerly", common),
            ("fa", "Bookerly", "Amazon Ember, Bookerly, Charis, Literata, Noto Naskh Arabic"),
            ("zh", "Bookerly", "Amazon Ember, Bookerly, Charis, Literata, STBShusong"),
            ("zh-TW", "Bookerly", "Amazon Ember, Bookerly, Charis, Literata, STSongTC"),
            ("ja", "Bookerly", "Amazon Ember, Bookerly, Charis, Literata, TBMincho"),
            ("th", "Bookerly", "Amazon Ember, Bookerly, Charis, Literata, Noto Serif Thai"),
            ("my", "Bookerly", "Amazon Ember, Bookerly, Charis, Literata, Padauk"),
            ("", "Ankle Biter", "Amazon Ember, Ankle Biter, Bookerly, Charis, Literata"),
            ("hy", "Noto Serif Thai", "Amazon Ember, Bookerly, Charis, Literata, Noto Serif Thai"),
        ] {
            assert_eq!(names(language, current), expected, "{language} {current}");
        }
        // Without the folders (or a file) every font is listed.
        assert_eq!(listed_fonts(&fonts, &[], "", "").len(), 12);
    }
}
