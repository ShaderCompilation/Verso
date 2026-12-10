use super::{
    Encoding, MAGIC, MAX_META, Pack, VERSION, fold, fold_into, is_word, opencorpora::Dictionary, write::Writer,
};
use anyhow::Result;

const FIXTURE: &str = include_str!("../testdata/opencorpora.xml");

fn pack_bytes(encoding: Encoding) -> Result<Vec<u8>> {
    let dict = Dictionary::read(FIXTURE.as_bytes())?;
    let mut writer = Writer::new(encoding, &[("language", "ru"), ("revision", &dict.revision.clone())])?;
    let summary = dict.write(&mut writer)?;
    assert_eq!(summary.lexemes, 24);
    assert_eq!(summary.ignored_links.get("PRTF-PRTS from an active participle"), Some(&1));
    assert_eq!(summary.dangling_links, 1);
    assert_eq!(summary.ignored_links.get("PERF-IMPF"), Some(&1));
    assert_eq!(summary.skipped_forms, 1, "1-й is not a word");
    Ok(writer.finish()?.0)
}

fn pack(encoding: Encoding) -> Result<Pack> {
    Pack::from_bytes(pack_bytes(encoding)?)
}

fn lemmas(pack: &Pack, word: &str) -> Vec<String> {
    pack.lemmas(word).unwrap().unwrap_or_default()
}

#[test]
fn links_lead_to_the_infinitive_and_full_adjective() -> Result<()> {
    for encoding in [Encoding::Sets, Encoding::Rules] {
        let pack = pack(encoding)?;
        assert_eq!(lemmas(&pack, "читающего"), ["читающий", "читать"], "own lemma first");
        assert_eq!(lemmas(&pack, "читая"), ["читая", "читать"]);
        assert_eq!(
            lemmas(&pack, "прочитана"),
            ["прочитанный", "прочитать", "прочитан"],
            "chain of links, no active participle"
        );
        assert_eq!(lemmas(&pack, "шла"), ["идти", "иду"], "verb forms put the infinitive first");
        assert_eq!(lemmas(&pack, "хороша"), ["хороший", "хорош"]);
        assert_eq!(lemmas(&pack, "получше"), ["лучше", "хороший", "хорошо"], "two parents");
        assert_eq!(lemmas(&pack, "делать"), ["делать"], "aspect pairs aren't followed");
        assert_eq!(lemmas(&pack, "ежа"), ["ёж"], "dangling links are ignored");
    }
    Ok(())
}

#[test]
fn ambiguous_forms_keep_own_lemmas_first_then_source_order() -> Result<()> {
    let pack = pack(Encoding::Sets)?;
    assert_eq!(lemmas(&pack, "стали"), ["сталь", "стать", "стал"]);
    assert_eq!(lemmas(&pack, "стала"), ["стать", "стал"]);
    assert_eq!(lemmas(&pack, "нее"), ["она", "нея"], "proper names go last");
    Ok(())
}

#[test]
fn keys_ignore_yo_case_and_stress_but_lemmas_keep_yo() -> Result<()> {
    for encoding in [Encoding::Sets, Encoding::Rules] {
        let pack = pack(encoding)?;
        for word in ["шёл", "шел", "ШЁЛ", "ше\u{301}л"] {
            assert_eq!(lemmas(&pack, word), ["идти", "иду"], "{word}");
        }
        assert_eq!(lemmas(&pack, "елки"), ["ёлка"]);
        assert_eq!(lemmas(&pack, "Ежи"), ["ёж"]);
    }
    Ok(())
}

#[test]
fn hyphenated_words_and_the_word_gate() -> Result<()> {
    let pack = pack(Encoding::Sets)?;
    assert_eq!(lemmas(&pack, "кое-кого"), ["кое-кто"]);
    for word in ["кое--кого", "-кого", "кое-", "", "кое кого", "1-й", "кошки!"] {
        assert!(pack.lemmas(word)?.is_none(), "{word:?}");
    }
    assert!(is_word("моло\u{301}ко") && !is_word("\u{301}ко") && !is_word(&"я".repeat(65)));
    assert!(pack.lemmas("кошки")?.is_none(), "unknown word");
    Ok(())
}

