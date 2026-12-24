//! Host tests for the online lookups against a local server: the limits,
//! offline and retry, replaced and cancelled requests, and DeepL's fallback.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;
use verso_core::net::test_server::{Gate, Reply as Serve, Request as Served, Server};
use verso_core::network::Link;

use super::*;
use crate::credentials::tests::{FakeCipher, next_event};
use crate::credentials::{Credentials, CredentialsEvent, DeepLTier};
use crate::library::tests::{TestWaker, test_app};
use crate::settings::SavedSettings;

struct Bench {
    server: Server,
    service: Arc<Service>,
    online: Arc<Online>,
    secrets: Arc<OnceLock<Arc<SecretStore>>>,
    /// 0 off, 1 connecting, 2 connected.
    link: Arc<AtomicU8>,
}

fn bench(handler: impl Fn(&Served) -> Serve + Send + Sync + 'static) -> Bench {
    let server = Server::answering(handler);
    let link = Arc::new(AtomicU8::new(2));
    let state = link.clone();
    let read = move || {
        Ok(match state.load(Ordering::Relaxed) {
            0 => Link::Off,
            1 => Link::Connecting,
            _ => Link::Connected,
        })
    };
    let service = Service::for_test(&server.base, Duration::from_secs(5), Box::new(read));
    let secrets = Arc::new(OnceLock::new());
    let online = Online::open(service.clone(), secrets.clone(), TestWaker::new());
    Bench { server, service, online, secrets, link }
}

/// Searches and translations that find something.
fn answers(request: &Served) -> Serve {
    let reply = if request.path.starts_with("/translate") {
        json!([[["Fuchs", "fox"]], null, "en"])
    } else if request.path.starts_with("/deepl") {
        json!({"translations": [{"detected_source_language": "EN", "text": "Fuchs"}]})
    } else {
        let title = request.param("srsearch").unwrap_or_default();
        // No clear best match, so nothing further is asked.
        json!({"query": {"search": [{"title": format!("About {title}"), "snippet": ""},
            {"title": format!("More about {title}"), "snippet": ""}]}})
    };
    Serve::Ok(reply.to_string().into_bytes())
}

impl Bench {
    /// Waits for every request to end, then takes what arrived.
    fn drain(&self) -> Vec<OnlineEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.service.threads() > 0 || self.online.state.lock_unpoisoned().waiting.is_some() {
            assert!(Instant::now() < deadline, "requests still running");
            std::thread::sleep(Duration::from_millis(2));
        }
        self.online.drain().unwrap()
    }

    fn translate(&self, text: &str, source: Option<&str>, target: &str, provider: TranslationProvider) -> u64 {
        self.online.translate(text.into(), source.map(Into::into), target.into(), provider).unwrap()
    }

    fn translation(&self) -> TranslationResult {
        match self.drain().pop() {
            Some(OnlineEvent::Translation { result, .. }) => result,
            other => panic!("{other:?}"),
        }
    }

    fn article(&self) -> WikipediaResult {
        match self.drain().pop() {
            Some(OnlineEvent::Wikipedia { result, .. }) => result,
            other => panic!("{other:?}"),
        }
    }

    fn sent(&self) -> usize {
        self.server.paths().len()
    }
}

#[test]
fn text_over_a_tools_limit_is_refused_unsent_with_its_length() {
    let b = bench(answers);
    let too_long = |length, limit| OnlineError::TooLong { length, limit };
    let refused = |error| WikipediaResult::Failed { error, retryable: false };

    b.online.wikipedia("ж".repeat(301), "en".into()).unwrap();
    assert_eq!(b.article(), refused(too_long(301, 300)));
    b.online.article("漢".repeat(301), "ja".into()).unwrap();
    assert_eq!(b.article(), refused(too_long(301, 300)));
    b.translate(&"𝄞".repeat(4001), None, "de", TranslationProvider::Google);
    assert_eq!(b.translation(), TranslationResult::Failed { error: too_long(4001, 4000), retryable: false });
    assert_eq!(b.sent(), 0);

    // At the limit, spaces around it aside, everything is sent.
    b.online.wikipedia(format!(" {} ", "ж".repeat(300)), "en".into()).unwrap();
    assert!(matches!(b.article(), WikipediaResult::Matches { .. }));
    b.translate(&"𝄞".repeat(4000), None, "de", TranslationProvider::Google);
    assert!(matches!(b.translation(), TranslationResult::Done { .. }));
    assert_eq!(b.sent(), 2);
}

