//! Keeping the device from sleeping on its idle timeout, for long jobs.
//!
//! `keep_awake` sets powerd's `preventScreenSaver`, which an update download
//! uses. While it is set, powerd ignores the power button too ("Prevent
//! screen saver set. Ignoring power button", **measured** 2026-11-20), so a
//! deliberate sleep doesn't work. `scripts/kindle-awake.sh` sets the same
//! property for development.
//!
//! `postpone_sleep` instead restarts powerd's idle countdown
//! (`touchScreenSaverTimeout`), as a touch on the Kindle's own UI would.
//! Called more often than the shortest timeout, it keeps the Kindle awake
//! while the power button and a sleep cover still work, and nothing is left
//! to undo if Verso dies. Wi-Fi transfer uses it.
//!
//! A Kobo has no powerd: Verso's own idle timer (`kobo_sleep.rs`) stops
//! while kept awake and starts over when `postpone_sleep` is called; the
//! power button and the cover still work. A Kindle without powerd (under a
//! replacement home screen such as Inkwell) works the same way.
use anyhow::Result;

/// Whether the device is currently kept awake.
pub fn kept_awake() -> Result<bool> {
    imp::get()
}

pub fn keep_awake(on: bool) -> Result<()> {
    imp::set(on)
}

/// Restarts the idle countdown. Fails while the Kindle is asleep (powerd
/// has no such property then) and doesn't wake it.
pub fn postpone_sleep() -> Result<()> {
    imp::postpone()
}

/// How many times `postpone_sleep` was called: Verso's own idle timer (a
/// Kobo's, or a Kindle's without powerd) starts over when this changes.
#[cfg(any(feature = "kobo", feature = "kindle"))]
pub fn postponed() -> u32 {
    imp::postponed()
}

/// powerd's, or without powerd (under a replacement home screen) the same
/// state Verso keeps on a Kobo.
#[cfg(feature = "kindle")]
mod imp {
    use super::memory;
    use crate::platform::kindle::without_powerd;
    use anyhow::{Context, Result, bail, ensure};
    use std::process::Command;

    pub fn get() -> Result<bool> {
        if without_powerd() {
            return memory::get();
        }
        let output = Command::new("lipc-get-prop")
            .args(["-i", "com.lab126.powerd", "preventScreenSaver"])
            .output()
            .context("reading preventScreenSaver")?;
        ensure!(output.status.success(), "couldn't read preventScreenSaver");
        match output.stdout.trim_ascii() {
            b"0" => Ok(false),
            b"1" => Ok(true),
            other => bail!("unexpected preventScreenSaver {:?}", String::from_utf8_lossy(other)),
        }
    }

    pub fn set(on: bool) -> Result<()> {
        if without_powerd() {
            return memory::set(on);
        }
        let status = Command::new("lipc-set-prop")
            .args(["-i", "com.lab126.powerd", "preventScreenSaver", if on { "1" } else { "0" }])
            .status()
            .context("setting preventScreenSaver")?;
        ensure!(status.success(), "couldn't set preventScreenSaver");
        Ok(())
    }

    pub fn postpone() -> Result<()> {
        if without_powerd() {
            return memory::postpone();
        }
        let status = Command::new("lipc-set-prop")
            .args(["-i", "com.lab126.powerd", "touchScreenSaverTimeout", "1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .context("setting touchScreenSaverTimeout")?;
        ensure!(status.success(), "couldn't set touchScreenSaverTimeout");
        Ok(())
    }

    pub fn postponed() -> u32 {
        memory::postponed()
    }
}

#[cfg(not(feature = "kindle"))]
use memory as imp;

/// Verso runs the Kobo's idle timer itself (`kobo_sleep.rs`), which reads
/// this state and counts the postponements; so does a Kindle without
/// powerd. The simulator has no idle sleep; the state is only remembered.
mod memory {
    use anyhow::Result;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    static POSTPONED: AtomicU32 = AtomicU32::new(0);

    #[cfg(not(test))]
    static AWAKE: AtomicBool = AtomicBool::new(false);

    // One per test thread: tests running at once (an update download keeps
    // awake) don't see each other's.
    #[cfg(test)]
    thread_local! {
        static AWAKE: AtomicBool = const { AtomicBool::new(false) };
    }

    fn awake<T>(f: impl FnOnce(&AtomicBool) -> T) -> T {
        #[cfg(not(test))]
        return f(&AWAKE);
        #[cfg(test)]
        AWAKE.with(f)
    }

    pub fn get() -> Result<bool> {
        Ok(awake(|a| a.load(Ordering::Relaxed)))
    }

    pub fn set(on: bool) -> Result<()> {
        log::info!("keep awake {on}");
        awake(|a| a.store(on, Ordering::Relaxed));
        Ok(())
    }

    pub fn postpone() -> Result<()> {
        POSTPONED.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    #[cfg_attr(not(any(feature = "kobo", feature = "kindle")), allow(dead_code))]
    pub fn postponed() -> u32 {
        POSTPONED.load(Ordering::Relaxed)
    }
}
