// SPDX-License-Identifier: AGPL-3.0-or-later
//! Citations that a reference manager or Word itself put in. Each is a
//! field that shows words, such as "(Smith 2010)", and holds what they are
//! from. They become Quoin's own, with the works in a file of the
//! document's.
//!
//! - Zotero and Mendeley Desktop write CSL JSON in the field.
//! - Mendeley Cite writes the same in the tag of a content control.
//! - EndNote writes XML of its own in the field, or beside it.
//! - Word names a source in a part of the file that lists them all.

mod endnote;
mod office;

use std::collections::{BTreeMap, HashMap};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use quoin_compile::bibliography::{Cites, style_like};
use quoin_compile::sources::{Source, from_csl, key, write_source};
use serde_json::Value;

use super::package::Package;
use super::runs::instruction;
use crate::model::{Block, Cited, Doc, Inline, each_runs};
use crate::notes::{Kind, Notes};
use crate::pictures::Pictures;
use crate::xml::{attr, elements, words};

const FILE: &str = "references.bib";

/// The start of the tag of a citation by Mendeley Cite, before its JSON in
/// base64, and that of its list of works.
const MENDELEY: &str = "MENDELEY_CITATION_v3_";
const MENDELEY_LIST: &str = "MENDELEY_BIBLIOGRAPHY";

/// The works that citations are of, as they are met.
#[derive(Debug, Default)]
pub(super) struct Works {
    /// What Word lists in the file, by the name its citations use.
    listed: BTreeMap<String, Source>,
    /// The key of each work, by what its citations call it.
    keys: HashMap<String, String>,
    /// The works as BibLaTeX.
    entries: Vec<String>,
    /// The style the document says it is in.
    style: Option<String>,
    /// The one Word would cite in, which most files say whether anyone
    /// cites with Word or not.
    words_style: Option<String>,
    /// What the first citation showed, for when it does not say.
    shown: Option<String>,
    /// The document has the list of works, and whether that has those
    /// which are not cited too.
    list: Option<bool>,
    /// How many times it has.
    pub(super) lists: usize,
    /// The file has works that say too little to be listed again.
    unread: bool,
    /// What could not be read of a work, such as when it was made.
    lost: Vec<String>,
}

/// One work in a citation, whoever wrote it.
#[derive(Debug, Default)]
struct Work {
    /// What it is called, the same wherever it is cited. Empty when only
    /// what is said of it can tell.
    name: String,
    source: Source,
    before: String,
    /// The page and the like.
    at: String,
    after: String,
    how: Cited,
}

/// The first words of a field, which say what it is.
fn starts(field: &str) -> Vec<String> {
    let start = field.split(['{', '<']).next().unwrap_or_default();
    let mut words = instruction(start);
    words.truncate(3);
    words.iter().map(|w| w.to_ascii_uppercase()).collect()
}

impl Works {
    /// Reads what the file says of its sources and their style.
    pub(super) fn read(package: &mut Package) -> Self {
        let mut out = Self::default();
        let names = package.zip.file_names().filter_map(Result::ok);
        let mut parts: Vec<String> = names
            .filter(|n| n.starts_with("customXml/item") && n.ends_with(".xml"))
            .map(|n| n.into_owned())
            .collect();
        parts.sort();
        for part in parts {
            if let Some(text) = package.part(&part) {
                office::read(&text, &mut out);
            }
        }
        let mut said = |part: &str, read: fn(&str) -> Option<String>| {
            if let Some(style) = package.part(part).and_then(|t| read(&t)) {
                out.style = Some(style);
            }
        };
        said("word/settings.xml", endnote::style);
        said("docProps/custom.xml", style_said);
        out
    }

    /// The citation a field holds, or `None` for a field that is not one,
    /// or that says too little of its works. `beside` is what the field
    /// keeps out of its instruction, and `shown` what it shows.
    pub(super) fn field(&mut self, field: &str, beside: &str, shown: &str) -> Option<Vec<Inline>> {
        let starts = starts(field);
        let starts: Vec<&str> = starts.iter().map(String::as_str).collect();
        let works = match starts.as_slice() {
            ["ADDIN", "ZOTERO_ITEM" | "CSL_CITATION", ..] => csl(field),
            // Early ones have an id of their own before the rest.
            ["ADDIN", "MENDELEY", "CITATION"] => {
                field.split_once("CSL_CITATION").and_then(|(_, f)| csl(f))
            }
            ["ADDIN", "EN.CITE", ..] => endnote::works(field).or_else(|| endnote::works(beside)),
            ["CITATION", ..] => {
                self.style = self.style.take().or(self.words_style.clone());
                office::works(&instruction(field), &self.listed)
            }
            _ => return None,
        };
        self.cite(works, shown)
    }

