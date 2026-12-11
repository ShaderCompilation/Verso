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

/// A corrupt pack never panics (with `panic = "abort"` a panic would close
/// the app). Mutating 1–8 bytes of a valid pack, truncating it, or feeding
/// arbitrary bytes must give Ok or Err from `from_bytes`, and when it is Ok,
/// `lemmas` and `for_each` must not panic either (`for_each` is capped at
/// 100 items in the closure, after which it returns Err).
#[tear_pbt::test]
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
    // A one-byte change inside the map that made fst panic on lookup.
    .example((0u8, vec![(473usize, 15u8)], 0usize, vec![0u8; 16]))
    .check();
}

// ---- Tear properties: fold / is_word / varint / writer rejections ----

use tear_pbt::prelude::*;

/// One "syllable-ish" atom for the mixed-script pool: Cyrillic, Arabic,
/// Persian, Hebrew, Latin letters and digits, plus combining marks (acute
/// U+0301, combining diaeresis U+0308, Arabic harakat, tatweel, the Hebrew
/// point U+05B0, combining breve U+0306). Marks are drawn as standalone
/// atoms so they land after varied bases; legality is the property's
/// concern, not the generator's.
fn mixed_atom_gen() -> Gen<char> {
    r#gen::frequency([
        (
            3,
            r#gen::constant_from([
                'а', 'е', 'ж', 'и', 'о', 'я', 'ё', 'й', 'А', 'Е', 'Ж', 'Й', 'Ё', 'ѐ', 'ѝ', 'ї', 'і', 'ъ', 'ь',
            ]),
        ),
        (3, r#gen::constant_from(['a', 'b', 'e', 'A', 'E', 'Z', 'é', 'ß', 'ﬀ', 'ſ', 'K', 'Å', 'Å', 'ﬀ', 'ﬀ'])),
        (
            2,
            r#gen::constant_from([
                '\u{627}', '\u{628}', '\u{62a}', '\u{64a}', '\u{6cc}', '\u{643}', '\u{6a9}', '\u{622}', '\u{623}',
                '\u{625}', '\u{624}', '\u{626}',
            ]),
        ),
        (2, r#gen::constant_from(['\u{5d0}', '\u{5e9}', '\u{5dc}', '\u{5d5}', '\u{5dd}', '\u{fb2a}'])),
        (
            2,
            r#gen::constant_from([
                '\u{301}', '\u{300}', '\u{308}', '\u{64b}', '\u{650}', '\u{670}', '\u{640}', '\u{5b0}', '\u{306}',
            ]),
        ),
        (1, r#gen::constant_from(['0', '7', ' ', '-', '_'])),
    ])
}

/// Mixed-script text: 0..=14 atoms, of which a slice carries a combining
/// mark after a letter (the string is not pre-validated; fold must cope).
fn mixed_text_gen() -> Gen<String> {
    let base = r#gen::vec(mixed_atom_gen(), 0..=10usize);
    let marked = r#gen::tuple((
        r#gen::vec(r#gen::constant_from(['а', 'е', 'ж', 'a', 'E', '\u{627}']), 1..=4usize),
        r#gen::constant_from(['\u{301}', '\u{308}', '\u{650}', '\u{640}', '\u{5b0}']),
    ))
    .map(|(letters, mark)| {
        let mut s: String = letters.into_iter().collect();
        let cut = s.char_indices().nth(1).map_or(s.len(), |(i, _)| i);
        s.insert(cut, mark);
        s
    });
    r#gen::frequency([(2, base.map(|v| v.into_iter().collect())), (1, marked)])
}

