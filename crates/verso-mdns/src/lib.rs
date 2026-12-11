//! verso-mdns: lets computers on the same Wi-Fi find the Kindle by name,
//! `verso.local`, instead of an IP address that changes with DHCP.
//!
//! A minimal mDNS responder (RFC 6762) for one name with one IPv4 address.
//! Verso starts it next to the SSH server and it exits when that server does.
//! It is its own small binary rather than a mode of `verso`, because the
//! Kindle's busybox `pidof`/`killall` match processes by executable name: a
//! second `verso` process would make the launcher think Verso is already
//! running.
//!
//! The library half is what Verso needs to talk to a running responder: the
//! file paths and name rules, and the firewall rules both open (`iptables`).

mod dns;
pub mod iptables;
mod responder;
#[cfg(target_os = "linux")]
mod run;

#[cfg(target_os = "linux")]
pub use run::{Options, run};

/// Holds the running responder's PID, locked while it runs, so there is only ever one.
pub const PID_FILE: &str = "/tmp/verso-mdns.pid";
/// The name the responder won, e.g. `verso` or `verso-2` after a conflict.
pub const NAME_FILE: &str = "/tmp/verso-mdns.name";
/// The responder's process name, as `/proc/<pid>/comm` shows it.
pub const PROCESS_NAME: &str = "verso-mdns";
pub const DEFAULT_LABEL: &str = "verso";

/// A name we can advertise as `<label>.local`: 1–63 lowercase letters,
/// digits and hyphens, not starting or ending with a hyphen.
pub fn valid_label(label: &str) -> bool {
    (1..=63).contains(&label.len())
        && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !label.starts_with('-')
        && !label.ends_with('-')
}

/// The name to try after a conflict: `verso` → `verso-2` → `verso-3`.
pub fn next_label(label: &str) -> String {
    let (base, n) = match label.rsplit_once('-') {
        Some((base, n)) if !base.is_empty() && !n.starts_with('0') => match n.parse::<u32>() {
            Ok(n) if n >= 2 => (base, n.saturating_add(1)),
            _ => (label, 2),
        },
        _ => (label, 2),
    };
    let suffix = format!("-{n}");
    let base = base[..base.len().min(63 - suffix.len())].trim_end_matches('-');
    format!("{base}{suffix}")
}

/// An IPv4 address of a network interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InterfaceAddr {
    pub addr: std::net::Ipv4Addr,
    pub netmask: std::net::Ipv4Addr,
    /// The interface's index, for joining multicast groups on it.
    pub index: u32,
}

/// The IPv4 addresses of interfaces that are up and running, with the
/// interface names (`getifaddrs`).
#[cfg(target_os = "linux")]
pub fn interface_addresses() -> Vec<(String, InterfaceAddr)> {
    use std::net::Ipv4Addr;
    let mut found = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `list`, which we walk read-only and free.
    unsafe {
        if libc::getifaddrs(&mut list) != 0 {
            return found;
        }
        let mut entry = list;
        while !entry.is_null() {
            let e = &*entry;
            entry = e.ifa_next;
            let up = libc::IFF_UP as libc::c_uint | libc::IFF_RUNNING as libc::c_uint;
            if e.ifa_name.is_null()
                || e.ifa_addr.is_null()
                || e.ifa_netmask.is_null()
                || i32::from((*e.ifa_addr).sa_family) != libc::AF_INET
                || e.ifa_flags & up != up
            {
                continue;
            }
            let ip = |sa: *const libc::sockaddr| {
                let sin = std::ptr::read_unaligned(sa.cast::<libc::sockaddr_in>());
                Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr))
            };
            let index = libc::if_nametoindex(e.ifa_name);
            if index != 0 {
                let name = std::ffi::CStr::from_ptr(e.ifa_name).to_string_lossy().into_owned();
                found.push((name, InterfaceAddr { addr: ip(e.ifa_addr), netmask: ip(e.ifa_netmask), index }));
            }
        }
        libc::freeifaddrs(list);
    }
    found
}

/// The address of the interface called `name` (`wlan0` on the Kindle),
/// if it's up and has one. Unlike a route lookup, this works on a network
/// without a gateway (a travel router, a phone's hotspot without data).
#[cfg(target_os = "linux")]
pub fn interface_address(name: &str) -> Option<InterfaceAddr> {
    interface_addresses().into_iter().find(|(n, _)| n == name).map(|(_, a)| a)
}

/// The running responder's PID, if there is one.
pub fn running_pid() -> Option<i32> {
    let pid: i32 = std::fs::read_to_string(PID_FILE).ok()?.trim().parse().ok()?;
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    (comm.trim() == PROCESS_NAME).then_some(pid)
}