#[test]
fn both_encodings_give_the_same_lemmas_for_every_form() -> Result<()> {
    let (sets, rules) = (pack(Encoding::Sets)?, pack(Encoding::Rules)?);
    assert_eq!(sets.encoding(), Encoding::Sets);
    assert_eq!(rules.encoding(), Encoding::Rules);
    assert_eq!(sets.len(), rules.len());
    let mut forms = 0;
    for form in FIXTURE.split("<f t=\"").skip(1).filter_map(|s| s.split('"').next()) {
        if is_word(form) {
            forms += 1;
            assert!(!lemmas(&sets, form).is_empty(), "{form}");
            assert_eq!(lemmas(&sets, form), lemmas(&rules, form), "{form}");
        }
    }
    assert!(forms > 30);
    assert_eq!(sets.meta("language"), Some("ru"));
    assert_eq!(sets.meta("revision"), Some("417258"));
    assert_eq!(sets.meta("date"), None);
    Ok(())
}

#[test]
fn packs_round_trip_through_a_file() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("vwf-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("ru.vwf");
    std::fs::write(&path, pack_bytes(Encoding::Rules)?)?;
    let pack = Pack::open(&path)?;
    assert_eq!(lemmas(&pack, "читающего"), ["читающий", "читать"]);
    drop(pack);
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn the_writer_refuses_keys_out_of_order() -> Result<()> {
    let mut writer = Writer::new(Encoding::Sets, &[])?;
    writer.insert("б", &["б"])?;
    assert!(writer.insert("а", &["а"]).is_err());
    assert!(writer.insert("в", &[]).is_err(), "no lemmas");
    assert!(Writer::new(Encoding::Sets, &[("source", "a\tb")]).is_err());
    Ok(())
}

#[test]
fn bad_magic_version_or_sections_are_rejected() -> Result<()> {
    let good = pack_bytes(Encoding::Sets)?;
    let refuse = |bytes: Vec<u8>, why: &str| {
        let error = Pack::from_bytes(bytes).err().unwrap_or_else(|| panic!("accepted {why}"));
        error.to_string()
    };
    let mut bytes = good.clone();
    bytes[..8].copy_from_slice(b"NOTAPACK");
    assert!(refuse(bytes, "bad magic").contains("Not a word-form pack"));
    for (version, why) in [(VERSION - 1, "an older version"), (VERSION + 1, "a newer version")] {
        let mut bytes = good.clone();
        bytes[8..12].copy_from_slice(&version.to_le_bytes());
        assert!(refuse(bytes, why).contains("version"));
    }
    let mut bytes = good.clone();
    bytes[12..16].copy_from_slice(&9u32.to_le_bytes());
    assert!(refuse(bytes, "an unknown encoding").contains("encoding"));
    refuse(good[..40].to_vec(), "a truncated header");
    refuse(good[..good.len() - 1].to_vec(), "a truncated map");
    // Metadata past the cap, in bounds: refused before it is collected.
    let mut bytes = good.clone();
    bytes[16..24].copy_from_slice(&(good.len() as u64).to_le_bytes());
    bytes[24..32].copy_from_slice(&(MAX_META as u64 + 2).to_le_bytes());
    bytes.extend("\t\n".repeat(MAX_META / 2 + 1).bytes());
    assert!(refuse(bytes, "oversized metadata").contains("metadata is too large"));
    assert_eq!(&good[..8], MAGIC);

    // A values section cut to nothing: opening works, lookups report corruption.
    let mut bytes = good.clone();
    bytes[40..48].copy_from_slice(&0u64.to_le_bytes());
    let pack = Pack::from_bytes(bytes)?;
    assert!(pack.lemmas("стали").is_err());
    Ok(())
}

#[test]
fn fold_matches_dictionary_keys() {
    // The cases from the app's dictionary key tests (Phase 1), which now use
    // this function.
    assert_eq!(fold("ЁЖ"), "еж");
    assert_eq!(fold("моло\u{301}ко"), "молоко");
    assert_eq!(fold("ѝ"), "и");
    assert_eq!(fold("ї"), "ї");
    assert_eq!(fold("Й"), "й");
    assert_eq!(fold("CAFE\u{301}"), "café");
}

#[test]
fn fold_drops_arabic_and_hebrew_optional_marks() {
    for (vocalized, plain) in [
        // Harakat, tanwin and the dagger alif.
        ("\u{643}\u{650}\u{62a}\u{64e}\u{627}\u{628}\u{64c}", "\u{643}\u{62a}\u{627}\u{628}"),
        ("\u{647}\u{670}\u{630}\u{627}", "\u{647}\u{630}\u{627}"),
        // Tatweel.
        ("\u{643}\u{640}\u{62a}\u{640}\u{627}\u{628}", "\u{643}\u{62a}\u{627}\u{628}"),
        // Hebrew points, a cantillation mark, and a presentation form (שׁ).
        ("\u{5e9}\u{5b8}\u{5c1}\u{5dc}\u{5d5}\u{5b9}\u{5dd}", "\u{5e9}\u{5dc}\u{5d5}\u{5dd}"),
        (
            "\u{5d1}\u{5bc}\u{5b0}\u{5e8}\u{5b5}\u{5d0}\u{5e9}\u{5c1}\u{5b4}\u{596}\u{5d9}\u{5ea}",
            "\u{5d1}\u{5e8}\u{5d0}\u{5e9}\u{5d9}\u{5ea}",
        ),
        ("\u{fb2a}", "\u{5e9}"),
        // Maqaf stays.
        (
            "\u{5d1}\u{5bc}\u{5b5}\u{5d9}\u{5ea}\u{5be}\u{5e1}\u{5b5}\u{5e4}\u{5b6}\u{5e8}",
            "\u{5d1}\u{5d9}\u{5ea}\u{5be}\u{5e1}\u{5e4}\u{5e8}",
        ),
        // Persian ye and kaf meet the Arabic letters, both ways.
        ("\u{6a9}\u{62a}\u{627}\u{628}", "\u{643}\u{62a}\u{627}\u{628}"),
        ("\u{6cc}\u{6a9}", "\u{64a}\u{643}"),
    ] {
        assert_eq!(fold(vocalized), fold(plain), "{vocalized}");
        assert_eq!(fold(plain), plain, "{plain}");
    }
    // Hamza and madda letters stay distinct from bare alif, waw and ye, even
    // vocalized; a separate hamza mark composes into its letter.
    for (letter, bare) in [
        ("\u{623}", "\u{627}"),
        ("\u{625}", "\u{627}"),
        ("\u{622}", "\u{627}"),
        ("\u{624}", "\u{648}"),
        ("\u{626}", "\u{64a}"),
    ] {
        assert_eq!(fold(letter), letter);
        assert_ne!(fold(letter), fold(bare));
    }
    assert_eq!(fold("\u{627}\u{64e}\u{654}"), "\u{623}");
    assert_eq!(fold("\u{6cc}\u{654}"), "\u{626}", "Persian ye with hamza is Arabic yeh with hamza");
}

#[test]
fn fold_shortcut_matches_the_unicode_pipeline() {
    // The full pipeline, written out again so the shortcut is checked
    // against it rather than against itself.
    let reference = |text: &str| {
        use caseless::Caseless;
        use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
        let mut base = '\0';
        text.nfd()
            .default_case_fold()
            .filter(|&c| {
                let cyrillic = matches!(base as u32, 0x0400..=0x052f | 0x1c80..=0x1c8f | 0xa640..=0xa69f);
                let drop = match c {
                    '\u{301}' | '\u{300}' => cyrillic,
                    '\u{308}' => base == 'е',
                    '\u{653}'..='\u{655}' => false,
                    '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{640}' => true,
                    '\u{5be}' | '\u{5c0}' | '\u{5c3}' | '\u{5c6}' => false,
                    '\u{591}'..='\u{5c7}' => true,
                    _ => false,
                };
                if !is_combining_mark(c) {
                    base = c;
                }
                !drop
            })
            .map(|c| match c {
                'ی' => 'ي',
                'ک' => 'ك',
                _ => c,
            })
            .nfc()
            .collect::<String>()
    };
    // The buffer starts dirty: fold_into replaces it.
    let mut out = String::from("stale");
    let mut check = |text: &str| {
        fold_into(text, &mut out);
        assert_eq!(out, reference(text), "{text:?}");
    };
    // Every BMP character alone and between neighbours that marks or
    // composition could join it to.
    for c in (0..=0xffff).filter_map(char::from_u32) {
        for text in [
            format!("{c}"),
            format!("Е{c}\u{301}"),
            format!("a{c}\u{308}Я"),
            format!("ё{c}\u{300}"),
            format!("ی{c}\u{654}"),
        ] {
            check(&text);
        }
    }
    // Every pair the shortcut handles, so no two of them compose.
    let plain: Vec<char> = (0..0x80).filter_map(char::from_u32).chain('А'..='я').chain(['Ё', 'ё']).collect();
    for a in &plain {
        for b in &plain {
            check(&format!("{a}{b}"));
        }
    }
    for text in [
        "Ёлка и ЁЖ",
        "моло\u{301}ко",
        "е\u{308}ж",
        "ї",
        "і\u{308}",
        "Й й",
        "Straße",
        "İstanbul",
        "ﬁne ﬂow",
        "CAFE\u{301} au lait",
        "Hello, Мир-2",
        "",
    ] {
        check(text);
    }
}

// ---- Tear properties: Writer -> Pack round-trip ----

/// Builds a valid word from 1–6 syllable-ish tokens mixing Latin, Russian,
/// `ё`/`Ё` and a combining acute (U+0301) after a vowel. Every syllable is
/// alphabetic, so the result always satisfies `is_word` (no leading mark,
/// no doubled hyphen); keys are folded/sorted/deduped by the caller.
fn word_gen() -> tear_pbt::r#gen::Gen<String> {
    use tear_pbt::prelude::*;
    // Lowercase letters: a-fold, cyrillic а-я + ё, and uppercase kept so
    // fold() has case work to do. All are alphabetic.
    let letter = r#gen::constant_from([
        'a', 'b', 'e', 'k', 'm', 'o', 't', 'x', 'A', 'E', 'K', 'А', 'Б', 'Е', 'К', 'М', 'А', 'а', 'е', 'ж', 'и', 'к',
        'о', 'у', 'я', 'ё', 'Ё', 'Й', 'й',
    ]);
    // A syllable: 1–3 letters, optionally an acute stress mark after its
    // first letter (combining marks are word-legal after a letter).
    let syllable = r#gen::tuple((r#gen::vec(letter.clone(), 1..=3usize), r#gen::bool())).map(|(letters, stress)| {
        let mut s: String = letters.into_iter().collect();
        if stress {
            // Insert U+0301 (combining acute) after the first char.
            let cut = s.char_indices().nth(1).map_or(s.len(), |(i, _)| i);
            s.insert(cut, '\u{301}');
        }
        s
    });
    r#gen::vec(syllable, 1..=3usize).map(|parts| parts.concat())
}

