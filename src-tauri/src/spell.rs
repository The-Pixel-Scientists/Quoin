// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spelling (#22): British and American English Hunspell dictionaries
//! from SCOWL, bundled, read with spellbook. The British one is SCOWL's
//! en_GB-ise, so "organize" is flagged. The interface sends the words
//! it shows and underlines the ones answered back. Words a person adds
//! belong to the document, in `.quoin/words.txt`, one per line, so they
//! travel with it and never leak into other documents.

use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

use serde::Deserialize;
use spellbook::Dictionary;

use crate::document::{Documents, write_atomic};
use tauri::{Runtime, WebviewWindow};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Where a document keeps the words added to its spelling.
pub const DOCUMENT_WORDS: &str = ".quoin/words.txt";

/// The most suggestions offered for one word.
const MOST_SUGGESTIONS: usize = 6;

/// The most words checked in one call.
const MOST_WORDS: usize = 20_000;

/// The dictionaries Quoin carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Language {
    #[serde(rename = "en-GB")]
    British,
    #[serde(rename = "en-US")]
    American,
}

fn dictionary(language: Language) -> &'static Dictionary {
    static GB: OnceLock<Dictionary> = OnceLock::new();
    static US: OnceLock<Dictionary> = OnceLock::new();
    let (cell, aff, dic) = match language {
        Language::British => (
            &GB,
            include_str!("../dictionaries/en-GB.aff"),
            include_str!("../dictionaries/en-GB.dic"),
        ),
        Language::American => (
            &US,
            include_str!("../dictionaries/en-US.aff"),
            include_str!("../dictionaries/en-US.dic"),
        ),
    };
    cell.get_or_init(|| Dictionary::new(aff, dic).expect("the bundled dictionary parses"))
}

/// A typographic apostrophe reads as a plain one, as the dictionaries
/// spell them.
fn plain(word: &str) -> String {
    word.replace('’', "'")
}

/// `word` as someone without accents to hand would type it, or nothing if
/// it has none.
fn without_accents(word: &str) -> Option<String> {
    let bare: String = word
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(|c| match c {
            'æ' => vec!['a', 'e'],
            'œ' => vec!['o', 'e'],
            'Æ' => vec!['A', 'e'],
            'Œ' => vec!['O', 'e'],
            'ø' => vec!['o'],
            'Ø' => vec!['O'],
            other => vec![other],
        })
        .collect();
    (bare != word).then_some(bare)
}

/// Whether the dictionary knows `word`. The bundled dictionaries hold no
/// accents at all, only `cafe` and `Zoe`, so café and Zoë count when the
/// word is there without them (issue #183).
fn knows(dict: &Dictionary, word: &str) -> bool {
    dict.check(word) || without_accents(word).is_some_and(|bare| dict.check(&bare))
}

/// Whether to check a word at all: not numbers, codes such as `ISO9001`,
/// single letters or acronyms in capitals.
fn worth_checking(word: &str) -> bool {
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    letters > 1
        && !word.chars().any(|c| c.is_ascii_digit())
        && !(word.chars().all(|c| !c.is_lowercase()) && letters <= 6)
}

/// The words among `words` the dictionary does not know, in the order
/// given, without repeats. `own` holds the document's added words.
pub fn misspelt(language: Language, words: &[String], own: &HashSet<String>) -> Vec<String> {
    let dict = dictionary(language);
    let mut seen = HashSet::new();
    words
        .iter()
        .take(MOST_WORDS)
        .filter(|w| seen.insert(w.as_str()))
        .filter(|w| worth_checking(w))
        .filter(|w| {
            let p = plain(w);
            !own.contains(&p) && !own.contains(&p.to_lowercase()) && !knows(dict, &p)
        })
        .cloned()
        .collect()
}

/// Spellings the dictionary offers for `word`, best first.
pub fn suggestions(language: Language, word: &str) -> Vec<String> {
    let mut out = Vec::new();
    dictionary(language).suggest(&plain(word), &mut out);
    out.truncate(MOST_SUGGESTIONS);
    out
}

/// The document's added words.
pub fn read_words(root: &Path) -> HashSet<String> {
    quoin_compile::read_text(root, DOCUMENT_WORDS)
        .map(|t| {
            t.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(plain)
                .collect()
        })
        .unwrap_or_default()
}

