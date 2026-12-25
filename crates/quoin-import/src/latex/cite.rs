// SPDX-License-Identifier: AGPL-3.0-or-later
//! Citations, and the BibTeX files behind them.
//!
//! Typst reads BibTeX too, but refuses a whole file for one bad entry or
//! one key used twice. So the entries are looked at one at a time and
//! those it can read go into a file of the document's own.

use std::collections::{BTreeMap, HashMap};

use super::names::style;
use super::source::Input;
use super::{
    Block, Cited, Doc, Form, Inline, Kind, Notes, Pictures, Reader, all_runs, each_runs, label_name,
};

const FILE: &str = "references.bib";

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
    printed: bool,
    /// Numbers of works listed in the document itself.
    written: HashMap<String, usize>,
    /// Some citation names authors in its sentence.
    prose: bool,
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

    fn add(&mut self, text: &str, notes: &mut Notes) {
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
                    let mut key = label_name(&cited);
                    while self.keys().any(|k| k == key) {
                        key.push_str("-2");
                    }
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
                        text.push_str(&super::plain(detail));
                    }
                    *run = Inline::Text(text + "]");
                } else {
                    notes.add(Kind::CitationMissing, key.as_str());
                    *run = Inline::Text(format!("[{key}]"));
                }
            }
        };
        each_runs(&mut doc.blocks, &mut |runs| all_runs(runs, &mut one));
        doc.blocks.retain_mut(|b| match b {
            Block::Bibliography { style: s, full, .. } => {
                *s = style(self.style.as_deref(), self.prose).into();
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

impl Reader<'_> {
    pub(super) fn add_works(&mut self, file: &str) {
        let file = file.trim();
        match self.files.read(file, "bib") {
            Some(text) => self.works.add(&text, self.notes),
            None => self.notes.add(Kind::FileMissing, file),
        }
    }

    pub(super) fn print_works(&mut self) {
        if self.body && !std::mem::replace(&mut self.works.printed, true) {
            self.block(Block::Bibliography {
                path: FILE.into(),
                style: String::new(),
                titled: true,
                full: false,
            });
        }
    }

    pub(super) fn cite(&mut self, name: &str) {
        self.input.take('*');
        let first = self.input.option();
        let second = self.input.option();
        // `[see][p. 3]{key}`, or `[p. 3]{key}` alone.
        let (before, detail) = match second {
            Some(second) => (first, Some(second)),
            None => (None, first),
        };
        let keys = self.input.group();
        if !self.body {
            return;
        }
        let name = name.to_ascii_lowercase();
        let prose = matches!(
            name.as_str(),
            "citet" | "textcite" | "citeauthor" | "citealt"
        );
        self.works.prose |= prose || matches!(name.as_str(), "citep" | "parencite");
        if let Some(before) = before.filter(|b| !b.trim().is_empty()) {
            let runs = self.runs(&before);
            runs.into_iter().for_each(|r| self.push(r));
            self.text(" ");
        }
        let detail = detail.map(|d| self.runs(&d)).unwrap_or_default();
        let keys: Vec<&str> = keys
            .split(',')
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .collect();
        for (i, key) in keys.iter().enumerate() {
            let last = i + 1 == keys.len();
            self.push(Inline::Cite {
                key: (*key).into(),
                how: if prose { Cited::Prose } else { Cited::Plain },
                detail: if last { detail.clone() } else { Vec::new() },
            });
        }
    }

    /// A bibliography written out by hand: a numbered list.
    pub(super) fn written_works(&mut self, text: &str) {
        let mut items = Vec::new();
        for part in text.split("\\bibitem").skip(1) {
            let mut input = Input::new(part);
            input.option();
            let key = input.group();
            let rest = &part[part.len() - input.left()..];
            self.works
                .written
                .insert(key.trim().into(), items.len() + 1);
            let blocks = self.blocks(&rest.replace("\\newblock", " "));
            items.push(blocks);
        }
        if items.is_empty() {
            return;
        }
        self.input.push("\\par ");
        self.block(Block::Paragraph(vec![Inline::Marked(
            super::Mark::Strong,
            vec![Inline::Text("References".into())],
        )]));
        self.block(Block::List {
            start: Some(1),
            form: Form::default(),
            loose: false,
            items,
        });
    }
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
