//! Flat records and enums for the stats object. Days cross the bridge as
//! `YYYY-MM-DD` local days; Kotlin words and formats them.

use verso_core::stats::Totals;
use verso_core::stats::aggregate::{self, Bar, BookLine, Habits, Read, Span};
use verso_core::stats::goal::GoalKind;

/// How long an overview period runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum StatsSpan {
    Week,
    Month,
    Year,
    AllTime,
}

impl From<StatsSpan> for Span {
    fn from(span: StatsSpan) -> Self {
        match span {
            StatsSpan::Week => Span::Week,
            StatsSpan::Month => Span::Month,
            StatsSpan::Year => Span::Year,
            StatsSpan::AllTime => Span::AllTime,
        }
    }
}

/// What the daily goal counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum StatsGoalKind {
    #[default]
    Time,
    Pages,
}

impl From<StatsGoalKind> for GoalKind {
    fn from(kind: StatsGoalKind) -> Self {
        match kind {
            StatsGoalKind::Time => GoalKind::Time,
            StatsGoalKind::Pages => GoalKind::Pages,
        }
    }
}

impl From<GoalKind> for StatsGoalKind {
    fn from(kind: GoalKind) -> Self {
        match kind {
            GoalKind::Time => StatsGoalKind::Time,
            GoalKind::Pages => StatsGoalKind::Pages,
        }
    }
}

/// The daily reading goal as saved: both values are kept, `kind` says which
/// one counts, and a counting value of 0 means no goal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct StatsGoal {
    pub kind: StatsGoalKind,
    pub minutes: u32,
    pub pages: u32,
}

/// What was read, summed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct StatsTotals {
    pub secs: u64,
    /// The minutes every view shows: `secs` rounded to the nearest minute.
    pub minutes: u64,
    pub pages: u64,
    /// Words a minute from timed forward turns; none until there is enough.
    pub words_per_min: Option<u32>,
    /// Listening, apart from `secs`: the other fields are reading's.
    pub listening_secs: u64,
    /// `listening_secs` rounded as `minutes` is.
    pub listening_minutes: u64,
}

impl From<Totals> for StatsTotals {
    fn from(totals: Totals) -> Self {
        Self {
            secs: totals.secs,
            minutes: aggregate::mins(totals.secs),
            pages: totals.pages,
            words_per_min: totals.words_per_min(),
            listening_secs: totals.listening_secs,
            listening_minutes: aggregate::mins(totals.listening_secs),
        }
    }
}

/// One bar of the period's chart: a day, a calendar week, a month or a year.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsBar {
    pub first_day: String,
    pub last_day: String,
    pub totals: StatsTotals,
    /// Sessions in the bar, for a chart counted in sessions.
    pub sessions: u32,
}

impl From<&Bar> for StatsBar {
    fn from(bar: &Bar) -> Self {
        Self {
            first_day: bar.first.to_string(),
            last_day: bar.last.to_string(),
            totals: bar.totals.into(),
            sessions: bar.sessions,
        }
    }
}

/// Reading habits over a period and the records of the whole history.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsHabits {
    pub sessions: u32,
    /// The average time of a session in the period; 0 with no sessions.
    pub average_session_secs: u64,
    pub longest_session_secs: u64,
    /// Seconds by when the session started, on the clock it was read on:
    /// morning (06:00–12:00), afternoon (12:00–18:00), evening (18:00–22:00)
    /// and night (22:00–06:00).
    pub morning_secs: u64,
    pub afternoon_secs: u64,
    pub evening_secs: u64,
    pub night_secs: u64,
    /// Monday to Sunday.
    pub weekday_secs: Vec<u64>,
    /// The most-read day of the whole history, by time.
    pub best_day: Option<String>,
    pub best_day_secs: u64,
    /// The most-read month, as its first day.
    pub best_month: Option<String>,
    pub best_month_secs: u64,
    pub best_year: Option<i32>,
    pub best_year_secs: u64,
}

impl From<&Habits> for StatsHabits {
    fn from(habits: &Habits) -> Self {
        let (best_day, best_day_secs) = habits.best_day.map_or((None, 0), |(day, t)| (Some(day.to_string()), t.secs));
        let (best_month, best_month_secs) =
            habits.best_month.map_or((None, 0), |(day, t)| (Some(day.to_string()), t.secs));
        let (best_year, best_year_secs) = habits.best_year.map_or((None, 0), |(year, t)| (Some(year), t.secs));
        Self {
            sessions: habits.sessions,
            average_session_secs: habits.average_session_secs(),
            longest_session_secs: habits.longest_session_secs,
            morning_secs: habits.morning_secs,
            afternoon_secs: habits.afternoon_secs,
            evening_secs: habits.evening_secs,
            night_secs: habits.night_secs,
            weekday_secs: habits.weekday_secs.to_vec(),
            best_day,
            best_day_secs,
            best_month,
            best_month_secs,
            best_year,
            best_year_secs,
        }
    }
}

