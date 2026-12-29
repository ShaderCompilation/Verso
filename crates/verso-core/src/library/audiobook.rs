//! An audiobook that is a folder of tracks: the `audio` part of its `Book`.
//!
//! A folder with two or more tracks directly in it, and no audio in its
//! subfolders, is one book whose path is the folder. When tracks name albums,
//! more than half of those must name the same one, part numbers aside, or the
//! files are books of their own, such as an author's. Tracks are kept by file name, so moving or renaming the folder needs no change here. An
//! `.m4b` is a book of its own and never a track, and other books in the folder
//! stay listed. `worker/audio_folders` decides what a folder is, and `audio/folder`
//! reads its tracks.
//!
//! A folder that turned out not to be a book keeps a hidden record with what
//! was read of its files, so later scans don't read them again.

use super::Stamp;
use super::sort::Natural;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path};

/// The most tracks one book has; a folder with more is read as single files.
pub const MAX_TRACKS: usize = 1_000;
/// The most bytes one book's tracks take together.
pub const MAX_BYTES: u64 = 16 << 30;
/// Shorter files in a folder aren't tracks.
pub const MIN_TRACK_MS: u64 = 1_000;
/// Shorter single files outside the app's own folder (ringtones, alerts)
/// aren't books.
pub const MIN_BOOK_MS: u64 = 5_000;

/// Whether a single file this long (0 when unknown) is a ringtone or an alert
/// rather than a book.
pub fn is_sound(duration_ms: u64) -> bool {
    (1..MIN_BOOK_MS).contains(&duration_ms)
}

/// What the app links from the user's own folders and is shorter in all is
/// music or a voice note, not a book. Imports and the app's own scan aren't
/// held to it.
pub const MIN_LINKED_MS: u64 = 10 * 60 * 1_000;

/// Whether linked audio with files this long is shorter than
/// [`MIN_LINKED_MS`]. Not when any length is unknown (0).
pub fn is_too_short_to_link(durations: impl IntoIterator<Item = u64>) -> bool {
    let known = |sum: u64, ms| (ms > 0).then(|| sum.saturating_add(ms));
    durations.into_iter().try_fold(0, known).is_some_and(|sum| sum < MIN_LINKED_MS)
}

/// Whether a folder with exactly these tracks directly in it may be one book,
/// as far as a listing tells: `nested` when a subfolder holds audio. Its tags
/// decide the rest ([`AudioBookMeta::is_one_book`]).
pub fn may_be_one_book<'a>(stamps: impl Iterator<Item = &'a Stamp>, nested: bool) -> bool {
    let mut count = 0;
    let size = total_stamp(stamps.inspect(|_| count += 1)).size;
    !nested && (2..=MAX_TRACKS).contains(&count) && size <= MAX_BYTES
}

/// The pictures that are a folder's cover when no track has art, the first
/// there is, in any case.
const COVER_FILES: [&str; 2] = ["cover.jpg", "folder.jpg"];

/// Where `name` stands among [`COVER_FILES`], if it is one.
pub fn cover_rank(name: &str) -> Option<usize> {
    COVER_FILES.iter().position(|cover| name.eq_ignore_ascii_case(cover))
}

/// What makes a `Book` a folder audiobook. Home's copy has
/// only the track with the cover.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioBookMeta {
    /// In playing order.
    pub tracks: Vec<AudioTrack>,
    /// Damaged and very short files, remembered so they aren't read again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ignored: Vec<TrackFile>,
    /// The title is the folder's name, not from the tags.
    pub named_by_folder: bool,
    /// The folder's cover picture ([`cover_rank`]), as the last scan found
    /// it. Not a track, and no part of `stamp` or the book's identity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<TrackFile>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioTrack {
    /// The file and its stamp when it was read.
    #[serde(flatten)]
    pub file: TrackFile,
    /// Empty when the file names none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub album: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// 0 when unknown.
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_cover: bool,
}

/// An audio file directly in the folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackFile {
    /// The file name alone.
    pub name: String,
    pub stamp: Stamp,
}

impl AudioBookMeta {
    /// A folder whose files are known by name only, as its tracks.
    pub fn listed(files: Vec<TrackFile>) -> Self {
        let tracks = files.into_iter().map(|file| AudioTrack { file, ..AudioTrack::default() }).collect();
        let mut meta = Self { tracks, named_by_folder: true, ..Self::default() };
        meta.sort();
        meta
    }

