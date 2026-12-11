use super::{Dictionary, catalog::Catalog, cedict, gcide, kaikki, moby, pack, wordnet, writer};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::BufReader,
    path::Path,
};
use verso_wordforms::fold;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/kaikki.jsonl");
const TESTDATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata");
const PACKS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/dictionaries/packs.toml");

fn read(filters: &[kaikki::Filter]) -> Vec<super::Dictionary> {
    kaikki::read(BufReader::new(fs::File::open(FIXTURE).unwrap()), filters).unwrap()
}
fn article<'a>(dict: &'a Dictionary, word: &str) -> &'a str {
    dict.articles.iter().find(|(w, _)| w == word).map(|(_, a)| a.as_str()).unwrap_or_else(|| panic!("no {word:?}"))
}
fn pair(form: &str, lemma: &str) -> (String, String) {
    (form.to_owned(), lemma.to_owned())
}
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), fs::read(&p).unwrap()))
        .collect();
    files.sort();
    files
}

#[test]
fn forms_point_at_lemmas_and_languages_stay_apart() {
    let filters = [
        kaikki::Filter { lang: Some("en".into()), compact: false },
        kaikki::Filter { lang: Some("de".into()), compact: false },
    ];
    let [en, de] = <[_; 2]>::try_from(read(&filters)).ok().unwrap();
    let words: Vec<&str> = en.articles.iter().map(|(w, _)| w.as_str()).collect();
    // `ran` is only a form of `run`; `goed` keeps its article: no `go`.
    assert_eq!(words, ["goed", "run", "set"]);
    let mut forms = en.synonyms.clone();
    forms.sort();
    // Not `has run` (several words), `verb` (table scaffolding) or `Run`
    // (the headword itself once folded).
    assert_eq!(forms, [pair("ran", "run"), pair("running", "run"), pair("runs", "run")]);
    assert_eq!(de.articles.len(), 1);
    assert_eq!(de.synonyms, [pair("Hunde", "Hund")]);
}

#[test]
fn packs_are_byte_identical_across_runs() {
    let catalog = Catalog::read(Path::new(PACKS)).unwrap();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let out = tempfile::tempdir().unwrap();
        for id in ["en-wiktionary", "en-wiktionary-compact"] {
            let spec = catalog.pack(id).unwrap();
            let filter = kaikki::Filter { lang: spec.lang.clone(), compact: spec.variant == "compact" };
            let dict = read(&[filter]).pop().unwrap();
            pack::build(&catalog, spec, dict, out.path(), 64).unwrap();
        }
        let full = files(&out.path().join("en-wiktionary"));
        runs.push((files(out.path()), full));
    }
    assert_eq!(runs[0], runs[1]);
    let (top, full) = &runs[0];
    let names: Vec<&str> = top.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(names.iter().filter(|n| n.ends_with(".tar.gz")).count() == 2);
    let names: Vec<&str> = full.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "LICENSE.txt",
            "en-wiktionary.dict.dz",
            "en-wiktionary.idx",
            "en-wiktionary.ifo",
            "en-wiktionary.syn",
            "en-wiktionary.vindex",
            "pack.json"
        ]
    );
}

#[test]
fn wordnet_entry_renders_parts_synonyms_and_forms() {
    let file = BufReader::new(fs::File::open(format!("{TESTDATA}/wordnet.xml")).unwrap());
    let dict = wordnet::read(file).unwrap();
    // Nouns before verbs, whatever the source's order; pronunciations
    // deduplicated; the other words of a synset as synonyms; a sense whose
    // synset is missing left out.
    assert_eq!(
        article(&dict, "run"),
        "<p><small><i>noun</i></small></p>\
         <p><b>1.</b> a point scored in cricket &amp; baseball</p>\
         <blockquote><small><i>three runs</i></small></blockquote><br>\
         <p><small><i>verb</i></small> /rʌn/, /ɹʌn/</p>\
         <p><b>1.</b> move fast on one's feet</p>\
         <blockquote><small>Synonyms: scamper</small></blockquote>\
         <blockquote><small><i>don't run</i></small></blockquote>"
    );
    assert_eq!(dict.articles.len(), 2);
    // Not `Run`: it folds to the headword.
    assert_eq!(dict.synonyms, [pair("ran", "run")]);
}

#[test]
fn gcide_entry_renders_markup_entities_and_greek() {
    let dict = gcide::read(Path::new(&format!("{TESTDATA}/gcide"))).unwrap();
    // Headword lines, source notes and tables dropped; entities and Greek
    // converted; a quotation indented with its author; two entries of one
    // word joined.
    assert_eq!(
        article(&dict, "Zest"),
        "<p>(zĕst), <i>n.</i> <small>[F. <i>zeste</i>, Gr. ἄβαξ.]</small><br>\
         <b>1.</b> Peel of an orange; — used for flavor.</p>\
         <blockquote><small><i>A <i>zest</i> of lemon.</i> — Anon.</small></blockquote>\
         <p><b>2.</b> Relish &amp; café [sic] gusto. — <b>Zestful</b>, <i>a.</i></p><br>\
         <p><i>v. t.</i> <small>[<i>imp. &amp; p. p.</i> <b>Zested</b>.]</small> To give zest to.</p>"
    );
    // Every spelling gets the entry.
    assert_eq!(article(&dict, "Zeebra"), "<p><i>n.</i> A striped horse.</p>");
    assert_eq!(article(&dict, "Zebra"), article(&dict, "Zeebra"));
    // A long list of words: each gets its own line, not the list.
    assert_eq!(article(&dict, "Unzipped"), "<p>See <i>zipped</i>.</p>");
    assert_eq!(article(&dict, "Unzoned"), "<p>See <i>zoned</i>.</p>");
    assert_eq!(dict.articles.len(), 5, "{:?}", dict.articles);
    assert_eq!(dict.synonyms, [pair("Zested", "Zest"), pair("Zestful", "Zest")]);
}

