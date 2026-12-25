// SPDX-License-Identifier: AGPL-3.0-or-later
//! The works a document cites, in a file of its own.
//!
//! Typst reads BibTeX too, but refuses a whole file for one bad entry or
//! one key used twice. So the entries are looked at one at a time and
//! those it can read go into a file of the document's own.

use std::collections::{BTreeMap, HashMap};

use quoin_compile::bibliography::{Cites, style_like};
use quoin_compile::sources::{from_csl, write_source};

use crate::latex::{label_name, names::style};
use crate::model::{Block, Cited, Doc, Inline, all_runs, each_runs, plain};
use crate::notes::{Kind, Notes};
use crate::pictures::Pictures;

pub const FILE: &str = "references.bib";

#[derive(Debug, Default)]
pub struct Works {
    /// Entries by the key the document cites them by.
    entries: BTreeMap<String, Entry>,
    /// `@string` definitions the entries lean on.
    strings: String,
    pub style: Option<String>,
    /// Lists works that are not cited too.
    pub all: bool,
    /// Where the list goes.
    pub printed: bool,
    /// Numbers of works listed in the document itself.
    pub written: HashMap<String, usize>,
    /// Some citation names authors in its sentence.
    pub prose: bool,
    /// The style by the name CSL has for it, which comes before `style`.
    pub csl: Option<String>,
}

#[derive(Debug)]
struct Entry {
    /// The key as a Typst label.
    key: String,
    text: String,
}

