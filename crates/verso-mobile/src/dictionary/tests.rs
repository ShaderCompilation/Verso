//! Host tests for the dictionary object: fixture StarDict dictionaries,
//! word-form packs, a signed local catalog and the phone battery/network rules.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use flate2::write::GzEncoder;
use verso_core::dictionary::downloads::Source;
use verso_core::net::test_server::{Reply as Serve, Server};
use verso_core::store::Store;
use verso_update::{CATALOG_FORMAT, Catalog, Languages, Pack, sha256_hex};

use super::*;
use crate::library::tests::{TestWaker, test_app};

fn wait_dictionary(dictionary: &Dictionary, mut found: impl FnMut(&DictionaryEvent) -> bool) -> Vec<DictionaryEvent> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut all = Vec::new();
    loop {
        all.extend(dictionary.drain().expect("drain"));
        if all.iter().any(&mut found) {
            return all;
        }
        assert!(Instant::now() < deadline, "timed out waiting for a dictionary event; got {all:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn stardict_data(stem: &str, name: &str, entries: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
    let mut idx = Vec::new();
    let mut data = Vec::new();
    for (word, text) in entries {
        idx.extend_from_slice(word.as_bytes());
        idx.push(0);
        idx.extend_from_slice(&(data.len() as u32).to_be_bytes());
        idx.extend_from_slice(&(text.len() as u32).to_be_bytes());
        data.extend_from_slice(text.as_bytes());
    }
    let ifo = format!(
        "StarDict's dict ifo file\nversion=3.0.0\nbookname={name}\nwordcount={}\nsynwordcount=0\nidxfilesize={}\nsametypesequence=m\n",
        entries.len(),
        idx.len()
    );
    vec![(format!("{stem}.ifo"), ifo.into_bytes()), (format!("{stem}.idx"), idx), (format!("{stem}.dict"), data)]
}

pub(crate) fn write_stardict(ifo: &Path, name: &str, entries: &[(&str, &str)]) {
    fs::create_dir_all(ifo.parent().unwrap()).unwrap();
    let stem = ifo.file_stem().unwrap().to_string_lossy();
    for (relative, bytes) in stardict_data(&stem, name, entries) {
        fs::write(ifo.parent().unwrap().join(relative), bytes).unwrap();
    }
}

struct TestKey {
    pk: minisign::PublicKey,
    sk: minisign::SecretKey,
}

impl TestKey {
    fn new() -> Self {
        let pair = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap();
        Self { pk: pair.pk, sk: pair.sk }
    }

    fn public(&self) -> String {
        self.pk.to_box().unwrap().into_string()
    }

    fn sign(&self, bytes: &[u8], comment: &str) -> String {
        minisign::sign(Some(&self.pk), &self.sk, bytes, Some(comment), None).unwrap().into_string()
    }
}

fn pack_archive(id: &str, name: &str, from: &str, version: &str, word: &str, text: &str) -> (Pack, Vec<u8>) {
    let mut files = stardict_data(id, name, &[(word, text)]);
    files.push(("pack.json".into(), format!(r#"{{"id":"{id}","version":"{version}"}}"#).into_bytes()));
    files.push(("LICENSE.txt".into(), b"Test licence".to_vec()));
    let unpacked: u64 = files.iter().map(|(_, bytes)| bytes.len() as u64).sum();
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    for (name, bytes) in &files {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, name, bytes.as_slice()).unwrap();
    }
    let bytes = tar.into_inner().unwrap().finish().unwrap();
    let sha256 = sha256_hex(&bytes);
    let pack = Pack {
        id: id.into(),
        version: version.into(),
        name: name.into(),
        description: "A small test dictionary.".into(),
        kind: "dictionary".into(),
        languages: Languages { from: from.into(), to: "en".into() },
        variant: "full".into(),
        download: bytes.len() as u64,
        unpacked,
        archive: format!("{id}-{}.tar.gz", &sha256[..16]),
        sha256,
        index_format: 2,
        licence: "CC BY-SA 4.0".into(),
        attribution: "Test data.".into(),
        source_url: "https://example.org/".into(),
        min_app: "0.1.0".parse().unwrap(),
    };
    (pack, bytes)
}

fn server_with_packs(key: &TestKey, packs: &[(&Pack, &[u8])]) -> Server {
    let catalog = Catalog {
        format: CATALOG_FORMAT,
        generated: "2026-12-18".into(),
        packs: packs.iter().map(|(pack, _)| (*pack).clone()).collect(),
    };
    let catalog_bytes = serde_json::to_vec(&catalog).unwrap();
    let signature = key.sign(&catalog_bytes, &verso_update::catalog_trusted_comment(&catalog));
    let mut files: HashMap<String, Serve> = HashMap::new();
    files.insert("/dictionary-catalog.json".into(), Serve::Ok(catalog_bytes));
    files.insert("/dictionary-catalog.json.minisig".into(), Serve::Ok(signature.into_bytes()));
    for (pack, archive) in packs {
        files.insert(format!("/{}", pack.archive), Serve::Ranged(archive.to_vec()));
    }
    let files = Arc::new(files);
    Server::answering(move |request| files.get(&request.path).cloned().unwrap_or(Serve::Status(404)))
}

fn server_with_pack(key: &TestKey, pack: &Pack, archive: &[u8]) -> Server {
    server_with_packs(key, &[(pack, archive)])
}

/// The last Packs snapshot in the events.
fn last_packs(events: &[DictionaryEvent]) -> PacksSnapshot {
    events
        .iter()
        .rev()
        .find_map(|event| match event {
            DictionaryEvent::Packs { packs } => Some(packs.clone()),
            _ => None,
        })
        .expect("a packs snapshot")
}

fn complete_lookup(events: &[DictionaryEvent], request_id: u64) -> Option<LookupResult> {
    events.iter().rev().find_map(|event| match event {
        DictionaryEvent::Lookup { result } if result.request_id == request_id && result.complete => {
            Some(result.clone())
        }
        _ => None,
    })
}

/// Waits for edit `request`'s outcome: the set it is in, and whether it was saved.
fn edited(dictionary: &Dictionary, request: u64) -> (String, bool) {
    let events = wait_dictionary(
        dictionary,
        |event| matches!(event, DictionaryEvent::Edited { request_id, .. } if *request_id == request),
    );
    events
        .into_iter()
        .find_map(|event| match event {
            DictionaryEvent::Edited { request_id, set, save_error } if request_id == request => {
                Some((set, save_error.is_none()))
            }
            _ => None,
        })
        .unwrap()
}

/// The outcomes in the events: each edit's id and what became of it, and the
/// failed saves of nobody's edit.
fn outcomes(events: &[DictionaryEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            DictionaryEvent::Edited { request_id, save_error: None, .. } => Some(format!("{request_id} saved")),
            DictionaryEvent::Edited { request_id, .. } => Some(format!("{request_id} unsaved")),
            DictionaryEvent::EditRefused { request_id, error } => Some(format!("{request_id} {error:?}")),
            DictionaryEvent::SaveFailed { .. } => Some("save failed".into()),
            _ => None,
        })
        .collect()
}

#[test]
fn overlapping_edits_each_get_their_own_outcome() {
    let (dir, app) = test_app(TestWaker::new());
    write_stardict(&dir.path().join("files/verso/dictionaries/a.ifo"), "Alpha", &[("a", "first")]);
    let dictionary = app.dictionary().unwrap();
    dictionary.refresh().unwrap();
    wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Packs { packs } if !packs.dictionaries.is_empty()),
    );
    dictionary.refresh().unwrap();
    let off = dictionary.set_dictionary_enabled("a.ifo".into(), false).unwrap();
    let unnamed = dictionary.create_dictionary_set("  ".into()).unwrap();
    dictionary.refresh().unwrap();
    let created = dictionary.create_dictionary_set("At sea".into()).unwrap();
    let unknown = dictionary.rename_dictionary_set("gone".into(), "Ashore".into()).unwrap();
    let last = dictionary.move_dictionary("a.ifo".into(), 0).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Edited { request_id, .. } if *request_id == last),
    );
    assert_eq!(
        outcomes(&events),
        [
            format!("{off} saved"),
            format!("{unnamed} Other {{ detail: \"Set name is empty\" }}"),
            format!("{created} saved"),
            format!("{unknown} UnknownSet"),
            format!("{last} saved"),
        ]
    );
    let packs = last_packs(&events);
    assert!(!packs.dictionaries[0].enabled);
    assert_eq!(packs.sets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Default", "At sea"]);
}

