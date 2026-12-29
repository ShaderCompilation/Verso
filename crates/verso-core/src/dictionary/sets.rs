//! Durable dictionary sets. Missing installations keep their position and flags.
//!
//! Each set keeps its enabled dictionaries first, in lookup order, and the
//! disabled ones after them: turning one on adds it at the end of the enabled
//! ones, and turning one off moves it to the top of the disabled ones.
use super::{Dictionary, Preference};
use crate::dictionary::languages::{Script, language_scripts, normalize_language, word_script};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub const DEFAULT: &str = "default";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Set {
    pub id: String,
    pub name: String,
    pub languages: Vec<String>,
    pub dictionaries: Vec<Preference>,
    /// Keep this set's own dictionary order. False follows Default's order,
    /// re-derived whenever it changes; missing from older files and written
    /// only when false, so a set saved before this field keeps its order.
    #[serde(default = "own_order_default", skip_serializing_if = "is_true")]
    pub custom_order: bool,
}
fn own_order_default() -> bool {
    true
}
fn is_true(value: &bool) -> bool {
    *value
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferences {
    pub sets: Vec<Set>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            sets: vec![Set {
                id: DEFAULT.into(),
                name: "Default".into(),
                languages: vec![],
                dictionaries: vec![],
                custom_order: true,
            }],
        }
    }
}

/// Book context is resolved afresh for every query, including edited queries.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub book_set: Option<String>,
    pub language: String,
    /// Search Default too when a set a language chose has nothing. Only the
    /// phone asks: the other apps' results stay as they are.
    pub second_try: bool,
}

/// Every edit is ordered with lookups and saved before the next command.
#[derive(Clone, Debug)]
pub enum Edit {
    Create {
        id: String,
        name: String,
    },
    /// `Create` for a set that follows Default's order from the start.
    CreateFollowing {
        id: String,
        name: String,
    },
    Rename {
        set: String,
        name: String,
    },
    Delete {
        set: String,
    },
    #[allow(dead_code)] // Set order is retained for a future UI.
    MoveSet {
        set: String,
        position: usize,
    },
    Languages {
        set: String,
        languages: Vec<String>,
    },
    /// Adds or removes one of a set's languages, so that a caller whose copy
    /// of the list is behind can't undo an earlier change.
    Language {
        set: String,
        language: String,
        chosen: bool,
    },
    Disabled {
        set: String,
        dictionary: String,
        disabled: bool,
    },
    Forget {
        set: String,
        dictionary: String,
    },
    MoveDictionary {
        set: String,
        dictionary: String,
        position: usize,
    },
    /// The set follows Default's order again, derived now; Default itself
    /// is the order being followed, so it ignores this.
    InheritOrder {
        set: String,
    },
}

impl Edit {
    /// The set the edit is about; after a deletion this falls back to Default.
    pub fn set(&self) -> &str {
        match self {
            Edit::Create { id: set, .. }
            | Edit::CreateFollowing { id: set, .. }
            | Edit::Rename { set, .. }
            | Edit::Delete { set }
            | Edit::MoveSet { set, .. }
            | Edit::Languages { set, .. }
            | Edit::Language { set, .. }
            | Edit::Disabled { set, .. }
            | Edit::MoveDictionary { set, .. }
            | Edit::InheritOrder { set }
            | Edit::Forget { set, .. } => set,
        }
    }
}

/// Why an edit of dictionary sets and languages was refused. The app words
/// it, except for its raw Display kept for logs and parse details.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditError {
    InvalidLanguageTag,
    SetIdTakenOrEmpty,
    EmptySetName,
    DeleteDefault,
    UnknownSet,
    DefaultHasLanguages,
    UnknownDictionary,
}
impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidLanguageTag => "Invalid language tag",
            Self::SetIdTakenOrEmpty => "Set ID already exists or is empty",
            Self::EmptySetName => "Set name is empty",
            Self::DeleteDefault => "Default cannot be deleted",
            Self::UnknownSet => "Unknown dictionary set",
            Self::DefaultHasLanguages => "Default has no languages",
            Self::UnknownDictionary => "Unknown dictionary",
        })
    }
}
impl std::error::Error for EditError {}

