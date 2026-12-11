//! Release versions: `MAJOR.MINOR.PATCH` with an optional `-pre.release`
//! suffix, ordered the way Semantic Versioning orders them.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{cmp::Ordering, fmt, str::FromStr};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// Dot-separated pre-release identifiers (`rc.1` in `0.3.0-rc.1`), empty
    /// for a release.
    pub pre: Vec<String>,
}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Version { major, minor, patch, pre: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseVersionError(String);

impl fmt::Display for ParseVersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} is not a version like 0.3.0", self.0)
    }
}

impl std::error::Error for ParseVersionError {}

impl FromStr for Version {
    type Err = ParseVersionError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseVersionError(s.to_string());
        let (core, pre) = match s.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (s, None),
        };
        let number = |part: &str| -> Result<u64, ParseVersionError> {
            // No leading zeros or signs, so every version has one spelling.
            if part.is_empty() || (part.len() > 1 && part.starts_with('0')) || !part.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(err());
            }
            part.parse().map_err(|_| err())
        };
        let mut parts = core.split('.');
        let (Some(major), Some(minor), Some(patch), None) = (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(err());
        };
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => {
                let ids: Vec<String> = pre.split('.').map(str::to_string).collect();
                let valid = |id: &String| {
                    !id.is_empty()
                        && id.bytes().all(|b| b.is_ascii_alphanumeric())
                        && !(id.len() > 1 && id.starts_with('0') && id.bytes().all(|b| b.is_ascii_digit()))
                };
                if !ids.iter().all(valid) {
                    return Err(err());
                }
                ids
            }
        };
        Ok(Version { major: number(major)?, minor: number(minor)?, patch: number(patch)?, pre })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // A pre-release comes before its release.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => cmp_pre(&self.pre, &other.pre),
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn cmp_pre(a: &[String], b: &[String]) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        let order = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            // Numeric identifiers come before alphanumeric ones.
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tear_pbt::prelude::*;

    fn v(s: &str) -> Version {
        s.parse().unwrap()
    }

    #[test]
    fn parses_and_prints() {
        assert_eq!(v("0.3.0"), Version::new(0, 3, 0));
        assert_eq!(v("10.20.30").to_string(), "10.20.30");
        assert_eq!(v("1.0.0-rc.1").pre, ["rc", "1"]);
        assert_eq!(v("1.0.0-rc.1").to_string(), "1.0.0-rc.1");
        for bad in
            ["", "1", "1.2", "1.2.3.4", "01.2.3", "1.2.x", "+1.2.3", "1.2.3-", "1.2.3-a..b", "1.2.3-01", "v1.2.3"]
        {
            assert!(bad.parse::<Version>().is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn orders_like_semver() {
        let ordered = [
            "0.1.0",
            "0.1.1",
            "0.2.0",
            "0.10.0",
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "2.0.0",
        ];
        for pair in ordered.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
        }
        assert_eq!(v("0.3.0").cmp(&v("0.3.0")), Ordering::Equal);
    }

    #[test]
    fn serde_is_a_string() {
        assert_eq!(serde_json::to_string(&v("0.3.0")).unwrap(), "\"0.3.0\"");
        assert_eq!(serde_json::from_str::<Version>("\"0.3.0-rc.2\"").unwrap(), v("0.3.0-rc.2"));
        assert!(serde_json::from_str::<Version>("\"three\"").is_err());
    }

    // --- Tear PBT: version round-trip, canonical spelling and ordering ---

    /// A valid pre-release identifier: from a small pool (including one numeric
    /// id too large for `u64`, 20 digits above `u64::MAX`, which `cmp_pre` then
    /// treats as alphanumeric), or an occasional 19-25 digit numeric id with no
    /// leading zero.
    fn valid_pre_id() -> Gen<String> {
        let pool = r#gen::constant_from([
            "0".to_string(),
            "1".to_string(),
            "2".to_string(),
            "11".to_string(),
            "alpha".to_string(),
            "beta".to_string(),
            "rc".to_string(),
            "0a".to_string(),
            "a1".to_string(),
            "20000000000000000000".to_string(),
        ]);
        let huge =
            r#gen::tuple((r#gen::char_range('1'..='9'), r#gen::string_of(r#gen::char_range('0'..='9'), 18..=24)))
                .map(|(first, rest)| format!("{first}{rest}"));
        r#gen::frequency([(8, pool), (2, huge)])
    }

    /// A core component in `0..=20`, biased to `0..=2` so two generated
    /// versions often share a core and reach the pre-release comparison.
    fn core_num() -> Gen<u64> {
        r#gen::frequency([(3, r#gen::u64_range(0..=2)), (1, r#gen::u64_range(0..=20))])
    }

    fn valid_version_gen() -> Gen<Version> {
        r#gen::tuple((core_num(), core_num(), core_num(), r#gen::vec(valid_pre_id(), 0..=3)))
            .map(|(major, minor, patch, pre)| Version { major, minor, patch, pre })
    }

    /// Two versions that share one core draw with probability 1/2 (otherwise
    /// fully independent): same-core pairs are the only ones that reach
    /// `cmp_pre`, and independent 0..=20 cores would almost never collide.
    /// `flat_map` keeps the shared core on the choice tape, so shrinking and
    /// replay still work.
    fn version_pair_gen() -> Gen<(Version, Version)> {
        let shared = r#gen::tuple((core_num(), core_num(), core_num())).flat_map(|(ma, mi, pa)| {
            r#gen::tuple((r#gen::vec(valid_pre_id(), 0..=3), r#gen::vec(valid_pre_id(), 0..=3))).map(
                move |(pre_a, pre_b)| {
                    (
                        Version { major: ma, minor: mi, patch: pa, pre: pre_a },
                        Version { major: ma, minor: mi, patch: pa, pre: pre_b },
                    )
                },
            )
        });
        let mixed = r#gen::tuple((valid_version_gen(), valid_version_gen()));
        r#gen::frequency([(1, shared), (1, mixed)])
    }

    #[tear_pbt::test]
    fn version_round_trips_and_orders() {
        property(version_pair_gen(), |cx, (a, b)| {
            let same_core = (a.major, a.minor, a.patch) == (b.major, b.minor, b.patch);
            if same_core && !a.pre.is_empty() && !b.pre.is_empty() {
                cx.collect("both-pre-same-core");
            }
            if same_core {
                cx.collect("same-core");
            }
            // Round-trip: parse(to_string(v)) == v, and Display is canonical
            // (re-parsing and re-printing is a fixed point).
            for ver in [&a, &b] {
                let text = ver.to_string();
                let back: Version = match text.parse() {
                    Ok(back) => back,
                    Err(e) => {
                        prop_assert!(false, "Display output {text:?} does not parse: {e}");
                        unreachable!()
                    }
                };
                prop_assert_eq!(&back, ver);
                prop_assert_eq!(back.to_string(), text);
            }
            // A version always equals itself, and compares Equal to itself.
            prop_assert!(a == a);
            prop_assert_eq!(a.cmp(&a), Ordering::Equal);
            // Antisymmetry: reversing the operands reverses the order.
            prop_assert_eq!(a.cmp(&b), b.cmp(&a).reverse());
            // cmp agrees with Eq.
            prop_assert_eq!(a == b, a.cmp(&b) == Ordering::Equal);
            prop_assert_eq!(a != b, a.cmp(&b) != Ordering::Equal);
            // Core ordering dominates any pre-release difference.
            let core = (a.major, a.minor, a.patch).cmp(&(b.major, b.minor, b.patch));
            if core != Ordering::Equal {
                prop_assert_eq!(a.cmp(&b), core);
            }
            // SemVer: a release outranks each of its pre-releases.
            if a.pre.is_empty() && !b.pre.is_empty() && (a.major, a.minor, a.patch) == (b.major, b.minor, b.patch) {
                prop_assert_eq!(a.cmp(&b), Ordering::Greater);
                prop_assert_eq!(b.cmp(&a), Ordering::Less);
            }
            if b.pre.is_empty() && !a.pre.is_empty() && (a.major, a.minor, a.patch) == (b.major, b.minor, b.patch) {
                prop_assert_eq!(b.cmp(&a), Ordering::Greater);
                prop_assert_eq!(a.cmp(&b), Ordering::Less);
            }
            // SemVer pre rules on equal cores with both pre non-empty: compare
            // identifier-wise; numeric < alphanumeric; a shorter prefix is less.
            if a.pre.is_empty() || b.pre.is_empty() || (a.major, a.minor, a.patch) != (b.major, b.minor, b.patch) {
                return;
            }
            // Find the first differing identifier, if any.
            let mut i = 0;
            while i < a.pre.len() && i < b.pre.len() && a.pre[i] == b.pre[i] {
                i += 1;
            }
            if i >= a.pre.len() && i >= b.pre.len() {
                prop_assert_eq!(a.cmp(&b), Ordering::Equal);
                return;
            }
            prop_assert_ne!(a.cmp(&b), Ordering::Equal);
            if i >= a.pre.len() {
                // a is a proper prefix of b: the shorter pre-release is less.
                prop_assert_eq!(a.cmp(&b), Ordering::Less);
                prop_assert_eq!(b.cmp(&a), Ordering::Greater);
                return;
            }
            if i >= b.pre.len() {
                prop_assert_eq!(a.cmp(&b), Ordering::Greater);
                prop_assert_eq!(b.cmp(&a), Ordering::Less);
                return;
            }
            let (x, y) = (&a.pre[i], &b.pre[i]);
            match (x.parse::<u64>(), y.parse::<u64>()) {
                (Ok(xn), Ok(yn)) => prop_assert_eq!(a.cmp(&b), xn.cmp(&yn)),
                (Ok(_), Err(_)) => {
                    prop_assert_eq!(a.cmp(&b), Ordering::Less);
                    prop_assert_eq!(b.cmp(&a), Ordering::Greater);
                }
                (Err(_), Ok(_)) => {
                    prop_assert_eq!(a.cmp(&b), Ordering::Greater);
                    prop_assert_eq!(b.cmp(&a), Ordering::Less);
                }
                (Err(_), Err(_)) => prop_assert_eq!(a.cmp(&b), x.cmp(y)),
            }
        })
        .check();
    }

    #[tear_pbt::test]
    fn version_parse_never_panics_and_reparse_matches() {
        let alphabet = r#gen::constant_from(['0', '1', '2', '9', 'a', '.', '-', '+', 'v']);
        property(r#gen::string_of(alphabet, 0..=16), |cx, s| {
            let _ = cx;
            // Parsing arbitrary short strings must never panic (a panic here
            // fails the case loudly, which is the point).
            let parsed: Result<Version, _> = s.parse();
            match parsed {
                Ok(ver) => {
                    // Success implies Display re-parses to the same value.
                    let text = ver.to_string();
                    let again: Version = match text.parse() {
                        Ok(again) => again,
                        Err(_) => {
                            prop_assert!(false, "Display {text:?} of parsed {s:?} does not re-parse");
                            unreachable!()
                        }
                    };
                    prop_assert_eq!(&again, &ver);
                }
                Err(_) => {
                    // No obligation, but record the mix so coverage is visible.
                }
            }
        })
        .check();
    }
}
