//! The Kindle's font tables: its own families and the Scripts download's,
//! for the shared listing rule in `verso-core`.

use unicode_script::Script;
use verso_core::gfx::Listed;

use super::*;

/// Kindle reading families and script-specific fonts. The same directory
/// also contains interface, symbol and novelty fonts, so unknown families
/// stay out of the menus.
pub(super) const KINDLE_FONTS: &[(&str, Listed)] = &[
    ("Amazon Ember", Listed::Always),
    ("Baskerville", Listed::Always),
    ("Bookerly", Listed::Always),
    ("Futura", Listed::Always),
    ("OpenDyslexic", Listed::Always),
    ("PMN Caecilia LT", Listed::Always),
    ("Palatino", Listed::Always),
    ("Diwan Muna", Listed::Script(Script::Arabic)),
    ("Noto Naskh Arabic", Listed::Script(Script::Arabic)),
    ("Sakkal Kitab", Listed::Script(Script::Arabic)),
    ("Noto Sans Hebrew", Listed::Script(Script::Hebrew)),
    ("Noto Sans Bengali", Listed::Script(Script::Bengali)),
    ("Noto Sans Devanagari", Listed::Script(Script::Devanagari)),
    ("Noto Sans Gujarati", Listed::Script(Script::Gujarati)),
    ("Noto Sans Kannada", Listed::Script(Script::Kannada)),
    ("Noto Sans Malayalam", Listed::Script(Script::Malayalam)),
    ("Noto Sans Tamil", Listed::Script(Script::Tamil)),
    ("Noto Sans Telugu", Listed::Script(Script::Telugu)),
    ("TBGothic", Listed::Script(Script::Hiragana)),
    ("TBMincho", Listed::Script(Script::Hiragana)),
    ("NotoSansKR", Listed::Script(Script::Hangul)),
    ("NotoSerifKR", Listed::Script(Script::Hangul)),
    ("STBShusong", Listed::Simplified),
    ("STHeiti", Listed::Simplified),
    ("STHeitiTC", Listed::Traditional),
    ("STSongTC", Listed::Traditional),
];

/// The Scripts download's fonts (`fonts-scripts`, `DevicePaths::script_fonts`)
/// the menus list. Verso ships the pack, so this names every family in it;
/// an unknown one is a stray file and stays out like an unknown Kindle font.
pub(super) const SCRIPTS_FONTS: &[(&str, Listed)] = &[
    ("Noto Serif Armenian", Listed::Script(Script::Armenian)),
    ("Noto Serif Ethiopic", Listed::Script(Script::Ethiopic)),
    ("Noto Serif Georgian", Listed::Script(Script::Georgian)),
    ("Noto Serif Gurmukhi", Listed::Script(Script::Gurmukhi)),
    ("Noto Serif Khmer", Listed::Script(Script::Khmer)),
    ("Noto Serif Oriya", Listed::Script(Script::Oriya)),
    ("Noto Serif Sinhala", Listed::Script(Script::Sinhala)),
    ("Noto Serif Thai", Listed::Script(Script::Thai)),
    ("Padauk", Listed::Script(Script::Myanmar)),
];

/// The folders whose fonts the menus list only by a table: the Kindle's own
/// and the Scripts download's, where the device has them.
pub(super) fn listing_folders() -> Vec<(&'static Path, &'static [(&'static str, Listed)])> {
    let paths = crate::platform::storage::paths();
    [(paths.system_fonts.as_deref(), KINDLE_FONTS), (paths.script_fonts.as_deref(), SCRIPTS_FONTS)]
        .into_iter()
        .filter_map(|(dir, table)| Some((dir?, table)))
        .collect()
}
