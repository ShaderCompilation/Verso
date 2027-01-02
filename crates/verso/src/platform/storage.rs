//! Where things live on the device, and how its storage behaves. Every
//! device path outside `platform/` comes from [`paths`]; the `VERSO_*`
//! development overrides stay with the code that reads each path. Modules
//! that move to `verso-core` get [`core_paths`] passed in instead.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use verso_core::paths::{CorePaths, respelled};

use crate::app_store::Store;

/// The device's folders. Built once per process.
#[derive(Clone, Debug)]
pub struct DevicePaths {
    /// The user's storage (`/mnt/us`): setup walks it for books, folders are
    /// shown relative to it. On the desktop `$VERSO_STORAGE` plays it when
    /// set; None otherwise.
    pub storage: Option<PathBuf>,
    /// The same storage under another mount (`/mnt/base-us`, the ext4
    /// partition under the Kindle's FUSE `/mnt/us`). KOReader can name
    /// folders through it; [`on_storage`] spells them under `storage`.
    pub storage_alias: Option<PathBuf>,
    /// The root that release components install relative to; None in the
    /// simulator and in unit tests (also those built for the Kindle, which
    /// must not touch its real state).
    pub install_root: Option<PathBuf>,
    /// The library folders before the user changes them.
    pub library_folders: Vec<PathBuf>,
    /// Folders of `storage` that belong to the device or to apps, lowercase:
    /// the library scan and setup's discovery skip them when a library folder
    /// is the storage root itself (`library::discovery::is_app_folder`).
    /// Elsewhere such names are ordinary folders, as the Kindle's are on a
    /// Kobo, whose library is the whole storage.
    pub app_folders: &'static [&'static str],
    /// The folder picker never goes above `browse_root` and starts at
    /// `browse_start`.
    pub browse_root: PathBuf,
    pub browse_start: PathBuf,
    /// Verso's data folder.
    pub data: PathBuf,
    /// Word-form packs.
    pub wordforms: PathBuf,
    /// Downloaded dictionary packs, one folder each, outside `data` so
    /// backups stay small (they can be downloaded again).
    pub dictionary_downloads: PathBuf,
    /// crengine's CSS files and `hyph/` patterns.
    pub engine_data: PathBuf,
    /// crengine's document cache.
    pub cache: PathBuf,
    /// Folders scanned for fonts.
    pub font_dirs: Vec<PathBuf>,
    /// The folder in `font_dirs` whose subfolders are font packs, installed
    /// from Settings → Updates & downloads → Downloads as
    /// `verso/fonts/<pack>/`: each is scanned too. Only Verso's own folder:
    /// subfolders of the user's `/mnt/us/fonts` would register fonts nobody
    /// set up and lay every book out again.
    pub font_packs: Option<PathBuf>,
    /// The device's own font folder in `font_dirs`: the font menus list
    /// only the fonts from it they know (`screens::text_sheet`).
    pub system_fonts: Option<PathBuf>,
    /// The Scripts download's folder (`fonts-scripts`): the interface falls
    /// back to it for scripts the Kindle lacks, and the font menus list its
    /// fonts only over a book in their script.
    pub script_fonts: Option<PathBuf>,
    /// KOReader's folder, where it would be installed; None where there is
    /// no KOReader to import from (the simulator).
    pub koreader: Option<PathBuf>,
    /// The device store's own book folder, whose extensionless books Verso
    /// shows as read-only EPUBs: the Kobo's `.kobo/kepub`. None where the
    /// device has no such store.
    pub store_books: Option<PathBuf>,
    /// Scratch files that must not outlive a reboot (crash markers).
    pub temp: PathBuf,
    /// The user's sleep pictures, and the copies prepared for the screen.
    pub sleep: PathBuf,
    pub sleep_cache: PathBuf,
}

impl DevicePaths {
    /// Verso's own folder on a device (`/mnt/us/verso`, `.adds/verso`):
    /// the one above `data`, holding the binary, `bin/`, `tools/` and
    /// `ssh/`.
    pub fn app(&self) -> &Path {
        self.data.parent().unwrap_or(&self.data)
    }
}

/// This device's folders.
pub fn paths() -> &'static DevicePaths {
    static PATHS: LazyLock<DevicePaths> = LazyLock::new(device);
    &PATHS
}

