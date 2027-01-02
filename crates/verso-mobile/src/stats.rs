//! The phone stats object: reading summaries, per-book totals and the daily
//! goal over the core's statistics files.
//!
//! Reading itself is recorded by the reader session (`presented` feeds the
//! core's tracker, `verso-position` writes `stats/`); this object reads it
//! back, resets it, and derives the screens' figures from the core's
//! [`History`]. Open sittings reach the files when the reader flushes
//! (leaving the book, backgrounding) or at a checkpoint, as on the Kindle.
//!
//! # One burst, one load
//!
//! Every request goes to one background thread. The requests that arrive
//! together (Home, overview, books, book, calendar, day) are answered from a
//! single `History::load` per burst: the worker takes every job waiting when
//! it wakes, drops the ones a newer request of their kind has already
//! superseded — before any work — and loads the files once, after the burst
//! was taken. An answer therefore never reflects less than everything
//! written before its request arrived, and no cache survives between bursts,
//! so a later request always reads the files again. Home is answered first
//! among the burst's queries.
//!
//! The queue is bounded: pushing a query drops waiting jobs of the same kind
//! with older generations, so at most one waiting query per kind exists. A
//! reset is a mutation, not a query: each one runs and reports, and the reader
//! confirms each, so they don't pile up.
//!
//! The goal is saved in the phone settings file under the Kindle's key names.
//! Children: `types` (flat records and enums).

#[cfg(test)]
pub(crate) mod tests;
mod types;

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

use verso_core::lock::MutexExt;
use verso_core::stats::aggregate::{self, BookLine, Goal, History, Period, Span};
use verso_core::stats::{Day, Totals};
use verso_core::store::{BookStateIds, Store};

use crate::bridge::{self, Bridge, Lane, Waker, dirty};
use crate::error::MobileError;
use crate::settings::{SavedSettings, settings_error};

pub use types::{
    StatsBar, StatsBook, StatsBookDetail, StatsBookStatus, StatsCalendar, StatsCalendarDay, StatsCalendarKind,
    StatsDay, StatsDayBook, StatsEvent, StatsGoal, StatsGoalKind, StatsHabits, StatsHome, StatsListened, StatsOverview,
    StatsRead, StatsSession, StatsSpan, StatsTotals,
};

/// The longest daily goal, in minutes (8 hours) and in pages, as on the Kindle.
pub(crate) const MAX_GOAL_MINS: u32 = 8 * 60;
pub(crate) const MAX_GOAL_PAGES: u32 = 1000;

enum Job {
    #[cfg(test)]
    Die,
    Overview {
        request_id: u64,
        generation: u64,
        span: StatsSpan,
        periods_back: u32,
        /// The period holding this day instead of stepping back from today.
        day: Option<Day>,
    },
    Books {
        request_id: u64,
        generation: u64,
    },
    Book {
        request_id: u64,
        generation: u64,
        book_id: String,
    },
    Calendar {
        request_id: u64,
        generation: u64,
        kind: StatsCalendarKind,
        day: Day,
        book_id: Option<String>,
    },
    Day {
        request_id: u64,
        generation: u64,
        day: Day,
        book_id: Option<String>,
    },
    ThisRead {
        request_id: u64,
        generation: u64,
        book_id: String,
    },
    Home {
        request_id: u64,
        generation: u64,
    },
    Reset {
        request_id: u64,
        book_id: Option<String>,
    },
}

impl Job {
    /// The reply lane of a query; None for a mutation or a test job, which
    /// are never superseded.
    fn lane(&self) -> Option<Lane> {
        match self {
            Job::Overview { .. } => Some(Lane::Query),
            Job::Books { .. } => Some(Lane::Snapshot),
            Job::Book { .. } => Some(Lane::Details),
            Job::Calendar { .. } => Some(Lane::Calendar),
            Job::Day { .. } => Some(Lane::Day),
            Job::ThisRead { .. } => Some(Lane::Read),
            Job::Home { .. } => Some(Lane::Home),
            Job::Reset { .. } => None,
            #[cfg(test)]
            Job::Die => None,
        }
    }

    fn generation(&self) -> u64 {
        match self {
            Job::Overview { generation, .. }
            | Job::Books { generation, .. }
            | Job::Book { generation, .. }
            | Job::Calendar { generation, .. }
            | Job::Day { generation, .. }
            | Job::ThisRead { generation, .. }
            | Job::Home { generation, .. } => *generation,
            Job::Reset { .. } => 0,
            #[cfg(test)]
            Job::Die => 0,
        }
    }