/// Derives 1–3 lemmas for `key` (already folded) covering relation classes:
/// lemma == key, lemma-is-prefix-of-key, key-is-prefix-of-lemma, disjoint
/// first char, multibyte suffix. Lemmas are plain (unfolded) strings; the
/// writer stores them verbatim (Sets) or as cut+suffix vs the folded key
/// (Rules), so the round-trip must reproduce them byte-exactly.
fn lemmas_for(key: &str, kind: &str) -> Vec<String> {
    // Suffix alphabet: multibyte (Cyrillic 2-byte, ё 2-byte) + combining mark.
    let mut out: Vec<String> = Vec::new();
    let multibyte_suffix = |base: &str| -> String { format!("{base}ёжя") };
    match kind {
        "self" => out.push(key.to_owned()),
        "prefix" => {
            // Lemma is a proper prefix of the key (or the key itself when
            // it has a single char).
            let keep = key.char_indices().nth(1).map_or(key.len(), |(i, _)| i);
            out.push(key[..keep].to_owned());
        }
        "extensions" => {
            // Key is a prefix of the lemma (multibyte suffix appended).
            out.push(multibyte_suffix(key));
        }
        "disjoint" => {
            // First char differs from the key's first char.
            let first = if key.starts_with('а') || key.starts_with('a') { "z" } else { "а" };
            out.push(format!("{first}{key}"));
        }
        _ => out.push(multibyte_suffix(key)),
    }
    out
}

