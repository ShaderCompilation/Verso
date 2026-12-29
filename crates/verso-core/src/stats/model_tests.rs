//! Model-style (`tear-pbt`) properties for the statistics `Recorder` and
//! `BookStats`: generated grow/replay/reopen sequences drive the real
//! writer, and an independent oracle — replayed from the op list, not from
//! recorder state — predicts the year files, the book totals and the
//! summary. The hand-written scenarios in `super::store::tests` are the
//! single-step versions of these sequences.
//!
//! The lifecycle matters: one `ReadingTracker` per `Reader`, so sitting
//! keys restart at 0 on reopen (`next_key` starts at 0). A fresh tracker's
//! first sitting is a new key to its fresh `Recorder`, and lands in the
//! year's last session when the merge rule (same book, same day,
//! `start >= last.end`, gap ≤ `SESSION_MERGE_GAP`) admits it.
use super::store::{Recorder, read_summary, read_year};
use super::{BookStats, Dated, Day, SESSION_MERGE_GAP, Sitting, Totals};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const BOOK: &str = "book";
// The summary's real "now" is the machine clock; sequence days straddle a
// year boundary and a Monday, so the week window is exercised either way.
const DAYS: [&str; 4] = ["2026-12-27", "2026-12-31", "2027-01-01", "2027-01-04"];

fn recorder(root: &Path) -> Recorder {
    // A sibling test module cannot set `Recorder`'s private fields; the
    // fixed-clock constructor lives with the hand-written tests in
    // `store::tests::recorder`. Here the real defaults apply and the model
    // checks the summary against its own claimed window (see `check`).
    Recorder::new(root.to_path_buf(), BOOK.to_owned())
}

/// A tracker-shaped flush: cumulative `Totals` per sitting, `Dated`
/// `start <= end`, one local day. `secs` is the full cumulative total.
#[derive(Clone, Debug)]
struct Snap {
    key: u64,
    day: Day,
    start: u64,
    end: u64,
    secs: u64,
}
impl Snap {
    fn sitting(&self) -> Sitting {
        Sitting {
            key: self.key,
            dated: Some(Dated { day: self.day, start: self.start, end: self.end, tz_offset_mins: 0 }),
            totals: Totals {
                secs: self.secs,
                pages: self.secs / 30,
                chars: self.secs * 20,
                timed_secs: self.secs,
                ..Default::default()
            },
        }
    }
}

#[derive(Clone, Debug)]
enum Op {
    /// The open sitting grows to a new cumulative snapshot.
    Grow(Snap),
    /// Resend a previously flushed snapshot verbatim.
    Replay(u32),
    /// A new tracker+recorder pair (close and reopen the book).
    Reopen,
    /// `write_sessions` + `apply` + `state_saved` + `write_derived`.
    Flush,
    /// `write_derived` alone.
    Derived,
}

/// The oracle. `observe` replays one flush batch the way the store contract
/// documents it: upsert by placement, merge into the year's last session
/// when the rule admits it, otherwise start a session; session totals are
/// base + cumulative; book totals grow by the growth since the last applied
/// snapshot, counting the session and the day only for a sitting's first
/// application (a merged continuation counts neither).
#[derive(Default)]
struct Model {
    /// year -> sessions in file order: (date, end, secs). A session's secs
    /// is the last placement's base + cumulative, overwritten in place.
    sessions: BTreeMap<i32, Vec<(String, u64, u64)>>,
    stats: BookStats,
    /// key -> what a recorder of this tracker lifetime remembers:
    /// (placed session index, merged, base secs, applied secs). Reset on reopen.
    memory: HashMap<u64, Mem>,
    lifetime: u64,
    flushed_order: Vec<Snap>,
    ever_grew: bool,
}
#[derive(Clone, Copy)]
struct Mem {
    index: Option<usize>,
    merged: bool,
    base_secs: u64,
    state_secs: Option<u64>,
}
impl Mem {
    fn fresh() -> Self {
        Self { index: None, merged: false, base_secs: 0, state_secs: None }
    }
}