#[test]
fn moby_entry_lists_synonyms() {
    let dict = moby::read(fs::read(format!("{TESTDATA}/moby.txt")).unwrap().as_slice()).unwrap();
    // Repeats and the root itself left out; a root on two lines gets both.
    assert_eq!(article(&dict, "calm"), "<p>quiet, still</p><br><p>tranquil</p>");
    assert_eq!(article(&dict, "bits & bobs"), "<p>odds&lt;ends</p>");
    // `alone` lists nothing.
    assert_eq!(dict.articles.len(), 2);
    assert!(dict.synonyms.is_empty());
}

const CEDICT: &str = "# CC-CEDICT\r
# A comment line\r
中國 中国 [Zhong1 guo2] /China/\r
發 发 [fa1] /to send out/to issue/\r
髮 发 [fa4] /hair/\r
發 发 [fa1] /to develop/to send out/\r
綠 绿 [lu:4] /green/\r
個 个 [ge4] /individual/CL:個|个[ge4]/\r
乾 乾 [qian2] /(literary) heaven/\r
乾 干 [gan1] /dry/\r
幹 干 [gan4] /to do/\r
後 后 [hou4] /back/\r
后 后 [hou4] /empress/\r
not an entry\r
";

#[test]
fn cedict_lines_parse_and_skip_comments() {
    assert_eq!(
        cedict::parse("個 个 [ge4] /individual/CL:個|个[ge4]/\r"),
        Some(cedict::Entry {
            traditional: "個".into(),
            simplified: "个".into(),
            reading: "ge4".into(),
            senses: vec!["individual".into(), "CL:個|个[ge4]".into()],
        })
    );
    for line in ["# 中國 中国 [Zhong1 guo2] /China/", "", "中國 中国 Zhong1 /China/", "中國 中国 [Zhong1 guo2] //"]
    {
        assert_eq!(cedict::parse(line), None, "{line:?}");
    }
}

#[test]
fn pinyin_marks_the_right_vowel() {
    for (numbered, marked) in [
        ("Zhong1 guo2", "Zhōng guó"),
        // a and e first, then the o of ou, then the last vowel.
        ("hao3 mei2 dou1 liu2 gui4 xiong2", "hǎo méi dōu liú guì xióng"),
        // u: and v are ü, in either case and before e.
        ("nu:3 lv4 lu:e4 Lu:3 nu:", "nǚ lǜ lüè Lǚ nü"),
        // Tone 5 is neutral; syllables without a vowel mark m or n.
        ("le5 r5 ng2", "le r ńg"),
        // Not syllables: Latin letters and punctuation.
        ("A huo4 · V", "A huò · V"),
    ] {
        assert_eq!(cedict::pinyin(numbered), marked);
    }
}

