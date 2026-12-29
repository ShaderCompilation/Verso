//! Bounded Japanese base-form guesses (deinflection), built into the binary.
//! Modeled on Yomichan/Yomitan's recursive suffix rules with grammatical
//! category bitflags so invalid rule chains are never generated. Callers must
//! check real dictionary headwords; none of these transformations proves that
//! a word is Japanese or a valid lemma.

use super::{Analyzer, Candidates};
use std::collections::{HashSet, VecDeque};
use unicode_normalization::UnicodeNormalization;

const MAX_QUERY_BYTES: usize = 64;
const MAX_DEPTH: usize = 6;
const MAX_CANDIDATES: usize = 24;

/// Grammatical category bitflags constraining which rules can follow which.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Cond(u16);

impl Cond {
    /// Ichidan verb (`-る`, e.g. `食べる`, `見る`).
    const V1: Self = Self(1 << 0);
    /// Godan verb (`-う/-く/-ぐ/-す/-つ/-ぬ/-ぶ/-む/-る`, including `行く`).
    const V5: Self = Self(1 << 1);
    /// Suru verb (`する`, `コピーする`).
    const VS: Self = Self(1 << 2);
    /// Kuru verb (`来る`, `くる`).
    const VK: Self = Self(1 << 3);
    /// Zuru verb (`ずる`).
    const VZ: Self = Self(1 << 4);
    /// i-adjective (`-い`, including `いい`/`よい`).
    const ADJ_I: Self = Self(1 << 5);
    /// Masu-stem / ren'youkei (`食べ`, `飲み`, `し`, `来`/`き`). Intermediate only.
    const MASU: Self = Self(1 << 6);
    /// Te-form (`食べて`, `飲んで`, `して`, `来て`, `行って`). Intermediate only.
    const TE: Self = Self(1 << 7);
    /// Top-level inflected forms that nothing further attaches to (`-ました`,
    /// `-た`, `-ば`, `-たら`, `-たり`, `-ながら`, `-なさい`, `-ず`, `-ぬ`, `-ん`,
    /// volitional, imperative, colloquial contractions).
    const TOP: Self = Self(1 << 8);

    /// Dictionary-form categories eligible for emission as lookup candidates.
    const TERMINAL: Self = Self(Self::V1.0 | Self::V5.0 | Self::VS.0 | Self::VK.0 | Self::VZ.0 | Self::ADJ_I.0);
    /// Initial BFS state: everything except `MASU` so bare `"" → "る"` never
    /// fires on unstripped input.
    const START: Self = Self(Self::TOP.0 | Self::TERMINAL.0 | Self::TE.0);

