//! The flat records and enums of online lookups, and how core's answers and
//! errors become them.

use verso_core::dictionary::languages::language_name;
use verso_core::net::FetchError;
use verso_core::online::translate::{self, Fallback, Provider};
use verso_core::online::wikipedia::{Article, Block, Edition, Found, Hit};
use verso_core::online::{Error, QUERY_LIMIT};

/// The two tools. A new request replaces the older one of the same tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum OnlineTool {
    Wikipedia,
    Translation,
}

impl OnlineTool {
    /// The most Unicode scalars the tool sends at once.
    pub(super) fn limit(self) -> usize {
        match self {
            OnlineTool::Wikipedia => QUERY_LIMIT,
            OnlineTool::Translation => translate::TEXT_LIMIT,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum TranslationProvider {
    #[default]
    Google,
    DeepL,
}

impl From<TranslationProvider> for Provider {
    fn from(provider: TranslationProvider) -> Self {
        match provider {
            TranslationProvider::Google => Provider::Google,
            TranslationProvider::DeepL => Provider::DeepL,
        }
    }
}

impl From<Provider> for TranslationProvider {
    fn from(provider: Provider) -> Self {
        match provider {
            Provider::Google => TranslationProvider::Google,
            Provider::DeepL => TranslationProvider::DeepL,
        }
    }
}

/// A language for a picker, with its English name.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct OnlineLanguage {
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum WikiBlock {
    /// Level 2 is a section, 3 a subsection and so on.
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct WikiArticle {
    /// The Wikipedia's language code.
    pub edition: String,
    pub title: String,
    pub redirected_from: Option<String>,
    /// The canonical address with its letters readable.
    pub url: String,
    /// A list of the title's meanings rather than an article.
    pub disambiguation: bool,
    pub blocks: Vec<WikiBlock>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct WikiHit {
    pub title: String,
    /// The redirect that matched.
    pub redirect: Option<String>,
    pub snippet: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum WikipediaResult {
    /// The best match, or the article asked for by title (no `others`).
    Article {
        article: WikiArticle,
        others: Vec<WikiHit>,
    },
    /// No clear best match; `suggestion` is another spelling to search for.
    Matches {
        hits: Vec<WikiHit>,
        suggestion: Option<String>,
    },
    NoResult {
        suggestion: Option<String>,
    },
    Failed {
        error: OnlineError,
        retryable: bool,
    },
}

/// Why Google answered although DeepL was asked for.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum TranslationFallback {
    NoKey,
    /// DeepL can't translate into this language.
    Into {
        language: String,
    },
    /// DeepL can't translate from this language.
    From {
        language: String,
    },
}

impl std::convert::From<Fallback<'_>> for TranslationFallback {
    fn from(fallback: Fallback<'_>) -> Self {
        match fallback {
            Fallback::NoKey => Self::NoKey,
            Fallback::Into(language) => Self::Into { language: language.into() },
            Fallback::From(language) => Self::From { language: language.into() },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct OnlineTranslation {
    pub text: String,
    /// The language the service found the text to be in.
    pub detected: Option<String>,
    /// The source was detected and is the target, so another one is needed.
    pub already_in_target: bool,
    /// The service that answered.
    pub provider: TranslationProvider,
    pub fallback: Option<TranslationFallback>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum TranslationResult {
    Done { translation: OnlineTranslation },
    Failed { error: OnlineError, retryable: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum OnlineError {
    Offline,
    /// On a network that isn't usable yet.
    Connecting,
    Timeout,
    /// The server's name didn't resolve, or nothing answered.
    Unreachable,
    /// The secure connection failed: the phone's clock may be wrong.
    Tls,
    ServerStatus {
        code: u16,
    },
    ServerRefused {
        code: String,
    },
    TooLarge,
    Unreadable,
    NoArticle,
    /// Refused before sending; counted in Unicode scalars.
    TooLong {
        length: u32,
        limit: u32,
    },
    SameLanguage,
    UnsupportedLanguage {
        language: String,
    },
    KeyRejected,
    /// The saved DeepL key couldn't be read for now, so nothing was sent.
    KeyUnreadable,
    QuotaExceeded,
    /// Nothing to send.
    Empty,
}

impl std::convert::From<Error> for OnlineError {
    fn from(error: Error) -> Self {
        match error {
            // The phone gives no network holds, so there is nothing to wait out.
            Error::WifiOff | Error::NoConnection => Self::Offline,
            Error::Connecting => Self::Connecting,
            Error::Fetch(FetchError::Timeout) => Self::Timeout,
            Error::Fetch(FetchError::Unreachable(_)) => Self::Unreachable,
            Error::Fetch(FetchError::Tls(_)) => Self::Tls,
            Error::Fetch(FetchError::Status(code)) => Self::ServerStatus { code },
            Error::Fetch(FetchError::TooLarge(_)) => Self::TooLarge,
            Error::Fetch(FetchError::Insecure(_) | FetchError::Other(_)) | Error::Unreadable | Error::Obsolete => {
                Self::Unreadable
            }
            Error::Refused(code) => Self::ServerRefused { code },
            Error::NoArticle => Self::NoArticle,
            // The bridge refuses both first, with the length.
            Error::QueryTooLong => Self::TooLong { length: 0, limit: QUERY_LIMIT as u32 },
            Error::TextTooLong => Self::TooLong { length: 0, limit: translate::TEXT_LIMIT as u32 },
            Error::SameLanguage => Self::SameLanguage,
            Error::Language(language) => Self::UnsupportedLanguage { language },
            Error::Unauthorized => Self::KeyRejected,
            Error::QuotaExceeded => Self::QuotaExceeded,
        }
    }
}

impl std::convert::From<Article> for WikiArticle {
    fn from(article: Article) -> Self {
        let url = article.readable_url();
        let blocks = article.blocks.into_iter().map(|block| match block {
            Block::Heading { level, text } => WikiBlock::Heading { level, text },
            Block::Paragraph(text) => WikiBlock::Paragraph { text },
        });
        Self {
            edition: article.edition.code().into(),
            title: article.title,
            redirected_from: article.redirected_from,
            url,
            disambiguation: article.disambiguation,
            blocks: blocks.collect(),
        }
    }
}

fn hits(hits: Vec<Hit>) -> Vec<WikiHit> {
    hits.into_iter().map(|h| WikiHit { title: h.title, redirect: h.redirect, snippet: h.snippet }).collect()
}

impl std::convert::From<Found> for WikipediaResult {
    fn from(found: Found) -> Self {
        match found {
            Found::Article { article, others } => Self::Article { article: article.into(), others: hits(others) },
            Found::Hits(found, suggestion) if found.is_empty() => Self::NoResult { suggestion },
            Found::Hits(found, suggestion) => Self::Matches { hits: hits(found), suggestion },
        }
    }
}

/// The Wikipedias that can be asked, by name.
#[uniffi::export]
pub fn wikipedia_editions() -> Vec<OnlineLanguage> {
    Edition::all().into_iter().map(|e| OnlineLanguage { code: e.code().into(), name: e.name().into() }).collect()
}

/// The languages that can be translated, by name.
#[uniffi::export]
pub fn translation_languages() -> Vec<OnlineLanguage> {
    let mut all: Vec<_> = translate::languages()
        .map(|code| OnlineLanguage { code: code.into(), name: language_name(code).into() })
        .collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}
