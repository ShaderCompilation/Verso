//! File calls and path rules that Unix and Windows see differently, under one
//! name for the rest of the core. On Unix each is the plain standard call or
//! comparison.
//!
//! On Windows a path is kept and saved as the user knows it (`C:\Books\Dune.epub`):
//! [`real`] takes off the `\\?\` that `canonicalize` adds, and the standard
//! library adds it back by itself for a path over 260 characters. Two names
//! there never differ by case alone, so whether a path is inside a folder is
//! asked with [`within`] or [`tail`], never by comparing text.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long [`retrying`] waits after each refusal, about 0.4 s in all.
const PAUSES: [u64; 7] = [2, 5, 10, 25, 50, 100, 200];

/// Where `path` leads, links resolved.
pub fn real(path: &Path) -> io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    #[cfg(windows)]
    let real = windows::plain(&real).into_owned();
    Ok(real)
}

/// Whether `path` is `folder` or inside it.
pub fn within(path: &Path, folder: &Path) -> bool {
    tail(path, folder).is_some()
}

/// Whether two paths are spelled alike, as the system compares names.
pub fn same(a: &Path, b: &Path) -> bool {
    tail(a, b).is_some_and(|rest| rest.as_os_str().is_empty())
}

/// The part of `path` below `folder`, empty for the folder itself; None
/// outside it.
pub fn tail<'a>(path: &'a Path, folder: &Path) -> Option<&'a Path> {
    let rest = path.strip_prefix(folder).ok();
    #[cfg(windows)]
    let rest = rest.or_else(|| windows::tail(path, folder));
    rest
}

/// Renames `from` over whatever `to` is, in one step: a reader finds the old
/// file or the new one.
pub fn replace(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    return windows::replace(from, to);
    #[cfg(not(windows))]
    retrying(|| std::fs::rename(from, to))
}

/// `call`, repeated for a moment while another program has the file open. A
/// virus scanner or indexer on Windows opens new files in a way that keeps
/// them from being renamed; nothing does on Unix.
pub(crate) fn retrying<T>(mut call: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for pause in PAUSES {
        match call() {
            Err(e) if is_busy(&e) => std::thread::sleep(Duration::from_millis(pause)),
            done => return done,
        }
    }
    call()
}