    const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

struct Rule {
    kana_in: &'static str,
    kana_out: &'static str,
    rules_in: Cond,
    rules_out: Cond,
}

const fn rule(kana_in: &'static str, kana_out: &'static str, rules_in: Cond, rules_out: Cond) -> Rule {
    Rule { kana_in, kana_out, rules_in, rules_out }
}

/// Static deinflection rules. Irregulars and more specific suffixes come first
/// so BFS emits them before broader rules at the same depth.
const RULES: &[Rule] = &[
    // Irregular i-adjective いい / よい.
    rule("よかった", "よい", Cond::TOP, Cond::ADJ_I),
    rule("よかった", "いい", Cond::TOP, Cond::ADJ_I),
    rule("よかったら", "よい", Cond::TOP, Cond::ADJ_I),
    rule("よかったら", "いい", Cond::TOP, Cond::ADJ_I),
    rule("よかったり", "よい", Cond::TOP, Cond::ADJ_I),
    rule("よかったり", "いい", Cond::TOP, Cond::ADJ_I),
    rule("よくて", "よい", Cond::TOP, Cond::ADJ_I),
    rule("よくて", "いい", Cond::TOP, Cond::ADJ_I),
    rule("よければ", "よい", Cond::TOP, Cond::ADJ_I),
    rule("よければ", "いい", Cond::TOP, Cond::ADJ_I),
    rule("よくない", "よい", Cond::ADJ_I, Cond::ADJ_I),
    rule("よくない", "いい", Cond::ADJ_I, Cond::ADJ_I),
    rule("よさそう", "よい", Cond::TOP, Cond::ADJ_I),
    rule("よさそう", "いい", Cond::TOP, Cond::ADJ_I),
    rule("よく", "よい", Cond::TOP, Cond::ADJ_I),
    rule("よく", "いい", Cond::TOP, Cond::ADJ_I),
    // i-adjective past / conditional / representative / te / adverbial.
    rule("かったら", "い", Cond::TOP, Cond::ADJ_I),
    rule("かったり", "い", Cond::TOP, Cond::ADJ_I),
    rule("かった", "い", Cond::TOP, Cond::ADJ_I),
    rule("くて", "い", Cond::TOP, Cond::ADJ_I),
    rule("ければ", "い", Cond::TOP, Cond::ADJ_I),
    rule("くない", "い", Cond::ADJ_I, Cond::ADJ_I),
    rule("さそう", "い", Cond::TOP, Cond::ADJ_I),
    rule("く", "い", Cond::TOP, Cond::ADJ_I),
    // Polite & masu-stem suffixes.
    rule("ませんでした", "", Cond::TOP, Cond::MASU),
    rule("ました", "", Cond::TOP, Cond::MASU),
    rule("ません", "", Cond::TOP, Cond::MASU),
    rule("ましょう", "", Cond::TOP, Cond::MASU),
    rule("まして", "", Cond::TOP.or(Cond::TE), Cond::MASU),
    rule("ます", "", Cond::TOP, Cond::MASU),
    rule("なさい", "", Cond::TOP, Cond::MASU),
    rule("ながら", "", Cond::TOP, Cond::MASU),
    rule("そう", "", Cond::TOP, Cond::MASU),
    rule("そう", "い", Cond::TOP, Cond::ADJ_I),
    rule("たい", "", Cond::ADJ_I, Cond::MASU),
    rule("すぎる", "", Cond::V1, Cond::MASU),
    rule("すぎる", "い", Cond::V1, Cond::ADJ_I),
    rule("過ぎる", "", Cond::V1, Cond::MASU),
    rule("過ぎる", "い", Cond::V1, Cond::ADJ_I),
    rule("にくい", "", Cond::ADJ_I, Cond::MASU),
    rule("やすい", "", Cond::ADJ_I, Cond::MASU),
    // Past / conditional -たら / representative -たり -> te-form (identical stem
    // changes for all verbs: godan, ichidan, する, 来る, 行く).
    rule("たら", "て", Cond::TOP, Cond::TE),
    rule("だら", "で", Cond::TOP, Cond::TE),
    rule("たり", "て", Cond::TOP, Cond::TE),
    rule("だり", "で", Cond::TOP, Cond::TE),
    rule("た", "て", Cond::TOP, Cond::TE),
    rule("だ", "で", Cond::TOP, Cond::TE),
    // Colloquial negative & te-contractions.
    rule("なくちゃ", "ない", Cond::TOP, Cond::ADJ_I),
    rule("なきゃ", "ない", Cond::TOP, Cond::ADJ_I),
    rule("ちゃう", "て", Cond::V5, Cond::TE),
    rule("じゃう", "で", Cond::V5, Cond::TE),
    rule("ちゃ", "て", Cond::TOP, Cond::TE),
    rule("じゃ", "で", Cond::TOP, Cond::TE),
    rule("てください", "て", Cond::TOP, Cond::TE),
    rule("でください", "で", Cond::TOP, Cond::TE),
    rule("とく", "て", Cond::V5, Cond::TE),
    rule("どく", "で", Cond::V5, Cond::TE),
    // Progressive & te-form auxiliaries.
    rule("ている", "て", Cond::V1, Cond::TE),
    rule("でいる", "で", Cond::V1, Cond::TE),
    rule("てる", "て", Cond::V1, Cond::TE),
    rule("でる", "で", Cond::V1, Cond::TE),
    rule("ていく", "て", Cond::V5, Cond::TE),
    rule("でいく", "で", Cond::V5, Cond::TE),
    rule("て行く", "て", Cond::V5, Cond::TE),
    rule("で行く", "で", Cond::V5, Cond::TE),
    rule("てく", "て", Cond::V5, Cond::TE),
    rule("でく", "で", Cond::V5, Cond::TE),
    rule("てくる", "て", Cond::VK, Cond::TE),
    rule("でくる", "で", Cond::VK, Cond::TE),
    rule("て来る", "て", Cond::VK, Cond::TE),
    rule("で来る", "で", Cond::VK, Cond::TE),
    rule("ておく", "て", Cond::V5, Cond::TE),
    rule("でおく", "で", Cond::V5, Cond::TE),
    rule("てしまう", "て", Cond::V5, Cond::TE),
    rule("でしまう", "で", Cond::V5, Cond::TE),
    // Te-form -> dictionary form (irregulars before general godan/ichidan).
    rule("行って", "行く", Cond::TE, Cond::V5),
    rule("いって", "いく", Cond::TE, Cond::V5),
    rule("して", "する", Cond::TE, Cond::VS),
    rule("来て", "来る", Cond::TE, Cond::VK),
    rule("きて", "くる", Cond::TE, Cond::VK),
    rule("って", "う", Cond::TE, Cond::V5),
    rule("って", "つ", Cond::TE, Cond::V5),
    rule("って", "る", Cond::TE, Cond::V5),
    rule("いて", "く", Cond::TE, Cond::V5),
    rule("いで", "ぐ", Cond::TE, Cond::V5),
    rule("して", "す", Cond::TE, Cond::V5),
    rule("んで", "む", Cond::TE, Cond::V5),
    rule("んで", "ぶ", Cond::TE, Cond::V5),
    rule("んで", "ぬ", Cond::TE, Cond::V5),
    rule("て", "る", Cond::TE, Cond::V1),
    rule("じて", "ずる", Cond::TE, Cond::VZ),
    // Masu-stem -> dictionary form (irregulars before godan/ichidan).
    rule("し", "する", Cond::MASU, Cond::VS),
    rule("来", "来る", Cond::MASU, Cond::VK),
    rule("き", "くる", Cond::MASU, Cond::VK),
    rule("っしゃい", "っしゃる", Cond::MASU, Cond::V5),
    rule("なさい", "なさる", Cond::MASU, Cond::V5),
    rule("ください", "くださる", Cond::MASU, Cond::V5),
    rule("ござい", "ござる", Cond::MASU, Cond::V5),
    rule("い", "う", Cond::MASU, Cond::V5),
    rule("き", "く", Cond::MASU, Cond::V5),
    rule("ぎ", "ぐ", Cond::MASU, Cond::V5),
    rule("し", "す", Cond::MASU, Cond::V5),
    rule("ち", "つ", Cond::MASU, Cond::V5),
    rule("に", "ぬ", Cond::MASU, Cond::V5),
    rule("び", "ぶ", Cond::MASU, Cond::V5),
    rule("み", "む", Cond::MASU, Cond::V5),
    rule("り", "る", Cond::MASU, Cond::V5),
    rule("", "る", Cond::MASU, Cond::V1),
    rule("じ", "ずる", Cond::MASU, Cond::VZ),
    // Negative (-ない, -ず, -ぬ, -ん).
    rule("しない", "する", Cond::ADJ_I, Cond::VS),
    rule("来ない", "来る", Cond::ADJ_I, Cond::VK),
    rule("こない", "くる", Cond::ADJ_I, Cond::VK),
    rule("わない", "う", Cond::ADJ_I, Cond::V5),
    rule("かない", "く", Cond::ADJ_I, Cond::V5),
    rule("がない", "ぐ", Cond::ADJ_I, Cond::V5),
    rule("さない", "す", Cond::ADJ_I, Cond::V5),
    rule("たない", "つ", Cond::ADJ_I, Cond::V5),
    rule("なない", "ぬ", Cond::ADJ_I, Cond::V5),
    rule("ばない", "ぶ", Cond::ADJ_I, Cond::V5),
    rule("まない", "む", Cond::ADJ_I, Cond::V5),
    rule("らない", "る", Cond::ADJ_I, Cond::V5),
    rule("ない", "る", Cond::ADJ_I, Cond::V1),
    rule("じない", "ずる", Cond::ADJ_I, Cond::VZ),
    rule("ないで", "ない", Cond::TOP.or(Cond::TE), Cond::ADJ_I),
    rule("せず", "する", Cond::TOP, Cond::VS),
    rule("せぬ", "する", Cond::TOP, Cond::VS),
    rule("せん", "する", Cond::TOP, Cond::VS),
    rule("ぜず", "ずる", Cond::TOP, Cond::VZ),
    rule("ず", "ない", Cond::TOP, Cond::ADJ_I),
    rule("ぬ", "ない", Cond::TOP, Cond::ADJ_I),
    rule("ん", "ない", Cond::TOP, Cond::ADJ_I),
    // Causative-passive, passive, causative, potential.
    rule("させられる", "る", Cond::V1, Cond::V1),
    rule("される", "する", Cond::V1, Cond::VS),
    rule("させる", "する", Cond::V1, Cond::VS),
    rule("来られる", "来る", Cond::V1, Cond::VK),
    rule("こられる", "くる", Cond::V1, Cond::VK),
    rule("来れる", "来る", Cond::V1, Cond::VK),
    rule("これる", "くる", Cond::V1, Cond::VK),
    rule("来させる", "来る", Cond::V1, Cond::VK),
    rule("こさせる", "くる", Cond::V1, Cond::VK),
    rule("される", "せる", Cond::V1, Cond::V1),
    rule("られる", "る", Cond::V1, Cond::V1.or(Cond::V5)),
    rule("させる", "る", Cond::V1, Cond::V1),
    rule("われる", "う", Cond::V1, Cond::V5),
    rule("かれる", "く", Cond::V1, Cond::V5),
    rule("がれる", "ぐ", Cond::V1, Cond::V5),
    rule("される", "す", Cond::V1, Cond::V5),
    rule("たれる", "つ", Cond::V1, Cond::V5),
    rule("なれる", "ぬ", Cond::V1, Cond::V5),
    rule("ばれる", "ぶ", Cond::V1, Cond::V5),
    rule("まれる", "む", Cond::V1, Cond::V5),
    rule("わせる", "う", Cond::V1, Cond::V5),
    rule("かせる", "く", Cond::V1, Cond::V5),
    rule("がせる", "ぐ", Cond::V1, Cond::V5),
    rule("させる", "す", Cond::V1, Cond::V5),
    rule("たせる", "つ", Cond::V1, Cond::V5),
    rule("なせる", "ぬ", Cond::V1, Cond::V5),
    rule("ばせる", "ぶ", Cond::V1, Cond::V5),
    rule("ませる", "む", Cond::V1, Cond::V5),
    rule("らせる", "る", Cond::V1, Cond::V5),
    rule("える", "う", Cond::V1, Cond::V5),
    rule("ける", "く", Cond::V1, Cond::V5),
    rule("げる", "ぐ", Cond::V1, Cond::V5),
    rule("せる", "す", Cond::V1, Cond::V5),
    rule("てる", "つ", Cond::V1, Cond::V5),
    rule("ねる", "ぬ", Cond::V1, Cond::V5),
    rule("べる", "ぶ", Cond::V1, Cond::V5),
    rule("める", "む", Cond::V1, Cond::V5),
    rule("れる", "る", Cond::V1, Cond::V1.or(Cond::V5)),
    rule("じられる", "ずる", Cond::V1, Cond::VZ),
    rule("じさせる", "ずる", Cond::V1, Cond::VZ),
    // Conditional -ば.
    rule("すれば", "する", Cond::TOP, Cond::VS),
    rule("来れば", "来る", Cond::TOP, Cond::VK),
    rule("くれば", "くる", Cond::TOP, Cond::VK),
    rule("ずれば", "ずる", Cond::TOP, Cond::VZ),
    rule("えば", "う", Cond::TOP, Cond::V5),
    rule("けば", "く", Cond::TOP, Cond::V5),
    rule("げば", "ぐ", Cond::TOP, Cond::V5),
    rule("せば", "す", Cond::TOP, Cond::V5),
    rule("てば", "つ", Cond::TOP, Cond::V5),
    rule("ねば", "ぬ", Cond::TOP, Cond::V5),
    rule("べば", "ぶ", Cond::TOP, Cond::V5),
    rule("めば", "む", Cond::TOP, Cond::V5),
    rule("れば", "る", Cond::TOP, Cond::V1.or(Cond::V5)),
    // Volitional.
    rule("しよう", "する", Cond::TOP, Cond::VS),
    rule("来よう", "来る", Cond::TOP, Cond::VK),
    rule("こよう", "くる", Cond::TOP, Cond::VK),
    rule("よう", "る", Cond::TOP, Cond::V1),
    rule("じよう", "ずる", Cond::TOP, Cond::VZ),
    rule("おう", "う", Cond::TOP, Cond::V5),
    rule("こう", "く", Cond::TOP, Cond::V5),
    rule("ごう", "ぐ", Cond::TOP, Cond::V5),
    rule("そう", "す", Cond::TOP, Cond::V5),
    rule("とう", "つ", Cond::TOP, Cond::V5),
    rule("のう", "ぬ", Cond::TOP, Cond::V5),
    rule("ぼう", "ぶ", Cond::TOP, Cond::V5),
    rule("もう", "む", Cond::TOP, Cond::V5),
    rule("ろう", "る", Cond::TOP, Cond::V5),
    // Imperative.
    rule("しろ", "する", Cond::TOP, Cond::VS),
    rule("せよ", "する", Cond::TOP, Cond::VS),
    rule("来い", "来る", Cond::TOP, Cond::VK),
    rule("こい", "くる", Cond::TOP, Cond::VK),
    rule("ろ", "る", Cond::TOP, Cond::V1),
    rule("よ", "る", Cond::TOP, Cond::V1),
    rule("じろ", "ずる", Cond::TOP, Cond::VZ),
    rule("え", "う", Cond::TOP, Cond::V5),
    rule("け", "く", Cond::TOP, Cond::V5),
    rule("げ", "ぐ", Cond::TOP, Cond::V5),
    rule("せ", "す", Cond::TOP, Cond::V5),
    rule("て", "つ", Cond::TOP, Cond::V5),
    rule("ね", "ぬ", Cond::TOP, Cond::V5),
    rule("べ", "ぶ", Cond::TOP, Cond::V5),
    rule("め", "む", Cond::TOP, Cond::V5),
    rule("れ", "る", Cond::TOP, Cond::V5),
];

fn is_hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}')
}

