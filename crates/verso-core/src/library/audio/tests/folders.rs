//! Folder audiobooks: what the scan groups, how its records and reading state
//! change with the folder, where the book is shown, and its deletion.

use std::path::PathBuf;

use super::id3_tags::{frame, mpeg, tag};
use super::*;
use crate::device::Waker;
use crate::disk::testing::{lock, sparse_file, symlink};
use crate::library::audiobook::{MAX_BYTES, MAX_TRACKS};
use crate::library::collections::Collections;
use crate::library::worker::{Scan, Worker, scan_roots};
use crate::library::{Book, LibraryIndex, PathChange, covers, files, home};
use crate::store::{BookState, Store};

/// About 6 s, long enough to be a book of its own.
const LONG: usize = 230;

/// A library folder of audio files, and the index its scans keep.
struct Library {
    dir: tempfile::TempDir,
    root: PathBuf,
    imports: Option<PathBuf>,
    index: LibraryIndex,
    _audio: AudioBooks,
}

impl Library {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::disk::real(dir.path()).unwrap().join("Library");
        std::fs::create_dir_all(&root).unwrap();
        Self { dir, root, imports: None, index: LibraryIndex::default(), _audio: AudioBooks::register() }
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// An MP3 of `frames` with these text tags.
    fn mp3(&self, name: &str, frames: usize, tags: &[(&str, &str)]) {
        let tags: Vec<u8> =
            tags.iter().flat_map(|(id, text)| frame(4, id, &[&[3][..], text.as_bytes()].concat())).collect();
        self.write(name, &[tag(4, 0, &tags), mpeg(frames)].concat());
    }

    fn scan(&mut self) -> Scan {
        let roots = [self.root.clone()];
        let imports = self.imports.as_deref();
        let texts = TextFiles::default();
        let scan = scan_roots(&roots, None, imports, &texts, None, &self.index, false, &|| false, |_| {}).unwrap();
        self.index = scan.index.clone();
        scan
    }

    /// The paths shown, below the library folder.
    fn shown(&self) -> Vec<String> {
        let shown = self.index.books.iter().filter(|b| b.available);
        let mut shown: Vec<_> =
            shown.map(|b| b.path.strip_prefix(&self.root).unwrap().to_string_lossy().replace('\\', "/")).collect();
        shown.sort();
        shown
    }

    fn book(&self, name: &str) -> &Book {
        let path = if name.is_empty() { self.root.clone() } else { self.root.join(name) };
        self.index.books.iter().find(|b| b.path == path).unwrap()
    }

    fn tracks(&self, name: &str) -> Vec<&str> {
        self.book(name).audio.as_ref().unwrap().tracks.iter().map(|t| t.file.name.as_str()).collect()
    }
}

#[test]
fn a_folder_of_tracks_is_one_book_beside_the_other_books() {
    let mut library = Library::new();
    library.mp3("Vol. 1.5/10.mp3", LONG, &[]);
    library.mp3("Vol. 1.5/2.mp3", LONG, &[]);
    library.mp3("Vol. 1.5/click.mp3", 10, &[]);
    library.write("Vol. 1.5/broken.mp3", b"not audio at all");
    library.write("Vol. 1.5/cover.jpg", b"picture");
    library.write("Vol. 1.5/Whole.m4b", &mp4(b"M4B ", &[sound()]));
    library.write("Vol. 1.5/Text.epub", b"broken, but a book");
    library.mp3("Box/CD1/1.mp3", LONG, &[]);
    library.mp3("Box/CD1/2.mp3", LONG, &[]);
    library.mp3("Box/CD2/1.mp3", LONG, &[]);
    library.mp3("Box/CD2/2.mp3", LONG, &[]);
    library.mp3("Box/a.mp3", LONG, &[]);
    library.mp3("Box/b.mp3", LONG, &[]);
    library.mp3("One/only.mp3", LONG, &[]);
    library.mp3("One/ding.mp3", 10, &[]);
    library.mp3("Sounds/ding.mp3", 60, &[]);
    library.scan();
    assert_eq!(
        library.shown(),
        [
            "Box/CD1",
            "Box/CD2",
            "Box/a.mp3",
            "Box/b.mp3",
            "One/only.mp3",
            "Vol. 1.5",
            "Vol. 1.5/Text.epub",
            "Vol. 1.5/Whole.m4b"
        ]
    );
    let mut book = library.book("Vol. 1.5").clone();
    assert_eq!(library.tracks("Vol. 1.5"), ["2.mp3", "10.mp3"]);
    assert_eq!((book.format(), book.format_label()), (Some(BookFormat::Audio), Some("AUDIO")));
    assert_eq!(book.metadata.title, "Vol. 1.5");
    book.metadata.title.clear();
    assert_eq!(book.title(), "Vol. 1.5");
    let size = |name: &str| std::fs::metadata(library.root.join("Vol. 1.5").join(name)).unwrap().len();
    assert_eq!(book.stamp.size, size("2.mp3") + size("10.mp3"));
    assert!((11_000..13_000).contains(&book.metadata.duration_ms), "{}", book.metadata.duration_ms);

    // Nothing changed: nothing is read, not even the files that are no tracks.
    let before = library.index.clone();
    let again = library.scan();
    assert_eq!(again.metadata_reads, 0);
    assert_eq!(library.index, before);
}