    #[cfg(test)]
    fn request_id(&self) -> u64 {
        match self {
            Job::Overview { request_id, .. }
            | Job::Books { request_id, .. }
            | Job::Book { request_id, .. }
            | Job::Calendar { request_id, .. }
            | Job::Day { request_id, .. }
            | Job::ThisRead { request_id, .. }
            | Job::Home { request_id, .. }
            | Job::Reset { request_id, .. } => *request_id,
            Job::Die => 0,
        }
    }

    /// What the worker answers first: a reset (a mutation the burst's
    /// queries should see), then Home, then the rest.
    fn priority(&self) -> u8 {
        match self {
            Job::Reset { .. } => 0,
            Job::Home { .. } => 1,
            _ => 2,
        }
    }
}

/// The stats worker's queue. Pushing a query drops waiting jobs of the same
/// lane with older generations, so at most one waiting query per lane
/// exists; resets all stay.
struct Queue {
    jobs: Mutex<VecDeque<Job>>,
    waiting: Condvar,
    /// The object is going away; the worker stops.
    closed: AtomicBool,
    /// The worker thread died; no job sent now would ever run.
    gone: AtomicBool,
}

impl Queue {
    fn new() -> Self {
        Self {
            jobs: Mutex::new(VecDeque::new()),
            waiting: Condvar::new(),
            closed: AtomicBool::new(false),
            gone: AtomicBool::new(false),
        }
    }

    /// Adds a job, dropping waiting ones it supersedes. Fails once the
    /// worker is gone, so a request never waits on a dead thread.
    fn push(&self, job: Job) -> Result<(), MobileError> {
        if self.gone.load(Ordering::SeqCst) {
            return Err(MobileError::WorkerGone);
        }
        {
            let mut jobs = self.jobs.lock_unpoisoned();
            if let Some(lane) = job.lane() {
                jobs.retain(|queued| queued.lane() != Some(lane) || queued.generation() >= job.generation());
            }
            jobs.push_back(job);
        }
        self.waiting.notify_one();
        Ok(())
    }

    /// Every waiting job, in answer order; waits while none waits. None once
    /// closed.
    fn take(&self) -> Option<Vec<Job>> {
        let mut jobs = self.jobs.lock_unpoisoned();
        while jobs.is_empty() && !self.closed.load(Ordering::SeqCst) {
            jobs = self.waiting.wait(jobs).unwrap_or_else(|e| e.into_inner());
        }
        if jobs.is_empty() {
            return None;
        }
        let mut batch: Vec<Job> = jobs.drain(..).collect();
        batch.sort_by_key(Job::priority);
        Some(batch)
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.waiting.notify_all();
    }
}

/// The stats worker thread: stopped and joined with the object.
struct Worker {
    queue: Arc<Queue>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.queue.close();
        if let Some(join) = self.join.lock_unpoisoned().take() {
            let _ = join.join();
        }
    }
}

/// Test-only hold between taking a burst and answering it, so a test can
/// queue requests while the worker is provably busy.
#[cfg(test)]
pub(crate) struct TestGate {
    state: Mutex<GateState>,
    ready: Condvar,
    loads: AtomicU64,
}

#[cfg(test)]
#[derive(PartialEq)]
enum GateState {
    Open,
    Closed,
    HoldingBatch,
}

#[cfg(test)]
impl TestGate {
    fn new() -> Self {
        Self { state: Mutex::new(GateState::Open), ready: Condvar::new(), loads: AtomicU64::new(0) }
    }
    fn wait(&self) {
        let mut state = self.state.lock_unpoisoned();
        if *state == GateState::Closed {
            *state = GateState::HoldingBatch;
            self.ready.notify_all();
            drop(self.ready.wait_while(state, |s| *s != GateState::Open).unwrap_or_else(|e| e.into_inner()));
        }
    }
    fn loaded(&self) {
        self.loads.fetch_add(1, Ordering::SeqCst);
    }
    /// Holds the worker before it filters and answers its next burst.
    pub(crate) fn close(&self) {
        *self.state.lock_unpoisoned() = GateState::Closed;
    }
    fn wait_for_batch(&self) {
        let (mut state, _) = self
            .ready
            .wait_timeout_while(self.state.lock_unpoisoned(), std::time::Duration::from_secs(10), |s| {
                *s == GateState::Closed
            })
            .unwrap_or_else(|e| e.into_inner());
        if *state != GateState::HoldingBatch {
            // Let a late worker exit when the test drops the stats object.
            *state = GateState::Open;
            panic!("timed out waiting for the stats worker to take its batch");
        }
    }
    pub(crate) fn release(&self) {
        *self.state.lock_unpoisoned() = GateState::Open;
        self.ready.notify_all();
    }
    /// How many times the worker loaded the history.
    pub(crate) fn loads(&self) -> u64 {
        self.loads.load(Ordering::SeqCst)
    }
}