#[cfg(feature = "kobo")]
fn device() -> DevicePaths {
    let mut paths = kobo(Path::new("/mnt/onboard"));
    // Unit tests built for the Kobo must not touch its real state.
    if cfg!(test) {
        paths.install_root = None;
    }
    paths
}

/// The Kobo's folders on its storage at `onboard`. Verso keeps everything in
/// `.adds/verso`, the usual place for apps (KOReader is in `.adds/koreader`);
/// the library is the whole storage, whose dot folders the scan skips.
/// Components install relative to `.adds`, so `verso/` is that folder.
#[cfg(any(feature = "kobo", test))]
pub(crate) fn kobo(onboard: &Path) -> DevicePaths {
    let adds = onboard.join(".adds");
    let verso = adds.join("verso");
    DevicePaths {
        storage: Some(onboard.into()),
        storage_alias: None,
        install_root: Some(adds.clone()),
        library_folders: vec![onboard.into()],
        // Its apps keep to dot folders, which the scan skips anyway.
        app_folders: &["fonts", "lost+found"],
        browse_root: onboard.into(),
        browse_start: onboard.into(),
        data: verso.join("data"),
        wordforms: verso.join("wordforms"),
        dictionary_downloads: verso.join("dictionaries"),
        engine_data: verso.join("data/cre"),
        cache: verso.join("cache"),
        // Kobo's own folder for sideloaded fonts.
        font_dirs: vec![verso.join("fonts"), onboard.join("fonts")],
        font_packs: Some(verso.join("fonts")),
        // No system font folder in `font_dirs` on the Kobo.
        system_fonts: None,
        script_fonts: Some(verso.join("fonts/scripts")),
        koreader: Some(adds.join("koreader")),
        store_books: Some(onboard.join(".kobo/kepub")),
        temp: "/tmp".into(),
        sleep: verso.join("sleep"),
        sleep_cache: verso.join("cache/sleep"),
    }
}

/// The Kindle's own and its apps' folders in `/mnt/us`.
#[cfg(not(feature = "kobo"))]
const KINDLE_APP_FOLDERS: [&str; 12] = [
    "system",
    "extensions",
    "koreader",
    "verso",
    "fonts",
    "audible",
    "voice",
    "screenshots",
    "lost+found",
    "mrpackages",
    "libkh",
    // KPM's database and unpacked packages, Verso's guide and licenses among them.
    "kmc",
];

#[cfg(feature = "kindle")]
fn device() -> DevicePaths {
    let us = Path::new("/mnt/us");
    DevicePaths {
        storage: Some(us.into()),
        storage_alias: Some("/mnt/base-us".into()),
        install_root: (!cfg!(test)).then(|| us.into()),
        library_folders: vec![us.join("documents")],
        app_folders: &KINDLE_APP_FOLDERS,
        browse_root: us.into(),
        browse_start: us.into(),
        data: us.join("verso/data"),
        wordforms: us.join("verso/wordforms"),
        dictionary_downloads: us.join("verso/dictionaries"),
        engine_data: us.join("verso/data/cre"),
        cache: us.join("verso/cache"),
        font_dirs: vec![us.join("verso/fonts"), "/usr/java/lib/fonts".into(), us.join("fonts")],
        font_packs: Some(us.join("verso/fonts")),
        system_fonts: Some("/usr/java/lib/fonts".into()),
        script_fonts: Some(us.join("verso/fonts/scripts")),
        koreader: Some(us.join("koreader")),
        store_books: None,
        temp: "/tmp".into(),
        sleep: us.join("verso/sleep"),
        sleep_cache: us.join("verso/cache/sleep"),
    }
}

