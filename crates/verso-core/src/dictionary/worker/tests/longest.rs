//! Longest match around a long-pressed word: an all-Han window's split word
//! first (bidirectional maximum matching), then spans covering the word in
//! unspaced scripts and Vietnamese, phrases from it in other languages, the
//! word alone as the fallback, and lookups without context.

use super::*;

/// A context of `units`, joined by `separator`, with `anchor` selected.
fn window(units: &[&str], separator: &str, anchor: usize) -> ContextWindow {
    let mut context = ContextWindow { anchor, ..Default::default() };
    for (i, unit) in units.iter().enumerate() {
        if i > 0 {
            context.text.push_str(separator);
        }
        let start = context.text.len();
        context.text.push_str(unit);
        context.units.push(start..context.text.len());
    }
    context
}
fn lookup_window(f: &Fixture, context: ContextWindow, language: &str) -> Reply {
    lookup_window_in(f, context, Selection { language: language.into(), ..Default::default() })
}
fn lookup_window_in(f: &Fixture, context: ContextWindow, selection: Selection) -> Reply {
    let query = context.text[context.units[context.anchor].clone()].to_owned();
    let id = f.worker.lookup_context(query, false, selection, Some(context));
    loop {
        let reply = f.reply(id).0;
        if reply.complete {
            return reply;
        }
    }
}
/// Each dictionary's matched text and units, in set order.
fn matched(reply: &Reply) -> Vec<(&str, Option<std::ops::Range<usize>>)> {
    reply.matches.iter().map(|m| (m.query.as_str(), m.units.clone())).collect()
}

#[test]
fn unspaced_scripts_and_vietnamese_match_the_longest_span_covering_the_tapped_unit() {
    let f = Fixture::new();
    install_entries(
        &f.join("dictionaries/a.ifo"),
        "A",
        &[
            ("中", "middle"),
            ("中国人", "Chinese person"),
            ("是中", "a crossing span"),
            ("人民", "people"),
            ("ดื่ม", "drink"),
            ("น้ำ", "water"),
            ("น้ำเย็น", "cold water"),
            ("sinh viên", "student"),
        ],
        &[],
    );
    install_entries(&f.join("dictionaries/b.ifo"), "B", &[("中国", "China"), ("国人", "compatriot")], &[]);
    let chinese = ["他", "是", "中", "国", "人", "民"];
    // The split now decides in the all-Han window, not the longest span.
    // In A both directions split 他|是中|国|人民, so 中 gives 是中, crossing
    // the old longest 中国人's start. At 国 the split's piece is single, so
    // the fallback spans find 中国人.
    let reply = lookup_window(&f, window(&chinese, "", 2), "zh");
    assert_eq!(definition(&reply).0, vec!["是中"]);
    // B's forward split is 他|是|中国|人|民, backward 他|是|中|国人|民; the
    // stretch 2..5 ties on pieces and singles, so backward wins. At 中 its
    // piece is single, so the fallback spans give 中国 (starting at the tap);
    // at 国 the piece is 国人.
    assert_eq!(matched(&reply), vec![("是中", Some(1..3)), ("中国", Some(2..4))]);
    let reply = lookup_window(&f, window(&chinese, "", 3), "zh");
    assert_eq!(definition(&reply).0, vec!["中国人"]);
    assert_eq!(matched(&reply), vec![("中国人", Some(2..5)), ("国人", Some(3..5))]);
    // A window with kana keeps the longest covering span; of equal ones,
    // the one starting at the tap (B's 国人 over 中国).
    let mixed = ["他", "是", "中", "国", "人", "民", "の"];
    let reply = lookup_window(&f, window(&mixed, "", 2), "ja");
    assert_eq!(matched(&reply), vec![("中国人", Some(2..5)), ("中国", Some(2..4))]);
    let reply = lookup_window(&f, window(&mixed, "", 3), "ja");
    assert_eq!(matched(&reply), vec![("中国人", Some(2..5)), ("国人", Some(3..5))]);
    // Thai clusters keep their marks, so a word's text is whole.
    let thai = ["ดื่", "ม", "น้ำ", "เ", "ย็", "น"];
    let reply = lookup_window(&f, window(&thai, "", 1), "th");
    assert_eq!(matched(&reply), vec![("ดื่ม", Some(0..2))]);
    let reply = lookup_window(&f, window(&thai, "", 2), "th");
    assert_eq!(matched(&reply), vec![("น้ำเย็น", Some(2..6))]);
    // Vietnamese words are spaced syllables: tapping the second still finds
    // the word, which elsewhere only a phrase starting at the tap would.
    let vietnamese = ["là", "sinh", "viên", "giỏi"];
    let reply = lookup_window(&f, window(&vietnamese, " ", 2), "vi");
    assert_eq!(matched(&reply), vec![("sinh viên", Some(1..3))]);
    assert_eq!(lookup_window(&f, window(&vietnamese, " ", 2), "en").state, Some(State::NoResult));
    // A set listing English first still does so in a Vietnamese book.
    edit(&f.worker, Edit::Create { id: "mixed".into(), name: "mixed".into() });
    edit(&f.worker, Edit::Languages { set: "mixed".into(), languages: vec!["en".into(), "vi".into()] });
    edit(&f.worker, Edit::Disabled { set: "mixed".into(), dictionary: "a.ifo".into(), disabled: false });
    let selection = Selection { book_set: Some("mixed".into()), language: "vi".into(), ..Default::default() };
    let reply = lookup_window_in(&f, window(&vietnamese, " ", 2), selection);
    assert_eq!(matched(&reply), vec![("sinh viên", Some(1..3))]);
}