/// The stats object for one [`App`](crate::App).
#[derive(uniffi::Object)]
pub struct Stats {
    bridge: Arc<Bridge<StatsEvent>>,
    worker: Worker,
    settings: Arc<SavedSettings>,
    next_request: AtomicU64,
    closed: AtomicBool,
    #[cfg(test)]
    gate: Arc<TestGate>,
}

impl Stats {
    pub(crate) fn open(
        store: Store,
        settings: Arc<SavedSettings>,
        waker: Arc<dyn Waker>,
    ) -> Result<Arc<Self>, MobileError> {
        let bridge = Arc::new(Bridge::new(waker, dirty::STATS));
        let queue = Arc::new(Queue::new());
        #[cfg(test)]
        let gate = Arc::new(TestGate::new());
        let join = {
            let (bridge, settings, queue, data) = (bridge.clone(), settings.clone(), queue.clone(), store.root());
            #[cfg(test)]
            let worker_gate = gate.clone();
            std::thread::Builder::new()
                .name("verso-mobile-stats".to_owned())
                .spawn(move || {
                    #[cfg(test)]
                    let gate = worker_gate;
                    /// Posts `WorkerGone` when the thread dies, for example
                    /// on a panic; a clean exit defuses it.
                    struct GoneGuard {
                        bridge: Arc<Bridge<StatsEvent>>,
                        queue: Arc<Queue>,
                        gone: Option<StatsEvent>,
                    }
                    impl Drop for GoneGuard {
                        fn drop(&mut self) {
                            self.queue.gone.store(true, Ordering::SeqCst);
                            if let Some(gone) = self.gone.take() {
                                self.bridge.post_always(gone);
                            }
                        }
                    }
                    let mut guard =
                        GoneGuard { bridge: bridge.clone(), queue: queue.clone(), gone: Some(StatsEvent::WorkerGone) };
                    while let Some(mut batch) = queue.take() {
                        #[cfg(test)]
                        gate.wait();
                        // Skip jobs a newer request already superseded, before any work.
                        batch.retain(|job| {
                            job.lane().is_none_or(|lane| bridge.generation(lane) == Some(job.generation()))
                        });
                        if batch.is_empty() {
                            continue;
                        }
                        let today = Day::today();
                        let mut history = None;
                        let mut states = None;
                        for job in batch {
                            // One load per burst, after it was taken: an
                            // answer can't be older than its request.
                            let load = || {
                                #[cfg(test)]
                                gate.loaded();
                                History::load(&data, today)
                            };
                            match job {
                                #[cfg(test)]
                                Job::Die => panic!("stats thread killed by a test"),
                                Job::Reset { request_id, book_id } => {
                                    let error = store.reset_stats(book_id.as_deref()).err().map(|e| format!("{e:#}"));
                                    bridge.post_always(StatsEvent::Reset { request_id, book_id, error });
                                }
                                Job::Overview { request_id, generation, span, periods_back, day } => {
                                    let history = history.get_or_insert_with(load);
                                    let states = states.get_or_insert_with(|| BookStates::new(&store));
                                    let (goal, counted) = goals(&settings);
                                    let overview = overview(history, span, periods_back, day, goal, counted, states);
                                    bridge.post(
                                        Lane::Query,
                                        generation,
                                        StatsEvent::Overview { request_id, overview: Box::new(overview) },
                                    );
                                }
                                Job::Books { request_id, generation } => {
                                    let history = history.get_or_insert_with(load);
                                    let states = states.get_or_insert_with(|| BookStates::new(&store));
                                    let books = books(history, states);
                                    bridge.post(Lane::Snapshot, generation, StatsEvent::Books { request_id, books });
                                }
                                Job::Book { request_id, generation, book_id } => {
                                    let history = history.get_or_insert_with(load);
                                    let states = states.get_or_insert_with(|| BookStates::new(&store));
                                    let done = states.state(&book_id).done();
                                    let book = book_detail(history, &book_id, done, states);
                                    bridge.post(
                                        Lane::Details,
                                        generation,
                                        StatsEvent::Book { request_id, book_id, book },
                                    );
                                }
                                Job::Calendar { request_id, generation, kind, day, book_id } => {
                                    let history = history.get_or_insert_with(load);
                                    let states = states.get_or_insert_with(|| BookStates::new(&store));
                                    let (_, goal) = goals(&settings);
                                    let calendar = calendar(history, kind, day, book_id.as_deref(), goal, states);
                                    bridge.post(
                                        Lane::Calendar,
                                        generation,
                                        StatsEvent::Calendar { request_id, calendar },
                                    );
                                }
                                Job::Day { request_id, generation, day, book_id } => {
                                    let history = history.get_or_insert_with(load);
                                    let day = day_detail(history, day, book_id.as_deref());
                                    bridge.post(Lane::Day, generation, StatsEvent::Day { request_id, day });
                                }
                                Job::ThisRead { request_id, generation, book_id } => {
                                    let history = history.get_or_insert_with(load);
                                    let states = states.get_or_insert_with(|| BookStates::new(&store));
                                    let done = states.state(&book_id).done();
                                    let read = history.this_read(&book_id, done).as_ref().map(Into::into);
                                    bridge.post(Lane::Read, generation, StatsEvent::ThisRead { request_id, read });
                                }
                                Job::Home { request_id, generation } => {
                                    let history = history.get_or_insert_with(load);
                                    let (goal, counted) = goals(&settings);
                                    let home = home_summary(history, goal, counted);
                                    bridge.post(Lane::Home, generation, StatsEvent::Home { request_id, home });
                                }
                            }
                        }
                    }
                    guard.gone = None;
                })
                .map_err(|e| MobileError::Io { message: format!("starting the stats thread: {e}") })?
        };
        let worker = Worker { queue, join: Mutex::new(Some(join)) };
        Ok(Arc::new(Self {
            bridge,
            worker,
            settings,
            next_request: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            #[cfg(test)]
            gate,
        }))
    }