/// ERROR_ACCESS_DENIED (which a file open elsewhere can also give),
/// ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION.
fn is_busy(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Whether Windows keeps `name`, a name without separators, as it is. It
/// drops dots and spaces from the end, opens a device for some names, and
/// takes what follows a colon for a stream inside the file.
#[cfg(any(windows, test))]
pub(crate) fn keeps_name(name: &str) -> bool {
    !name.ends_with(['.', ' ']) && !name.contains(':') && !is_device_name(name)
}

/// Whether `name` is a device on Windows in every folder, whatever its case
/// and extension: `CON`, `nul.epub`, `Com1 .txt`.
#[cfg(any(windows, test))]
pub(crate) fn is_device_name(name: &str) -> bool {
    let base = name.split(['.', ':']).next().unwrap_or(name).trim_end_matches(' ').to_ascii_uppercase();
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&base.as_str()) {
        return true;
    }
    let port = base.strip_prefix("COM").or_else(|| base.strip_prefix("LPT"));
    let mut number = port.unwrap_or_default().chars();
    matches!((number.next(), number.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
}

/// `name` for a new file or folder, changed only on Windows and there only
/// when it is a device's.
pub(crate) fn not_a_device(name: String) -> String {
    #[cfg(windows)]
    if is_device_name(&name) {
        return format!("_{name}");
    }
    name
}

#[cfg(windows)]
pub(crate) use windows::{deleted, identity, plain, rename_new, space};

#[cfg(windows)]
mod windows {
    use super::{is_device_name, retrying};
    use std::borrow::Cow;
    use std::ffi::{OsStr, OsString};
    use std::fs::File;
    use std::io;
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
    use std::path::{Component, Path, PathBuf, Prefix};
    use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_STANDARD_INFO,
        FileStandardInfo, GetDiskFreeSpaceExW, GetFileInformationByHandle, GetFileInformationByHandleEx, MoveFileExW,
    };

    /// `path` without `\\?\`, unless a name in it means something else then.
    pub fn plain(path: &Path) -> Cow<'_, Path> {
        let mut parts = path.components();
        let Some(Component::Prefix(prefix)) = parts.next() else { return Cow::Borrowed(path) };
        let mut plain = match prefix.kind() {
            Prefix::VerbatimDisk(letter) => OsString::from(format!("{}:", char::from(letter))),
            Prefix::VerbatimUNC(server, share) => unc(server, share),
            _ => return Cow::Borrowed(path),
        };
        let changes = |name: &OsStr| {
            let name = name.to_string_lossy();
            name.ends_with(['.', ' ']) || is_device_name(&name)
        };
        let rest = parts.as_path();
        if rest.components().any(|c| matches!(c, Component::Normal(name) if changes(name))) {
            return Cow::Borrowed(path);
        }
        plain.push(rest);
        Cow::Owned(PathBuf::from(plain))
    }

    fn unc(server: &OsStr, share: &OsStr) -> OsString {
        let mut unc = OsString::from(r"\\");
        unc.push(server);
        unc.push(r"\");
        unc.push(share);
        unc
    }

    pub fn tail<'a>(path: &'a Path, folder: &Path) -> Option<&'a Path> {
        let mut rest = path.components();
        for part in folder.components() {
            if !same_part(rest.next()?, part) {
                return None;
            }
        }
        // `\\?\UNC\nas\books` has no root of its own, but `\\nas\books\Dune.epub`
        // has one after the share.
        let mut below = rest.clone();
        if below.next() == Some(Component::RootDir) {
            rest = below;
        }
        Some(rest.as_path())
    }

    fn same_part(a: Component, b: Component) -> bool {
        match (a, b) {
            (Component::Prefix(a), Component::Prefix(b)) => match (a.kind(), b.kind()) {
                (Prefix::Disk(a) | Prefix::VerbatimDisk(a), Prefix::Disk(b) | Prefix::VerbatimDisk(b)) => {
                    a.eq_ignore_ascii_case(&b)
                }
                (
                    Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share),
                    Prefix::UNC(server_b, share_b) | Prefix::VerbatimUNC(server_b, share_b),
                ) => same_name(server, server_b) && same_name(share, share_b),
                (a, b) => a == b,
            },
            (Component::Normal(a), Component::Normal(b)) => same_name(a, b),
            (a, b) => a == b,
        }
    }

    /// Compares names as the file system does, without case or language.
    fn same_name(a: &OsStr, b: &OsStr) -> bool {
        if a == b {
            return true;
        }
        let (a, b): (Vec<u16>, Vec<u16>) = (a.encode_wide().collect(), b.encode_wide().collect());
        let (Ok(a_len), Ok(b_len)) = (i32::try_from(a.len()), i32::try_from(b.len())) else { return false };
        // SAFETY: both pointers are valid for the lengths given with them.
        unsafe { CompareStringOrdinal(a.as_ptr(), a_len, b.as_ptr(), b_len, 1) == CSTR_EQUAL }
    }

    /// `path` for a system call, NUL-terminated and, as the standard library
    /// does for its own calls, free of the 260-character limit.
    fn wide(path: &Path) -> io::Result<Vec<u16>> {
        let full = std::path::absolute(path)?;
        let text: Vec<u16> = full.as_os_str().encode_wide().collect();
        let (prefix, rest) = match full.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(_) => (r"\\?\", &text[..]),
                // `\\server\share` goes on after its two separators.
                Prefix::UNC(..) => (r"\\?\UNC\", &text[2..]),
                _ => ("", &text[..]),
            },
            _ => ("", &text[..]),
        };
        let mut wide: Vec<u16> = prefix.encode_utf16().chain(rest.iter().copied()).collect();
        if wide.contains(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        wide.push(0);
        Ok(wide)
    }

    /// Windows also refuses to rename over a read-only file, with the same
    /// error as for one in use. Such a file is made writable at once, and
    /// read-only again if it can't be replaced after all.
    #[allow(clippy::permissions_set_readonly_false)] // it means one attribute here
    pub fn replace(from: &Path, to: &Path) -> io::Result<()> {
        let mut read_only = None;
        let done = retrying(|| {
            let refused = match std::fs::rename(from, to) {
                Err(e) if e.raw_os_error() == Some(5) && read_only.is_none() => e,
                done => return done,
            };
            let Ok(meta) = std::fs::symlink_metadata(to) else { return Err(refused) };
            let mut permissions = meta.permissions();
            if !meta.is_file() || !permissions.readonly() {
                return Err(refused);
            }
            permissions.set_readonly(false);
            if std::fs::set_permissions(to, permissions).is_err() {
                return Err(refused);
            }
            read_only = Some(meta.permissions());
            std::fs::rename(from, to)
        });
        if let (Err(_), Some(before)) = (&done, read_only) {
            let _ = std::fs::set_permissions(to, before);
        }
        done
    }

    /// Renames `from` to `to`, failing with `AlreadyExists` when something else
    /// has that name. A change of case alone is a rename to a free name.
    pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (wide(from)?, wide(to)?);
        // SAFETY: both strings end in NUL and outlive the call. Without flags
        // it neither replaces a file nor copies one to another drive.
        retrying(|| match unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } {
            0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        })
    }

    /// The volume and number of the file or folder at `path` itself: the same
    /// for every spelling of its name.
    pub fn identity(path: &Path) -> io::Result<(u32, u64)> {
        let file = File::options()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: an open handle and a structure the call fills.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((info.dwVolumeSerialNumber, u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow)))
    }

    /// Whether the open `file` has no name left, or loses it on closing.
    pub fn deleted(file: &File) -> bool {
        let mut info = FILE_STANDARD_INFO::default();
        // SAFETY: an open handle, and a structure of the size and kind asked for.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileStandardInfo,
                (&raw mut info).cast(),
                size_of::<FILE_STANDARD_INFO>() as u32,
            )
        };
        ok != 0 && (info.DeletePending || info.NumberOfLinks == 0)
    }

    /// Free bytes for this user, whose quota may be smaller than the drive,
    /// and all bytes on the drive that holds `path`.
    pub fn space(path: &Path) -> io::Result<(u64, u64)> {
        // The call takes folders only.
        let folder = if path.is_file() { path.parent().unwrap_or(path) } else { path };
        let folder = wide(folder)?;
        let (mut free, mut total) = (0, 0);
        // SAFETY: the string ends in NUL; the numbers outlive the call.
        match unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) } {
            0 => Err(io::Error::last_os_error()),
            _ => Ok((free, total)),
        }
    }
}

