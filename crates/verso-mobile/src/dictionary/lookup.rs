//! Lookup request cleaning and conversion of the core worker's replies into
//! flat card records. Sizes are capped here so nothing huge crosses the FFI.

use verso_core::dictionary::languages::language_name;
use verso_core::dictionary::worker::{PrefsError, Reply, State, Warning};
use verso_core::dictionary::{BlockKind, Entry, Notice, Span, Style};

use crate::online::OnlineLanguage;

use super::types::{
    DictionaryWarning, LookupBaseForms, LookupBlock, LookupBlockKind, LookupDictionary, LookupEntry, LookupError,
    LookupGroup, LookupMatch, LookupPreparing, LookupResult, LookupSet, LookupSpan, LookupState,
};

/// Same limit as the phone's lookup fields.
pub(super) const MAX_QUERY_CHARS: usize = 300;
const MAX_ENTRIES: usize = 64;
const MAX_BLOCKS: usize = 2048;
const MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_SPANS_PER_BLOCK: usize = 1024;
const MAX_MATCHES: usize = 64;
const MAX_HEADWORDS: usize = 16;
pub(super) const MAX_SETS: usize = 64;
pub(super) const MAX_NAME_CHARS: usize = 512;
pub(super) const MAX_ID_CHARS: usize = 1024;
pub(super) const MAX_DETAIL_CHARS: usize = 1024;
const MAX_HEADWORD_CHARS: usize = 512;
const MAX_WARNINGS: usize = 32;

/// The cleaned query the card shows: trimmed, with whitespace runs as one space.
pub(super) fn clean_query(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Keeps a display string inside the bridge cap on a character boundary.
pub(super) fn clip_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    text.chars().take(max_chars).collect()
}

/// A synthetic result for a query refused before it reaches the worker.
pub(super) fn refused(request_id: u64, query: &str, state: LookupState, error: Option<LookupError>) -> LookupResult {
    LookupResult {
        request_id,
        query: clip_chars(query, MAX_QUERY_CHARS),
        state,
        complete: true,
        preparing: None,
        dictionary: None,
        matches: Vec::new(),
        sets: Vec::new(),
        group: None,
        missing_language: None,
        warnings: Vec::new(),
        error,
    }
}

pub(super) fn result_from_reply(request_id: u64, query: String, book_language: &str, reply: &Reply) -> LookupResult {
    let warnings = warnings_from_reply(reply);
    let preparing = reply.preparing.as_ref().map(|id| LookupPreparing {
        dictionary_id: clip_chars(id, MAX_ID_CHARS),
        dictionary_name: clip_chars(dictionary_name(reply, id), MAX_NAME_CHARS),
    });
    let matches = reply.matches.iter().take(MAX_MATCHES).map(|m| match_item(reply, m)).collect();
    let sets = reply
        .sets
        .iter()
        .take(MAX_SETS)
        .map(|set| LookupSet { id: clip_chars(&set.id, MAX_ID_CHARS), name: clip_chars(&set.name, MAX_NAME_CHARS) })
        .collect();
    let group = reply.sets.iter().find(|set| set.id == reply.active_set).map(|set| LookupGroup {
        set_id: clip_chars(&set.id, MAX_ID_CHARS),
        language: set
            .language_for(book_language, &query)
            .map(|code| OnlineLanguage { code: code.into(), name: language_name(code).into() }),
    });
    let (state, dictionary, error) = match &reply.state {
        Some(State::Definition { entries, base_forms }) => {
            let selected = reply.selected.as_deref().unwrap_or_default();
            let dictionary = LookupDictionary {
                id: clip_chars(selected, MAX_ID_CHARS),
                name: clip_chars(dictionary_name(reply, selected), MAX_NAME_CHARS),
                base_forms: base_forms.as_ref().map(|forms| LookupBaseForms {
                    query: clip_chars(&forms.query, MAX_QUERY_CHARS),
                    count: forms.count.min(u32::MAX as usize) as u32,
                    parts: forms.parts,
                }),
                entries: convert_entries(entries),
            };
            (LookupState::Found, Some(dictionary), None)
        }
        Some(State::Missing) => (LookupState::NoDictionaries, None, None),
        Some(State::Disabled) => (LookupState::Disabled, None, None),
        Some(State::NoResult) if reply.complete => (LookupState::NotFound, None, None),
        Some(State::NoResult) if preparing.is_some() => (LookupState::Indexing, None, None),
        Some(State::NoResult) => (LookupState::Searching, None, None),
        Some(State::Error) | None => (LookupState::Error, None, Some(LookupError::ReadFailed)),
    };
    LookupResult {
        request_id,
        query,
        state,
        complete: reply.complete,
        preparing,
        dictionary,
        matches,
        sets,
        group,
        missing_language: None,
        warnings,
        error,
    }
}

fn dictionary_name<'a>(reply: &'a Reply, id: &'a str) -> &'a str {
    reply.dictionaries.iter().find(|d| d.id == id).map_or(id, |d| d.name.as_str())
}

fn match_item(reply: &Reply, matched: &verso_core::dictionary::worker::Match) -> LookupMatch {
    let mut headwords = Vec::new();
    for (word, _, _) in &matched.hits.records {
        if headwords.len() >= MAX_HEADWORDS {
            break;
        }
        let clipped = clip_chars(word, MAX_HEADWORD_CHARS);
        if !headwords.contains(&clipped) {
            headwords.push(clipped);
        }
    }
    LookupMatch {
        dictionary_id: clip_chars(&matched.dictionary, MAX_ID_CHARS),
        dictionary_name: clip_chars(dictionary_name(reply, &matched.dictionary), MAX_NAME_CHARS),
        query: clip_chars(&matched.query, MAX_QUERY_CHARS),
        headwords,
        entry_count: matched.hits.records.len().min(u32::MAX as usize) as u32,
        base_forms: matched.hits.forms.map(|n| n.min(u32::MAX as usize) as u32),
        parts: matched.hits.parts,
    }
}