#[test]
fn a_folder_book_is_described_by_its_tracks() {
    let mut library = Library::new();
    let tags = [("TALB", "The Book"), ("TPE1", "Author"), ("TLAN", "eng")];
    library.mp3("Book/z.mp3", LONG, &[&tags[..], &[("TRCK", "1/2"), ("TIT2", "Opening")]].concat());
    let picture = [&b"\0image/png\0\x03\0"[..], &lofty_tags::png()].concat();
    let second = [frame(4, "TRCK", b"\x032"), frame(4, "TALB", b"\x03the book"), frame(4, "APIC", &picture)].concat();
    library.write("Book/a.mp3", &[tag(4, 0, &second), mpeg(LONG)].concat());
    library.scan();
    assert_eq!(library.tracks("Book"), ["z.mp3", "a.mp3"]);
    let book = library.book("Book").clone();
    assert_eq!((book.metadata.title.as_str(), book.metadata.authors.as_str()), ("The Book", "Author"));
    assert_eq!(book.audio.as_ref().unwrap().tracks[0].title, "Opening");

    // The cover comes from the track that has one, and Home's shorter copy of
    // the book finds the same picture.
    let store = Store::at(library.dir.path().join("state"));
    assert!(covers::generate_hero(&book, &store, 900, 1200, false).unwrap());
    let kept = home::Entry::new(&book, &BookState::default()).book;
    assert_eq!(kept.audio.as_ref().unwrap().tracks.len(), 1);
    assert_eq!(covers::key(&kept, store.color_mode(), false), covers::key(&book, store.color_mode(), false));

    // A picture in the folder never replaces a track's own.
    library.write("Book/cover.jpg", &lofty_tags::png());
    library.scan();
    let pictured = library.book("Book").clone();
    assert_eq!(pictured.audio.as_ref().unwrap().external_cover(), None);
    assert_eq!(covers::key(&pictured, store.color_mode(), false), covers::key(&book, store.color_mode(), false));

    // Only a new track is read, and the album still names the book. A track
    // of another album leaves the folder's name.
    library.mp3("Book/b.mp3", LONG, &[("TRCK", "3"), ("TALB", "The Book")]);
    assert_eq!(library.scan().metadata_reads, 1);
    assert_eq!(library.tracks("Book"), ["z.mp3", "a.mp3", "b.mp3"]);
    assert_eq!(library.book("Book").metadata.title, "The Book");
    library.mp3("Book/c.mp3", LONG, &[("TRCK", "4"), ("TALB", "Another")]);
    library.scan();
    assert_eq!(library.book("Book").metadata.title, "Book");
    assert_eq!(library.book("Book").metadata.authors, "Author");
}

