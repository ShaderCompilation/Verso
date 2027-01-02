//! Offers on open: KOReader's check and the server's position, the card
//! and the jumps it offers.

use super::*;
use verso_core::document::thread::{LocateRequest, LocatedPage};

fn koreader_progress(position: &str) -> verso_core::koreader::Progress {
    verso_core::koreader::Progress {
        position: Position(position.into()),
        percent: 0.6,
        status: verso_core::koreader::Status::Reading,
        modified: KOREADER_AT,
        status_day: None,
    }
}

/// A reader waiting for the KOReader check, its book open on page 1.
fn koreader_reader(name: &str, theme: &Theme) -> (Reader, std::sync::mpsc::Receiver<Command>) {
    opened_reader(name, theme, true)
}

/// A reader with its book open on page 1 of 20; `koreader`: waiting for
/// the KOReader check.
fn opened_reader(name: &str, theme: &Theme, koreader: bool) -> (Reader, std::sync::mpsc::Receiver<Command>) {
    let (mut r, commands) = test_reader(name);
    r.offer = offer::Check::new(&BookState::default(), koreader);
    test_cx(theme, |cx| {
        r.receive(
            Reply::Opened {
                columns: 1,
                contents_pending: false,
                generation: 1,
                metadata: Metadata::default(),
                toc: Default::default(),
                page_map: Default::default(),
                pages: 20,
                current: 0,
                part: 0,
                pdf: None,
                lost: false,
                flows: vec![],
                starts: vec![],
            },
            cx,
        );
        r.receive(Reply::Page(test_page(1, 0)), cx);
    });
    (r, commands)
}

fn locate_sent(commands: &std::sync::mpsc::Receiver<Command>) -> Option<(LocateRequest, Position)> {
    commands.try_iter().find_map(|c| match c {
        Command::Locate { request, position, .. } => Some((request, position.unwrap_or_default())),
        _ => None,
    })
}

/// The book thread's answer for a position on `page`.
fn found(page: usize, progress: u32) -> Option<LocatedPage> {
    Some(LocatedPage { page, progress, offset: None, by_progress: false })
}

/// When KOReader's position was saved in `koreader_progress`.
const KOREADER_AT: u64 = 1_763_800_000;

/// The server's record from a phone, a minute newer than KOReader's.
fn remote(position: Option<&str>, percent: f64) -> verso_core::sync::Remote {
    verso_core::sync::Remote {
        position: position.map(|p| Position(p.into())),
        percent: Some(percent),
        device: "Phone".into(),
        device_id: "PHONE".into(),
        timestamp: KOREADER_AT + 60,
        ..Default::default()
    }
}

fn sync_seen(r: &mut Reader) -> Option<verso_core::sync::Seen> {
    r.persistence.flush().unwrap();
    r.store.book("book").sync_seen
}

fn koreader_seen(r: &mut Reader) -> Option<verso_core::koreader::Seen> {
    r.persistence.flush().unwrap();
    r.store.book("book").koreader_seen
}

#[test]
fn koreader_card_offers_a_newer_position_and_stay_here_records_it() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = koreader_reader("koreader-stay", &theme);
    assert!(r.busy(), "waiting for the I/O thread");
    test_cx(&theme, |cx| {
        r.koreader_checked(Ok(Some((verso_core::koreader::OnOpen::Offer, koreader_progress("/k")))), cx)
    });
    let (request, position) = locate_sent(&commands).expect("the book thread is asked for the page");
    assert_eq!((request.generation, position.0.as_str()), (1, "/k"));
    assert!(r.busy() && r.offer.card().is_none());
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
    let card = r.offer.card().expect("the card is up");
    assert_eq!(r.card_title().unwrap(), "KOReader: p. 10 · 45%");
    assert!(card.detail.ends_with("ahead of this page"), "{}", card.detail);
    assert!(!r.busy());
    assert!(r.card_visible());
    // The card covers the page: nothing is timed under it.
    let at = Moment::now();
    r.track_reading(at);
    r.stats.stop(Moment { mono: at.mono + Duration::from_secs(30), unix: at.unix + 30 });
    assert!(r.stats.sittings().is_empty());
    draw_reader(&mut r, &theme);
    let (stay, _) = r.offer.card().unwrap().buttons();
    tap_at(&mut r, &theme, stay.center());
    assert!(r.offer.card().is_none());
    assert_eq!(r.shown.as_ref().unwrap().number, 0, "staying here");
    assert!(commands.try_iter().all(|c| !matches!(c, Command::Position { .. })));
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-stay");
}