#[test]
fn han_split_word_beats_a_longer_crossing_entry() {
    let f = Fixture::new();
    install_entries(
        &f.join("dictionaries/a.ifo"),
        "A",
        &[("研究", "research"), ("研究生", "graduate student"), ("生命", "life")],
        &[],
    );
    // 研究 / 生命, not 研究生 (the plan's example): in 研究生命 alone,
    // forward is 研究生|命 and backward 研究|生命; they share only the
    // window's ends, so the stretch is the whole window, tied on pieces,
    // and backward has no single, so it wins. The longer crossing entry
    // 研究生 never wins.
    let text = ["研", "究", "生", "命"];
    for (anchor, word, units) in [(0, "研究", 0..2), (1, "研究", 0..2), (2, "生命", 2..4), (3, "生命", 2..4)] {
        let reply = lookup_window(&f, window(&text, "", anchor), "zh");
        assert_eq!(matched(&reply), vec![(word, Some(units))], "{anchor}");
    }
}

#[test]
fn spaced_languages_match_a_phrase_from_the_tapped_word_or_the_word_alone() {
    let f = Fixture::new();
    install_entries(
        &f.join("dictionaries/a.ifo"),
        "A",
        &[("in", "inside"), ("in spite of", "despite"), ("spite", "malice"), ("look", "see"), ("look up", "search")],
        &[],
    );
    let words = ["in", "spite", "of", "the", "rain"];
    let reply = lookup_window(&f, window(&words, " ", 0), "en");
    assert_eq!(definition(&reply), (vec!["in spite of"], None));
    assert_eq!(matched(&reply), vec![("in spite of", Some(0..3))]);
    // Phrases start at the tapped word: "spite of" isn't one, so the word alone.
    let reply = lookup_window(&f, window(&words, " ", 1), "en");
    assert_eq!(matched(&reply), vec![("spite", Some(1..2))]);
    // Phrases match exactly; the word alone still finds its base forms.
    let reply = lookup_window(&f, window(&["looked", "up", "the", "word"], " ", 0), "en");
    assert_eq!(definition(&reply), (vec!["look"], Some(1)));
    assert_eq!(matched(&reply), vec![("looked", Some(0..1))]);
}

#[test]
fn a_lookup_without_context_or_for_another_word_matches_the_query_alone() {
    let f = Fixture::new();
    install_entries(&f.join("dictionaries/a.ifo"), "A", &[("in", "inside"), ("in spite of", "despite")], &[]);
    // A dragged selection or a typed query has no context.
    assert_eq!(matched(&f.lookup("in")), vec![("in", None)]);
    // A context whose selected unit isn't the query (an edited query) is ignored.
    let context = window(&["in", "spite", "of"], " ", 0);
    let selection = Selection::default();
    let id = f.worker.lookup_context("In".into(), false, selection, Some(context));
    let reply = loop {
        let reply = f.reply(id).0;
        if reply.complete {
            break reply;
        }
    };
    assert_eq!(matched(&reply), vec![("In", None)]);
}