    #[cfg(test)]
    fn kill_for_test(&self) {
        self.worker.queue.push(Job::Die).unwrap();
    }

    #[cfg(test)]
    pub(crate) fn test_gate(&self) -> Arc<TestGate> {
        self.gate.clone()
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn guarded<T>(&self, what: &str, f: impl FnOnce() -> Result<T, MobileError>) -> Result<T, MobileError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(MobileError::Closed);
        }
        let result = bridge::call(what, f);
        // A dead thread closes the object only once `drain` handed over its last
        // answers and `WorkerGone`; the app then opens a fresh one.
        if matches!(result, Err(MobileError::Panicked { .. })) {
            self.closed.store(true, Ordering::SeqCst);
        }
        result
    }

    fn request_id(&self) -> u64 {
        self.next_request.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Starts a query on `lane`: a fresh generation supersedes the older
    /// requests of its kind, then the job waits on the worker.
    fn start(&self, what: &str, lane: Lane, job: impl FnOnce(u64, u64) -> Job) -> Result<u64, MobileError> {
        self.guarded(what, || {
            let request_id = self.request_id();
            let generation = self.bridge.issue(lane);
            self.worker.queue.push(job(request_id, generation))?;
            Ok(request_id)
        })
    }
}

#[uniffi::export]
impl Stats {
    /// Starts loading the overview of the period `periods_back` before the
    /// current one of `span` (0 is the current one; going back stops at the
    /// earliest period with reading). The result arrives in `drain` with the
    /// returned id; a newer overview request replaces it.
    pub fn overview(&self, span: StatsSpan, periods_back: u32) -> Result<u64, MobileError> {
        self.start("Stats::overview", Lane::Query, |request_id, generation| Job::Overview {
            request_id,
            generation,
            span,
            periods_back,
            day: None,
        })
    }

