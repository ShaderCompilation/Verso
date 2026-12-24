//! The return history's rules, without the engine: pages are numbers of one
//! layout unless a test relayouts.

use verso_core::document::Position;

use super::history::{History, LIMIT, Leave, Place, Spot};

fn place(page: usize) -> Place {
    Place::new(Position(format!("/p{page}")), Some(page as u64 * 100), 1, page)
}

fn spot(position: &Position, generation: u64, page: usize, offset: Option<u64>, end: Option<u64>) -> Spot<'_> {
    Spot { generation, page, position, offset, end }
}

/// Presents page `page` of layout 1.
fn reach(history: &mut History, page: usize) -> bool {
    let position = Position(format!("/p{page}"));
    history.reached(&spot(&position, 1, page, Some(page as u64 * 100), Some(page as u64 * 100 + 100)))
}

fn pages(history: &mut History) -> Vec<usize> {
    let mut pages = Vec::new();
    while let Some(place) = history.pop() {
        pages.push(place.page);
    }
    pages
}

#[test]
fn jumps_nest_seeks_group_until_a_turn_and_a_search_counts_once() {
    let mut history = History::default();
    assert!(history.remember(place(2), Leave::Seek));
    assert!(!history.remember(place(7), Leave::Seek), "a seek straight after a seek");
    history.turned();
    assert!(history.remember(place(8), Leave::Seek), "a turn ends the group");
    history.pop();
    assert!(history.remember(place(8), Leave::Seek), "so does returning, though the place before is a seek");
    assert!(history.remember(place(20), Leave::Jump));
    assert!(history.remember(place(30), Leave::Jump), "links push separately");
    assert!(history.remember(place(40), Leave::Search(5)));
    assert!(!history.remember(place(41), Leave::Search(5)), "later hits of the same search");
    assert!(history.remember(place(50), Leave::Search(6)), "a new search");
    assert!(!history.remember(place(50), Leave::Jump), "the same page twice");
    assert_eq!(history.turns(), 0);
    assert_eq!(pages(&mut history), [50, 40, 30, 20, 8, 2]);
}

#[test]
fn reaching_a_place_drops_it_and_later_ones_and_the_start_drops_all() {
    let mut history = History::default();
    for page in [2, 5, 9] {
        assert!(history.remember(place(page), Leave::Jump));
    }
    assert!(!reach(&mut history, 6));
    assert!(reach(&mut history, 5));
    assert_eq!(history.last().map(|p| p.page), Some(2));
    assert!(reach(&mut history, 2), "turning back to where it started");
    assert!(history.is_empty());

    // A search trip keeps its place, even for a hit on that page, until a turn.
    assert!(history.remember(place(3), Leave::Search(1)));
    assert!(!reach(&mut history, 3));
    history.turned();
    assert!(reach(&mut history, 3));
}

#[test]
fn the_oldest_place_goes_past_the_limit() {
    let mut history = History::default();
    for page in 0..LIMIT + 5 {
        history.remember(place(page), Leave::Jump);
    }
    assert_eq!(history.len(), LIMIT);
    assert_eq!(pages(&mut history).last(), Some(&5));
}

#[test]
fn after_a_relayout_places_match_by_position_or_text_offset() {
    let mut history = History::default();
    history.remember(place(4), Leave::Jump);
    history.remember(place(9), Leave::Jump);
    let other = Position("/elsewhere".into());
    // Layout 2 renumbers pages: page 9 no longer means the old page 9.
    assert!(!history.reached(&spot(&other, 2, 9, Some(410), Some(470))));
    assert!(!history.reached(&spot(&other, 2, 3, Some(880), None)), "no end offset, no match");
    assert!(history.reached(&spot(&other, 2, 3, Some(880), Some(960))), "page 9's text falls on new page 3");
    assert_eq!(history.len(), 1);
    assert!(history.reached(&spot(&Position("/p4".into()), 2, 1, None, None)), "same position");
    assert!(history.is_empty());
}

#[test]
fn a_located_place_is_recognized_by_its_page_in_the_new_layout() {
    let mut history = History::default();
    history.remember(place(9), Leave::Jump);
    history.located(&Position("/p9".into()), 2, 4);
    assert_eq!(history.last().map(|p| (p.generation, p.page)), Some((2, 4)));
    assert!(history.reached(&spot(&Position("/other".into()), 2, 4, None, None)));
}