/// A period's summary, its chart, the streaks and today.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsOverview {
    pub span: StatsSpan,
    pub first_day: String,
    pub last_day: String,
    /// An earlier period holds reading (or a finish).
    pub has_older: bool,
    /// A later period exists, up to the current one.
    pub has_newer: bool,
    pub totals: StatsTotals,
    pub days_read: u32,
    pub books_finished: u32,
    /// The average time on a day read, not on every day of the period.
    pub secs_per_reading_day: u64,
    pub bars: Vec<StatsBar>,
    /// The previous period's totals, clipped while the shown one is running to
    /// as many days as that has run; zero for All-time or before any reading.
    pub previous: StatsTotals,
    /// Sessions in the previous period, as clipped; 0 for All-time.
    pub previous_sessions: u32,
    /// The previous period lies fully inside recorded history, so a
    /// comparison is like for like.
    pub previous_covered: bool,
    pub habits: StatsHabits,
    pub current_streak: u32,
    pub longest_streak: u32,
    /// The current week's totals, as Home's card shows them.
    pub week: StatsTotals,
    /// Days read in the current week.
    pub week_days_read: u32,
    pub today: StatsTotals,
    /// Today as a local day, so the screen can tell a running period from a
    /// finished one and leave future bars out.
    pub today_day: String,
    pub goal: StatsGoal,
    /// Today's amount toward the goal, in its measure: a time goal counts
    /// listening too unless the setting says otherwise.
    pub goal_done: u64,
    /// Today reached the goal; false with no goal.
    pub goal_met_today: bool,
    /// Nothing read, listened to or finished yet.
    pub empty: bool,
    /// Listening is all that was ever recorded: no reading session.
    pub listen_only: bool,
    /// Books read or listened to in the period, most time first, as Most read and See all
    /// show them.
    pub books: Vec<StatsBook>,
}

/// Reading for Home's weekly card: the current Monday-first week and today.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsHome {
    pub goal: StatsGoal,
    /// Today's amount toward the goal, as [`StatsOverview::goal_done`].
    pub goal_done: u64,
    /// Today reached the goal; false with no goal.
    pub goal_met_today: bool,
    /// 0 for Monday through 6 for Sunday.
    pub today_index: u32,
    pub today: StatsTotals,
    /// The current Monday-to-Sunday week's totals.
    pub week: StatsTotals,
    pub days_read: u32,
    /// Monday through Sunday, one total for each day.
    pub days: Vec<StatsTotals>,
    /// Any reading session has been recorded.
    pub has_reading: bool,
    /// As [`StatsOverview::listen_only`].
    pub listen_only: bool,
}

/// How a book is going, from its reading state: the Books tab's filters and
/// the status line its rows and page show. A book with no reading state left
/// (deleted in Verso) has no status of its own; the screens say Removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum StatsBookStatus {
    /// Opened, not finished and not did-not-finish; or finished and read again.
    Reading,
    Finished,
    Rereading,
    DidNotFinish,
}

/// One book's reading, from the sessions on disk.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsBook {
    pub book_id: String,
    /// Empty when no record names the book.
    pub title: String,
    pub authors: String,
    pub totals: StatsTotals,
    pub sessions: u32,
    pub days_read: u32,
    pub first_read_day: Option<String>,
    pub last_read_day: Option<String>,
    /// Oldest first; empty when it was finished on a day nobody knows.
    pub finished_days: Vec<String>,
    pub finished: bool,
    /// The reading state's status, or the finish record's when the state is
    /// gone; Reading for a book with neither.
    pub status: StatsBookStatus,
    /// No reading state on disk: the book was deleted from the library, and
    /// its figures stay.
    pub removed: bool,
}

impl StatsBook {
    /// The line as the screens see it; the status and removed flag come from
    /// the book's reading state, which this module doesn't touch.
    pub(crate) fn from_line(line: &BookLine, status: StatsBookStatus, removed: bool) -> Self {
        Self {
            book_id: line.id.clone(),
            title: line.title.clone(),
            authors: line.authors.clone(),
            totals: line.totals.into(),
            sessions: line.sessions,
            days_read: line.days_read,
            first_read_day: line.first_read.map(|day| day.to_string()),
            last_read_day: line.last_read.map(|day| day.to_string()),
            finished_days: line.finished_dates.iter().map(ToString::to_string).collect(),
            finished: line.finished,
            status,
            removed,
        }
    }
}