fn convert_entries(entries: &[Entry]) -> Vec<LookupEntry> {
    let mut out = Vec::new();
    let mut blocks_used = 0usize;
    let mut bytes_used = 0usize;
    let mut omitted = false;
    for (index, entry) in entries.iter().enumerate() {
        if index >= MAX_ENTRIES {
            omitted = true;
            break;
        }
        let mut blocks = Vec::new();
        let mut stop = false;
        for block in &entry.blocks {
            if blocks_used >= MAX_BLOCKS {
                omitted = true;
                stop = true;
                break;
            }
            let remaining = MAX_TEXT_BYTES.saturating_sub(bytes_used);
            if !block.text.is_empty() && remaining == 0 {
                omitted = true;
                stop = true;
                break;
            }
            let mut block = block.clone();
            let truncated = block.text.len() > remaining;
            if truncated {
                block.truncate(remaining);
                omitted = true;
            }
            bytes_used += block.text.len();
            blocks_used += 1;
            let spans = convert_spans(&block.text, &block.spans);
            let kind = block_kind(block.kind);
            blocks.push(LookupBlock { kind, depth: block.depth, text: block.text, spans });
            if truncated {
                stop = true;
                break;
            }
        }
        out.push(LookupEntry { headword: clip_chars(&entry.headword, MAX_HEADWORD_CHARS), blocks });
        if stop {
            break;
        }
    }
    if omitted
        && let Some(last) = out.last_mut()
        && !matches!(last.blocks.last().map(|b| b.kind), Some(LookupBlockKind::NoticeOmitted))
    {
        last.blocks.push(LookupBlock {
            kind: LookupBlockKind::NoticeOmitted,
            depth: 0,
            text: String::new(),
            spans: Vec::new(),
        });
    }
    out
}

fn block_kind(kind: BlockKind) -> LookupBlockKind {
    match kind {
        BlockKind::Text => LookupBlockKind::Text,
        BlockKind::Heading => LookupBlockKind::Heading,
        BlockKind::Gap => LookupBlockKind::Gap,
        BlockKind::Rule => LookupBlockKind::Rule,
        BlockKind::Notice(Notice::NoText) => LookupBlockKind::NoticeNoText,
        BlockKind::Notice(Notice::Omitted) => LookupBlockKind::NoticeOmitted,
    }
}

fn convert_spans(text: &str, spans: &[Span]) -> Vec<LookupSpan> {
    let mut out = Vec::new();
    if text.is_empty() {
        return out;
    }
    for span in spans.iter().take(MAX_SPANS_PER_BLOCK) {
        let start = utf16_offset(text, span.start as usize);
        let end = utf16_offset(text, span.end as usize);
        if start >= end {
            continue;
        }
        out.push(LookupSpan {
            start,
            end,
            bold: span.style.contains(Style::BOLD),
            italic: span.style.contains(Style::ITALIC),
            muted: span.style.contains(Style::MUTED),
            phonetic: span.style.contains(Style::PHONETIC),
            link: span.style.contains(Style::LINK),
        });
    }
    out
}

/// Core offsets are UTF-8 bytes; Kotlin strings index UTF-16 code units.
fn utf16_offset(text: &str, byte: usize) -> u32 {
    let mut at = byte.min(text.len());
    while at > 0 && !text.is_char_boundary(at) {
        at -= 1;
    }
    text[..at].encode_utf16().count().min(u32::MAX as usize) as u32
}

/// Source, preference and enabled-dictionary problems from a worker reply.
pub(super) fn warnings_from_reply(reply: &Reply) -> Vec<DictionaryWarning> {
    let mut warnings: Vec<_> = reply.warnings.iter().map(map_warning).collect();
    for dictionary in reply.dictionaries.iter().filter(|d| !d.disabled) {
        if let Some(error) = &dictionary.error {
            warnings.push(DictionaryWarning::DictionaryUnreadable {
                dictionary: clip_chars(&dictionary.name, MAX_NAME_CHARS),
                detail: clip_chars(error, MAX_DETAIL_CHARS),
            });
        }
    }
    warnings.truncate(MAX_WARNINGS);
    warnings
}

fn map_warning(warning: &Warning) -> DictionaryWarning {
    match warning {
        Warning::FolderSettings(e) => DictionaryWarning::FolderSettings { detail: clip_chars(e, MAX_DETAIL_CHARS) },
        Warning::FolderAbsent(path) => {
            DictionaryWarning::FolderAbsent { path: clip_chars(&path.display().to_string(), MAX_ID_CHARS) }
        }
        Warning::FolderLimit(path) => {
            DictionaryWarning::FolderLimit { path: clip_chars(&path.display().to_string(), MAX_ID_CHARS) }
        }
        Warning::SetsNotAdded(e) => DictionaryWarning::SetsNotAdded { detail: prefs_error_detail(e) },
        Warning::PrefsUnreadable(e) => {
            DictionaryWarning::PreferencesUnreadable { detail: clip_chars(e, MAX_DETAIL_CHARS) }
        }
        Warning::Plain(text) => DictionaryWarning::Other { detail: clip_chars(text, MAX_DETAIL_CHARS) },
    }
}

fn prefs_error_detail(error: &PrefsError) -> String {
    match error {
        PrefsError::TooBig => "dictionary preferences are too big".into(),
        PrefsError::Other(detail) => clip_chars(detail, MAX_DETAIL_CHARS),
    }
}