impl Preferences {
    /// Legacy arrays migrate in order, with enabled dictionaries first (lookups
    /// skip disabled ones, so lookup order is kept). For an invalid record the caller uses
    /// empty preferences and leaves the file alone until the user changes one.
    pub fn parse(text: &str) -> Result<(Self, bool)> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Record {
            Sets(Preferences),
            Legacy(Vec<Preference>),
        }
        let (mut prefs, migrated) = match serde_json::from_str(text)? {
            Record::Sets(p) => (p, false),
            Record::Legacy(dictionaries) => {
                let mut p = Self::default();
                p.sets[0].dictionaries = dictionaries;
                (p, true)
            }
        };
        ensure!(prefs.sets.iter().any(|s| s.id == DEFAULT), "Missing Default dictionary set");
        let mut ids = std::collections::HashSet::new();
        let mut languages = std::collections::HashSet::new();
        for set in &mut prefs.sets {
            ensure!(!set.id.is_empty() && ids.insert(set.id.clone()), "Duplicate or empty set ID");
            ensure!(!set.name.trim().is_empty(), "Empty set name");
            ensure!(set.id != DEFAULT || set.languages.is_empty(), "Default has no languages");
            let mut dictionaries = std::collections::HashSet::new();
            ensure!(set.dictionaries.iter().all(|d| dictionaries.insert(&d.id)), "Duplicate dictionary ID");
            set.group();
            set.languages = clean_languages(&set.languages)?;
            ensure!(set.languages.iter().all(|l| languages.insert(l.clone())), "Language assigned twice");
            // Default is the order the others follow.
            if set.id == DEFAULT {
                set.custom_order = true;
            }
        }
        prefs.reorder_inheriting();
        Ok((prefs, migrated))
    }
    pub fn set(&self, id: &str) -> &Set {
        self.sets.iter().find(|s| s.id == id).unwrap_or_else(|| self.sets.iter().find(|s| s.id == DEFAULT).unwrap())
    }
    /// Only previously unknown dictionaries join sets; missing ones stay put.
    pub fn discover(&mut self, dictionaries: &[Dictionary]) -> bool {
        let mut changed = false;
        for set in &mut self.sets {
            for dictionary in dictionaries {
                if !set.dictionaries.iter().any(|p| p.id == dictionary.id) {
                    let disabled = set.id != DEFAULT;
                    let at = if disabled { set.dictionaries.len() } else { set.boundary() };
                    set.dictionaries.insert(at, Preference { id: dictionary.id.clone(), disabled });
                    changed = true;
                }
            }
        }
        self.reorder_inheriting();
        changed
    }
    /// Adds a downloaded pack's dictionaries: enabled in the set for its
    /// `language` if there is one, else in Default, and disabled
    /// everywhere else. Dictionaries a set already lists (an update) stay
    /// as they are.
    pub fn assign(&mut self, ids: &[String], language: &str) -> bool {
        let language = normalize_language(language);
        let target =
            self.sets.iter().find(|s| s.languages.contains(&language)).map_or(DEFAULT, |s| s.id.as_str()).to_owned();
        let mut changed = false;
        for set in &mut self.sets {
            for id in ids {
                if !set.dictionaries.iter().any(|p| p.id == *id) {
                    let disabled = set.id != target;
                    let at = if disabled { set.dictionaries.len() } else { set.boundary() };
                    set.dictionaries.insert(at, Preference { id: id.clone(), disabled });
                    changed = true;
                }
            }
        }
        self.reorder_inheriting();
        changed
    }
    pub fn choose(&self, selection: &Selection, query: &str) -> &Set {
        self.choose_with_context(selection, query, None)
    }
    /// Like [`Self::choose`], but also checks `context` for kana so a lone Han
    /// unit in a Japanese sentence prefers a Japanese set over a Chinese one.
    pub fn choose_with_context(&self, selection: &Selection, query: &str, context: Option<&str>) -> &Set {
        let language = normalize_language(&selection.language);
        let chosen = selection
            .book_set
            .as_ref()
            .and_then(|id| self.sets.iter().find(|s| s.id == *id))
            .or_else(|| self.sets.iter().find(|s| s.languages.contains(&language)))
            .unwrap_or_else(|| self.set(DEFAULT));
        let Some(script) = word_script(query) else { return chosen };
        // Unknown languages must not cause a fallback based on a partial table.
        if chosen.languages.is_empty()
            || chosen.languages.iter().any(|l| language_scripts(l).is_empty() || language_scripts(l).contains(&script))
        {
            return chosen;
        }
        if script == Script::Cjk
            && (has_kana(query) || context.is_some_and(has_kana))
            && let Some(ja) = self.sets.iter().find(|s| s.languages.iter().any(|l| l == "ja"))
        {
            return ja;
        }
        self.sets
            .iter()
            .find(|s| s.languages.iter().any(|l| language_scripts(l).contains(&script)))
            .unwrap_or_else(|| self.set(DEFAULT))
    }
    /// Whether Default follows `chosen` when that has no match: only when a
    /// language picked it, not the reader's own choice for the book.
    pub fn tries_default_after(&self, selection: &Selection, chosen: &str) -> bool {
        selection.second_try && chosen != DEFAULT && selection.book_set.as_deref() != Some(chosen)
    }
    pub fn edit(&mut self, edit: Edit) -> Result<(), EditError> {
        match edit {
            Edit::Create { id, name } => {
                if id.is_empty() || self.sets.iter().any(|s| s.id == id) {
                    return Err(EditError::SetIdTakenOrEmpty);
                }
                if name.trim().is_empty() {
                    return Err(EditError::EmptySetName);
                }
                let mut dictionaries = self.set(DEFAULT).dictionaries.clone();
                for d in &mut dictionaries {
                    d.disabled = true;
                }
                self.sets.push(Set {
                    id,
                    name: name.trim().into(),
                    languages: vec![],
                    dictionaries,
                    // A new set keeps the order it copied; only Reset follows Default.
                    custom_order: true,
                });
            }
            Edit::CreateFollowing { id, name } => {
                self.edit(Edit::Create { id: id.clone(), name })?;
                self.find_mut(&id)?.custom_order = false;
            }
            Edit::Delete { set } => {
                if set == DEFAULT {
                    return Err(EditError::DeleteDefault);
                }
                self.find_mut(&set)?;
                self.sets.retain(|s| s.id != set);
            }
            Edit::Rename { set, name } => {
                if name.trim().is_empty() {
                    return Err(EditError::EmptySetName);
                }
                self.find_mut(&set)?.name = name.trim().into();
            }
            Edit::MoveSet { set, position } => {
                self.find_mut(&set)?;
                let index = self.sets.iter().position(|s| s.id == set).unwrap();
                let set = self.sets.remove(index);
                self.sets.insert(position.min(self.sets.len()), set);
            }
            Edit::Languages { set, languages } => {
                let languages = clean_languages(&languages)?;
                if set == DEFAULT && !languages.is_empty() {
                    return Err(EditError::DefaultHasLanguages);
                }
                self.find_mut(&set)?;
                // Assignment transfers ownership from any previous set.
                for other in &mut self.sets {
                    other.languages.retain(|l| !languages.contains(l));
                }
                self.find_mut(&set)?.languages = languages;
            }
            Edit::Language { set, language, chosen } => {
                let language = clean_languages(&[language])?;
                let mut languages = self.find_mut(&set)?.languages.clone();
                languages.retain(|l| !language.contains(l));
                if chosen {
                    languages.extend(language);
                }
                return self.edit(Edit::Languages { set, languages });
            }
            Edit::Disabled { set, dictionary, disabled } => {
                let set = self.find_mut(&set)?;
                let Some(index) = set.dictionaries.iter().position(|d| d.id == dictionary) else {
                    return Err(EditError::UnknownDictionary);
                };
                if set.dictionaries[index].disabled != disabled {
                    let mut entry = set.dictionaries.remove(index);
                    entry.disabled = disabled;
                    let at = set.boundary();
                    set.dictionaries.insert(at, entry);
                }
            }
            Edit::Forget { dictionary, .. } => {
                for set in &mut self.sets {
                    set.dictionaries.retain(|d| d.id != dictionary);
                }
            }
            Edit::MoveDictionary { set, dictionary, position } => {
                let set = self.find_mut(&set)?;
                let Some(index) = set.dictionaries.iter().position(|d| d.id == dictionary) else {
                    return Err(EditError::UnknownDictionary);
                };
                let entry = set.dictionaries.remove(index);
                set.dictionaries.insert(position.min(set.dictionaries.len()), entry);
                // A position from a stale list can cross the boundary.
                set.group();
                // Moving one here is customizing: it stops following Default.
                set.custom_order = true;
            }
            Edit::InheritOrder { set } => {
                if set != DEFAULT {
                    self.find_mut(&set)?.custom_order = false;
                }
            }
        }
        self.reorder_inheriting();
        Ok(())
    }

    /// Sets that follow Default's order take it again: Default's dictionaries
    /// in its order, each keeping the set's own enabled flag, and any of the
    /// set's dictionaries Default doesn't list after them.
    fn reorder_inheriting(&mut self) {
        let default = self.set(DEFAULT).dictionaries.clone();
        for set in self.sets.iter_mut().filter(|s| s.id != DEFAULT && !s.custom_order) {
            let mut ordered: Vec<Preference> =
                default.iter().filter_map(|d| set.dictionaries.iter().find(|p| p.id == d.id).cloned()).collect();
            ordered.extend(set.dictionaries.iter().filter(|p| !default.iter().any(|d| d.id == p.id)).cloned());
            set.dictionaries = ordered;
            set.group();
        }
    }
    fn find_mut(&mut self, id: &str) -> Result<&mut Set, EditError> {
        self.sets.iter_mut().find(|s| s.id == id).ok_or(EditError::UnknownSet)
    }
}
impl Set {
    /// The index after the last enabled dictionary.
    pub fn boundary(&self) -> usize {
        self.dictionaries.iter().rposition(|d| !d.disabled).map_or(0, |i| i + 1)
    }
    /// Enabled dictionaries first, each group in its current order.
    fn group(&mut self) {
        self.dictionaries.sort_by_key(|d| d.disabled);
    }
    /// The language a lookup of `query` used this set for: the book's when the
    /// set has it and it fits the word's script, else the set's first one
    /// written in it. None for Default, and for a set picked by hand whose
    /// languages don't fit.
    pub fn language_for(&self, book_language: &str, query: &str) -> Option<&str> {
        let book = normalize_language(book_language);
        let script = word_script(query);
        let fits = |l: &str| script.is_none_or(|script| language_scripts(l).contains(&script));
        let own = self.languages.iter().find(|l| **l == book && fits(l));
        own.or_else(|| script.and_then(|_| self.languages.iter().find(|l| fits(l)))).map(String::as_str)
    }