#[test]
fn cedict_indexes_simplified_and_traditional_forms() {
    let dict = cedict::read(CEDICT.as_bytes()).unwrap();
    // Readings of one form joined without repeats; the Traditional form noted.
    assert_eq!(
        article(&dict, "发"),
        "<p>fā <small>Traditional 發</small></p><p><b>1.</b> to send out</p><p><b>2.</b> to issue</p>\
         <p><b>3.</b> to develop</p><br><p>fà <small>Traditional 髮</small></p><p><b>1.</b> hair</p>"
    );
    // 发 stands for two Traditional words: each gets only its own lines.
    assert_eq!(article(&dict, "髮"), "<p>fà <small>Simplified 发</small></p><p><b>1.</b> hair</p>");
    assert_eq!(article(&dict, "後"), "<p>hòu <small>Simplified 后</small></p><p><b>1.</b> back</p>");
    // A Traditional form that is also a Simplified headword joins its article.
    assert_eq!(
        article(&dict, "乾"),
        "<p>qián</p><p><b>1.</b> <small>(literary)</small> heaven</p><br>\
         <p>gān <small>Simplified 干</small></p><p><b>1.</b> dry</p>"
    );
    // References inside senses get tone marks too.
    assert_eq!(
        article(&dict, "个"),
        "<p>gè <small>Traditional 個</small></p><p><b>1.</b> individual</p><p><b>2.</b> CL:個|个[gè]</p>"
    );
    let words: Vec<&str> = dict.articles.iter().map(|(w, _)| w.as_str()).collect();
    assert_eq!(words, ["个", "中国", "乾", "发", "后", "干", "幹", "後", "發", "绿", "髮"]);
    // One-to-one Traditional forms are `.syn` forms.
    assert_eq!(dict.synonyms, [pair("中國", "中国"), pair("個", "个"), pair("綠", "绿")]);

    // Through the catalog's pack and its index, as the app looks words up.
    let catalog = Catalog::read(Path::new(PACKS)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let data_len = dict.articles.iter().map(|(_, a)| a.len() as u64).sum::<u64>();
    pack::build(&catalog, catalog.pack("zh-en-cedict").unwrap(), dict, dir.path(), 64).unwrap();
    // CC-CEDICT's own credit, without Wiktionary's GFDL note.
    let licence = fs::read_to_string(dir.path().join("zh-en-cedict/LICENSE.txt")).unwrap();
    assert!(licence.contains("CC-CEDICT") && licence.contains("CC BY-SA 4.0"), "{licence}");
    assert!(!licence.contains("Wiktionary") && !licence.contains("GNU"), "{licence}");
    let ifo = dir.path().join("zh-en-cedict/zh-en-cedict.ifo");
    let info = crate::Info::read(&ifo).unwrap();
    let mut index =
        crate::Index::open(&ifo, &dir.path().join("cache"), &info, || Ok(data_len), &|| true, &|| {}).unwrap();
    for (query, found) in [("中國", "中国"), ("中国", "中国"), ("髮", "髮"), ("發", "發"), ("发", "发"), ("后", "后")]
    {
        let words: Vec<String> = index.find(query, &|| true).unwrap().into_iter().map(|(w, ..)| w).collect();
        assert_eq!(words, [found], "{query}");
    }
}

// ---- Tear properties: dictzip framing (writer::dictzip) ----

/// Tear property: `dictzip` framing round-trips through a gzip decoder.
///
/// Contract under test (`writer.rs:103`):
/// - `chunk ∉ 1..=65535` ⇒ `Err`; empty data (even with a valid chunk) ⇒ `Err`
///   (`chunks.is_empty()` guard).
/// - Otherwise `Ok(out)` where `out` is one gzip member (`31 139`, CM=8,
///   FLG.FEXTRA) whose `RA` extra subfield reports version 1, the stored
///   chunk length and `ceil(len/chunk)` chunks, followed by that many
///   compressed chunk sizes; the deflate payload plus a finish tail, then a
///   CRC32/ISIZE trailer over the original data.
/// - `GzDecoder` inflates `out` back to exactly `data`, and encoding the
///   same `(data, chunk)` twice is byte-identical.
///
/// Trailer CRC32 is recomputed with `flate2::Crc` (the same hasher the
/// writer uses) rather than via the decoder, so a decoder that silently
/// accepted a bad trailer cannot hide a writer bug — and vice versa, the
/// header/trailer bytes are checked directly against the input.
#[tear_pbt::test]
fn dictzip_framing_round_trip() {
    use std::io::Read;
    use tear_pbt::prelude::*;

    // Data: mix of random bytes / all-zero / short-period repetitive, each
    // 0..=2048 bytes so the chunk boundaries (chunk 1, 2, 3, 7, …) collide
    // often. A plain `gen::bytes()` caps at 64 bytes, so build with vecs.
    let byte = r#gen::u8_range(0..=255u8);
    let random = r#gen::vec(byte.clone(), 0..=2048usize);
    let zeros = r#gen::usize_range(0..=2048usize).map(|n| vec![0u8; n]);
    let repetitive =
        r#gen::tuple((r#gen::vec(r#gen::u8_range(1..=255u8), 1..=16usize), r#gen::usize_range(0..=2048usize)))
            .map(|(pat, n)| pat.iter().cycle().take(n).copied().collect::<Vec<u8>>());
    let data_gen = r#gen::one_of([random, zeros, repetitive]);
    // Chunk lengths around the contract boundary 1..=65535.
    let chunk_gen = r#gen::constant_from([0usize, 1, 2, 3, 7, 64, 1024, 65535, 65536]);
    let case = r#gen::tuple((data_gen, chunk_gen));

    property(case, |cx, (data, chunk)| {
        cx.collect(match chunk {
            1..=65535 => "valid chunk",
            _ => "invalid chunk",
        });
        cx.collect(if data.is_empty() { "empty data" } else { "nonempty data" });

        if !(1..=65535usize).contains(&chunk) || data.is_empty() {
            prop_assert!(writer::dictzip(&data, chunk).is_err(), "chunk={chunk} len={}", data.len());
            return;
        }

        let out = match writer::dictzip(&data, chunk) {
            Ok(out) => out,
            Err(e) => {
                prop_assert!(false, "dictzip unexpectedly Err: {e:#} (chunk={chunk} len={})", data.len());
                unreachable!()
            }
        };

        // Deterministic: same input, same bytes.
        prop_assert_eq!(writer::dictzip(&data, chunk).unwrap(), out);

        // --- gzip header: magic, deflate, FEXTRA, RA subfield ---
        prop_assert!(out.len() >= 10 + 4 + 8, "out too short: {}", out.len());
        prop_assert_eq!(&out[0..3], &[31u8, 139, 8]);
        prop_assert_eq!(out[3] & 4, 4, "FEXTRA flag set");
        let xlen = u16::from_le_bytes([out[10], out[11]]) as usize;
        prop_assert!(out.len() >= 12 + xlen + 8, "out shorter than header+trailer");
        prop_assert_eq!(&out[12..14], b"RA");
        let field = u16::from_le_bytes([out[14], out[15]]) as usize;
        prop_assert_eq!(xlen, field + 4);
        prop_assert_eq!(u16::from_le_bytes([out[16], out[17]]), 1u16, "RA version");
        prop_assert_eq!(u16::from_le_bytes([out[18], out[19]]) as usize, chunk, "stored chunk length");
        let expected_chunks = data.len().div_ceil(chunk);
        let stored_chunks = u16::from_le_bytes([out[20], out[21]]) as usize;
        prop_assert_eq!(stored_chunks, expected_chunks, "chunk count");
        prop_assert_eq!(field, 6 + 2 * expected_chunks, "RA field size");
        // Every stored compressed-chunk size fits in a u16 (writer ensures).
        let sizes: Vec<usize> =
            (0..expected_chunks).map(|i| u16::from_le_bytes([out[22 + 2 * i], out[23 + 2 * i]]) as usize).collect();
        prop_assert!(sizes.iter().all(|&s| s > 0), "chunk sizes positive: {sizes:?}");

        // --- trailer: CRC32 of data, ISIZE = data.len() mod 2^32 ---
        let trailer = out.len() - 8;
        let stored_crc = u32::from_le_bytes(out[trailer..trailer + 4].try_into().unwrap());
        let stored_isize = u32::from_le_bytes(out[trailer + 4..].try_into().unwrap());
        let mut crc = flate2::Crc::new();
        crc.update(&data);
        prop_assert_eq!(stored_crc, crc.sum(), "trailer CRC32");
        prop_assert_eq!(stored_isize, data.len() as u32, "trailer ISIZE");

        // --- payload: a real gzip decoder inflates back to exactly data ---
        let mut decoded = Vec::new();
        let read = flate2::read::GzDecoder::new(out.as_slice()).read_to_end(&mut decoded);
        prop_assert!(read.is_ok(), "GzDecoder failed: {read:?}");
        prop_assert_eq!(decoded, data);
    })
    .check();
}

// ---- Tear properties: source converters (moby, cedict, gcide, kaikki) ----

/// Independent reimplementation of `article::escape` for the oracles below.
fn oracle_escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' | '\r' | '\t' => out.push(' '),
            c => out.push(c),
        }
    }
}
/// `usable_word` (`build/mod.rs`), restated for the oracles.
fn oracle_usable(word: &str) -> bool {
    !word.is_empty() && word.len() <= 255 && !word.contains('\0')
}