#[test]
fn japanese_long_press_and_standalone_deinflection() {
    let f = Fixture::new();
    install_entries(
        &f.join("dictionaries/ja.ifo"),
        "JMdict",
        &[
            ("飲む", "to drink"),
            ("貸す", "to lend"),
            ("ない", "not"),
            ("戻す", "to return"),
            ("取り戻す", "to take back"),
            ("休む", "to rest"),
            ("休み", "rest; holiday"),
            ("話す", "to speak"),
            ("話した", "exact headword entry"),
        ],
        &[],
    );
    // Basic long-press on 飲 in 飲んで -> 飲む (units 0..3, forms: Some(1)).
    let reply = lookup_window(&f, window(&["飲", "ん", "で"], "", 0), "ja");
    assert_eq!(definition(&reply), (vec!["飲む"], Some(1)));
    assert_eq!(matched(&reply), vec![("飲んで", Some(0..3))]);

    // Mid-sentence tap: 水を飲んでいたよ tapping 飲 (anchor 2) -> 飲む (2..7),
    // prioritizing start == anchor so prefixed spans don't starve it.
    let sentence = ["水", "を", "飲", "ん", "で", "い", "た", "よ"];
    let reply = lookup_window(&f, window(&sentence, "", 2), "ja");
    assert_eq!(definition(&reply), (vec!["飲む"], Some(1)));
    assert_eq!(matched(&reply), vec![("飲んでいた", Some(2..7))]);

    // Compound verb tap after start: 取り戻した tapping 戻 (anchor 2) -> 取り戻す (0..5)
    // even when shorter suffix 戻す is also in the dictionary.
    let compound = ["取", "り", "戻", "し", "た"];
    let reply = lookup_window(&f, window(&compound, "", 2), "ja");
    assert_eq!(definition(&reply), (vec!["取り戻す"], Some(1)));
    assert_eq!(matched(&reply), vec![("取り戻した", Some(0..5))]);

    // Tapping inside an inflection suffix: 貸さなかった tapping な (anchor 2) -> 貸す (0..6)
    // even when shorter suffix ない is also in the dictionary.
    let suffix_tap = ["貸", "さ", "な", "か", "っ", "た"];
    let reply = lookup_window(&f, window(&suffix_tap, "", 2), "ja");
    assert_eq!(definition(&reply), (vec!["貸す"], Some(1)));
    assert_eq!(matched(&reply), vec![("貸さなかった", Some(0..6))]);

    // Longer deinflected verb beats shorter exact prefix noun: 休みました -> 休む over 休み.
    let polite = ["休", "み", "ま", "し", "た"];
    let reply = lookup_window(&f, window(&polite, "", 0), "ja");
    assert_eq!(definition(&reply), (vec!["休む"], Some(1)));
    assert_eq!(matched(&reply), vec![("休みました", Some(0..5))]);

    // Exact match beats deinflection at equal length: 話した exact beats 話す.
    let exact = ["話", "し", "た"];
    let reply = lookup_window(&f, window(&exact, "", 0), "ja");
    assert_eq!(definition(&reply), (vec!["話した"], None));
    assert_eq!(matched(&reply), vec![("話した", Some(0..3))]);

    // Dragged/typed lookup without context: 貸さなかった -> 貸す, including with
    // trailing/surrounding punctuation (貸さなかった。, 「飲んで」).
    let reply = lookup_book(&f, "貸さなかった", None, "ja");
    assert_eq!(definition(&reply), (vec!["貸す"], Some(1)));
    assert_eq!(matched(&reply), vec![("貸さなかった", None)]);

    let reply = lookup_book(&f, "貸さなかった。", None, "ja");
    assert_eq!(definition(&reply), (vec!["貸す"], Some(1)));
    assert_eq!(matched(&reply), vec![("貸さなかった", None)]);

    let reply = lookup_book(&f, "「飲んで」", None, "ja");
    assert_eq!(definition(&reply), (vec!["飲む"], Some(1)));
    assert_eq!(matched(&reply), vec![("飲んで", None)]);
}