    /// Starts loading the overview of the period of `span` holding `day`
    /// ("YYYY-MM-DD"), for stepping and for drilling into a chart bar. Unlike
    /// `periods_back`, any period is reachable, even one with no reading.
    pub fn overview_of(&self, span: StatsSpan, day: String) -> Result<u64, MobileError> {
        let day = Day::parse(&day).ok_or(MobileError::InvalidInput { message: format!("not a local day: {day}") })?;
        self.start("Stats::overview_of", Lane::Query, |request_id, generation| Job::Overview {
            request_id,
            generation,
            span,
            periods_back: 0,
            day: Some(day),
        })
    }

    /// Starts loading Home's weekly card from the current local week.
    pub fn home(&self) -> Result<u64, MobileError> {
        self.start("Stats::home", Lane::Home, |request_id, generation| Job::Home { request_id, generation })
    }

    /// Starts loading the books with reading or a finish on record.
    pub fn books(&self) -> Result<u64, MobileError> {
        self.start("Stats::books", Lane::Snapshot, |request_id, generation| Job::Books { request_id, generation })
    }

    /// Starts loading one book's reading and its reads, oldest first.
    pub fn book(&self, book_id: String) -> Result<u64, MobileError> {
        self.start("Stats::book", Lane::Details, |request_id, generation| Job::Book { request_id, generation, book_id })
    }

    /// Starts loading the month or year of `day`; `book_id` limits it to
    /// one book's reading.
    pub fn calendar(&self, kind: StatsCalendarKind, day: String, book_id: Option<String>) -> Result<u64, MobileError> {
        let day = Day::parse(&day).ok_or(MobileError::InvalidInput { message: format!("not a local day: {day}") })?;
        self.start("Stats::calendar", Lane::Calendar, |request_id, generation| Job::Calendar {
            request_id,
            generation,
            kind,
            day,
            book_id,
        })
    }

    /// Starts loading what `day` read; `book_id` limits it to one book.
    pub fn day(&self, day: String, book_id: Option<String>) -> Result<u64, MobileError> {
        let day = Day::parse(&day).ok_or(MobileError::InvalidInput { message: format!("not a local day: {day}") })?;
        self.start("Stats::day", Lane::Day, |request_id, generation| Job::Day { request_id, generation, day, book_id })
    }

    /// Starts loading the read the finish screen shows for `book_id`: the
    /// current one while it has sessions, else the last finished one, as
    /// always for a finished book.
    pub fn this_read(&self, book_id: String) -> Result<u64, MobileError> {
        self.start("Stats::this_read", Lane::Read, |request_id, generation| Job::ThisRead {
            request_id,
            generation,
            book_id,
        })
    }

    /// Starts resetting the reading statistics of `book_id`, or of every
    /// book when None. Finished dates and the daily goal stay. The result
    /// arrives in `drain`; every reset reports, even a later one of another book.
    pub fn reset(&self, book_id: Option<String>) -> Result<u64, MobileError> {
        self.guarded("Stats::reset", || {
            let request_id = self.request_id();
            self.worker.queue.push(Job::Reset { request_id, book_id })?;
            Ok(request_id)
        })
    }

    /// Takes the ready results.
    pub fn drain(&self) -> Result<Vec<StatsEvent>, MobileError> {
        self.guarded("Stats::drain", || {
            let events = self.bridge.drain();
            if events.contains(&StatsEvent::WorkerGone) {
                self.closed.store(true, Ordering::SeqCst);
            }
            Ok(events)
        })
    }

    /// The saved daily goal.
    pub fn goal(&self) -> Result<StatsGoal, MobileError> {
        self.guarded("Stats::goal", || Ok(saved_goal(&self.settings)))
    }

    /// Saves the daily goal, capped at 8 hours or 1000 pages, and returns it
    /// as saved.
    pub fn set_goal(&self, goal: StatsGoal) -> Result<StatsGoal, MobileError> {
        self.guarded("Stats::set_goal", || {
            self.settings
                .update(|file| {
                    file.daily_goal_kind = goal.kind.into();
                    file.daily_reading_goal_mins = goal.minutes;
                    file.daily_reading_goal_pages = goal.pages;
                })
                .map_err(settings_error)?;
            Ok(saved_goal(&self.settings))
        })
    }
}