#[test]
fn koreader_card_go_there_jumps_with_the_way_back() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = koreader_reader("koreader-go", &theme);
    test_cx(&theme, |cx| {
        r.koreader_checked(Ok(Some((verso_core::koreader::OnOpen::Offer, koreader_progress("/k")))), cx)
    });
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
    let (_, go) = r.offer.card().unwrap().buttons();
    tap_at(&mut r, &theme, go.center());
    assert!(r.offer.card().is_none());
    let (position, jump) = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Position { position, jump, .. } => Some((position, jump)),
            _ => None,
        })
        .expect("Go there jumps");
    assert_eq!(position.0, "/k");
    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, 9) }, cx));
    assert_eq!(r.shown.as_ref().unwrap().number, 9);
    assert!(r.back_visible());
    assert_eq!(r.back_label(), "Back to p. 1");
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-go");
}

#[test]
fn koreader_page_turns_before_and_after_the_reply() {
    use verso_core::geom::Point;
    let theme = Theme::for_dpi(150);
    // Before: nothing shown and nothing recorded, so the next open asks again.
    let (mut r, commands) = koreader_reader("koreader-turn-before", &theme);
    test_cx(&theme, |cx| {
        r.koreader_checked(Ok(Some((verso_core::koreader::OnOpen::Offer, koreader_progress("/k")))), cx)
    });
    let (request, _) = locate_sent(&commands).unwrap();
    r.cache.insert(test_page(1, 1), (0, 0));
    tap_at(&mut r, &theme, Point::new(590, 400));
    assert_eq!(r.shown.as_ref().unwrap().number, 1);
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
    assert!(r.offer.card().is_none() && !r.busy());
    assert_eq!(koreader_seen(&mut r), None);
    // Nor does that early turn count as reading on; one after it does.
    r.after_present();
    assert!(!r.read_on);
    r.cache.insert(test_page(1, 2), (0, 0));
    tap_at(&mut r, &theme, Point::new(590, 400));
    assert!(r.read_on);
    remove_store("koreader-turn-before");
    // After: the card is up, and a page turn counts as Stay here.
    let (mut r, commands) = koreader_reader("koreader-turn-after", &theme);
    test_cx(&theme, |cx| {
        r.koreader_checked(Ok(Some((verso_core::koreader::OnOpen::Offer, koreader_progress("/k")))), cx)
    });
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
    assert!(r.offer.card().is_some());
    r.cache.insert(test_page(1, 1), (0, 0));
    tap_at(&mut r, &theme, Point::new(590, 400));
    assert_eq!(r.shown.as_ref().unwrap().number, 1, "the page still turns");
    assert!(r.offer.card().is_none());
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-turn-after");
    // So does a page button.
    let (mut r, _commands) = reader_with_card("koreader-key", &theme, false);
    r.cache.insert(test_page(1, 1), (0, 0));
    test_cx(&theme, |cx| {
        r.on_key(KeyAction::PageNext, cx);
    });
    assert_eq!(r.shown.as_ref().unwrap().number, 1);
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-key");
}

/// A reader on page 1 with the card for page 10 up: the server's or KOReader's.
fn reader_with_card(name: &str, theme: &Theme, server: bool) -> (Reader, std::sync::mpsc::Receiver<Command>) {
    let (mut r, commands) = opened_reader(name, theme, !server);
    test_cx(theme, |cx| {
        if server {
            r.offer_server(remote(Some("/s"), 0.45), 0, cx);
        } else {
            r.koreader_checked(Ok(Some((verso_core::koreader::OnOpen::Offer, koreader_progress("/k")))), cx);
        }
    });
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
    assert!(r.card_visible());
    (r, commands)
}

/// Whether the offer was recorded as dealt with, from either source.
fn offer_recorded(r: &mut Reader) -> bool {
    sync_seen(r).is_some() || koreader_seen(r).is_some()
}