/// Adds `word` to the document's words, keeping the file sorted.
pub fn add_word(root: &Path, word: &str) -> Result<(), String> {
    let word = plain(word.trim());
    if word.is_empty() || word.chars().any(char::is_whitespace) {
        return Err("Add one word at a time.".into());
    }
    let mut words: Vec<String> = read_words(root).into_iter().collect();
    if words.contains(&word) {
        return Ok(());
    }
    words.push(word);
    words.sort_by_key(|w| w.to_lowercase());
    let text = format!(
        "# Words this document spells its own way. One per line.\n{}\n",
        words.join("\n")
    );
    crate::words::there(root).map_err(crate::words::words)?;
    write_atomic(&root.join(DOCUMENT_WORDS), text.as_bytes()).map_err(crate::words::words)
}

pub(crate) fn root_of<R: Runtime>(
    window: &WebviewWindow<R>,
    documents: &Documents,
) -> Result<std::path::PathBuf, String> {
    let open = documents.get(window.label())?;
    let root = open
        .lock()
        .map_err(|e| e.to_string())?
        .location
        .root
        .clone();
    Ok(root)
}

/// The words, of those shown, to underline.
#[tauri::command]
pub async fn check_spelling<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    language: Language,
    words: Vec<String>,
) -> Result<Vec<String>, String> {
    let own = read_words(&root_of(&window, &documents)?);
    tauri::async_runtime::spawn_blocking(move || misspelt(language, &words, &own))
        .await
        .map_err(|e| e.to_string())
}

/// Spellings to offer for one word.
#[tauri::command]
pub async fn spelling_suggestions(language: Language, word: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || suggestions(language, &word))
        .await
        .map_err(|e| e.to_string())
}

/// Adds a word to the open document's own words.
#[tauri::command]
pub fn add_document_word<R: Runtime>(
    window: WebviewWindow<R>,
    documents: tauri::State<'_, Documents>,
    word: String,
) -> Result<(), String> {
    add_word(&root_of(&window, &documents)?, &word)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn british_and_american_spelling_differ() {
        let w = words("colour color organise organize centre center");
        assert_eq!(
            misspelt(Language::British, &w, &HashSet::new()),
            ["color", "organize", "center"]
        );
        assert_eq!(
            misspelt(Language::American, &w, &HashSet::new()),
            ["colour", "organise", "centre"]
        );
    }

    #[test]
    fn numbers_acronyms_and_apostrophes_pass() {
        let w = words("It’s 2026 and NASA said ISO9001 x don't mispelt mispelt");
        assert_eq!(
            misspelt(Language::British, &w, &HashSet::new()),
            ["mispelt"]
        );
    }

    #[test]
    fn accents_are_not_mistakes() {
        for language in [Language::British, Language::American] {
            let fine = words(
                "Zoë Chloë Brontë René José Noël café cafés Café’s naïve fiancé fiancée façade \
                 résumé cliché décor entrée protégé crème château soufflé jalapeño cafe\u{301} œsophagus",
            );
            let none: [&str; 0] = [];
            // The American dictionary has esophagus, without the o.
            let fine = &fine[..fine.len() - usize::from(matches!(language, Language::American))];
            assert_eq!(misspelt(language, fine, &HashSet::new()), none);
            assert_eq!(
                misspelt(language, &words("cafféé wérld"), &HashSet::new()),
                ["cafféé", "wérld"]
            );
        }
    }

    #[test]
    fn suggestions_include_the_likely_word() {
        let got = suggestions(Language::British, "recieve");
        assert!(got.contains(&"receive".to_string()), "{got:?}");
        assert!(suggestions(Language::British, "colour").len() <= MOST_SUGGESTIONS);
    }

    #[test]
    fn a_document_keeps_its_own_words() {
        let dir = std::env::temp_dir().join(format!("quoin-words-{}", std::process::id())); // nosemgrep: rust.lang.security.temp-dir.temp-dir (test only)
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        add_word(&dir, "Quoin").unwrap();
        add_word(&dir, "typst’s").unwrap();
        add_word(&dir, "Quoin").unwrap();
        assert!(add_word(&dir, "two words").is_err());
        let own = read_words(&dir);
        assert_eq!(
            fs::read_to_string(dir.join(DOCUMENT_WORDS)).unwrap(),
            "# Words this document spells its own way. One per line.\nQuoin\ntypst's\n"
        );
        assert!(misspelt(Language::British, &words("Quoin typst’s Typst’s"), &own).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }
}
