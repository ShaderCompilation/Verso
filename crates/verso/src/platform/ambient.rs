//! The ambient light sensor on the Kindle, for auto brightness: probing it
//! at startup (`alsLux`, next to the frontlight read) and the `verso-ambient`
//! thread that follows it while auto brightness is on and the Kindle is
//! awake, sending lux readings to the UI thread through a channel and the
//! `Waker` (like `verso-motion`). Mapping lux to a level lives in the app.
//!
//! The thread polls powerd with a `lipc-get-prop` child (~29 ms), never
//! powerd's own `flAuto`: driving that would fight its state while the
//! framework is paused. Stopping sets a flag and doesn't join: a read in
//! flight finishes on its own and its result goes to the dropped receiver.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use super::Waker;

/// How often the reader follows the sensor while it runs.
pub const POLL: Duration = Duration::from_secs(5);
/// Readings in a row that fail before the reader gives up.
const MAX_FAILURES: u32 = 5;

/// A `lipc-get-prop` answer: the lux it reports, 0 included. `None` for an
/// error (`lipcErrNoSuchProperty` on a Kindle without a sensor) or junk.
pub fn parse_lux(out: &str) -> Option<u32> {
    out.trim().parse().ok()
}

/// Whether the `verso-ambient` reader should run: auto brightness on, the
/// startup probe found a sensor, and the Kindle awake. `sensor` is `None`
/// until the probe result lands.
pub fn should_run(on: bool, sensor: Option<bool>, awake: bool) -> bool {
    on && sensor.unwrap_or(false) && awake
}

/// One `alsLux` reading, off the UI thread (a `lipc-get-prop` child, ~29 ms).
pub fn read_lux() -> Option<u32> {
    let out = std::process::Command::new("lipc-get-prop").args(["com.lab126.powerd", "alsLux"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_lux(&String::from_utf8_lossy(&out.stdout))
}

/// The `verso-ambient` reader: reads at once, then every [`POLL`], sending
/// each reading. A failed read is logged once and skipped; [`MAX_FAILURES`]
/// in a row end the thread with a warning. `stop` ends it between reads
/// once the thread is unparked (the wait parks, so it costs no wakeups); a
/// read in flight finishes and its result goes to the dropped receiver.
/// `poll` is the interval between reads (so tests don't wait it out).
pub fn run(
    tx: Sender<u32>,
    waker: Waker,
    stop: Arc<AtomicBool>,
    poll: Duration,
    mut read: impl FnMut() -> Option<u32>,
) {
    let mut failures = 0;
    let mut logged = false;
    loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        match read() {
            Some(lux) => {
                failures = 0;
                logged = false;
                if tx.send(lux).is_err() {
                    // The receiver is gone (stopped, or the app is closing):
                    // nothing reads this any more.
                    return;
                }
                waker.wake();
            }
            None => {
                failures += 1;
                if !logged {
                    log::warn!("ambient: can't read alsLux; skipping");
                    logged = true;
                }
                if failures >= MAX_FAILURES {
                    log::warn!("ambient: alsLux failed {failures} times in a row; stopping");
                    return;
                }
            }
        }
        // Parked, not sleeping in slices: a stop unparks it at once.
        let until = Instant::now() + poll;
        while !stop.load(Ordering::Relaxed) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            std::thread::park_timeout(left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_integer_is_a_sensor_and_anything_else_is_not() {
        for (out, want) in [
            ("0", Some(0)),
            ("42", Some(42)),
            (" 42\n", Some(42)),
            ("", None),
            ("lipcErrNoSuchProperty", None),
            ("12.5", None),
            ("-3", None),
            ("junk", None),
        ] {
            assert_eq!(parse_lux(out), want, "{out:?}");
        }
    }

    #[test]
    fn the_reader_runs_only_when_on_found_and_awake() {
        // sensor: None (not probed yet) or not found, off, or asleep: never.
        for (on, sensor, awake) in [
            (false, None, true),
            (false, Some(true), true),
            (false, Some(false), true),
            (true, None, true),
            (true, Some(false), true),
            (true, Some(true), false),
        ] {
            assert!(!should_run(on, sensor, awake), "on={on} sensor={sensor:?} awake={awake}");
        }
        assert!(should_run(true, Some(true), true));
    }

    #[test]
    fn the_reader_sends_readings_stops_on_the_flag_and_gives_up_after_failures() {
        let waker = || Waker::new(|| {});
        let fast = Duration::from_millis(1);

        // Readings go out in order; the stop flag ends the thread between
        // reads.
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let thread_stop = stop.clone();
        let mut readings = [Some(10), Some(20), Some(30)].into_iter();
        let join =
            std::thread::spawn(move || run(tx, waker(), thread_stop, fast, || readings.next().unwrap_or(Some(99))));
        let mut got = Vec::new();
        while got.len() < 3 {
            got.push(rx.recv_timeout(Duration::from_secs(5)).unwrap());
        }
        stop.store(true, Ordering::Relaxed);
        join.join().unwrap();
        assert_eq!(got, [10, 20, 30]);

        // A stop unparks a reader waiting out a long poll: it ends at once.
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let thread_stop = stop.clone();
        let join = std::thread::spawn(move || run(tx, waker(), thread_stop, Duration::from_secs(3600), || Some(1)));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), 1);
        stop.store(true, Ordering::Relaxed);
        join.thread().unpark();
        join.join().unwrap();

        // Retries: failures are skipped, a success resets the count, and
        // MAX_FAILURES in a row end the thread.
        let (tx, rx) = std::sync::mpsc::channel();
        let mut script = [
            None,
            None,
            Some(5), // two failures, then a reading
            None,
            None,
            None,
            None,
            None,    // five in a row: stop
            Some(9), // never read
        ]
        .into_iter();
        let stop = Arc::new(AtomicBool::new(false));
        let join = std::thread::spawn(move || run(tx, waker(), stop, fast, || script.next().unwrap_or(Some(9))));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), 5);
        join.join().unwrap();
        assert!(rx.try_recv().is_err(), "nothing after the reader gave up");
    }
}