    /// The citation in the tag of a content control.
    pub(super) fn tag(&mut self, tag: &str, shown: &str) -> Option<Vec<Inline>> {
        let json = STANDARD.decode(tag.strip_prefix(MENDELEY)?);
        let json = json.ok().and_then(|j| String::from_utf8(j).ok());
        self.cite(json.and_then(|j| csl(&j)), shown)
    }

    pub(super) fn is_tag(tag: &str) -> bool {
        tag.starts_with(MENDELEY)
    }

    /// Whether a field prints the list of works, and there is one to put in
    /// its place.
    pub(super) fn is_list(&mut self, field: &str, notes: &mut Notes) -> bool {
        let starts = starts(field);
        let starts: Vec<&str> = starts.iter().map(String::as_str).collect();
        // Zotero lists works that nobody cites when asked to, and says no more
        // of them than where they are.
        let uncited = field
            .split_once("\"uncited\":[")
            .is_some_and(|(_, rest)| !rest.trim_start().starts_with(']'));
        let cited = match starts.as_slice() {
            // Word lists all it has, cited or not.
            ["BIBLIOGRAPHY", ..] => {
                for (name, source) in self.listed.clone() {
                    let title = source.title.clone();
                    if self.key(&name, source).is_none() {
                        notes.add(Kind::BibliographyEntries, title);
                    }
                }
                self.style = self.style.take().or(self.words_style.clone());
                false
            }
            ["ADDIN", "ZOTERO_BIBL" | "EN.REFLIST", ..] | ["ADDIN", "MENDELEY", "BIBLIOGRAPHY"] => {
                true
            }
            _ => return false,
        };
        self.put_list(!cited, uncited, notes)
    }

    /// Whether Quoin's list goes in the place of the one there. That stays
    /// when it says more than the works that were read.
    fn put_list(&mut self, full: bool, uncited: bool, notes: &mut Notes) -> bool {
        if self.keys.is_empty() {
            return false;
        }
        if uncited || self.unread {
            notes.add(Kind::WorksKept, "");
            return false;
        }
        self.list = Some(full);
        self.lists += 1;
        true
    }

    /// The same for a content control.
    pub(super) fn is_list_tag(&mut self, tag: &str, notes: &mut Notes) -> bool {
        tag.starts_with(MENDELEY_LIST) && self.put_list(false, false, notes)
    }

    fn cite(&mut self, works: Option<Vec<Work>>, shown: &str) -> Option<Vec<Inline>> {
        let out = works.and_then(|works| self.cites(works));
        match &out {
            Some(_) => _ = self.shown.get_or_insert_with(|| shown.to_string()),
            None => self.unread = true,
        }
        out
    }

    fn cites(&mut self, works: Vec<Work>) -> Option<Vec<Inline>> {
        let mut out = Vec::new();
        // All of them or none, so that no work goes without a word.
        let keys = works.iter().map(|w| self.key(&w.name, w.source.clone()));
        let keys: Option<Vec<String>> = keys.collect();
        for (work, key) in works.into_iter().zip(keys?) {
            let before = work.before.trim();
            if !before.is_empty() {
                out.push(Inline::Text(format!("{before} ")));
            }
            let after = work.after.trim().trim_start_matches(',').trim_start();
            let detail: Vec<&str> = [work.at.trim(), after]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect();
            out.push(Inline::Cite {
                key,
                how: work.how,
                detail: match detail.is_empty() {
                    true => Vec::new(),
                    false => vec![Inline::Text(detail.join(", "))],
                },
            });
        }
        (!out.is_empty()).then_some(out)
    }