#[test]
fn what_opens_over_the_card_hides_it_without_an_answer() {
    use verso_core::geom::Point;
    let theme = Theme::for_dpi(150);
    for server in [true, false] {
        for how in ["menu", "menu-swipe", "drawer", "drawer-over-menu"] {
            let case = format!("card-under-{how}-{server}");
            let (mut r, commands) = reader_with_card(&case, &theme, server);
            let (stay, go) = r.offer.card().unwrap().buttons();
            match how {
                "menu-swipe" => test_cx(&theme, |cx| {
                    let (from, to) = (Point::new(300, 795), Point::new(300, 600));
                    r.on_gesture(Gesture::Down(from), cx);
                    r.on_gesture(Gesture::Swipe { dir: Direction::Up, from, to }, cx);
                }),
                // The app ends the swipe's touch before it opens the drawer.
                "drawer" => test_cx(&theme, |cx| {
                    let top = Point::new(300, 5);
                    r.on_gesture(Gesture::Down(top), cx);
                    r.on_gesture(Gesture::Cancel(top), cx);
                }),
                _ => tap_at(&mut r, &theme, Point::new(300, 400)),
            }
            if how.starts_with("drawer") {
                r.top_drawer_opened();
            } else {
                assert!(matches!(r.overlay, Overlay::Menu(_)) && !r.card_visible(), "{case}");
                // Its buttons are out of reach, wherever the menu's are.
                for button in [stay, go] {
                    test_cx(&theme, |cx| {
                        r.on_gesture(Gesture::Down(button.center()), cx);
                        r.on_gesture(Gesture::Cancel(button.center()), cx);
                    });
                }
                r.overlay = Overlay::None;
            }
            assert!(!offer_recorded(&mut r), "{case}");
            assert!(r.card_visible(), "{case}: back over the same page");
            // It still answers.
            tap_at(&mut r, &theme, stay.center());
            assert!(offer_recorded(&mut r) && r.offer.card().is_none(), "{case}");
            assert!(commands.try_iter().all(|c| !matches!(c, Command::Position { .. })), "{case}");
            remove_store(&case);
        }
        // Closing the book, sleep and quit leave it for the next open.
        for how in ["close", "sleep", "quit"] {
            let case = format!("card-hidden-{how}-{server}");
            let (mut r, _commands) = reader_with_card(&case, &theme, server);
            tap_at(&mut r, &theme, Point::new(300, 400));
            match how {
                "close" => r.close().unwrap(),
                "sleep" => r.on_sleep(),
                _ => r.on_quit().unwrap(),
            }
            assert!(!offer_recorded(&mut r), "{case}");
            if how == "sleep" && server {
                // The card is back, and the wake's check doesn't offer its
                // position a second time in the pill.
                r.on_wake(Instant::now());
                assert!(r.card_visible());
                test_cx(&theme, |cx| r.offer_server(remote(Some("/s"), 0.45), 0, cx));
                assert!(r.sync.pulled.is_none() && r.sync.lookup.is_none());
            }
            remove_store(&case);
        }
    }
}

#[test]
fn moving_on_other_than_by_a_turn_leaves_the_card_unanswered() {
    use verso_core::geom::Point;
    let theme = Theme::for_dpi(150);
    for server in [true, false] {
        for how in ["slider", "jump", "layout"] {
            let case = format!("card-passed-{how}-{server}");
            let (mut r, commands) = reader_with_card(&case, &theme, server);
            tap_at(&mut r, &theme, Point::new(300, 400));
            match how {
                "slider" => test_cx(&theme, |cx| {
                    r.go_to(5, false, cx);
                    r.receive(Reply::Page(test_page(1, 5)), cx);
                }),
                // Contents, a search hit, a bookmark or a link.
                "jump" => {
                    r.overlay = Overlay::None;
                    test_cx(&theme, |cx| r.jump_away(None, Position("/c".into()), cx));
                    assert!(!r.card_visible(), "{case}: not over the page being left");
                    let jump = r.jump;
                    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, 5) }, cx));
                }
                _ => r.changed(),
            }
            assert!(r.offer.card().is_none() && !offer_recorded(&mut r), "{case}");
            // The server's waits for the pill, KOReader's for the next open.
            assert_eq!(r.sync.pulled.is_some(), server, "{case}");
            if how != "layout" {
                assert_eq!(locate_sent(&commands).is_some_and(|(_, at)| at.0 == "/s"), server, "{case}");
            }
            remove_store(&case);
        }
    }
}

