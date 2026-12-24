//! What the open book's online lookups use: the Wikipedia chosen for it,
//! saved with the book through the position FIFO, and its language.

use verso_core::online::translate;
use verso_core::online::wikipedia::Edition;
use verso_core::store::position::Choice;

use super::{Phase, ReaderSession, Session};
use crate::error::MobileError;

/// The open book's languages for Wikipedia and translation.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ReaderOnlineLanguages {
    /// The Wikipedia to ask: the one chosen for this book, else its
    /// language's, else the English one.
    pub wikipedia: String,
    /// The Wikipedia in the book's language, if there is one.
    pub book_wikipedia: Option<String>,
    /// The book's language, if it can be translated.
    pub written: Option<String>,
}

impl Session {
    fn online_languages(&mut self) -> Option<ReaderOnlineLanguages> {
        if self.phase != Phase::Open {
            return None;
        }
        let language = self.language.resolve();
        Some(ReaderOnlineLanguages {
            wikipedia: Edition::for_book(self.wikipedia_language.as_deref(), &language).code().into(),
            book_wikipedia: Edition::for_language(&language).map(|e| e.code().into()),
            written: translate::language(&language).map(Into::into),
        })
    }

    fn set_wikipedia_language(&mut self, code: &str) -> bool {
        let Some(code) = Edition::for_language(code).map(|e| e.code().to_owned()) else { return false };
        if self.phase != Phase::Open || self.wikipedia_language.as_ref() == Some(&code) {
            return false;
        }
        self.wikipedia_language = Some(code.clone());
        if let Some(writer) = &self.writer {
            writer.save_choice_queued(Choice::WikipediaLanguage(code));
        }
        true
    }
}

#[uniffi::export]
impl ReaderSession {
    /// None before the book is open.
    pub fn online_languages(&self) -> Result<Option<ReaderOnlineLanguages>, MobileError> {
        self.with("ReaderSession::online_languages", Session::online_languages)
    }

    /// Chooses the Wikipedia for this book and saves it. True when it changed.
    pub fn set_wikipedia_language(&self, code: String) -> Result<bool, MobileError> {
        self.with("ReaderSession::set_wikipedia_language", |s| s.set_wikipedia_language(&code))
    }
}
