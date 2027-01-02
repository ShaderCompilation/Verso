//! Reading statistics summed for the Reading Stats screen: pure functions
//! over the sessions of every `stats/YYYY.json` and the records of
//! `stats/books.json`, loaded once when the screen opens, so switching
//! tabs, periods or months reads nothing from disk.
//!
//! A session belongs to the local day it was recorded on (its `date`) and
//! shows its times in the offset it was read in (`tz_offset_mins`), so
//! travelling never moves past reading to another day or hour. Weeks run
//! Monday to Sunday; a month's weekly bars are its calendar rows, weeks
//! clipped to the month (4 to 6). A book counts as finished in each period
//! one of its finished dates falls in, once per period; a book finished on a
//! day nobody knows (before statistics, or imported) counts only in
//! All-time. Pace comes only from timed forward turns: `chars / timed_secs`.
//!
//! Listening is time like reading, kept apart in `Totals::listening_secs` so
//! a view can say how much of each there was. A day or a book listened to
//! counts as one read: in the days read, the streak without a goal, the shades,
//! the book lines and the reads. Pages, pace, sessions, [`Habits`] and records
//! stay reading's alone, and a time goal takes listening in only when it says
//! so ([`Goal`], also in its streak).
//!
//! Every view counts minutes the same way, with [`mins`]: rounded to the
//! nearest, so 29 min 50 s is 30 min in the totals, the goal line, the bars,
//! the calendar and its shades, and meets a 30 min goal.
//!
//! The daily goal is one [`Goal`]: a measure (time or screen pages) and a
//! target, from settings (`Goal::chosen`). Under a page goal the
//! streaks, chart bars and calendar cells count pages (`Measure::amount`);
//! with no goal (target 0) everything is time. "Read" checks stay on time
//! (`secs > 0`), so a day with time but no pages is shade 1 and shows "0 p"
//! under a page goal.
//!
//! The loaded history is fixed while the screen is open, so what a view
//! asks for on every touch is cheap: the Books lists are built once, and a
//! day's sessions are found by binary search.
//!
//! Beyond the views, the history answers what the phone screens need:
//! [`History::compared`] for a period's like-for-like comparison,
//! [`History::habits`] and [`History::weekly`], a book's own
//! [`History::calendar_of`], [`History::book_day`] and
//! [`History::books_in`], and a book's [`History::reads`] — each reading
//! between its finishes — with [`History::this_read`] for the finish screen.
use super::store::{self, Books, ReadingSession};
use super::{Day, Totals};
use crate::clock::{LocalTime, civil_from_days, days_from_civil};
use crate::stats::goal::GoalKind;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

/// Minutes a day needs to keep a streak going when no goal is set.
pub const STREAK_MIN_MINS: u64 = 1;
/// Timed forward turns shorter than this in total give no pace: a few
/// pages can say anything.
pub const MIN_PACE_SECS: u64 = 120;

/// Whole minutes as every view shows them: rounded to the nearest. A time
/// that rounds to 0 shows as `< 1 min`.
pub fn mins(secs: u64) -> u64 {
    (secs + 30) / 60
}

/// What a day is counted in toward the daily goal: minutes, or pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Measure {
    #[default]
    Time,
    Pages,
}
impl From<GoalKind> for Measure {
    fn from(kind: GoalKind) -> Self {
        match kind {
            GoalKind::Time => Measure::Time,
            GoalKind::Pages => Measure::Pages,
        }
    }
}
impl Measure {
    /// A day's amount in this measure: minutes as every view shows them, or
    /// screen pages.
    pub fn amount(self, totals: &Totals) -> u64 {
        match self {
            Measure::Time => mins(totals.secs),
            Measure::Pages => totals.pages,
        }
    }

    /// The darkest shade's floor with a goal: 50 minutes, or 80 pages.
    fn shade_floor(self) -> u64 {
        match self {
            Measure::Time => 50,
            Measure::Pages => 80,
        }
    }
}

/// The daily reading goal: a target in one measure. Target 0 is no goal,
/// whatever its measure: then everything shows time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Goal {
    pub measure: Measure,
    pub target: u64,
    /// Listening counts toward a time goal (`counting_listening`).
    pub listening: bool,
}
impl Goal {
    /// The goal of one measure at one target: a target of 0 is no goal, in
    /// time. One derivation for settings and for the goal picker's choice.
    pub fn from_kind(measure: Measure, target: u64) -> Self {
        if target > 0 { Goal { measure, target, listening: false } } else { Goal::default() }
    }

    /// The goal of the chosen kind, of the minutes and pages saved for each;
    /// a kind whose value is 0 is no goal, in time.
    pub fn chosen(kind: GoalKind, mins: u32, pages: u32) -> Self {
        let target = match kind {
            GoalKind::Time => mins,
            GoalKind::Pages => pages,
        };
        Self::from_kind(Measure::from(kind), u64::from(target))
    }

    /// This goal with `listening` (the setting) counted toward it. Only a
    /// time goal takes it in: a page goal, or none, stays reading's.
    pub fn counting_listening(self, listening: bool) -> Self {
        Self { listening, ..self }
    }

    /// Whether listening adds to what this goal is judged by.
    pub fn counts_listening(self) -> bool {
        self.listening && self.measure == Measure::Time && self.target > 0
    }

    /// What `totals` amount to toward this goal, in its measure.
    pub fn amount(self, totals: &Totals) -> u64 {
        if self.counts_listening() { mins(totals.time()) } else { self.measure.amount(totals) }
    }

    /// Whether `totals` reached this goal's target.
    pub fn met(self, totals: &Totals) -> bool {
        self.target > 0 && self.amount(totals) >= self.target
    }
}

/// How long an Overview period runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Week,
    Month,
    Year,
    AllTime,
}

/// A run of local days, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    pub span: Span,
    pub first: Day,
    pub last: Day,
}
impl Period {
    pub fn contains(&self, day: Day) -> bool {
        (self.first..=self.last).contains(&day)
    }
}

/// What a period read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub totals: Totals,
    /// Days with any reading or listening.
    pub days_read: u32,
    pub books_finished: u32,
}
impl Summary {
    /// The average time on a day read, not on every day of the period.
    pub fn secs_per_reading_day(&self) -> u64 {
        self.totals.time().checked_div(u64::from(self.days_read)).unwrap_or(0)
    }
}

/// How a period compares with the one before it, for the Overview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compared {
    /// The previous period, clipped while the current one is running to as
    /// many days as that has run.
    pub previous: Period,
    pub totals: Totals,
    /// Sessions in the previous period, as clipped.
    pub sessions: u32,
    /// The previous period starts within recorded history, so comparing
    /// whole periods says something.
    pub covered: bool,
}

/// The current week and today with the goal: what Home's card and the
/// statistics overview both show, from one computation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Weekly {
    pub goal: Goal,
    pub today: Totals,
    pub week: Totals,
    /// Days read in the week.
    pub days_read: u32,
    /// Monday to Sunday.
    pub days: Vec<Totals>,
    /// 0 for Monday through 6 for Sunday.
    pub today_index: u32,
    pub has_reading: bool,
    pub goal_met_today: bool,
}

impl Totals {
    /// Seconds read and listened.
    pub fn time(&self) -> u64 {
        self.secs + self.listening_secs
    }

    /// Words per minute, taking five characters as a word; None under
    /// `MIN_PACE_SECS` of timed turns, or below one word a minute (a
    /// title page stared at), so callers fall back to another estimate.
    pub fn words_per_min(&self) -> Option<u32> {
        let wpm = (self.timed_secs >= MIN_PACE_SECS).then(|| (self.chars * 12 / self.timed_secs) as u32);
        wpm.filter(|&w| w > 0)
    }
}

/// One bar of a period's chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub first: Day,
    pub last: Day,
    pub totals: Totals,
    /// Sessions in the bar, for a chart counted in sessions.
    pub sessions: u32,
}

/// A month (or any period) as a Monday-first calendar grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calendar {
    /// Empty cells before the first day.
    pub lead: usize,
    /// Each day and what it read.
    pub days: Vec<(Day, Totals)>,
}
impl Calendar {
    pub fn rows(&self) -> usize {
        (self.lead + self.days.len()).div_ceil(7)
    }
}

