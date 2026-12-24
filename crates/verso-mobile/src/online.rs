//! The phone's online lookups: Wikipedia and translation over the core's
//! service. Nothing is sent without one of the calls below, and each one is
//! checked against the core's limits first.
//!
//! Each tool has its own core [`Worker`], whose latest-reply mailbox drops the
//! answer to a replaced or cancelled request before `drain` can see it. The
//! DeepL key is read from the saved secrets here and never leaves Rust. While
//! they can't be read, a text for DeepL waits for another try on a thread of
//! its own (the Keystore may block) and isn't sent to Google instead.
//!
//! Children: `types` (flat records and enums), `shorten`.

mod shorten;
#[cfg(test)]
mod tests;
mod types;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use verso_core::lock::MutexExt;
use verso_core::online::translate::{self, Provider, deepl_fallback, same_language};
use verso_core::online::wikipedia::Edition;
use verso_core::online::{Answer, Error, Request, Service, Worker};

use crate::bridge::{self, Waker};
use crate::credentials::SecretStore;
use crate::error::MobileError;

pub use types::{
    OnlineError, OnlineLanguage, OnlineTool, OnlineTranslation, TranslationFallback, TranslationProvider,
    TranslationResult, WikiArticle, WikiBlock, WikiHit, WikipediaResult, translation_languages, wikipedia_editions,
};

/// The most text taken from the UI, far above any tool's limit.
const MAX_INPUT_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum OnlineEvent {
    Wikipedia { request_id: u64, result: WikipediaResult },
    Translation { request_id: u64, result: TranslationResult },
}

/// A tool's newest request.
struct Slot<T> {
    request_id: u64,
    /// The core worker's ID, when it was sent.
    core_id: Option<u64>,
    /// The answer to a request refused before sending.
    refused: Option<T>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self { request_id: 0, core_id: None, refused: None }
    }
}

/// What the translation on its way was asked with.
#[derive(Default)]
struct Asked {
    source: Option<String>,
    target: String,
    fallback: Option<TranslationFallback>,
}

/// A checked text to translate.
struct Text {
    text: String,
    source: Option<String>,
    target: String,
}

impl Text {
    fn request(self, provider: Provider, api_key: Option<String>) -> (Request, Asked) {
        let Self { text, source, target } = self;
        let fallback = (provider == Provider::DeepL)
            .then(|| deepl_fallback(api_key.as_deref(), source.as_deref(), &target))
            .flatten()
            .map(TranslationFallback::from);
        let asked = Asked { source: source.clone(), target: target.clone(), fallback };
        (Request::Translate { text, source, target, provider, api_key }, asked)
    }
}

/// Counts for the whole process, so an answer to a request of an object that
/// a panic closed can't be taken for one of the object after it.
fn next_request() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

#[derive(Default)]
struct State {
    wikipedia: Slot<WikipediaResult>,
    translation: Slot<TranslationResult>,
    asked: Asked,
    /// The newest request for DeepL that waits for the key; Some exactly while
    /// a thread reads it. By then the request may have been replaced.
    waiting: Option<(u64, Text)>,
}

/// The online lookups of one [`App`](crate::App).
#[derive(uniffi::Object)]
pub struct Online {
    this: Weak<Self>,
    waker: Arc<dyn Waker>,
    secrets: Arc<OnceLock<Arc<SecretStore>>>,
    wikipedia: Worker,
    translation: Worker,
    state: Mutex<State>,
    closed: AtomicBool,
}

/// Why `text` can't be sent to `tool`.
fn refusal(tool: OnlineTool, text: &str) -> Option<OnlineError> {
    let length = text.chars().count();
    match () {
        _ if text.is_empty() => Some(OnlineError::Empty),
        _ if length > tool.limit() => {
            Some(OnlineError::TooLong { length: u32::try_from(length).unwrap_or(u32::MAX), limit: tool.limit() as u32 })
        }
        _ => None,
    }
}

fn check_size(text: &str) -> Result<(), MobileError> {
    if text.len() > MAX_INPUT_BYTES {
        return Err(MobileError::InvalidInput { message: "the text is too large".into() });
    }
    Ok(())
}

