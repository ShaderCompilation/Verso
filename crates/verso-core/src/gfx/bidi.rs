//! Right-to-left character, paragraph and isolation helpers.

use std::borrow::Cow;

/// Whether `c` has a strong right-to-left bidi class (R or AL): Hebrew and
/// Arabic letters and the other right-to-left scripts, but not the weak
/// characters used inside them (Arabic-Indic digits, Arabic commas and
/// separators, combining marks), which take the direction around them.
pub fn is_rtl_char(c: char) -> bool {
    matches!(
        c as u32,
        0x05BE | 0x05C0 | 0x05C3 | 0x05C6 | 0x05D0..=0x05FF // Hebrew
        | 0x0608 | 0x060B | 0x060D | 0x061B..=0x064A // Arabic
        | 0x066D..=0x066F | 0x0671..=0x06D5 | 0x06E5..=0x06E6 | 0x06EE..=0x06EF
        | 0x06FA..=0x0710 | 0x0712..=0x072F // Arabic and Syriac
        | 0x074D..=0x07A5 | 0x07B1 // Arabic Supplement, Thaana
        | 0x07C0..=0x07EA | 0x07F4..=0x07F5 | 0x07FA | 0x07FE..=0x0815 // NKo, Samaritan
        | 0x081A | 0x0824 | 0x0828 | 0x0830..=0x083E
        | 0x0840..=0x0858 | 0x085E // Mandaic
        | 0x0860..=0x086A // Syriac Supplement
        | 0x0870..=0x088E | 0x08A0..=0x08C9 // Arabic Extended-B and -A
        | 0xFB1D | 0xFB1F..=0xFB28 | 0xFB2A..=0xFD3D // Hebrew and Arabic Presentation Forms-A
        | 0xFD40..=0xFDCE | 0xFDF0..=0xFDFC
        | 0xFE70..=0xFEFC // Arabic Presentation Forms-B
        | 0x10800..=0x10CFF // Right-to-left scripts of the supplementary plane:
        | 0x10D00..=0x10D23 | 0x10D40..=0x10E5F // Hanifi Rohingya, Garay,
        | 0x10E80..=0x10EA9 | 0x10EAD | 0x10EB0..=0x10EB1 // Yezidi,
        | 0x10EC0..=0x10EFB | 0x10F00..=0x10F45 // Arabic Extended-C, Sogdian,
        | 0x10F51..=0x10FFF // Old Uyghur and others
        | 0x1E800..=0x1E8CF | 0x1E8D7..=0x1E943 | 0x1E94B..=0x1E95F // Mende Kikakui, Adlam
        | 0x1EC70..=0x1ED4F | 0x1EE00..=0x1EEEF // Siyaq numbers, Arabic Mathematical Alphabetic Symbols
    )
}

/// Whether a paragraph made of `text` is right-to-left: its first strong
/// character (skipping digits, punctuation and spaces) is.
pub fn starts_rtl(text: &str) -> bool {
    for c in text.chars() {
        if is_rtl_char(c) {
            return true;
        }
        if c.is_alphabetic() {
            return false;
        }
    }
    false
}

/// Whether the bidi algorithm could lay `text` out other than left to right:
/// it has strong right-to-left characters or an explicit right-to-left mark.
pub fn may_reorder(text: &str) -> bool {
    text.chars().any(|c| is_rtl_char(c) || matches!(c, '\u{200F}' | '\u{202B}' | '\u{202E}' | '\u{2067}' | '\u{2068}'))
}

/// Wraps `text` in Unicode First Strong Isolate (`FSI` / `PDI`) when it
/// contains strong RTL characters, so joined LTR metadata stays in logical
/// order. Pure-LTR strings are returned borrowed and byte-identical.
pub fn isolate_bidi(text: &str) -> Cow<'_, str> {
    if text.chars().any(is_rtl_char) { Cow::Owned(format!("\u{2068}{text}\u{2069}")) } else { Cow::Borrowed(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strong_rtl_characters_cover_the_right_to_left_blocks_but_not_weak_ones() {
        for c in [
            'א',
            'ب',
            'ܐ',
            'ޅ',
            'ߊ',
            'ࠀ',
            'ࡀ',
            'ࡠ',
            'ࢠ',
            'ﭐ',
            'ﻻ',
            '\u{10800}',
            '\u{10D00}',
            '\u{10EC4}',
            '\u{1E800}',
            '\u{1E900}',
            '\u{1EE00}',
        ] {
            assert!(is_rtl_char(c), "{c:?} is strong right-to-left");
        }
        for c in [
            'a',
            '1',
            ' ',
            '·',
            '٠',
            '٣',
            '۰',
            '۹',
            '،',
            '٫',
            '٬',
            '٪',
            '\u{05B0}',
            '\u{064B}',
            '\u{10D30}',
            '\u{1EEF0}',
        ] {
            assert!(!is_rtl_char(c), "{c:?} is not strong right-to-left");
        }
        assert!(starts_rtl("12 ألف Hello") && !starts_rtl("12 Hello ألف") && !starts_rtl("٣٤ · 5"));
    }
}