#[test]
fn a_lasting_save_failure_is_told_once_or_to_the_edit_that_met_it() {
    let (dir, app) = test_app(TestWaker::new());
    let folder = dir.path().join("files/verso/dictionaries");
    write_stardict(&folder.join("a.ifo"), "Alpha", &[("a", "first")]);
    let dictionary = app.dictionary().unwrap();
    let file = dir.path().join("files/verso/dictionaries.json");
    dictionary.refresh().unwrap();
    wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Packs { packs } if !packs.dictionaries.is_empty()),
    );
    let saved = dictionary.set_dictionary_enabled("a.ifo".into(), true).unwrap();
    assert_eq!(edited(&dictionary, saved), (DEFAULT.into(), true));
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();

    // Listing a new dictionary fails to save. Asking again doesn't repeat that,
    // and an edit gets its own error instead of it.
    write_stardict(&folder.join("b.ifo"), "Beta", &[("b", "second")]);
    app.store.dictionary_service_started().unwrap().rescan();
    let mut events = Vec::new();
    for _ in 0..3 {
        dictionary.refresh().unwrap();
        events.extend(wait_dictionary(
            &dictionary,
            |event| matches!(event, DictionaryEvent::Packs { packs } if packs.dictionaries.len() == 2),
        ));
    }
    let unknown = dictionary.delete_dictionary_set("gone".into()).unwrap();
    // This one is made all the same.
    let unsaved = dictionary.set_dictionary_enabled("b.ifo".into(), false).unwrap();
    events.extend(wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Edited { request_id, .. } if *request_id == unsaved),
    ));
    assert_eq!(
        outcomes(&events),
        ["save failed".into(), format!("{unknown} UnknownSet"), format!("{unsaved} unsaved")]
    );
    assert!(last_packs(&events).dictionaries.iter().any(|d| d.id == "b.ifo" && !d.enabled));

    // The next save that works has it too.
    fs::remove_dir(&file).unwrap();
    let next = dictionary.set_dictionary_enabled("a.ifo".into(), false).unwrap();
    assert_eq!(edited(&dictionary, next), (DEFAULT.into(), true));
    let saved = fs::read_to_string(&file).unwrap();
    assert_eq!(saved.matches(r#""disabled":true"#).count(), 2, "{saved}");
}

#[test]
fn a_dead_dictionary_thread_is_reported_and_the_next_object_goes_on() {
    let (dir, app) = test_app(TestWaker::new());
    write_stardict(&dir.path().join("files/verso/dictionaries/a.ifo"), "Alpha", &[("a", "first")]);
    let dictionary = app.dictionary().unwrap();
    dictionary.prepare(None, "en".into());
    let created = dictionary.create_dictionary_set("At sea".into()).unwrap();
    edited(&dictionary, created);

    app.store.dictionary_service_started().unwrap().kill_for_test();
    dictionary.lookup("a".into(), None).unwrap();
    let lost = dictionary.set_dictionary_enabled("a.ifo".into(), false).unwrap();
    dictionary.refresh().unwrap();
    let events = wait_dictionary(&dictionary, |event| *event == DictionaryEvent::WorkerGone);
    assert!(outcomes(&events).is_empty() && !events.iter().any(|e| matches!(e, DictionaryEvent::Lookup { .. })));
    assert!(matches!(dictionary.refresh(), Err(MobileError::Closed)));

    let reopened = app.dictionary().unwrap();
    // The page isn't emptied meanwhile: a group's open editor would close.
    let shown = reopened.packs().unwrap();
    assert_eq!((shown.dictionaries.len(), shown.sets.len()), (1, 2));
    assert_eq!(reopened.prepared_language_for_test().as_deref(), Some("en"));
    // The old lookup is gone, and its late reply can't match a new one.
    assert!(!reopened.show("a.ifo".into()).unwrap());
    let request = reopened.lookup("a".into(), None).unwrap();
    assert!(request > lost);
    let events = wait_dictionary(
        &reopened,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    assert_eq!(complete_lookup(&events, request).unwrap().state, LookupState::Found);
    let off = reopened.set_dictionary_enabled("a.ifo".into(), false).unwrap();
    assert_eq!(edited(&reopened, off), (DEFAULT.into(), true));
}

/// Holds the dictionary thread at its first wake until `go` is dropped.
struct HoldingWaker {
    held: std::sync::mpsc::Sender<()>,
    go: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl Waker for HoldingWaker {
    fn wake(&self) {
        if std::thread::current().name() == Some("verso-dictionary") {
            let _ = self.held.send(());
            let _ = self.go.lock_unpoisoned().recv();
        }
    }
}

#[test]
fn a_lookup_that_an_edit_cancels_is_answered_all_the_same() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::at(root.path().to_path_buf());
    write_stardict(&root.path().join("dictionaries/a.ifo"), "Alpha", &[("cat", "first")]);
    let source = Source { url: String::new(), keys: Vec::new() };
    let (held, holding) = std::sync::mpsc::channel();
    let (release, go) = std::sync::mpsc::channel();
    let waker = Arc::new(HoldingWaker { held, go: Mutex::new(go) });
    let dictionary = Dictionary::open(store, crate::app::app_version().unwrap(), source, waker).unwrap();
    dictionary.rename_dictionary_set(DEFAULT.into(), "Main".into()).unwrap();
    holding.recv_timeout(Duration::from_secs(5)).unwrap();
    // The first edit is answered, and the thread is still busy.
    let request = dictionary.lookup("cat".into(), Some("en".into())).unwrap();
    dictionary.rename_dictionary_set(DEFAULT.into(), "All".into()).unwrap();
    dictionary.drain().unwrap();
    drop(release);
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    assert_eq!(complete_lookup(&events, request).unwrap().state, LookupState::Found);
}

#[test]
fn lookup_finds_a_fixture_word_and_its_base_form() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let ifo = dir.path().join("files/verso/dictionaries/en-fixture.ifo");
    write_stardict(&ifo, "English fixture", &[("cat", "a small animal")]);
    verso_core::dictionary::write_pack(&dir.path().join("files/verso/wordforms/en.vwf"), "en", &[("cats", &["cat"])]);
    let dictionary = app.dictionary().unwrap();

    let request = dictionary.lookup("cat".into(), Some("en".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    let result = complete_lookup(&events, request).expect("complete exact lookup");
    assert_eq!(result.state, LookupState::Found);
    assert_eq!(result.query, "cat");
    assert_eq!(result.dictionary.as_ref().unwrap().name, "English fixture");
    assert_eq!(result.dictionary.as_ref().unwrap().base_forms, None);
    let entry = &result.dictionary.as_ref().unwrap().entries[0];
    assert_eq!(entry.headword, "cat");
    assert!(entry.blocks.iter().any(|b| b.text.contains("a small animal")));
    assert_eq!(result.matches.len(), 1);
    assert_eq!(result.matches[0].dictionary_name, "English fixture");
    assert_eq!(result.matches[0].headwords, ["cat"]);
    assert_eq!(result.matches[0].base_forms, None);

    let request = dictionary.lookup("cats".into(), Some("en".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    let result = complete_lookup(&events, request).expect("complete base-form lookup");
    assert_eq!(result.state, LookupState::Found);
    let definition = result.dictionary.as_ref().unwrap();
    let forms = definition.base_forms.as_ref().expect("base form used");
    assert_eq!((forms.query.as_str(), forms.count, forms.parts), ("cats", 1, false));
    assert_eq!(definition.entries[0].headword, "cat");
    assert_eq!(result.matches[0].base_forms, Some(1));
    assert!(result.sets.iter().any(|set| set.id == DEFAULT), "the card can offer the groups: {:?}", result.sets);
    assert_eq!(result.group, Some(LookupGroup { set_id: DEFAULT.into(), language: None }), "Automatic names it");
}

#[test]
fn a_newer_lookup_drops_the_older_reply() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let ifo = dir.path().join("files/verso/dictionaries/en-fixture.ifo");
    write_stardict(&ifo, "English fixture", &[("dog", "a pet"), ("cat", "a small animal")]);
    let dictionary = app.dictionary().unwrap();

    let old = dictionary.lookup("dog".into(), Some("en".into())).unwrap();
    let new = dictionary.lookup("cat".into(), Some("en".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == new && result.complete),
    );
    let result = complete_lookup(&events, new).expect("newer lookup");
    assert_eq!(result.state, LookupState::Found);
    assert_eq!(result.dictionary.unwrap().entries[0].headword, "cat");
    assert!(
        !events.iter().any(|event| { matches!(event, DictionaryEvent::Lookup { result } if result.request_id == old) })
    );
}

#[test]
fn show_opens_another_matching_dictionary_for_the_same_lookup() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    write_stardict(&dir.path().join("files/verso/dictionaries/a.ifo"), "Alpha", &[("cat", "first definition")]);
    write_stardict(&dir.path().join("files/verso/dictionaries/b.ifo"), "Beta", &[("cat", "second definition")]);
    let dictionary = app.dictionary().unwrap();

    let request = dictionary.lookup("cat".into(), Some("en".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    let first = complete_lookup(&events, request).expect("complete lookup");
    assert_eq!(first.matches.len(), 2);
    let shown = first.dictionary.as_ref().unwrap().id.clone();
    let other = first.matches.iter().find(|m| m.dictionary_id != shown).unwrap().dictionary_id.clone();

    dictionary.show(other.clone()).unwrap();
    let events = wait_dictionary(&dictionary, |event| {
        matches!(event, DictionaryEvent::Lookup { result }
            if result.request_id == request && result.dictionary.as_ref().is_some_and(|d| d.id == other))
    });
    let second = complete_lookup(&events, request).expect("the other dictionary's definition");
    let entry = &second.dictionary.as_ref().unwrap().entries[0];
    assert!(entry.blocks.iter().any(|b| b.text.contains("definition")));
    assert_ne!(second.dictionary.as_ref().unwrap().name, first.dictionary.as_ref().unwrap().name);
    assert_eq!(second.matches.len(), 2);
}

#[test]
fn a_download_refused_by_battery_says_why() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let dictionary = app.dictionary().unwrap();
    dictionary.install_pack("any-pack".into(), BatteryReading { percent: 5, charging: false }).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.failed.iter().any(|failed| failed.id == "any-pack"),
        _ => false,
    });
    let packs = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            DictionaryEvent::Packs { packs } => Some(packs),
            _ => None,
        })
        .unwrap();
    let failure = packs.failed.iter().find(|failed| failed.id == "any-pack").unwrap();
    assert_eq!(failure.error, PackError::LowBattery { percent: 5, minimum: verso_core::download::MIN_BATTERY });
}