impl Online {
    pub(crate) fn open(
        service: Arc<Service>,
        secrets: Arc<OnceLock<Arc<SecretStore>>>,
        waker: Arc<dyn Waker>,
    ) -> Arc<Self> {
        let core_waker = bridge::core_waker(waker.clone());
        Arc::new_cyclic(|this| Self {
            this: this.clone(),
            secrets,
            wikipedia: Worker::new(service.clone(), core_waker.clone()),
            translation: Worker::new(service, core_waker),
            waker,
            state: Mutex::default(),
            closed: AtomicBool::new(false),
        })
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn guarded<T>(&self, what: &str, f: impl FnOnce() -> Result<T, MobileError>) -> Result<T, MobileError> {
        if self.is_closed() {
            return Err(MobileError::Closed);
        }
        let result = bridge::call(what, f);
        if matches!(result, Err(MobileError::Panicked { .. })) {
            self.closed.store(true, Ordering::SeqCst);
        }
        result
    }

    /// Replaces the Wikipedia request with `request`, or with why it isn't sent.
    fn ask_wikipedia(&self, request: Result<Request, OnlineError>) -> u64 {
        let mut state = self.state.lock_unpoisoned();
        let request_id = next_request();
        let (core_id, refused) = match request {
            Ok(request) => (Some(self.wikipedia.request(request)), None),
            Err(error) => {
                self.wikipedia.cancel();
                (None, Some(WikipediaResult::Failed { error, retryable: false }))
            }
        };
        let wake = refused.is_some();
        state.wikipedia = Slot { request_id, core_id, refused };
        drop(state);
        if wake {
            self.waker.wake();
        }
        request_id
    }

    /// The same for translation.
    fn ask_translation(&self, request: Result<(Request, Asked), OnlineError>) -> u64 {
        let request_id = next_request();
        self.set_translation(self.state.lock_unpoisoned(), request_id, request);
        request_id
    }

    fn set_translation(
        &self,
        mut state: MutexGuard<'_, State>,
        request_id: u64,
        request: Result<(Request, Asked), OnlineError>,
    ) {
        let (core_id, refused) = match request {
            Ok((request, asked)) => {
                state.asked = asked;
                (Some(self.translation.request(request)), None)
            }
            Err(error) => {
                self.translation.cancel();
                let retryable = error == OnlineError::KeyUnreadable;
                (None, Some(TranslationResult::Failed { error, retryable }))
            }
        };
        let wake = refused.is_some();
        state.translation = Slot { request_id, core_id, refused };
        drop(state);
        if wake {
            self.waker.wake();
        }
    }

    /// The saved DeepL key; the outer None while it can't be read.
    fn deepl_key(&self) -> Option<Option<String>> {
        self.secrets.get().and_then(|secrets| secrets.deepl_key())
    }

    /// Keeps `text` until a thread has tried to read the key again. One thread
    /// at a time: a newer request takes the older one's place.
    fn wait_for_key(&self, text: Text) -> u64 {
        let request_id = next_request();
        let mut state = self.state.lock_unpoisoned();
        self.translation.cancel();
        state.translation = Slot { request_id, core_id: None, refused: None };
        let reading = state.waiting.replace((request_id, text)).is_some();
        drop(state);
        if !reading {
            let (this, secrets) = (self.this.clone(), self.secrets.clone());
            let spawned = std::thread::Builder::new().name("verso-mobile-deepl-key".into()).spawn(move || {
                let _ = bridge::call("reading the DeepL key", || {
                    if let Some(secrets) = secrets.get() {
                        secrets.load_and_tell();
                    }
                    Ok(())
                });
                if let Some(online) = this.upgrade() {
                    online.key_was_read();
                }
            });
            if let Err(e) = spawned {
                log::error!("starting the DeepL key thread: {e}");
                self.key_was_read();
            }
        }
        request_id
    }

    /// Sends the text that waited for the key, or says it can't be read.
    fn key_was_read(&self) {
        let mut state = self.state.lock_unpoisoned();
        let Some((request_id, text)) = state.waiting.take() else { return };
        if state.translation.request_id != request_id {
            return;
        }
        let key = self.deepl_key().ok_or(OnlineError::KeyUnreadable);
        self.set_translation(state, request_id, key.map(|key| text.request(Provider::DeepL, key)));
    }
}

fn edition(code: &str) -> Result<Edition, OnlineError> {
    Edition::for_language(code).ok_or_else(|| OnlineError::UnsupportedLanguage { language: code.into() })
}

#[uniffi::export]
impl Online {
    /// Searches the Wikipedia in `edition` for `query`; the answer arrives in
    /// `drain` with the returned id. A query over the limit is refused, never
    /// cut.
    pub fn wikipedia(&self, query: String, edition: String) -> Result<u64, MobileError> {
        self.guarded("Online::wikipedia", || {
            check_size(&query)?;
            let query = query.trim();
            let request = match refusal(OnlineTool::Wikipedia, query) {
                Some(error) => Err(error),
                None => self::edition(&edition).map(|edition| Request::Wikipedia { edition, query: query.into() }),
            };
            Ok(self.ask_wikipedia(request))
        })
    }