#[test]
fn tracks_of_different_albums_are_separate_books() {
    let mut library = Library::new();
    let album = |library: &Library, name: &str, frames, album| library.mp3(name, frames, &[("TALB", album)]);
    // One file is listed on its own before the second arrives; another folder
    // is new with both. An album of digits is still an album.
    album(&library, "Author/a.mp3", LONG, "Dune");
    library.scan();
    let dune = library.book("Author/a.mp3").id.clone();
    album(&library, "Author/b.mp3", LONG, "Emma");
    album(&library, "Years/a.mp3", LONG, "1984");
    album(&library, "Years/b.mp3", LONG, "2001");
    library.scan();
    let separate = ["Author/a.mp3", "Author/b.mp3", "Years/a.mp3", "Years/b.mp3"];
    assert_eq!(library.shown(), separate);
    assert_eq!(library.book("Author/a.mp3").id, dune);
    let again = library.scan();
    assert_eq!((again.metadata_reads, library.shown().len()), (0, 4));

    // Retagged to share an album, apart from digits, case and punctuation,
    // the files are one book, and apart again with a different one.
    album(&library, "Author/b.mp3", LONG + 1, "DUNE, 2");
    library.scan();
    assert_eq!(library.shown(), ["Author", "Years/a.mp3", "Years/b.mp3"]);
    album(&library, "Author/b.mp3", LONG + 2, "Emma");
    library.scan();
    assert_eq!(library.shown(), separate);
    assert_eq!(library.book("Author/a.mp3").id, dune);

    // Most of the albums named must agree: a track without one decides
    // nothing, and a second of one album does.
    library.mp3("Author/c.mp3", LONG, &[]);
    album(&library, "Years/c.mp3", LONG, "1984");
    library.scan();
    assert_eq!(library.shown(), ["Author/a.mp3", "Author/b.mp3", "Author/c.mp3", "Years"]);

    // A folder an earlier rule listed as separate files is judged again from
    // what was read then.
    for book in &mut library.index.books {
        if book.path.starts_with(library.root.join("Years")) {
            book.available = book.audio.is_none();
        }
    }
    assert_eq!(library.scan().metadata_reads, 0);
    assert_eq!(library.shown(), ["Author/a.mp3", "Author/b.mp3", "Author/c.mp3", "Years"]);
}