#[test]
fn an_installed_pack_shows_up_and_lookups_use_it_without_restart() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path()).unwrap();
    let store = Store::at(root.path().to_path_buf());
    let key = TestKey::new();
    let (pack, archive) = pack_archive("de-test", "German test", "de", "1111111111111111", "Hund", "dog");
    let (french, french_archive) = pack_archive("fr-test", "French test", "fr", "1111111111111111", "chien", "dog");
    let server = server_with_packs(&key, &[(&pack, &archive), (&french, &french_archive)]);
    let source = Source { url: server.url("/dictionary-catalog.json"), keys: vec![key.public()] };
    let waker = TestWaker::new();
    let dictionary = Dictionary::open(store, crate::app::app_version().unwrap(), source, waker).unwrap();

    dictionary.refresh().unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => {
            !packs.fetching
                && packs.catalog.as_ref().is_some_and(|catalog| catalog.packs.iter().any(|p| p.id == "de-test"))
        }
        _ => false,
    });
    let packs = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            DictionaryEvent::Packs { packs } => Some(packs),
            _ => None,
        })
        .unwrap();
    assert!(packs.installed.is_empty());
    assert_eq!(packs.catalog.as_ref().unwrap().packs[0].language_from, "de");
    assert_eq!(packs.catalog.as_ref().unwrap().packs[0].language_to, "en");

    dictionary.install_pack("de-test".into(), BatteryReading { percent: 80, charging: false }).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => {
            packs.working.is_none() && packs.installed.iter().any(|pack| pack.id == "de-test")
        }
        _ => false,
    });
    assert!(events.iter().any(|event| {
        match event {
            DictionaryEvent::Packs { packs } => packs
                .installed
                .iter()
                .any(|pack| pack.id == "de-test" && pack.installed_version.as_deref() == Some("1111111111111111")),
            _ => false,
        }
    }));

    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => {
            packs.dictionaries.iter().any(|dictionary| dictionary.pack_id.as_deref() == Some("de-test"))
        }
        _ => false,
    });
    let packs = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            DictionaryEvent::Packs { packs } => Some(packs),
            _ => None,
        })
        .unwrap();
    let installed =
        packs.dictionaries.iter().find(|dictionary| dictionary.pack_id.as_deref() == Some("de-test")).unwrap();
    assert_eq!(installed.name, "German test");
    assert!(installed.enabled);

    let request = dictionary.lookup("Hund".into(), Some("de".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    let result = complete_lookup(&events, request).expect("lookup uses the installed pack");
    assert_eq!(result.state, LookupState::Found);
    let definition = result.dictionary.unwrap();
    assert_eq!(definition.name, "German test");
    assert_eq!(definition.entries[0].headword, "Hund");
    assert!(definition.entries[0].blocks.iter().any(|b| b.text.contains("dog")));

    // A miss names the book's language only while nothing on explains it.
    for (language, missing) in [("fr", Some("French")), ("de", None)] {
        let request = dictionary.lookup("Katze".into(), Some(language.into())).unwrap();
        let events = wait_dictionary(
            &dictionary,
            |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
        );
        let result = complete_lookup(&events, request).unwrap();
        assert_eq!(result.state, LookupState::NotFound);
        assert_eq!(result.missing_language.map(|l| l.name).as_deref(), missing, "{language}");
    }

    // Turned off is still installed, so its language isn't missing.
    let id = installed.id.clone();
    dictionary.set_dictionary_enabled(id.clone(), false).unwrap();
    wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.dictionaries.iter().any(|d| d.id == id && !d.enabled),
        _ => false,
    });
    let request = dictionary.lookup("Katze".into(), Some("de".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    let result = complete_lookup(&events, request).unwrap();
    assert_eq!(result.state, LookupState::Disabled);
    assert_eq!(result.missing_language, None);
}

/// A named pipe for the saved catalog holds the read until it is written, so
/// the lookup surely ends first.
#[cfg(unix)]
#[test]
fn a_miss_gets_its_hint_from_the_saved_catalog_after_a_restart() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::at(root.path().to_path_buf());
    let key = TestKey::new();
    let (french, _) = pack_archive("fr-test", "French test", "fr", "1111111111111111", "chien", "dog");
    let catalog = Catalog { format: CATALOG_FORMAT, generated: "2026-12-18".into(), packs: vec![french] };
    let bytes = serde_json::to_vec(&catalog).unwrap();
    let folder = store.dictionary_downloads_dir();
    fs::create_dir_all(&folder).unwrap();
    let signature = key.sign(&bytes, &verso_update::catalog_trusted_comment(&catalog));
    fs::write(folder.join("catalog.json.minisig"), signature).unwrap();
    let saved = folder.join("catalog.json");
    assert!(std::process::Command::new("mkfifo").arg(&saved).status().unwrap().success());
    let server = Server::start(Vec::new());
    let source = Source { url: server.url("/dictionary-catalog.json"), keys: vec![key.public()] };
    let dictionary = Dictionary::open(store, crate::app::app_version().unwrap(), source, TestWaker::new()).unwrap();
    let missed = |request: u64| move |event: &DictionaryEvent| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete);
    let hint = |events: &[DictionaryEvent], request| {
        complete_lookup(events, request).unwrap().missing_language.map(|l| l.name)
    };

    let request = dictionary.lookup("chat".into(), Some("fr".into())).unwrap();
    let events = wait_dictionary(&dictionary, missed(request));
    assert_eq!(hint(&events, request), None);

    fs::write(&saved, bytes).unwrap();
    let events = wait_dictionary(&dictionary, missed(request));
    assert_eq!(hint(&events, request).as_deref(), Some("French"));
    // Reading for a lookup says nothing to the management page.
    assert!(!events.iter().any(|event| matches!(event, DictionaryEvent::Packs { .. })), "{events:?}");

    let request = dictionary.lookup("chien".into(), Some("fr".into())).unwrap();
    let events = wait_dictionary(&dictionary, missed(request));
    assert_eq!(hint(&events, request).as_deref(), Some("French"), "read once, known from then on");
}

