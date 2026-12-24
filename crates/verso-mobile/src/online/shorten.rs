//! The explicit shortening of a text that is over a tool's limit. The reader
//! asks for it; nothing is ever cut on the way out.

use unicode_segmentation::UnicodeSegmentation;

/// `text` if it is within `limit` Unicode scalars, else its first sentence if
/// that fits, else its start up to a word boundary.
pub(super) fn shorten(text: &str, limit: usize) -> &str {
    let text = text.trim();
    let Some((cut, _)) = text.char_indices().nth(limit) else { return text };
    if let Some(end) = first_sentence(text)
        && end <= cut
    {
        return text[..end].trim_end();
    }
    // Word boundaries follow each character in scripts without spaces. A
    // boundary far back (one long address or number) would lose too much.
    let word = text
        .split_word_bound_indices()
        .map(|(at, _)| at)
        .take_while(|&at| at <= cut)
        .last()
        .filter(|&at| text[..at].chars().count() >= limit / 2);
    let end = word.unwrap_or_else(|| {
        text.grapheme_indices(true).map(|(at, _)| at).take_while(|&at| at <= cut).last().unwrap_or(0)
    });
    text[..end].trim_end()
}

/// Where the first sentence ends. A full stop after a short capitalised word
/// ("Mr.", "J.") doesn't end it.
fn first_sentence(text: &str) -> Option<usize> {
    text.split_sentence_bound_indices()
        .map(|(at, sentence)| (at, sentence.trim_end()))
        .find(|(at, sentence)| {
            let Some(before) = sentence.strip_suffix('.') else { return true };
            let before = &text[..at + before.len()];
            let word = before.rsplit(|c: char| !c.is_alphabetic()).next().unwrap_or("");
            !(word.starts_with(char::is_uppercase) && word.chars().count() <= 3)
        })
        .map(|(at, sentence)| at + sentence.len())
}