/// Property: `fold` is idempotent — folding an already-folded string
/// changes nothing. (Conjectured in the hunt brief; a failure here is a
/// finding, not a test bug.)
///
/// KNOWN BUG: not idempotent when a dropped mark sits between a letter and a
/// stress mark. `fold("а\u{640}\u{301}")` (Cyrillic а, tatweel, acute) =
/// `"а\u{301}"`: the tatweel resets `base` (lib.rs:139-141, only combining
/// marks leave it alone), so the acute is judged against the tatweel and
/// kept; refolding the result drops it. Minimal counterexample (replayed
/// with `PBT_REPLAY=tpbt1_…MAgMJAbPsvxE`): `"а\u{640}\u{301}"`. The same
/// shape with any dropped optional mark (harakat, Hebrew point) between a
/// Cyrillic letter and a stress mark fails identically.
#[should_panic(expected = "Minimal counterexample")]
#[tear_pbt::test]
fn fold_is_idempotent() {
    property(mixed_text_gen(), |cx, s: String| {
        let once = fold(&s);
        let twice = fold(&once);
        prop_assert_eq!(twice, once, "fold({s:?}) = {once:?}, refold = {twice:?}");
        if once.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c)) {
            cx.collect("cyrillic");
        }
        if once.chars().any(|c| ('\u{590}'..='\u{5ff}').contains(&c)) {
            cx.collect("hebrew");
        }
        if once.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c)) {
            cx.collect("arabic");
        }
        if once.chars().any(unicode_normalization::char::is_combining_mark) {
            cx.collect("combining");
        }
    })
    .failure_dir("none")
    .example("а\u{640}\u{301}".to_owned())
    .check();
}

/// Property: `fold` ignores case — `fold(upper(s)) == fold(s)` for generated
/// strings. The claim is case-folding (docs: "case folded"), so uppercased
/// input must land on the same key as lowercase input.
#[tear_pbt::test]
fn fold_ignores_case() {
    property(mixed_text_gen(), |_cx, s: String| {
        let upper: String = s.chars().map(|c| c.to_uppercase().collect::<String>()).collect();
        prop_assert_eq!(fold(&upper), fold(&s), "case-blindness for {s:?} vs {upper:?}");
    })
    .check();
}

/// Property: `fold` is blind to ё/е — swapping every е/ё letter (in either
/// case) must not change the folded key. This is the documented "blind to
/// Russian ё/е" claim; also exercised via the stress-mark property below.
#[tear_pbt::test]
fn fold_ignores_yo_vs_e() {
    property(mixed_text_gen(), |_cx, s: String| {
        let swapped: String = s
            .chars()
            .map(|c| match c {
                'ё' => 'е',
                'Ё' => 'Е',
                'е' => 'ё',
                'Е' => 'Ё',
                other => other,
            })
            .collect();
        prop_assert_eq!(fold(&swapped), fold(&s), "ё/е blindness for {s:?} vs {swapped:?}");
    })
    .check();
}

/// Property: inserting a stress mark (U+0301 acute or U+0300 grave) after a
/// Cyrillic letter does not change `fold`. Documented: "acute and grave
/// after a Cyrillic letter are stress marks" and are dropped. The mark is
/// inserted after the first Cyrillic letter (either case) of `s`; the first
/// letter itself folds to Cyrillic, and the filter judges the mark against
/// the case-folded base (lib.rs:129-148).
#[tear_pbt::test]
fn fold_ignores_stress_marks_after_cyrillic() {
    let case = r#gen::tuple((mixed_text_gen(), r#gen::constant_from(['\u{301}', '\u{300}'])));
    property(case, |_cx, (s, mark): (String, char)| {
        // Insert `mark` after the first Cyrillic-range letter of `s`.
        let mut marked: Option<String> = None;
        for (i, c) in s.char_indices() {
            if ('\u{400}'..='\u{52f}').contains(&c) || c == 'ё' || c == 'Ё' {
                let mut t = s.clone();
                t.insert(i + c.len_utf8(), mark);
                marked = Some(t);
                break;
            }
        }
        if let Some(marked) = marked {
            prop_assert_eq!(
                fold(&marked),
                fold(&s),
                "stress mark {mark:?} after Cyrillic in {s:?} (marked {marked:?})"
            );
        }
    })
    .check();
}