#[test]
fn offline_says_so() {
    let waker = TestWaker::new();
    let (_dir, app) = test_app(waker);
    let dictionary = app.dictionary().unwrap();

    dictionary.refresh().unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => !packs.fetching && packs.catalog_error.is_some(),
        _ => false,
    });
    let packs = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            DictionaryEvent::Packs { packs } => Some(packs),
            _ => None,
        })
        .unwrap();
    assert_eq!(packs.catalog_error, Some(PackError::NoNetwork));

    dictionary.install_pack("en-test".into(), BatteryReading { percent: 80, charging: true }).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.failed.iter().any(|failed| failed.id == "en-test"),
        _ => false,
    });
    let packs = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            DictionaryEvent::Packs { packs } => Some(packs),
            _ => None,
        })
        .unwrap();
    let failure = packs.failed.iter().find(|failed| failed.id == "en-test").unwrap();
    assert_eq!(failure.error, PackError::NoNetwork);
}

#[test]
fn prepared_book_language_is_used_when_a_lookup_omits_it() {
    let waker = TestWaker::new();
    let (dir, app) = test_app(waker);
    let ifo = dir.path().join("files/verso/dictionaries/de-fixture.ifo");
    write_stardict(&ifo, "German fixture", &[("Hund", "dog")]);
    verso_core::dictionary::write_pack(&dir.path().join("files/verso/wordforms/de.vwf"), "de", &[("Hunde", &["Hund"])]);
    let dictionary = app.dictionary().unwrap();
    dictionary.prepare(None, "de".into());
    let request = dictionary.lookup("Hunde".into(), None).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    let result = complete_lookup(&events, request).expect("base form via prepared language");
    assert_eq!(result.state, LookupState::Found);
    let definition = result.dictionary.as_ref().unwrap();
    assert_eq!(definition.base_forms.as_ref().unwrap().count, 1);
    assert_eq!(definition.entries[0].headword, "Hund");
}

