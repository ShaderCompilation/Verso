//! Host tests for the stats object: the daily goal, an empty history, the
//! request queue and resets. A real reading session showing up in the summary
//! is tested next to the reader's own stats test (`reader/tests.rs`), which
//! can drive its clock.

use std::time::{Duration, Instant};

use verso_core::stats::store::{Books, ReadingSession};

use super::*;
use crate::library::tests::{TestWaker, test_app};

pub(crate) fn wait_stats(stats: &Stats, mut found: impl FnMut(&StatsEvent) -> bool) -> Vec<StatsEvent> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut all = Vec::new();
    loop {
        all.extend(stats.drain().expect("drain"));
        if all.iter().any(&mut found) {
            return all;
        }
        assert!(Instant::now() < deadline, "timed out waiting for a stats event; got {all:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_goal_is_saved_capped_and_keeps_the_other_kinds_value() {
    let (dir, app) = test_app(TestWaker::new());
    let stats = app.stats().unwrap();
    assert_eq!(stats.goal().unwrap(), StatsGoal::default());
    let saved = stats.set_goal(StatsGoal { kind: StatsGoalKind::Pages, minutes: 30, pages: 5000 }).unwrap();
    assert_eq!(saved, StatsGoal { kind: StatsGoalKind::Pages, minutes: 30, pages: MAX_GOAL_PAGES });
    // Phone settings saved from the Settings screen leave the goal alone.
    let settings = app.settings().unwrap();
    app.update_settings(settings).unwrap();
    assert_eq!(stats.goal().unwrap(), saved);
    let file = std::fs::read_to_string(dir.path().join("files/verso/settings.json")).unwrap();
    assert!(file.contains("\"daily_goal_kind\":\"pages\""), "{file}");
}

#[test]
fn an_empty_history_answers_with_zeros_and_no_older_period() {
    let (_dir, app) = test_app(TestWaker::new());
    let stats = app.stats().unwrap();
    let id = stats.overview(StatsSpan::Week, 3).unwrap();
    let events = wait_stats(&stats, |event| matches!(event, StatsEvent::Overview { .. }));
    let Some(StatsEvent::Overview { request_id, overview }) = events.into_iter().next() else { unreachable!() };
    assert_eq!(request_id, id);
    assert!(overview.empty && !overview.has_older);
    assert_eq!((overview.totals.secs, overview.days_read, overview.current_streak), (0, 0, 0));
    assert_eq!(overview.bars.len(), 7);

    let id = stats.home().unwrap();
    let events = wait_stats(&stats, |event| matches!(event, StatsEvent::Home { .. }));
    let Some(StatsEvent::Home { request_id, home }) = events.into_iter().next() else { unreachable!() };
    assert_eq!(request_id, id);
    assert_eq!(home.days.len(), 7);
    assert!(!home.has_reading);
    assert!(home.today_index < 7);
    assert_eq!((home.week.secs, home.today.secs, home.days_read), (0, 0, 0));
    assert_eq!(overview.previous.secs, 0);
    assert_eq!(overview.habits.sessions, 0);
    assert_eq!(overview.week.secs, 0);
}

#[test]
fn the_home_week_runs_monday_to_sunday_and_keeps_its_goal() {
    fn session(date: &str, mins: u64) -> ReadingSession {
        ReadingSession { date: date.into(), secs: mins * 60, pages: mins, ..Default::default() }
    }
    let (_dir, app) = test_app(TestWaker::new());
    let states = BookStates::new(&app.store);
    let sessions = vec![session("2026-12-14", 20), session("2026-12-15", 15), session("2026-12-16", 30)];
    let goal = StatsGoal { kind: StatsGoalKind::Time, minutes: 30, pages: 0 };
    let wednesday = Day::parse("2026-12-16").unwrap();
    let history = History::new(sessions, Books::default(), Some(wednesday));
    let home = home_summary(&history, goal);
    assert_eq!(home.goal, goal);
    assert_eq!(home.today_index, 2);
    assert_eq!(home.today.minutes, 30);
    assert_eq!(home.week.minutes, 65);
    assert_eq!(home.days_read, 3);
    assert_eq!(home.days.iter().map(|day| day.minutes).collect::<Vec<_>>(), vec![20, 15, 30, 0, 0, 0, 0]);
    assert!(home.has_reading);

    let sunday = Day::parse("2026-12-20").unwrap();
    let sunday_history = History::new(history_sessions(), Books::default(), Some(sunday));
    let sunday_home = home_summary(&sunday_history, goal);
    assert_eq!(sunday_home.today_index, 6);
    assert_eq!(sunday_home.today.minutes, 0);
    assert_eq!(sunday_home.week.minutes, 65);

    let empty = home_summary(&History::new(vec![], Books::default(), Some(wednesday)), goal);
    assert!(!empty.has_reading && empty.week.minutes == 0 && empty.days_read == 0);

    // The overview takes the same weekly figures, so Home and it can't disagree.
    let overview = overview(&history, StatsSpan::Week, 0, None, goal, &states);
    assert_eq!(
        (overview.goal, overview.today, overview.week, overview.week_days_read),
        (home.goal, home.today, home.week, home.days_read)
    );
}

fn history_sessions() -> Vec<ReadingSession> {
    [("2026-12-14", 20), ("2026-12-15", 15), ("2026-12-16", 30)]
        .into_iter()
        .map(|(date, mins)| ReadingSession { date: date.into(), secs: mins * 60, pages: mins, ..Default::default() })
        .collect()
}

#[test]
fn an_anchored_overview_shows_the_period_holding_the_day_and_counts_its_sessions() {
    let (_dir, app) = test_app(TestWaker::new());
    let states = BookStates::new(&app.store);
    let goal = StatsGoal { kind: StatsGoalKind::Time, minutes: 30, pages: 0 };
    let wednesday = Day::parse("2026-12-16").unwrap();
    let history = History::new(history_sessions(), Books::default(), Some(wednesday));

    // A month with no reading at all, before the first session: shown, not
    // clamped to the earliest month that has one.
    let november = overview(&history, StatsSpan::Month, 0, Some(Day::parse("2026-11-15").unwrap()), goal, &states);
    assert_eq!((november.first_day.as_str(), november.last_day.as_str()), ("2026-11-01", "2026-11-30"));
    assert_eq!(november.totals.secs, 0);
    assert!(november.bars.iter().all(|bar| bar.sessions == 0));

    // The week holding the day, its bars counted in sessions, and the day
    // itself for the running-period label and the future bars.
    let week = overview(&history, StatsSpan::Week, 0, Some(wednesday), goal, &states);
    assert_eq!((week.first_day.as_str(), week.last_day.as_str()), ("2026-12-14", "2026-12-20"));
    assert_eq!(week.today_day, "2026-12-16");
    assert_eq!(week.bars.iter().map(|bar| bar.sessions).collect::<Vec<_>>(), vec![1, 1, 1, 0, 0, 0, 0]);
    assert_eq!(week.bars.iter().map(|bar| bar.totals.minutes).collect::<Vec<_>>(), vec![20, 15, 30, 0, 0, 0, 0]);
    assert_eq!(week.previous_sessions, 0);
    assert!(!week.previous_covered, "the week before the first session isn't covered");

    // A week inside a longer history compares its sessions with the week
    // before, clipped at the same point.
    let sessions: Vec<ReadingSession> = ["2026-12-07", "2026-12-08", "2026-12-14", "2026-12-15"]
        .into_iter()
        .map(|date| ReadingSession { date: date.into(), secs: 600, pages: 2, ..Default::default() })
        .collect();
    let history = History::new(sessions, Books::default(), Some(Day::parse("2026-12-16").unwrap()));
    let week = overview(&history, StatsSpan::Week, 0, Some(Day::parse("2026-12-16").unwrap()), goal, &states);
    assert_eq!(week.previous_sessions, 2, "the same point last week");
    assert!(week.previous_covered);
}

#[test]
fn the_anchored_overview_request_shows_any_period_and_refuses_a_bad_day() {
    let (_dir, app) = test_app(TestWaker::new());
    let stats = app.stats().unwrap();
    assert!(matches!(stats.overview_of(StatsSpan::Month, "yesterday".into()), Err(MobileError::InvalidInput { .. })));
    let id = stats.overview_of(StatsSpan::Month, "2025-01-15".into()).unwrap();
    let events = wait_stats(&stats, |event| matches!(event, StatsEvent::Overview { .. }));
    let Some(StatsEvent::Overview { request_id, overview }) = events.into_iter().next() else { unreachable!() };
    assert_eq!(request_id, id);
    assert_eq!((overview.first_day.as_str(), overview.last_day.as_str()), ("2025-01-01", "2025-01-31"));
    assert_eq!(overview.bars.len(), 5, "January 2025 runs over five calendar rows");
    assert!(overview.empty);
    assert_eq!(overview.today_day.len(), 10, "a YYYY-MM-DD local day");
}

#[test]
fn a_dead_stats_thread_is_replaced_by_a_working_object() {
    let (_dir, app) = test_app(TestWaker::new());
    let first = app.stats().unwrap();
    let home = first.home().unwrap();
    first.kill_for_test();
    // A request that finds the thread dead doesn't lose the answers before it.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(first.books(), Err(MobileError::WorkerGone)) {
        assert!(Instant::now() < deadline, "a dead thread went on taking requests");
        std::thread::sleep(Duration::from_millis(2));
    }
    let events = wait_stats(&first, |event| matches!(event, StatsEvent::WorkerGone));
    assert!(answered(&events).contains(&("home", home)));
    assert!(first.is_closed());
    assert!(matches!(first.overview(StatsSpan::Week, 0), Err(MobileError::Closed)));
    let fresh = app.stats().unwrap();
    assert!(!Arc::ptr_eq(&first, &fresh));
    fresh.overview(StatsSpan::Week, 0).unwrap();
    wait_stats(&fresh, |event| matches!(event, StatsEvent::Overview { .. }));
}