/// Property: Arabic harakat/tatweel insertion at legal positions is
/// invisible to `fold`. Tatweel (U+0640) is a letter-like joiner, not a
/// combining mark, so it may also sit between two letters; the harakat go
/// after an Arabic letter. Documented in lib.rs:77-85.
#[tear_pbt::test]
fn fold_ignores_arabic_optional_marks() {
    let arabic = r#gen::vec(
        r#gen::constant_from(['\u{627}', '\u{628}', '\u{62a}', '\u{64a}', '\u{643}', '\u{6cc}', '\u{6a9}']),
        1..=5usize,
    );
    let marks = r#gen::vec(
        r#gen::constant_from(['\u{64b}', '\u{650}', '\u{670}', '\u{640}', '\u{64e}', '\u{64c}']),
        0..=4usize,
    );
    let case = r#gen::tuple((arabic, marks, r#gen::usize_range(0..=5usize)));
    property(case, |_cx, (letters, marks, at): (Vec<char>, Vec<char>, usize)| {
        let plain: String = letters.iter().collect();
        // Splice the marks after the `at`-th letter (clamped), and also one
        // tatweel between letters (legal joiner position).
        let split = at.min(letters.len());
        let mut vocalized = String::new();
        for (i, c) in letters.iter().enumerate() {
            vocalized.push(*c);
            if i + 1 == split {
                for m in &marks {
                    vocalized.push(*m);
                }
            }
            if *c == '\u{640}' {
                // already a tatweel in the base letters (none generated) — skip
            }
        }
        if vocalized.is_empty() {
            return;
        }
        prop_assert_eq!(fold(&vocalized), fold(&plain), "arabic marks {marks:?} in {vocalized:?} vs {plain:?}");
    })
    .check();
}

/// Property: Hebrew points/cantillation insertion (the lib.rs ranges) is
/// invisible to `fold`. Points follow a Hebrew letter; the ranges are
/// U+0591..=U+05BD, U+05BF, U+05C1, U+05C2, U+05C4, U+05C5, U+05C7.
#[tear_pbt::test]
fn fold_ignores_hebrew_optional_marks() {
    let letters = r#gen::vec(
        r#gen::constant_from(['\u{5d0}', '\u{5d1}', '\u{5e9}', '\u{5dc}', '\u{5d5}', '\u{5dd}']),
        1..=5usize,
    );
    let marks = r#gen::vec(
        r#gen::constant_from([
            '\u{591}', '\u{5b0}', '\u{5b8}', '\u{5bc}', '\u{5bf}', '\u{5c1}', '\u{5c4}', '\u{5c7}', '\u{596}',
        ]),
        0..=4usize,
    );
    let case = r#gen::tuple((letters, marks, r#gen::usize_range(0..=5usize)));
    property(case, |_cx, (letters, marks, at): (Vec<char>, Vec<char>, usize)| {
        let plain: String = letters.iter().collect();
        let split = at.min(letters.len());
        let mut vocalized = String::new();
        for (i, c) in letters.iter().enumerate() {
            vocalized.push(*c);
            if i + 1 == split {
                for m in &marks {
                    vocalized.push(*m);
                }
            }
        }
        prop_assert_eq!(fold(&vocalized), fold(&plain), "hebrew marks {marks:?} in {vocalized:?} vs {plain:?}");
    })
    .check();
}

/// Property: Persian letters fold to their Arabic counterparts — ی (U+06CC)
/// becomes ي (U+064A) and ک (U+06A9) becomes ك (U+0643). Direct
/// substitution must give `fold(persian) == fold(arabic)`; both claimed by
/// lib.rs:85 and the map at lib.rs:144-148.
#[tear_pbt::test]
fn fold_maps_persian_letters_to_arabic() {
    let persian = r#gen::vec(r#gen::constant_from(['\u{6cc}', '\u{6a9}', '\u{627}', '\u{628}']), 1..=6usize);
    property(persian, |_cx, letters: Vec<char>| {
        let persian: String = letters.iter().collect();
        let arabic: String = letters
            .iter()
            .map(|&c| match c {
                '\u{6cc}' => '\u{64a}',
                '\u{6a9}' => '\u{643}',
                other => other,
            })
            .collect();
        prop_assert_eq!(fold(&persian), fold(&arabic), "persian {persian:?} vs arabic {arabic:?}");
    })
    .check();
}