    /// The languages whose base forms to try for `query`, best first; the
    /// lookup uses the first one with an analyzer. The set's own languages,
    /// or for a set without any (Default) the book's language and then the
    /// usual language of the word's script (Latin → English, Cyrillic →
    /// Russian, CJK with kana → Japanese). Only languages written in the
    /// word's script are kept: the script decides, since book language tags
    /// are often missing or wrong, and the book language only breaks ties
    /// within a script.
    pub fn form_languages(&self, book_language: &str, query: &str) -> Vec<String> {
        self.form_languages_with_context(book_language, query, None)
    }

    /// As `form_languages`, also inspecting a valid long-press `context`
    /// text for kana so a lone tapped Han unit in Japanese text still infers
    /// `"ja"` in `Default`.
    pub(crate) fn form_languages_with_context(
        &self,
        book_language: &str,
        query: &str,
        context: Option<&str>,
    ) -> Vec<String> {
        let Some(script) = word_script(query) else { return Vec::new() };
        let candidates = if self.languages.is_empty() {
            let usual = match script {
                Script::Latin => Some("en"),
                Script::Cyrillic => Some("ru"),
                Script::Cjk if has_kana(query) || context.is_some_and(has_kana) => Some("ja"),
                _ => None,
            };
            std::iter::once(normalize_language(book_language)).chain(usual.map(str::to_owned)).collect()
        } else {
            self.languages.clone()
        };
        let mut languages = Vec::new();
        for language in candidates {
            if language_scripts(&language).contains(&script) && !languages.contains(&language) {
                languages.push(language);
            }
        }
        languages
    }
    pub fn apply(&self, dictionaries: &mut [Dictionary]) {
        dictionaries.sort_by_key(|d| self.dictionaries.iter().position(|p| p.id == d.id).unwrap_or(usize::MAX));
        for dictionary in dictionaries {
            dictionary.disabled = self.dictionaries.iter().find(|p| p.id == dictionary.id).is_none_or(|p| p.disabled);
        }
    }
}
/// Whether `text` contains a Hiragana or Katakana letter (excluding the
/// middle dot `・` U+30FB and double hyphen `゠` U+30A0).
fn has_kana(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}'))
}