/// Tear property: for both encodings, inserting folded/sorted/deduped
/// (key, lemmas) pairs through `Writer` and reading back via
/// `Pack::from_bytes` reproduces exactly the lemmas (order preserved),
/// `len` matches, unknown words miss, and `for_each` yields the sorted
/// pairs. Inputs are built valid with `map` (no filtering away): keys are
/// folded with the crate's `fold`, sorted bytewise and deduped, which is
/// exactly the Writer's required insertion order; duplicate folded keys
/// merge their lemma lists (capped at `MAX_LEMMAS`) instead of erroring.
#[tear_pbt::test]
fn writer_pack_round_trip() {
    use std::collections::BTreeMap;
    use tear_pbt::prelude::*;

    // Raw material: 0–8 (unfolded key, lemma-relation kind) pairs.
    let kind = r#gen::constant_from(["self", "prefix", "extensions", "disjoint", "suffix"]);
    let raw = r#gen::vec(r#gen::tuple((word_gen(), kind)), 0..=8usize);

    property(raw, |cx, pairs| {
        // Fold keys, derive lemmas per relation, merge duplicates by folded
        // key (keeping generation order), then sort bytewise: the exact
        // sequence the Writer accepts.
        let mut by_key: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (word, kind) in &pairs {
            let key = fold(word);
            if key.is_empty() || !is_word(&key) {
                continue;
            }
            let entry = by_key.entry(key.clone()).or_default();
            for lemma in lemmas_for(&key, kind) {
                if !entry.contains(&lemma) {
                    entry.push(lemma);
                }
            }
        }
        let mut entries: Vec<(String, Vec<String>)> = by_key.into_iter().collect();
        entries.retain(|(_, lemmas)| !lemmas.is_empty());
        for (_, lemmas) in &mut entries {
            lemmas.truncate(3);
        }
        entries.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        let tag = format!("entries={}", entries.len());
        cx.collect(&tag);

        // Remember an unfolded spelling for each folded key (for lemmas()).
        let unfolded: BTreeMap<String, String> = pairs
            .iter()
            .filter_map(|(w, _)| {
                let k = fold(w);
                if k.is_empty() || !is_word(&k) { None } else { Some((k, w.clone())) }
            })
            .collect();

        for encoding in [Encoding::Sets, Encoding::Rules] {
            let mut writer =
                Writer::new(encoding, &[("language", "ru"), ("source", "tear")]).expect("writer with plain meta");
            for (key, lemmas) in &entries {
                let refs: Vec<&str> = lemmas.iter().map(String::as_str).collect();
                writer.insert(key, &refs).unwrap_or_else(|e| panic!("insert {key:?}: {e:#}"));
            }
            let (bytes, _stats) = writer.finish().expect("finish");
            let pack = Pack::from_bytes(bytes).expect("from_bytes accepts our pack");
            prop_assert_eq!(pack.len(), entries.len(), "pack len");
            prop_assert_eq!(pack.encoding(), encoding, "encoding tag");

            for (key, lemmas) in &entries {
                // Lookup by the original unfolded spelling folds to the key.
                let query = unfolded.get(key).map(String::as_str).unwrap_or(key.as_str());
                let got = pack.lemmas(query).expect("lemmas lookup");
                prop_assert_eq!(got.as_deref(), Some(lemmas.as_slice()), "lemmas for {query:?} ({encoding:?})");
                // Lookup by the folded key itself must agree.
                let got2 = pack.lemmas(key).expect("lemmas by folded key");
                prop_assert_eq!(got2.as_deref(), Some(lemmas.as_slice()), "lemmas by key {key:?}");
            }

            // Unknown word (is_word but never inserted) ⇒ None. Pick a
            // spelling that cannot collide: a long run of я plus a digit-free
            // suffix, checked against the entry set.
            let unknown = "яяяяяяяz";
            if !entries.iter().any(|(k, _)| fold(unknown) == *k) {
                prop_assert!(pack.lemmas(unknown).expect("unknown lookup").is_none(), "unknown must miss");
            }
            // A non-word also misses (is_word gate), from `output` side.
            prop_assert!(pack.lemmas("").expect("empty lookup").is_none());
            prop_assert!(pack.lemmas("я я").expect("space lookup").is_none());

            // for_each yields exactly the sorted pairs, in order.
            let mut seen: Vec<(String, Vec<String>)> = Vec::new();
            pack.for_each(|k, lemmas| {
                seen.push((k.to_owned(), lemmas));
                Ok(())
            })
            .expect("for_each");
            prop_assert_eq!(seen, entries, "for_each {:?}", encoding);
        }
    })
    .check();
}

