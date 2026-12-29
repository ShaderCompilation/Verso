//! Model-style (`tear-pbt`) properties for the annotation collection and the
//! KOReader import: generated op sequences drive the real code against a
//! small in-test model — the committed snapshot a failed commit must
//! preserve byte for byte, the import identities a re-import must find.
//!
//! The hand-written scenarios in `super::tests` and `super::import::tests`
//! are the single-step versions of these sequences.
use super::import::{Preview, records};
use super::lua::Value;
use super::tests::record;
use super::{Annotation, Collection, Kind, Provenance};
use crate::annotations::mark::{Color, Style};
use crate::document::{Opening, Position, TextRange};
use crate::store::Store;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tear_pbt::r#gen;

fn bytes_of(a: &Annotation) -> Vec<u8> {
    serde_json::to_vec(a).unwrap()
}

fn manifest_tmp(store: &Store) -> std::path::PathBuf {
    store.annotation_dir().join("book-book.json.tmp")
}

/// Blocks the manifest swap the way the hand-written tests do: the `.tmp`
/// path `store::atomic_bytes` writes is a directory.
fn block_manifest(store: &Store) {
    std::fs::create_dir_all(store.annotation_dir()).unwrap();
    let _ = std::fs::remove_dir(manifest_tmp(store));
    std::fs::create_dir(manifest_tmp(store)).unwrap();
}
fn unblock_manifest(store: &Store) {
    std::fs::remove_dir(manifest_tmp(store)).unwrap();
}

/// The disk-visible state `Collection::load` must return: manifest record
/// order, per-record bytes and the tombstone set.
fn disk_state(store: &Store) -> (Vec<String>, HashMap<String, Vec<u8>>, BTreeSet<String>) {
    let loaded = Collection::load(store, "book").unwrap();
    let bytes = loaded.records.iter().map(|a| (a.id.clone(), bytes_of(a))).collect();
    (loaded.manifest.records, bytes, loaded.manifest.sources)
}

/// Generates an annotation over the full kind × style × colour × note space
/// (bookmarks included: their bytes must still be a fixed point).
fn annotation_gen() -> tear_pbt::r#gen::Gen<Annotation> {
    let kind = r#gen::constant_from([Kind::Highlight, Kind::Bookmark]);
    let style = r#gen::constant_from([Style::Highlight, Style::Underline, Style::Strikethrough]);
    let color = r#gen::constant_from([Color::Yellow, Color::Orange, Color::Blue, Color::Pink, Color::Green]);
    let note: r#gen::Gen<Option<String>> = r#gen::frequency([
        (1, r#gen::constant(None::<String>)),
        (3, r#gen::constant_from(["", "x", "a note", "  spaced  ", "Привет"]).map(|s| Some(s.to_owned()))),
    ]);
    let provenance: r#gen::Gen<Option<Provenance>> = r#gen::frequency([
        (2, r#gen::constant(None::<Provenance>)),
        (
            3,
            r#gen::constant_from(["import-a", "entry-1", ""])
                .map(|e| Some(Provenance { source: "sample".to_owned(), entry: e.to_owned() })),
        ),
    ]);
    let range =
        r#gen::tuple((r#gen::constant_from(["a", "/p/text().0", ""]), r#gen::constant_from(["b", "", "/p/text().9"])))
            .map(|(s, e)| TextRange { start: Position(s.to_owned()), end: Position(e.to_owned()) });
    let t1 = r#gen::tuple((kind, style, color, note, provenance));
    let t2 = r#gen::tuple((
        r#gen::constant_from(["", "content"]),
        r#gen::constant_from(["", "a quote", "say \"hi\"", "line1\nline2", "Привет!"]),
        range,
        r#gen::constant_from(["a", "import-x1", "x-1", "A9-"]),
        r#gen::constant_from(["2026-11-15", ""]),
        r#gen::constant_from(["Chapter", ""]),
    ));
    r#gen::tuple((t1, t2)).map(
        |((kind, style, color, note, provenance), (fingerprint, quotation, range, id, created, chapter))| Annotation {
            version: 1,
            kind,
            style,
            color,
            id: id.to_owned(),
            book: "book".to_owned(),
            fingerprint: fingerprint.to_owned(),
            range,
            quotation: quotation.to_owned(),
            created: created.to_owned(),
            chapter: chapter.to_owned(),
            note,
            provenance,
            audio_ms: None,
            audio_track: None,
            audio_file: None,
        },
    )
}