/// A GCIDE headword as `plain(.., Mode::Head)` extracts it from tag-free
/// text: accent/syllable marks dropped, whitespace collapsed.
fn gcide_head_plain(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '*' | '"' | '`'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
/// A GCIDE definition paragraph's article body: whitespace collapsed,
/// escaped, leading punctuation of the dropped headword line trimmed.
fn gcide_def_body(def: &str) -> String {
    let joined = def.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut esc = String::new();
    oracle_escape(&joined, &mut esc);
    esc.trim_start_matches([',', '.', ';', ' ']).to_owned()
}

/// Tear property: `moby::read` on generated `root,syn,…` lines (small word
/// pool with repeats, the root itself, empty pieces, `&`/`<`/`>` and
/// Latin-1 words) plus arbitrary bytes. Exact oracle: an article is
/// `<p>` + escape(join(", ", dedup(syns minus root, first-occurrence
/// order))) + `</p>`; a repeated root joins its lists with `<br>`; a root
/// whose list is empty after self-removal/dedup is absent; synonyms are
/// always empty; arbitrary bytes never error.
#[tear_pbt::test]
fn moby_read_matches_oracle() {
    use tear_pbt::prelude::*;

    let word = r#gen::constant_from([
        "a",
        "b",
        "calm",
        "quiet",
        "still",
        "A",
        "a<b",
        "x&y",
        "a>b",
        "bits & bobs",
        "café",
        "naïve",
        "",
        " ",
        "  two words  ",
        "don't",
        "-",
        "&",
        "<",
        ">",
    ]);
    let line = r#gen::vec(word, 0..=5usize).map(|ws| ws.join(","));
    let case =
        r#gen::tuple((r#gen::vec(line, 0..=6usize), r#gen::bytes_len(0..=48usize), r#gen::bool(), r#gen::bool()));

    property(case, |cx, (lines, junk, junk_mode, crlf)| {
        cx.collect(if junk_mode { "arbitrary bytes" } else { "structured lines" });
        if junk_mode {
            let dict = match moby::read(junk.as_slice()) {
                Ok(d) => d,
                Err(e) => {
                    prop_assert!(false, "arbitrary bytes must not error: {e:#}");
                    unreachable!()
                }
            };
            prop_assert!(dict.synonyms.is_empty(), "moby never emits synonyms");
            return;
        }

        let input = lines.join(if crlf { "\r\n" } else { "\n" });
        let dict = match moby::read(input.as_bytes()) {
            Ok(d) => d,
            Err(e) => {
                prop_assert!(false, "structured input must not error: {e:#}");
                unreachable!()
            }
        };

        let mut expected: BTreeMap<String, String> = BTreeMap::new();
        for line in &lines {
            let mut words = line.split(',').map(str::trim).filter(|w| !w.is_empty());
            let Some(root) = words.next().filter(|r| oracle_usable(r)) else { continue };
            let mut seen = HashSet::new();
            let syns: Vec<&str> = words.filter(|w| *w != root && seen.insert(*w)).collect();
            if syns.is_empty() {
                continue;
            }
            let article = expected.entry(root.to_owned()).or_default();
            if !article.is_empty() {
                article.push_str("<br>");
            }
            article.push_str("<p>");
            let mut esc = String::new();
            oracle_escape(&syns.join(", "), &mut esc);
            article.push_str(&esc);
            article.push_str("</p>");
        }
        // Full equality also proves raw `&`/`<` in synonyms appear only
        // escaped, and that article keys are in sorted order.
        prop_assert_eq!(dict.articles, expected.into_iter().collect::<Vec<_>>());
        prop_assert!(dict.synonyms.is_empty(), "moby never emits synonyms");
    })
    .runs(200)
    .check();
}

/// Tear property: `cedict::parse` against an exact oracle. Well-formed
/// lines `{trad} {simpl} [{reading}] /{senses…}/` (optional outer padding
/// and `\r`) parse to the trimmed components; comment, missing-bracket,
/// missing-slash, empty-sense and missing-simplified lines parse to
/// `None`. Components cover empty, NUL-bearing and >255-byte headwords.
#[tear_pbt::test]
fn cedict_parse_matches_oracle() {
    use tear_pbt::prelude::*;

    let head = r#gen::one_of([
        r#gen::constant_from(["中國", "中国", "發", "发", "a", "ab", "x-y", "", "a\0b"]).map(|s: &str| s.to_owned()),
        r#gen::constant("x".repeat(300)),
    ]);
    let reading = r#gen::constant_from(["Zhong1 guo2", "ge4", "", " fa1 ", "lu:4", "a b c", " "]);
    let sense =
        r#gen::constant_from(["China", "to send out", " (literary) heaven ", " ", "", "a#b", "x", "CL:個|个[ge4]"]);
    let case = r#gen::tuple((
        head.clone(),
        head,
        reading,
        r#gen::vec(sense, 0..=3usize),
        r#gen::constant_from(["", " ", "  ", "\t"]),
        r#gen::constant_from(["", " ", "\r", " \r"]),
        r#gen::usize_range(0..=6usize),
    ))
    .map(|(trad, simpl, reading, senses, pad, trail, kind)| {
        let filtered: Vec<String> =
            senses.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).map(String::from).collect();
        let joined = senses.join("/");
        let wellformed = format!("{trad} {simpl} [{reading}] /{joined}/");
        let (line, expected) = match kind {
            1 => (format!("# {wellformed}"), None),
            2 => (format!("{trad} {simpl} {reading} /{joined}/"), None),
            3 => {
                let clean: Vec<String> =
                    senses.iter().map(|s| s.chars().filter(|c| *c != '[' && *c != ']').collect()).collect();
                (format!("{trad} {simpl} [{reading} /{}/", clean.join("/")), None)
            }
            // No '/' at all after the reading: `parse` requires the
            // leading slash. (A `joined` starting with "/" would
            // accidentally supply one — a closing slash is not required.)
            4 => (format!("{trad} {simpl} [{reading}] noslash"), None),
            5 => (format!("{trad} {simpl} [{reading}] //"), None),
            6 => (format!("{trad}  [{reading}] /{joined}/"), None),
            _ => {
                let expected = (oracle_usable(&trad) && oracle_usable(&simpl) && !filtered.is_empty())
                    .then(|| (trad.clone(), simpl.clone(), reading.trim().to_owned(), filtered.clone()));
                (wellformed, expected)
            }
        };
        (format!("{pad}{line}{trail}"), expected, kind)
    });

    property(case, |cx, (line, expected, kind)| {
        cx.collect(&kind.to_string());
        let expected = expected.map(|(traditional, simplified, reading, senses)| cedict::Entry {
            traditional,
            simplified,
            reading,
            senses,
        });
        prop_assert_eq!(cedict::parse(&line), expected, "line {line:?}");
    })
    .runs(200)
    .check();
}