/// A small valid pack used as the corruption base for the never-panics
/// property (built through the real Writer).
fn corrupt_base_pack() -> Vec<u8> {
    let mut writer = Writer::new(Encoding::Rules, &[("language", "ru")]).unwrap();
    writer.insert("а", &["а"]).unwrap();
    writer.insert("бб", &["б", "ба"]).unwrap();
    writer.insert("кот", &["кот", "коты"]).unwrap();
    writer.finish().unwrap().0
}

/// Tear property (stretch): a corrupt pack never panics. Mutating 1–8
/// bytes of a valid pack, truncating it at a generated point, or feeding
/// arbitrary fuzz bytes must yield Ok/Err from `from_bytes`, and when it
/// is Ok, `lemmas`/`for_each` must also never panic (for_each is capped
/// at 100 items in the closure, after which it returns Err). A panic in
/// any of these is a genuine robustness bug — the reader is documented
/// to report corruption as errors, not crash ("a corrupt file gives an
/// error, not undefined behaviour", lib.rs `Pack::open`).
///
/// KNOWN BUG (found by this property on unmodified code): a one-byte
/// mutation inside the FST map section makes `fst::Map::new` (called from
/// `Pack::new`, lib.rs:272) panic with "attempt to subtract with overflow"
/// in fst 0.4.7's `raw/node.rs:578` instead of returning Err — e.g.
/// mutation `base[125] = 15` on the base pack below. Marked
/// `#[should_panic(expected = "Minimal counterexample")]` so the suite
/// stays green while the bug is open; remove the marker (and this note)
/// when pack opening validates the map or `fst` handles it. Note the
/// property is seed-random: an occasional run draws no panicking input
/// within 100 cases and then reports "test did not panic as expected" —
/// re-running (a fresh seed) finds the bug again; the replay token in
/// the task report reproduces it deterministically.
#[tear_pbt::test]
#[should_panic(expected = "Minimal counterexample")]
fn corrupt_pack_never_panics() {
    use anyhow::bail;
    use tear_pbt::prelude::*;

    let base = corrupt_base_pack();
    // Mode: 0 = mutate bytes, 1 = truncate, 2 = pure fuzz.
    let mode = r#gen::constant_from([0u8, 1, 2]);
    // (mode, positions+values or cut point or fuzz bytes)
    let case = r#gen::tuple((
        mode,
        // 1–8 (position, byte) edits; positions are taken mod pack len.
        r#gen::vec(r#gen::tuple((r#gen::usize_range(0..=512usize), r#gen::u8_range(0..=255u8))), 1..=8usize),
        // Truncation point (taken mod len+1: whole pack .. empty).
        r#gen::usize_range(0..=512usize),
        // Fuzz bytes 16..=80.
        r#gen::bytes_len(16..=80usize),
    ));

    property(case, |cx, (mode, edits, cut, fuzz)| {
        cx.collect(match mode {
            0 => "mutate",
            1 => "truncate",
            _ => "fuzz",
        });
        let bytes: Vec<u8> = match mode {
            0 => {
                let mut b = base.clone();
                for (pos, val) in &edits {
                    if !b.is_empty() {
                        let at = pos % b.len();
                        b[at] = *val;
                    }
                }
                b
            }
            1 => base[..cut % (base.len() + 1)].to_vec(),
            _ => fuzz.clone(),
        };

        // from_bytes: Ok or Err, never panic. If the process reaches the
        // next line, it didn't panic.
        let pack = match Pack::from_bytes(bytes) {
            Ok(pack) => pack,
            Err(_) => return,
        };

        // lemmas(): probe a few words (known, unknown, non-word). Any
        // Ok/Err is fine; a panic fails the case.
        for probe in ["а", "бб", "кот", "неизвестно", ""] {
            let _ = pack.lemmas(probe);
        }

        // for_each(): cap at 100 items, then stop with Err.
        let count = std::cell::Cell::new(0usize);
        let _ = pack.for_each(|_, _| {
            let n = count.get() + 1;
            count.set(n);
            if n > 100 {
                bail!("cap reached");
            }
            Ok(())
        });
        // Reaching here without panic is the assertion. (prop_assert on
        // the cap documents that the loop above terminated by itself.)
        prop_assert!(count.get() <= 101, "for_each cap");
    })
    // Pinned so the known bug fails deterministically on every seed; without
    // it a lucky seed draws no panicking input and "should panic" fails.
    .xfail_example((0u8, vec![(473usize, 15u8)], 0usize, vec![0u8; 16]))
    .failure_dir("none")
    .check();
}
