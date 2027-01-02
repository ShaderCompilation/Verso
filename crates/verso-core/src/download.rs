//! Generic download helpers shared by the core's downloaders: battery and
//! space limits, progress pacing, archive addresses and free-space probes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Updating needs this much battery, or a charger.
pub const MIN_BATTERY: u8 = 20;
/// Free space kept on top of the archives and their unpacked files.
pub const SPACE_MARGIN: u64 = 20_000_000;

/// Paces download progress for e-ink. A progress line redrawn per percent
/// changes faster than a partial refresh finishes on a fast connection: the
/// digits blur, and on i.MX overlapping refreshes leave old digits showing
/// through. So a download publishes its first and last bytes, and otherwise
/// at most once per [`Pacer::INTERVAL`].
#[derive(Debug, Default)]
pub struct Pacer {
    last: Option<Instant>,
}

impl Pacer {
    pub const INTERVAL: Duration = Duration::from_secs(1);

    /// Whether to publish now: `Some((done, total))` for download progress,
    /// `None` for any other step (always published; the next download
    /// starts afresh).
    pub fn due(&mut self, progress: Option<(u64, u64)>, now: Instant) -> bool {
        let due = match progress {
            None => {
                self.last = None;
                return true;
            }
            Some((done, total)) => {
                // A total of 0 is an unknown length, not a finished download:
                // done >= 0 would publish every chunk.
                (total > 0 && done >= total) || self.last.is_none_or(|last| now.duration_since(last) >= Self::INTERVAL)
            }
        };
        if due {
            self.last = Some(now);
        }
        due
    }
}

/// An archive's address: relative to the folder the manifest was requested
/// from (not where a redirect led), unless it is a full address.
pub fn archive_url(manifest_url: &str, archive: &str) -> String {
    if archive.contains("://") {
        return archive.to_owned();
    }
    let base = manifest_url.rfind('/').map_or(manifest_url, |i| &manifest_url[..=i]);
    format!("{base}{archive}")
}

/// Removes everything in the download folder except `keep`.
pub fn forget_other_downloads(dir: &Path, keep: &[PathBuf]) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if !keep.contains(&path) {
            let removed = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
            if let Err(e) = removed {
                log::warn!("removing {}: {e}", path.display());
            }
        }
    }
}

/// Bytes an unprivileged writer can use on the filesystem holding `path`.
pub fn free_space(path: &Path) -> io::Result<u64> {
    space(path).map(|(free, _)| free)
}

/// Free and total bytes on the filesystem holding `path`, for the About
/// page. `free` matches [`free_space`]: what an unprivileged writer can use,
/// which is less than the unused total because of the reserved blocks.
/// Walks up to the nearest existing ancestor, so a folder Verso has not
/// created yet still reports its filesystem rather than failing.
pub fn storage_space(path: &Path) -> io::Result<(u64, u64)> {
    let mut probe = path;
    let target = loop {
        if probe.exists() {
            break probe;
        }
        match probe.parent() {
            Some(parent) => probe = parent,
            None => return Err(io::Error::new(io::ErrorKind::NotFound, "no existing ancestor")),
        }
    };
    space(target)
}

/// Bytes an unprivileged writer can use, and all bytes, on the filesystem
/// holding `path`, which exists.
#[cfg(unix)]
fn space(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a valid C string and `stat` a writable statvfs.
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // Cast each field before multiplying: they are u32 on 32-bit ARM, where
    // blocks * frsize overflows a Kindle-sized card otherwise.
    #[allow(clippy::unnecessary_cast)]
    let (free, total) = (stat.f_bavail as u64 * stat.f_frsize as u64, stat.f_blocks as u64 * stat.f_frsize as u64);
    Ok((free, total))
}
#[cfg(windows)]
use crate::disk::space;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_total_is_unknown_length_not_a_finished_download() {
        let mut p = Pacer::default();
        let now = Instant::now();
        assert!(p.due(Some((10, 0)), now), "the first chunk publishes");
        assert!(!p.due(Some((20, 0)), now), "done >= 0 must not publish per chunk");
        assert!(p.due(Some((20, 0)), now + Pacer::INTERVAL), "the interval still publishes");
        assert!(p.due(Some((5, 5)), now + Pacer::INTERVAL), "a stated total publishes at done >= total");
    }

    #[test]
    fn space_is_that_of_the_drive_holding_a_path() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Книга");
        std::fs::write(&file, b"book").unwrap();
        // Of a file, and of a folder that is still to be made.
        for path in [&file, &dir.path().join("new/folder")] {
            let (free, total) = storage_space(path).unwrap();
            assert!(0 < free && free <= total, "{free} of {total}");
        }
        assert!(free_space(&dir.path().join("new")).is_err());
    }
}