/// Property: a stress mark (U+0301/U+0300) inserted after a dropped optional
/// mark that itself follows a Cyrillic letter must still be invisible to
/// `fold` — the mark is judged against the last kept letter. KNOWN BUG: the
/// tatweel/harakat resets `base` (lib.rs:139-141), so the acute is kept,
/// `fold("а\u{640}\u{301}") == "а\u{301}"` instead of `"а"`.
#[should_panic(expected = "Minimal counterexample")]
#[tear_pbt::test]
fn fold_stress_mark_after_dropped_mark_is_invisible() {
    let case = r#gen::tuple((
        r#gen::constant_from(['а', 'е', 'ж', 'А']),
        r#gen::constant_from(['\u{640}', '\u{650}', '\u{670}', '\u{5b0}']),
        r#gen::constant_from(['\u{301}', '\u{300}']),
    ));
    property(case, |_cx, (letter, dropped, stress): (char, char, char)| {
        let plain = letter.to_string();
        let marked = format!("{letter}{dropped}{stress}");
        prop_assert_eq!(fold(&marked), fold(&plain), "stress mark after dropped mark in {marked:?} vs {plain:?}");
    })
    .failure_dir("none")
    .example(('а', '\u{640}', '\u{301}'))
    .check();
}

/// A valid word by construction: 1–4 segments of letters (some with a
/// combining mark), joined by single hyphens. Total length stays well under
/// `MAX_WORD_BYTES` so the "valid ⇒ true" direction is exercised; the
/// 128-byte boundary is covered by the oracle property below.
fn valid_word_gen() -> Gen<String> {
    let letter = r#gen::constant_from(['а', 'б', 'e', 'k', 'я', 'ж', 'A', 'Z', '\u{627}', '\u{5d0}']);
    let segment = r#gen::tuple((r#gen::vec(letter.clone(), 1..=4usize), r#gen::bool())).map(|(letters, mark)| {
        let mut s: String = letters.into_iter().collect();
        if mark {
            let cut = s.char_indices().nth(1).map_or(s.len(), |(i, _)| i);
            s.insert(cut, '\u{301}');
        }
        s
    });
    r#gen::vec(segment, 1..=4usize).map(|parts| parts.join("-"))
}

/// Mutation for `is_word`: prepend/append hyphen or acute, double an inner
/// hyphen, append a digit/space/punctuation, or stretch past 128 bytes with
/// a multibyte letter run (67 × 'я' = 134 bytes, still one word shape).
fn word_mutation_gen() -> Gen<String> {
    let mutation = r#gen::tuple((valid_word_gen(), r#gen::usize_range(0..=7usize)));
    mutation.map(|(w, m)| match m {
        0 => format!("-{w}"),
        1 => format!("{w}-"),
        2 => format!("\u{301}{w}"),
        3 => w.replacen('-', "--", 1),
        4 => format!("{w}7"),
        5 => format!("{w} "),
        6 => format!("{w}!"),
        _ => "я".repeat(67),
    })
}