impl Model {
    fn observe(&mut self, batch: &[Snap]) {
        if !batch.is_empty() {
            self.ever_grew = true;
        }
        // Placement per year, in batch order.
        let mut per_year: BTreeMap<i32, Vec<&Snap>> = BTreeMap::new();
        for s in batch {
            per_year.entry(s.day.year()).or_default().push(s);
        }
        for (year, snaps) in &per_year {
            let file = self.sessions.entry(*year).or_default();
            for s in snaps {
                let date = s.day.to_string();
                let mut mem = self.memory.get(&s.key).copied().unwrap_or_else(Mem::fresh);
                // Only this lifetime's remembered placement upserts; a key
                // reused after reopen is a new sitting to the recorder.
                let idx = match mem.index {
                    Some(i) if file.get(i).is_some() => i,
                    _ => {
                        let last_ok = match file.last() {
                            Some((d, end, _)) => {
                                mem.index.is_none()
                                    && *d == date
                                    && s.start >= *end
                                    && s.start - *end <= SESSION_MERGE_GAP.as_secs()
                            }
                            None => false,
                        };
                        if last_ok {
                            let i = file.len() - 1;
                            let base = file[i].2;
                            mem = Mem { index: Some(i), merged: true, base_secs: base, state_secs: mem.state_secs };
                            i
                        } else {
                            // A remembered placement in another year does
                            // not merge (the recorder's place lookup is
                            // per-year-file); the sitting starts again here.
                            file.push((date.clone(), s.end, 0));
                            let i = file.len() - 1;
                            mem = Mem { index: Some(i), merged: false, base_secs: 0, state_secs: mem.state_secs };
                            i
                        }
                    }
                };
                file[idx].2 = mem.base_secs + s.secs;
                file[idx].1 = file[idx].1.max(s.end);
                self.memory.insert(s.key, mem);
                self.flushed_order.push((*s).clone());
            }
        }
        // Book totals: each flushed snapshot adds its growth over the last
        // applied one; the first application counts the session (unless
        // merged) and the day.
        for s in batch {
            let mut mem = self.memory.get(&s.key).copied().unwrap_or_else(Mem::fresh);
            let grew = s.secs.saturating_sub(mem.state_secs.unwrap_or(0));
            let first = mem.state_secs.is_none();
            if first && !mem.merged {
                self.stats.sessions += 1;
            }
            let dated = Dated { day: s.day, start: s.start, end: s.end, tz_offset_mins: 0 };
            // Growth is per field over the last applied snapshot (the
            // `Totals::minus` the recorder applies), not derived from the
            // secs growth: pages grow by pages, not by secs/30.
            let prev_pages = mem.state_secs.map(|s| s / 30).unwrap_or(0);
            self.stats.apply_sitting(
                Totals {
                    secs: grew,
                    pages: (s.secs / 30).saturating_sub(prev_pages),
                    chars: grew * 20,
                    timed_secs: grew,
                    ..Default::default()
                },
                if first { Some(dated) } else { None },
            );
            mem.state_secs = Some(s.secs);
            self.memory.insert(s.key, mem);
        }
    }

    fn reopen(&mut self) {
        // A fresh recorder remembers nothing; a fresh tracker's keys restart
        // at 0, so its next sitting reuses key 0 — the collision the merge
        // rule absorbs. Replays stay within a lifetime: the position worker
        // retries a failed batch against the same recorder, never a fresh
        // one, so `flushed_order` resets with the memory.
        self.memory.clear();
        self.lifetime += 1;
        self.flushed_order.clear();
    }

