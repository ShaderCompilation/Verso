//! Phone logging: Rust's `log` records go to `<data>/verso.log` and, on
//! Android, to logcat under the `Verso` tag. The Kotlin side appends its own
//! lines to the same file. One append handle is opened in `init` and kept
//! for the process; Kotlin rotates the file before the Rust App opens.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, Once};
use std::time::{SystemTime, UNIX_EPOCH};

use log::{LevelFilter, Log, Metadata, Record};

static LOG_FILE: Mutex<Option<File>> = Mutex::new(None);
static INSTALL: Once = Once::new();

struct PhoneLogger;

impl Log for PhoneLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!("{} {:<5} {}: {}", timestamp_millis(), record.level(), record.target(), record.args());
        {
            let mut log_file = LOG_FILE.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(file) = log_file.as_mut() {
                let _ = writeln!(file, "{line}");
            }
        }
        #[cfg(target_os = "android")]
        android::logcat(record.level(), &line);
    }

    fn flush(&self) {}
}

/// Opens `data_dir/verso.log` for appending and installs the process logger.
pub(crate) fn init(data_dir: &Path) {
    let path = data_dir.join("verso.log");
    let file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok();
    *LOG_FILE.lock().unwrap_or_else(|e| e.into_inner()) = file;
    log::set_max_level(if cfg!(debug_assertions) { LevelFilter::Debug } else { LevelFilter::Info });
    INSTALL.call_once(|| {
        let _ = log::set_boxed_logger(Box::new(PhoneLogger));
        // A worker thread's panic would otherwise reach only stderr, which
        // Android discards (the Kindle's launcher keeps stderr in verso.log).
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            log::error!("thread {} {info}", thread.name().unwrap_or("unnamed"));
            previous(info);
        }));
    });
}

fn timestamp_millis() -> String {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = elapsed.as_secs() as i64;
    let millis = elapsed.subsec_millis();
    let days = secs.div_euclid(86_400);
    let day_secs = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        day_secs / 3600,
        (day_secs % 3600) / 60,
        day_secs % 60
    )
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(target_os = "android")]
mod android {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int};

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    pub(super) fn logcat(level: log::Level, line: &str) {
        let prio: c_int = match level {
            log::Level::Error => 6,
            log::Level::Warn => 5,
            log::Level::Info => 4,
            log::Level::Debug => 3,
            log::Level::Trace => 2,
        };
        let text = CString::new(line.replace('\0', " ")).unwrap_or_default();
        // SAFETY: the tag and text are valid NUL-terminated strings for this call.
        unsafe {
            __android_log_write(prio, c"Verso".as_ptr(), text.as_ptr());
        }
    }
}