/// Tear property: `cedict::parse` on arbitrary strings never panics, and
/// anything it accepts satisfies the documented shape (usable headwords
/// without spaces, trimmed reading, non-empty trimmed senses without `/`).
#[tear_pbt::test]
fn cedict_parse_arbitrary_never_panics() {
    use tear_pbt::prelude::*;

    let case = r#gen::string_of(
        r#gen::constant_from(['a', ' ', '[', ']', '/', '#', '\r', '\t', '中', '\0', 'é', ',', ':', '1']),
        0..=48usize,
    );

    property(case, |_cx, text| {
        if let Some(entry) = cedict::parse(&text) {
            prop_assert!(oracle_usable(&entry.traditional) && !entry.traditional.contains(' '), "{text:?}");
            prop_assert!(oracle_usable(&entry.simplified) && !entry.simplified.contains(' '), "{text:?}");
            prop_assert_eq!(entry.reading, entry.reading.trim(), "{text:?}");
            prop_assert!(!entry.senses.is_empty(), "{text:?}");
            prop_assert!(entry.senses.iter().all(|s| !s.is_empty() && s.trim() == s && !s.contains('/')), "{text:?}");
        }
    })
    .runs(200)
    .check();
}

/// Tear property (CONJECTURED): `cedict::pinyin` is idempotent —
/// `pinyin(pinyin(s)) == pinyin(s)` — over numbered syllables, bare
/// letters and punctuation tokens, joined by single or double spaces.
#[tear_pbt::test]
fn cedict_pinyin_is_idempotent() {
    use tear_pbt::prelude::*;

    let letters = r#gen::constant_from(['a', 'e', 'i', 'o', 'u', 'v', 'V', 'm', 'n', 'g', 'z', ':', 'A', 'E', 'U']);
    let syllable_tok = r#gen::tuple((
        r#gen::string_of(letters, 1..=5usize),
        r#gen::option(r#gen::constant_from(['1', '2', '3', '4', '5'])),
    ))
    .map(|(body, tone)| match tone {
        Some(d) => format!("{body}{d}"),
        None => body,
    });
    let tok = r#gen::one_of([
        r#gen::constant_from([
            "zhong1", "guo2", "lu:4", "lv4", "nu:", "le5", "ng2", "m4", "A", "V", "huo4", "·", ",", "r5", "ou3", "ei2",
            "U:3", "lV4", "a·3", "x9", ":", "U:",
        ])
        .map(|s: &str| s.to_owned()),
        syllable_tok,
    ]);
    let case = r#gen::tuple((r#gen::vec(tok, 0..=5usize), r#gen::bool()))
        .map(|(ts, wide)| ts.join(if wide { "  " } else { " " }));

    property(case, |_cx, text| {
        let once = cedict::pinyin(&text);
        prop_assert_eq!(cedict::pinyin(&once), once, "input {text:?}");
    })
    .runs(200)
    .check();
}

/// Tear property: `cedict::pinyin` on a single syllable token loses the
/// tone digit, gains at most one precomposed tone vowel, tone 5 gains
/// none (and bare/`5` tokens get only the documented `u:`/`v` → `ü`
/// substitutions).
#[tear_pbt::test]
fn cedict_pinyin_token_hygiene() {
    use tear_pbt::prelude::*;

    const MARKED: &str = "āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜĀÁǍÀĒÉĚÈĪÍǏÌŌÓǑÒŪÚǓÙǕǗǙǛḿńḾŃ";
    let marked_count = |s: &str| s.chars().filter(|c| MARKED.contains(*c)).count();
    let letters =
        r#gen::constant_from(['a', 'e', 'i', 'o', 'u', 'v', 'V', 'm', 'n', 'g', 'z', 'r', 'l', ':', 'A', 'E', 'U']);
    let case = r#gen::tuple((
        r#gen::string_of(letters, 1..=6usize),
        r#gen::option(r#gen::constant_from(['1', '2', '3', '4', '5'])),
    ));

    property(case, |_cx, (body, tone)| {
        let token = match tone {
            Some(d) => format!("{body}{d}"),
            None => body.clone(),
        };
        let out = cedict::pinyin(&token);
        match tone {
            None => prop_assert_eq!(out, body.replace("u:", "ü").replace("U:", "Ü"), "token {token:?}"),
            Some('5') => {
                let expected = body.replace("u:", "ü").replace("U:", "Ü").replace('v', "ü").replace('V', "Ü");
                prop_assert_eq!(out, expected, "token {token:?}");
                prop_assert_eq!(marked_count(&out), 0, "tone 5 must not mark: {token:?} -> {out:?}");
            }
            Some(_) => {
                prop_assert!(!out.chars().any(|c| c.is_ascii_digit()), "tone digit survived: {token:?} -> {out:?}");
                prop_assert!(marked_count(&out) <= 1, "more than one tone mark: {token:?} -> {out:?}");
            }
        }
    })
    .runs(200)
    .check();
}