/// Op sequence over one book's collection. `Commit(true)` injects a manifest
/// failure. Sequences stay at ≤10 ops over a four-id pool.
#[derive(Clone, Debug)]
enum Op {
    Add(u32),
    Replace(u32),
    Remove(u32),
    Commit(bool),
    Reopen,
}

/// Visibility is atomic: whatever the ops did in memory, `load` returns the
/// last committed set exactly — manifest order, record bytes, tombstones —
/// and a failed commit changes nothing on disk that is visible. `sources`
/// never shrinks across the whole sequence.
#[tear_pbt::test]
fn commit_visibility_is_atomic_and_sources_never_shrink() {
    use tear_pbt::prelude::*;

    let add = r#gen::u32_range(0..=3).map(Op::Add);
    let replace = r#gen::u32_range(0..=3).map(Op::Replace);
    let remove = r#gen::u32_range(0..=3).map(Op::Remove);
    let commit = r#gen::frequency([(2, r#gen::constant(false)), (1, r#gen::constant(true))]).map(Op::Commit);
    let reopen = r#gen::constant(Op::Reopen);
    let ops = r#gen::vec(r#gen::frequency([(3, add), (2, replace), (2, remove), (3, commit), (1, reopen)]), 0..=10);

    tear_pbt::property(ops, |cx, ops| {
        let _ = cx;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let mut live = Collection::load(&store, "book").unwrap();
        // Model: working ids, and the last committed snapshot.
        let mut ids: Vec<String> = Vec::new();
        let (mut snap_ids, mut snap_bytes, mut snap_sources) = disk_state(&store);
        let mut ever_sources = snap_sources.clone();

        for (step, op) in ops.iter().enumerate() {
            match op {
                Op::Add(slot) => {
                    let id = ["a", "b", "c", "d"][*slot as usize];
                    if !ids.iter().any(|i| i == id) {
                        live.add(record(id));
                        ids.push(id.to_owned());
                    }
                }
                Op::Replace(which) => {
                    if !ids.is_empty() {
                        let old = ids[*which as usize % ids.len()].clone();
                        let current = live.records.iter().find(|a| a.id == old).unwrap().clone();
                        let edited = current.with_note(Some(format!("step-{step}")));
                        prop_assert!(live.replace(&old, edited.clone()), "replace of live {old} refused");
                        for id in ids.iter_mut().filter(|i| **i == old) {
                            *id = edited.id.clone();
                        }
                    }
                }
                Op::Remove(which) => {
                    if !ids.is_empty() {
                        let id = ids[*which as usize % ids.len()].clone();
                        live.remove(&id);
                        ids.retain(|i| i != &id);
                    }
                }
                Op::Commit(inject_failure) => {
                    if *inject_failure {
                        block_manifest(&store);
                    }
                    let result = live.commit(&store, "book");
                    if *inject_failure {
                        prop_assert!(result.is_err(), "blocked manifest commit succeeded at step {step}");
                        unblock_manifest(&store);
                    } else {
                        prop_assert!(result.is_ok(), "commit failed at step {step}: {:?}", result.err());
                        snap_ids = ids.clone();
                        snap_bytes = live.records.iter().map(|a| (a.id.clone(), bytes_of(a))).collect();
                        snap_sources = live.manifest.sources.clone();
                        prop_assert!(
                            ever_sources.is_subset(&snap_sources),
                            "sources shrank at step {step}: {ever_sources:?} not in {snap_sources:?}"
                        );
                        ever_sources = snap_sources.clone();
                    }
                    // At every commit boundary the disk shows exactly the
                    // last committed set, successful or not.
                    let (disk_ids, disk_bytes, disk_sources) = disk_state(&store);
                    prop_assert_eq!(disk_ids, snap_ids, "manifest order diverged at step {step}");
                    prop_assert_eq!(disk_sources, snap_sources, "disk sources diverged at step {step}");
                    for (id, bytes) in &disk_bytes {
                        prop_assert_eq!(bytes, &snap_bytes[id], "record {id} bytes diverged at step {step}");
                    }
                }
                Op::Reopen => {
                    live = Collection::load(&store, "book").unwrap();
                    ids = snap_ids.clone();
                    prop_assert_eq!(live.manifest.records, ids, "reopen kept uncommitted state at step {step}");
                    prop_assert_eq!(live.manifest.sources, snap_sources, "reopen lost tombstones at step {step}");
                }
            }
            prop_assert_eq!(live.manifest.records, ids, "working manifest diverged at step {step}");
        }

        let (disk_ids, _, disk_sources) = disk_state(&store);
        prop_assert_eq!(disk_ids, snap_ids, "final disk state is not the last commit");
        prop_assert_eq!(disk_sources, snap_sources, "final disk sources are not the last commit");
    })
    // Every write is flushed to the disk, which can exceed the time limits on CI's Windows.
    .slow_case_ms(if cfg!(windows) { None } else { Some(2000) })
    .total_generation_timeout_ms(if cfg!(windows) { None } else { Some(30_000) })
    .check();
}

