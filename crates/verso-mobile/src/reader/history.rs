//! Return history: the places this reading session jumped away from, newest
//! last, up to `LIMIT`. It lives as long as the session (so it survives the
//! activity's recreation and relayouts, as text positions) and ends with it:
//! leaving the book forgets it, and nothing of it is saved.
//!
//! - **Pushes.** Links, opened references, saved passages and sync moves
//!   each add their departure. Consecutive manual seeks (Contents, the
//!   slider, Go to page) add one until a page is turned, and so does one
//!   search however many of its hits are opened. Popups and turns add none.
//! - **Reaching.** A page presented on a remembered place drops it and every
//!   later place, except while a search trip is under way (its hits may sit
//!   on the page it left). A turn ends the trip.
//! - **Reflow.** A place keeps its page number for the layout it was taken
//!   in; in a later layout it is recognized by its position, or by its text
//!   offset falling inside a page whose next page's offset is known. The
//!   newest place's page is then asked of the engine (`located`), so the
//!   Return button can name it again.

use verso_core::document::Position;

/// The most places kept; the oldest goes first.
pub(super) const LIMIT: usize = 50;

/// Where the reader was when it jumped away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) position: Position,
    /// Characters of text before the page, when known.
    pub(super) offset: Option<u64>,
    /// The layout the page number belongs to.
    pub(super) generation: u64,
    pub(super) page: usize,
    /// Left by a manual seek, so a seek right after it adds nothing.
    seek: bool,
}

impl Place {
    pub(super) fn new(position: Position, offset: Option<u64>, generation: u64, page: usize) -> Self {
        Self { position, offset, generation, page, seek: false }
    }

    /// Whether `spot` shows this place.
    fn on(&self, spot: &Spot<'_>) -> bool {
        if self.generation == spot.generation {
            return self.page == spot.page;
        }
        if self.position == *spot.position {
            return true;
        }
        match (self.offset, spot.offset, spot.end) {
            (Some(at), Some(start), Some(end)) => start <= at && at < end,
            _ => false,
        }
    }
}

/// A page on the screen, as places are matched against it.
pub(super) struct Spot<'a> {
    pub(super) generation: u64,
    pub(super) page: usize,
    pub(super) position: &'a Position,
    pub(super) offset: Option<u64>,
    /// The next page's offset (`u64::MAX` on the last page), when known.
    pub(super) end: Option<u64>,
}

/// How the reader leaves a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Leave {
    /// Contents, the slider, Go to page: grouped until a turn.
    Seek,
    /// Opening a hit of search `id`: one place for the whole search.
    Search(u64),
    /// A link, an opened reference, a saved passage or a sync move.
    Jump,
}

#[derive(Debug, Default)]
pub(super) struct History {
    places: Vec<Place>,
    /// Pages turned since the last push or return.
    turns: u32,
    /// The search whose trip has its place already.
    search: Option<u64>,
    /// A seek group is open: no turn, return, other jump or reached place
    /// since the last seek.
    seeking: bool,
}

impl History {
    /// Remembers `here` as the way back from leaving it `how`. False when
    /// the history is unchanged.
    pub(super) fn remember(&mut self, mut here: Place, how: Leave) -> bool {
        let grouped = match how {
            Leave::Search(id) => {
                self.seeking = false;
                self.search.replace(id) == Some(id)
            }
            Leave::Seek => {
                self.search = None;
                std::mem::replace(&mut self.seeking, true) && self.places.last().is_some_and(|last| last.seek)
            }
            Leave::Jump => {
                self.search = None;
                self.seeking = false;
                false
            }
        };
        if grouped {
            return false;
        }
        self.turns = 0;
        // A second departure before the first jump landed leaves the same page.
        if self.places.last().is_some_and(|last| {
            (last.generation == here.generation && last.page == here.page) || last.position == here.position
        }) {
            return false;
        }
        here.seek = how == Leave::Seek;
        self.places.push(here);
        if self.places.len() > LIMIT {
            self.places.remove(0);
        }
        true
    }

    /// A page was turned: ends a seek group and a search trip.
    pub(super) fn turned(&mut self) {
        self.turns = self.turns.saturating_add(1);
        self.search = None;
        self.seeking = false;
    }

    /// The search trip is over (its matches were cleared).
    pub(super) fn end_search(&mut self) {
        self.search = None;
    }

    /// `spot` reached the screen: drops the first place it shows and every
    /// later one. True when something was dropped.
    pub(super) fn reached(&mut self, spot: &Spot<'_>) -> bool {
        if self.search.is_some() {
            return false;
        }
        match self.places.iter().position(|place| place.on(spot)) {
            Some(index) => {
                self.places.truncate(index);
                self.seeking = false;
                true
            }
            None => false,
        }
    }

    /// Takes the newest place, to return to it.
    pub(super) fn pop(&mut self) -> Option<Place> {
        self.turns = 0;
        self.search = None;
        self.seeking = false;
        self.places.pop()
    }

    /// Forgets every place. False when there was none.
    pub(super) fn clear(&mut self) -> bool {
        !std::mem::take(self).places.is_empty()
    }

    /// The engine found `position` on `page` of layout `generation`.
    pub(super) fn located(&mut self, position: &Position, generation: u64, page: usize) {
        for place in self.places.iter_mut().filter(|place| place.position == *position) {
            place.generation = generation;
            place.page = page;
        }
    }

    pub(super) fn last(&self) -> Option<&Place> {
        self.places.last()
    }

    pub(super) fn len(&self) -> usize {
        self.places.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    pub(super) fn turns(&self) -> u32 {
        self.turns
    }
}