/// The reading state behind the books a burst answers with: the status the
/// Books tab filters on and whether the book is still in the library. A book
/// deleted from Verso keeps its statistics but loses its state file, so no
/// state means Removed; the state is read at most once per book per burst,
/// and never from disk when the listing proved there is none.
struct BookStates<'a> {
    store: &'a Store,
    saved: BookStateIds,
    cache: RefCell<HashMap<String, verso_core::store::BookState>>,
}

impl<'a> BookStates<'a> {
    fn new(store: &'a Store) -> Self {
        Self { store, saved: store.saved_book_ids(), cache: RefCell::new(HashMap::new()) }
    }

    /// The book's saved state; a default one when its file is gone.
    fn state(&self, id: &str) -> verso_core::store::BookState {
        if let Some(found) = self.cache.borrow().get(id) {
            return found.clone();
        }
        let state = self.saved.book(self.store, id);
        self.cache.borrow_mut().insert(id.to_owned(), state.clone());
        state
    }

    /// The book was deleted from the library: its reading state is gone.
    fn removed(&self, id: &str) -> bool {
        !self.saved.contains(id)
    }

    /// The status the Books tab and the book page show. A book with no state
    /// left falls back to its finish record, as the Kindle's list does.
    fn status(&self, line: &BookLine) -> StatsBookStatus {
        if self.removed(&line.id) {
            return if line.finished {
                StatsBookStatus::Finished
            } else if !line.finished_dates.is_empty() {
                StatsBookStatus::Rereading
            } else {
                StatsBookStatus::Reading
            };
        }
        let state = self.state(&line.id);
        if state.did_not_finish {
            StatsBookStatus::DidNotFinish
        } else if state.done() {
            StatsBookStatus::Finished
        } else if state.rereading || !line.finished_dates.is_empty() {
            StatsBookStatus::Rereading
        } else {
            StatsBookStatus::Reading
        }
    }
}

/// One line as the screens see it.
fn stats_book(line: &BookLine, states: &BookStates<'_>) -> StatsBook {
    StatsBook::from_line(line, states.status(line), states.removed(&line.id))
}

/// Every book with reading or a finish on record, in the history's order
/// (most time first); the status comes from each book's reading state.
fn books(history: &History, states: &BookStates<'_>) -> Vec<StatsBook> {
    history.books(aggregate::Filter::All).into_iter().map(|line| stats_book(line, states)).collect()
}
fn saved_goal(settings: &SavedSettings) -> StatsGoal {
    let file = settings.get();
    StatsGoal {
        kind: file.daily_goal_kind.into(),
        minutes: file.daily_reading_goal_mins,
        pages: file.daily_reading_goal_pages,
    }
}

/// The saved goal, and the core's goal every figure is judged by, which counts
/// listening as the setting says.
fn goals(settings: &SavedSettings) -> (StatsGoal, Goal) {
    let goal = saved_goal(settings);
    (goal, core_goal(goal, settings.get().count_listening_in_goal))
}

fn core_goal(goal: StatsGoal, listening: bool) -> Goal {
    Goal::chosen(goal.kind.into(), goal.minutes, goal.pages).counting_listening(listening)
}

/// Home's card, from the one weekly summary the overview also uses.
fn home_summary(history: &History, goal: StatsGoal, counted: Goal) -> StatsHome {
    let weekly = history.weekly(counted);
    StatsHome {
        goal,
        goal_done: counted.amount(&weekly.today),
        goal_met_today: weekly.goal_met_today,
        today_index: weekly.today_index,
        today: weekly.today.into(),
        week: weekly.week.into(),
        days_read: weekly.days_read,
        days: weekly.days.iter().map(|totals| (*totals).into()).collect(),
        has_reading: weekly.has_reading,
        listen_only: history.listen_only(),
    }
}