/// Encode is a fixed point: `encode(decode(encode(a))) == encode(a)`, and the
/// decoded record keeps every field. This is what makes commit's byte
/// comparison against existing files meaningful.
#[tear_pbt::test]
fn record_bytes_round_trip_to_a_fixed_point() {
    use tear_pbt::prelude::*;

    tear_pbt::property(annotation_gen(), |cx, a| {
        let _ = cx;
        let bytes = serde_json::to_vec(&a).unwrap();
        let back: Annotation = serde_json::from_slice(&bytes).unwrap();
        prop_assert_eq!(serde_json::to_vec(&back).unwrap(), bytes, "bytes not a fixed point for {a:?}");
        prop_assert_eq!(back.kind, a.kind, "kind changed");
        prop_assert_eq!(back.style, a.style, "style changed");
        prop_assert_eq!(back.color, a.color, "color changed");
        prop_assert_eq!(back.note, a.note, "note changed");
        prop_assert_eq!(back.id, a.id, "id changed");
        prop_assert_eq!(back.quotation, a.quotation, "quotation changed");
        prop_assert_eq!(back.fingerprint, a.fingerprint, "fingerprint changed");
        let (bp, ap) = (
            back.provenance.as_ref().map(|p| (p.source.as_str(), p.entry.as_str())),
            a.provenance.as_ref().map(|p| (p.source.as_str(), p.entry.as_str())),
        );
        prop_assert_eq!(bp, ap, "provenance changed");
    })
    .check();
}

/// `placed` is deterministic and preserves everything but range, quotation
/// and fingerprint: same input, same id, same bytes.
#[tear_pbt::test]
fn placed_is_deterministic_and_preserves_the_record() {
    use tear_pbt::prelude::*;

    let opening = r#gen::tuple((
        r#gen::tuple((r#gen::constant_from(["a", "/p/text().0", ""]), r#gen::constant_from(["b", "", "/p/text().9"])))
            .map(|(s, e)| TextRange { start: Position(s.to_owned()), end: Position(e.to_owned()) }),
        r#gen::constant_from(["", "opening words", "Привет"]),
    ))
    .map(|(range, text)| Opening { range, text: text.to_owned(), offset: None });
    let inputs = r#gen::tuple((annotation_gen(), opening, r#gen::constant_from(["", "fp1", "content"])));

    tear_pbt::property(inputs, |cx, (base, opening, fingerprint)| {
        let _ = cx;
        let one = base.placed(opening.clone(), fingerprint);
        let two = base.placed(opening.clone(), fingerprint);
        prop_assert_eq!(one.id, two.id, "placed id not deterministic");
        prop_assert_eq!(bytes_of(&one), bytes_of(&two), "placed bytes not deterministic");
        prop_assert_ne!(one.id, base.id, "placed kept the bulk-import id");
        prop_assert_eq!(one.range, opening.range, "range not replaced");
        prop_assert_eq!(one.quotation, opening.text, "quotation not replaced");
        prop_assert_eq!(one.fingerprint, fingerprint, "fingerprint not set");
        prop_assert_eq!(one.kind, base.kind, "kind changed");
        prop_assert_eq!(one.book, base.book, "book changed");
        prop_assert_eq!(one.note, base.note, "note changed");
        prop_assert_eq!(one.chapter, base.chapter, "chapter changed");
        prop_assert_eq!(one.created, base.created, "created changed");
        let (op, bp) = (
            one.provenance.as_ref().map(|p| (p.source.as_str(), p.entry.as_str())),
            base.provenance.as_ref().map(|p| (p.source.as_str(), p.entry.as_str())),
        );
        prop_assert_eq!(op, bp, "provenance changed");
        if !fingerprint.is_empty() && base.kind == Kind::Bookmark {
            prop_assert!(!one.awaits_opening(), "placed bookmark still awaits opening");
        }
    })
    .check();
}