/// How dark a calendar day is: 0 (not read or listened to) to 3. With a goal, 2
/// means the day met it, as the goal counts; without one (target 0, whatever
/// its measure), half an hour of time. A day with time but nothing the goal
/// counts, such as no pages under a page goal, is shade 1: it was read.
pub fn shade(totals: &Totals, goal: Goal) -> u8 {
    if totals.time() == 0 {
        return 0;
    }
    let (amount, light, full) = match goal.target {
        0 => (mins(totals.time()), 30, 55),
        target => (goal.amount(totals), target, (target * 8 / 5).max(goal.measure.shade_floor())),
    };
    match amount {
        a if a >= full => 3,
        a if a >= light => 2,
        _ => 1,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Streaks {
    /// Through today, or through yesterday while today isn't read yet.
    pub current: u32,
    pub longest: u32,
}

/// Reading habits over a period, and the most-read day, month and year of
/// the whole history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Habits {
    pub sessions: u32,
    /// Time read in the period.
    pub secs: u64,
    pub longest_session_secs: u64,
    /// Seconds by when the session started, on the clock it was read on:
    /// morning (06:00–12:00), afternoon (12:00–18:00), evening (18:00–22:00)
    /// and night (22:00–06:00).
    pub morning_secs: u64,
    pub afternoon_secs: u64,
    pub evening_secs: u64,
    pub night_secs: u64,
    /// Monday to Sunday.
    pub weekday_secs: [u64; 7],
    /// The most-read day of the whole history, by time.
    pub best_day: Option<(Day, Totals)>,
    /// The most-read month, as its first day.
    pub best_month: Option<(Day, Totals)>,
    pub best_year: Option<(i32, Totals)>,
}
impl Habits {
    /// The average time of a session in the period; 0 with no sessions.
    pub fn average_session_secs(&self) -> u64 {
        self.secs.checked_div(u64::from(self.sessions)).unwrap_or(0)
    }
}

/// A session with the name of its book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    pub day: Day,
    pub session: &'a ReadingSession,
    /// Empty when no record names the book.
    pub title: &'a str,
}
impl Entry<'_> {
    /// Start and end on the clock where it was read.
    pub fn times(&self) -> (LocalTime, LocalTime) {
        let s = self.session;
        let at = |unix: u64| {
            let secs = (unix as i64 + i64::from(s.tz_offset_mins) * 60).rem_euclid(86_400);
            LocalTime { hour: (secs / 3600) as u8, minute: (secs % 3600 / 60) as u8 }
        };
        (at(s.start), at(s.end.max(s.start)))
    }
}

/// One book's reading on a single day, summed across its sessions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayBook<'a> {
    pub book_id: &'a str,
    /// Empty when no record names the book.
    pub title: &'a str,
    pub totals: Totals,
    pub sessions: u32,
    /// Start and end of the single session when `sessions == 1`.
    pub times: Option<(LocalTime, LocalTime)>,
}

/// What one day read, its sessions newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DayDetail<'a> {
    pub totals: Totals,
    pub sessions: Vec<Entry<'a>>,
}
impl<'a> DayDetail<'a> {
    /// Sessions summed by book, most time first (then title, then id).
    pub fn by_book(&self) -> Vec<DayBook<'a>> {
        let mut by_id: HashMap<&'a str, DayBook<'a>> = HashMap::new();
        for entry in &self.sessions {
            let book = by_id.entry(&entry.session.book_id).or_insert_with(|| DayBook {
                book_id: &entry.session.book_id,
                title: entry.title,
                totals: Totals::default(),
                sessions: 0,
                times: Some(entry.times()),
            });
            book.totals = book.totals.plus(entry.session.totals());
            book.sessions += 1;
            if book.sessions > 1 {
                book.times = None;
            }
        }
        let mut books: Vec<_> = by_id.into_values().collect();
        books.sort_by(|a, b| b.totals.secs.cmp(&a.totals.secs).then((a.title, a.book_id).cmp(&(b.title, b.book_id))));
        books
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Books read, listened to or finished, most time first.
    All,
    /// Books finished, latest finish first.
    Finished,
}

/// A book's line in the Books tab and its Book Stats sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookLine {
    pub id: String,
    /// Empty when no record names the book.
    pub title: String,
    pub authors: String,
    /// Zero for a book finished without time recorded in Verso.
    pub totals: Totals,
    /// Reading sessions: 0 for a book only listened to.
    pub sessions: u32,
    /// These days count listening too.
    pub days_read: u32,
    pub first_read: Option<Day>,
    pub last_read: Option<Day>,
    /// Oldest first; empty when it was finished on a day nobody knows.
    pub finished_dates: Vec<Day>,
    pub finished: bool,
}
impl BookLine {
    fn ever_finished(&self) -> bool {
        self.finished || !self.finished_dates.is_empty()
    }
}

/// One reading of a book: its sessions and listening up to a finish, or after
/// the last one while it is being read again. Built by [`History::reads`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    /// 1-based, oldest first.
    pub index: u32,
    /// The first and last day read or listened to in it; None without any.
    pub first_day: Option<Day>,
    pub last_day: Option<Day>,
    /// The day it was finished; None while it hasn't ended, or when it
    /// ended on a day nobody recorded.
    pub finish_day: Option<Day>,
    /// A finish ended this read.
    pub ended: bool,
    pub totals: Totals,
    pub sessions: u32,
    pub days_read: u32,
    /// The longest single session in it, for the book page's figures.
    pub longest_session_secs: u64,
}
impl Read {
    fn start(index: u32) -> Self {
        Self {
            index,
            first_day: None,
            last_day: None,
            finish_day: None,
            ended: false,
            totals: Totals::default(),
            sessions: 0,
            days_read: 0,
            longest_session_secs: 0,
        }
    }
    /// Adds a part; its day counts once, parts coming oldest first.
    fn add(&mut self, part: &Part) {
        self.totals = self.totals.plus(part.totals);
        self.sessions += u32::from(part.session);
        self.longest_session_secs = self.longest_session_secs.max(part.totals.secs);
        if self.last_day != Some(part.day) {
            self.days_read += 1;
        }
        self.first_day.get_or_insert(part.day);
        self.last_day = Some(part.day);
    }
}

/// Seconds listened each day, by book.
type Listening = BTreeMap<Day, BTreeMap<String, u64>>;

/// Time in one book: a reading session, or all its listening on one day.
struct Part<'a> {
    day: Day,
    book_id: &'a str,
    totals: Totals,
    session: bool,
}

/// `sessions` (oldest first) and `listening` together, by day.
fn parts<'a>(
    sessions: &'a [(Day, ReadingSession)],
    listening: impl Iterator<Item = (&'a Day, &'a BTreeMap<String, u64>)>,
) -> Vec<Part<'a>> {
    let read =
        sessions.iter().map(|(day, s)| Part { day: *day, book_id: &s.book_id, totals: s.totals(), session: true });
    let heard = listening.flat_map(|(day, books)| {
        books.iter().map(|(id, secs)| Part {
            day: *day,
            book_id: id,
            totals: Totals { listening_secs: *secs, ..Default::default() },
            session: false,
        })
    });
    let mut parts: Vec<_> = read.chain(heard).collect();
    parts.sort_by_key(|part| part.day);
    parts
}

struct Record {
    title: String,
    authors: String,
    finished: bool,
    dates: Vec<Day>,
}

/// Every recorded session and book, ready to sum.
pub struct History {
    today: Day,
    /// Oldest first.
    sessions: Vec<(Day, ReadingSession)>,
    days: BTreeMap<Day, Totals>,
    listening: Listening,
    books: BTreeMap<String, Record>,
    /// The first and the last day read or finished; today without either.
    earliest: Day,
    latest: Day,
    /// Books read, listened to or finished, most time first.
    lines: Vec<BookLine>,
    /// Those finished, latest finish first, as indexes into `lines`.
    finished: Vec<usize>,
}

impl History {
    /// Reads every yearly file and `books.json`. `today` is None while the
    /// clock isn't set: the last day read or finished stands for it.
    pub fn load(root: &Path, today: Option<Day>) -> Self {
        let years = std::fs::read_dir(store::dir(root)).into_iter().flatten().flatten().filter_map(|entry| {
            let name = entry.file_name();
            let year = name.to_str()?.strip_suffix(".json")?;
            (year.len() == 4).then(|| year.parse::<i32>().ok()).flatten()
        });
        let sessions = years.flat_map(|year| store::read_year(root, year).sessions);
        Self::new(sessions.collect(), store::read_books(root), today)
    }