    /// The key of a work, which goes in the file the first time.
    fn key(&mut self, name: &str, mut source: Source) -> Option<String> {
        let name = match name.is_empty() {
            true => format!("{source:?}"),
            false => name.to_string(),
        };
        if let Some(key) = self.keys.get(&name) {
            return Some(key.clone());
        }
        let first = key(&source);
        let taken = |k: &String| self.keys.values().any(|t| t == k);
        let key = std::iter::once(first.clone())
            .chain((b'b'..=b'z').map(|c| format!("{first}{}", char::from(c))))
            .chain((2..).map(|n| format!("{first}-{n}")))
            .find(|k| !taken(k))?;
        self.leave_out(&mut source);
        self.entries.push(write_source("", &key, &source).ok()?);
        self.keys.insert(name, key.clone());
        Some(key)
    }

    /// Clears what cannot be written of a work, each on its own, so that a
    /// date such as "in press" does not take its address with it.
    fn leave_out(&mut self, source: &mut Source) {
        let parts: [fn(&mut Source) -> &mut String; 4] = [
            |s| &mut s.date,
            |s| &mut s.url,
            |s| &mut s.read,
            |s| &mut s.doi,
        ];
        for part in parts {
            // The work as if it had nothing else, but the address that the
            // day it was read goes with.
            let alone = |said: &str| {
                let mut only = Source {
                    kind: source.kind,
                    title: source.title.clone(),
                    url: "https://example.org".into(),
                    ..Source::default()
                };
                *part(&mut only) = said.to_string();
                write_source("", "work", &only).is_ok()
            };
            let said = part(&mut source.clone()).clone();
            if alone(&said) {
                continue;
            }
            // The year is worth having without the rest: Spring 2012.
            let year = said
                .split(|c: char| !c.is_ascii_digit())
                .find(|w| w.len() == 4 && alone(w))
                .unwrap_or_default()
                .to_string();
            let undated = ["n.d.", "n.d", "nd", "no date"].contains(&said.to_lowercase().trim());
            if !undated {
                self.lost.push(format!("“{said}” of “{}”", source.title));
            }
            *part(source) = year;
        }
    }

    /// Puts the works in a file, with the list of them in its style at the
    /// end when the document has none.
    pub(super) fn settle(&self, doc: &mut Doc, files: &mut Pictures, notes: &mut Notes) {
        if self.keys.is_empty() {
            return;
        }
        for lost in &self.lost {
            notes.add(Kind::WorkDetails, lost.as_str());
        }
        let known = self.style.as_deref().and_then(style_like);
        if let (Some(style), None) = (&self.style, &known) {
            let name = style.rsplit('/').next().unwrap_or_default();
            notes.add(Kind::CitationStyle, name);
        }
        let (style, cites) = known.unwrap_or_else(|| self.guess());
        each_runs(&mut doc.blocks, &mut |runs| fit(runs, cites, false));
        let list = |titled: bool| Block::Bibliography {
            path: FILE.into(),
            style: style.clone(),
            titled,
            full: self.list == Some(true),
        };
        let mut there = false;
        // Typst has one for the whole document.
        doc.blocks.retain_mut(|b| {
            let is = matches!(b, Block::Bibliography { .. });
            if is && !there {
                *b = list(false);
            }
            !is || !std::mem::replace(&mut there, true)
        });
        if !there {
            doc.blocks.push(list(true));
        }
        let text = self.entries.join("\n");
        files.files.push((FILE.into(), text.into_bytes()));
    }

    /// The nearest style to what a citation shows.
    fn guess(&self) -> (String, Cites) {
        let shown = self.shown.as_deref().unwrap_or_default();
        let style = if shown.contains(char::is_alphabetic) {
            "apa"
        } else if shown.contains(['[', '(']) {
            "ieee"
        } else {
            "vancouver-superscript"
        };
        style_like(style).unwrap_or_else(|| (style.into(), Cites::Other))
    }

    /// Stands where the list goes until its style is known.
    pub(super) fn list() -> Block {
        Block::Bibliography {
            path: FILE.into(),
            style: String::new(),
            titled: false,
            full: false,
        }
    }
}