/// Tear property: `gcide::Collector` against exact oracles — normal
/// entries (several `<ent>` words, repeated words joined with `<br>` in
/// source order), word-list paragraphs (>8 `<ent>` words become per-word
/// short articles) — plus token-soup fuzz. GCIDE comments and
/// `[<source>…</source>]` notes never survive into an article; after
/// `finish()`, every synonym's target is an article key; fuzz never panics.
#[tear_pbt::test]
fn gcide_collector_matches_oracle() {
    use tear_pbt::prelude::*;

    let entry_word = r#gen::constant_from(["Zest", "Zebra", "Run", "Word One", "café", "Ze\"bra", "Un*zip"]);
    let any_word = r#gen::one_of([
        entry_word.map(|s: &str| s.to_owned()),
        r#gen::constant_from(["", "x\0y"]).map(|s: &str| s.to_owned()),
    ]);
    let def = r#gen::constant_from([
        "Alpha def.",
        "Beta & gamma.",
        "café note.",
        "See  spots.",
        ",leading comma.",
        " ",
        "Plain text here.",
    ]);
    let normal_entry = r#gen::tuple((
        r#gen::constant_from(["Zest", "Zebra", "Run", "Word One", "café", "Ze\"bra", "Un*zip"])
            .map(|s: &str| s.to_owned()),
        r#gen::vec(any_word, 0..=2usize),
        r#gen::vec(def, 0..=2usize),
    ));
    let normal = r#gen::vec(normal_entry, 1..=3usize).map(|entries| {
        let mut text = String::new();
        let mut expected: BTreeMap<String, String> = BTreeMap::new();
        for (primary, extras, defs) in &entries {
            text.push_str("<p>");
            for w in std::iter::once(primary).chain(extras) {
                text.push_str(&format!("<ent>{w}</ent><br/>"));
            }
            text.push_str("</p><-- ZXQCOMMENT -->");
            for d in defs {
                text.push_str(&format!("<p>{d} [<source>ZXQNOTE</source>] <-- ZXQCOMMENT --></p>"));
            }
            let html: String = defs
                .iter()
                .filter_map(|d| {
                    let body = gcide_def_body(d);
                    (!body.is_empty()).then(|| format!("<p>{body}</p>"))
                })
                .collect();
            if html.is_empty() {
                continue;
            }
            let mut seen: Vec<String> = Vec::new();
            for w in std::iter::once(primary).chain(extras) {
                let w = gcide_head_plain(w);
                if oracle_usable(&w) && !seen.contains(&w) {
                    seen.push(w.clone());
                    let article = expected.entry(w).or_default();
                    if !article.is_empty() {
                        article.push_str("<br>");
                    }
                    article.push_str(&html);
                }
            }
        }
        (text, Some(expected), "normal".to_string())
    });

    let list_item = r#gen::tuple((
        r#gen::constant_from(["Una", "Unb", "Unc", "Und", "Une", "Unf", "Ung", "Unh", "Uni", "Unj", "Unk", "Unl"])
            .map(|s: &str| s.to_owned()),
        r#gen::bool(),
    ));
    let word_list = r#gen::unique_vec_by(list_item, 9..=12usize, |t: &(String, bool)| t.0.clone()).map(|items| {
        let mut text = String::from("<p>");
        for (w, _) in &items {
            text.push_str(&format!("<ent>{w}</ent>"));
        }
        let mut expected: BTreeMap<String, String> = BTreeMap::new();
        for (i, (w, inc)) in items.iter().enumerate() {
            if *inc {
                text.push_str(&format!("<hw>{w}</hw> <def>See item{i}.</def><br/>"));
                expected.insert(w.clone(), format!("<p>See item{i}.</p>"));
            }
        }
        text.push_str("</p>");
        (text, Some(expected), "word-list".to_string())
    });

    let fuzz_tok = r#gen::constant_from([
        "<p>",
        "</p>",
        "<ent>",
        "</ent>",
        "<hw>",
        "</hw>",
        "<wf>",
        "</wf>",
        "<conjf>",
        "</conjf>",
        "<asp>",
        "</asp>",
        "<source>",
        "</source>",
        "[",
        "]",
        "<--",
        "-->",
        "<q>",
        "</q>",
        "word",
        "<br/>",
        "<",
        ">",
        "/",
        "<grk>",
        "</grk>",
        "<table>",
        "</table>",
        "<pr>",
        "</pr>",
        " ",
        "\n",
    ]);
    let fuzz = r#gen::tuple((r#gen::vec(fuzz_tok, 0..=32usize), r#gen::bool()))
        .map(|(ts, spaced)| (ts.join(if spaced { " " } else { "" }), None, "fuzz".to_string()));

    let case = r#gen::one_of([normal, word_list, fuzz]);

    property(case, |cx, (text, expected, kind)| {
        cx.collect(&kind);
        let mut collector = gcide::Collector::default();
        collector.add(&text);
        let dict = collector.finish();
        let keys: HashSet<&str> = dict.articles.iter().map(|(w, _)| w.as_str()).collect();
        for (form, lemma) in &dict.synonyms {
            prop_assert!(keys.contains(lemma.as_str()), "synonym {form:?} points at missing {lemma:?}");
        }
        for (w, a) in &dict.articles {
            prop_assert!(
                !a.contains("ZXQCOMMENT") && !a.contains("ZXQNOTE"),
                "stripped material survived in {w:?}: {a:?}"
            );
            prop_assert!(
                !a.contains("<source") && !a.contains("<ent") && !a.contains("<hw"),
                "raw GCIDE markup survived in {w:?}: {a:?}"
            );
        }
        if let Some(expected) = &expected {
            let exp: Vec<(String, String)> = expected.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            prop_assert_eq!(dict.articles, exp, "input {text:?}");
            prop_assert!(dict.synonyms.is_empty(), "template text has no forms: {:?}", dict.synonyms);
        }
    })
    .runs(200)
    .check();
}

