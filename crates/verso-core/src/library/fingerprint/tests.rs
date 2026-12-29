use std::fs::File;
use std::io::{Seek, SeekFrom, Write};

use super::*;
use crate::library::Stamp;
use crate::library::intake::unread_book;

/// Just over the size an EPUB is sampled at.
const LARGE: u64 = SAMPLED_OVER + 1;

fn stored(size: u64, fingerprint: &str) -> Book {
    let mut book = unread_book(Path::new("/elsewhere/book"), Stamp { size, ..Stamp::default() });
    book.fingerprint = fingerprint.to_owned();
    book
}

fn whole_hash(path: &Path) -> String {
    format!("{:x}", Sha256::digest(std::fs::read(path).unwrap()))
}

/// A sparse file of `size` bytes with `byte` at `at`.
fn file(path: &Path, size: u64, at: u64, byte: u8) {
    let mut file = File::create(path).unwrap();
    file.set_len(size).unwrap();
    file.seek(SeekFrom::Start(at)).unwrap();
    file.write_all(&[byte]).unwrap();
}

#[test]
fn audio_and_large_epubs_are_sampled_and_other_books_hash_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book");
    let of = |format| of_file(&path, Some(format), [], &|| false).unwrap();
    for (format, size, sampled) in [
        (BookFormat::Epub, 4096, false),
        (BookFormat::Epub, SAMPLED_OVER, false),
        (BookFormat::Epub, LARGE, true),
        (BookFormat::Comic, SAMPLED_OVER, false),
        (BookFormat::Comic, LARGE, true),
        (BookFormat::Pdf, LARGE, false),
        (BookFormat::Audio, 10, true),
        (BookFormat::Audio, 200 << 10, true),
    ] {
        file(&path, size, 0, 1);
        let value = of(format);
        assert_eq!(value.len(), 64, "{format:?} {size}");
        assert_eq!(value != whole_hash(&path), sampled, "{format:?} {size}");
    }
    // The size and each slice count; the bytes between them don't.
    let size = 1 << 20;
    let value = |size, at| {
        file(&path, size, at, 1);
        of(BookFormat::Audio)
    };
    let base = value(size, 100 << 10);
    assert_eq!(value(size, 300 << 10), base, "between the slices");
    for (what, changed) in [
        ("size", value(size + 1, 100 << 10)),
        ("head", value(size, 1)),
        ("middle", value(size, size / 2)),
        ("tail", value(size, size - 1)),
    ] {
        assert_ne!(changed, base, "{what}");
    }
}

#[test]
fn a_stored_whole_hash_still_matches_a_file_that_is_sampled() {
    let dir = tempfile::tempdir().unwrap();
    for (name, format) in [("book.epub", Some(BookFormat::Epub)), ("book.cbz", Some(BookFormat::Comic))] {
        let path = dir.path().join(name);
        file(&path, LARGE, 0, 1);
        let full = whole_hash(&path);
        let of = |books: &[Book]| {
            let value = of_file(&path, format, books, &|| false).unwrap();
            assert_eq!(of_stream(full.clone(), &path, format, books).unwrap(), value, "{name}: a received copy");
            value
        };
        let sample = of(&[]);
        assert_ne!(sample, full, "{name}");
        let other = "f".repeat(64);
        for (what, books, expected) in [
            ("stored whole", vec![stored(LARGE, &full)], &full),
            ("stored whole among others", vec![stored(LARGE, &other), stored(LARGE, &full)], &full),
            ("stored sampled", vec![stored(LARGE, &sample)], &sample),
            ("another book's", vec![stored(LARGE, &other)], &sample),
            ("another size", vec![stored(LARGE + 1, &full)], &sample),
        ] {
            assert_eq!(&of(&books), expected, "{name}: {what}");
        }
        // An index that was lost has none, but the book's annotations do.
        let store = Store::at(dir.path().join(format!("data-{name}")));
        let book = Book { path: path.clone(), annotation_id: "notes".into(), ..stored(LARGE, "") };
        let found = || of_library_book(&store, &book, [&book], &|| false).unwrap();
        assert_eq!(found(), sample, "{name}");
        let mut notes = Collection::load(&store, "notes").unwrap();
        notes.add(crate::annotations::Annotation::audio_bookmark("notes", &full, &Default::default(), String::new()));
        notes.commit(&store, "notes").unwrap();
        assert_eq!(found(), full, "{name}");
        let mut reader = File::open(&path).unwrap();
        for (expected, held) in [(&full, true), (&sample, true), (&other, false)] {
            reader.seek(SeekFrom::Start(0)).unwrap();
            assert_eq!(matches(&mut reader, LARGE, format, expected).unwrap(), held, "{name}: {expected}");
        }
        assert!(of_file(&path, format, [], &|| true).unwrap_err().is::<Cancelled>(), "{name}");
    }
}

#[test]
fn a_folders_fingerprint_is_its_tracks_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let of = |folder: &str, tracks: &[(&str, &[u8])]| {
        let folder = dir.path().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let files: Vec<TrackFile> = tracks
            .iter()
            .map(|(name, bytes)| {
                std::fs::write(folder.join(name), bytes).unwrap();
                TrackFile { name: (*name).into(), stamp: Stamp::default() }
            })
            .collect();
        of_folder(&folder, files.iter(), &|| false).unwrap()
    };
    let base = of("Book", &[("1.mp3", b"one"), ("2.mp3", b"two")]);
    assert_eq!(base.len(), 64);
    // Listed in another order, under another name, written later.
    assert_eq!(of("Renamed", &[("2.mp3", b"two"), ("1.mp3", b"one")]), base);
    for (what, tracks) in [
        ("one more", &[("1.mp3", &b"one"[..]), ("2.mp3", b"two"), ("3.mp3", b"3")][..]),
        ("a track renamed", &[("1.mp3", b"one"), ("3.mp3", b"two")]),
        ("other bytes", &[("1.mp3", b"one"), ("2.mp3", b"TWO")]),
        ("names swapped", &[("1.mp3", b"two"), ("2.mp3", b"one")]),
    ] {
        assert_ne!(of(what, tracks), base, "{what}");
    }
}