impl Works {
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.values().map(|e| e.key.as_str())
    }

    /// The key an entry has here, if there is one that the document calls
    /// `cited`.
    pub fn key(&self, cited: &str) -> Option<&str> {
        self.entries.get(cited).map(|e| e.key.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn add(&mut self, text: &str, notes: &mut Notes) {
        for (kind, chunk) in chunks(text) {
            match kind.as_str() {
                "string" => {
                    self.strings.push_str(&chunk);
                    self.strings.push('\n');
                }
                "comment" | "preamble" => {}
                _ => {
                    let Some((open, rest)) = chunk.split_once(['{', '(']) else {
                        continue;
                    };
                    let Some((cited, fields)) = rest.split_once(',') else {
                        continue;
                    };
                    let cited = cited.trim().to_string();
                    if cited.is_empty() || self.entries.contains_key(&cited) {
                        continue;
                    }
                    let key = self.free_key(&cited);
                    let text = format!("{open}{{{key},{fields}");
                    let whole = format!("{}{text}", self.strings);
                    match hayagriva::io::from_biblatex_str(&whole) {
                        Ok(library) if !library.is_empty() => {
                            self.entries.insert(cited, Entry { key, text });
                        }
                        _ => notes.add(Kind::BibliographyEntries, cited),
                    }
                }
            }
        }
    }

    /// Adds the works of a CSL JSON file, which Zotero can write too.
    pub fn add_csl(&mut self, text: &str, notes: &mut Notes) {
        let Ok(serde_json::Value::Array(all)) = serde_json::from_str(text) else {
            return;
        };
        for work in all {
            let cited = match &work["id"] {
                serde_json::Value::String(id) => id.clone(),
                serde_json::Value::Number(id) => id.to_string(),
                _ => continue,
            };
            if self.entries.contains_key(&cited) {
                continue;
            }
            let key = self.free_key(&cited);
            let entry = from_csl(&work).and_then(|s| write_source("", &key, &s).ok());
            match entry {
                Some(text) => {
                    self.entries.insert(cited, Entry { key, text });
                }
                None => notes.add(Kind::BibliographyEntries, cited),
            }
        }
    }

    fn free_key(&self, cited: &str) -> String {
        let mut key = label_name(cited);
        while self.keys().any(|k| k == key) {
            key.push_str("-2");
        }
        key
    }

    /// Ties citations to the entries they name, and writes the entries.
    pub fn settle(&self, doc: &mut Doc, files: &mut Pictures, notes: &mut Notes) {
        let mut cited = false;
        let listed = self.printed && !self.entries.is_empty();
        let mut one = |runs: &mut Vec<Inline>| {
            for run in runs {
                let Inline::Cite { key, detail, .. } = run else {
                    continue;
                };
                if let Some(entry) = self.entries.get(key.as_str()).filter(|_| listed) {
                    *key = entry.key.clone();
                    cited = true;
                } else if let Some(n) = self.written.get(key.as_str()) {
                    let mut text = format!("[{n}");
                    if !detail.is_empty() {
                        text.push_str(", ");
                        text.push_str(&plain(detail));
                    }
                    *run = Inline::Text(text + "]");
                } else {
                    notes.add(Kind::CitationMissing, key.as_str());
                    *run = Inline::Text(format!("[{key}]"));
                }
            }
        };
        each_runs(&mut doc.blocks, &mut |runs| all_runs(runs, &mut one));
        let known = self.csl.as_deref().and_then(style_like);
        if let (Some(csl), None) = (&self.csl, &known)
            && listed
        {
            notes.add(Kind::CitationStyle, csl.as_str());
        }
        let nearest = style(self.style.as_deref(), self.prose);
        let (name, cites) = known
            .or_else(|| style_like(nearest))
            .unwrap_or_else(|| (nearest.into(), Cites::Other));
        each_runs(&mut doc.blocks, &mut |runs| fit(runs, cites, false));
        doc.blocks.retain_mut(|b| match b {
            Block::Bibliography { style: s, full, .. } => {
                s.clone_from(&name);
                *full = self.all;
                listed && (cited || self.all)
            }
            _ => true,
        });
        if listed && (cited || self.all) {
            let entries: Vec<&str> = self.entries.values().map(|e| e.text.as_str()).collect();
            let text = format!("{}{}\n", self.strings, entries.join("\n\n"));
            files.files.push((FILE.into(), text.into_bytes()));
        }
    }
}

/// Has the citations among `runs` read as they did, in a style that cites
/// like this.
pub fn fit(runs: &mut Vec<Inline>, cites: Cites, in_note: bool) {
    let text = |t: &str| Inline::Text(t.into());
    for mut run in std::mem::take(runs) {
        match &mut run {
            Inline::Marked(_, body)
            | Inline::Coloured(_, body)
            | Inline::Styled { body, .. }
            | Inline::Link { body, .. }
            | Inline::Jump { body, .. } => fit(body, cites, in_note),
            Inline::Footnote { body, .. } => {
                // The style writes the note itself.
                if cites == Cites::InNotes
                    && let Some(mut only) = only_citations(body)
                {
                    runs.append(&mut only);
                    continue;
                }
                each_runs(body, &mut |r| fit(r, cites, true));
            }
            Inline::Cite { how, .. } => {
                // Typst has no brackets around a year alone, nor a note in
                // a note, and says no page with either.
                if cites == Cites::ByYear && *how == Cited::Year {
                    let after = detail_of(&mut run);
                    runs.push(text("("));
                    runs.push(run);
                    runs.extend(after);
                    runs.push(text(")"));
                    continue;
                }
                if *how == Cited::Year {
                    *how = Cited::Plain;
                }
                if cites == Cites::InNotes && in_note {
                    *how = Cited::Full;
                    let after = detail_of(&mut run);
                    runs.push(run);
                    runs.extend(after);
                    continue;
                }
            }
            _ => {}
        }
        runs.push(run);
    }
}

/// What a citation says after the work, taken out of it.
fn detail_of(cite: &mut Inline) -> Vec<Inline> {
    let Inline::Cite { detail, .. } = cite else {
        return Vec::new();
    };
    let detail = std::mem::take(detail);
    let comma = (!detail.is_empty()).then(|| Inline::Text(", ".into()));
    comma.into_iter().chain(detail).collect()
}

/// The citations of a note with nothing else in it.
fn only_citations(note: &[Block]) -> Option<Vec<Inline>> {
    let [Block::Paragraph(runs)] = note else {
        return None;
    };
    let mut out = Vec::new();
    for run in runs {
        match run {
            Inline::Cite { .. } => out.push(run.clone()),
            Inline::Text(t) if !t.contains(char::is_alphanumeric) => {}
            _ => return None,
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The `@kind{...}` parts of a BibTeX file. Anything between them is a
/// comment.
fn chunks(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('@') {
        rest = &rest[at + 1..];
        let length = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let kind = rest[..length].to_ascii_lowercase();
        let after = rest[length..].trim_start();
        if kind.is_empty() || !after.starts_with(['{', '(']) {
            continue;
        }
        let mut depth = 0i32;
        let mut end = after.len();
        let mut escaped = false;
        for (i, c) in after.char_indices() {
            match c {
                _ if escaped => {}
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            escaped = c == '\\' && !escaped;
            let round = after.starts_with('(') && c == ')' && depth == 0;
            if i > 0 && ((c == '}' && depth == 0 && after.starts_with('{')) || round) {
                end = i + c.len_utf8();
                break;
            }
        }
        let mut body = after[..end].to_string();
        if body.starts_with('(') && body.ends_with(')') {
            body = format!("{{{}}}", &body[1..body.len() - 1]);
        }
        out.push((kind.clone(), format!("@{kind}{body}")));
        rest = &after[end..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_entry_does_not_spoil_the_rest() {
        let mut works = Works::default();
        let mut notes = Notes::default();
        let text = "Notes to self\n@string{jh = \"Harbours\"}\n@article{a/b+2020, author={Ann {\\\"O}. Lee}, title={Quays}, journal=jh, year=2020}\n@article{a/b+2020, title={Again}}\n@book{bad, title={Never closed, year=2021}\n";
        works.add(text, &mut notes);
        assert_eq!(works.keys().collect::<Vec<_>>(), ["a-b-2020"]);
        assert_eq!(notes.sentences().len(), 1);
    }
}