#[test]
fn positions_without_a_card_are_recorded() {
    let theme = Theme::for_dpi(150);
    // On the page shown: KOReader's, and the server's by position or by
    // its percentage alone.
    let (mut r, commands) = koreader_reader("koreader-same-page", &theme);
    test_cx(&theme, |cx| {
        r.koreader_checked(Ok(Some((verso_core::koreader::OnOpen::Offer, koreader_progress("/k")))), cx)
    });
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(0, 0) }, cx));
    assert!(r.offer.card().is_none() && !r.busy());
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-same-page");
    for (name, phone) in [("server-same-page", remote(Some("/s"), 0.02)), ("server-same-percent", remote(None, 0.01))] {
        let (mut r, commands) = opened_reader(name, &theme, false);
        test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
        let (request, _) = locate_sent(&commands).unwrap();
        test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(0, 200) }, cx));
        assert!(r.offer.card().is_none() && !r.busy(), "{name}");
        assert_eq!(sync_seen(&mut r), Some(verso_core::sync::Seen::of(&phone)), "{name}");
        remove_store(name);
    }
    // The pill records a Readest position at most 3 pages behind the page
    // shown, and still offers one further behind.
    for (name, found_page, offered) in [("pill-readest-near", 1, false), ("pill-readest-far", 0, true)] {
        let (mut r, commands) = opened_reader(name, &theme, false);
        r.shown = Some(test_page(1, 4));
        let mut readest = remote(Some("/r"), 0.2);
        readest.device_id = "readest".into();
        readest.device = "Readest".into();
        test_cx(&theme, |cx| r.offer_server(readest.clone(), 0, cx));
        let (request, _) = locate_sent(&commands).expect("the pill's page is looked up");
        test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(found_page, 2000) }, cx));
        assert_eq!(r.sync.pill.is_some(), offered, "{name}");
        assert_eq!(sync_seen(&mut r), (!offered).then(|| verso_core::sync::Seen::of(&readest)), "{name}");
        remove_store(name);
    }
    // Exactly where Verso opened: recorded without asking the book thread.
    let (mut r, commands) = koreader_reader("koreader-record", &theme);
    test_cx(&theme, |cx| {
        r.koreader_checked(Ok(Some((verso_core::koreader::OnOpen::Record, koreader_progress("page-0")))), cx)
    });
    assert!(locate_sent(&commands).is_none() && !r.busy());
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("page-0").seen()));
    remove_store("koreader-record");
    // A relayout before the reply drops the check: nothing recorded.
    let (mut r, commands) = koreader_reader("koreader-relayout", &theme);
    test_cx(&theme, |cx| {
        r.koreader_checked(Ok(Some((verso_core::koreader::OnOpen::Offer, koreader_progress("/k")))), cx)
    });
    let (request, _) = locate_sent(&commands).unwrap();
    r.changed();
    assert!(!r.offer.busy());
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
    assert!(r.offer.card().is_none());
    assert_eq!(koreader_seen(&mut r), None);
    remove_store("koreader-relayout");
    // The read arriving before the book opens waits for it.
    let (mut r, commands) = test_reader("koreader-early");
    r.offer = offer::Check::new(&BookState::default(), true);
    test_cx(&theme, |cx| {
        r.koreader_checked(Ok(Some((verso_core::koreader::OnOpen::Offer, koreader_progress("/k")))), cx)
    });
    assert!(locate_sent(&commands).is_none() && r.busy());
    test_cx(&theme, |cx| {
        r.receive(
            Reply::Opened {
                columns: 1,
                contents_pending: false,
                generation: 1,
                metadata: Metadata::default(),
                toc: Default::default(),
                page_map: Default::default(),
                pages: 20,
                current: 0,
                part: 0,
                pdf: None,
                lost: false,
                flows: vec![],
                starts: vec![],
            },
            cx,
        )
    });
    assert!(locate_sent(&commands).is_some());
    remove_store("koreader-early");
}