/// The request ids of the answers that came back, in the order they were
/// drained.
fn answered(events: &[StatsEvent]) -> Vec<(&'static str, u64)> {
    events
        .iter()
        .filter_map(|event| match event {
            StatsEvent::Home { request_id, .. } => Some(("home", *request_id)),
            StatsEvent::Overview { request_id, .. } => Some(("overview", *request_id)),
            StatsEvent::Books { request_id, .. } => Some(("books", *request_id)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_queue_keeps_one_waiting_query_per_lane_and_answers_home_first() {
    let queue = Queue::new();
    let overview = |request_id, generation| Job::Overview {
        request_id,
        generation,
        span: StatsSpan::Week,
        periods_back: 0,
        day: None,
    };
    queue.push(overview(1, 1)).unwrap();
    queue.push(Job::Books { request_id: 2, generation: 2 }).unwrap();
    // The newer overview drops the waiting older one.
    queue.push(overview(3, 3)).unwrap();
    queue.push(Job::Home { request_id: 4, generation: 4 }).unwrap();
    let batch = queue.take().unwrap();
    assert_eq!(batch.iter().map(Job::request_id).collect::<Vec<_>>(), [4, 2, 3]);
}

#[test]
fn a_home_request_is_answered_first_and_superseded_work_is_skipped() {
    let (_dir, app) = test_app(TestWaker::new());
    let stats = app.stats().unwrap();
    let gate = stats.test_gate();
    gate.close();
    // The worker takes the first overview and holds; everything after it
    // queues while the older overview is superseded.
    let old = stats.overview(StatsSpan::Week, 0).unwrap();
    gate.wait_for_batch();
    let home = stats.home().unwrap();
    let newer = stats.overview(StatsSpan::Month, 0).unwrap();
    let books = stats.books().unwrap();
    gate.release();
    let events = wait_stats(&stats, |event| matches!(event, StatsEvent::Books { .. }));
    assert_eq!(answered(&events), [("home", home), ("overview", newer), ("books", books)]);
    assert!(
        !events.iter().any(|event| matches!(event, StatsEvent::Overview { request_id, .. } if *request_id == old)),
        "the superseded overview is skipped, not answered"
    );
    assert_eq!(gate.loads(), 1, "one burst loads the files once");
}

#[test]
fn what_was_read_after_a_finish_joins_that_read_unless_the_book_is_reread() {
    use verso_core::stats::store::{BookRecord, Year};
    use verso_core::store::{BookState, atomic};

    let (_dir, app) = test_app(TestWaker::new());
    let stats = app.stats().unwrap();
    let stats_dir = verso_core::stats::store::dir(&app.store.root());
    std::fs::create_dir_all(&stats_dir).unwrap();
    // Finished on the 1st; the notes, or the last page again, on the 2nd.
    let session =
        |date: &str, secs| ReadingSession { book_id: "a".into(), date: date.into(), secs, ..Default::default() };
    let sessions = vec![session("2026-12-01", 600), session("2026-12-02", 300)];
    atomic(&stats_dir.join("2026.json"), &Year { version: 1, sessions }).unwrap();
    let record = BookRecord { finished: true, finished_dates: vec!["2026-12-01".into()], ..Default::default() };
    let books = Books { version: 1, books: [("a".into(), record)].into(), ..Default::default() };
    atomic(&stats_dir.join("books.json"), &books).unwrap();

    // A re-read, on the other hand, is the read those sessions belong to.
    for (rereading, expected) in [(false, (1, true, 900)), (true, (2, false, 300))] {
        app.store.save_book("a", &BookState { finished: true, rereading, ..Default::default() }).unwrap();
        stats.this_read("a".into()).unwrap();
        let events = wait_stats(&stats, |event| matches!(event, StatsEvent::ThisRead { .. }));
        let Some(StatsEvent::ThisRead { read: Some(read), .. }) = events.into_iter().next() else { unreachable!() };
        assert_eq!((read.index, read.ended, read.totals.secs), expected, "rereading: {rereading}");
        // The book's history tells the same.
        stats.book("a".into()).unwrap();
        let events = wait_stats(&stats, |event| matches!(event, StatsEvent::Book { .. }));
        let Some(StatsEvent::Book { book_id, book: Some(book), .. }) = events.into_iter().next() else {
            unreachable!()
        };
        assert_eq!(book_id, "a");
        assert_eq!(book.reads.last(), Some(&read), "rereading: {rereading}");
        assert_eq!(
            book.reads.last().map(|r| r.longest_session_secs),
            Some(if rereading { 300 } else { 600 }),
            "the read knows its longest session; rereading: {rereading}"
        );
    }
}

#[test]
fn a_reset_clears_sessions_and_keeps_finishes_the_goal_and_other_books() {
    use verso_core::stats::BookStats;
    use verso_core::stats::store::{BookRecord, Books, Year, read_books, read_year};
    use verso_core::store::{BookState, atomic};

    let (_dir, app) = test_app(TestWaker::new());
    let stats = app.stats().unwrap();
    let goal = stats.set_goal(StatsGoal { kind: StatsGoalKind::Pages, minutes: 30, pages: 80 }).unwrap();
    let root = app.store.root();
    let stats_dir = verso_core::stats::store::dir(&root);
    std::fs::create_dir_all(&stats_dir).unwrap();
    let session = |book: &str, secs: u64| ReadingSession {
        book_id: book.into(),
        date: "2026-12-01".into(),
        secs,
        pages: secs / 60,
        ..Default::default()
    };
    atomic(&stats_dir.join("2026.json"), &Year { version: 1, sessions: vec![session("a", 600), session("b", 300)] })
        .unwrap();
    let record = BookRecord {
        title: "Emma".into(),
        finished: true,
        finished_dates: vec!["2026-12-01".into()],
        ..Default::default()
    };
    atomic(
        &stats_dir.join("books.json"),
        &Books { version: 1, books: [("a".into(), record)].into(), ..Default::default() },
    )
    .unwrap();
    for id in ["a", "b"] {
        let state = BookState {
            stats: Some(BookStats { read_secs: 600, sessions: 1, ..Default::default() }),
            ..Default::default()
        };
        app.store.save_book(id, &state).unwrap();
    }

    let id = stats.reset(Some("a".into())).unwrap();
    let events = wait_stats(&stats, |event| matches!(event, StatsEvent::Reset { request_id, .. } if *request_id == id));
    let reset = events.iter().find_map(|event| match event {
        StatsEvent::Reset { request_id, book_id, error } if *request_id == id => Some((book_id.clone(), error.clone())),
        _ => None,
    });
    assert_eq!(reset, Some((Some("a".into()), None)));
    assert_eq!(read_year(&root, 2026).sessions.iter().map(|s| s.book_id.as_str()).collect::<Vec<_>>(), ["b"]);
    assert_eq!(read_books(&root).books["a"].finished_dates, ["2026-12-01"], "finishes stay");
    assert_eq!(stats.goal().unwrap(), goal, "the goal stays");
    assert_eq!((app.store.book("a").stats.is_none(), app.store.book("b").stats.is_some()), (true, true));

    let id = stats.reset(None).unwrap();
    wait_stats(&stats, |event| matches!(event, StatsEvent::Reset { request_id, .. } if *request_id == id));
    assert!(read_year(&root, 2026).sessions.is_empty());
    assert_eq!(read_books(&root).books["a"].finished_dates, ["2026-12-01"]);
    assert_eq!(stats.goal().unwrap(), goal);
    assert!(app.store.book("b").stats.is_none());
}

#[test]
fn the_books_list_gives_each_book_its_reading_state_and_marks_deleted_ones() {
    use verso_core::stats::store::{BookRecord, Books, Year};
    use verso_core::store::{BookState, atomic};

    let (_dir, app) = test_app(TestWaker::new());
    let stats = app.stats().unwrap();
    let root = app.store.root();
    let stats_dir = verso_core::stats::store::dir(&root);
    std::fs::create_dir_all(&stats_dir).unwrap();
    let session = |book: &str, secs: u64| ReadingSession {
        book_id: book.into(),
        date: "2026-12-01".into(),
        secs,
        pages: 1,
        ..Default::default()
    };
    atomic(
        &stats_dir.join("2026.json"),
        &Year {
            version: 1,
            sessions: vec![session("reading", 600), session("done", 300), session("again", 900), session("dnf", 300)],
        },
    )
    .unwrap();
    let record = |title: &str, finished: bool, dates: &[&str]| BookRecord {
        title: title.into(),
        finished,
        finished_dates: dates.iter().map(|d| d.to_string()).collect(),
        ..Default::default()
    };
    atomic(
        &stats_dir.join("books.json"),
        &Books {
            version: 1,
            books: [
                ("done".into(), record("Done", true, &["2026-11-20"])),
                ("again".into(), record("Again", true, &["2025-01-01"])),
                ("gone".into(), record("Gone", true, &["2025-02-02"])),
            ]
            .into(),
            ..Default::default()
        },
    )
    .unwrap();
    for (id, state) in [
        ("reading", BookState::default()),
        ("done", BookState { finished: true, status_at: 1, ..Default::default() }),
        ("again", BookState { finished: true, rereading: true, ..Default::default() }),
        ("dnf", BookState { did_not_finish: true, ..Default::default() }),
    ] {
        app.store.save_book(id, &state).unwrap();
    }

    let listed = || {
        let id = stats.books().unwrap();
        let events =
            wait_stats(&stats, |event| matches!(event, StatsEvent::Books { request_id, .. } if *request_id == id));
        events
            .iter()
            .find_map(|event| match event {
                StatsEvent::Books { request_id, books } if *request_id == id => Some(books.clone()),
                _ => None,
            })
            .expect("a books answer")
    };
    let by_id = |books: Vec<StatsBook>| -> Vec<(String, StatsBookStatus, bool)> {
        books.into_iter().map(|b| (b.book_id, b.status, b.removed)).collect()
    };

    // Every book with reading or a finish, the deleted one included, with
    // the status its reading state gives it.
    let all = by_id(listed());
    assert_eq!(
        all.iter().find(|(id, ..)| id == "reading").map(|(_, s, r)| (*s, *r)),
        Some((StatsBookStatus::Reading, false))
    );
    assert_eq!(
        all.iter().find(|(id, ..)| id == "done").map(|(_, s, r)| (*s, *r)),
        Some((StatsBookStatus::Finished, false))
    );
    assert_eq!(
        all.iter().find(|(id, ..)| id == "again").map(|(_, s, r)| (*s, *r)),
        Some((StatsBookStatus::Rereading, false))
    );
    assert_eq!(
        all.iter().find(|(id, ..)| id == "dnf").map(|(_, s, r)| (*s, *r)),
        Some((StatsBookStatus::DidNotFinish, false))
    );
    // No reading state left: deleted in Verso, its figures and name stay.
    let gone = all.iter().find(|(id, ..)| id == "gone").expect("the deleted book is listed");
    assert_eq!((gone.1, gone.2), (StatsBookStatus::Finished, true), "a deleted finished book");
}

#[test]
fn the_overview_lists_the_periods_books_most_time_first() {
    let (_dir, app) = test_app(TestWaker::new());
    let states = BookStates::new(&app.store);
    let goal = StatsGoal { kind: StatsGoalKind::Time, minutes: 30, pages: 0 };
    let monday = Day::parse("2026-12-14").unwrap();
    let session = |book: &str, date: &str, mins: u64| ReadingSession {
        book_id: book.into(),
        date: date.into(),
        secs: mins * 60,
        pages: mins,
        ..Default::default()
    };
    let history = History::new(
        vec![session("a", "2026-12-15", 10), session("b", "2026-12-16", 25), session("c", "2026-12-08", 40)],
        Books::default(),
        Some(monday),
    );
    let week = overview(&history, StatsSpan::Week, 0, None, goal, &states);
    assert_eq!(
        week.books.iter().map(|b| (b.book_id.as_str(), b.totals.minutes)).collect::<Vec<_>>(),
        [("b", 25), ("a", 10)],
        "the shown period's books, most time first"
    );
    assert_eq!(week.books[0].sessions, 1, "the period's sessions, not the whole history");
    assert_eq!(week.books[0].first_read_day.as_deref(), Some("2026-12-16"), "the period's first day");
}