#[test]
fn installed_dictionaries_can_be_disabled_and_reordered() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path()).unwrap();
    let store = Store::at(root.path().to_path_buf());
    write_stardict(&root.path().join("dictionaries/a.ifo"), "Alpha", &[("a", "first")]);
    write_stardict(&root.path().join("dictionaries/b.ifo"), "Beta", &[("b", "second")]);
    let server = Server::start(vec![("/dictionary-catalog.json", Serve::Status(404))]);
    let source = Source { url: server.url("/dictionary-catalog.json"), keys: Vec::new() };
    let waker = TestWaker::new();
    let dictionary = Dictionary::open(store, crate::app::app_version().unwrap(), source, waker).unwrap();
    dictionary.refresh().unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.dictionaries.len() == 2,
        _ => false,
    });
    let packs = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            DictionaryEvent::Packs { packs } => Some(packs),
            _ => None,
        })
        .unwrap();
    let names = |packs: &PacksSnapshot| packs.dictionaries.iter().map(|d| d.name.clone()).collect::<Vec<_>>();
    let beta = packs.dictionaries.iter().find(|d| d.name == "Beta").unwrap().id.clone();
    assert_eq!(names(&packs), ["Alpha", "Beta"]);

    dictionary.set_dictionary_enabled(beta.clone(), false).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.dictionaries.iter().any(|d| d.id == beta && !d.enabled),
        _ => false,
    });
    let packs = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            DictionaryEvent::Packs { packs } => Some(packs),
            _ => None,
        })
        .unwrap();
    assert!(!packs.dictionaries.iter().find(|d| d.id == beta).unwrap().enabled);

    dictionary.set_dictionary_enabled(beta.clone(), true).unwrap();
    wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.dictionaries.iter().any(|d| d.id == beta && d.enabled),
        _ => false,
    });
    dictionary.move_dictionary(beta.clone(), 0).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.dictionaries.first().is_some_and(|d| d.id == beta),
        _ => false,
    });
    let packs = events
        .into_iter()
        .rev()
        .find_map(|event| match event {
            DictionaryEvent::Packs { packs } => Some(packs),
            _ => None,
        })
        .unwrap();
    assert_eq!(names(&packs), ["Beta", "Alpha"]);
}