#[cfg(feature = "desktop")]
fn device() -> DevicePaths {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let storage = std::env::var_os("VERSO_STORAGE").map(|s| {
        let p = PathBuf::from(s);
        let abs = if p.is_relative() { std::env::current_dir().map_or(p.clone(), |cwd| cwd.join(&p)) } else { p };
        verso_core::library::collections::normalize(&abs)
    });
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.clone().unwrap_or_default().join(".local/share"));
    // Older simulators used `verso`, which is the desktop app's folder. Refuse
    // to start a new library while their data is still there.
    let old = data_home.join("verso");
    if !cfg!(test)
        && std::env::var_os("VERSO_DATA").is_none()
        && !data_home.join("verso-sim").exists()
        && (data_home.join("verso-sim.migrating").exists()
            || (!old.join(".desktop").exists()
                // The desktop app counts the same names as not the simulator's.
                && std::fs::read_dir(&old).is_ok_and(|items| {
                    items.flatten().any(|item| {
                        !matches!(item.file_name().to_str(), Some("android-symbols" | ".instance" | ".DS_Store"))
                    })
                })))
    {
        // The files go to `verso-sim.migrating` first, and it is renamed only
        // once nothing is left behind: until then this check stops the start,
        // and running the command again goes on from where it stopped.
        let to = data_home.join("verso-sim");
        let quote = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', r"'\''"));
        let (from, staging, published) = (quote(&old), quote(&data_home.join("verso-sim.migrating")), quote(&to));
        // `-H`: a `verso` that is a symlink is followed, as the check above does.
        let left = format!("find -H {from} -mindepth 1 -maxdepth 1 ! -name android-symbols ! -name .instance");
        eprintln!(
            "The simulator's data moved to {to}. Close any older simulator, then move yours once:\n\
             mkdir -p {staging} && {{ [ ! -d {from} ] || {left} -exec mv {{}} {staging}/ \\; ; }} \
             && ! {left} 2>/dev/null | grep -q . && mv {staging} {published}",
            to = to.display()
        );
        std::process::exit(1);
    }
    DevicePaths {
        library_folders: vec![storage.as_ref().map_or_else(|| repo.join("testbooks"), |s| s.join("documents"))],
        storage,
        storage_alias: None,
        install_root: None,
        // `$VERSO_STORAGE` plays the Kindle's storage.
        app_folders: &KINDLE_APP_FOLDERS,
        browse_root: "/".into(),
        browse_start: home.unwrap_or_else(|| "/".into()),
        data: data_home.join("verso-sim"),
        // The packs `scripts/build-wordforms.sh` writes.
        wordforms: repo.join("target/wordforms"),
        dictionary_downloads: data_home.join("verso-dictionaries"),
        engine_data: repo.join("third_party/crengine/cr3gui/data"),
        cache: std::env::temp_dir().join("verso-cache"),
        font_dirs: vec![
            repo.join("assets/fonts"),
            repo.join("assets/fonts/sim-scripts"),
            repo.join("assets/font-packs/scripts"),
            "/usr/share/fonts/liberation-serif-fonts".into(),
            "/usr/share/fonts/liberation-mono-fonts".into(),
        ],
        font_packs: None,
        // Stand-ins for the Kindle's script fonts, under the same names.
        system_fonts: Some(repo.join("assets/fonts/sim-scripts")),
        script_fonts: Some(repo.join("assets/font-packs/scripts")),
        koreader: None,
        store_books: None,
        temp: std::env::temp_dir().join("verso-simulator"),
        // Inside Verso's own folders, not loose in the XDG data folder.
        sleep: data_home.join("verso-sim/sleep"),
        sleep_cache: std::env::temp_dir().join("verso-cache/sleep"),
    }
}

/// What the core gets of [`paths`], with the development overrides
/// (`VERSO_DATA`, `VERSO_WORDFORMS`, `VERSO_FONT_DIRS`, `VERSO_FONT_FACE`,
/// `VERSO_CACHE`, `VERSO_KOREADER`, `VERSO_STORE_BOOKS`,
/// `VERSO_UPDATE_MARGIN`) applied.
pub fn core_paths() -> CorePaths {
    let paths = paths();
    let overridden = std::env::var_os("VERSO_DATA").map(PathBuf::from);
    let dictionary_downloads = match &overridden {
        Some(data) => data.parent().unwrap_or(data).join("dictionaries"),
        None => paths.dictionary_downloads.clone(),
    };
    let (font_dirs, font_packs) = match std::env::var("VERSO_FONT_DIRS") {
        Ok(dirs) => (dirs.split(':').filter(|dir| !dir.is_empty()).map(PathBuf::from).collect(), None),
        Err(_) => (paths.font_dirs.clone(), paths.font_packs.clone()),
    };
    let cache = std::env::var_os("VERSO_CACHE").map(PathBuf::from).unwrap_or_else(|| paths.cache.clone());
    let font_face = std::env::var("VERSO_FONT_FACE").unwrap_or_else(|_| "Literata".into());
    let koreader = std::env::var_os("VERSO_KOREADER").map(PathBuf::from).or_else(|| paths.koreader.clone());
    let store_books = std::env::var_os("VERSO_STORE_BOOKS").map(PathBuf::from).or_else(|| paths.store_books.clone());
    let space_margin = crate::update::download::space_margin();
    CorePaths {
        storage: paths.storage.clone(),
        storage_alias: paths.storage_alias.clone(),
        app_folders: paths.app_folders,
        store_books,
        imports: None,
        library_folders: paths.library_folders.clone(),
        data: overridden.unwrap_or_else(|| paths.data.clone()),
        wordforms: std::env::var_os("VERSO_WORDFORMS").map_or_else(|| paths.wordforms.clone(), PathBuf::from),
        dictionary_downloads,
        engine_data: paths.engine_data.clone(),
        cache,
        font_dirs,
        font_files: Vec::new(),
        font_face,
        fallback_face: None,
        font_packs,
        koreader,
        space_margin,
        sync_storage,
        free_space: crate::update::download::free_space,
    }
}