    fn check(&self, root: &Path, stats: &BookStats) -> Result<(), String> {
        for year in [2026, 2027] {
            let disk = read_year(root, year);
            let want = self.sessions.get(&year).cloned().unwrap_or_default();
            if disk.sessions.len() != want.len() {
                return Err(format!(
                    "year {year}: {} sessions on disk, model {}: disk {:?} want {:?}",
                    disk.sessions.len(),
                    want.len(),
                    disk.sessions.iter().map(|s| (s.id, s.date.clone(), s.secs)).collect::<Vec<_>>(),
                    want.iter().map(|(d, _, secs)| (d.clone(), *secs)).collect::<Vec<_>>()
                ));
            }
            for (i, (s, (date, _end, total))) in disk.sessions.iter().zip(want.iter()).enumerate() {
                if s.date != *date || s.secs != *total {
                    return Err(format!(
                        "year {year} session {}: disk ({}, {}) want ({date}, {total})",
                        i + 1,
                        s.date,
                        s.secs
                    ));
                }
            }
        }
        if *stats != self.stats {
            return Err(format!("book totals: disk {:?} want {:?}", stats, self.stats));
        }
        // The summary: its window is pinned to the real today, and its sums
        // recomputed from the model over that window.
        match read_summary(root) {
            Some(sum) => {
                if self.ever_grew {
                    #[allow(clippy::collapsible_if)]
                    if let Some(today) = Day::today() {
                        if sum.date != today.to_string() || sum.week_start != today.monday().to_string() {
                            return Err(format!("summary window wrong: {sum:?}, today {today}"));
                        }
                    }
                    let (Some(start), Some(end)) = (Day::parse(&sum.week_start), Day::parse(&sum.date)) else {
                        return Err(format!("summary window unparseable: {sum:?}"));
                    };
                    let (mut week, mut today_secs) = (0u64, 0u64);
                    for file in self.sessions.values() {
                        for (date, _, total) in file {
                            let d = Day::parse(date).unwrap();
                            if (start..=end).contains(&d) {
                                week += total;
                                if d == end {
                                    today_secs += total;
                                }
                            }
                        }
                    }
                    if (sum.today_secs, sum.week_secs) != (today_secs, week) {
                        return Err(format!(
                            "summary {:?} want today {today_secs} week {week}",
                            (sum.today_secs, sum.week_secs)
                        ));
                    }
                }
            }
            None => {
                if self.ever_grew {
                    return Err("summary missing after a flush".into());
                }
            }
        }
        Ok(())
    }
}