#[test]
fn an_imported_position_not_in_the_book_says_so() {
    let theme = Theme::for_dpi(150);
    let opened = |lost| Reply::Opened {
        columns: 1,
        contents_pending: false,
        generation: 1,
        metadata: Metadata::default(),
        toc: Default::default(),
        page_map: Default::default(),
        pages: 20,
        current: 0,
        part: 0,
        pdf: None,
        lost,
        flows: vec![],
        starts: vec![],
    };
    let toast_for = |saved: &BookState, lost: bool| {
        let (mut r, _commands) = test_reader("koreader-lost");
        r.offer = offer::Check::new(saved, false);
        let mut toast = None;
        r.receive(
            opened(lost),
            &mut EventCx {
                theme: &theme,
                screen: Rect::new(0, 0, 600, 800),
                now: Instant::now(),
                toast: &mut toast,
                forced: &mut vec![],
                needs_redraw: &mut false,
                swipe: &mut None,
                battery: None,
                dark: false,
                l10n: L10n::default(),
            },
        );
        toast.map(|t| t.text)
    };
    let imported = BookState {
        position: Position("/k".into()),
        koreader_seen: Some(koreader_progress("/k").seen()),
        ..Default::default()
    };
    assert_eq!(
        toast_for(&imported, true).as_deref(),
        Some("Couldn't find your KOReader position. Opened at the start.")
    );
    assert_eq!(toast_for(&imported, false), None, "found");
    let own = BookState { position: Position("/v".into()), ..imported.clone() };
    assert_eq!(toast_for(&own, true), None, "Verso's own position falls back quietly, as before");
    remove_store("koreader-lost");
}

#[test]
fn the_koreader_check_runs_on_the_io_thread_only_when_the_setting_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Book.epub");
    std::fs::write(&path, b"book bytes").unwrap();
    std::fs::create_dir(dir.path().join("Book.sdr")).unwrap();
    std::fs::write(dir.path().join("Book.sdr/metadata.epub.lua"), "return { last_xpointer = '/k' }").unwrap();
    for on in [false, true] {
        let name = format!("koreader-setting-{on}");
        let (mut r, _commands) = test_reader(&name);
        r.settings.koreader_progress = on;
        let mut book = verso_core::library::selection_tests::book(1);
        book.path = path.clone();
        r.annotations(book, &BookState::default());
        assert_eq!(r.offer.busy(), on);
        // Everything the I/O thread sends up to the annotations it loads.
        let mut replies = vec![];
        let deadline = Instant::now() + Duration::from_secs(5);
        while !replies.iter().any(|r| matches!(r, verso_core::annotations::worker::Reply::Loaded(_))) {
            assert!(Instant::now() < deadline, "the I/O thread didn't load");
            replies.extend(r.annotations.service.as_ref().unwrap().drain());
            std::thread::sleep(Duration::from_millis(2));
        }
        let checked = replies.iter().find_map(|r| match r {
            verso_core::annotations::worker::Reply::Koreader(result) => Some(result.clone()),
            _ => None,
        });
        if on {
            let (found, progress) = checked.expect("checked first").unwrap().unwrap();
            assert_eq!((found, progress.position.0.as_str()), (verso_core::koreader::OnOpen::Offer, "/k"));
            assert!(matches!(replies[0], verso_core::annotations::worker::Reply::Koreader(_)));
        } else {
            assert!(checked.is_none(), "off: the sidecar isn't looked at");
        }
        drop(r);
        remove_store(&name);
    }
}

#[test]
fn a_server_offer_shows_the_card_while_on_the_opened_page() {
    use verso_core::geom::Point;
    let theme = Theme::for_dpi(150);
    let phone = remote(Some("/s"), 0.45);
    let (mut r, commands) = opened_reader("server-card", &theme, false);
    test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
    let (request, position) = locate_sent(&commands).expect("the book thread is asked for the page");
    assert_eq!(position.0, "/s");
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
    assert_eq!(r.card_title().expect("the card is up"), "Phone: p. 10 · 45%");
    assert!(r.card_visible());
    draw_reader(&mut r, &theme);
    let (stay, _) = r.offer.card().unwrap().buttons();
    tap_at(&mut r, &theme, stay.center());
    assert!(r.offer.card().is_none());
    assert_eq!(sync_seen(&mut r), Some(verso_core::sync::Seen::of(&phone)));
    remove_store("server-card");
    // After a page turn, or a wake, the pill offers it, unrecorded.
    for (name, woke) in [("server-turned", false), ("server-woke", true)] {
        let (mut r, commands) = opened_reader(name, &theme, false);
        if woke {
            r.sync_on_wake();
        } else {
            r.cache.insert(test_page(1, 1), (0, 0));
            tap_at(&mut r, &theme, Point::new(590, 400));
        }
        test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
        assert!(r.offer.card().is_none(), "{name}");
        assert_eq!(r.sync.pulled.as_ref().map(|(remote, _)| remote), Some(&phone), "{name}");
        let (request, position) = locate_sent(&commands).expect("the pill's page is looked up");
        assert_eq!(position.0, "/s", "{name}");
        test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
        assert!(r.pill_visible(), "{name}");
        let mut text = crate::gfx::TextRenderer::new();
        assert_eq!(r.pill_label(&mut text, theme.body, 400), "Phone: p. 10 · Go there", "{name}");
        // A long name gives way to the page and what a tap does.
        let pill = r.sync.pill.as_mut().unwrap();
        pill.remote.device = "The living room tablet with a very long name".into();
        let label = r.pill_label(&mut text, theme.body, 300);
        assert!(label.starts_with("The ") && label.ends_with("…: p. 10 · Go there"), "{label}");
        assert!(text.width(&label, theme.body) <= 300.0, "{label}");
        assert_eq!(sync_seen(&mut r), None, "{name}");
        remove_store(name);
    }
}

