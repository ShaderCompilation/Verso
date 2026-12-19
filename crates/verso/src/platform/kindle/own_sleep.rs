//! Sleep on a Kindle without powerd: under a replacement home screen such
//! as Inkwell no Amazon userspace runs, so Verso runs the Kobo's sleep
//! machine (`kobo_sleep.rs`) with the Kindle's power button devices
//! (`input::open_power_keys`), Inkwell's 15-minute idle timeout and a `mem`
//! suspend, as Inkwell's own apps do.
//!
//! Differences from the Kobo: no `state-extended` (the PW4 has none), no
//! power-off (the home screen owns it; a 2 s hold suspends instead), and
//! every resume wakes, since the press that woke the Kindle may be gone with
//! the suspend; presses in the second after a resume are dropped, so that
//! press can't put it straight back to sleep. The PW4 reports one press on
//! two devices (`OnePress`). The light goes off before the first suspend
//! of a sleep and back at the wake, written to sysfs
//! (`kindle_profiles::Backlight`). Wi-Fi is left to the home screen.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::platform::Event;
use crate::platform::eink::input::SystemKey;
use crate::platform::kindle_profiles::Backlight;
use crate::platform::kobo_sleep::{Action, OnePress, Sleeper, Timeouts};

/// Inkwell's idle sleep.
const IDLE: Duration = Duration::from_secs(15 * 60);
/// Presses this soon after a resume are the one that woke the Kindle.
const AFTER_RESUME: Duration = Duration::from_secs(1);

pub struct OwnSleep {
    sleeper: Sleeper,
    presses: OnePress,
    backlight: Option<Backlight>,
    /// The light's value before the sleep turned it off.
    light: Option<u16>,
    /// `prepare_sleep` ran: the sleep screen is on the panel.
    sleep_screen: bool,
    /// `awake::postponed` when last seen.
    postponed: u32,
    ignore_keys_until: Option<Instant>,
}

impl OwnSleep {
    pub fn new(backlight: Option<Backlight>, now: Instant) -> Self {
        Self {
            sleeper: Sleeper::new(Timeouts { sleep: Some(IDLE), power_off: None }, false, now),
            presses: OnePress::default(),
            backlight,
            light: None,
            sleep_screen: false,
            postponed: crate::platform::awake::postponed(),
            ignore_keys_until: None,
        }
    }

    pub fn describe(&self) -> String {
        format!("Verso's own (no powerd), {:?}", self.sleeper.timeouts())
    }

    pub fn sleep_screen_shown(&mut self) {
        self.sleep_screen = true;
    }

    /// The drawer's Sleep tile.
    pub fn request(&mut self, queue: &mut VecDeque<Event>) {
        let action = self.sleeper.sleep_tile();
        self.act(action, queue);
    }

    /// A touch or a page key: the idle timer starts over.
    pub fn activity(&mut self, now: Instant) {
        self.sleeper.activity(now);
    }

    /// A power button change on the device at `device`.
    pub fn key(&mut self, device: &str, key: SystemKey, now: Instant, queue: &mut VecDeque<Event>) {
        let SystemKey::Power(down) = key else { return };
        if self.ignore_keys_until.is_some_and(|until| now < until) || !self.presses.accept(device, down, now) {
            return;
        }
        let action = self.sleeper.power(down, now);
        self.act(action, queue);
    }

    /// Does what is due (the sleep screen is up, the idle timer, a hold, a
    /// settle) and says when to look again.
    pub fn run(&mut self, now: Instant, queue: &mut VecDeque<Event>) -> Option<Instant> {
        if std::mem::take(&mut self.sleep_screen) && self.sleeper.drawing() {
            let action = self.sleeper.screen_shown(now);
            self.act(action, queue);
        }
        let kept_awake = crate::platform::awake::kept_awake().unwrap_or(false);
        let postponed = crate::platform::awake::postponed();
        if std::mem::replace(&mut self.postponed, postponed) != postponed {
            self.sleeper.activity(now);
        }
        if self.sleeper.deadline(kept_awake).is_some_and(|due| now >= due) {
            let action = self.sleeper.tick(now, kept_awake);
            self.act(action, queue);
        }
        self.sleeper.deadline(kept_awake)
    }

    fn act(&mut self, mut action: Option<Action>, queue: &mut VecDeque<Event>) {
        while let Some(a) = action.take() {
            log::debug!("sleep: {a:?} in {:?}", self.sleeper.state());
            let now = Instant::now();
            action = match a {
                Action::Sleep => {
                    log::info!("going to sleep");
                    queue.push_back(Event::Sleep);
                    None
                }
                Action::Wake => {
                    self.light_on();
                    log::info!("waking up");
                    queue.push_back(Event::Wake);
                    None
                }
                Action::Prepare { first } => {
                    if first {
                        self.light_off();
                    }
                    self.sleeper.prepared(true, now);
                    None
                }
                Action::Suspend => {
                    log::info!("suspending");
                    // SAFETY: sync(2) takes no arguments and can't fail.
                    unsafe { libc::sync() };
                    match std::fs::write("/sys/power/state", "mem") {
                        Ok(()) => {
                            let now = Instant::now();
                            log::info!("resumed");
                            self.ignore_keys_until = Some(now + AFTER_RESUME);
                            self.sleeper.woke(now)
                        }
                        // A busy driver, or the USB cable in: stays on the
                        // sleep screen and tries again.
                        Err(e) => {
                            log::info!("suspend refused: {e}");
                            self.sleeper.suspended(Err(()), Instant::now())
                        }
                    }
                }
                // Only on MediaTek, which a Kindle running this isn't.
                Action::ReadPlugged => self.sleeper.plugged(false, now),
                Action::PowerOff => {
                    log::info!("no power-off without powerd; suspending instead");
                    self.sleeper.power_off_unavailable(now)
                }
            };
        }
    }

    fn light_off(&mut self) {
        let Some(b) = self.backlight else { return };
        self.light = std::fs::read_to_string(b.path).ok().and_then(|v| v.trim().parse().ok());
        if let Err(e) = std::fs::write(b.path, "0") {
            log::warn!("turning the light off: {e}");
        }
    }

    fn light_on(&mut self) {
        let (Some(b), Some(value)) = (self.backlight, self.light.take()) else { return };
        if let Err(e) = std::fs::write(b.path, value.to_string()) {
            log::warn!("turning the light back on: {e}");
        }
    }
}