fn overview(
    history: &History,
    span: StatsSpan,
    periods_back: u32,
    day: Option<Day>,
    goal: StatsGoal,
    counted: Goal,
    states: &BookStates<'_>,
) -> StatsOverview {
    let period: Period = match day {
        Some(day) => history.around(span.into(), day),
        None => {
            let mut period = history.period(span.into());
            for _ in 0..periods_back {
                match history.step(period, false) {
                    Some(older) => period = older,
                    None => break,
                }
            }
            period
        }
    };
    let summary = history.summary(period);
    let compared = history.compared(period);
    let weekly = history.weekly(counted);
    let streaks = history.streaks(counted);
    StatsOverview {
        span,
        first_day: period.first.to_string(),
        last_day: period.last.to_string(),
        has_older: history.step(period, false).is_some(),
        has_newer: history.step(period, true).is_some(),
        totals: summary.totals.into(),
        days_read: summary.days_read,
        books_finished: summary.books_finished,
        secs_per_reading_day: summary.secs_per_reading_day(),
        bars: history.bars(period).iter().map(Into::into).collect(),
        previous: compared.map_or_else(|| Totals::default().into(), |compared| compared.totals.into()),
        previous_sessions: compared.map_or(0, |compared| compared.sessions),
        previous_covered: compared.is_some_and(|compared| compared.covered),
        habits: (&history.habits(period)).into(),
        current_streak: streaks.current,
        longest_streak: streaks.longest,
        week: weekly.week.into(),
        week_days_read: weekly.days_read,
        today: weekly.today.into(),
        today_day: history.today().to_string(),
        goal,
        goal_done: counted.amount(&weekly.today),
        goal_met_today: weekly.goal_met_today,
        empty: history.is_empty(),
        listen_only: history.listen_only(),
        books: history.books_in(period).iter().map(|line| stats_book(line, states)).collect(),
    }
}

/// One book's line and its reads; `done`: finished and not being re-read.
fn book_detail(history: &History, book_id: &str, done: bool, states: &BookStates<'_>) -> Option<StatsBookDetail> {
    let book = history.book(book_id)?;
    Some(StatsBookDetail {
        book: stats_book(book, states),
        reads: history.reads(book_id, done).iter().map(Into::into).collect(),
    })
}

/// A month or a year as the calendar draws it, shaded by the goal.
fn calendar(
    history: &History,
    kind: StatsCalendarKind,
    day: Day,
    book_id: Option<&str>,
    goal: Goal,
    states: &BookStates<'_>,
) -> StatsCalendar {
    let period = match kind {
        StatsCalendarKind::Month => history.around(Span::Month, day),
        StatsCalendarKind::Year => history.around(Span::Year, day),
    };
    let grid = history.calendar_of(book_id, period);
    StatsCalendar {
        kind,
        first_day: period.first.to_string(),
        last_day: period.last.to_string(),
        has_older: history.step(period, false).is_some(),
        has_newer: history.step(period, true).is_some(),
        lead: grid.lead as u32,
        days: grid
            .days
            .iter()
            .map(|(day, totals)| StatsCalendarDay {
                day: day.to_string(),
                weekday: (day.0 - day.monday().0) as u32,
                totals: (*totals).into(),
                shade: u32::from(aggregate::shade(totals, goal)),
                goal_met: goal.met(totals),
            })
            .collect(),
        books: history.books_in(period).iter().map(|line| stats_book(line, states)).collect(),
        book_id: book_id.map(str::to_owned),
    }
}

/// What one day read, its sessions and their by-book sums.
fn day_detail(history: &History, day: Day, book_id: Option<&str>) -> StatsDay {
    let detail = match book_id {
        Some(id) => history.book_day(id, day),
        None => history.day(day),
    };
    let listened = history.listened_books(day, book_id);
    let listening_secs = listened.iter().map(|(_, _, secs)| secs).sum();
    StatsDay {
        day: day.to_string(),
        totals: Totals { listening_secs, ..detail.totals }.into(),
        listened: listened
            .into_iter()
            .map(|(id, title, secs)| StatsListened {
                book_id: id.to_owned(),
                title: title.to_owned(),
                totals: Totals { listening_secs: secs, ..Default::default() }.into(),
            })
            .collect(),
        sessions: detail
            .sessions
            .iter()
            .map(|entry| {
                let (start, end) = entry.times();
                StatsSession {
                    book_id: entry.session.book_id.clone(),
                    title: entry.title.to_owned(),
                    start: start.h24(),
                    end: end.h24(),
                    totals: entry.session.totals().into(),
                }
            })
            .collect(),
        books: detail
            .by_book()
            .iter()
            .map(|book| StatsDayBook {
                book_id: book.book_id.to_owned(),
                title: book.title.to_owned(),
                totals: book.totals.into(),
                sessions: book.sessions,
                start: book.times.map(|(start, _)| start.h24()),
                end: book.times.map(|(_, end)| end.h24()),
            })
            .collect(),
        book_id: book_id.map(str::to_owned),
    }
}