/// A `Store` on this device's folders.
pub fn open_store() -> Store {
    let core = core_paths();
    let (pictures, cache) = match std::env::var_os("VERSO_DATA") {
        Some(_) => beside(&core.data),
        None => (paths().sleep.clone(), paths().sleep_cache.clone()),
    };
    Store::new(core, pictures, cache)
}

/// Sleep picture folders beside a data folder, as on the Kindle
/// (`verso/data` → `verso/sleep`, `verso/cache/sleep`).
fn beside(root: &Path) -> (PathBuf, PathBuf) {
    let up = root.parent().unwrap_or(root);
    (up.join("sleep"), up.join("cache").join("sleep"))
}

/// [`CorePaths::on_storage`] for this device.
pub fn on_storage(path: &Path) -> PathBuf {
    let p = paths();
    respelled(path, p.storage.as_deref(), p.storage_alias.as_deref())
}

/// Flushes data written under `dir` to its storage. On the Kindle,
/// `syncfs(fd)` on FUSE is a no-op on Linux < 5.13 (PW4 4.1, Oasis 3 /
/// PW5 4.9) and whenever Amazon's FUSE daemon omits `FUSE_SYNCFS`, so
/// `sync(2)` flushes the backing filesystem. On Linux desktop, `syncfs(dir)`
/// avoids syncing unrelated host disks.
pub fn sync_storage(dir: &Path) -> std::io::Result<()> {
    #[cfg(all(feature = "desktop", target_os = "linux"))]
    {
        use std::os::fd::AsRawFd;
        let folder = std::fs::File::open(dir)?;
        // SAFETY: folder is a valid open file descriptor for the duration of the call.
        if unsafe { libc::syncfs(folder.as_raw_fd()) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(not(all(feature = "desktop", target_os = "linux")))]
    {
        let _ = dir;
        // SAFETY: sync(2) takes no arguments and cannot fail.
        unsafe { libc::sync() };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kobo_keeps_verso_in_its_app_folder_and_reads_books_from_all_storage() {
        let onboard = Path::new("/mnt/onboard");
        let p = kobo(onboard);
        assert_eq!(p.storage.as_deref(), Some(onboard));
        assert_eq!(p.library_folders, [onboard]);
        assert!(!p.app_folders.contains(&"extensions"), "the Kindle's folder names are the user's on a Kobo");
        assert_eq!((p.browse_root.as_path(), p.browse_start.as_path()), (onboard, onboard));
        let verso = Path::new("/mnt/onboard/.adds/verso");
        for dir in [&p.data, &p.wordforms, &p.dictionary_downloads, &p.engine_data, &p.cache, &p.sleep, &p.sleep_cache]
        {
            assert!(dir.starts_with(verso), "{}", dir.display());
        }
        assert_eq!(p.font_packs.as_deref(), Some(verso.join("fonts").as_path()));
        assert_eq!(p.koreader.as_deref(), Some(Path::new("/mnt/onboard/.adds/koreader")));
        assert_eq!(p.store_books.as_deref(), Some(Path::new("/mnt/onboard/.kobo/kepub")));
        assert_eq!(p.install_root.as_deref(), Some(Path::new("/mnt/onboard/.adds")));
        assert_eq!(p.app(), verso, "components installed to verso/ are Verso's folder");
    }
}