    pub fn new(sessions: Vec<ReadingSession>, books: Books, today: Option<Day>) -> Self {
        // A session with no whole second read (an older build split one at
        // midnight that way) reads as nothing: no day read, no untimed book.
        let mut listening = Listening::new();
        for s in sessions.iter().filter(|s| s.listening_secs > 0) {
            if let Some(day) = Day::parse(&s.date) {
                *listening.entry(day).or_default().entry(s.book_id.clone()).or_default() += s.listening_secs;
            }
        }
        let sessions = sessions.into_iter().filter(|s| s.secs > 0);
        let mut sessions: Vec<_> = sessions.filter_map(|s| Some((Day::parse(&s.date)?, s))).collect();
        sessions.sort_by_key(|(day, s)| (*day, s.start));
        let mut days: BTreeMap<Day, Totals> = BTreeMap::new();
        for (day, s) in &sessions {
            let total = days.entry(*day).or_default();
            *total = total.plus(s.totals());
        }
        let books: BTreeMap<_, _> = books
            .books
            .into_iter()
            .map(|(id, r)| {
                let mut dates: Vec<Day> = r.finished_dates.iter().filter_map(|d| Day::parse(d)).collect();
                // A day twice was two finishes that day: one in the views.
                dates.sort();
                dates.dedup();
                (id, Record { title: r.title, authors: r.authors, finished: r.finished, dates })
            })
            .collect();
        let first = books.values().filter_map(|r| r.dates.first().copied());
        let last = books.values().filter_map(|r| r.dates.last().copied());
        let earliest = sessions.first().map(|(day, _)| *day).into_iter().chain(first).min();
        let latest = sessions.last().map(|(day, _)| *day).into_iter().chain(last).max();
        // An empty history with no clock shows nothing, so any day will do.
        let today = today.or(latest.max(listening.keys().next_back().copied())).unwrap_or(Day(0));
        let (earliest, latest) = (earliest.unwrap_or(today).min(today), latest.unwrap_or(today));
        let lines = book_lines(&parts(&sessions, listening.iter()), &books);
        let mut finished: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].ever_finished()).collect();
        finished.sort_by(|&a, &b| {
            let (a, b) = (&lines[a], &lines[b]);
            b.finished_dates.last().cmp(&a.finished_dates.last()).then((&a.title, &a.id).cmp(&(&b.title, &b.id)))
        });
        Self { today, sessions, days, listening, books, earliest, latest, lines, finished }
    }

    pub fn today(&self) -> Day {
        self.today
    }

    /// What `day` read, all books together.
    pub fn totals_on(&self, day: Day) -> Totals {
        self.days.get(&day).copied().unwrap_or_default()
    }

    fn listened_on(&self, day: Day) -> u64 {
        self.listening.get(&day).map_or(0, |books| books.values().sum())
    }

    /// Nothing read, listened to or finished.
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
            && self.listening.is_empty()
            && !self.books.values().any(|r| r.finished || !r.dates.is_empty())
    }

    /// Listening is all the time recorded here: no reading session, but
    /// some listening.
    pub fn listen_only(&self) -> bool {
        self.sessions.is_empty() && !self.listening.is_empty()
    }

    /// What each book was listened to on `day`, in seconds, most first, with
    /// its name (empty when no record names it). `only` limits it to one book.
    pub fn listened_books(&self, day: Day, only: Option<&str>) -> Vec<(&str, &str, u64)> {
        let mut books: Vec<(&str, &str, u64)> = self
            .listening
            .get(&day)
            .into_iter()
            .flatten()
            .filter(|(id, _)| only.is_none_or(|only| only == *id))
            .map(|(id, secs)| (id.as_str(), self.books.get(id).map_or("", |r| r.title.as_str()), *secs))
            .collect();
        books.sort_by(|a, b| b.2.cmp(&a.2).then((a.1, a.0).cmp(&(b.1, b.0))));
        books
    }

    /// The first day read, listened to or finished; today without any.
    fn first_day(&self) -> Day {
        self.listening.keys().next().map_or(self.earliest, |&day| day.min(self.earliest))
    }

    /// The last such day.
    fn last_day(&self) -> Day {
        self.listening.keys().next_back().map_or(self.latest, |&day| day.max(self.latest))
    }

    /// Whether any reading session has been recorded, even if a finished date isn't.
    pub fn has_reading(&self) -> bool {
        !self.sessions.is_empty()
    }

    /// The current period of `span`.
    pub fn period(&self, span: Span) -> Period {
        self.around(span, self.today)
    }

    /// The period of `span` holding `day`.
    pub fn around(&self, span: Span, day: Day) -> Period {
        let year = |y: i32| (Day(days_from_civil(y, 1, 1)), Day(days_from_civil(y, 12, 31)));
        let (first, last) = match span {
            Span::Week => (day.monday(), Day(day.monday().0 + 6)),
            Span::Month => {
                let (y, m, _) = civil_from_days(day.0);
                let next = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
                (Day(days_from_civil(y, m, 1)), Day(days_from_civil(next.0, next.1, 1) - 1))
            }
            Span::Year => year(day.year()),
            // Through a year after today a clock once jumped to, no further:
            // one boot with the clock decades ahead must not widen the chart
            // for good.
            Span::AllTime => {
                let last = self.last_day().max(self.today).year().min(self.today.year() + 1);
                (year(self.first_day().year()).0, year(last).1)
            }
        };
        Period { span, first, last }
    }

    /// The period before or after, back to the one holding the first day
    /// read or finished and never past the current one.
    pub fn step(&self, period: Period, forward: bool) -> Option<Period> {
        if period.span == Span::AllTime {
            return None;
        }
        let next = match forward {
            true => self.around(period.span, period.last.next()),
            false => self.around(period.span, Day(period.first.0 - 1)),
        };
        (next.last >= self.first_day() && next.first <= self.today).then_some(next)
    }

    fn totals(&self, first: Day, last: Day) -> Totals {
        let read = self.days.range(first..=last).fold(Totals::default(), |total, (_, t)| total.plus(*t));
        let listening_secs = self.listening.range(first..=last).flat_map(|(_, books)| books.values()).sum();
        Totals { listening_secs, ..read }
    }

    /// Sessions read on the days `first..=last`.
    fn sessions_between(&self, first: Day, last: Day) -> u32 {
        let from = self.sessions.partition_point(|(day, _)| *day < first);
        let to = self.sessions.partition_point(|(day, _)| *day <= last);
        (to - from) as u32
    }

    pub fn summary(&self, period: Period) -> Summary {
        let days = period.first..=period.last;
        let read = self.days.range(days.clone()).map(|(day, _)| day);
        let days_read = read.chain(self.listening.range(days).map(|(day, _)| day)).collect::<BTreeSet<_>>().len();
        let finished = |r: &&Record| match period.span {
            Span::AllTime => r.finished || !r.dates.is_empty(),
            _ => r.dates.iter().any(|d| period.contains(*d)),
        };
        Summary {
            totals: self.totals(period.first, period.last),
            days_read: days_read as u32,
            books_finished: self.books.values().filter(finished).count() as u32,
        }
    }

    /// The current week and today with the goal: Home's card and the
    /// statistics overview both build from this, so they can't disagree.
    pub fn weekly(&self, goal: Goal) -> Weekly {
        let period = self.period(Span::Week);
        let summary = self.summary(period);
        let today = Totals { listening_secs: self.listened_on(self.today), ..self.totals_on(self.today) };
        Weekly {
            goal,
            today,
            week: summary.totals,
            days_read: summary.days_read,
            days: self.bars(period).iter().map(|bar| bar.totals).collect(),
            today_index: (self.today.0 - period.first.0).clamp(0, 6) as u32,
            has_reading: self.has_reading(),
            goal_met_today: goal.met(&today),
        }
    }

    /// How `period` compares with the one before it: all of the previous
    /// period, or while `period` is running as many of its days as have
    /// passed (so a running week compares like for like), what it read, and whether it lies
    /// fully inside recorded history. None for All-time.
    pub fn compared(&self, period: Period) -> Option<Compared> {
        if period.span == Span::AllTime {
            return None;
        }
        let before = self.around(period.span, Day(period.first.0 - 1));
        // A period that is over compares with the whole one before it, though
        // months and years differ in length.
        let last = if period.last <= self.today {
            before.last
        } else {
            Day(before.first.0 + (self.today.0 - period.first.0).max(0)).min(before.last)
        };
        Some(Compared {
            previous: Period { span: period.span, first: before.first, last },
            totals: self.totals(before.first, last),
            sessions: self.sessions_between(before.first, last),
            // Not `earliest`: a finish can be from years before statistics.
            covered: {
                let read = self.sessions.first().map(|(day, _)| *day);
                read.into_iter().chain(self.listening.keys().next().copied()).any(|day| before.first >= day)
            },
        })
    }

    /// Days for a week, calendar rows for a month, months for a year, years
    /// for All-time.
    pub fn bars(&self, period: Period) -> Vec<Bar> {
        let mut ranges = Vec::new();
        match period.span {
            Span::Week => ranges.extend((period.first.0..=period.last.0).map(|d| (Day(d), Day(d)))),
            Span::Month => {
                let mut first = period.first;
                while first <= period.last {
                    let last = Day(first.monday().0 + 6).min(period.last);
                    ranges.push((first, last));
                    first = last.next();
                }
            }
            Span::Year => {
                let y = period.first.year();
                for m in 1..=12 {
                    let month = self.around(Span::Month, Day(days_from_civil(y, m, 1)));
                    ranges.push((month.first, month.last));
                }
            }
            Span::AllTime => {
                for y in period.first.year()..=period.last.year() {
                    let year = self.around(Span::Year, Day(days_from_civil(y, 1, 1)));
                    ranges.push((year.first, year.last));
                }
            }
        }
        ranges
            .into_iter()
            .map(|(first, last)| Bar {
                first,
                last,
                totals: self.totals(first, last),
                sessions: self.sessions_between(first, last),
            })
            .collect()
    }

    /// The period's days as a Monday-first grid.
    pub fn calendar(&self, period: Period) -> Calendar {
        self.calendar_of(None, period)
    }

    /// Like `calendar`, with the totals limited to one book's. They carry the
    /// listening too, for `Goal::met`.
    pub fn calendar_of(&self, book: Option<&str>, period: Period) -> Calendar {
        let days = (period.first.0..=period.last.0)
            .map(|d| {
                let day = Day(d);
                let totals = match book {
                    Some(id) => Totals {
                        listening_secs: self.listening.get(&day).and_then(|books| books.get(id)).copied().unwrap_or(0),
                        ..self.book_totals(id, day)
                    },
                    None => Totals { listening_secs: self.listened_on(day), ..self.totals_on(day) },
                };
                (day, totals)
            })
            .collect();
        Calendar { lead: (period.first.0 - period.first.monday().0) as usize, days }
    }

    pub fn day(&self, day: Day) -> DayDetail<'_> {
        let first = self.sessions.partition_point(|(d, _)| *d < day);
        let last = self.sessions.partition_point(|(d, _)| *d <= day);
        let sessions = self.entries(&self.sessions[first..last]).collect();
        DayDetail { totals: self.days.get(&day).copied().unwrap_or_default(), sessions }
    }

    /// What `book` read on `day`, newest first.
    pub fn book_day(&self, book_id: &str, day: Day) -> DayDetail<'_> {
        let first = self.sessions.partition_point(|(d, _)| *d < day);
        let last = self.sessions.partition_point(|(d, _)| *d <= day);
        let sessions = self.entries(&self.sessions[first..last]).filter(|e| e.session.book_id == book_id).collect();
        DayDetail { totals: self.book_totals(book_id, day), sessions }
    }

    fn book_totals(&self, book_id: &str, day: Day) -> Totals {
        let first = self.sessions.partition_point(|(d, _)| *d < day);
        let last = self.sessions.partition_point(|(d, _)| *d <= day);
        self.sessions[first..last]
            .iter()
            .filter(|(_, s)| s.book_id == book_id)
            .fold(Totals::default(), |total, (_, s)| total.plus(s.totals()))
    }

    /// Consecutive days that met the goal, or with `STREAK_MIN_MINS` of
    /// reading or listening without one. Under a goal that counts listening, a day can
    /// meet it by listening alone.
    pub fn streaks(&self, goal: Goal) -> Streaks {
        let met = |day: Day| {
            let totals = Totals { listening_secs: self.listened_on(day), ..self.totals_on(day) };
            match goal.target {
                0 => mins(totals.time()) >= STREAK_MIN_MINS,
                _ => goal.met(&totals),
            }
        };
        let mut day = if met(self.today) { self.today } else { Day(self.today.0 - 1) };
        let mut current = 0;
        while met(day) {
            current += 1;
            day = Day(day.0 - 1);
        }
        let days: BTreeSet<Day> = self.days.keys().chain(self.listening.keys()).copied().collect();
        let (mut longest, mut run, mut previous) = (0, 0, None);
        for day in days.into_iter().filter(|&day| met(day)) {
            run = if previous == Some(Day(day.0 - 1)) { run + 1 } else { 1 };
            previous = Some(day);
            longest = longest.max(run);
        }
        Streaks { current, longest }
    }

    /// The reading habits of `period`, and the records of the whole
    /// history: the most-read day, month and year by time.
    pub fn habits(&self, period: Period) -> Habits {
        let mut habits = Habits::default();
        let first = self.sessions.partition_point(|(day, _)| *day < period.first);
        let last = self.sessions.partition_point(|(day, _)| *day <= period.last);
        for (day, session) in &self.sessions[first..last] {
            habits.sessions += 1;
            habits.secs += session.secs;
            habits.longest_session_secs = habits.longest_session_secs.max(session.secs);
            // The clock the session started on, in its own offset.
            let start =
                ((session.start as i64 + i64::from(session.tz_offset_mins) * 60).rem_euclid(86_400) / 3600) as u8;
            let bucket = match start {
                h if !(6..22).contains(&h) => &mut habits.night_secs,
                h if h < 12 => &mut habits.morning_secs,
                h if h < 18 => &mut habits.afternoon_secs,
                _ => &mut habits.evening_secs,
            };
            *bucket += session.secs;
            habits.weekday_secs[(day.0 - day.monday().0) as usize] += session.secs;
        }
        let mut months: BTreeMap<(i32, u8), Totals> = BTreeMap::new();
        let mut years: BTreeMap<i32, Totals> = BTreeMap::new();
        for (&day, totals) in &self.days {
            if totals.secs == 0 {
                continue;
            }
            if habits.best_day.is_none_or(|(_, best)| totals.secs > best.secs) {
                habits.best_day = Some((day, *totals));
            }
            let (year, month, _) = civil_from_days(day.0);
            let month_total = months.entry((year, month)).or_default();
            *month_total = month_total.plus(*totals);
            let year_total = years.entry(year).or_default();
            *year_total = year_total.plus(*totals);
        }
        habits.best_month = months
            .into_iter()
            .max_by_key(|(_, totals)| totals.secs)
            .map(|((year, month), totals)| (Day(days_from_civil(year, month, 1)), totals));
        habits.best_year = years.into_iter().max_by_key(|(_, totals)| totals.secs);
        habits
    }

    fn entry<'a>(&'a self, day: Day, session: &'a ReadingSession) -> Entry<'a> {
        Entry { day, session, title: self.books.get(&session.book_id).map_or("", |r| r.title.as_str()) }
    }

    /// `sessions`, newest first.
    fn entries<'a>(&'a self, sessions: &'a [(Day, ReadingSession)]) -> impl Iterator<Item = Entry<'a>> {
        sessions.iter().rev().map(|(day, session)| self.entry(*day, session))
    }

    /// A book's sessions, newest first. The test oracle for
    /// `session_indices` + `sessions_at`, which `BookSheet` caches instead.
    #[cfg(any(test, feature = "test-support"))]
    pub fn sessions_of(&self, book_id: &str) -> Vec<Entry<'_>> {
        self.entries(&self.sessions).filter(|e| e.session.book_id == book_id).collect()
    }

    /// The indexes into `sessions` of a book's sessions, newest first:
    /// the order `sessions_of` gives them in.
    pub fn session_indices(&self, book_id: &str) -> Vec<usize> {
        (0..self.sessions.len()).rev().filter(|&i| self.sessions[i].1.book_id == book_id).collect()
    }

    /// The entries at `session_indices`, skipping indexes past the end.
    pub fn sessions_at(&self, indices: &[usize]) -> Vec<Entry<'_>> {
        indices.iter().filter_map(|&i| self.sessions.get(i)).map(|(day, session)| self.entry(*day, session)).collect()
    }

    /// The books `filter` lists, in its order.
    pub fn books(&self, filter: Filter) -> Vec<&BookLine> {
        match filter {
            Filter::All => self.lines.iter().collect(),
            Filter::Finished => self.finished.iter().map(|&i| &self.lines[i]).collect(),
        }
    }

    /// A book read, listened to or finished.
    pub fn book(&self, id: &str) -> Option<&BookLine> {
        self.lines.iter().find(|b| b.id == id)
    }

    /// A book's reads, oldest first: its sessions and listening split at the
    /// days it was finished, one read for each finish (even one without any),
    /// and those after the last finish as the current, unfinished read. A
    /// book that is `done` (finished, not being re-read) has no current one:
    /// what was read after its last finish, such as its notes, belongs to the
    /// read that finish ended.
    /// A book finished on a day nobody recorded has one read that ended
    /// then. Empty for a book with no reading and no finish.
    pub fn reads(&self, book_id: &str, done: bool) -> Vec<Read> {
        let dates = self.books.get(book_id).map(|record| record.dates.as_slice()).unwrap_or_default();
        let mut parts = parts(&self.sessions, self.listening.iter());
        parts.retain(|part| part.book_id == book_id);
        let mut reads = Vec::new();
        let mut rest = parts.as_slice();
        if dates.is_empty() {
            let ended = self.books.get(book_id).is_some_and(|record| record.finished);
            if !rest.is_empty() || ended {
                let mut read = Read::start(1);
                rest.iter().for_each(|part| read.add(part));
                read.ended = ended;
                reads.push(read);
            }
            return reads;
        }
        for date in dates {
            let split = rest.partition_point(|part| part.day <= *date);
            let mut read = Read::start(reads.len() as u32 + 1);
            rest[..split].iter().for_each(|part| read.add(part));
            read.finish_day = Some(*date);
            read.ended = true;
            reads.push(read);
            rest = &rest[split..];
        }
        if !rest.is_empty() {
            let mut read = match reads.pop() {
                Some(last) if done => last,
                last => {
                    reads.extend(last);
                    Read::start(reads.len() as u32 + 1)
                }
            };
            rest.iter().for_each(|part| read.add(part));
            reads.push(read);
        }
        reads
    }

    /// The read the finish screen shows: the last of `reads`. None when the
    /// book has no reading and no finish on record.
    pub fn this_read(&self, book_id: &str, done: bool) -> Option<Read> {
        self.reads(book_id, done).pop()
    }

    /// The books read or listened to in `period`, most time first; their
    /// totals cover it.
    pub fn books_in(&self, period: Period) -> Vec<BookLine> {
        let first = self.sessions.partition_point(|(day, _)| *day < period.first);
        let last = self.sessions.partition_point(|(day, _)| *day <= period.last);
        let listening = self.listening.range(period.first..=period.last);
        let mut lines = book_lines(&parts(&self.sessions[first..last], listening), &self.books);
        lines.retain(|line| line.totals.time() > 0);
        lines
    }
}