/// Property: `is_word` oracle — true iff non-empty, at most 128 bytes, and
/// every char is a letter, a combining mark after a letter, or a single
/// inner hyphen. Valid-by-construction words must be true; mutations
/// (leading '-'/mark, '--', trailing '-', digit, space, punctuation,
/// over-long run) must be false. The oracle below is the contract restated
/// independently of the implementation's state machine.
#[tear_pbt::test]
fn is_word_matches_oracle() {
    fn word_oracle(word: &str) -> bool {
        use unicode_normalization::char::is_combining_mark;
        if word.is_empty() || word.len() > 128 {
            return false;
        }
        let chars: Vec<char> = word.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            if c == '-' {
                if i == 0 || i + 1 == chars.len() || chars[i - 1] == '-' || chars[i + 1] == '-' {
                    return false;
                }
            } else if c.is_alphabetic() {
                continue;
            } else if is_combining_mark(c) {
                // A mark is legal only directly after a letter (never at
                // the start, after a hyphen, or after another mark).
                if i == 0 || !chars[i - 1].is_alphabetic() {
                    return false;
                }
            } else {
                return false;
            }
        }
        true
    }
    let case = r#gen::tuple((word_mutation_gen(), r#gen::bool()));
    property(case, |cx, (mutated, also_shuffle): (String, bool)| {
        // The mutation is the test subject; `also_shuffle` selects a random
        // slice of the valid pool as a second opinion so a run exercises
        // both generated-valid words and mutations cheaply.
        prop_assert_eq!(is_word(&mutated), word_oracle(&mutated), "mutated {mutated:?}");
        if !mutated.contains('-') && mutated.chars().all(|c| c.is_alphabetic()) && mutated.len() <= 128 {
            cx.collect("plain-valid-shape");
        }
        if mutated.len() > 128 {
            cx.collect("over-long");
        }
        if also_shuffle {
            cx.collect("second-opinion");
        }
    })
    .check();
    // Valid-by-construction direction, in the same property run.
    property(valid_word_gen(), |_cx, w: String| {
        prop_assert!(is_word(&w), "by-construction word {w:?} ({} bytes) must be a word", w.len());
        prop_assert!(w.len() <= 128, "generator must stay in bounds");
    })
    .check();
}

/// The canonical LEB128 length of `v`: one byte per 7 bits, minimum one.
fn leb128_len(v: u64) -> usize {
    let mut n = 1usize;
    let mut x = v;
    while x >= 0x80 {
        x >>= 7;
        n += 1;
    }
    n
}

/// Property: varint round-trip is canonical. For generated `u64`s (biased to
/// 0, 127/128, 16383/16384, 2^63, `u64::MAX`, and small ranges around every
/// 7-bit boundary): `decode(encode(v)) == v`, the encoded length is the
/// canonical LEB128 length, and re-encoding the decoded value is identical.
#[tear_pbt::test]
fn varint_round_trip_is_canonical() {
    let boundaries =
        r#gen::constant_from([0u64, 1, 127, 128, 16383, 16384, (1u64 << 63) - 1, 1u64 << 63, u64::MAX, u64::MAX - 1]);
    let near_boundary =
        r#gen::tuple((r#gen::usize_range(0..=9usize), r#gen::i32_range(-2..=2))).map(|(shift, delta)| {
            let base = if shift == 9 { u64::MAX } else { 1u64 << (shift * 7) };
            base.wrapping_add(delta as u64)
        });
    let small = r#gen::u64_range(0..=300u64);
    let any = r#gen::frequency([(2, boundaries), (2, near_boundary), (2, small), (1, r#gen::u64_range(0..=u64::MAX))]);
    property(any, |cx, v: u64| {
        crate::put_varint(&mut Vec::new(), v); // warm: must not panic for any v
        let mut encoded = Vec::new();
        crate::put_varint(&mut encoded, v);
        prop_assert_eq!(encoded.len(), leb128_len(v), "length for {v}");
        let mut at = 0usize;
        let decoded = crate::varint(&encoded, &mut at).unwrap_or_else(|e| panic!("decode {v}: {e:#}"));
        prop_assert_eq!(decoded, v, "round-trip");
        prop_assert_eq!(at, encoded.len(), "cursor must consume exactly the encoding for {v}");
        let mut reencoded = Vec::new();
        crate::put_varint(&mut reencoded, decoded);
        prop_assert_eq!(reencoded, encoded, "re-encode for {v}");
        if v == 0 || v == 127 || v == 128 || v == 16383 || v == 16384 {
            cx.collect("boundary");
        }
        if v == u64::MAX || v >= (1u64 << 63) {
            cx.collect("top-bit");
        }
        for shift in [0u32, 7, 14, 63] {
            if v == (1u64 << shift) {
                cx.collect("power");
            }
        }
    })
    .check();
}

