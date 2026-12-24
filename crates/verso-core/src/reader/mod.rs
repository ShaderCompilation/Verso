//! Reader logic shared by every Verso app.
pub mod annotations;
mod chapter;
pub mod chrome;
pub mod contents;
pub mod hidden;
pub mod language;
pub mod offer;
mod pages;
mod presented;
pub mod reading_info;
pub mod search;
pub mod selection;
pub mod speed;
pub mod status;
pub mod sync;
mod tap;
mod text;

pub use chapter::{ChapterName, chapter, chapter_name, chapter_title, next_chapter};
pub use pages::{PageCache, Turning, shows, step_between};
pub use presented::{book_percent, main_progress, presented};
pub use tap::{BOOKMARK_CORNER_MM, TapZones, Zone, bookmark_corner, bookmark_mark, tap_zone};
pub use text::TextMap;