    /// Whether the tracks make one book: two or more of them, not all sounds
    /// ([`is_sound`]), with no album named or more than half of the named ones
    /// alike ([`album_key`]).
    pub fn is_one_book(&self) -> bool {
        let mut albums: HashMap<String, usize> = HashMap::new();
        let mut named = 0;
        for track in self.tracks.iter().filter(|t| !t.album.is_empty()) {
            *albums.entry(album_key(&track.album)).or_default() += 1;
            named += 1;
        }
        self.tracks.len() >= 2
            && !self.tracks.iter().all(|track| is_sound(track.duration_ms))
            && (named == 0 || albums.values().any(|&count| count * 2 > named))
    }

    /// Whether it is about exactly `files`, all unchanged.
    pub fn describes(&self, files: &[TrackFile]) -> bool {
        files.len() == self.tracks.len() + self.ignored.len() && {
            let known: HashMap<&str, &Stamp> = self.files().map(|f| (f.name.as_str(), &f.stamp)).collect();
            files.iter().all(|f| known.get(f.name.as_str()) == Some(&&f.stamp))
        }
    }

    /// Every file of the folder it is about, tracks and ignored ones.
    pub(crate) fn files(&self) -> impl Iterator<Item = &TrackFile> {
        self.tracks.iter().map(|t| &t.file).chain(&self.ignored)
    }

    /// The tracks' total size and newest change. A track replaced without
    /// changing either is still noticed: scans compare each track's own stamp.
    pub fn stamp(&self) -> Stamp {
        total_stamp(self.tracks.iter().map(|t| &t.file.stamp))
    }

    /// The first track with a cover picture.
    pub fn cover_track(&self) -> Option<&AudioTrack> {
        self.tracks.iter().find(|t| t.has_cover)
    }

    /// The folder's picture, when it is the cover: no track has one.
    pub fn external_cover(&self) -> Option<&TrackFile> {
        self.cover.as_ref().filter(|_| self.cover_track().is_none())
    }

    pub fn duration_ms(&self) -> u64 {
        self.tracks.iter().fold(0, |sum, t| sum.saturating_add(t.duration_ms))
    }

    /// Puts the tracks in playing order: by disc and track number when every
    /// track has a number and no two are the same, else by file name. Numbers
    /// that are missing or restart without a disc would shuffle the book.
    pub fn sort(&mut self) {
        let place = |t: &AudioTrack| t.number.map(|number| (t.disc.unwrap_or(1), number));
        let mut seen = HashSet::new();
        let numbered = self.tracks.iter().all(|t| place(t).is_some_and(|p| seen.insert(p)));
        self.tracks
            .sort_by_cached_key(|t| (place(t).filter(|_| numbered), Natural::new(&t.file.name), t.file.name.clone()));
    }
}

/// What two albums are compared by: their words without part numbers, so
/// "Dune Part 1" and "Dune, Part Two" agree. An album with nothing else, such
/// as "1984", stays whole.
fn album_key(album: &str) -> String {
    // A Chinese or Japanese numeral is a part number only after 第: 三体 is a title.
    let mut counting = false;
    let text: String = album
        .chars()
        .filter(|&c| {
            counting = c == '第' || (counting && (c.is_whitespace() || c.is_numeric() || CJK_NUMERALS.contains(c)));
            c == '第' || !counting
        })
        .flat_map(char::to_lowercase)
        .collect();
    let words = text.split(|c: char| {
        c.is_whitespace()
            || c.is_ascii_punctuation()
            || matches!(c, '·' | '\u{2010}'..='\u{206f}' | '\u{3000}'..='\u{303f}' | '\u{ff00}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}')
    });
    let key: String = words
        .filter(|word| !NUMBER_WORDS.contains(word) && !is_roman(word))
        .flat_map(|word| word.chars().filter(|c| c.is_alphabetic() && !c.is_numeric()))
        .collect();
    if key.is_empty() { album.to_lowercase() } else { key }
}

pub(super) const CJK_NUMERALS: &str = "〇零一二三四五六七八九十百千两兩";

pub(super) const NUMBER_WORDS: [&str; 20] = [
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
];

/// Whether `word` is a Roman numeral up to XXXIX. Larger ones would take words
/// such as "mix" and "civic" for numbers.
fn is_roman(word: &str) -> bool {
    let units = word.trim_start_matches('x');
    let units_ok = matches!(units, "" | "i" | "ii" | "iii" | "iv" | "v" | "vi" | "vii" | "viii" | "ix");
    !word.is_empty() && word.len() - units.len() <= 3 && units_ok
}

pub fn total_stamp<'a>(stamps: impl Iterator<Item = &'a Stamp>) -> Stamp {
    stamps.fold(Stamp::default(), |total, stamp| {
        let (modified_secs, modified_nanos) =
            (total.modified_secs, total.modified_nanos).max((stamp.modified_secs, stamp.modified_nanos));
        Stamp { size: total.size.saturating_add(stamp.size), modified_secs, modified_nanos }
    })
}