/// A reader turned to page 2 with the phone's position on page 10 in the
/// pill, drawn.
fn reader_with_pill(
    name: &str,
    theme: &Theme,
) -> (Reader, std::sync::mpsc::Receiver<Command>, verso_core::sync::Remote) {
    let phone = remote(Some("/s"), 0.45);
    let (mut r, commands) = opened_reader(name, theme, false);
    r.cache.insert(test_page(1, 1), (0, 0));
    tap_at(&mut r, theme, verso_core::geom::Point::new(590, 400));
    test_cx(theme, |cx| r.offer_server(phone.clone(), 0, cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
    draw_reader(&mut r, theme);
    assert!(r.pill_visible());
    (r, commands, phone)
}

#[test]
fn the_pill_jumps_and_its_dismissal_records_sync_seen() {
    use verso_core::geom::Point;
    let theme = Theme::for_dpi(150);
    // A tap jumps there, with the way back.
    let (mut r, commands, _phone) = reader_with_pill("pill-go", &theme);
    let at = r.sync.rect.center();
    tap_at(&mut r, &theme, at);
    let (position, jump) = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Position { position, jump, .. } => Some((position, jump)),
            _ => None,
        })
        .expect("the pill jumps");
    assert_eq!(position.0, "/s");
    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, 9) }, cx));
    assert!(r.sync.pill.is_none() && r.back_visible());
    assert_eq!(r.back_label(), "Back to p. 2");
    remove_store("pill-go");
    // The next page turn dismisses it.
    let (mut r, _commands, phone) = reader_with_pill("pill-turn", &theme);
    r.cache.insert(test_page(1, 2), (1, 0));
    tap_at(&mut r, &theme, Point::new(590, 400));
    assert_eq!(r.shown.as_ref().unwrap().number, 2, "the page still turns");
    assert!(r.sync.pill.is_none() && r.sync.pulled.is_none());
    assert_eq!(sync_seen(&mut r), Some(verso_core::sync::Seen::of(&phone)));
    remove_store("pill-turn");
    // So does its ×, without a jump or a turn.
    let (mut r, commands, phone) = reader_with_pill("pill-close", &theme);
    commands.try_iter().for_each(drop);
    let pill = r.sync.rect;
    tap_at(&mut r, &theme, Point::new(pill.right() - theme.target / 2, pill.center().y));
    assert!(!commands.try_iter().any(|c| matches!(c, Command::Position { .. })));
    assert_eq!((r.shown.as_ref().unwrap().number, r.target), (1, 1));
    assert!(r.sync.pill.is_none() && r.sync.pulled.is_none() && r.back.is_none());
    assert_eq!(sync_seen(&mut r), Some(verso_core::sync::Seen::of(&phone)));
    remove_store("pill-close");
}

