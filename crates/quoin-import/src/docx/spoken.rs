// SPDX-License-Identifier: AGPL-3.0-or-later
//! Words in a Word file that are in another language than the rest (#497).
//! Word tags words by the keyboard they were typed on, so many a tag is wrong,
//! and only one that can be believed says anything.

use std::collections::HashMap;

use quoin_source::Language;
use roxmltree::Node;

use crate::letters;
use crate::xml::{attr, child, elements};

/// Words that English has next to nowhere without, and few others have.
const ENGLISH: [&str; 9] = [
    "the", "and", "that", "this", "with", "which", "from", "have", "are",
];

/// The languages that some of a document's words can be in.
#[derive(Default)]
pub(super) struct Spoken {
    /// The document's own.
    own: String,
    others: Vec<Language>,
}

/// `tag` without its country.
fn short(tag: &str) -> String {
    let short = tag.split(['-', '_']).next().unwrap_or(tag);
    short.to_ascii_lowercase()
}

/// The words of the run `node`, not of what it holds.
fn words(node: Node) -> String {
    let words = elements(node).filter(|n| n.tag_name().name() == "t");
    words.filter_map(|n| n.text()).collect()
}

/// The language that the run `node`, which reads `words`, says it is in.
fn said(node: Node, words: &str) -> Option<Language> {
    let lang = child(child(node, "rPr")?, "lang")?;
    let tags = ["val", "bidi", "eastAsia"].map(|name| attr(lang, name));
    Language::new(&short(&letters::language(words, &tags)?))
}

fn letters_in(words: &str) -> usize {
    words.chars().filter(|c| c.is_alphabetic()).count()
}

impl Spoken {
    /// Those in `body`, for a document in `own`. One that much of the text is
    /// tagged with is that of a keyboard, or of a document that says another.
    pub(super) fn read(body: Node, own: Option<&str>) -> Self {
        let own = short(own.unwrap_or("en"));
        let mut found: HashMap<String, (Language, usize)> = HashMap::new();
        let mut all = 0;
        for run in body.descendants().filter(|n| n.tag_name().name() == "r") {
            let words = words(run);
            let many = letters_in(&words);
            all += many;
            if let Some(language) = said(run, &words) {
                let code = language.code().to_owned();
                found.entry(code).or_insert((language, 0)).1 += many;
            }
        }
        let others = found.into_values().filter(|(_, many)| many * 3 <= all);
        Self {
            others: others.map(|(l, _)| l).filter(|l| l.code() != own).collect(),
            own,
        }
    }

    /// The language of the run `node`, where it is another than the document's.
    pub(super) fn of(&self, node: Node) -> Option<Language> {
        if self.others.is_empty() {
            return None;
        }
        let words = words(node);
        let language = said(node, &words).filter(|l| self.others.contains(l))?;
        let english = self.own == "en" && {
            let mut all = words.split(|c: char| !c.is_alphabetic());
            all.any(|w| ENGLISH.iter().any(|e| w.eq_ignore_ascii_case(e)))
        };
        (letters_in(&words) > 1 && !english).then_some(language)
    }
}