#[test]
fn shortening_keeps_the_first_sentence_or_whole_words() {
    for (text, limit, expected) in [
        ("short", 10, "short"),
        ("It rose. Then it set again.", 20, "It rose."),
        ("Mr. Fox ran off. He hid.", 20, "Mr. Fox ran off."),
        ("他走了。然后又回来了。", 8, "他走了。"),
        ("وصلنا إلى الميناء؟ ثم عدنا.", 20, "وصلنا إلى الميناء؟"),
        ("one two three four", 9, "one two"),
        ("one two three", 7, "one two"),
        // No spaces: at a character, never inside one.
        ("ภาษาไทยที่นี่", 9, "ภาษาไทย"),
        ("漢字漢字漢字", 4, "漢字漢字"),
        ("e\u{301}e\u{301}e\u{301}", 3, "e\u{301}"),
        // One long word doesn't leave only what is before it.
        ("no aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 20, "no aaaaaaaaaaaaaaaaa"),
    ] {
        let short = shorten::shorten(text, limit);
        assert!(short.chars().count() <= limit, "{short:?}");
        assert_eq!(short, expected, "{text:?} to {limit}");
    }
}

#[test]
fn an_offline_request_fails_as_retryable_and_works_on_retry() {
    let b = bench(answers);
    for (link, error) in [(0, OnlineError::Offline), (1, OnlineError::Connecting)] {
        b.link.store(link, Ordering::Relaxed);
        b.online.wikipedia("fox".into(), "en".into()).unwrap();
        assert_eq!(b.article(), WikipediaResult::Failed { error, retryable: true });
    }
    assert_eq!(b.sent(), 0);
    b.link.store(2, Ordering::Relaxed);
    b.online.wikipedia("fox".into(), "en".into()).unwrap();
    assert!(matches!(b.article(), WikipediaResult::Matches { hits, .. } if hits[0].title == "About fox"));
}

#[test]
fn a_server_failure_is_told_apart_from_being_offline() {
    let b = bench(|_| Serve::Status(503));
    b.translate("fox", None, "de", TranslationProvider::Google);
    let error = OnlineError::ServerStatus { code: 503 };
    assert_eq!(b.translation(), TranslationResult::Failed { error, retryable: true });
}

#[test]
fn a_replaced_or_cancelled_request_never_answers() {
    let gate = Gate::new();
    let held = gate.clone();
    let b = bench(move |request| {
        let Serve::Ok(body) = answers(request) else { unreachable!() };
        if request.param("srsearch").as_deref() == Some("slow") {
            return Serve::Gated(body, 1, held.clone());
        }
        Serve::Ok(body)
    });
    b.online.wikipedia("slow".into(), "en".into()).unwrap();
    let newer = b.online.wikipedia("fast".into(), "en".into()).unwrap();
    let translation = b.translate("fox", None, "de", TranslationProvider::Google);
    gate.open();
    let events = b.drain();
    assert_eq!(events.len(), 2, "one per tool: {events:?}");
    assert!(matches!(&events[0], OnlineEvent::Wikipedia { request_id, result: WikipediaResult::Matches { hits, .. } }
        if *request_id == newer && hits[0].title == "About fast"));
    assert!(matches!(&events[1], OnlineEvent::Translation { request_id, .. } if *request_id == translation));

    b.online.wikipedia("fox".into(), "en".into()).unwrap();
    b.translate("fox", None, "de", TranslationProvider::Google);
    b.online.cancel(OnlineTool::Wikipedia).unwrap();
    assert!(matches!(&b.drain()[..], [OnlineEvent::Translation { .. }]), "only the other tool's");
    // A refusal replaces the request before it too.
    b.online.wikipedia("fox".into(), "en".into()).unwrap();
    let refused = b.online.wikipedia(String::new(), "en".into()).unwrap();
    assert!(matches!(&b.drain()[..], [OnlineEvent::Wikipedia { request_id, .. }] if *request_id == refused));
}

/// A store in a new data folder.
fn new_store(cipher: Arc<FakeCipher>) -> (tempfile::TempDir, Arc<SecretStore>) {
    let (dir, app) = test_app(TestWaker::new());
    let settings = Arc::new(SavedSettings::load(app.paths.clone()));
    (dir, Arc::new(SecretStore::new(app.paths.data.clone(), cipher, settings)))
}

#[test]
fn deepl_answers_only_with_a_saved_key_and_its_languages() {
    let b = bench(answers);
    let answer = |source, target| {
        b.translate("fox", source, target, TranslationProvider::DeepL);
        match b.translation() {
            TranslationResult::Done { translation } => (translation.provider, translation.fallback),
            other => panic!("{other:?}"),
        }
    };
    let google = |why| (TranslationProvider::Google, Some(why));
    let (_dir, store) = new_store(FakeCipher::new());
    b.secrets.set(store.clone()).ok().unwrap();
    // The secrets weren't loaded yet: the request waits for them.
    assert_eq!(answer(None, "de"), google(TranslationFallback::NoKey));

    store.update(|secrets| secrets.deepl_key = Some("test-key:fx".into())).unwrap();
    assert_eq!(answer(None, "de"), (TranslationProvider::DeepL, None));
    assert_eq!(answer(None, "ka"), google(TranslationFallback::Into { language: "ka".into() }));
    assert_eq!(answer(Some("la"), "de"), google(TranslationFallback::From { language: "la".into() }));

    store.update(|secrets| secrets.deepl_key = None).unwrap();
    assert_eq!(answer(None, "de"), google(TranslationFallback::NoKey));
}

#[test]
fn nothing_is_sent_while_the_deepl_key_cant_be_read() {
    let b = bench(answers);
    let cipher = FakeCipher::new();
    let (_dir, app) = test_app(TestWaker::new());
    let settings = Arc::new(SavedSettings::load(app.paths.clone()));
    let reopen = || Arc::new(SecretStore::new(app.paths.data.clone(), cipher.clone(), settings.clone()));
    reopen().update(|secrets| secrets.deepl_key = Some("test-key:fx".into())).unwrap();

    cipher.set_down(true);
    let store = reopen();
    let credentials = Credentials::open(store.clone(), TestWaker::new()).unwrap();
    assert_eq!(next_event(&credentials), CredentialsEvent::Loaded { deepl: Some(DeepLTier::Unknown) });
    b.secrets.set(store).ok().unwrap();
    b.translate("fox", None, "de", TranslationProvider::DeepL);
    assert_eq!(b.translation(), TranslationResult::Failed { error: OnlineError::KeyUnreadable, retryable: true });
    assert_eq!(b.sent(), 0);
    assert_eq!(next_event(&credentials), CredentialsEvent::Loaded { deepl: Some(DeepLTier::Unknown) });

    // Google needs no key, and a cancelled request stays unsent.
    b.translate("fox", None, "de", TranslationProvider::Google);
    assert!(matches!(b.translation(), TranslationResult::Done { .. }));
    b.translate("fox", None, "de", TranslationProvider::DeepL);
    b.online.cancel(OnlineTool::Translation).unwrap();
    assert!(b.drain().is_empty());
    assert_eq!(b.sent(), 1);
    next_event(&credentials);

    // The retry sends it once the key opens, and the UI hears of the key.
    cipher.set_down(false);
    b.translate("fox", None, "de", TranslationProvider::DeepL);
    assert!(matches!(b.translation(), TranslationResult::Done { translation }
        if translation.provider == TranslationProvider::DeepL));
    assert_eq!(next_event(&credentials), CredentialsEvent::Loaded { deepl: Some(DeepLTier::Free) });
}

#[test]
fn a_new_app_is_offline_until_android_reports_a_network() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker.clone());
    let online = app.online().unwrap();
    online.wikipedia("fox".into(), "en".into()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let events = loop {
        let events = online.drain().unwrap();
        if !events.is_empty() {
            break events;
        }
        assert!(Instant::now() < deadline, "no answer");
        std::thread::sleep(Duration::from_millis(2));
    };
    let offline = WikipediaResult::Failed { error: OnlineError::Offline, retryable: true };
    assert!(matches!(&events[..], [OnlineEvent::Wikipedia { result, .. }] if *result == offline), "{events:?}");
}