fn is_allowed_char(c: char) -> bool {
    is_hiragana(c)
        || matches!(
            c,
            '\u{30A1}'..='\u{30FA}'
                | '\u{30FC}'
                | '\u{3005}'
                | '\u{3400}'..='\u{9FFF}'
                | '\u{F900}'..='\u{FAFF}'
                | '\u{20000}'..='\u{3134F}'
        )
}

/// Deinflect a Japanese word into ordered, unique dictionary-form guesses.
/// Rejects empty, overlong, non-Japanese, or non-hiragana-ending inputs.
pub(in crate::dictionary) fn candidates(query: &str) -> Option<Candidates> {
    if query.is_empty() || query.len() > MAX_QUERY_BYTES {
        return None;
    }
    let normalized: String = query.nfc().collect();
    if normalized.is_empty() || normalized.len() > MAX_QUERY_BYTES {
        return None;
    }
    if !normalized.chars().all(is_allowed_char)
        || normalized.chars().count() < 2
        || !normalized.chars().next_back().is_some_and(is_hiragana)
    {
        return None;
    }

    let mut rules = Vec::new();
    let mut suru_stems: Vec<String> = Vec::new();
    let mut visited: HashSet<(String, Cond)> = HashSet::new();
    let mut queue: VecDeque<(String, Cond, usize)> = VecDeque::new();
    visited.insert((normalized.clone(), Cond::START));
    queue.push_back((normalized.clone(), Cond::START, 0));

    'bfs: while let Some((term, cur_rules, depth)) = queue.pop_front() {
        if depth >= MAX_DEPTH {
            continue;
        }
        for r in RULES {
            if !cur_rules.intersects(r.rules_in) {
                continue;
            }
            let Some(stem) = term.strip_suffix(r.kana_in) else {
                continue;
            };
            if stem.is_empty() && r.kana_out.is_empty() {
                continue;
            }
            // No ichidan verb is bare `る` or has a stem ending in `っ` or `ん`.
            if r.rules_out.intersects(Cond::V1)
                && r.kana_out == "る"
                && (stem.is_empty() || stem.ends_with('っ') || stem.ends_with('ん'))
            {
                continue;
            }
            let mut next = String::with_capacity(stem.len() + r.kana_out.len());
            next.push_str(stem);
            next.push_str(r.kana_out);
            if next.is_empty() {
                continue;
            }
            if !visited.insert((next.clone(), r.rules_out)) {
                continue;
            }
            if r.rules_out.intersects(Cond::TERMINAL)
                && next != normalized
                && next.chars().count() >= 2
                && !rules.contains(&next)
            {
                // JMdict indexes most 2+ kanji / katakana suru-verbs under the
                // bare noun stem (e.g. `コピー`, `勉強`) rather than `<stem>する`.
                if r.rules_out.intersects(Cond::VS)
                    && let Some(noun) = next.strip_suffix("する")
                    && noun != normalized
                    && noun.chars().count() >= 2
                    && noun.chars().any(|c| !is_hiragana(c))
                    && !suru_stems.iter().any(|s| s == noun)
                {
                    suru_stems.push(noun.to_owned());
                }
                rules.push(next.clone());
                if rules.len() >= MAX_CANDIDATES {
                    break 'bfs;
                }
            }
            queue.push_back((next, r.rules_out, depth + 1));
        }
    }

    for noun in suru_stems {
        if rules.len() >= MAX_CANDIDATES {
            break;
        }
        if !rules.contains(&noun) {
            rules.push(noun);
        }
    }

    (!rules.is_empty()).then_some(Candidates { possessive: None, exceptions: Vec::new(), rules })
}