/// One reading of a book: its sessions between finishes, or after the last
/// one.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsRead {
    /// 1-based, oldest first.
    pub index: u32,
    /// The first and last day read in it; none with no sessions.
    pub first_day: Option<String>,
    pub last_day: Option<String>,
    /// The day it was finished; none while it hasn't ended, or when it
    /// ended on a day nobody recorded.
    pub finish_day: Option<String>,
    /// A finish ended this read.
    pub ended: bool,
    pub totals: StatsTotals,
    pub sessions: u32,
    pub days_read: u32,
    /// The longest single session in it; 0 with no sessions.
    pub longest_session_secs: u64,
}

impl From<&Read> for StatsRead {
    fn from(read: &Read) -> Self {
        Self {
            index: read.index,
            first_day: read.first_day.map(|day| day.to_string()),
            last_day: read.last_day.map(|day| day.to_string()),
            finish_day: read.finish_day.map(|day| day.to_string()),
            ended: read.ended,
            totals: read.totals.into(),
            sessions: read.sessions,
            days_read: read.days_read,
            longest_session_secs: read.longest_session_secs,
        }
    }
}

/// One book's line and its reads, oldest first; the last read is the
/// current one while it has sessions.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsBookDetail {
    pub book: StatsBook,
    pub reads: Vec<StatsRead>,
}

/// A calendar period: a month or a whole year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum StatsCalendarKind {
    Month,
    Year,
}

/// One day of a calendar with what it read.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsCalendarDay {
    /// `YYYY-MM-DD` local day.
    pub day: String,
    /// 0 for Monday through 6 for Sunday.
    pub weekday: u32,
    pub totals: StatsTotals,
    /// 0 (not read) to 3, by the daily goal.
    pub shade: u32,
    /// The day met the goal in its measure; false with no goal.
    pub goal_met: bool,
}

/// A month or a year of reading, ready to draw.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsCalendar {
    pub kind: StatsCalendarKind,
    pub first_day: String,
    pub last_day: String,
    /// An earlier period holds reading (or a finish).
    pub has_older: bool,
    /// A later period exists, up to the current one.
    pub has_newer: bool,
    /// Empty cells before the period's first day, for a month grid; a
    /// year's days carry their own weekday, so it isn't used there.
    pub lead: u32,
    pub days: Vec<StatsCalendarDay>,
    /// Books read in the period, most time first.
    pub books: Vec<StatsBook>,
    /// The book this is a timeline of, when it is one.
    pub book_id: Option<String>,
}

/// One session on a day, with the clock where it was read.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsSession {
    pub book_id: String,
    /// Empty when no record names the book.
    pub title: String,
    /// `09:05`, in the offset it was read in.
    pub start: String,
    pub end: String,
    pub totals: StatsTotals,
}

/// A book's reading on one day, summed across its sessions.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsDayBook {
    pub book_id: String,
    /// Empty when no record names the book.
    pub title: String,
    pub totals: StatsTotals,
    pub sessions: u32,
    /// The single session's times when `sessions` is 1.
    pub start: Option<String>,
    pub end: Option<String>,
}

/// What one book was listened to on one day.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsListened {
    pub book_id: String,
    /// Empty when no record names the book.
    pub title: String,
    /// Listening only.
    pub totals: StatsTotals,
}

/// What one day read and listened to.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatsDay {
    pub day: String,
    /// The reading, with the day's listening in `listening_secs`.
    pub totals: StatsTotals,
    /// Most first.
    pub listened: Vec<StatsListened>,
    /// Newest first.
    pub sessions: Vec<StatsSession>,
    /// The same sessions summed by book, most time first.
    pub books: Vec<StatsDayBook>,
    /// The book this day is shown for, when it is one.
    pub book_id: Option<String>,
}

/// What `Stats::drain` returns.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum StatsEvent {
    Overview {
        request_id: u64,
        overview: Box<StatsOverview>,
    },
    Books {
        request_id: u64,
        books: Vec<StatsBook>,
    },
    /// `None`: the book has no reading and no finish on record.
    Book {
        request_id: u64,
        book_id: String,
        book: Option<StatsBookDetail>,
    },
    /// A month or a year of reading.
    Calendar {
        request_id: u64,
        calendar: StatsCalendar,
    },
    /// What one day read.
    Day {
        request_id: u64,
        day: StatsDay,
    },
    /// The book's latest read: the current one while it has sessions, else
    /// the last finished one, as always for a finished book. `None`: nothing read and never finished.
    ThisRead {
        request_id: u64,
        read: Option<StatsRead>,
    },
    /// Home's weekly card.
    Home {
        request_id: u64,
        home: StatsHome,
    },
    /// A reset of one book's statistics, or of every book's; `error` is
    /// why it didn't happen. Finished dates and the goal stay.
    Reset {
        request_id: u64,
        book_id: Option<String>,
        error: Option<String>,
    },
    /// The stats thread died; ask again after `App::stats()` reopens it.
    WorkerGone,
}