fn clean_languages(languages: &[String]) -> Result<Vec<String>, EditError> {
    let mut result = Vec::new();
    for language in languages {
        let language = normalize_language(language);
        if !(2..=8).contains(&language.len()) || !language.bytes().all(|c| c.is_ascii_lowercase()) {
            return Err(EditError::InvalidLanguageTag);
        }
        if !result.contains(&language) {
            result.push(language);
        }
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn language_set(p: &mut Preferences, id: &str, languages: &[&str]) {
        p.edit(Edit::Create { id: id.into(), name: id.into() }).unwrap();
        p.edit(Edit::Languages { set: id.into(), languages: languages.iter().map(|s| (*s).into()).collect() }).unwrap();
    }
    #[test]
    fn language_tags_normalize_and_assignments_transfer_between_sets() {
        for (tag, expected) in [
            (" EN-us ", "en"),
            ("eng-GB", "en"),
            ("RUS_Cyrl_RU", "ru"),
            ("deu", "de"),
            ("FRE", "fr"),
            ("hy-AM", "hy"),
            ("", ""),
            ("zz-XX", "zz"),
        ] {
            assert_eq!(normalize_language(tag), expected);
        }
        let mut p = Preferences::default();
        language_set(&mut p, "one", &["en-US", "eng", "ru"]);
        assert_eq!(p.set("one").languages, ["en", "ru"]);
        language_set(&mut p, "two", &["eng"]);
        assert_eq!(p.set("one").languages, ["ru"]);
        assert_eq!(p.set("two").languages, ["en"]);
        // One at a time: added at the end, taken from its holder, removed alone.
        for (set, language, chosen) in [("two", "rus", true), ("two", "de", true), ("two", "en", false)] {
            p.edit(Edit::Language { set: set.into(), language: language.into(), chosen }).unwrap();
        }
        assert!(p.set("one").languages.is_empty());
        assert_eq!(p.set("two").languages, ["ru", "de"]);
        let before = p.clone();
        assert!(p.edit(Edit::Languages { set: DEFAULT.into(), languages: vec!["en".into()] }).is_err());
        let invalid = p.edit(Edit::Languages { set: "one".into(), languages: vec!["???".into()] }).unwrap_err();
        assert_eq!(invalid, EditError::InvalidLanguageTag, "the editor words this one itself: {invalid}");
        assert_eq!(p, before);
    }
    #[test]
    fn per_book_then_language_then_default_with_script_fallback() {
        let mut p = Preferences::default();
        language_set(&mut p, "english", &["eng"]);
        language_set(&mut p, "russian", &["ru"]);
        language_set(&mut p, "unknown", &["zz"]);
        language_set(&mut p, "mixed", &["en", "ru"]);
        // Restore the single-language assignments after checking multilingual sets.
        assert_eq!(
            p.choose(&Selection { book_set: Some("mixed".into()), language: "".into(), ..Default::default() }, "слово")
                .id,
            "mixed"
        );
        p.edit(Edit::Languages { set: "english".into(), languages: vec!["en".into()] }).unwrap();
        p.edit(Edit::Languages { set: "russian".into(), languages: vec!["ru".into()] }).unwrap();
        for (book, language, word, expected, used) in [
            (None, "en-US", "word", "english", Some("en")),
            (None, "rus", "слово", "russian", Some("ru")),
            (Some("english"), "ru", "word", "english", Some("en")),
            (Some("deleted"), "en", "word", "english", Some("en")),
            (Some(DEFAULT), "en", "слово", DEFAULT, None),
            (None, "", "word", DEFAULT, None),
            (None, "xx", "word", DEFAULT, None),
            (Some("english"), "en", "слово", "russian", Some("ru")),
            (Some("russian"), "ru", "word", "english", Some("en")),
            (Some("english"), "en", "λέξη", DEFAULT, None),
            (Some("unknown"), "en", "слово", "unknown", None),
            (Some("english"), "en", "123?!", "english", Some("en")),
            (Some("english"), "en", "aя", "english", Some("en")),
            // Devanagari is a known script now: no Devanagari set, so Default.
            (Some("english"), "en", "शब्द", DEFAULT, None),
            // A script outside the table keeps the chosen set.
            (Some("english"), "en", "བོད", "english", Some("en")),
        ] {
            let selection =
                Selection { book_set: book.map(str::to_owned), language: language.into(), ..Default::default() };
            let set = p.choose(&selection, word);
            assert_eq!(set.id, expected, "{selection:?} {word}");
            assert_eq!(set.language_for(&selection.language, word), used, "{selection:?} {word}");
        }
        p.edit(Edit::Delete { set: "russian".into() }).unwrap();
        assert_eq!(
            p.choose(
                &Selection { book_set: Some("english".into()), language: "en".into(), ..Default::default() },
                "слово"
            )
            .id,
            DEFAULT
        );
        // When both Chinese and Japanese sets exist (with Chinese first), kana
        // in the query or valid long-press context prefers the Japanese set,
        // while all-Han text still falls back to the Chinese set.
        language_set(&mut p, "chinese", &["zh"]);
        language_set(&mut p, "japanese", &["ja"]);
        let en = Selection { book_set: Some("english".into()), language: "en".into(), ..Default::default() };
        assert_eq!(p.choose(&en, "飲んで").id, "japanese");
        assert_eq!(p.choose_with_context(&en, "飲", Some("飲んで")).id, "japanese");
        assert_eq!(p.choose_with_context(&en, "中", Some("中国")).id, "chinese");
        assert_eq!(p.choose(&en, "中国").id, "chinese");
    }
    #[test]
    fn default_is_tried_after_a_set_a_language_chose() {
        let mut p = Preferences::default();
        language_set(&mut p, "english", &["en"]);
        language_set(&mut p, "russian", &["ru"]);
        for (book, language, word, asked, expected) in [
            (None, "ru", "слово", true, true),
            // The word's script chose the set, also over the one picked by hand.
            (None, "en", "слово", true, true),
            (Some("english"), "en", "слово", true, true),
            (Some("english"), "ru", "word", true, false),
            (Some("russian"), "ru", "слово", true, false),
            (None, "xx", "word", true, false),
            (None, "ru", "слово", false, false),
        ] {
            let selection =
                Selection { book_set: book.map(str::to_owned), language: language.into(), second_try: asked };
            let chosen = p.choose(&selection, word).id.clone();
            assert_eq!(p.tries_default_after(&selection, &chosen), expected, "{selection:?} {word}");
        }
    }
    #[test]
    fn form_languages_follow_the_set_then_book_and_script() {
        let mut p = Preferences::default();
        language_set(&mut p, "russian", &["ru"]);
        language_set(&mut p, "slavic", &["uk", "be", "en"]);
        language_set(&mut p, "chinese", &["zh"]);
        language_set(&mut p, "unknown", &["zz"]);
        for (set, book, word, expected) in [
            // Default: the book's language, then the script's usual language.
            (DEFAULT, "", "thunders", vec!["en"]),
            (DEFAULT, "", "кошки", vec!["ru"]),
            (DEFAULT, "ru", "thunders", vec!["en"]),
            (DEFAULT, "en", "кошки", vec!["ru"]),
            (DEFAULT, "uk-UA", "кошки", vec!["uk", "ru"]),
            (DEFAULT, "fra", "chats", vec!["fr", "en"]),
            (DEFAULT, "rus", "кошки", vec!["ru"]),
            // CJK: kana infers Japanese in Default; all-Han and punctuation
            // (・ U+30FB, ゠ U+30A0) never do, and explicit sets win.
            (DEFAULT, "", "飲んで", vec!["ja"]),
            (DEFAULT, "en", "コピーした", vec!["ja"]),
            (DEFAULT, "ja", "飲", vec!["ja"]),
            (DEFAULT, "", "中国", vec![]),
            (DEFAULT, "en", "中国", vec![]),
            (DEFAULT, "", "中・国", vec![]),
            (DEFAULT, "", "中゠国", vec![]),
            ("chinese", "", "飲んで", vec!["zh"]),
            ("chinese", "ja", "飲んで", vec!["zh"]),
            // A set's languages replace both, in their order, within the script.
            ("russian", "uk", "кошки", vec!["ru"]),
            ("russian", "en", "thunders", vec![]),
            ("slavic", "ru", "кошки", vec!["uk", "be"]),
            ("slavic", "", "thunders", vec!["en"]),
            ("unknown", "", "thunders", vec![]),
            // No single script: no base forms.
            (DEFAULT, "en", "aя", vec![]),
            (DEFAULT, "en", "123", vec![]),
            (DEFAULT, "el", "λέξεις", vec!["el"]),
            (DEFAULT, "", "λέξεις", vec![]),
        ] {
            assert_eq!(p.set(set).form_languages(book, word), expected, "{set} {book} {word}");
        }
        // Valid long-press context with kana infers "ja" for a lone Han unit
        // in Default, but not for all-Han context or an explicit Chinese set.
        assert_eq!(p.set(DEFAULT).form_languages_with_context("", "飲", Some("飲んで")), vec!["ja"]);
        assert_eq!(p.set(DEFAULT).form_languages_with_context("en", "飲", Some("飲んで")), vec!["ja"]);
        assert_eq!(p.set(DEFAULT).form_languages_with_context("", "中", Some("中国人")), Vec::<String>::new());
        assert_eq!(p.set(DEFAULT).form_languages_with_context("", "中", Some("中・国゠人")), Vec::<String>::new());
        assert_eq!(p.set("chinese").form_languages_with_context("", "飲", Some("飲んで")), vec!["zh"]);
    }
    #[test]
    fn enabled_dictionaries_stay_first_in_lookup_order() {
        fn order(p: &Preferences, set: &str) -> String {
            let set = p.set(set);
            set.dictionaries.iter().map(|d| if d.disabled { d.id.to_lowercase() } else { d.id.clone() }).collect()
        }
        let dictionary = |id: &str| Dictionary {
            id: id.into(),
            name: id.into(),
            path: id.into(),
            relative: id.into(),
            source: 0,
            word_count: None,
            error: None,
            disabled: false,
        };
        let mut p = Preferences::default();
        p.discover(&[dictionary("A"), dictionary("B"), dictionary("C")]);
        language_set(&mut p, "x", &[]);
        assert_eq!(order(&p, DEFAULT), "ABC");
        assert_eq!(order(&p, "x"), "abc");
        let toggle = |p: &mut Preferences, id: &str, disabled| {
            p.edit(Edit::Disabled { set: "x".into(), dictionary: id.into(), disabled }).unwrap();
        };
        // Turning on appends to the enabled ones, in the order they were turned on.
        toggle(&mut p, "C", false);
        toggle(&mut p, "A", false);
        assert_eq!(order(&p, "x"), "CAb");
        // Turning off moves to the top of the disabled ones; a repeat is a no-op.
        toggle(&mut p, "C", true);
        assert_eq!(order(&p, "x"), "Acb");
        toggle(&mut p, "C", true);
        assert_eq!(order(&p, "x"), "Acb");
        // New dictionaries: enabled ones join the end of Default's enabled
        // group, disabled ones go last elsewhere.
        toggle(&mut p, "A", true);
        p.edit(Edit::Disabled { set: DEFAULT.into(), dictionary: "B".into(), disabled: true }).unwrap();
        p.discover(&[dictionary("D")]);
        assert_eq!(order(&p, DEFAULT), "ACDb");
        assert_eq!(order(&p, "x"), "acbd");
        assert_eq!(p.set(DEFAULT).boundary(), 3);
        assert_eq!(p.set("x").boundary(), 0);
        // A move past the boundary stays with the enabled ones.
        p.edit(Edit::MoveDictionary { set: DEFAULT.into(), dictionary: "A".into(), position: 9 }).unwrap();
        assert_eq!(order(&p, DEFAULT), "CDAb");
    }
    #[test]
    fn a_downloaded_pack_joins_its_language_set_else_default() {
        fn enabled(p: &Preferences, set: &str) -> Vec<String> {
            p.set(set).dictionaries.iter().filter(|d| !d.disabled).map(|d| d.id.clone()).collect()
        }
        let mut p = Preferences::default();
        language_set(&mut p, "german", &["de"]);
        assert!(p.assign(&["de.ifo".into()], "de"));
        assert!(p.assign(&["fr.ifo".into()], "fr"));
        assert_eq!(enabled(&p, "german"), ["de.ifo"]);
        assert_eq!(enabled(&p, DEFAULT), ["fr.ifo"]);
        assert_eq!(p.set(DEFAULT).dictionaries.len(), 2, "listed, disabled, in the other sets");
        // An update's dictionaries are already listed: the user's choices stay.
        p.edit(Edit::Disabled { set: "german".into(), dictionary: "de.ifo".into(), disabled: true }).unwrap();
        assert!(!p.assign(&["de.ifo".into()], "de"));
        assert!(enabled(&p, "german").is_empty());
    }
    #[test]
    fn migration_preserves_missing_ids_order_and_disabled_flags() {
        let legacy = r#"[{"id":"missing.ifo","disabled":true},{"id":"/external/b.ifo","disabled":false},{"id":"a.ifo","disabled":true}]"#;
        let (p, migrated) = Preferences::parse(legacy).unwrap();
        assert!(migrated);
        assert_eq!(p.sets.len(), 1);
        assert_eq!(p.set(DEFAULT).name, "Default");
        assert!(p.set(DEFAULT).languages.is_empty());
        // Enabled first; each group keeps its order and flags.
        let grouped = r#"[{"id":"/external/b.ifo","disabled":false},{"id":"missing.ifo","disabled":true},{"id":"a.ifo","disabled":true}]"#;
        assert_eq!(serde_json::to_string(&p.set(DEFAULT).dictionaries).unwrap(), grouped);
        let text = serde_json::to_string(&p).unwrap();
        let (restored, migrated) = Preferences::parse(&text).unwrap();
        assert!(!migrated);
        assert_eq!(restored, p);
        for invalid in [
            "{broken",
            r#"{"sets":[]}"#,
            r#"{"sets":[{"id":"default","name":"Default","languages":["en"],"dictionaries":[]}]}"#,
        ] {
            assert!(Preferences::parse(invalid).is_err());
        }
    }
    fn dict(id: &str) -> Dictionary {
        Dictionary {
            id: id.into(),
            name: id.into(),
            path: id.into(),
            relative: id.into(),
            source: 0,
            word_count: None,
            error: None,
            disabled: false,
        }
    }
    /// The set's lookup order: enabled ids, then disabled ones lowercased.
    fn set_order(p: &Preferences, set: &str) -> String {
        p.set(set).dictionaries.iter().map(|d| if d.disabled { d.id.to_lowercase() } else { d.id.clone() }).collect()
    }
    #[test]
    fn groups_follow_the_main_order_until_customized_and_reset_returns_to_it() {
        let mut p = Preferences::default();
        p.discover(&[dict("A"), dict("B"), dict("C")]);
        language_set(&mut p, "x", &[]);
        language_set(&mut p, "y", &[]);
        let toggle = |p: &mut Preferences, set: &str, id: &str, disabled| {
            p.edit(Edit::Disabled { set: set.into(), dictionary: id.into(), disabled }).unwrap();
        };
        // A set following Default: its enabled dictionaries in Default's order.
        p.edit(Edit::InheritOrder { set: "x".into() }).unwrap();
        toggle(&mut p, "x", "C", false);
        toggle(&mut p, "x", "A", false);
        assert_eq!(set_order(&p, "x"), "ACb");
        // Reordering Default moves the inheriting set too.
        p.edit(Edit::MoveDictionary { set: DEFAULT.into(), dictionary: "C".into(), position: 0 }).unwrap();
        assert_eq!(set_order(&p, DEFAULT), "CAB");
        assert_eq!(set_order(&p, "x"), "CAb");
        // Moving one inside a set customizes it: later Default changes leave it alone.
        p.edit(Edit::MoveDictionary { set: "x".into(), dictionary: "A".into(), position: 0 }).unwrap();
        assert!(p.set("x").custom_order, "moving one here is customizing");
        p.edit(Edit::MoveDictionary { set: DEFAULT.into(), dictionary: "C".into(), position: 2 }).unwrap();
        assert_eq!(set_order(&p, DEFAULT), "ABC");
        assert_eq!(set_order(&p, "x"), "ACb");
        // Reset takes Default's order again, keeping membership and flags.
        p.edit(Edit::MoveDictionary { set: DEFAULT.into(), dictionary: "C".into(), position: 0 }).unwrap();
        assert_eq!(set_order(&p, DEFAULT), "CAB");
        assert_eq!(set_order(&p, "x"), "ACb", "customized: unchanged");
        p.edit(Edit::InheritOrder { set: "x".into() }).unwrap();
        assert_eq!(set_order(&p, "x"), "CAb");
        // One created to follow Default does so without a reset.
        p.edit(Edit::CreateFollowing { id: "z".into(), name: "z".into() }).unwrap();
        toggle(&mut p, "z", "A", false);
        toggle(&mut p, "z", "C", false);
        assert_eq!(set_order(&p, "z"), "CAb");
        // A set that was never reset keeps its own order.
        toggle(&mut p, "y", "B", false);
        assert_eq!(set_order(&p, "y"), "Bac");
        p.edit(Edit::MoveDictionary { set: DEFAULT.into(), dictionary: "A".into(), position: 0 }).unwrap();
        assert_eq!(set_order(&p, DEFAULT), "ACB");
        assert_eq!(set_order(&p, "y"), "Bac");
    }
    #[test]
    fn a_saved_sets_file_without_own_order_loads_unchanged() {
        // Written before sets could follow Default's order: no custom_order field.
        let text = r#"{"sets":[
            {"id":"default","name":"Default","languages":[],"dictionaries":[
                {"id":"a","disabled":false},{"id":"b","disabled":false},{"id":"c","disabled":false}]},
            {"id":"russian","name":"Russian","languages":["ru"],"dictionaries":[
                {"id":"c","disabled":false},{"id":"b","disabled":false},{"id":"a","disabled":false}]}]}"#;
        let (mut p, migrated) = Preferences::parse(text).unwrap();
        assert!(!migrated);
        assert!(p.sets.iter().all(|s| s.custom_order), "older sets keep their own order");
        assert_eq!(set_order(&p, DEFAULT), "abc");
        assert_eq!(set_order(&p, "russian"), "cba");
        // Moving one in Default doesn't reorder a set that has its own order.
        p.edit(Edit::MoveDictionary { set: DEFAULT.into(), dictionary: "c".into(), position: 0 }).unwrap();
        assert_eq!(set_order(&p, DEFAULT), "cab");
        assert_eq!(set_order(&p, "russian"), "cba");
        // And it writes back exactly as read: the field stays out of the file.
        let round = serde_json::to_string(&p).unwrap();
        assert!(!round.contains("custom_order"));
        let (again, migrated) = Preferences::parse(&round).unwrap();
        assert!(!migrated);
        assert_eq!(again, p);
    }
}