/// Whether `name` is a file name alone. Tracks come from `library.json`, and
/// joining anything else to the folder could leave it.
pub fn is_file_name(name: &str) -> bool {
    // `01.mp3:x` is a stream of another file there, and `01.mp3.` that file.
    #[cfg(windows)]
    if !crate::disk::keeps_name(name) {
        return false;
    }
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(part)), None) if part == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_play_by_their_numbers_only_when_those_are_complete() {
        let order = |tracks: &[(&str, Option<u32>, Option<u32>)]| {
            let mut meta = AudioBookMeta::default();
            meta.tracks.extend(tracks.iter().map(|&(name, disc, number)| AudioTrack {
                file: TrackFile { name: name.into(), ..Default::default() },
                disc,
                number,
                ..Default::default()
            }));
            meta.sort();
            meta.tracks.into_iter().map(|t| t.file.name).collect::<Vec<_>>().join(" ")
        };
        let (one, two) = (Some(1), Some(2));
        for (what, tracks, expected) in [
            ("names", &[("10.mp3", None, None), ("2.mp3", None, None), ("1.mp3", None, None)], "1.mp3 2.mp3 10.mp3"),
            ("numbers", &[("a.mp3", None, two), ("b.mp3", None, one), ("c.mp3", None, Some(3))], "b.mp3 a.mp3 c.mp3"),
            ("discs", &[("a.mp3", two, one), ("b.mp3", one, two), ("c.mp3", one, one)], "c.mp3 b.mp3 a.mp3"),
            ("one missing", &[("2.mp3", None, one), ("1.mp3", None, two), ("3.mp3", None, None)], "1.mp3 2.mp3 3.mp3"),
            ("repeated", &[("2.mp3", None, one), ("1.mp3", None, one), ("3.mp3", None, two)], "1.mp3 2.mp3 3.mp3"),
        ] {
            assert_eq!(order(tracks), expected, "{what}");
        }
    }

    #[test]
    fn tracks_are_one_book_when_most_of_their_albums_agree_apart_from_part_numbers() {
        let one_book = |albums: &[&str]| {
            let mut meta = AudioBookMeta::default();
            let track = |album: &&str| AudioTrack { album: (*album).into(), ..Default::default() };
            meta.tracks.extend(albums.iter().map(track));
            meta.is_one_book()
        };
        let mut strays = vec!["Ulysses"; 8];
        strays.extend(["Emma", "Persuasion"]);
        for (albums, expected) in [
            (&["", ""][..], true),
            (&["Dune Part 1", "Dune Part 2"], true),
            (&["Dune, Part One", "Dune, Part Two"], true),
            (&["Part I", "Part II", "Part III"], true),
            (&["三体 第一部", "三体 第二部"], true),
            (&strays, true),
            (&["Emma", "Persuasion", "Mansfield Park", ""], false),
            (&["Emma", "Persuasion", "Dune Part 1", "Dune Part 2"], false),
            (&["1984", "2001"], false),
        ] {
            assert_eq!(one_book(albums), expected, "{albums:?}");
        }
    }

    #[test]
    fn a_folder_of_nothing_but_alerts_is_no_book() {
        let one_book = |durations: &[u64]| {
            let track = |&duration_ms: &u64| AudioTrack { duration_ms, ..Default::default() };
            AudioBookMeta { tracks: durations.iter().map(track).collect(), ..Default::default() }.is_one_book()
        };
        assert!(!one_book(&[1_500, 4_999]));
        assert!(one_book(&[1_500, 5_000]));
        assert!(one_book(&[0, 0]), "unknown");
    }

    #[test]
    fn linked_audio_is_too_short_only_when_every_length_is_known() {
        for (durations, expected) in [
            (&[599_999][..], true),
            (&[600_000], false),
            (&[300_000, 299_999], true),
            (&[300_000, 300_000], false),
            (&[0], false),
            (&[1_000, 0], false),
        ] {
            assert_eq!(is_too_short_to_link(durations.iter().copied()), expected, "{durations:?}");
        }
    }

    #[test]
    fn only_plain_file_names_are_tracks() {
        assert!(is_file_name("01 - One.mp3"));
        for name in ["", ".", "..", "../a.mp3", "sub/a.mp3", "/a.mp3", "a.mp3/"] {
            assert!(!is_file_name(name), "{name}");
        }
        // There these open another file's stream, another file and a device.
        for name in ["01.mp3:x", "01.mp3.", "nul.mp3"] {
            assert_eq!(is_file_name(name), !cfg!(windows), "{name}");
        }
    }
}