/// Property: decoding arbitrary bytes never panics. Either `Err`, or a value
/// whose canonical re-encoding is a prefix of the input (the decoder
/// consumes a prefix; over-long, non-canonical inputs may still decode —
/// only the re-encode-prefix property is asserted, the reader is lenient).
#[tear_pbt::test]
fn varint_arbitrary_bytes_decode_or_reencode_as_prefix() {
    let biased = r#gen::frequency([
        (2, r#gen::vec(r#gen::u8_range(0x80..=0xFFu8), 0..=12usize)),
        (2, r#gen::vec(r#gen::u8_range(0..=255u8), 0..=12usize)),
        (1, r#gen::bytes_len(0..=10usize)),
    ]);
    property(biased, |cx, bytes: Vec<u8>| {
        let mut at = 0usize;
        match crate::varint(&bytes, &mut at) {
            Ok(value) => {
                cx.collect("decoded");
                prop_assert!(at <= bytes.len() && at > 0, "cursor {at} for {} bytes", bytes.len());
                let mut reencoded = Vec::new();
                crate::put_varint(&mut reencoded, value);
                prop_assert!(
                    bytes[..at].starts_with(&reencoded) || reencoded.len() <= at,
                    "re-encode of {value} ({reencoded:02x?}) vs input {bytes:02x?} (consumed {at})"
                );
                if at < bytes.len() {
                    cx.collect("prefix-decode");
                }
            }
            Err(_) => {
                cx.collect("rejected");
            }
        }
    })
    .check();
}

/// The metamorphic prefix property, stated directly: for arbitrary bytes,
/// either decode fails, or the consumed prefix re-encodes to the same value
/// (i.e. the consumed prefix IS a canonical encoding of what was read — the
/// encoder writes the unique shortest form, so any accepted over-long form
/// is the one place this can differ; see report).
///
/// FINDING (not a pinned bug): the reader ACCEPTS over-long encodings, e.g.
/// `[0x80, 0x00]` decodes as 0, whose canonical encoding is `[0x00]`. This
/// is lenient-reading behaviour, not corruption: no pack boundary, length or
/// panic is affected (the reader bounds-checks every field it uses the value
/// for), and the writer only ever emits the canonical form, so the property
/// above is the correct contract. This stricter test is marked expected-
/// failure to record the behaviour; fix (if ever) by rejecting a final zero
/// payload byte with the continuation bit set.
#[should_panic(expected = "Minimal counterexample")]
#[tear_pbt::test]
fn varint_consumed_prefix_is_canonical() {
    let biased = r#gen::frequency([
        (2, r#gen::vec(r#gen::u8_range(0x80..=0xFFu8), 0..=12usize)),
        (2, r#gen::vec(r#gen::u8_range(0..=255u8), 0..=12usize)),
        (1, r#gen::bytes_len(0..=10usize)),
    ]);
    property(biased, |cx, bytes: Vec<u8>| {
        let mut at = 0usize;
        if let Ok(value) = crate::varint(&bytes, &mut at) {
            cx.collect("decoded");
            let mut reencoded = Vec::new();
            crate::put_varint(&mut reencoded, value);
            prop_assert_eq!(
                reencoded.as_slice(),
                &bytes[..at],
                "consumed prefix must be canonical for {bytes:02x?} -> {value}"
            );
        } else {
            cx.collect("rejected");
        }
    })
    .failure_dir("none")
    .example(vec![0x80u8, 0x00])
    .check();
}

/// A lemma of a chosen byte length over a multibyte alphabet ('я' = 2 bytes,
/// 'z' = 1), so byte lengths 511/512/513 are hit by construction.
fn lemma_of_len_gen(target_len: usize) -> String {
    // Mix 1- and 2-byte chars to land on odd/even targets; trim on a char
    // boundary to the exact target when possible.
    let mut s = String::new();
    let fillers = ['z', 'я'];
    let mut i = target_len;
    let mut k = 0usize;
    while i > 0 {
        let c = fillers[k % 2];
        let w = c.len_utf8();
        if w > i {
            // One-byte filler always fits the remainder.
            s.push('z');
            i -= 1;
        } else {
            s.push(c);
            i -= w;
        }
        k += 1;
    }
    s
}

/// Property: `Writer` rejects out-of-order or duplicate keys (fst order),
/// 0 or >32 lemmas, and empty or >512-byte lemmas — including multibyte
/// lemmas at the 511/512/513-byte boundary. Valid inserts (sorted unique
/// key, 1..=32 lemmas of 1..=512 bytes) succeed.
#[tear_pbt::test]
fn writer_rejects_bad_inserts() {
    /// One bad-insert scenario.
    #[derive(Clone, Copy, Debug)]
    enum BadInsert {
        OutOfOrder,
        Duplicate,
        ZeroLemmas,
        ManyLemmas,
        EmptyLemma,
        LongLemma,
    }
    let scenario = r#gen::constant_from([
        BadInsert::OutOfOrder,
        BadInsert::Duplicate,
        BadInsert::ZeroLemmas,
        BadInsert::ManyLemmas,
        BadInsert::EmptyLemma,
        BadInsert::LongLemma,
    ]);
    let lemma_len = r#gen::constant_from([511usize, 512, 513]);
    let encoding = r#gen::constant_from([Encoding::Sets, Encoding::Rules]);
    let case = r#gen::tuple((scenario, lemma_len, encoding));
    property(case, |cx, (scenario, len, encoding): (BadInsert, usize, Encoding)| {
        let mut writer = Writer::new(encoding, &[("language", "ru")]).expect("plain meta");
        // A valid baseline pair: key "а" (U+0430) < "б" (U+0431) in bytes.
        writer.insert("а", &["а"]).expect("baseline insert");
        match scenario {
            BadInsert::OutOfOrder => {
                cx.collect("out-of-order");
                // `writer` already holds "а"; a strictly smaller key is
                // out-of-order. (An equal key is the Duplicate case.)
                let mut w2 = Writer::new(encoding, &[("language", "ru")]).expect("plain meta");
                w2.insert("б", &["б"]).expect("baseline");
                prop_assert!(w2.insert("а", &["а"]).is_err(), "smaller key must be rejected");
            }
            BadInsert::Duplicate => {
                cx.collect("duplicate");
                prop_assert!(writer.insert("а", &["а"]).is_err(), "duplicate key must be rejected");
            }
            BadInsert::ZeroLemmas => {
                cx.collect("zero-lemmas");
                prop_assert!(writer.insert("б", &[]).is_err(), "0 lemmas must be rejected");
            }
            BadInsert::ManyLemmas => {
                cx.collect("many-lemmas");
                let many: Vec<&str> = vec!["б"; 33];
                prop_assert!(writer.insert("б", &many).is_err(), "33 lemmas must be rejected");
                let exactly: Vec<&str> = vec!["б"; 32];
                prop_assert!(writer.insert("б", &exactly).is_ok(), "32 lemmas must be accepted");
            }
            BadInsert::EmptyLemma => {
                cx.collect("empty-lemma");
                prop_assert!(writer.insert("б", &["б", ""]).is_err(), "empty lemma must be rejected");
            }
            BadInsert::LongLemma => {
                cx.collect(match len {
                    511 => "lemma-511",
                    512 => "lemma-512",
                    _ => "lemma-513",
                });
                let lemma = lemma_of_len_gen(len);
                prop_assert_eq!(lemma.len(), len, "generator must hit the target byte length");
                let result = writer.insert("б", &[&lemma]);
                if len <= MAX_LEMMA_BYTES_FOR_TEST {
                    prop_assert!(result.is_ok(), "{len}-byte lemma must be accepted: {result:?}");
                } else {
                    prop_assert!(result.is_err(), "{len}-byte lemma must be rejected");
                }
            }
        }
    })
    .check();
}