/// Has the citations among `runs` read as they did, in a style that cites
/// like this.
fn fit(runs: &mut Vec<Inline>, cites: Cites, in_note: bool) {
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

/// The works in a citation written as CSL JSON.
fn csl(field: &str) -> Option<Vec<Work>> {
    let json = &field[field.find('{')?..];
    let all = serde_json::Deserializer::from_str(json);
    let citation = all.into_iter::<Value>().next()?.ok()?;
    let items = citation["citationItems"].as_array()?;
    items.iter().map(csl_work).collect()
}

fn csl_work(item: &Value) -> Option<Work> {
    let words = |key: &str| match &item[key] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    let of = &item["itemData"];
    let mut source = from_csl(of)?;
    // What a DOI leads to is not worth an address too.
    if source.doi.is_empty() {
        source.url = of["URL"].as_str().unwrap_or_default().trim().into();
        source.read = read_on(&of["accessed"]["date-parts"][0]).unwrap_or_default();
    }
    // An address in the person's library. The numbers a citation gives its
    // works start again in the next.
    let name = ["uris", "uri"].iter().find_map(|k| item[*k][0].as_str());
    Some(Work {
        name: name.unwrap_or_default().into(),
        source,
        before: words("prefix"),
        at: place(&words("label"), &words("locator")),
        after: words("suffix"),
        how: match item["suppress-author"].as_bool() {
            Some(true) => Cited::Year,
            _ => Cited::Plain,
        },
    })
}

/// A day such as 2024-05-03, of a list of its parts.
fn read_on(parts: &Value) -> Option<String> {
    let number = |v: &Value| v.as_u64().or_else(|| v.as_str()?.parse().ok());
    let [year, month, day] = [0, 1, 2].map(|n| number(&parts[n]));
    Some(format!("{:04}-{:02}-{:02}", year?, month?, day?))
}

/// Where in a work, as CSL has it: a page unless it says otherwise.
fn place(label: &str, locator: &str) -> String {
    let locator = locator.trim();
    if locator.is_empty() {
        return String::new();
    }
    let many = locator.contains(['-', '–', ',', '&']);
    let sign = match label {
        // Such as "p. 4" or "ch. 2", typed as the page.
        "" | "page" if locator.starts_with(char::is_alphabetic) => return locator.into(),
        "" | "page" if many => "pp.",
        "" | "page" => "p.",
        "chapter" => "ch.",
        "volume" => "vol.",
        "section" => "sec.",
        "paragraph" => "para.",
        "figure" => "fig.",
        "line" => "l.",
        "note" => "n.",
        "verse" => "v.",
        other => other,
    };
    format!("{sign} {locator}")
}

/// The style in the properties that Zotero and Mendeley Desktop leave.
fn style_said(custom: &str) -> Option<String> {
    let tree = roxmltree::Document::parse(custom).ok()?;
    let mut zotero: Vec<(usize, String)> = Vec::new();
    let mut mendeley = None;
    for p in elements(tree.root_element()) {
        let name = attr(p, "name").unwrap_or_default();
        let value = words(p);
        if let Some(n) = name.strip_prefix("ZOTERO_PREF_") {
            zotero.push((n.parse().unwrap_or(0), value));
        } else if name == "Mendeley Citation Style_1" {
            mendeley = Some(value.trim().into());
        }
    }
    // Zotero cuts what it says into short pieces.
    zotero.sort();
    let said: String = zotero.into_iter().map(|(_, part)| part).collect();
    let (_, rest) = said.split_once("<style id=\"").unzip();
    let id = rest.and_then(|r| r.split_once('"'));
    id.map(|(id, _)| id.to_string()).or(mendeley)
}

/// A style by the name that Word or EndNote shows it by, such as "APA 7th"
/// or "Harvard - Anglia", as its first word.
fn plain_style(name: &str) -> Option<String> {
    let name = name.trim_start_matches(['\\', '/']).to_lowercase();
    let style = [
        ("apa", "apa"),
        ("ieee", "ieee"),
        ("mla", "mla"),
        ("chicago", "chicago-author-date"),
        ("turabian", "chicago-author-date"),
        ("harvard", "harvard-cite-them-right"),
        ("vancouver", "vancouver"),
        ("numbered", "ieee"),
        ("iso690n", "iso-690-numeric"),
        ("iso690", "iso-690-author-date"),
        ("gost", "gost-r-705-2008-numeric"),
    ]
    .into_iter()
    .find_map(|(word, style)| name.starts_with(word).then_some(style))?;
    let notes = style.starts_with("chicago") && name.contains("footnote");
    Some(if notes { "chicago-notes" } else { style }.into())
}