/// Op-sequence model (≤10 ops, two sitting keys, four days): grow, replay,
/// reopen, flush. After every flush the year files, book totals and summary
/// must match the oracle exactly. Runs raised: the merge-after-reopen shape
/// (a fresh sitting starting within `SESSION_MERGE_GAP` of the last
/// session's end) is a narrow corner of the day×offset space.
#[tear_pbt::test(runs = 400)]
fn recorder_replay_and_reopen_never_double_count() {
    use tear_pbt::prelude::*;

    let grow = {
        let day = r#gen::constant_from(DAYS).map(|d| Day::parse(d).unwrap());
        // Weighted toward the day's start: merge-after-reopen needs a fresh
        // sitting within `SESSION_MERGE_GAP` of the last session's end,
        // which uniform day offsets almost never produce.
        let start_off = r#gen::frequency([(3, r#gen::u64_range(0..=900)), (1, r#gen::u64_range(0..=86_300))]);
        let dur = r#gen::u64_range(0..=300);
        let secs = r#gen::u64_range(0..=600);
        r#gen::tuple((r#gen::u64_range(0..=1), day, start_off, dur, secs)).map(|(key, day, off, dur, secs)| {
            let base = day.start(0);
            Op::Grow(Snap { key, day, start: base + off, end: base + off + dur, secs })
        })
    };
    let ops = r#gen::vec(
        r#gen::frequency([
            (6, grow),
            (2, r#gen::u32_range(0..=5).map(Op::Replay)),
            (1, r#gen::constant(Op::Reopen)),
            (3, r#gen::constant(Op::Flush)),
            (1, r#gen::constant(Op::Derived)),
        ]),
        1..=10,
    );

    tear_pbt::property(ops, |cx, ops| {
        let _ = cx;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let mut r = recorder(&root);
        let mut stats = BookStats::default();
        let mut model = Model::default();
        let mut pending: Vec<Snap> = Vec::new();
        // Tracker shape: within one lifetime a sitting's day and start are
        // fixed, and its end and totals never shrink. Generated grows that
        // would teleport a sitting are normalized to the pinned values.
        let mut pinned: HashMap<u64, Snap> = HashMap::new();

        for (step, op) in ops.iter().enumerate() {
            match op {
                Op::Grow(s) => {
                    let s = match pinned.get(&s.key) {
                        Some(p) => Snap {
                            key: s.key,
                            day: p.day,
                            start: p.start,
                            end: s.end.max(p.end),
                            secs: s.secs.max(p.secs),
                        },
                        None => s.clone(),
                    };
                    pinned.insert(s.key, s.clone());
                    pending.push(s);
                }
                Op::Replay(which) => {
                    if !model.flushed_order.is_empty() {
                        pending.push(model.flushed_order[*which as usize % model.flushed_order.len()].clone());
                    }
                }
                Op::Reopen => {
                    r = recorder(&root);
                    model.reopen();
                    pinned.clear();
                }
                Op::Derived => {
                    r.write_derived().unwrap();
                }
                Op::Flush => {
                    if pending.is_empty() {
                        continue;
                    }
                    // The real caller coalesces by key before flushing
                    // (`write_stats` in store/position.rs retains only the
                    // latest snapshot per sitting, in order), so a batch
                    // never holds one key twice. Do the same here.
                    let mut coalesced: Vec<Snap> = Vec::new();
                    for s in std::mem::take(&mut pending) {
                        if let Some(old) = coalesced.iter_mut().find(|p| p.key == s.key) {
                            *old = s;
                        } else {
                            coalesced.push(s);
                        }
                    }
                    let pending = coalesced;
                    let sittings: Vec<Sitting> = pending.iter().map(Snap::sitting).collect();
                    r.write_sessions(&sittings).unwrap();
                    r.apply(&sittings, &mut stats);
                    r.state_saved(&sittings);
                    r.write_derived().unwrap();
                    model.observe(&pending);
                    if let Err(e) = model.check(&root, &stats) {
                        prop_assert!(false, "step {step}: {e}");
                    }
                }
            }
        }
    })
    // Every write is flushed to the disk, which can exceed the time limits on CI's Windows.
    .slow_case_ms(if cfg!(windows) { None } else { Some(2000) })
    .total_generation_timeout_ms(if cfg!(windows) { None } else { Some(30_000) })
    .check();
}

/// Two-year batch atomicity: block the second year's file, flush, unblock,
/// retry — year 1's placement is remembered, so the retry neither merges a
/// sitting into itself nor double-counts the book totals. Replaying the
/// batch afterwards still counts nothing new.
#[tear_pbt::test]
fn failed_second_year_is_remembered_and_retry_does_not_double_count() {
    use tear_pbt::prelude::*;

    let inputs = r#gen::tuple((
        // Day 2 is always in the next year: the batch spans two year files.
        r#gen::constant_from(["2027-01-01", "2027-01-04"]),
        r#gen::u64_range(0..=300),
        r#gen::u64_range(0..=600),
    ));

    tear_pbt::property(inputs, |cx, (day2, dur, secs)| {
        let _ = cx;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let mut r = recorder(&root);
        let mut stats = BookStats::default();
        let snap = |day_s: &str, key: u64| {
            let day = Day::parse(day_s).unwrap();
            Snap { key, day, start: day.start(0) + 100, end: day.start(0) + 100 + dur, secs }
        };
        let batch: Vec<Sitting> = [snap("2026-12-31", 0), snap(day2, 1)].iter().map(Snap::sitting).collect();

        // Block year 2's atomic write (its `.tmp` is a directory), the
        // failure the per-file placement memory exists for: year 1 is
        // written and remembered before year 2 fails. (Blocking the year
        // file itself would fail the read in placement, before any write.)
        let year2_tmp = root.join("stats").join(format!("{}.json.tmp", Day::parse(day2).unwrap().year()));
        std::fs::create_dir_all(year2_tmp.parent().unwrap()).unwrap();
        std::fs::create_dir(&year2_tmp).unwrap();
        prop_assert!(r.write_sessions(&batch).is_err(), "blocked year 2 accepted");
        prop_assert_eq!(read_year(&root, 2026).sessions.len(), 1, "year 1 not written first");
        std::fs::remove_dir(&year2_tmp).unwrap();

        r.write_sessions(&batch).unwrap();
        r.apply(&batch, &mut stats);
        r.state_saved(&batch);
        r.write_derived().unwrap();

        let y1 = read_year(&root, 2026);
        let y2 = read_year(&root, Day::parse(day2).unwrap().year());
        prop_assert_eq!(y1.sessions.iter().map(|s| s.secs).collect::<Vec<_>>(), [secs], "year 1 double-counted");
        prop_assert_eq!(y2.sessions.iter().map(|s| s.secs).collect::<Vec<_>>(), [secs], "year 2 wrong");
        prop_assert_eq!(stats.read_secs, secs * 2, "book totals double-counted");
        prop_assert_eq!(stats.sessions, 2, "sessions double-counted");
        prop_assert_eq!(stats.days_read, 2, "days double-counted");

        r.write_sessions(&batch).unwrap();
        r.apply(&batch, &mut stats);
        r.state_saved(&batch);
        prop_assert_eq!(stats.read_secs, secs * 2, "replayed batch grew totals");
        prop_assert_eq!(stats.sessions, 2, "replayed batch added a session");
        prop_assert_eq!(read_year(&root, 2026).sessions.len(), 1, "replay split year 1");
    })
    // Every write is flushed to the disk, which can exceed the time limits on CI's Windows.
    .slow_case_ms(if cfg!(windows) { None } else { Some(2000) })
    .total_generation_timeout_ms(if cfg!(windows) { None } else { Some(30_000) })
    .check();
}