#[test]
fn pack_errors_keep_their_categories() {
    use verso_core::dictionary::downloads::{InstallError, NetworkError};
    use verso_core::net::FetchError;
    assert_eq!(
        packs::map_install_error(&InstallError::Network(NetworkError::Release(verso_update::Error::BadSignature))),
        PackError::Signature
    );
    assert_eq!(packs::map_install_error(&InstallError::Damaged("mismatch".into())), PackError::Damaged);
    assert_eq!(
        packs::map_install_error(&InstallError::LowBattery(7)),
        PackError::LowBattery { percent: 7, minimum: verso_core::download::MIN_BATTERY }
    );
    assert_eq!(
        packs::map_install_error(&InstallError::NotEnoughSpace { needed: 30, free: 10 }),
        PackError::NotEnoughSpace { needed: 30, free: 10 }
    );
    assert_eq!(
        packs::map_install_error(&InstallError::Network(NetworkError::Fetch(FetchError::Status(503)))),
        PackError::HttpStatus { status: 503 }
    );
}

#[test]
fn show_after_the_dictionaries_changed_looks_the_word_up_again() {
    let (dir, app) = test_app(TestWaker::new());
    write_stardict(&dir.path().join("files/verso/dictionaries/a.ifo"), "Alpha", &[("cat", "first definition")]);
    write_stardict(&dir.path().join("files/verso/dictionaries/b.ifo"), "Beta", &[("cat", "second definition")]);
    write_stardict(&dir.path().join("files/verso/dictionaries/c.ifo"), "Gamma", &[("dog", "third definition")]);
    let dictionary = app.dictionary().unwrap();

    let request = dictionary.lookup("cat".into(), Some("en".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    let first = complete_lookup(&events, request).expect("complete lookup");
    let shown = first.dictionary.as_ref().unwrap().id.clone();
    let other = first.matches.iter().find(|m| m.dictionary_id != shown).unwrap().dictionary_id.clone();

    dictionary.refresh().unwrap();
    wait_dictionary(&dictionary, |e| matches!(e, DictionaryEvent::Packs { packs } if packs.dictionaries.len() == 3));
    let gamma = dictionary.packs().unwrap().dictionaries.iter().find(|d| d.name == "Gamma").unwrap().id.clone();
    // Turning a dictionary off moves the service revision, ending the session.
    dictionary.set_dictionary_enabled(gamma, false).unwrap();
    dictionary.show(other.clone()).unwrap();
    let events = wait_dictionary(&dictionary, |event| {
        matches!(event, DictionaryEvent::Lookup { result }
            if result.request_id == request && result.dictionary.as_ref().is_some_and(|d| d.id == other))
    });
    let second = complete_lookup(&events, request).expect("the tapped dictionary's definition");
    assert_eq!(second.dictionary.as_ref().unwrap().id, other);
}

#[test]
fn reader_closed_forgets_the_lookup() {
    let (dir, app) = test_app(TestWaker::new());
    write_stardict(&dir.path().join("files/verso/dictionaries/a.ifo"), "Alpha", &[("cat", "first definition")]);
    let dictionary = app.dictionary().unwrap();
    let request = dictionary.lookup("cat".into(), Some("en".into())).unwrap();
    wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    dictionary.reader_closed().unwrap();
    assert!(dictionary.state.lock_unpoisoned().active_lookup.is_none());
    // A lookup afterwards still works: Hunspell and the indexes load again.
    let again = dictionary.lookup("cat".into(), Some("en".into())).unwrap();
    wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == again && result.complete),
    );
}