/// What tests across the core need done differently on each system.
#[cfg(test)]
pub(crate) mod testing {
    use std::io;
    use std::path::Path;

    /// Makes `link` lead to `original`, which exists: Windows has one kind of
    /// link for files and one for folders. It lets only administrators and
    /// its developer mode make them.
    pub fn symlink(original: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(original, link);
        #[cfg(windows)]
        if original.as_ref().is_dir() {
            std::os::windows::fs::symlink_dir(original, link)
        } else {
            std::os::windows::fs::symlink_file(original, link)
        }
    }

    /// The same for two paths, or one path at two times, when they name the
    /// same file. Keep the file open in between: numbers are given out again.
    pub fn file_id(path: &Path) -> (u64, u64) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let meta = std::fs::metadata(path).unwrap();
            (meta.dev(), meta.ino())
        }
        #[cfg(windows)]
        {
            let (volume, number) = super::identity(path).unwrap();
            (volume.into(), number)
        }
    }

    /// `path`, written with `/`, as the system writes it.
    pub fn native(path: &str) -> String {
        path.replace('/', std::path::MAIN_SEPARATOR_STR)
    }

    /// A new file whose unwritten stretches take no space, nor time to write.
    /// Only Windows has to be asked for that.
    pub fn sparse_file(path: &Path) -> std::fs::File {
        let file = std::fs::File::create(path).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use std::ptr::{null, null_mut};
            use windows_sys::Win32::System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_SPARSE};
            // SAFETY: an open handle; the call takes and gives no data. Where
            // it fails the file is only slower to write.
            unsafe {
                let mut given = 0;
                DeviceIoControl(
                    file.as_raw_handle(),
                    FSCTL_SET_SPARSE,
                    null(),
                    0,
                    null_mut(),
                    0,
                    &mut given,
                    null_mut(),
                );
            }
        }
        file
    }

    /// A file or folder others can't use until this is dropped.
    pub struct Locked {
        #[cfg(unix)]
        before: (std::path::PathBuf, std::fs::Permissions),
        #[cfg(windows)]
        _alone: std::fs::File,
    }

    /// Locks `path`: on Unix with `mode`, which doesn't stop root, and on
    /// Windows, where permissions are no mode, by opening it for itself alone.
    pub fn lock(path: &Path, mode: u32) -> Locked {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let before = std::fs::metadata(path).unwrap().permissions();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
            Locked { before: (path.to_owned(), before) }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
            let _ = mode;
            let mut options = std::fs::File::options();
            options.read(true).share_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
            Locked { _alone: super::retrying(|| options.open(path)).unwrap() }
        }
    }

    #[cfg(unix)]
    impl Drop for Locked {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.before.0, self.before.1.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_whatever_holds_it() {
        let dir = tempfile::tempdir().unwrap();
        let (new, old) = (dir.path().join("new"), dir.path().join("old"));
        let write = |text| {
            std::fs::write(&new, text).unwrap();
        };
        write("0");
        replace(&new, &old).unwrap();

        // A scanner has it to itself for a moment.
        write("1");
        let scanner = testing::lock(&old, 0o400);
        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                drop(scanner);
            });
            replace(&new, &old).unwrap();
        });
        assert_eq!(std::fs::read(&old).unwrap(), b"1");

        // A reader goes on with the file it opened.
        write("2");
        let mut reader = std::fs::File::open(&old).unwrap();
        replace(&new, &old).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"2");
        assert_eq!(io::read_to_string(&mut reader).unwrap(), "1");
        assert!(!new.exists());
    }

    #[test]
    fn a_read_only_file_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let (new, old) = (dir.path().join("new"), dir.path().join("old"));
        std::fs::write(&old, "1").unwrap();
        let mut permissions = std::fs::metadata(&old).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&old, permissions).unwrap();
        std::fs::write(&new, "2").unwrap();
        replace(&new, &old).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"2");
        assert!(!new.exists() && !std::fs::metadata(&old).unwrap().permissions().readonly());
    }

    #[test]
    fn a_folder_is_known_by_every_spelling_the_system_gives_it() {
        let dir = tempfile::tempdir().unwrap();
        let folder = real(dir.path()).unwrap().join("Книги");
        let book = folder.join("Sub/Dune.epub");
        assert_eq!(tail(&book, &folder), Some(Path::new("Sub/Dune.epub")));
        assert!(same(&folder, &folder.join("")) && within(&folder, &folder));
        assert!(!within(&folder, &book) && !within(&folder.with_file_name("Книги 2"), &folder));
        // Case tells names apart, except on Windows.
        let other = folder.with_file_name("КНИГИ");
        assert_eq!((within(&book, &other), same(&other, &folder)), (cfg!(windows), cfg!(windows)));
    }

    #[cfg(windows)]
    #[test]
    fn a_change_of_case_alone_is_a_rename_to_a_free_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("dune.epub"), b"book").unwrap();
        rename_new(&dir.path().join("dune.epub"), &dir.path().join("Dune.epub")).unwrap();
        let names = std::fs::read_dir(dir.path()).unwrap().map(|entry| entry.unwrap().file_name());
        assert_eq!(names.collect::<Vec<_>>(), ["Dune.epub"]);
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_are_kept_as_the_user_knows_them() {
        for (path, shown) in [
            (r"\\?\C:\Books\Dune.epub", r"C:\Books\Dune.epub"),
            (r"\\?\UNC\nas\books\Dune.epub", r"\\nas\books\Dune.epub"),
            (r"C:\Books", r"C:\Books"),
            // Without the prefix these are other files.
            (r"\\?\C:\Books\nul.epub", r"\\?\C:\Books\nul.epub"),
            (r"\\?\C:\Books \Dune.epub", r"\\?\C:\Books \Dune.epub"),
        ] {
            assert_eq!(plain(Path::new(path)).as_os_str(), shown, "{path}");
        }
        for (path, folder) in [
            (r"c:/books/Sub/Dune.epub", r"C:\Books\"),
            (r"\\?\C:\Books\Sub\Dune.epub", r"c:\BOOKS"),
            (r"\\NAS\Books\Sub\Dune.epub", r"\\?\UNC\nas\books"),
        ] {
            assert_eq!(tail(Path::new(path), Path::new(folder)), Some(Path::new(r"Sub\Dune.epub")), "{path}");
        }
        assert!(!within(Path::new(r"D:\Books\Dune.epub"), Path::new(r"C:\Books")));
    }

    #[test]
    fn names_windows_would_change_are_known() {
        for name in ["CON", "nul.epub", "Com1 .txt", "LPT9.tar.gz", "com¹", "aux"] {
            assert!(is_device_name(name) && !keeps_name(name), "{name}");
        }
        for name in ["Book.", "Book ", "01.mp3:stream"] {
            assert!(!keeps_name(name), "{name}");
        }
        for name in ["Console.epub", "COM.epub", "COM10", "_NUL.epub", "Null", ".hidden", "Том 1.epub"] {
            assert!(keeps_name(name), "{name}");
        }
    }
}
