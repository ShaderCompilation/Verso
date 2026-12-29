//! One replaceable file per book. Notes reads just the first line (track
//! names and lengths), never the cues or a linked book's bytes.
use super::*;
use crate::lock::MutexExt;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;
#[cfg(windows)]
use windows_sys::Win32::{Foundation::GENERIC_READ, Storage::FileSystem::FILE_WRITE_ATTRIBUTES};

const LIMIT: u64 = 64 << 20;
static WRITES: Mutex<()> = Mutex::new(());

pub(super) struct Cache(PathBuf);

impl Cache {
    pub(super) fn new(root: &Path, id: &str) -> Self {
        Self(root.join("smil").join(format!("{}.v1", crate::annotations::digest(id.as_bytes()))))
    }

    pub(super) fn header(&self, stamp: &Stamp) -> Option<(Vec<ZipTrack>, BufReader<File>)> {
        let mut options = File::options();
        options.read(true);
        // Dating a file below is a write there.
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::access_mode(&mut options, GENERIC_READ | FILE_WRITE_ATTRIBUTES);
        let file = options.open(&self.0).ok()?;
        if file.metadata().ok()?.len() > LIMIT {
            return None;
        }
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        reader.read_until(b'\n', &mut line).ok()?;
        let (saved, tracks): (Stamp, Vec<ZipTrack>) = serde_json::from_slice(&line).ok()?;
        if &saved != stamp
            || tracks.is_empty()
            || tracks.len() > MAX_CUES
            || tracks.iter().any(|t| !t.valid_range(stamp.size) || t.duration_ms > MAX_MS)
        {
            return None;
        }
        let _ = reader.get_ref().set_modified(SystemTime::now());
        Some((tracks, reader))
    }

    pub(super) fn read(&self, stamp: &Stamp) -> Option<SmilTimeline> {
        let (tracks, reader) = self.header(stamp)?;
        let cues: Vec<Cue> = serde_json::from_reader(reader).ok()?;
        if cues.is_empty() || cues.len() > MAX_CUES {
            return None;
        }
        let mut durations = vec![None; tracks.len()];
        for cue in &cues {
            if !valid_clip(cue.begin_ms, cue.end_ms) {
                return None;
            }
            *durations.get_mut(cue.track)? = Some(cue.end_ms.unwrap_or_default());
        }
        if tracks.iter().zip(durations).any(|(track, end)| Some(track.duration_ms) != end) {
            return None;
        }
        Some(SmilTimeline { tracks, cues, ..Default::default() })
    }

    pub(super) fn write(&self, stamp: &Stamp, timeline: &SmilTimeline) -> Result<()> {
        let mut bytes = serde_json::to_vec(&(stamp, &timeline.tracks))?;
        bytes.push(b'\n');
        serde_json::to_writer(&mut bytes, &timeline.cues)?;
        if bytes.len() as u64 <= LIMIT {
            let _guard = WRITES.lock_unpoisoned();
            crate::store::atomic_bytes(&self.0, &bytes)?;
            trim(self.0.parent().unwrap(), LIMIT)?;
        }
        Ok(())
    }
}

pub(crate) fn cached_tracks(root: &Path, book: &Book) -> Vec<ZipTrack> {
    Cache::new(root, &book.id).header(&book.stamp).map(|(tracks, _)| tracks).unwrap_or_default()
}

pub(super) fn trim(dir: &Path, limit: u64) -> Result<()> {
    let mut files = Vec::new();
    let mut total = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let meta = entry.metadata()?;
        total += meta.len();
        files.push((meta.modified()?, entry.path(), meta.len()));
    }
    files.sort_unstable();
    for (_, path, size) in files {
        if total <= limit {
            break;
        }
        fs::remove_file(path)?;
        total -= size;
    }
    Ok(())
}
