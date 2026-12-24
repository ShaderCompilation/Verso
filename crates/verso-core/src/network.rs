//! How the core reads the device's network and asks for it. Each app
//! implements [`Network`]; the core never switches anything itself.

use std::time::{Duration, Instant};

/// How long a feature waits for a network it holds to connect. Joining one
/// takes several seconds (5–9 s measured).
pub const CONNECT_WAIT: Duration = Duration::from_secs(45);
/// How often [`reach`] looks whether it was cancelled while it waits.
const SLICE: Duration = Duration::from_millis(250);

/// Whether the network can be used right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Off,
    /// Enabled, but it has no address yet (still joining a network, or
    /// none in range).
    Connecting,
    /// Joined a network. It may still have no internet access (a travel
    /// router, a hotspot without data).
    Connected,
}

/// Why a wait for the network ended without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// Turning the network on failed: waiting longer won't help.
    Failed,
    TimedOut,
}

/// The device's network.
pub trait Network: Send + Sync {
    /// Reads the link. Can take a moment, so never on the UI thread.
    fn link(&self) -> anyhow::Result<Link>;
    /// Asks for the network for `reason` (for the log) until the hold is
    /// dropped. None where the app leaves the network to the user: it's then
    /// usable only when [`Network::link`] says so. Returns at once: the
    /// lookup card asks on the UI thread, and drops its hold there.
    fn auto_hold(&self, reason: &'static str) -> Option<Hold>;
}

/// What an app keeps for a [`Hold`]; dropping it lets go of the network.
pub trait Connection: Send {
    /// See [`Hold::wait_connected`].
    fn wait_connected(&self, timeout: Duration) -> Result<(), Wait>;
}

/// Keeps the network on while it lives.
pub struct Hold(Box<dyn Connection>);

impl Hold {
    pub fn new(connection: impl Connection + 'static) -> Self {
        Self(Box::new(connection))
    }

    /// Blocks until the network is connected. `TimedOut` when `timeout` ends
    /// first, so callers waiting in slices keep waiting. Off the UI thread
    /// only.
    pub fn wait_connected(&self, timeout: Duration) -> Result<(), Wait> {
        self.0.wait_connected(timeout)
    }
}

/// Why [`reach`] didn't get on the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreached {
    Off,
    /// On, but it hasn't joined a network.
    Connecting,
    /// A held network didn't connect in time, or couldn't be turned on.
    NoConnection,
    Cancelled,
}

/// Gets on the network for `reason`: with a hold to keep until the work is
/// done, waiting up to `wait` for it to connect or until `cancelled` says so;
/// without one (None), when it's connected already. When the link can't be
/// read, the request itself will tell.
pub fn reach(
    network: &dyn Network,
    reason: &'static str,
    wait: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<Hold>, Unreached> {
    let Some(hold) = network.auto_hold(reason) else {
        return match network.link() {
            Ok(Link::Off) => Err(Unreached::Off),
            Ok(Link::Connecting) => Err(Unreached::Connecting),
            Ok(Link::Connected) => Ok(None),
            Err(e) => {
                log::warn!("{reason}: reading the network's state: {e:#}");
                Ok(None)
            }
        };
    };
    let deadline = Instant::now() + wait;
    loop {
        let slice = deadline.saturating_duration_since(Instant::now()).min(SLICE);
        match hold.wait_connected(slice) {
            Ok(()) => return Ok(Some(hold)),
            Err(Wait::TimedOut) if Instant::now() < deadline => {
                if cancelled() {
                    return Err(Unreached::Cancelled);
                }
            }
            Err(e) => {
                log::info!("{reason}: no network ({e:?})");
                return Err(Unreached::NoConnection);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// A network whose holds end each wait with `wait`; without one, it
    /// gives no holds. `held` counts the holds that live.
    struct Fake {
        link: Option<Link>,
        wait: Option<Result<(), Wait>>,
        held: Arc<()>,
    }

    struct FakeHold(Result<(), Wait>, #[allow(dead_code)] Arc<()>);

    impl Connection for FakeHold {
        fn wait_connected(&self, timeout: Duration) -> Result<(), Wait> {
            if self.0 == Err(Wait::TimedOut) {
                std::thread::sleep(timeout);
            }
            self.0
        }
    }

    impl Network for Fake {
        fn link(&self) -> anyhow::Result<Link> {
            self.link.ok_or_else(|| anyhow::anyhow!("unreadable"))
        }
        fn auto_hold(&self, _: &'static str) -> Option<Hold> {
            self.wait.map(|wait| Hold::new(FakeHold(wait, self.held.clone())))
        }
    }

    #[test]
    fn reach_waits_with_a_hold_and_otherwise_goes_by_the_link() {
        let (short, long) = (Duration::from_millis(10), Duration::from_secs(60));
        let cases = [
            (Some(Link::Off), None, long, false, Err(Unreached::Off)),
            (Some(Link::Connecting), None, long, false, Err(Unreached::Connecting)),
            (Some(Link::Connected), None, long, false, Ok(false)),
            (None, None, long, false, Ok(false)),
            // A hold doesn't care what the link was.
            (Some(Link::Off), Some(Ok(())), long, false, Ok(true)),
            // A failure ends the wait at once, a timeout only at its end,
            // unless it's cancelled meanwhile.
            (Some(Link::Off), Some(Err(Wait::Failed)), long, false, Err(Unreached::NoConnection)),
            (Some(Link::Off), Some(Err(Wait::TimedOut)), short, false, Err(Unreached::NoConnection)),
            (Some(Link::Off), Some(Err(Wait::TimedOut)), long, true, Err(Unreached::Cancelled)),
        ];
        for (link, wait, limit, cancelled, expected) in cases {
            let network = Fake { link, wait, held: Arc::default() };
            let started = Instant::now();
            let got = reach(&network, "a test", limit, &|| cancelled);
            assert!(started.elapsed() < long / 2, "{link:?} {wait:?}");
            let held = Arc::strong_count(&network.held) > 1;
            assert_eq!(got.as_ref().map(Option::is_some).map_err(|e| *e), expected, "{link:?} {wait:?}");
            assert_eq!(held, expected == Ok(true), "held only for the work: {link:?} {wait:?}");
        }
    }
}
