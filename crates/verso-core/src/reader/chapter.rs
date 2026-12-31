//! Chapter names from a book's table of contents, shared by every reader.

use std::borrow::Cow;

use crate::document::TocEntry;

/// The chapter around `page`: the last contents entry that starts on or before
/// it. Contents run in page order, so a binary search finds where the page
/// falls. An entry with no position points at nothing in the book (its page
/// is 0), so it is never the one.
pub fn chapter(toc: &[TocEntry], page: usize) -> Option<usize> {
    let after = toc.partition_point(|c| c.page <= page);
    toc[..after].iter().rposition(|c| !c.position.0.is_empty())
}

/// The first contents entry that starts after `page`.
pub fn next_chapter(toc: &[TocEntry], page: usize) -> Option<usize> {
    let after = toc.partition_point(|c| c.page <= page);
    (after < toc.len()).then_some(after)
}

/// What a chapter is called where Verso names it (bars, menu, search,
/// highlights): its contents title, led by the enclosing entry's title when
/// its own is only a number among its siblings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChapterName<'a> {
    /// The enclosing entry's own name, itself led by its part when it is
    /// numbered too ("Book One · I").
    pub parent: Option<Cow<'a, str>>,
    pub title: &'a str,
}

impl<'a> ChapterName<'a> {
    pub const SEPARATOR: &'static str = " · ";
    /// "Parent · Title", the title alone, or the parent alone for an
    /// untitled entry.
    pub fn full(&self) -> Cow<'a, str> {
        match &self.parent {
            Some(parent) if self.title.is_empty() => parent.clone(),
            Some(parent) => Cow::Owned(format!("{parent}{}{}", Self::SEPARATOR, self.title)),
            None => Cow::Borrowed(self.title),
        }
    }
}

/// The name of contents entry `i`. Chapters track the deepest entry, so in
/// an omnibus (Volume → Novel → Chapter) "Глава 8" says nothing on its own:
/// it gets the novel's title in front. Named chapters, as in The Lord of the
/// Rings (Volume → Book → "The Shadow of the Past"), keep their title alone.
pub fn chapter_name(toc: &[TocEntry], i: usize) -> ChapterName<'_> {
    let entry = &toc[i];
    // An untitled entry goes by its part's name alone.
    let blank = entry.title.trim().is_empty();
    let parent = if blank || numbered_title(toc, i) {
        let j = toc[..i].iter().rposition(|e| e.level < entry.level);
        // A parent that is only a number ("9" over "10" in broken contents)
        // adds nothing.
        j.map(|j| chapter_name(toc, j).full()).filter(|p| !title_words(p).0.is_empty())
    } else {
        None
    };
    ChapterName { parent, title: if blank { "" } else { &entry.title } }
}

/// The full name of the chapter around `page`; None before the first one.
pub fn chapter_title(toc: &[TocEntry], page: usize) -> Option<Cow<'_, str>> {
    chapter(toc, page).map(|i| chapter_name(toc, i).full())
}

/// Whether entry `i`'s title only numbers it among its siblings: "8" or
/// "IV" alone, the same words as a neighbour once numbers go ("Глава 7",
/// "Глава 8"), or a short title sharing its first word with its neighbours
/// ("Глава седьмая", "Глава восьмая"). Only the two
/// nearest siblings on each side are compared, so a call stays cheap.
fn numbered_title(toc: &[TocEntry], i: usize) -> bool {
    let level = toc[i].level;
    let (own, numbered) = title_words(&toc[i].title);
    if own.is_empty() {
        return numbered;
    }
    let near = |entries: &mut dyn Iterator<Item = &TocEntry>| -> Vec<Vec<String>> {
        entries
            .take_while(|e| e.level >= level)
            .filter(|e| e.level == level)
            .take(2)
            .map(|e| title_words(&e.title).0)
            .collect()
    };
    let mut siblings = near(&mut toc[..i].iter().rev());
    siblings.extend(near(&mut toc[i + 1..].iter()));
    if numbered {
        return siblings.contains(&own);
    }
    // Spelled-out numbers ("Chapter Nineteen", "Chapter Twenty-One"): a
    // short title whose first word its nearest siblings share. Two short
    // named chapters ("The Siege", "The Ride") can look alike, so this takes
    // at least two siblings, all agreeing.
    let short = |words: &[String]| (2..=3).contains(&words.len());
    short(&own) && siblings.len() >= 2 && siblings.iter().all(|s| short(s) && s[0] == own[0] && *s != own)
}

/// A title's words in lower case without its numbers (digits, and Roman
/// numerals written in capitals), and whether it had any.
fn title_words(title: &str) -> (Vec<String>, bool) {
    let mut numbered = false;
    let words = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .filter(|w| {
            let number = w.chars().all(char::is_numeric) || roman(w);
            numbered |= number;
            !number
        })
        .map(str::to_lowercase)
        .collect();
    (words, numbered)
}

/// Whether `word` is a Roman numeral in capitals up to 3999 ("IV", "XII"),
/// so that capitalised words made of the same letters ("XML", "MIX") aren't.
fn roman(word: &str) -> bool {
    let value = |c| match c {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    };
    let Some(digits) = word.chars().map(value).collect::<Option<Vec<u32>>>() else { return false };
    let total = digits.iter().enumerate().fold(0i64, |sum, (k, &d)| {
        if digits.get(k + 1).is_some_and(|&next| next > d) { sum - i64::from(d) } else { sum + i64::from(d) }
    });
    // A numeral is valid when writing its value back gives the same letters.
    (1..4000).contains(&total) && to_roman(total as u32) == word
}

fn to_roman(mut n: u32) -> String {
    const TABLE: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, letters) in TABLE {
        while n >= value {
            out.push_str(letters);
            n -= value;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_with_a_missing_target_is_never_the_current_chapter() {
        let entry = |title: &str, page, position: &str| TocEntry {
            title: title.into(),
            level: 1,
            page,
            position: crate::document::Position(position.into()),
            y: None,
        };
        let toc = [entry("One", 0, "a"), entry("Lost", 0, ""), entry("Two", 5, "b")];
        assert_eq!((chapter(&toc, 0), chapter(&toc, 5)), (Some(0), Some(2)));
    }
}