    /// Opens another article, by a hit's title. Replaces a search.
    pub fn article(&self, title: String, edition: String) -> Result<u64, MobileError> {
        self.guarded("Online::article", || {
            check_size(&title)?;
            let request = match refusal(OnlineTool::Wikipedia, &title) {
                Some(error) => Err(error),
                None => self::edition(&edition).map(|edition| Request::Article { edition, title }),
            };
            Ok(self.ask_wikipedia(request))
        })
    }

    /// Translates `text` into `target`, from `source` or else whatever language
    /// it turns out to be in. DeepL needs a saved key and both languages;
    /// Google answers otherwise, and the result says why. While the key can't
    /// be read nothing is sent, and the answer is `KeyUnreadable`.
    pub fn translate(
        &self,
        text: String,
        source: Option<String>,
        target: String,
        provider: TranslationProvider,
    ) -> Result<u64, MobileError> {
        self.guarded("Online::translate", || {
            check_size(&text)?;
            let text = text.trim();
            let source = source.filter(|s| !s.is_empty());
            let refused = refusal(OnlineTool::Translation, text)
                .or_else(|| translate::check(text, source.as_deref(), &target).err().map(OnlineError::from));
            if let Some(error) = refused {
                return Ok(self.ask_translation(Err(error)));
            }
            let text = Text { text: text.into(), source, target };
            let api_key = match provider {
                TranslationProvider::Google => None,
                TranslationProvider::DeepL => match self.deepl_key() {
                    Some(key) => key,
                    None => return Ok(self.wait_for_key(text)),
                },
            };
            Ok(self.ask_translation(Ok(text.request(provider.into(), api_key))))
        })
    }

    /// Forgets the tool's request: its answer never arrives.
    pub fn cancel(&self, tool: OnlineTool) -> Result<(), MobileError> {
        self.guarded("Online::cancel", || {
            let mut state = self.state.lock_unpoisoned();
            match tool {
                OnlineTool::Wikipedia => {
                    self.wikipedia.cancel();
                    state.wikipedia = Slot::default();
                }
                OnlineTool::Translation => {
                    self.translation.cancel();
                    state.translation = Slot::default();
                }
            }
            Ok(())
        })
    }

    /// `text` cut to what `tool` takes, for the reader to choose: the first
    /// sentence if it fits, else up to a word boundary.
    pub fn shorten(&self, text: String, tool: OnlineTool) -> Result<String, MobileError> {
        self.guarded("Online::shorten", || {
            check_size(&text)?;
            Ok(shorten::shorten(&text, tool.limit()).into())
        })
    }

    /// Takes the answers that are ready.
    pub fn drain(&self) -> Result<Vec<OnlineEvent>, MobileError> {
        self.guarded("Online::drain", || {
            let mut events = Vec::new();
            let mut state = self.state.lock_unpoisoned();
            let slot = &mut state.wikipedia;
            let mut result = slot.refused.take();
            if let Some(reply) = self.wikipedia.receive().filter(|reply| slot.core_id == Some(reply.id)) {
                result = Some(match reply.result {
                    Ok(Answer::Found(found)) => found.into(),
                    Ok(Answer::Article(article)) => {
                        WikipediaResult::Article { article: article.into(), others: Vec::new() }
                    }
                    Ok(Answer::Translation(_)) => failed_wikipedia(Error::Unreadable),
                    Err(error) => failed_wikipedia(error),
                });
            }
            if let Some(result) = result {
                events.push(OnlineEvent::Wikipedia { request_id: slot.request_id, result });
            }
            let State { translation: slot, asked, .. } = &mut *state;
            let mut result = slot.refused.take();
            if let Some(reply) = self.translation.receive().filter(|reply| slot.core_id == Some(reply.id)) {
                result = Some(match reply.result {
                    Ok(Answer::Translation(translation)) => TranslationResult::Done {
                        translation: OnlineTranslation {
                            already_in_target: asked.source.is_none()
                                && translation.detected.as_deref().is_some_and(|d| same_language(d, &asked.target)),
                            fallback: asked.fallback.clone().filter(|_| translation.provider == Provider::Google),
                            text: translation.text,
                            detected: translation.detected,
                            provider: translation.provider.into(),
                        },
                    },
                    Ok(_) => failed_translation(Error::Unreadable),
                    Err(error) => failed_translation(error),
                });
            }
            if let Some(result) = result {
                events.push(OnlineEvent::Translation { request_id: slot.request_id, result });
            }
            Ok(events)
        })
    }
}

fn failed_wikipedia(error: Error) -> WikipediaResult {
    WikipediaResult::Failed { retryable: error.retryable(), error: error.into() }
}

fn failed_translation(error: Error) -> TranslationResult {
    TranslationResult::Failed { retryable: error.retryable(), error: error.into() }
}