/// The index once a library worker has scanned, read and fingerprinted.
fn worked(store: &Store, root: &std::path::Path) -> std::sync::Arc<LibraryIndex> {
    let worker = Worker::new(store.clone(), vec![root.to_owned()], Waker::new(|| {}));
    let started = std::time::Instant::now();
    while !worker.take_status().is_some_and(|status| !status.working) {
        assert!(started.elapsed().as_secs() < 20, "worker timed out");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    worker.current()
}

#[test]
fn a_folder_renamed_outside_the_app_keeps_its_identity() {
    let library = Library::new();
    library.mp3("Book/1.mp3", LONG, &[]);
    library.mp3("Book/2.mp3", LONG + 1, &[]);
    // A file that is no track counts all the same.
    library.mp3("Book/click.mp3", 10, &[]);
    let store = Store::at(library.dir.path().join("state"));
    let identity = |index: &LibraryIndex, name: &str| {
        let shown: Vec<_> = index.books.iter().filter(|b| b.available).collect();
        assert_eq!(shown.len(), 1, "{name}");
        assert_eq!(shown[0].path, library.root.join(name));
        (shown[0].id.clone(), shown[0].annotation_id.clone(), shown[0].fingerprint.clone())
    };
    let first = identity(&worked(&store, &library.root), "Book");
    assert_eq!(first.2.len(), 64);

    // Renamed, and every file dated anew, as a copy would be.
    let folder = library.root.join("Author - Title");
    std::fs::rename(library.root.join("Book"), &folder).unwrap();
    for name in ["1.mp3", "2.mp3", "click.mp3"] {
        let file = std::fs::File::options().write(true).open(folder.join(name)).unwrap();
        file.set_modified(std::time::SystemTime::UNIX_EPOCH).unwrap();
    }
    assert_eq!(identity(&worked(&store, &library.root), "Author - Title"), first);

    // One more track changes the fingerprint, not the book.
    library.mp3("Author - Title/3.mp3", LONG, &[]);
    let longer = identity(&worked(&store, &library.root), "Author - Title");
    assert_eq!((&longer.0, &longer.1), (&first.0, &first.1));
    assert!(longer.2.len() == 64 && longer.2 != first.2, "{longer:?}");
}

#[test]
fn a_folder_keeps_its_state_and_never_takes_a_tracks() {
    let mut library = Library::new();
    library.mp3("Book/1.mp3", LONG, &[]);
    library.scan();
    let single = library.book("Book/1.mp3").id.clone();

    // A second track makes it one book, with an identity of its own.
    library.mp3("Book/2.mp3", LONG, &[]);
    library.scan();
    assert_eq!(library.shown(), ["Book"]);
    let folder = library.book("Book").id.clone();
    assert_ne!(folder, single);
    assert_eq!(library.book("Book/1.mp3").id, single, "its state waits");

    // Renamed in the app, and with one more track, it is the same book.
    library.mp3("Book/3.mp3", LONG, &[]);
    std::fs::rename(library.root.join("Book"), library.root.join("New")).unwrap();
    library.index.move_path(&library.root.join("Book"), &library.root.join("New"));
    library.scan();
    assert_eq!((library.book("New").id.as_str(), library.book("New").title().as_str()), (folder.as_str(), "New"));

    // Back to one track, that file is the book it was; and the folder again.
    for name in ["2.mp3", "3.mp3"] {
        std::fs::rename(library.root.join("New").join(name), library.dir.path().join(name)).unwrap();
    }
    library.scan();
    assert_eq!(library.shown(), ["New/1.mp3"]);
    assert_eq!(library.book("New/1.mp3").id, single);
    std::fs::rename(library.dir.path().join("2.mp3"), library.root.join("New/2.mp3")).unwrap();
    library.scan();
    assert_eq!(library.shown(), ["New"]);
    assert_eq!(library.book("New").id, folder);
}

#[test]
fn the_app_folder_itself_is_never_one_book_but_a_linked_folder_is() {
    let mut library = Library::new();
    library.mp3("a.mp3", LONG, &[]);
    library.mp3("b.mp3", LONG, &[]);
    library.mp3("short.mp3", 60, &[]);
    library.imports = Some(library.root.clone());
    library.scan();
    assert_eq!(library.shown(), ["a.mp3", "b.mp3", "short.mp3"], "imports stay, however short");
    library.imports = None;
    library.scan();
    assert_eq!(library.shown(), [""]);
    // The folder is the library folder, so the book is shown inside it.
    let tree = Collections::from_index(&library.index, std::slice::from_ref(&library.root), None);
    assert_eq!(tree.book_count(None), 1);
    assert_eq!(tree.folder_of(library.book("")), Some(library.root.clone()));
}

#[test]
fn folders_beyond_the_limits_are_separate_files() {
    let mut library = Library::new();
    for i in 0..=MAX_TRACKS {
        library.write(&format!("Many/{i}.mp3"), b"");
    }
    for name in ["1.mp3", "2.mp3"] {
        std::fs::create_dir_all(library.root.join("Large")).unwrap();
        let file = sparse_file(&library.root.join("Large").join(name));
        file.set_len(MAX_BYTES / 2 + 1).unwrap();
    }
    library.scan();
    assert!(library.index.books.iter().all(|b| b.audio.is_none()));
    assert_eq!(library.index.books.len(), MAX_TRACKS + 3);
}

#[test]
fn a_folder_that_cant_be_read_keeps_its_book() {
    let mut library = Library::new();
    library.mp3("Book/1.mp3", LONG, &[]);
    library.scan();
    library.mp3("Book/2.mp3", LONG, &[]);
    library.scan();
    let folder = library.root.join("Book");
    // Neither listed nor, with the names alone, inspected.
    for mode in [0o000, 0o444] {
        let locked = lock(&folder, mode);
        library.scan();
        drop(locked);
        assert_eq!(library.shown(), ["Book"], "{mode:o}");
    }
    let track = folder.join("2.mp3");
    library.mp3("Book/2.mp3", LONG + 1, &[]);
    let locked = lock(&track, 0o000);
    let scan = library.scan();
    drop(locked);
    assert_eq!((library.shown().len(), scan.errors.len()), (1, 1));
    assert_eq!(library.scan().metadata_reads, 1, "read when it can be");
}

#[test]
fn a_folder_book_is_shown_in_its_parent_or_with_the_books_beside_its_tracks() {
    let mut library = Library::new();
    for folder in ["Alone", "Shelf/Mixed"] {
        library.mp3(&format!("{folder}/1.mp3"), LONG, &[]);
        library.mp3(&format!("{folder}/2.mp3"), LONG, &[]);
    }
    library.write("Shelf/Mixed/Text.epub", b"book");
    library.scan();
    let alone = library.root.join("Alone");
    let mixed = library.root.join("Shelf/Mixed");
    // Marked when it was empty.
    library.index.empty_folders.push(alone.clone());
    let tree = Collections::from_index(&library.index, std::slice::from_ref(&library.root), None);
    assert!(!tree.folders.contains_key(&alone));
    assert_eq!(tree.folder_of(library.book("Alone")), Some(library.root.clone()));
    assert_eq!(tree.folder_of(library.book("Shelf/Mixed")), Some(mixed.clone()));
    assert_eq!(tree.folders[&mixed].indices.len(), 2);
    assert_eq!(tree.book_count(None), 3);
    // Files the scan lists apart count apart.
    library.mp3("Split/1.mp3", LONG, &[]);
    library.mp3("Split/2.mp3", LONG, &[]);
    let contents = files::count_contents(&library.root, &TextFiles::default(), &library.index).unwrap();
    assert_eq!((contents.books, contents.other_files), (5, 0));
    assert!(files::move_book(&alone, &mixed, None).is_err());
}

#[test]
fn deleting_a_folder_book_removes_only_its_tracks() {
    let mut library = Library::new();
    library.mp3("Book/1.mp3", LONG, &[]);
    library.scan();
    library.mp3("Book/2.mp3", LONG, &[]);
    library.write("Book/Text.epub", b"book");
    library.write("Book/Whole.m4b", &mp4(b"M4B ", &[sound()]));
    library.write("Book/broken.mp3", b"not audio");
    library.scan();
    let folder = library.root.join("Book");
    let store = Store::at(library.dir.path().join("state"));
    for book in &library.index.books {
        store.save_book(&book.id, &BookState { progress: 50, ..Default::default() }).unwrap();
    }
    let book = library.book("Book").clone();
    let text = library.book("Book/Text.epub").id.clone();

    // Refused partway or for a track that leads elsewhere, it keeps its state.
    let locked = lock(&if cfg!(windows) { folder.join("1.mp3") } else { folder.clone() }, 0o555);
    let failed = files::delete_selection(&[files::DeleteItem::book(&book)], &library.index, &store);
    drop(locked);
    assert_eq!((failed.deleted, failed.errors.len(), failed.changes.len()), (0, 1, 0));
    let mut damaged = book.clone();
    damaged.audio.as_mut().unwrap().tracks[1].file.name = "../Book/Text.epub".into();
    assert!(files::delete_book(&damaged, &store).is_err());
    // Nor does Home's copy, which has not all the tracks.
    let kept = home::Entry::new(&book, &BookState::default()).book;
    assert!(files::delete_book(&kept, &store).is_err());
    assert!(folder.join("1.mp3").exists() && folder.join("Text.epub").exists());
    assert_eq!(store.book(&book.id).progress, 50);

    // A link that took a track's name stays, and so does what it leads to.
    let outside = library.dir.path().join("outside.mp3");
    std::fs::rename(folder.join("2.mp3"), &outside).unwrap();
    symlink(&outside, folder.join("2.mp3")).unwrap();
    let mut summary = home::Summary::default();
    summary.set_library_counts((1, 1, 3));
    let deletion = files::delete_book(&book, &store).unwrap();
    for change in &deletion.changes {
        change.apply(&mut library.index);
        change.apply_home(&mut summary, std::slice::from_ref(&library.root), &TextFiles::default());
    }
    assert!(!folder.join("1.mp3").exists());
    for name in ["2.mp3", "Text.epub", "Whole.m4b", "broken.mp3"] {
        assert!(std::fs::symlink_metadata(folder.join(name)).is_ok(), "{name}");
    }
    assert!(outside.exists());
    assert_eq!(library.shown(), ["Book/Text.epub", "Book/Whole.m4b"]);
    assert_eq!(library.index.books.len(), 2, "the old entry of the first track goes too");
    assert_eq!((summary.library_folders, summary.library_books), (1, 2));
    assert_eq!((store.book(&book.id).progress, store.book(&text).progress), (0, 50));
    assert!(matches!(&deletion.changes[..], [PathChange::RemoveAudiobook { .. }]));
}

/// A `width × height` JPEG of one color.
fn picture(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let art = image::RgbImage::from_pixel(width, height, image::Rgb(color));
    art.write_to(&mut bytes, image::ImageFormat::Jpeg).unwrap();
    bytes.into_inner()
}

#[test]
fn a_folders_picture_is_its_square_cover_and_no_part_of_the_book() {
    use crate::gfx::ColorMode;
    use crate::library::Cover;

    let library = Library::new();
    library.mp3("Book/1.mp3", LONG, &[]);
    library.mp3("Book/2.mp3", LONG + 1, &[]);
    let store = Store::at(library.dir.path().join("state")).with_color(ColorMode::Color32);
    let scanned = || {
        let index = worked(&store, &library.root);
        let shown: Vec<_> = index.books.iter().filter(|b| b.available).collect();
        assert_eq!(shown.len(), 1, "a picture is no book");
        shown[0].clone()
    };
    let bare = scanned();
    assert!(matches!(bare.cover, Cover::Unavailable(_)) && bare.cover_seed.is_none(), "{:?}", bare.cover);

    // `cover.jpg` comes before `folder.jpg`, in any case.
    library.write("Book/FOLDER.JPG", &picture(300, 300, [20, 200, 30]));
    library.write("Book/Cover.jpg", &picture(600, 400, [200, 30, 40]));
    // The thumbnail's key, what is in its middle, and the seed.
    let drawn = |book: &Book| {
        let Cover::Ready(key) = &book.cover else { panic!("no cover: {:?}", book.cover) };
        assert_eq!(*key, covers::key(book, ColorMode::Color32, false));
        let full = covers::load(&store.cover_path(key), ColorMode::Color32).unwrap();
        assert_eq!(full.dimensions(), (288, 288));
        assert_eq!(covers::load_small(&store, key).unwrap().dimensions(), (144, 144));
        let covers::CoverImage::Rgb(full) = full else { panic!("a gray thumbnail") };
        (key.clone(), full.get_pixel(144, 144).0, book.cover_seed.expect("a seed"))
    };
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 4);
    let book = scanned();
    let (key, middle, seed) = drawn(&book);
    assert!(near(middle, [200, 30, 40]) && near(seed[0], [200, 30, 40]), "{middle:?} {seed:?}");
    assert_eq!((&book.id, &book.fingerprint, &book.stamp), (&bare.id, &bare.fingerprint, &bare.stamp));
    let kept = home::Entry::new(&book, &BookState::default()).book;
    assert_eq!((covers::key(&kept, ColorMode::Color32, false), kept.cover_seed), (key.clone(), Some(seed)));

    // A cached cover gets its colors without being drawn again.
    let written = || std::fs::metadata(store.cover_path(&key)).unwrap().modified().unwrap();
    let before = written();
    let mut index = (*worked(&store, &library.root)).clone();
    index.books.iter_mut().for_each(|b| b.cover_seed = None);
    store.save_library(&index).unwrap();
    assert_eq!(scanned().cover_seed, Some(seed));
    assert_eq!(written(), before);

    // Replaced, then removed: `folder.jpg` takes over.
    library.write("Book/Cover.jpg", &picture(400, 400, [30, 40, 210]));
    let (replaced, middle, seed) = drawn(&scanned());
    assert!(replaced != key && near(middle, [30, 40, 210]) && near(seed[0], [30, 40, 210]), "{middle:?} {seed:?}");
    assert!(!store.cover_path(&key).exists(), "the old thumbnail goes");
    std::fs::remove_file(library.root.join("Book/Cover.jpg")).unwrap();
    assert!(near(drawn(&scanned()).1, [20, 200, 30]));

    // A link is never followed out of the folder.
    std::fs::remove_file(library.root.join("Book/FOLDER.JPG")).unwrap();
    let outside = library.dir.path().join("outside.jpg");
    std::fs::write(&outside, picture(300, 300, [9, 9, 9])).unwrap();
    symlink(&outside, library.root.join("Book/cover.jpg")).unwrap();
    let gone = scanned();
    assert!(matches!(gone.cover, Cover::Unavailable(_)) && gone.cover_seed.is_none(), "{:?}", gone.cover);
    assert_eq!((&gone.id, &gone.fingerprint), (&bare.id, &bare.fingerprint));
}