#[test]
fn with_both_sources_the_newer_one_is_offered() {
    let theme = Theme::for_dpi(150);
    let koreader = || Ok(Some((verso_core::koreader::OnOpen::Offer, koreader_progress("/k"))));
    // KOReader's, then the server's newer one: the server's card.
    let (mut r, commands) = koreader_reader("both-server-newer", &theme);
    test_cx(&theme, |cx| r.koreader_checked(koreader(), cx));
    let (stale, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.offer_server(remote(Some("/s"), 0.45), 0, cx));
    let (request, position) = locate_sent(&commands).unwrap();
    assert_eq!(position.0, "/s");
    test_cx(&theme, |cx| r.receive(Reply::Located { request: stale, found: found(5, 2500) }, cx));
    assert!(r.offer.card().is_none(), "KOReader's lookup is dropped");
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(9, 4500) }, cx));
    assert_eq!(r.card_title().unwrap(), "Phone: p. 10 · 45%");
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Stay, Some(cx)));
    assert_eq!((koreader_seen(&mut r), sync_seen(&mut r).is_some()), (None, true), "KOReader's isn't recorded");
    remove_store("both-server-newer");
    // KOReader's card, then an older one from the server: dropped.
    let (mut r, commands) = koreader_reader("both-server-older", &theme);
    test_cx(&theme, |cx| r.koreader_checked(koreader(), cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: found(5, 2500) }, cx));
    let older = verso_core::sync::Remote { timestamp: KOREADER_AT - 60, ..remote(Some("/s"), 0.45) };
    test_cx(&theme, |cx| r.offer_server(older, 0, cx));
    assert!(locate_sent(&commands).is_none());
    assert!(r.card_title().unwrap().starts_with("KOReader:"));
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Stay, Some(cx)));
    assert_eq!((koreader_seen(&mut r).is_some(), sync_seen(&mut r)), (true, None), "the server's isn't recorded");
    remove_store("both-server-older");
}

#[test]
fn a_percentage_only_remote_locates_by_progress() {
    let theme = Theme::for_dpi(150);
    let phone = remote(None, 0.62);
    let (mut r, commands) = opened_reader("server-percent", &theme, false);
    test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
    let (request, percent) = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Locate { request, position: None, percent } => Some((request, percent)),
            _ => None,
        })
        .expect("the book thread is asked for the page");
    assert_eq!(percent, Some(0.62));
    let found = Some(LocatedPage { page: 12, progress: 6200, offset: None, by_progress: true });
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found }, cx));
    assert_eq!(r.card_title().expect("the card is up"), "Phone: p. 13 · 62%");
    // Go there turns to that page, with the way back.
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Go, Some(cx)));
    assert!(commands.try_iter().all(|c| !matches!(c, Command::Position { .. })));
    assert_eq!(r.target, 12);
    assert!(r.back.is_some());
    remove_store("server-percent");
}

/// The card and the pill number their page as the bars do: by the Page
/// numbers setting, with none while the text map that generated pages need
/// is still to come, or before the publisher's first number.
#[test]
fn offers_follow_the_page_numbers_setting() {
    use verso_core::page_layout::PageNumbers;
    let theme = Theme::for_dpi(150);
    let mut text = crate::gfx::TextRenderer::new();
    for pill in [false, true] {
        let name = format!("offer-page-numbers-{pill}");
        let (mut r, commands) = opened_reader(&name, &theme, false);
        r.settings.page_numbers = Some(PageNumbers::Book);
        if pill {
            r.sync_on_wake();
        }
        test_cx(&theme, |cx| r.offer_server(remote(Some("/s"), 0.45), 0, cx));
        let (request, _) = locate_sent(&commands).unwrap();
        let found = Some(LocatedPage { offset: Some(7_200), ..found(9, 4500).unwrap() });
        test_cx(&theme, |cx| r.receive(Reply::Located { request, found }, cx));
        assert_eq!((r.card_visible(), r.pill_visible()), (!pill, pill));
        let mut shows = |r: &Reader, page: &str| {
            if pill {
                assert_eq!(r.pill_label(&mut text, theme.body, 600), format!("Phone{page} · Go there"));
            } else {
                let expected = if page.is_empty() { "Phone: 45%".into() } else { format!("Phone{page} · 45%") };
                assert_eq!(r.card_title().unwrap(), expected);
            }
        };
        shows(&r, "");
        let map = Arc::new(TextMap { length: 40_000, ..Default::default() });
        let (_, redraw) = refreshes(&theme, |cx| r.receive(Reply::TextMap { generation: 1, map }, cx));
        assert!(redraw, "the number shows once it's known");
        shows(&r, ": p. 5");
        r.settings.page_numbers = Some(PageNumbers::Screen);
        shows(&r, ": p. 10");
        r.settings.page_numbers = Some(PageNumbers::Book);
        for (first, shown) in [(8, ": p. iv"), (15, "")] {
            let entry = verso_core::document::PageMapEntry { label: "iv".into(), page: first };
            r.page_map = PageMap { entries: vec![entry] };
            shows(&r, shown);
        }
        remove_store(&name);
    }
}