#[test]
fn a_failed_download_reports_it_and_installs_nothing() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path()).unwrap();
    let store = Store::at(root.path().to_path_buf());
    let key = TestKey::new();
    let (pack, mut archive) = pack_archive("en-test", "English test", "en", "1111111111111111", "word", "text");
    let last = archive.len() - 1;
    archive[last] ^= 0xff;
    let server = server_with_pack(&key, &pack, &archive);
    let source = Source { url: server.url("/dictionary-catalog.json"), keys: vec![key.public()] };
    let dictionary =
        Dictionary::open(store.clone(), crate::app::app_version().unwrap(), source, TestWaker::new()).unwrap();
    dictionary.refresh().unwrap();
    wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => !packs.fetching && packs.catalog.is_some(),
        _ => false,
    });

    dictionary.install_pack("en-test".into(), BatteryReading { percent: 80, charging: false }).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.failed.iter().any(|failed| failed.id == "en-test"),
        _ => false,
    });
    let packs = last_packs(&events);
    assert_eq!(packs.failed[0].error, PackError::Damaged);
    assert!(packs.installed.is_empty(), "nothing was installed");
    assert!(packs.dictionaries.is_empty());
    let folder = store.dictionary_downloads_dir();
    assert!(!folder.join("en-test").exists(), "no partial install");
    assert!(!folder.join(".staging/en-test").exists());
}

#[test]
fn removing_a_pack_offers_undo_that_restores_it_and_its_place() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path()).unwrap();
    let store = Store::at(root.path().to_path_buf());
    let key = TestKey::new();
    let (first, first_bytes) = pack_archive("en-first", "First", "en", "1111111111111111", "word", "first text");
    let (second, second_bytes) = pack_archive("en-second", "Second", "en", "2222222222222222", "word", "second text");
    let server = server_with_packs(&key, &[(&first, &first_bytes), (&second, &second_bytes)]);
    let source = Source { url: server.url("/dictionary-catalog.json"), keys: vec![key.public()] };
    let dictionary = Dictionary::open(store, crate::app::app_version().unwrap(), source, TestWaker::new()).unwrap();
    dictionary.refresh().unwrap();
    wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.catalog.as_ref().is_some_and(|c| c.packs.len() == 2),
        _ => false,
    });
    let battery = BatteryReading { percent: 80, charging: false };
    dictionary.install_pack("en-first".into(), battery).unwrap();
    wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.dictionaries.len() == 1,
        _ => false,
    });
    dictionary.install_pack("en-second".into(), battery).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.dictionaries.len() == 2,
        _ => false,
    });
    let names = |packs: &PacksSnapshot| packs.dictionaries.iter().map(|d| d.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&last_packs(&events)), ["First", "Second"]);

    // The first dictionary answers the lookup.
    let request = dictionary.lookup("word".into(), Some("en".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    assert_eq!(complete_lookup(&events, request).unwrap().dictionary.unwrap().name, "First");

    // Removing it leaves the next enabled dictionary answering.
    dictionary.remove_pack("en-first".into()).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.working.is_none() && packs.dictionaries.len() == 1,
        _ => false,
    });
    assert_eq!(names(&last_packs(&events)), ["Second"]);
    let request = dictionary.lookup("word".into(), Some("en".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    assert_eq!(complete_lookup(&events, request).unwrap().dictionary.unwrap().name, "Second");

    // Undo restores its files and its place in the order.
    dictionary.undo_remove_pack("en-first".into()).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.working.is_none() && packs.dictionaries.len() == 2,
        _ => false,
    });
    assert_eq!(names(&last_packs(&events)), ["First", "Second"]);
    let request = dictionary.lookup("word".into(), Some("en".into())).unwrap();
    let events = wait_dictionary(
        &dictionary,
        |event| matches!(event, DictionaryEvent::Lookup { result } if result.request_id == request && result.complete),
    );
    assert_eq!(complete_lookup(&events, request).unwrap().dictionary.unwrap().name, "First");

    // Without an Undo it leaves the groups too, and the lists follow.
    dictionary.remove_pack("en-first".into()).unwrap();
    dictionary.discard_removed_pack("en-first".into()).unwrap();
    wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.sets[0].dictionaries.len() == 1,
        _ => false,
    });
}