/// The name the running responder has won, if it has won one yet.
pub fn won_label() -> Option<String> {
    running_pid()?;
    let label = std::fs::read_to_string(NAME_FILE).ok()?.trim().to_owned();
    valid_label(&label).then_some(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert!(valid_label("verso"));
        assert!(valid_label("verso-2"));
        assert!(valid_label(&"a".repeat(63)));
        for bad in ["", "-verso", "verso-", "Verso", "ver so", "vérso", "verso.local", &"a".repeat(64)] {
            assert!(!valid_label(bad), "{bad:?}");
        }
    }

    #[test]
    fn next_labels() {
        assert_eq!(next_label("verso"), "verso-2");
        assert_eq!(next_label("verso-2"), "verso-3");
        assert_eq!(next_label("verso-9"), "verso-10");
        assert_eq!(next_label("verso-1"), "verso-1-2");
        assert_eq!(next_label("my-kindle"), "my-kindle-2");
        assert_eq!(next_label("verso-02"), "verso-02-2");
        let long = "a".repeat(63);
        assert_eq!(next_label(&long), format!("{}-2", "a".repeat(61)));
        assert!(valid_label(&next_label(&format!("{}-b", "a".repeat(61)))));
    }

    // ---- Tear property tests: valid_label / next_label ----

    use tear_pbt::prelude::*;

    /// The `valid_label` contract as a model oracle (lib.rs:33-38): byte
    /// length 1..=63, ASCII lowercase/digit/hyphen only, no leading or
    /// trailing hyphen. `label.len()` is the byte length, matching the doc.
    fn label_oracle(s: &str) -> bool {
        (1..=63).contains(&s.len())
            && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !s.starts_with('-')
            && !s.ends_with('-')
    }

    /// Labels built valid by construction: 3..=8 chars from "ab01-", trimmed
    /// of edge hyphens. One third are then mutated (uppercase, '_', '/',
    /// 'é', length 64, leading/trailing '-') so the oracle's edges bite.
    fn label_candidate_gen() -> Gen<String> {
        let base = r#gen::string_of(r#gen::constant_from(['a', 'b', '0', '1', '-']), 3..=8usize)
            .map(|s| s.trim_matches('-').to_owned());
        let mutation = r#gen::tuple((base.clone(), r#gen::usize_range(0..=5usize)));
        let mutated = mutation.map(|(s, m)| match m {
            0 => {
                let mut c: Vec<char> = s.chars().collect();
                if let Some(first) = c.first_mut() {
                    *first = first.to_ascii_uppercase();
                }
                c.into_iter().collect()
            }
            1 => s.replace('a', "_"),
            2 => s.replace('b', "/"),
            3 => s.replace('a', "é"),
            4 => format!("{s}{}", "a".repeat(64usize.saturating_sub(s.len()))),
            _ => format!("-{s}-"),
        });
        r#gen::frequency([(2, base), (1, mutated)])
    }

    /// Property: `valid_label` agrees with the model oracle on valid-by-
    /// construction labels and on mutated ones.
    #[tear_pbt::test]
    fn valid_label_matches_oracle() {
        property(label_candidate_gen(), |cx, s: String| {
            prop_assert_eq!(valid_label(&s), label_oracle(&s), "label {s:?}");
            if !s.is_empty() {
                let first = s.chars().next().unwrap();
                if first.is_ascii_uppercase() {
                    cx.collect("uppercase");
                }
            }
            if s.contains('_') {
                cx.collect("underscore");
            }
            if s.contains('é') {
                cx.collect("multibyte");
            }
            if s.len() == 64 {
                cx.collect("len-64");
            }
            if s.starts_with('-') {
                cx.collect("leading-hyphen");
            }
            if label_oracle(&s) {
                cx.collect("oracle-valid");
            }
            if s.len() >= 60 && label_oracle(&s) {
                cx.collect("long-valid");
            }
        })
        .check();
    }

    /// A valid base for `next_label` inputs: short (3..=8 chars from
    /// "ab01-", edge hyphens trimmed), long (length 55..=63, biased long),
    /// or fixed edge shapes. Sanitized to `valid_label` by construction:
    /// first/last chars are overwritten non-hyphen after length is chosen.
    fn next_base_gen() -> Gen<String> {
        let short = r#gen::string_of(r#gen::constant_from(['a', 'b', '0', '1', '-']), 3..=8usize);
        let long_len =
            r#gen::frequency([(2, r#gen::usize_range(55..=63usize)), (1, r#gen::constant_from([60usize, 61, 62, 63]))]);
        let long = r#gen::tuple((long_len, r#gen::constant_from(['a', 'b', '0', '-'])))
            .map(|(len, fill)| fill.to_string().repeat(len));
        let fixed = r#gen::constant_from(["a", "1", "ab-1", "a--b"]).map(|s: &str| s.to_owned());
        r#gen::frequency([(2, short), (2, long), (1, fixed)]).map(|mut s| {
            if !s.is_empty() {
                let first = if s.starts_with('-') { 'a' } else { s.chars().next().unwrap() };
                let last = if s.ends_with('-') { 'b' } else { s.chars().last().unwrap() };
                let mut chars: Vec<char> = s.chars().collect();
                chars[0] = first;
                let n = chars.len();
                chars[n - 1] = last;
                s = chars.into_iter().collect();
            }
            s
        })
    }

    /// Biased valid-label pool for `next_label`: no suffix, "-1", "-2",
    /// "-02", "-4294967295", "-4294967296", and 60–63-byte bases (± a small
    /// suffix) so truncation to 63 bytes is exercised. The 4294967296 case
    /// overflows `u32::parse`, so it takes the append-"-2" branch. Every
    /// candidate is generated valid by construction.
    fn next_label_gen() -> Gen<String> {
        let plain = next_base_gen();
        let suffix = r#gen::frequency([
            (1, r#gen::constant("-1".to_owned())),
            (1, r#gen::constant("-2".to_owned())),
            (1, r#gen::constant("-02".to_owned())),
            (1, r#gen::constant("-4294967295".to_owned())),
            (1, r#gen::constant("-4294967296".to_owned())),
            (1, r#gen::constant("-99999999999999999999".to_owned())),
            (2, r#gen::tuple((r#gen::constant('-'), r#gen::u32_range(0..=20u32))).map(|(sep, n)| format!("{sep}{n}"))),
            (
                2,
                r#gen::tuple((r#gen::constant('-'), r#gen::string_of(r#gen::constant_from(['x', 'b']), 1..=3usize)))
                    .map(|(sep, t)| format!("{sep}{t}")),
            ),
        ]);
        // Short bases + any suffix stay within 63 bytes.
        let with_suffix = r#gen::tuple((
            r#gen::string_of(r#gen::constant_from(['a', 'b', '0', '1', '-']), 3..=8usize),
            suffix.clone(),
        ))
        .map(|(mut base, suf)| {
            if base.starts_with('-') {
                base.replace_range(..1, "a");
            }
            if base.ends_with('-') {
                base.pop();
                base.push('b');
            }
            // Keep valid: appends happen after a non-hyphen char; suffix
            // starts with '-' and ends non-hyphen.
            format!("{base}{suf}")
        });
        // Long bases: 45..=63 chars; suffixes limited so the total is <= 63
        // unless the suffix is huge (then the label is capped at 63).
        let long_with_suffix = r#gen::tuple((
            r#gen::tuple((r#gen::usize_range(45..=63usize), r#gen::constant_from(['a', 'b', '0']))),
            r#gen::frequency([
                (2, r#gen::constant_from(["-1", "-2", "-02", "-x"]).map(|s: &str| s.to_owned())),
                (1, r#gen::constant("-4294967295".to_owned())),
                (1, r#gen::constant("-4294967296".to_owned())),
            ]),
        ))
        .map(|((len, fill), suf)| {
            let mut s = fill.to_string().repeat(len);
            if s.len() + suf.len() <= 63 {
                s.push_str(&suf);
            }
            s
        });
        r#gen::frequency([(3, plain), (3, with_suffix), (2, long_with_suffix)])
    }

    /// The numeric suffix `next_label` increments, per its contract: split at
    /// the LAST '-'; the tail parses as `u32`, is >= 2, and has no leading
    /// zero. Returns (base, n) when the increment branch applies.
    fn incremented_suffix(label: &str) -> Option<(String, u32)> {
        let (base, tail) = label.rsplit_once('-')?;
        if base.is_empty() || tail.starts_with('0') {
            return None;
        }
        let n: u32 = tail.parse().ok()?;
        (n >= 2).then(|| (base.to_owned(), n))
    }

    /// Property: `next_label` on a valid label returns a valid label of at
    /// most 63 bytes, always different from its input; a numeric suffix
    /// (>= 2, no leading zero) increments by exactly 1 with the base
    /// preserved modulo truncation/`trim_end('-')`; a non-numeric suffix
    /// appends "-2".
    //
    // KNOWN BUG: at suffix u32::MAX the `saturating_add` in `next_label`
    // (lib.rs:44) leaves the label unchanged, tripping "must differ".
    // Minimal counterexample: "a"*45 + "-4294967295" (63 bytes). The
    // dedicated `next_label_always_changes_the_label` pins the same bug.
    #[should_panic(expected = "Minimal counterexample")]
    #[tear_pbt::test]
    fn next_label_is_valid_and_increments() {
        property(next_label_gen(), |cx, label: String| {
            prop_assert!(valid_label(&label), "generated label must be valid: {label:?}");
            let out = next_label(&label);
            prop_assert!(valid_label(&out), "next_label({label:?}) = {out:?} is not valid");
            prop_assert!(out.len() <= 63, "next_label({label:?}) too long: {out:?}");
            prop_assert_ne!(out, label, "next_label must change the label");
            if label.contains("4294967295") {
                cx.collect("u32-max-suffix");
            }
            if label.len() >= 60 {
                cx.collect("long-base");
            }
            match incremented_suffix(&label) {
                Some((base, n)) => {
                    cx.collect("increment");
                    // The bare base, truncated and hyphen-trimmed exactly as
                    // the contract states, then the incremented suffix.
                    let suffix = format!("-{}", n.wrapping_add(1));
                    let keep = 63usize.saturating_sub(suffix.len());
                    let truncated = &base[..base.len().min(keep)];
                    let expected = format!("{}{}", truncated.trim_end_matches('-'), suffix);
                    prop_assert_eq!(out, expected, "increment for {label:?}");
                }
                None => {
                    cx.collect("append-2");
                    let suffix = "-2";
                    let keep = 63usize.saturating_sub(suffix.len());
                    let expected = format!("{}{}", label[..label.len().min(keep)].trim_end_matches('-'), suffix);
                    prop_assert_eq!(out, expected, "append-2 for {label:?}");
                }
            }
        })
        .failure_dir("none")
        .check();
    }

    /// Property: iterating `next_label` from a valid label keeps every label
    /// valid, always changes the label, and the numeric suffix strictly
    /// increases (once a numeric suffix exists, it only ever grows).
    //
    // KNOWN BUG: same root cause as `next_label_is_valid_and_increments`
    // (lib.rs:44 `saturating_add` on u32::MAX): iteration stalls at
    // "-4294967295" instead of changing the label.
    #[should_panic(expected = "Minimal counterexample")]
    #[tear_pbt::test]
    fn next_label_iteration_stays_valid_and_increases() {
        let case = r#gen::tuple((next_label_gen(), r#gen::usize_range(1..=50usize)));
        property(case, |cx, (start, steps): (String, usize)| {
            prop_assert!(valid_label(&start), "start must be valid: {start:?}");
            let mut cur = start.clone();
            let mut prev_n: Option<u32> = incremented_suffix(&cur).map(|(_, n)| n);
            for _ in 0..steps {
                let next = next_label(&cur);
                prop_assert!(valid_label(&next), "iteration produced invalid {next:?} from {cur:?}");
                prop_assert_ne!(next, cur, "iteration must change the label");
                if let Some((_, n)) = incremented_suffix(&next) {
                    if let Some(prev) = prev_n {
                        prop_assert!(n > prev, "suffix must strictly increase: {prev} -> {n} ({cur:?} -> {next:?})");
                    }
                    prev_n = Some(n);
                }
                cur = next;
            }
            if prev_n.is_some() {
                cx.collect("numeric-tail");
            }
            if start.contains("4294967295") {
                cx.collect("u32-max-start");
            }
        })
        .failure_dir("none")
        .check();
    }

    /// KNOWN BUG (suspected, confirmed by this property failing): `next_label`
    /// saturates `u32::MAX + 1` back to `u32::MAX` (lib.rs `saturating_add`),
    /// so `next_label("verso-4294967295") == "verso-4294967295"` — the
    /// responder's conflict loop (responder.rs:286) would retry the same
    /// taken name forever. The increment test above catches the same root
    /// cause; this dedicated assertion (task-required) pins it directly.
    #[should_panic(expected = "Minimal counterexample")]
    #[tear_pbt::test]
    fn next_label_always_changes_the_label() {
        // Biased pool: mostly u32::MAX-adjacent suffixes, plus small ones.
        let suffix = r#gen::frequency([
            (3, r#gen::constant("-4294967295".to_owned())),
            (1, r#gen::constant("-4294967294".to_owned())),
            (1, r#gen::constant("-4294967296".to_owned())),
            (
                2,
                r#gen::constant_from(["-1", "-2", "-02", "-9999999999", "-99999999999999999999"])
                    .map(|s: &str| s.to_owned()),
            ),
            (2, r#gen::tuple((r#gen::constant('-'), r#gen::usize_range(0..=10usize))).map(|(_, n)| format!("-{n}"))),
        ]);
        let label = r#gen::tuple((r#gen::constant_from(["verso", "a", "x1"]), suffix)).map(|(b, s)| format!("{b}{s}"));
        property(label, |_cx, label: String| {
            let out = next_label(&label);
            prop_assert_ne!(
                out,
                label,
                "next_label({label:?}) must differ from its input, got {out:?} (saturating_add on u32::MAX?)"
            );
            prop_assert!(valid_label(&out), "next_label({label:?}) = {out:?} must stay valid");
        })
        .failure_dir("none")
        .example("verso-4294967295".to_owned())
        .check();
    }
}