/// Tear property: `kaikki::read` hygiene over template-built JSONL entries
/// (words/forms/targets from small pools incl. case variants, `"-"`,
/// multiword, empty, NUL-bearing and >255-byte strings) and generated
/// filters. Each output dictionary holds only entries of its filter's
/// language (`None` = all), definitely-article words are present, and
/// every synonym `(f, l)` has `l` among the articles, `fold(f) ≠ fold(l)`,
/// and a usable `f` (≤255 B, no NUL, no space unless the lemma has one,
/// `f ≠ "-"`).
///
/// KNOWN BUG (same as `kaikki_pointer_synonyms_are_usable` below): the
/// pointer path inserts synonyms unguarded, so a form-of entry `Run`
/// pointing at `run` yields `("Run", "run")` — fold-equal to its lemma.
/// The pinned example below is that minimal case.
#[should_panic(expected = "Minimal counterexample")]
#[tear_pbt::test]
fn kaikki_filters_partition_languages_and_synonym_forms_are_usable() {
    use tear_pbt::prelude::*;

    /// Oracle metadata for one generated entry.
    #[derive(Clone, Debug)]
    struct Meta {
        word: String,
        lang: String,
        usable: bool,
        definite: bool,
    }

    let word = r#gen::one_of([
        r#gen::constant_from(["run", "Run", "go", "GO", "hund", "Hund", "has run", "-", "a b", "set"])
            .map(|s: &str| s.to_owned()),
        r#gen::constant("x".repeat(300)),
        r#gen::constant("x\0y".to_string()),
        r#gen::constant(String::new()),
    ]);
    let gloss = r#gen::constant_from(["to move swiftly", "", " ", "past of go", "dog", "thing"]);
    let glosses = r#gen::one_of([
        r#gen::vec(gloss.clone(), 1..=1usize),
        r#gen::vec(gloss, 2..=2usize),
        r#gen::constant(Vec::<&str>::new()),
    ]);
    let target = r#gen::one_of([
        r#gen::constant_from(["run", "Run", "go", "GO", "has run", "-", "", " run "]).map(|s: &str| s.to_owned()),
        word.clone(),
    ]);
    // (glosses, form-of kind [0 none, 1 form_of, 2 alt_of, 3 both], target)
    let sense = r#gen::tuple((glosses, r#gen::usize_range(0..=3usize), target));
    // (form, tags kind [0 none, 1 plural, 2 table-tags])
    let form = r#gen::tuple((word.clone(), r#gen::usize_range(0..=2usize)));
    let entry = r#gen::tuple((
        word,
        r#gen::constant_from(["en", "de", "fr"]).map(|s: &str| s.to_owned()),
        r#gen::vec(sense, 1..=2usize),
        r#gen::vec(form, 0..=2usize),
    ));
    let case = r#gen::tuple((
        r#gen::vec(entry, 1..=4usize),
        r#gen::vec(
            r#gen::option(r#gen::constant_from(["en", "de", "fr", "xx"])).map(|o| o.map(|s| s.to_owned())),
            1..=3usize,
        ),
    ))
    .map(|(entries, filter_langs)| {
        let mut lines = Vec::new();
        let mut metas = Vec::new();
        for (word, lang, senses, forms) in &entries {
            let sense_vals: Vec<serde_json::Value> = senses
                .iter()
                .map(|(glosses, kind, target)| {
                    let mut m = serde_json::Map::new();
                    m.insert("glosses".into(), serde_json::json!(glosses));
                    let t = serde_json::json!([{"word": target}]);
                    if *kind == 1 || *kind == 3 {
                        m.insert("form_of".into(), t.clone());
                    }
                    if *kind == 2 || *kind == 3 {
                        m.insert("alt_of".into(), t);
                    }
                    serde_json::Value::Object(m)
                })
                .collect();
            let form_vals: Vec<serde_json::Value> = forms
                .iter()
                .map(|(f, tags)| {
                    let tags: Vec<&str> = match tags {
                        1 => vec!["plural"],
                        2 => vec!["table-tags"],
                        _ => vec![],
                    };
                    serde_json::json!({"form": f, "tags": tags})
                })
                .collect();
            let line = serde_json::json!({
                "word": word, "pos": "noun", "lang_code": lang,
                "senses": sense_vals, "forms": form_vals,
            });
            lines.push(line.to_string());

            let has_part = senses.iter().any(|(g, _, _)| g.last().is_some_and(|l| !l.trim().is_empty()));
            let glossed: Vec<_> = senses.iter().filter(|(g, _, _)| g.iter().any(|x| !x.trim().is_empty())).collect();
            let all_form = !glossed.is_empty() && glossed.iter().all(|(_, k, _)| *k != 0);
            let mut targets: Vec<String> = Vec::new();
            for (_, k, t) in &glossed {
                if *k != 0 {
                    let tt = t.trim().to_owned();
                    if !tt.is_empty() && tt != *word {
                        targets.push(tt);
                    }
                }
            }
            let pointer_path = has_part && all_form && !targets.is_empty();
            metas.push(Meta {
                word: word.clone(),
                lang: lang.clone(),
                usable: oracle_usable(word),
                definite: has_part && !pointer_path,
            });
        }
        (lines.join("\n"), metas, filter_langs)
    });

    property(case, |cx, (input, metas, filter_langs)| {
        cx.collect(&format!("{} filters", filter_langs.len()));
        let filters: Vec<kaikki::Filter> =
            filter_langs.iter().map(|l| kaikki::Filter { lang: l.clone(), compact: false }).collect();
        let dicts = match kaikki::read(input.as_bytes(), &filters) {
            Ok(d) => d,
            Err(e) => {
                prop_assert!(false, "template JSONL must parse: {e:#}\ninput:\n{input}");
                unreachable!()
            }
        };
        prop_assert_eq!(dicts.len(), filters.len());
        for (dict, lang) in dicts.iter().zip(&filter_langs) {
            let matches = |m: &Meta| lang.as_ref().is_none_or(|l| l == &m.lang);
            let allowed: HashSet<&str> =
                metas.iter().filter(|m| m.usable && matches(m)).map(|m| m.word.as_str()).collect();
            for (w, _) in &dict.articles {
                prop_assert!(allowed.contains(w.as_str()), "article {w:?} not of language {lang:?}");
            }
            for m in metas.iter().filter(|m| m.usable && m.definite && matches(m)) {
                prop_assert!(
                    dict.articles.iter().any(|(w, _)| w == &m.word),
                    "definite article {:?} missing (lang {lang:?})",
                    m.word
                );
            }
            let keys: HashSet<&str> = dict.articles.iter().map(|(w, _)| w.as_str()).collect();
            for (f, l) in &dict.synonyms {
                prop_assert!(keys.contains(l.as_str()), "synonym {f:?} -> missing lemma {l:?}");
                prop_assert!(fold(f) != fold(l), "synonym {f:?} folds to its lemma {l:?}");
                prop_assert!(f.len() <= 255 && !f.contains('\0') && f != "-", "unusable synonym form {f:?}");
                prop_assert!(l.contains(' ') || !f.contains(' '), "multiword form {f:?} for single-word lemma {l:?}");
            }
        }
    })
    .runs(200)
    .failure_dir("none")
    .example((
        "{\"word\":\"run\",\"pos\":\"noun\",\"lang_code\":\"en\",\"senses\":[{\"glosses\":[\"to move swiftly\",\"to move swiftly\"]}],\"forms\":[]}\n{\"word\":\"Run\",\"pos\":\"noun\",\"lang_code\":\"en\",\"senses\":[{\"glosses\":[\"to move swiftly\"],\"form_of\":[{\"word\":\"run\"}]}],\"forms\":[]}"
            .to_owned(),
        vec![
            Meta { word: "run".to_owned(), lang: "en".to_owned(), usable: true, definite: true },
            Meta { word: "Run".to_owned(), lang: "en".to_owned(), usable: true, definite: false },
        ],
        vec![None],
    ))
    .check();
}