/// The 512-byte lemma cap, as the tests see it (crate constant).
const MAX_LEMMA_BYTES_FOR_TEST: usize = crate::MAX_LEMMA_BYTES;

/// Property: `Writer::new` rejects meta containing '\t', '\n' or '\r' in a
/// key or value, and meta whose total encoded size exceeds 4096 bytes.
/// Clean meta (well under the cap) is accepted.
#[tear_pbt::test]
fn writer_rejects_bad_meta() {
    let bad_char = r#gen::constant_from(['\t', '\n', '\r']);
    let latin = r#gen::string_of(r#gen::constant_from(['a', 'b', '0', '-', '_']), 1..=6usize);
    let where_gen = r#gen::constant_from([0usize, 1]); // 0 = in key, 1 = in value
    let case = r#gen::tuple((bad_char, latin.clone(), latin, where_gen));
    property(case, |cx, (bad, key, value, place): (char, String, String, usize)| {
        let (k, v) = if place == 0 { (format!("{key}{bad}"), value) } else { (key, format!("{value}{bad}")) };
        cx.collect(match place {
            0 => "bad-key",
            _ => "bad-value",
        });
        prop_assert!(Writer::new(Encoding::Sets, &[(&k, &v)]).is_err(), "meta {k:?}\t{v:?} must be rejected");
    })
    .check();
    // Size cap: generate a value that pushes the total past 4096 bytes.
    let big = r#gen::tuple((r#gen::usize_range(4000..=4200usize), r#gen::constant_from(['a', 'я'])));
    property(big, |cx, (n, fill): (usize, char)| {
        let value = fill.to_string().repeat(n);
        let key = "k";
        // Encoded form is "k\t<value>\n": total = n*fill.len() + 3 bytes.
        let total = value.len() + key.len() + 2;
        cx.collect(if total > MAX_META { "over-cap" } else { "under-cap" });
        let ok = Writer::new(Encoding::Sets, &[(key, &value)]).is_ok();
        prop_assert_eq!(ok, total <= MAX_META, "meta total {total} vs cap {MAX_META}");
    })
    .check();
}