/// `BookStats::apply_sitting`: totals add, the first read moves only
/// earlier, and a day counts only when it passes the last day read — days
/// seen out of order count once, when still ahead of the last.
#[tear_pbt::test]
fn book_stats_apply_sitting_counts_each_day_once() {
    use tear_pbt::prelude::*;

    let steps = r#gen::vec(
        r#gen::tuple((
            r#gen::constant_from(DAYS).map(|d| Day::parse(d).unwrap()),
            r#gen::u64_range(0..=3_600),
            r#gen::u64_range(0..=600),
        )),
        0..=10,
    );

    tear_pbt::property(steps, |cx, steps| {
        let _ = cx;
        let mut stats = BookStats::default();
        for (day, off, secs) in &steps {
            let dated = Dated { day: *day, start: day.start(0) + off, end: day.start(0) + off + 60, tz_offset_mins: 0 };
            let totals =
                Totals { secs: *secs, pages: secs / 30, chars: secs * 20, timed_secs: *secs, ..Default::default() };
            let before = stats.clone();
            stats.apply_sitting(totals, Some(dated));
            prop_assert_eq!(stats.read_secs, before.read_secs + secs, "secs");
            prop_assert_eq!(stats.read_pages, before.read_pages + secs / 30, "pages");
            prop_assert_eq!(stats.read_chars, before.read_chars + secs * 20, "chars");
            prop_assert_eq!(stats.timed_secs, before.timed_secs + secs, "timed");
            let want_first = before.first_read == 0 || dated.start < before.first_read;
            if want_first {
                prop_assert_eq!(stats.first_read, dated.start, "first_read");
                prop_assert_eq!(stats.first_read_day, day.to_string(), "first_read_day");
            } else {
                prop_assert_eq!(stats.first_read, before.first_read, "first_read moved later");
                prop_assert_eq!(stats.first_read_day, before.first_read_day, "first_read_day moved");
            }
            let ahead = Day::parse(&before.last_read_day).is_none_or(|last| *day > last);
            if ahead {
                prop_assert_eq!(stats.days_read, before.days_read + 1, "days_read");
                prop_assert_eq!(stats.last_read_day, day.to_string(), "last_read_day");
            } else {
                prop_assert_eq!(stats.days_read, before.days_read, "days_read grew for a stale day");
                prop_assert_eq!(stats.last_read_day, before.last_read_day, "last_read_day moved back");
            }
        }
    })
    .check();
}
