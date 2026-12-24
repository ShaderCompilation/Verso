//! Android's font table and the record the bridge hands the app: each
//! listed font's family name and the face to load for it.

use std::path::Path;

use unicode_script::Script;
use verso_core::document::FontFace;
use verso_core::gfx::{Listed, listed_fonts};

/// A font the app can list: its family name, file and face index in the file.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BookFont {
    pub name: String,
    /// The font file, or None for a face the engine didn't give a file.
    pub file: Option<String>,
    /// Face index in a .ttc collection; 0 for a single-face file.
    pub index: u32,
}

/// The families Android's own font files register. They are listed only for a
/// book in their script; ordinary, bundled and user fonts live outside this
/// folder and are always listed.
const ANDROID_FONTS: &[(&str, Listed)] = &[
    ("Noto Sans CJK JP", Listed::Script(Script::Hiragana)),
    ("Noto Serif CJK JP", Listed::Script(Script::Hiragana)),
    ("Noto Sans CJK KR", Listed::Script(Script::Hangul)),
    ("Noto Serif CJK KR", Listed::Script(Script::Hangul)),
    ("Noto Sans CJK SC", Listed::Simplified),
    ("Noto Serif CJK SC", Listed::Simplified),
    ("Noto Sans CJK TC", Listed::Traditional),
    ("Noto Serif CJK TC", Listed::Traditional),
    ("Noto Sans CJK HK", Listed::Traditional),
    ("Noto Serif CJK HK", Listed::Traditional),
    ("Noto Naskh Arabic", Listed::Script(Script::Arabic)),
    ("Noto Sans Hebrew", Listed::Script(Script::Hebrew)),
];

impl From<FontFace> for BookFont {
    fn from(face: FontFace) -> Self {
        Self { name: face.name, file: face.file.map(|path| path.to_string_lossy().into_owned()), index: face.index }
    }
}

/// The fonts Android lists for a book in `language` (`""`: no book open),
/// keeping the font in use (`current`) whatever the table says.
pub(crate) fn android_fonts(faces: &[FontFace], language: &str, current: &str) -> Vec<BookFont> {
    let folders = [(Path::new("/system/fonts"), ANDROID_FONTS)];
    listed_fonts(faces, &folders, language, current).into_iter().map(BookFont::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(name: &str, file: &str, index: u32) -> FontFace {
        FontFace { name: name.into(), file: Some(file.into()), index }
    }

    fn names(fonts: &[BookFont]) -> Vec<&str> {
        fonts.iter().map(|font| font.name.as_str()).collect()
    }

    #[test]
    fn android_lists_its_own_families_only_for_their_script_and_the_chosen_font() {
        let fonts = [
            face("Noto Sans CJK JP", "/system/fonts/NotoSansCJK-Regular.ttc", 0),
            face("Noto Serif CJK JP", "/system/fonts/NotoSerifCJK-Regular.ttc", 0),
            face("Noto Sans CJK KR", "/system/fonts/NotoSansCJK-Regular.ttc", 1),
            face("Noto Serif CJK KR", "/system/fonts/NotoSerifCJK-Regular.ttc", 1),
            face("Noto Sans CJK SC", "/system/fonts/NotoSansCJK-Regular.ttc", 2),
            face("Noto Serif CJK SC", "/system/fonts/NotoSerifCJK-Regular.ttc", 2),
            face("Noto Sans CJK TC", "/system/fonts/NotoSansCJK-Regular.ttc", 3),
            face("Noto Serif CJK TC", "/system/fonts/NotoSerifCJK-Regular.ttc", 3),
            face("Noto Sans CJK HK", "/system/fonts/NotoSansCJK-Regular.ttc", 4),
            face("Noto Serif CJK HK", "/system/fonts/NotoSerifCJK-Regular.ttc", 4),
            face("Noto Naskh Arabic", "/system/fonts/NotoNaskhArabic-Regular.ttf", 0),
            face("Literata", "/data/user/0/app/files/verso/fonts/Literata-Regular.ttf", 0),
            face("My Font", "/data/user/0/app/files/fonts/MyFont.ttf", 0),
        ];
        let listed = |language: &str, current: &str| {
            let fonts = android_fonts(&fonts, language, current);
            fonts.iter().map(|font| font.name.clone()).collect::<Vec<_>>()
        };
        let common = ["Literata", "My Font"];
        assert_eq!(listed("", "Literata"), common);
        assert_eq!(listed("zh", "Literata"), ["Literata", "My Font", "Noto Sans CJK SC", "Noto Serif CJK SC"]);
        assert_eq!(
            listed("zh-TW", "Literata"),
            ["Literata", "My Font", "Noto Sans CJK HK", "Noto Sans CJK TC", "Noto Serif CJK HK", "Noto Serif CJK TC"]
        );
        assert_eq!(listed("ja", "Literata"), ["Literata", "My Font", "Noto Sans CJK JP", "Noto Serif CJK JP"]);
        assert_eq!(listed("ko", "Literata"), ["Literata", "My Font", "Noto Sans CJK KR", "Noto Serif CJK KR"]);
        assert_eq!(listed("ar", "Literata"), ["Literata", "My Font", "Noto Naskh Arabic"]);
        assert_eq!(listed("", "Noto Sans CJK JP"), ["Literata", "My Font", "Noto Sans CJK JP"]);
        assert_eq!(listed("ja", "My Font"), ["Literata", "My Font", "Noto Sans CJK JP", "Noto Serif CJK JP"]);

        // The file and face index cross for the typeface loader.
        let jp =
            android_fonts(&fonts, "ja", "Literata").into_iter().find(|font| font.name == "Noto Sans CJK JP").unwrap();
        assert_eq!(jp.file.as_deref(), Some("/system/fonts/NotoSansCJK-Regular.ttc"));
        assert_eq!(jp.index, 0);
        let kr =
            android_fonts(&fonts, "ko", "Literata").into_iter().find(|font| font.name == "Noto Sans CJK KR").unwrap();
        assert_eq!(kr.index, 1);
    }

    #[test]
    fn android_lists_the_users_own_fonts_for_every_language() {
        let fonts = [
            face("My Font", "/data/user/0/app/files/fonts/MyFont.ttf", 0),
            face("Noto Sans CJK SC", "/system/fonts/NotoSansCJK-Regular.ttc", 2),
        ];
        for language in ["", "en", "zh", "ja", "ko"] {
            let listed = android_fonts(&fonts, language, "Lora");
            assert_eq!(names(&listed)[0], "My Font", "{language}");
        }
    }
}