#[test]
fn edge_punctuation_fallback_preserves_exact_punctuated_headwords() {
    let f = Fixture::new();
    install_entries(
        &f.join("dictionaries/en.ifo"),
        "English",
        &[("cat", "feline"), ("Mr.", "mister"), ("Mr", "no-dot"), ("コーヒー", "coffee")],
        &[],
    );
    // Exact punctuated headword wins before trimming.
    let reply = lookup_book(&f, "Mr.", None, "en");
    assert_eq!(definition(&reply), (vec!["Mr."], None));
    assert_eq!(matched(&reply), vec![("Mr.", None)]);

    // Trailing punctuation on an inflected English word falls back to trimmed base forms.
    let reply = lookup_book(&f, "cats.", None, "en");
    assert_eq!(definition(&reply), (vec!["cat"], Some(1)));
    assert_eq!(matched(&reply), vec![("cats", None)]);

    // Prolonged sound mark ー (U+30FC) is not stripped as punctuation.
    let reply = lookup_book(&f, "コーヒー。", None, "ja");
    assert_eq!(definition(&reply), (vec!["コーヒー"], None));
    assert_eq!(matched(&reply), vec![("コーヒー", None)]);
}

#[test]
fn japanese_kana_fallback_respects_all_han_explicit_sets_and_stale_context() {
    let f = Fixture::new();
    install_entries(
        &f.join("dictionaries/cjk.ifo"),
        "CJK",
        &[("飲む", "to drink"), ("貸す", "to lend"), ("研究", "research"), ("研究生", "graduate"), ("生命", "life")],
        &[],
    );
    // Untagged and non-CJK ("en") books with kana resolve as Japanese, both
    // via long-press context and standalone query.
    for lang in ["", "en"] {
        let reply = lookup_window(&f, window(&["飲", "ん", "で"], "", 0), lang);
        assert_eq!(definition(&reply), (vec!["飲む"], Some(1)), "lang={lang:?}");
        assert_eq!(matched(&reply), vec![("飲んで", Some(0..3))], "lang={lang:?}");

        let reply = lookup_book(&f, "貸さなかった", None, lang);
        assert_eq!(definition(&reply), (vec!["貸す"], Some(1)), "lang={lang:?}");
    }
    // All-Han Chinese windows stay on the Han split path even in untagged books.
    let reply = lookup_window(&f, window(&["研", "究", "生", "命"], "", 2), "");
    assert_eq!(definition(&reply), (vec!["生命"], None));
    assert_eq!(matched(&reply), vec![("生命", Some(2..4))]);

    // Explicit ["zh"] set stays Chinese and does not deinflect Japanese spans.
    set(&f.worker, "zh", "zh", "cjk.ifo");
    let zh = Selection { book_set: Some("zh".into()), language: "".into(), ..Default::default() };
    let reply = lookup_window_in(&f, window(&["飲", "ん", "で"], "", 0), zh.clone());
    assert_eq!(reply.state, Some(State::NoResult));
    let reply = lookup_book(&f, "貸さなかった", Some("zh"), "");
    assert_eq!(reply.state, Some(State::NoResult));

    // Edited query with stale kana context does not infer "ja".
    let mut inner = inner(&f);
    let mailbox = Arc::new(Mailbox {
        result: Mutex::new(None),
        ready: Condvar::new(),
        session: Mutex::new(None),
        latest: AtomicU64::new(0),
        waker: Waker::new(|| {}),
    });
    let request = Request { id: 1, mailbox: mailbox.clone(), revision: 0 };
    let stale = window(&["飲", "ん", "で"], "", 0);
    inner.lookup_session(&request, "研", "", Some(&stale), false, &|| true);
    let session = mailbox.session.lock().unwrap();
    assert!(session.as_ref().unwrap().form_languages.is_empty(), "stale kana context must not infer ja");
}
