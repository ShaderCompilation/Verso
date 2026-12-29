//! Books from a Storyteller server (storyteller-platform.dev, web API v2):
//! where a downloaded one came from ([`StorytellerSource`], which every build
//! can read) and, for the apps that play audio, talking to the server:
//! `client` signs in and fetches the catalogue and covers, blocking its
//! caller's worker thread; `downloads` brings books into the library on
//! `verso-storyteller`.

#[cfg(feature = "audio")]
pub mod client;
#[cfg(feature = "audio")]
pub mod downloads;
#[cfg(feature = "audio")]
pub mod sync;
#[cfg(all(test, feature = "audio"))]
mod tests;

use serde::{Deserialize, Serialize};

/// Whether `uuid` has a UUID's form, so it can't add a path, a query or
/// anything else to an address it is put in.
pub fn is_uuid(uuid: &str) -> bool {
    uuid.len() == 36
        && uuid.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// The Storyteller book and edition a library book was downloaded from.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StorytellerSource {
    /// The server's own id, or its origin for one too old to have an id.
    pub server_id: String,
    pub book_uuid: String,
    pub edition: Edition,
}

/// The forms Storyteller keeps one book in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edition {
    /// The EPUB without narration.
    Ebook,
    /// The recording alone.
    Audiobook,
    /// The EPUB with its narration.
    Readaloud,
}

impl Edition {
    /// Its name in the server's addresses.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ebook => "ebook",
            Self::Audiobook => "audiobook",
            Self::Readaloud => "readaloud",
        }
    }
}