/// Built-in rule-based Japanese deinflector.
pub(super) struct Japanese;

impl Analyzer for Japanese {
    fn candidates(&self, word: &str) -> anyhow::Result<Option<Candidates>> {
        Ok(candidates(word))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forms(word: &str) -> Vec<String> {
        candidates(word).map_or_else(Vec::new, |c| {
            assert!(c.possessive.is_none() && c.exceptions.is_empty());
            c.rules
        })
    }

    #[test]
    fn godan_ichidan_irregular_and_adjective_deinflections() {
        for (input, expected) in [
            // Godan (all rows + 行く irregular).
            ("飲んで", "飲む"),
            ("貸さなかった", "貸す"),
            ("行った", "行く"),
            ("行って", "行く"),
            ("行ったら", "行く"),
            ("行ったり", "行く"),
            ("買った", "買う"),
            ("書いた", "書く"),
            ("泳いだ", "泳ぐ"),
            ("待った", "待つ"),
            ("死んだ", "死ぬ"),
            ("遊んだ", "遊ぶ"),
            ("作った", "作る"),
            // Ichidan.
            ("食べられなかった", "食べる"),
            ("見た", "見る"),
            // する & 来る / くる irregulars.
            ("した", "する"),
            ("しなかった", "する"),
            ("しました", "する"),
            ("しよう", "する"),
            ("すれば", "する"),
            ("しろ", "する"),
            ("せず", "する"),
            ("来た", "来る"),
            ("来なかった", "来る"),
            ("来ました", "来る"),
            ("きた", "くる"),
            ("こなかった", "くる"),
            ("きました", "くる"),
            // i-adjectives (including いい / よい).
            ("高かった", "高い"),
            ("高くなかった", "高い"),
            ("高ければ", "高い"),
            ("よかった", "よい"),
            ("よかった", "いい"),
            ("よくなかった", "よい"),
            ("よくなかった", "いい"),
            // Multi-step chains.
            ("食べさせられなかった", "食べる"),
            ("飲んでいた", "飲む"),
            ("飲んでいなかった", "飲む"),
            ("飲まされなかった", "飲む"),
            ("食べたくなかった", "食べる"),
            // Polite & colloquial forms.
            ("休みました", "休む"),
            ("食べましたら", "食べる"),
            ("終わりましたら", "終わる"),
            ("食べましたり", "食べる"),
            ("食べないで", "食べる"),
            ("行かないで", "行く"),
            ("しないで", "する"),
            ("来ないで", "来る"),
            ("食べないでいた", "食べる"),
            ("食べちゃう", "食べる"),
            ("食べちゃった", "食べる"),
            ("飲んじゃった", "飲む"),
            ("食べなきゃ", "食べる"),
            ("食べなくちゃ", "食べる"),
            ("飲んどいた", "飲む"),
            ("食べておく", "食べる"),
            ("食べてしまう", "食べる"),
            ("食べていく", "食べる"),
            ("食べてくる", "食べる"),
            ("食べながら", "食べる"),
            ("飲んでください", "飲む"),
            ("食べないでください", "食べる"),
            ("食べなさい", "食べる"),
            ("食べすぎる", "食べる"),
            ("食べにくい", "食べる"),
            ("食べやすい", "食べる"),
            // Katakana + hiragana & iteration mark 々.
            ("コピーした", "コピーする"),
            ("コピーした", "コピー"),
            ("勉強しなかった", "勉強する"),
            ("勉強しなかった", "勉強"),
            ("メモって", "メモる"),
            ("重々しかった", "重々しい"),
        ] {
            let list = forms(input);
            assert!(list.iter().any(|c| c == expected), "{input} -> expected {expected}, got {list:?}");
        }
        // -いで -> -ぐ precedes -ないで -> -ない so つないで prefers つなぐ.
        assert_eq!(forms("つないで").first().map(String::as_str), Some("つなぐ"));
        // Bare suru noun stems are lower priority than `<stem>する` and never
        // emit 1-char stems (話した -> 話す, not 話).
        let copy = forms("コピーした");
        assert!(copy.iter().position(|c| c == "コピーする") < copy.iter().position(|c| c == "コピー"));
        assert!(!forms("話した").iter().any(|c| c == "話"));
    }

    #[test]
    fn nfd_kana_normalizes_before_deinflection() {
        // 飲んて + combining dakuten U+3099 -> 飲んで -> 飲む.
        let nfd = "飲んて\u{3099}";
        let list = forms(nfd);
        assert!(list.iter().any(|c| c == "飲む"), "{nfd:?} -> {list:?}");
    }

    #[test]
    fn never_emits_self_or_single_char_candidates() {
        for input in ["食べる", "飲む", "した", "来た", "見た", "出た", "た", "て", "ない", "ます", "よい"]
        {
            let normalized: String = input.nfc().collect();
            let list = forms(input);
            assert!(!list.contains(&normalized), "{input} emitted itself: {list:?}");
            for cand in &list {
                assert!(cand.chars().count() >= 2, "{input} emitted 1-char {cand:?}");
            }
        }
        // Single-char inputs can never be inflected words (even with rules
        // whose replacement is two chars, such as ん/ず/ぬ -> ない).
        for single in ["た", "て", "ん", "ず", "ぬ"] {
            assert!(candidates(single).is_none(), "expected None for {single:?}");
        }
    }

    #[test]
    fn gate_rejects_disallowed_scripts_punctuation_and_overlong_input() {
        for rejected in [
            "",
            "hello",
            "飲むa",
            "飲",
            "日本語",
            "コピー",
            "привет",
            "한국어",
            "飲んで。",
            "飲んで、",
            "「飲んで」",
            "飲んで ",
            " 飲んで",
            "飲ん で",
            "１２３て",
            "ＡＢＣて",
            "飲・んで",
        ] {
            assert!(candidates(rejected).is_none(), "expected None for {rejected:?}");
        }
        // 64 bytes passes; 65+ bytes is rejected.
        let fit = format!("{}した", "あ".repeat(19)); // 21 chars * 3 = 63 bytes
        assert!(fit.len() <= MAX_QUERY_BYTES);
        assert!(candidates(&fit).is_some());
        let over = format!("{}した", "あ".repeat(20)); // 22 chars * 3 = 66 bytes
        assert!(over.len() > MAX_QUERY_BYTES);
        assert!(candidates(&over).is_none());
    }

    #[test]
    fn repetitive_suffixes_stay_bounded_and_unique() {
        let hostile = "なかった".repeat(5); // 60 bytes
        let list = forms(&hostile);
        assert!(!list.is_empty());
        assert!(list.len() <= MAX_CANDIDATES, "len = {}", list.len());
        for (i, cand) in list.iter().enumerate() {
            assert!(!list[..i].contains(cand), "duplicate {cand}");
        }
    }
}
