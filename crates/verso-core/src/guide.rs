//! The user guide's fixed book id. It is read as a book from outside the
//! library, and its reading state lives under this id like any book's.

/// The guide's book id. Library ids are hex hashes, so it can't clash.
pub const ID: &str = "user-guide";

/// Whether `id` is the guide's.
pub fn is(id: &str) -> bool {
    id == ID
}
