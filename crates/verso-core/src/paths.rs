//! Where an app keeps its files and the books, and the storage calls that
//! differ per device. The app fills in one [`CorePaths`] and passes it in at
//! construction; nothing here knows which device it describes.

use std::io;
use std::path::{Path, PathBuf};

/// Flushes everything written under a folder to its storage. Windows has no
/// such call: there it can do nothing, as the store syncs each file itself.
pub type SyncStorage = fn(&Path) -> io::Result<()>;
/// Bytes an unprivileged writer can use on the filesystem holding a path.
pub type FreeSpace = fn(&Path) -> io::Result<u64>;

/// An app's folders and storage calls.
#[derive(Clone, Debug)]
pub struct CorePaths {
    /// The user's storage; None where there is no single one (the desktop).
    pub storage: Option<PathBuf>,
    /// The same storage under another mount; [`CorePaths::on_storage`] spells
    /// paths through it under `storage`.
    pub storage_alias: Option<PathBuf>,
    /// Folders of `storage` that belong to the device or to apps, lowercase:
    /// the library scan skips them when a library folder is the storage root
    /// itself.
    pub app_folders: &'static [&'static str],
    /// The device store's own books, extensionless EPUBs directly inside this
    /// folder (`library::format::is_store_book`), which the library lists but
    /// never writes to. None where the device has no store.
    pub store_books: Option<PathBuf>,
    /// The folder the app puts imported books in, one beside the other: audio
    /// files directly in it are never tracks of one book. None where there is
    /// no such folder.
    pub imports: Option<PathBuf>,
    /// The library folders before the user changes them.
    pub library_folders: Vec<PathBuf>,
    /// The data folder (`Store::root`).
    pub data: PathBuf,
    /// Word-form packs.
    pub wordforms: PathBuf,
    /// Downloaded dictionary packs, one folder each.
    pub dictionary_downloads: PathBuf,
    /// crengine's CSS files and `hyph/` patterns.
    pub engine_data: PathBuf,
    /// crengine's document cache.
    pub cache: PathBuf,
    /// Folders scanned for fonts.
    pub font_dirs: Vec<PathBuf>,
    /// Individual font files registered by exact path, even outside `font_dirs`
    /// (for example Android's CJK fonts, never a whole system folder).
    pub font_files: Vec<PathBuf>,
    /// The default reading font family.
    pub font_face: String,
    /// Optional bundled face to try before script-specific fallbacks.
    pub fallback_face: Option<&'static str>,
    /// The folder in `font_dirs` whose subfolders are font packs.
    pub font_packs: Option<PathBuf>,
    /// KOReader's folder, where it would be installed; None where there is no
    /// KOReader.
    pub koreader: Option<PathBuf>,
    /// Free space kept on top of downloads and updates, in bytes.
    pub space_margin: u64,
    pub sync_storage: SyncStorage,
    pub free_space: FreeSpace,
}

impl CorePaths {
    /// `path` spelled under `storage` when it names a place through
    /// `storage_alias`, so one folder has one path: two spellings would list
    /// it twice and scan its books twice.
    pub fn on_storage(&self, path: &Path) -> PathBuf {
        respelled(path, self.storage.as_deref(), self.storage_alias.as_deref())
    }

    /// KOReader's standard StarDict folder.
    pub fn koreader_dictionaries(&self) -> Option<PathBuf> {
        self.koreader.as_ref().map(|k| k.join("data/dict"))
    }
}

/// [`CorePaths::on_storage`] for a caller holding only the two folders.
pub fn respelled(path: &Path, storage: Option<&Path>, alias: Option<&Path>) -> PathBuf {
    match (storage, alias.and_then(|alias| path.strip_prefix(alias).ok())) {
        (Some(storage), Some(rest)) if rest.as_os_str().is_empty() => storage.to_path_buf(),
        (Some(storage), Some(rest)) => storage.join(rest),
        _ => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_storage_alias_is_spelled_under_the_storage() {
        let (us, base) = (Some(Path::new("/mnt/us")), Some(Path::new("/mnt/base-us")));
        for (path, expected) in [
            ("/mnt/base-us/FB2", "/mnt/us/FB2"),
            ("/mnt/base-us", "/mnt/us"),
            ("/mnt/us/FB2", "/mnt/us/FB2"),
            // Whole components only.
            ("/mnt/base-usb/FB2", "/mnt/base-usb/FB2"),
        ] {
            assert_eq!(respelled(Path::new(path), us, base), Path::new(expected), "{path}");
        }
        assert_eq!(respelled(Path::new("/mnt/base-us/FB2"), us, None), Path::new("/mnt/base-us/FB2"));
    }
}