/// Every book in `parts` (oldest first) or finished, most time first.
fn book_lines(parts: &[Part], books: &BTreeMap<String, Record>) -> Vec<BookLine> {
    let mut lines: HashMap<&str, BookLine> = HashMap::new();
    let line = |id: &str| BookLine {
        id: id.to_owned(),
        title: String::new(),
        authors: String::new(),
        totals: Totals::default(),
        sessions: 0,
        days_read: 0,
        first_read: None,
        last_read: None,
        finished_dates: Vec::new(),
        finished: false,
    };
    for part in parts {
        let book = lines.entry(part.book_id).or_insert_with(|| line(part.book_id));
        book.totals = book.totals.plus(part.totals);
        book.sessions += u32::from(part.session);
        if book.last_read != Some(part.day) {
            book.days_read += 1;
        }
        book.first_read.get_or_insert(part.day);
        book.last_read = Some(part.day);
    }
    for (id, record) in books {
        let book = lines.entry(id).or_insert_with(|| line(id));
        book.title.clone_from(&record.title);
        book.authors.clone_from(&record.authors);
        book.finished = record.finished;
        book.finished_dates.clone_from(&record.dates);
    }
    let mut lines: Vec<_> = lines.into_values().filter(|b| b.totals.time() > 0 || b.ever_finished()).collect();
    lines.sort_by(|a, b| b.totals.time().cmp(&a.totals.time()).then((&a.title, &a.id).cmp(&(&b.title, &b.id))));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::store::BookRecord;

    fn day(text: &str) -> Day {
        Day::parse(text).unwrap()
    }
    /// `mins` of reading in `book` from `hour` UTC on `date`, a page a minute.
    fn session(book: &str, date: &str, hour: u64, mins: u64) -> ReadingSession {
        let start = day(date).start(0) + hour * 3600;
        ReadingSession {
            book_id: book.into(),
            date: date.into(),
            start,
            end: start + mins * 60,
            secs: mins * 60,
            pages: mins,
            chars: mins * 1200,
            timed_secs: mins * 60,
            ..Default::default()
        }
    }
    fn record(title: &str, finished: bool, dates: &[&str]) -> BookRecord {
        BookRecord {
            title: title.into(),
            finished,
            finished_dates: dates.iter().map(|d| d.to_string()).collect(),
            ..Default::default()
        }
    }
    fn history(sessions: Vec<ReadingSession>, books: &[(&str, BookRecord)], today: &str) -> History {
        let books =
            Books { books: books.iter().map(|(id, r)| (id.to_string(), r.clone())).collect(), ..Default::default() };
        History::new(sessions, books, Some(day(today)))
    }
    fn mins(bars: &[Bar]) -> Vec<u64> {
        bars.iter().map(|b| b.totals.secs / 60).collect()
    }
    fn goal(measure: Measure, target: u64) -> Goal {
        Goal { measure, target, ..Default::default() }
    }
    fn time_goal(target: u64) -> Goal {
        goal(Measure::Time, target)
    }
    fn pages_goal(target: u64) -> Goal {
        goal(Measure::Pages, target)
    }
    fn totals(secs: u64, pages: u64) -> Totals {
        Totals { secs, pages, ..Default::default() }
    }
    fn bounds(p: Period) -> (String, String) {
        (p.first.to_string(), p.last.to_string())
    }

    #[test]
    fn periods_sum_their_days_into_bars_and_step_within_the_history() {
        // Tuesday 1 December 2026; November started on a Sunday.
        let h = history(
            vec![
                session("a", "2025-06-15", 20, 45),
                session("b", "2026-11-01", 9, 20),
                session("b", "2026-11-29", 21, 60),
                session("a", "2026-11-30", 21, 30),
                session("a", "2026-12-01", 8, 10),
                session("b", "2026-12-01", 21, 10),
            ],
            &[],
            "2026-12-01",
        );
        let week = h.period(Span::Week);
        assert_eq!(bounds(week), ("2026-11-30".into(), "2026-12-06".into()));
        let summary = h.summary(week);
        assert_eq!((summary.totals.secs / 60, summary.totals.pages, summary.days_read), (50, 50, 2));
        assert_eq!(summary.secs_per_reading_day(), 25 * 60);
        assert_eq!(mins(&h.bars(week)), [30, 20, 0, 0, 0, 0, 0]);
        assert_eq!(h.step(week, true), None, "never past the current week");
        let before = h.step(week, false).unwrap();
        assert_eq!((bounds(before).0.as_str(), h.summary(before).totals.secs / 60), ("2026-11-23", 60));
        // A month's bars are its calendar rows: Monday to Sunday, clipped.
        let november = h.step(h.period(Span::Month), false).unwrap();
        assert_eq!(bounds(november), ("2026-11-01".into(), "2026-11-30".into()));
        let bars = h.bars(november);
        assert_eq!(mins(&bars), [20, 0, 0, 0, 60, 30]);
        assert_eq!((bars[0].last.to_string(), bars[5].first.to_string()), ("2026-11-01".into(), "2026-11-30".into()));
        assert_eq!(h.bars(h.period(Span::Month)).len(), 5);
        let year = h.period(Span::Year);
        assert_eq!(mins(&h.bars(year)), [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 110, 20]);
        // Back to the period of the first day read, and no further.
        let last_year = h.step(year, false).unwrap();
        assert_eq!((h.summary(last_year).totals.secs / 60, h.step(last_year, false)), (45, None));
        let june = h.around(Span::Month, day("2025-06-15"));
        assert_eq!(h.step(june, false), None);
        assert!(h.step(h.around(Span::Week, day("2025-06-15")), false).is_none());
        let all = h.period(Span::AllTime);
        assert_eq!(bounds(all), ("2025-01-01".into(), "2026-12-31".into()));
        assert_eq!((mins(&h.bars(all)), h.summary(all).days_read, h.step(all, false)), (vec![45, 130], 5, None));
        // A year a clock once jumped to stays in All-time; with the clock
        // unset, the last day read stands for today.
        let ahead = vec![session("a", "2026-11-30", 9, 10), session("a", "2027-02-01", 9, 10)];
        let h2 = History::new(ahead.clone(), Books::default(), Some(day("2026-12-01")));
        let all = h2.period(Span::AllTime);
        assert_eq!((bounds(all).1.as_str(), mins(&h2.bars(all))), ("2027-12-31", vec![10, 10]));
        // A clock decades ahead is not charted.
        let far = vec![session("a", "2026-11-30", 9, 10), session("a", "2090-02-01", 9, 10)];
        let h3 = History::new(far, Books::default(), Some(day("2026-12-01")));
        let all = h3.period(Span::AllTime);
        assert_eq!((bounds(all).1.as_str(), h3.bars(all).len()), ("2027-12-31", 2));
        let h2 = History::new(ahead, Books::default(), None);
        assert_eq!(h2.today(), day("2027-02-01"));
        assert_eq!(h2.summary(h2.period(Span::Month)).totals.secs, 600);
        // The calendar: November's 1st is a Sunday, six rows; its days.
        let calendar = h.calendar(november);
        assert_eq!((calendar.lead, calendar.days.len(), calendar.rows()), (6, 30, 6));
        assert_eq!(
            calendar.days[28],
            (day("2026-11-29"), Totals { secs: 3600, pages: 60, chars: 72_000, timed_secs: 3600, listening_secs: 0 })
        );
        let today = h.day(day("2026-12-01"));
        let books: Vec<_> = today.sessions.iter().map(|e| e.session.book_id.as_str()).collect();
        assert_eq!((today.totals.secs / 60, books), (20, vec!["b", "a"]), "newest first");
        assert_eq!(h.day(day("2026-12-02")), DayDetail::default());
        // Shades: with no goal, half an hour and 55 min; with one, the goal.
        let no_goal = Goal::default();
        let shades: Vec<_> = [0, 29, 30, 55].map(|m| shade(&totals(m * 60, m), no_goal)).into();
        assert_eq!(shades, [0, 1, 2, 3]);
        let shades: Vec<_> = [10, 45, 71, 72].map(|m| shade(&totals(m * 60, m), time_goal(45))).into();
        assert_eq!(shades, [1, 2, 2, 3]);
        assert_eq!(shade(&totals(30, 0), no_goal), 1, "under a minute still shows");
        assert_eq!(shade(&totals(44 * 60 + 30, 45), time_goal(45)), 2, "minutes round as every view shows them");
        // A page goal shades by pages: under, at, 8/5 of it, and a read day
        // with no pages still shows.
        let page_goal = pages_goal(50);
        let shades: Vec<_> = [49, 50, 79, 80].map(|p| shade(&totals(200 * 60, p), page_goal)).into();
        assert_eq!(shades, [1, 2, 2, 3]);
        assert_eq!(
            [79, 80].map(|p| shade(&totals(200 * 60, p), pages_goal(20))),
            [2, 3],
            "with a goal of 20 the floor of 80 overrules 8/5 (32)"
        );
        assert_eq!(shade(&totals(200 * 60, 0), page_goal), 1, "a page stared at for minutes was read");
        assert_eq!(shade(&totals(0, 50), page_goal), 0, "no time, no shade");
        assert_eq!(shade(&totals(30 * 60, 0), pages_goal(0)), 2, "a page kind worth 0 is no goal: time");
    }

    #[test]
    fn pace_is_timed_characters_in_words_per_minute() {
        let pace = |chars, timed_secs| Totals { secs: 9_999, chars, timed_secs, ..Default::default() }.words_per_min();
        assert_eq!(pace(6_000, 300), Some(240));
        assert_eq!(pace(6_000, 0), None, "no timed turns: no pace");
        assert_eq!(pace(1_000, 60), None, "too little timed to tell");
        assert_eq!(pace(10, 180), None, "a title page stared at: no pace rather than 0");
        let h = history(vec![session("a", "2026-11-30", 9, 10)], &[], "2026-12-01");
        assert_eq!(h.summary(h.period(Span::Week)).totals.words_per_min(), Some(240));
    }

    #[test]
    fn the_current_streak_waits_for_today_and_follows_the_goal() {
        let mut sessions =
            ["2026-11-27", "2026-11-28", "2026-11-29", "2026-11-30"].map(|d| session("a", d, 9, 20)).to_vec();
        // Under half a minute: no minute read.
        sessions[1].secs = 29;
        let h = history(sessions.clone(), &[], "2026-12-01");
        // Not read yet today: the streak through yesterday still stands.
        assert_eq!(h.streaks(Goal::default()), Streaks { current: 2, longest: 2 });
        assert_eq!(h.streaks(time_goal(15)), Streaks { current: 2, longest: 2 });
        assert_eq!(h.streaks(time_goal(30)), Streaks::default(), "20 min doesn't meet a 30 min goal");
        sessions.push(session("a", "2026-12-01", 9, 30));
        let h = history(sessions.clone(), &[], "2026-12-01");
        assert_eq!(h.streaks(Goal::default()).current, 3);
        assert_eq!(h.streaks(time_goal(30)), Streaks { current: 1, longest: 1 });
        // Two books on one day add up toward the goal.
        sessions.push(session("b", "2026-11-30", 12, 10));
        assert_eq!(history(sessions, &[], "2026-12-01").streaks(time_goal(30)).current, 2);
        // A day missed before yesterday ends it.
        let h = history(vec![session("a", "2026-11-29", 9, 20)], &[], "2026-12-01");
        assert_eq!(h.streaks(Goal::default()), Streaks { current: 0, longest: 1 });
    }

    #[test]
    fn a_page_goal_streak_counts_only_days_that_met_it_in_pages() {
        // 30 minutes a day, but the pages differ: only days with 25 pages meet it.
        let page_session = |date: &str, pages: u64| {
            let mut s = session("a", date, 9, 30);
            s.pages = pages;
            s
        };
        let h = history(
            vec![page_session("2026-11-29", 30), page_session("2026-11-30", 20), page_session("2026-12-01", 25)],
            &[],
            "2026-12-01",
        );
        assert_eq!(h.streaks(pages_goal(25)), Streaks { current: 1, longest: 1 });
        assert_eq!(h.streaks(pages_goal(20)).current, 3);
        assert_eq!(h.streaks(time_goal(25)).current, 3, "the same days in minutes all meet it");
    }

    #[test]
    fn a_goal_takes_the_chosen_kind_or_none() {
        let from = Goal::chosen;
        assert_eq!(from(GoalKind::Time, 30, 50), time_goal(30));
        assert_eq!(from(GoalKind::Pages, 30, 50), pages_goal(50));
        assert_eq!(from(GoalKind::Time, 0, 50), Goal::default(), "a kind worth 0 is no goal, in time");
        assert_eq!(from(GoalKind::Pages, 30, 0), Goal::default());
        // "Met" is the target in the measure, minutes rounded as shown.
        assert!(pages_goal(50).met(&totals(0, 50)));
        assert!(!pages_goal(50).met(&totals(9_999, 49)));
        assert!(time_goal(30).met(&totals(29 * 60 + 30, 0)));
        assert!(!Goal::default().met(&totals(9_999, 9_999)), "no goal is never met");
    }

    #[test]
    fn the_longest_streak_runs_across_years_and_leap_days() {
        let days = ["2024-02-28", "2024-02-29", "2024-03-01", "2025-12-30", "2025-12-31", "2026-01-01", "2026-01-02"];
        let h = history(days.map(|d| session("a", d, 9, 5)).to_vec(), &[], "2026-12-01");
        assert_eq!(h.streaks(Goal::default()), Streaks { current: 0, longest: 4 });
        let h = history(days[..3].iter().map(|d| session("a", d, 9, 5)).collect(), &[], "2026-12-01");
        assert_eq!(h.streaks(Goal::default()).longest, 3, "29 February joins February to March");
    }

    #[test]
    fn finished_books_count_by_their_dates_and_list_with_or_without_time() {
        let h = history(
            vec![
                session("gone", "2026-11-20", 9, 50),
                session("reread", "2025-03-01", 9, 30),
                session("reread", "2026-11-24", 9, 20),
                session("reread", "2026-11-24", 20, 20),
                session("open", "2026-11-25", 9, 90),
                // Empty, from an older build: reads as nothing.
                session("empty", "2026-11-26", 9, 0),
            ],
            &[
                // Its file was deleted; its record keeps the name.
                ("gone", record("Dune", true, &["2026-11-20"])),
                ("reread", record("Emma", true, &["2025-03-01", "2026-11-24"])),
                ("before", record("Earthsea", true, &["2026-10-14"])),
                ("undated", record("Kim", true, &[])),
                ("open", record("Ulysses", false, &[])),
            ],
            "2026-12-01",
        );
        let finished = |span, day: &str| h.summary(h.around(span, Day::parse(day).unwrap())).books_finished;
        assert_eq!(finished(Span::Month, "2026-11-01"), 2);
        assert_eq!(finished(Span::Year, "2026-01-01"), 3);
        assert_eq!(finished(Span::Year, "2025-01-01"), 1, "the re-read's first finish");
        assert_eq!(finished(Span::Week, "2026-11-23"), 1, "two sessions, one finish");
        assert_eq!(finished(Span::AllTime, "2026-01-01"), 4, "once each, with the undated");
        let all: Vec<_> = h
            .books(Filter::All)
            .iter()
            .map(|b| (b.title.as_str(), b.totals.secs / 60, b.sessions, b.days_read))
            .collect();
        assert_eq!(
            all,
            [("Ulysses", 90, 1, 1), ("Emma", 70, 3, 2), ("Dune", 50, 1, 1), ("Earthsea", 0, 0, 0), ("Kim", 0, 0, 0)]
        );
        let list: Vec<_> = h.books(Filter::Finished).iter().map(|b| b.title.as_str()).collect();
        assert_eq!(list, ["Emma", "Dune", "Earthsea", "Kim"], "latest finish first, undated last");
        let emma = &h.books(Filter::Finished)[0];
        assert_eq!((emma.first_read, emma.last_read), (Day::parse("2025-03-01"), Day::parse("2026-11-24")));
        // A book's sessions, newest first, named by its record.
        let sessions: Vec<_> =
            h.sessions_of("reread").iter().map(|e| (e.day.to_string(), e.session.start % 86_400 / 3600)).collect();
        assert_eq!(sessions, [("2026-11-24".into(), 20), ("2026-11-24".into(), 9), ("2025-03-01".into(), 9)]);
        assert_eq!(h.sessions_of("gone")[0].title, "Dune");
        // The earliest finish opens All-time even before any reading.
        let h = history(vec![], &[("before", record("Earthsea", true, &["2024-07-03"]))], "2026-12-01");
        assert_eq!(bounds(h.period(Span::AllTime)).0, "2024-01-01");
        assert!(h.step(h.around(Span::Year, day("2024-07-03")), false).is_none());
        assert!(!h.is_empty());
    }

    #[test]
    fn session_times_show_where_they_were_read() {
        // 21:05-22:02 in Yerevan (+4) and 08:30-08:45 in New York (-5),
        // whatever the zone now.
        let mut yerevan = session("a", "2026-11-24", 0, 57);
        yerevan.start = day("2026-11-24").start(4 * 3600) + 21 * 3600 + 5 * 60;
        yerevan.end = yerevan.start + 57 * 60;
        yerevan.tz_offset_mins = 240;
        let mut new_york = session("a", "2026-11-25", 0, 15);
        new_york.start = day("2026-11-25").start(-5 * 3600) + 8 * 3600 + 30 * 60;
        new_york.end = new_york.start + 15 * 60;
        new_york.tz_offset_mins = -300;
        // Split at local midnight: ends at 00:00.
        let mut late = session("a", "2026-11-26", 0, 10);
        late.start = day("2026-11-27").start(0) - 600;
        late.end = day("2026-11-27").start(0);
        let h = history(vec![yerevan, new_york, late], &[], "2026-12-01");
        let times: Vec<_> =
            h.sessions_of("a").iter().map(|e| e.times()).map(|(s, e)| format!("{}–{}", s.h24(), e.h24())).collect();
        assert_eq!(times, ["23:50–00:00", "08:30–08:45", "21:05–22:02"]);
    }

    #[test]
    fn an_empty_history_has_zeros_and_only_the_current_periods() {
        let dir = tempfile::tempdir().unwrap();
        let h = History::load(dir.path(), Some(day("2026-12-01")));
        assert!(h.is_empty());
        for span in [Span::Week, Span::Month, Span::Year, Span::AllTime] {
            let period = h.period(span);
            assert_eq!(h.summary(period), Summary::default());
            assert!(h.bars(period).iter().all(|b| b.totals == Totals::default()));
            assert_eq!((h.step(period, false), h.step(period, true)), (None, None));
        }
        assert_eq!(h.bars(h.period(Span::AllTime)).len(), 1);
        assert_eq!(h.streaks(Goal::default()), Streaks::default());
        assert_eq!(h.summary(h.period(Span::Week)).secs_per_reading_day(), 0);
        assert!(h.books(Filter::All).is_empty());
    }

    #[test]
    fn load_reads_every_yearly_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let stats = store::dir(root);
        std::fs::create_dir_all(&stats).unwrap();
        for (year, date) in [(2025, "2025-03-01"), (2026, "2026-11-24")] {
            let file = store::Year { version: 1, sessions: vec![session("a", date, 9, 10)] };
            crate::store::atomic(&stats.join(format!("{year}.json")), &file).unwrap();
        }
        let books =
            Books { books: [("a".to_string(), record("Emma", true, &["2026-11-24"]))].into(), ..Default::default() };
        crate::store::atomic(&stats.join("books.json"), &books).unwrap();
        let h = History::load(root, Some(day("2026-12-01")));
        assert_eq!(mins(&h.bars(h.period(Span::AllTime))), [10, 10]);
        assert_eq!(h.books(Filter::Finished)[0].title, "Emma");
    }

    #[test]
    fn day_by_book_sums_sessions_and_keeps_single_session_times() {
        let sessions = vec![
            session("a", "2026-12-01", 8, 5),
            session("b", "2026-12-01", 9, 10),
            session("a", "2026-12-01", 12, 15),
        ];
        let h = history(
            sessions,
            &[("a", record("Golden Son", false, &[])), ("b", record("The Hobbit", false, &[]))],
            "2026-12-01",
        );
        let books = h.day(day("2026-12-01")).by_book();
        assert_eq!(books.len(), 2);
        assert_eq!(
            (books[0].title, books[0].sessions, books[0].totals.secs, books[0].totals.pages),
            ("Golden Son", 2, 1200, 20)
        );
        assert_eq!(books[0].times, None);
        assert_eq!(
            (books[1].title, books[1].sessions, books[1].totals.secs, books[1].totals.pages),
            ("The Hobbit", 1, 600, 10)
        );
        let (start, end) = books[1].times.unwrap();
        assert_eq!((start.h24(), end.h24()), ("09:00".to_string(), "09:10".to_string()));
    }

    #[test]
    fn reads_split_at_finishes_and_the_sessions_after_the_last_finish_are_current() {
        // 23:50-00:20 on a +2 clock: recorded on the 26th, ending the 27th.
        let mut midnight = session("a", "2026-11-26", 0, 30);
        midnight.start = day("2026-11-26").start(2 * 3600) + 23 * 3600 + 50 * 60;
        midnight.end = midnight.start + 30 * 60;
        midnight.tz_offset_mins = 120;
        let h = history(
            vec![
                session("a", "2025-03-01", 9, 30),
                session("a", "2026-11-24", 9, 20),
                session("a", "2026-11-24", 20, 20),
                midnight,
                session("a", "2026-12-01", 21, 10),
            ],
            &[("a", record("Emma", true, &["2015-03-01", "2025-03-01", "2026-11-24"]))],
            "2026-12-05",
        );
        let reads = h.reads("a", false);
        let lines: Vec<_> = reads
            .iter()
            .map(|r| {
                (
                    r.index,
                    r.first_day.map(|d| d.to_string()),
                    r.last_day.map(|d| d.to_string()),
                    r.finish_day.map(|d| d.to_string()),
                    r.ended,
                    r.sessions,
                    r.days_read,
                    r.totals.secs / 60,
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                (1, None, None, Some("2015-03-01".into()), true, 0, 0, 0),
                (2, Some("2025-03-01".into()), Some("2025-03-01".into()), Some("2025-03-01".into()), true, 1, 1, 30),
                (3, Some("2026-11-24".into()), Some("2026-11-24".into()), Some("2026-11-24".into()), true, 2, 1, 40),
                (4, Some("2026-11-26".into()), Some("2026-12-01".into()), None, false, 2, 2, 40,),
            ]
        );
        // A read knows its longest session, for the book page's figures.
        assert_eq!(reads.iter().map(|r| r.longest_session_secs / 60).collect::<Vec<_>>(), [0, 30, 20, 30]);
        // The current read is the last one; a day of it keeps the offset's clock.
        assert_eq!(h.this_read("a", false), Some(reads[3].clone()));
        // Finished and not being re-read: they belong to the read that ended.
        let done = h.reads("a", true);
        assert_eq!((done.len(), done[..2] == reads[..2]), (3, true));
        let last = &done[2];
        assert_eq!((last.ended, last.finish_day, last.last_day), (true, reads[2].finish_day, reads[3].last_day));
        assert_eq!((last.sessions, last.days_read, last.totals.secs / 60), (4, 3, 80));
        let day = h.book_day("a", day("2026-11-26"));
        assert_eq!((day.totals.secs / 60, day.sessions.len()), (30, 1));
        let (start, end) = day.sessions[0].times();
        assert_eq!((start.h24(), end.h24()), ("23:50".to_string(), "00:20".to_string()));
    }

    #[test]
    fn a_book_without_finishes_and_one_finished_on_an_unknown_day_still_answer() {
        let h = history(
            vec![session("open", "2026-11-24", 9, 25), session("unknown", "2026-11-24", 10, 40)],
            &[("unknown", record("Kim", true, &[]))],
            "2026-11-25",
        );
        let open = h.reads("open", false);
        assert_eq!((open.len(), open[0].ended, open[0].finish_day, open[0].totals.secs / 60), (1, false, None, 25));
        assert_eq!(h.this_read("open", false), Some(open[0].clone()));
        // Finished on a day nobody recorded: one read, ended, no finish day.
        let unknown = h.reads("unknown", false);
        assert_eq!((unknown.len(), unknown[0].ended, unknown[0].finish_day), (1, true, None));
        assert_eq!(unknown[0].totals.secs / 60, 40);
        // A finish with no sessions is still a read.
        let h = history(vec![], &[("gone", record("Dune", true, &["2024-07-03"]))], "2026-11-25");
        let gone = h.reads("gone", false);
        assert_eq!(
            (gone.len(), gone[0].sessions, gone[0].finish_day.unwrap().to_string()),
            (1, 0, "2024-07-03".into())
        );
        assert_eq!(h.reads("missing", false), Vec::new());
    }

    #[test]
    fn a_comparison_clips_the_previous_period_like_the_current_one() {
        let h = history(
            vec![
                session("a", "2026-09-15", 9, 5),
                session("a", "2026-10-02", 9, 30),
                session("a", "2026-10-20", 9, 60),
                session("a", "2026-11-02", 9, 10),
                session("a", "2026-11-09", 9, 20),
            ],
            &[],
            "2026-11-10",
        );
        let compared = h.compared(h.around(Span::Month, day("2026-11-10"))).unwrap();
        assert_eq!(bounds(compared.previous), ("2026-10-01".into(), "2026-10-10".into()));
        assert_eq!(compared.totals.secs / 60, 30, "only the ten days the current month has run");
        assert!(compared.covered);
        // October is over, so all 30 days of September count.
        let over = h.compared(h.around(Span::Month, day("2026-10-10"))).unwrap();
        assert_eq!(bounds(over.previous), ("2026-09-01".into(), "2026-09-30".into()));
        // A period that starts before any reading can't be compared as a whole.
        let early = h.around(Span::Month, day("2026-09-10"));
        assert!(!h.compared(early).unwrap().covered);
        // A finish from before statistics existed doesn't stretch the history.
        let seeded = history(
            vec![session("a", "2026-11-02", 9, 10)],
            &[("old", record("Kim", true, &["2019-05-01"]))],
            "2026-11-10",
        );
        assert!(!seeded.compared(seeded.period(Span::Month)).unwrap().covered);
        assert_eq!(h.compared(h.period(Span::AllTime)), None);
    }

    #[test]
    fn habits_bucket_sessions_and_find_the_most_read_day_month_and_year() {
        // Monday 23:30 on a +2 clock, so night, not Tuesday.
        let mut night = session("a", "2026-11-23", 0, 20);
        night.start = day("2026-11-23").start(2 * 3600) + 23 * 3600 + 30 * 60;
        night.end = night.start + 20 * 60;
        night.tz_offset_mins = 120;
        let h = history(
            vec![
                session("a", "2026-11-23", 9, 30),
                night,
                session("a", "2026-11-24", 14, 15),
                session("a", "2026-10-01", 19, 10),
            ],
            &[],
            "2026-11-30",
        );
        let habits = h.habits(h.around(Span::Month, day("2026-11-15")));
        assert_eq!((habits.sessions, habits.secs / 60), (3, 65));
        assert_eq!(habits.average_session_secs(), 1300);
        assert_eq!(habits.longest_session_secs, 30 * 60);
        assert_eq!(
            [habits.morning_secs, habits.afternoon_secs, habits.evening_secs, habits.night_secs].map(|s| s / 60),
            [30, 15, 0, 20]
        );
        assert_eq!(habits.weekday_secs.map(|s| s / 60), [50, 15, 0, 0, 0, 0, 0]);
        assert_eq!(habits.best_day.unwrap().0.to_string(), "2026-11-23");
        assert_eq!(habits.best_month.unwrap().0.to_string(), "2026-11-01");
        assert_eq!(habits.best_year.unwrap().0, 2026);
        assert_eq!(Habits::default().average_session_secs(), 0);
    }

    #[test]
    fn listening_is_summed_apart_and_only_a_time_goal_can_count_it() {
        let listened = |date: &str, mins: u64| ReadingSession {
            secs: 0,
            pages: 0,
            listening_secs: mins * 60,
            ..session("b", date, 8, mins)
        };
        let h = history(
            vec![
                listened("2026-10-05", 60),
                session("a", "2026-11-24", 9, 20),
                listened("2026-11-24", 10),
                listened("2026-11-25", 15),
                session("a", "2026-11-25", 9, 20),
            ],
            &[],
            "2026-11-25",
        );
        let weekly = h.weekly(time_goal(30));
        assert_eq!((weekly.today.secs / 60, weekly.today.listening_secs / 60), (20, 15));
        assert_eq!((weekly.week.secs / 60, weekly.week.listening_secs / 60), (40, 25));
        assert_eq!(weekly.days[1].listening_secs / 60, 10, "each day of the week says its listening");
        assert_eq!(h.bars(h.period(Span::Week))[1].totals.listening_secs / 60, 10);
        // Listening alone, before any reading, is still in All-time, and
        // stepping reaches it.
        assert_eq!(h.summary(h.period(Span::AllTime)).totals.listening_secs / 60, 85);
        assert!(h.step(h.around(Span::Month, day("2026-11-01")), false).is_some());
        assert!(!h.is_empty() && !h.listen_only());
        // With nothing read, the listening is still a history.
        let listener = history(vec![listened("2026-10-05", 60)], &[], "2026-11-25");
        assert!(!listener.is_empty() && listener.listen_only() && !listener.has_reading());
        assert_eq!(listener.period(Span::AllTime).first, day("2026-01-01"));
        assert!(listener.step(listener.period(Span::Month), false).is_some());
        assert_eq!(listener.listened_books(day("2026-10-05"), None), [("b", "", 3600)]);
        assert!(listener.listened_books(day("2026-10-05"), Some("a")).is_empty());
        // Reading's habits don't see it.
        assert_eq!(h.habits(h.period(Span::Week)).sessions, 2);
        assert_eq!(h.streaks(time_goal(30)), Streaks::default());
        assert!(!weekly.goal_met_today);

        // Counted toward a time goal, every answer takes it in, listening
        // alone too; a page goal stays reading's.
        let counting = time_goal(30).counting_listening(true);
        assert!(h.weekly(counting).goal_met_today);
        assert_eq!(h.streaks(counting), Streaks { current: 2, longest: 2 });
        let met = |book, date: &str| {
            let calendar = h.calendar_of(book, h.around(Span::Month, day(date)));
            let days = calendar.days.iter().filter(|(_, t)| counting.met(t));
            days.map(|(d, _)| d.to_string()).collect::<Vec<_>>()
        };
        assert_eq!(met(None, "2026-11-01"), ["2026-11-24", "2026-11-25"]);
        assert_eq!(met(None, "2026-10-01"), ["2026-10-05"]);
        assert_eq!(met(Some("b"), "2026-11-01"), Vec::<String>::new(), "a book's calendar has only its own");
        assert_eq!(met(Some("b"), "2026-10-01"), ["2026-10-05"]);
        assert!(!h.weekly(pages_goal(30).counting_listening(true)).goal_met_today);
    }

    #[test]
    fn a_day_or_a_book_listened_to_counts_as_read() {
        let listened = |book, date: &str, mins: u64| ReadingSession {
            secs: 0,
            pages: 0,
            chars: 0,
            timed_secs: 0,
            listening_secs: mins * 60,
            ..session(book, date, 8, mins)
        };
        let h = history(
            vec![
                listened("b", "2026-10-05", 60),
                session("a", "2026-11-23", 9, 20),
                listened("a", "2026-11-23", 10),
                listened("a", "2026-11-24", 40),
                listened("b", "2026-11-25", 80),
            ],
            &[("b", record("Kim", false, &["2026-10-06"]))],
            "2026-11-25",
        );
        let week = h.summary(h.period(Span::Week));
        assert_eq!((week.days_read, week.totals.secs / 60, week.totals.listening_secs / 60), (3, 20, 130));
        assert_eq!(week.secs_per_reading_day() / 60, 50);
        assert_eq!(h.streaks(Goal::default()), Streaks { current: 3, longest: 3 });
        let year = h.bars(h.period(Span::Year));
        assert_eq!([9, 10].map(|month| year[month].totals.listening_secs / 60), [60, 130], "every span's bars");
        let month = h.compared(h.period(Span::Month)).unwrap();
        assert_eq!(
            (month.totals.listening_secs / 60, month.covered),
            (60, false),
            "October began before the listening"
        );

        // Books come by all their time, with the days of both.
        let lines: Vec<_> = h.books(Filter::All).iter().map(|b| (b.id.as_str(), b.sessions, b.days_read)).collect();
        assert_eq!(lines, [("b", 0, 2), ("a", 1, 2)]);
        assert_eq!(h.book("a").unwrap().last_read, Some(day("2026-11-24")));
        assert_eq!(h.books_in(h.period(Span::Week)).len(), 2);
        let reads: Vec<_> = h
            .reads("b", false)
            .iter()
            .map(|r| (r.ended, r.sessions, r.days_read, r.totals.listening_secs / 60))
            .collect();
        assert_eq!(reads, [(true, 0, 1, 60), (false, 0, 1, 80)], "a finish splits the listening too");

        // A day of listening is shaded, by a goal only as far as it counts.
        let heard = Totals { listening_secs: 40 * 60, ..Default::default() };
        let goals = [Goal::default(), time_goal(30).counting_listening(true), time_goal(30), pages_goal(30)];
        assert_eq!(goals.map(|goal| shade(&heard, goal)), [2, 2, 1, 1]);
    }

    #[test]
    fn weekly_is_the_week_home_and_the_overview_share() {
        let h = history(
            vec![
                session("a", "2026-11-22", 9, 5),
                session("a", "2026-11-23", 9, 20),
                session("a", "2026-11-25", 9, 30),
            ],
            &[],
            "2026-11-25",
        );
        let weekly = h.weekly(time_goal(30));
        assert_eq!(weekly.today.secs / 60, 30);
        assert_eq!(weekly.week.secs / 60, 50, "Sunday the 22nd belongs to the week before");
        assert_eq!(weekly.days_read, 2);
        assert_eq!(weekly.days.iter().map(|t| t.secs / 60).collect::<Vec<_>>(), [20, 0, 30, 0, 0, 0, 0]);
        assert_eq!(weekly.today_index, 2);
        assert!(weekly.goal_met_today && weekly.has_reading);
    }

    #[test]
    fn a_books_calendar_day_and_period_list_follow_only_it() {
        let h = history(
            vec![
                session("a", "2026-11-24", 9, 20),
                session("b", "2026-11-24", 10, 10),
                session("a", "2026-11-25", 9, 30),
                session("a", "2026-12-02", 9, 5),
            ],
            &[("a", record("Emma", false, &[])), ("b", record("Kim", false, &[]))],
            "2026-12-02",
        );
        let month = h.around(Span::Month, day("2026-11-24"));
        let calendar = h.calendar_of(Some("a"), month);
        assert_eq!(calendar.lead, 6, "November 2026 starts on a Sunday");
        let read: Vec<_> =
            calendar.days.iter().filter(|(_, t)| t.secs > 0).map(|(d, t)| (d.to_string(), t.secs / 60)).collect();
        assert_eq!(read, [("2026-11-24".into(), 20), ("2026-11-25".into(), 30)]);
        let detail = h.book_day("a", day("2026-11-24"));
        assert_eq!((detail.totals.secs / 60, detail.sessions.len()), (20, 1));
        assert_eq!(detail.sessions[0].times().0.h24(), "09:00");
        assert!(h.book_day("a", day("2026-11-26")).sessions.is_empty());
        let in_month = h.books_in(month);
        let books: Vec<_> = in_month.iter().map(|b| (b.title.as_str(), b.totals.secs / 60)).collect();
        assert_eq!(books, [("Emma", 50), ("Kim", 10)]);
        assert!(h.books_in(h.around(Span::Month, day("2026-10-01"))).is_empty());
    }
}