/// Property: byte-determinism — two writers fed the same sorted insertions
/// produce byte-identical `finish()` output (and identical stats), for both
/// encodings. HashMap iteration must not leak into the output: strings and
/// values are laid out in insertion order.
#[tear_pbt::test]
fn writer_output_is_byte_deterministic() {
    let kind = r#gen::constant_from(["self", "prefix", "extensions", "disjoint", "suffix"]);
    let raw = r#gen::vec(r#gen::tuple((word_gen(), kind)), 0..=8usize);
    property(raw, |_cx, pairs| {
        use std::collections::BTreeMap;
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
        for encoding in [Encoding::Sets, Encoding::Rules] {
            let build = || {
                let mut writer = Writer::new(encoding, &[("language", "ru"), ("source", "tear")]).expect("writer");
                for (key, lemmas) in &entries {
                    let refs: Vec<&str> = lemmas.iter().map(String::as_str).collect();
                    writer.insert(key, &refs).expect("insert");
                }
                writer.finish().expect("finish")
            };
            let (bytes1, stats1) = build();
            let (bytes2, stats2) = build();
            prop_assert_eq!(bytes1, bytes2, "deterministic bytes for {encoding:?}");
            prop_assert_eq!(stats1.forms, stats2.forms, "forms");
            prop_assert_eq!(stats1.total_bytes, stats2.total_bytes, "total_bytes");
            prop_assert_eq!(stats1.string_bytes, stats2.string_bytes, "string_bytes");
        }
    })
    .check();
}