#[test]
fn groups_are_created_inheriting_and_moving_one_customizes_it() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::at(root.path().to_path_buf());
    write_stardict(&root.path().join("dictionaries/a.ifo"), "Alpha", &[("a", "first")]);
    write_stardict(&root.path().join("dictionaries/b.ifo"), "Beta", &[("b", "second")]);
    let server = Server::start(vec![("/dictionary-catalog.json", Serve::Status(404))]);
    let source = Source { url: server.url("/dictionary-catalog.json"), keys: Vec::new() };
    let dictionary = Dictionary::open(store, crate::app::app_version().unwrap(), source, TestWaker::new()).unwrap();
    dictionary.refresh().unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.dictionaries.len() == 2,
        _ => false,
    });
    let packs = last_packs(&events);
    let alpha = packs.dictionaries.iter().find(|d| d.name == "Alpha").unwrap().id.clone();
    let beta = packs.dictionaries.iter().find(|d| d.name == "Beta").unwrap().id.clone();

    let set = dictionary.create_dictionary_set("At sea".into()).unwrap();
    let (set, _) = edited(&dictionary, set);
    dictionary.refresh().unwrap();
    let group = |packs: &PacksSnapshot| packs.sets.iter().find(|s| s.id == set).cloned().unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.sets.iter().any(|s| s.id == set && s.dictionaries.len() == 2),
        _ => false,
    });
    let empty = group(&last_packs(&events));
    assert!(!empty.custom_order, "a new group follows the main order");
    assert!(empty.dictionaries.iter().all(|d| !d.enabled), "nothing is in it yet");

    // Including both follows the main order, not the order they were added in.
    dictionary.set_group_dictionary_enabled(set.clone(), beta.clone(), true).unwrap();
    dictionary.set_group_dictionary_enabled(set.clone(), alpha.clone(), true).unwrap();
    let enabled = |packs: &PacksSnapshot| {
        packs
            .sets
            .iter()
            .find(|s| s.id == set)
            .unwrap()
            .dictionaries
            .iter()
            .filter(|d| d.enabled)
            .map(|d| d.id.clone())
            .collect::<Vec<_>>()
    };
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => {
            packs.sets.iter().any(|s| s.id == set && s.dictionaries.iter().filter(|d| d.enabled).count() == 2)
        }
        _ => false,
    });
    assert_eq!(enabled(&last_packs(&events)), [alpha.clone(), beta.clone()]);

    // Moving one customizes the group; reset follows the main order again.
    dictionary.move_group_dictionary(set.clone(), beta.clone(), 0).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs
            .sets
            .iter()
            .any(|s| s.id == set && s.custom_order && s.dictionaries.first().is_some_and(|d| d.id == beta)),
        _ => false,
    });
    assert_eq!(enabled(&last_packs(&events)), [beta.clone(), alpha.clone()]);
    dictionary.reset_dictionary_set_order(set.clone()).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.sets.iter().any(|s| s.id == set && !s.custom_order),
        _ => false,
    });
    assert_eq!(enabled(&last_packs(&events)), [alpha, beta]);
}

#[test]
fn group_edits_leave_the_main_list_on_defaults_flags_and_order() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::at(root.path().to_path_buf());
    write_stardict(&root.path().join("dictionaries/a.ifo"), "Alpha", &[("a", "first")]);
    write_stardict(&root.path().join("dictionaries/b.ifo"), "Beta", &[("b", "second")]);
    let server = Server::start(vec![("/dictionary-catalog.json", Serve::Status(404))]);
    let source = Source { url: server.url("/dictionary-catalog.json"), keys: Vec::new() };
    let dictionary = Dictionary::open(store, crate::app::app_version().unwrap(), source, TestWaker::new()).unwrap();
    dictionary.refresh().unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.dictionaries.len() == 2,
        _ => false,
    });
    let packs = last_packs(&events);
    let alpha = packs.dictionaries.iter().find(|d| d.name == "Alpha").unwrap().id.clone();
    let beta = packs.dictionaries.iter().find(|d| d.name == "Beta").unwrap().id.clone();
    let names = |packs: &PacksSnapshot| packs.dictionaries.iter().map(|d| d.name.clone()).collect::<Vec<_>>();
    let enabled = |packs: &PacksSnapshot| packs.dictionaries.iter().map(|d| d.enabled).collect::<Vec<_>>();

    // A new group holds every dictionary turned off; the main list is untouched.
    let set = dictionary.create_dictionary_set("At sea".into()).unwrap();
    let (set, _) = edited(&dictionary, set);
    dictionary.refresh().unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs.sets.iter().any(|s| s.id == set && s.dictionaries.len() == 2),
        _ => false,
    });
    let packs = last_packs(&events);
    assert_eq!(names(&packs), ["Alpha", "Beta"], "the main list keeps its order");
    assert_eq!(enabled(&packs), [true, true], "the main list keeps its flags");

    // Moving a dictionary inside the group changes only the group's order.
    dictionary.set_group_dictionary_enabled(set.clone(), alpha.clone(), true).unwrap();
    dictionary.set_group_dictionary_enabled(set.clone(), beta.clone(), true).unwrap();
    dictionary.move_group_dictionary(set.clone(), beta.clone(), 0).unwrap();
    let events = wait_dictionary(&dictionary, |event| match event {
        DictionaryEvent::Packs { packs } => packs
            .sets
            .iter()
            .any(|s| s.id == set && s.custom_order && s.dictionaries.first().is_some_and(|d| d.id == beta)),
        _ => false,
    });
    let packs = last_packs(&events);
    let group_ids = |packs: &PacksSnapshot| {
        packs
            .sets
            .iter()
            .find(|s| s.id == set)
            .unwrap()
            .dictionaries
            .iter()
            .filter(|d| d.enabled)
            .map(|d| d.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(group_ids(&packs), [beta.clone(), alpha.clone()], "the group moved");
    assert_eq!(names(&packs), ["Alpha", "Beta"], "the group's move stays in the group");
    assert_eq!(enabled(&packs), [true, true]);
}