/// Committing an id whose existing file differs by one field errors before
/// any sibling record is written, and preserves the existing file — the
/// documented "annotation ID collision; existing record preserved" rule.
#[tear_pbt::test]
fn byte_colliding_commit_errors_before_writing_siblings() {
    use tear_pbt::prelude::*;

    let inputs = r#gen::tuple((
        r#gen::u32_range(0..=5), // which field mutates
        r#gen::u32_range(0..=1), // which committed record mutates
    ));

    tear_pbt::property(inputs, |cx, (mutation, which)| {
        let _ = cx;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let mut c = Collection::load(&store, "book").unwrap();
        c.add(record("base"));
        c.add(record("other"));
        c.commit(&store, "book").unwrap();
        let committed: HashMap<String, Vec<u8>> = ["base", "other"]
            .iter()
            .map(|id| (id.to_string(), std::fs::read(store.annotation_dir().join(format!("{id}.json"))).unwrap()))
            .collect();

        let mut mutated = Collection::load(&store, "book").unwrap();
        let target = &mut mutated.records[which as usize];
        match mutation {
            0 => target.quotation.push('!'),
            1 => target.chapter.push('!'),
            2 => target.note = None,
            3 => target.style = if target.style == Style::default() { Style::Underline } else { Style::default() },
            4 => target.range.start.0.push('!'),
            _ => target.created.push('!'),
        }
        prop_assert_ne!(
            bytes_of(&mutated.records[which as usize]),
            committed[&mutated.records[which as usize].id.clone()]
        );
        mutated.add(record("sib-a"));
        mutated.add(record("sib-b"));
        let err = mutated.commit(&store, "book").unwrap_err();
        prop_assert!(
            err.to_string().contains("annotation ID collision; existing record preserved"),
            "wrong error: {err:#}"
        );
        for (id, bytes) in &committed {
            prop_assert_eq!(
                &std::fs::read(store.annotation_dir().join(format!("{id}.json"))).unwrap(),
                bytes,
                "existing record {id} was rewritten"
            );
        }
        prop_assert!(!store.annotation_dir().join("sib-a.json").exists(), "sibling sib-a was written");
        prop_assert!(!store.annotation_dir().join("sib-b.json").exists(), "sibling sib-b was written");
        let loaded = Collection::load(&store, "book").unwrap();
        prop_assert_eq!(loaded.manifest.records, ["base", "other"], "failed commit became visible");
    })
    // Every write is flushed to the disk, which can exceed the time limits on CI's Windows.
    .slow_case_ms(if cfg!(windows) { None } else { Some(2000) })
    .total_generation_timeout_ms(if cfg!(windows) { None } else { Some(30_000) })
    .check();
}

/// A failed manifest swap leaves the new record files identical on disk, and
/// the retry commits recognizing them without rewriting: no second batch
/// sync, and the files' bytes are the records' bytes.
#[tear_pbt::test]
fn retry_after_failed_manifest_swap_rewrites_nothing() {
    use tear_pbt::prelude::*;

    let pairs = r#gen::constant_from([("a1", "a2"), ("b1", "b2"), ("c1", "c2")]);

    tear_pbt::property(pairs, |cx, (first, second)| {
        let _ = cx;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let mut c = Collection::load(&store, "book").unwrap();
        c.add(record("base"));
        c.commit(&store, "book").unwrap();

        block_manifest(&store);
        c.add(record(first));
        c.add(record(second));
        prop_assert!(c.commit(&store, "book").is_err(), "blocked commit succeeded");
        unblock_manifest(&store);

        let before = crate::store::batch_sync_count();
        c.commit(&store, "book").unwrap();
        prop_assert_eq!(crate::store::batch_sync_count(), before, "retry rewrote records already identical on disk");
        let loaded = Collection::load(&store, "book").unwrap();
        prop_assert_eq!(loaded.manifest.records, ["base", first, second]);
        for id in [first, second] {
            prop_assert_eq!(
                std::fs::read(store.annotation_dir().join(format!("{id}.json"))).unwrap(),
                bytes_of(&record(id)),
                "record {id} bytes changed on retry"
            );
        }
    })
    // Every write is flushed to the disk, which can exceed the time limits on CI's Windows.
    .slow_case_ms(if cfg!(windows) { None } else { Some(2000) })
    .total_generation_timeout_ms(if cfg!(windows) { None } else { Some(30_000) })
    .check();
}