/// Tear property: `kaikki::read` pointer (form-of) synonyms obey the same
/// hygiene as form synonyms. A form-of entry whose only gloss points at an
/// article word becomes a synonym of it — but only with a usable,
/// non-fold-equal, single-word form: the `add` path guards `forms` that
/// way, and a pointer synonym must not slip past it (a target that is a
/// case variant of the entry word folds to the word itself; `"-"` and
/// multiword targets are scaffolding, not forms).
///
/// KNOWN BUG (kaikki.rs `Collector::add`/`finish`, the pointer path):
/// pointer synonyms are inserted with no hygiene at all — a form-of entry
/// `run` pointing at `Run` yields the synonym `("run", "Run")`, which
/// folds to its own lemma (the writer tolerates it, but the reader's
/// fold-equality searches then return the article twice). Minimal
/// counterexample: `run` (form-of `Run`) + definite `Run`. Replay token
/// from the hunt: `tpbt1_VFBCVAEAcqrbivWMFc8CAAoAAQIAAwAAAgQAAgMAAb9uznE`.
#[should_panic(expected = "Minimal counterexample")]
#[tear_pbt::test]
fn kaikki_pointer_synonyms_are_usable() {
    use tear_pbt::prelude::*;

    let pair = r#gen::constant_from([
        ("run", "Run"),
        ("Run", "run"),
        ("go", "GO"),
        ("GO", "go"),
        ("ran", "-"),
        ("has run", "run"),
        ("run", "has run"),
        ("ran", "run"),
        ("x\0y", "run"),
        ("run", "x\0y"),
    ]);
    let case = r#gen::tuple((pair, r#gen::bool())).map(|((word, target), target_definite)| {
        let pointer = serde_json::json!({
            "word": word, "pos": "verb", "lang_code": "en",
            "senses": [{"glosses": ["past of x"], "form_of": [{"word": target}]}],
        })
        .to_string();
        let definite = serde_json::json!({
            "word": target, "pos": "noun", "lang_code": "en",
            "senses": [{"glosses": ["a thing"]}],
        })
        .to_string();
        let input = if target_definite { format!("{pointer}\n{definite}") } else { pointer };
        (input, word.to_owned(), target.to_owned())
    });

    property(case, |cx, (input, word, target)| {
        let dicts = kaikki::read(input.as_bytes(), &[kaikki::Filter { lang: None, compact: false }]).unwrap();
        let dict = &dicts[0];
        let keys: HashSet<&str> = dict.articles.iter().map(|(w, _)| w.as_str()).collect();
        for (f, l) in &dict.synonyms {
            prop_assert!(keys.contains(l.as_str()), "synonym {f:?} -> missing lemma {l:?}");
            prop_assert!(fold(f) != fold(l), "synonym {f:?} folds to its lemma {l:?}");
            prop_assert!(f.len() <= 255 && !f.contains('\0') && f != "-", "unusable synonym form {f:?}");
            prop_assert!(l.contains(' ') || !f.contains(' '), "multiword form {f:?} for lemma {l:?}");
        }
        cx.collect(if dict.synonyms.iter().any(|(f, l)| f == &word && l == &target) {
            "pointer synonym formed"
        } else {
            "no pointer synonym"
        });
    })
    .runs(200)
    .failure_dir("none")
    .example((
        "{\"word\":\"run\",\"pos\":\"verb\",\"lang_code\":\"en\",\"senses\":[{\"glosses\":[\"past of x\"],\"form_of\":[{\"word\":\"Run\"}]}]}\n{\"word\":\"Run\",\"pos\":\"noun\",\"lang_code\":\"en\",\"senses\":[{\"glosses\":[\"a thing\"]}]}"
            .to_owned(),
        "run".to_owned(),
        "Run".to_owned(),
    ))
    .check();
}