/// Import accounting: every entry is a record, a duplicate or unsupported,
/// exactly once; a second import knowing the first's sources finds nothing
/// new, and the same sources also stop a collection that took the records.
#[tear_pbt::test]
fn import_accounting_and_idempotent_reimport() {
    use tear_pbt::prelude::*;

    let strings = |pairs: &[(&str, &str)]| {
        pairs.iter().map(|(k, v)| (k.to_string(), Value::String(v.to_string()))).collect::<BTreeMap<_, _>>()
    };
    let highlight = r#gen::tuple((
        r#gen::constant_from(["lighten", "underscore", "strikeout", "unknown"]),
        r#gen::constant_from(["", "orange", "red", "blue", "teal"]),
        r#gen::constant_from(["Quote A", "Quote B", "Привет!"]),
        r#gen::u32_range(0..=2), // which field an incomplete entry drops
        r#gen::constant_from(["", "note text"]),
    ))
    .map(move |(drawer, color, text, drop, note)| {
        let mut e = strings(&[
            ("drawer", drawer),
            ("pos0", "/p/text().0"),
            ("pos1", "/p/text().9"),
            ("text", text),
            ("color", color),
            ("note", note),
            ("chapter", "One"),
            ("datetime", "2026-11-15 12:00:00"),
        ]);
        match drop {
            0 => {
                e.remove("pos0");
            }
            1 => {
                e.remove("pos1");
            }
            _ => {}
        }
        if drop == 2 {
            e.insert("text".to_owned(), Value::String(String::new()));
        }
        Value::Table(e)
    });
    let bookmark = r#gen::tuple((
        r#gen::u32_range(0..=2), // 2 = no page: unsupported
        r#gen::constant_from(["", "Come back"]),
    ))
    .map(move |(variant, note)| {
        let mut e = strings(&[("text", "in Two"), ("chapter", "Two"), ("note", note)]);
        if variant != 2 {
            e.insert("page".to_owned(), Value::String("/body/p[3]/text().0".to_owned()));
        }
        Value::Table(e)
    });
    let junk = r#gen::constant_from([Value::String("junk".to_owned()), Value::Scalar("7".to_owned())]);
    let entries = r#gen::vec(r#gen::frequency([(5, highlight), (2, bookmark), (1, junk)]), 0..=7);

    tear_pbt::property(entries, |cx, entries| {
        let _ = cx;
        let n = entries.len();
        let table: BTreeMap<String, Value> =
            entries.iter().cloned().enumerate().map(|(i, v)| (format!("e{i:02}"), v)).collect();
        let import = |known: &BTreeSet<String>| records("book", "content", "sample", &table, known, &|| false).unwrap();
        let accounted = |p: &Preview| p.records.len() + p.duplicates + p.unsupported == n;

        let first = import(&BTreeSet::new());
        prop_assert!(accounted(&first), "first import accounting: {first:?} over {n} entries");
        let known: BTreeSet<String> =
            first.records.iter().map(|a| a.provenance.as_ref().unwrap().entry.clone()).collect();
        for a in &first.records {
            prop_assert_eq!(a.id, format!("import-{}", a.provenance.as_ref().unwrap().entry), "record id");
            prop_assert_eq!(a.provenance.as_ref().unwrap().source, "sample", "provenance source");
        }

        // Second import with everything known: nothing new, same unsupported
        // set, restyles only for known non-default entries.
        let second = import(&known);
        prop_assert!(accounted(&second), "second import accounting: {second:?} over {n} entries");
        prop_assert_eq!(second.records.len(), 0, "re-import produced new records");
        prop_assert_eq!(second.unsupported, first.unsupported, "unsupported set changed");
        for r in &second.restyles {
            prop_assert!(known.contains(&r.entry), "restyle for unknown entry {}", r.entry);
            prop_assert_ne!((r.style, r.color), (Style::default(), Color::default()), "plain restyle");
        }

        // The same table with nothing known reproduces the first import.
        let third = import(&BTreeSet::new());
        prop_assert_eq!(third.duplicates, first.duplicates, "empty-known duplicates changed");
        prop_assert_eq!(
            third.records.iter().map(bytes_of).collect::<Vec<_>>(),
            first.records.iter().map(bytes_of).collect::<Vec<_>>(),
            "empty-known re-import differs"
        );

        // A collection that took the records knows their sources too.
        let mut collection = Collection::default();
        for a in &first.records {
            collection.add(a.clone());
        }
        prop_assert_eq!(collection.manifest.sources, known, "collection sources");
        let fourth = import(&collection.manifest.sources);
        prop_assert_eq!(fourth.records.len(), 0, "import against collection sources produced records");
        prop_assert!(accounted(&fourth), "fourth import accounting");
    })
    .check();
}
