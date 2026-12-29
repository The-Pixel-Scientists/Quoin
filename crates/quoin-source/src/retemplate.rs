//! Another template for a document that is written already (#368). What it
//! says goes into the new template's main file, each part where the new one
//! has a place for it and the rest in the main part. The look the document
//! had gives way, and the words, pictures, references and comments stay.

use std::collections::HashSet;
use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode};

use crate::slots::{Slot, SlotKind};
use crate::{BlockKind, Document, EditError, Patch, callee_name, local_names};

/// What is known of the two templates beside their main files.
#[derive(Debug, Clone, Default)]
pub struct Switch {
    /// Functions of the old template that the new one does not have.
    pub gone: Vec<String>,
    /// Blocks that templates come with, such as `= Background`. One with
    /// nothing written under it is not the person's.
    pub sketch: HashSet<String>,
    /// The new template prints a list of contents of its own.
    pub contents: bool,
}

/// Why a document cannot take another template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stays {
    /// The new template has no slots to put the writing in.
    NoSlots,
    /// Its pages are laid out by a call that has some of the words in it.
    LaidOut(String),
    /// It uses this function, which the old template has and the new has not.
    Uses(String),
}

/// Slots of different names that are for the same thing, the likeliest first.
const ALIKE: &[&[&str]] = &[
    &["title", "subject"],
    &["summary", "abstract", "points", "lead", "message"],
    &["byline", "authors", "author", "sender", "details"],
];

/// What a first heading says where the part under it is the summary.
const SUMMARIES: &[&str] = &["summary", "executive summary", "abstract", "key points"];

/// Slots that print a heading of their own, so one in the writing that says
/// the same is not needed.
const HEADED: &[&str] = &[
    "summary",
    "abstract",
    "points",
    "acknowledgements",
    "actions",
    "dates",
];

/// A poster's message is read from across the room. More than this is not.
const MESSAGE: usize = 300;

/// A summary is on the first page. A longer section is a part of its own.
const SUMMARY: usize = 3000;

/// How long a line under the title may be, and how many there are.
const LINE: usize = 140;
const LINES: usize = 3;

/// Some of the writing, and the slot it was in.
struct Part {
    name: String,
    label: String,
    kind: SlotKind,
    text: String,
}

/// The names that the Typst file `source` defines or brings in by name.
pub fn names_in(source: &str) -> Vec<String> {
    local_names(&typst_syntax::parse(source))
}

/// The path in `#import "path"`, or in an include.
fn path_in(node: &SyntaxNode) -> Option<String> {
    let path = node.children().find(|c| c.kind() == SyntaxKind::Str)?;
    Some(path.leaf_text().trim_matches('"').to_string())
}

/// Whether `path` is in the folder that a document keeps its template in.
fn of_template(path: &str) -> bool {
    path.trim_start_matches(['/', '.']).starts_with("template/")
}

/// The first call of one of `names` in `node`, or other use of one.
fn use_of(node: &LinkedNode<'_>, names: &[String]) -> Option<(String, Range<usize>)> {
    if node.kind() == SyntaxKind::Ident && names.iter().any(|n| n == node.leaf_text()) {
        // `size: 3pt` and `page.size` only look like one.
        let before = node.prev_sibling_kind();
        let named = node.parent_kind() == Some(SyntaxKind::Named) && node.index() == 0;
        if before != Some(SyntaxKind::Dot) && !named {
            return Some((node.leaf_text().to_string(), node.range()));
        }
    }
    node.children().find_map(|c| use_of(&c, names))
}

impl Document {
    /// The text of every block that is neither a prompt nor a slot's marker:
    /// what a template's main file brings to a new document.
    pub fn sketch(&self) -> Vec<String> {
        (0..self.blocks.len())
            .filter(|b| self.is_writing(*b) && !self.is_prompt(*b))
            .map(|b| self.block_text(b).to_string())
            .collect()
    }

    fn block_text(&self, block: usize) -> &str {
        self.source()[self.blocks[block].range.clone()].trim()
    }

    /// Whether `block` holds something that shows.
    fn is_writing(&self, block: usize) -> bool {
        let b = &self.blocks[block];
        let settings = b.kind == BlockKind::Locked && crate::is_setting(self.block_text(block));
        !matches!(b.kind, BlockKind::Break | BlockKind::Comment)
            && !settings
            && self.slot_marker(block).is_none()
    }

    /// The names this file has from anywhere but its template.
    fn own_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = 0;
        for node in self.src.root().children() {
            let range = at..at + node.len();
            at = range.end;
            let own = match node.kind() {
                SyntaxKind::LetBinding => true,
                SyntaxKind::ModuleImport => !path_in(node).is_some_and(|p| of_template(&p)),
                _ => false,
            };
            if own {
                out.extend(names_in(&format!("#{}", &self.source()[range])));
            }
        }
        out
    }

    /// This file without the functions in `gone`, which its template no
    /// longer has. Words that had a style by such a name stay as plain words.
    /// Answers the first name that cannot be taken off.
    ///
    /// The settings at the start are left: the new template has its own.
    pub fn without_styles(&self, gone: &[String]) -> Result<String, String> {
        let mut doc = Document::open(self.source(), self.config.clone());
        let start = doc.after_settings();
        let own = self.own_names();
        let gone: Vec<String> = gone.iter().filter(|n| !own.contains(n)).cloned().collect();
        // Each pass takes off one, and none puts one on.
        loop {
            let root = LinkedNode::new(doc.src.root());
            let Some((name, at)) = root
                .children()
                .filter(|n| match n.kind() {
                    SyntaxKind::ModuleImport => false,
                    SyntaxKind::LetBinding => true,
                    _ => n.offset() >= start,
                })
                .find_map(|n| use_of(&n, &gone))
            else {
                return Ok(doc.source().to_string());
            };
            let block = (doc.blocks.iter()).position(|b| b.range.contains(&at.start));
            let styled = block.filter(|b| doc.paragraph_style(*b).as_ref() == Some(&name));
            let patch = match (styled, block.and_then(|b| doc.prompt_plain(b))) {
                (Some(b), _) => doc.set_paragraph_style(b, None),
                (_, Some(patch)) => Ok(patch),
                _ => doc.clear_character_style(at.end + 1),
            };
            let was = doc.source().len();
            let off = patch.is_ok_and(|p| doc.apply(&p).is_ok());
            if !off || doc.source().len() >= was {
                return Err(name);
            }
        }
    }

    /// The main file of this document in another template: `to` is the main
    /// file that a new document in that template starts with.
    pub fn in_template(&self, to: &Document, switch: &Switch) -> Result<String, Stays> {
        let markers = to.markers();
        if markers.is_empty() {
            return Err(Stays::NoSlots);
        }
        let old = Document::open(
            self.without_styles(&switch.gone).map_err(Stays::Uses)?,
            self.config.clone(),
        );
        let start = old.after_settings();
        let kept = old.settings_to_keep(start)?;
        let subtitle = markers.iter().any(|(name, _)| name == "subtitle");
        let mut parts = old.parts(start, subtitle, switch);

        let s = to.source();
        let places = to.slots();
        let place = |name: &str| places.iter().find(|p| p.name == name);
        let main = places
            .iter()
            .find(|p| p.main && p.marker.is_some())
            .map_or_else(|| markers[markers.len() - 1].0.clone(), |p| p.name.clone());
        let mut held: Vec<Option<String>> = vec![None; markers.len()];
        let mut body = parts.pop().map_or(String::new(), |p| p.text);

        for (i, (name, _)) in markers.iter().enumerate() {
            let kind = place(name).map_or(SlotKind::Text, |p| p.kind);
            if *name != main
                && let Some(from) = parts.iter().position(|p| {
                    p.name == *name && (p.kind == SlotKind::Picture) == (kind == SlotKind::Picture)
                })
            {
                held[i] = Some(parts.remove(from).text);
            }
        }
        for (i, (name, _)) in markers.iter().enumerate() {
            if held[i].is_some() || *name == main {
                continue;
            }
            let kind = place(name).map_or(SlotKind::Text, |p| p.kind);
            let alike = ALIKE.iter().find(|g| g.contains(&name.as_str()));
            let fits = |p: &Part| {
                let same = alike.is_some_and(|g| g.contains(&p.name.as_str()));
                let short = name != "message" || p.text.chars().count() <= MESSAGE;
                match kind {
                    SlotKind::Picture => p.kind == SlotKind::Picture,
                    _ => same && short && p.kind != SlotKind::Picture,
                }
            };
            if let Some(from) = parts.iter().position(fits) {
                held[i] = Some(parts.remove(from).text);
            } else if let Some((part, rest)) = old
                .section_for(place(name), &body)
                .filter(|_| kind == SlotKind::Text)
            {
                held[i] = Some(part);
                body = rest;
            }
        }

        // What the new template has no place for goes above or below the
        // rest of the writing, as it was.
        let before = old.config.slots.iter().take_while(|d| !d.main).count();
        let after: HashSet<&str> = old
            .config
            .slots
            .iter()
            .skip(before)
            .map(|d| &*d.name)
            .collect();
        let (last, first): (Vec<_>, Vec<_>) =
            parts.iter().partition(|p| after.contains(p.name.as_str()));
        let mut whole: Vec<String> = first.into_iter().map(Part::loose).collect();
        whole.extend(Some(body).filter(|b| !b.trim().is_empty()));
        whole.extend(last.into_iter().map(Part::loose));
        if !whole.is_empty() {
            let at = markers.iter().position(|(n, _)| *n == main);
            held[at.unwrap_or(markers.len() - 1)] = Some(whole.join("\n\n"));
        }

        // The settings, then the slots. The document's own go above the call
        // that lays the pages out: Typst has no page settings below it.
        let mut out = String::new();
        let lead = &s[..markers[0].1.start];
        let show = lead.lines().find(|l| l.starts_with("#show:"));
        let show = show.map_or(lead.len(), |l| l.as_ptr() as usize - lead.as_ptr() as usize);
        out.push_str(&lead[..show]);
        out.push_str(&kept);
        out.push_str(lead[show..].trim_end());
        out.truncate(out.trim_end().len());
        out.push_str("\n\n");
        for (i, (_, marker)) in markers.iter().enumerate() {
            let until = markers.get(i + 1).map_or(s.len(), |(_, r)| r.start);
            match &held[i] {
                Some(text) => {
                    out.push_str(&s[marker.clone()]);
                    out.push_str(&format!("\n\n{}\n\n", text.trim()));
                }
                None => out.push_str(&s[marker.start..until]),
            }
        }
        let mut new = Document::open(format!("{}\n", out.trim_end()), to.config.clone());
        new.settle(&old);
        Ok(new.source().to_string())
    }

    /// Gives this document the language of `old`, and the words that ran
    /// along its pages.
    fn settle(&mut self, old: &Document) {
        let was = old.doc_settings();
        // Each is one the settings dialog can write, or it is left out.
        let put = |patch: Result<Patch, EditError>, doc: &mut Document| {
            if let Ok(patch) = patch {
                let _ = doc.apply_locked(&patch);
            }
        };
        let region = was.region.as_deref().map(crate::quote);
        if let Some(lang) = was.lang.as_deref().map(crate::quote) {
            put(self.set_doc_setting("text", "lang", Some(&lang)), self);
            put(
                self.set_doc_setting("text", "region", region.as_deref()),
                self,
            );
        }
        let ran = old.running();
        let mut now = self.running();
        now.header = ran.header;
        now.footer = ran.footer;
        now.mark = ran.mark;
        put(self.set_running(&now), self);
    }

    /// Of the settings before `end`, those about what the document says
    /// rather than how it looks.
    fn settings_to_keep(&self, end: usize) -> Result<String, Stays> {
        let mut kept = String::new();
        let s = self.source();
        let mut hash = None;
        for node in LinkedNode::new(self.src.root()).children() {
            let from = hash.take().unwrap_or(node.offset());
            if from >= end {
                break;
            }
            if node.kind() == SyntaxKind::Hash {
                hash = Some(node.offset());
                continue;
            }
            let text = &s[from..node.range().end];
            let line = format!("{text}\n");
            match node.kind() {
                SyntaxKind::LineComment | SyntaxKind::BlockComment | SyntaxKind::LetBinding => {
                    kept.push_str(&line);
                }
                SyntaxKind::ModuleImport if !path_in(&node).is_some_and(|p| of_template(&p)) => {
                    kept.push_str(&line);
                }
                SyntaxKind::SetRule => match called(&node).as_deref() {
                    // The template takes the title from its slot.
                    Some("document") => kept.push_str(&self.author_only(text)),
                    Some("heading" | "math.equation" | "par.line" | "enum" | "cite") => {
                        kept.push_str(&line);
                    }
                    _ => {}
                },
                SyntaxKind::ShowRule => {
                    let after = text.trim_start_matches("#show").trim_start();
                    if after.starts_with(':') {
                        if let Some(name) = laid_out_with_words(&node) {
                            return Err(Stays::LaidOut(name));
                        }
                    } else if ["\"", "regex(", "math.equation", "ref"]
                        .iter()
                        .any(|p| after.starts_with(p))
                    {
                        kept.push_str(&line);
                    }
                }
                _ => {}
            }
        }
        Ok(kept)
    }

    /// `rule`, a `#set document(..)`, without the title.
    fn author_only(&self, rule: &str) -> String {
        let mut doc = Document::open(rule, self.config.clone());
        if let Ok(patch) = doc.set_doc_setting("document", "title", None) {
            let _ = doc.apply_locked(&patch);
        }
        let left = doc.source().trim();
        if left.is_empty() || left == "#set document()" {
            return String::new();
        }
        format!("{left}\n")
    }

    /// The writing by the slot it is in, with the body last. Without slots
    /// it is a title, the lines under it for a `subtitle`, and a body.
    fn parts(&self, start: usize, subtitle: bool, switch: &Switch) -> Vec<Part> {
        let markers = self.markers();
        let len = self.source().len();
        let slots = self.slots();
        let mut out: Vec<Part> = Vec::new();
        let mut body = String::new();
        let mut add = |name: Option<&str>, text: String| {
            let slot = name.and_then(|n| slots.iter().find(|s| s.name == n));
            let text = text.trim();
            if text.is_empty() {
                return;
            }
            let Some(slot) = slot.filter(|s: &&Slot| s.declared && !s.main) else {
                body.push_str(if body.is_empty() { "" } else { "\n\n" });
                body.push_str(text);
                return;
            };
            match out.iter_mut().find(|p| p.name == slot.name) {
                Some(p) => {
                    p.text.push_str("\n\n");
                    p.text.push_str(text);
                }
                None => out.push(Part {
                    name: slot.name.clone(),
                    label: slot.label.clone(),
                    kind: slot.kind,
                    text: text.to_string(),
                }),
            }
        };
        let mut early = start..markers.first().map_or(len, |(_, r)| r.start);
        early.start = early.start.min(early.end);
        let mut title = None;
        if markers.is_empty() {
            title = (0..self.blocks.len()).find_map(|b| Some((b, self.title_words(b)?.0)));
        }
        let mut moved: Vec<usize> = title.iter().map(|t| t.0).collect();
        let under = moved.first().map_or(Vec::new(), |t| self.under_title(*t));
        if subtitle {
            moved.extend(&under);
        }
        add(None, self.left(early, &moved, switch));
        for (i, (name, marker)) in markers.iter().enumerate() {
            let until = markers.get(i + 1).map_or(len, |(_, r)| r.start);
            add(Some(name), self.left(marker.end..until, &[], switch));
        }
        if let Some((_, words)) = title.filter(|(_, w)| !w.is_empty()) {
            out.push(Part {
                name: "title".into(),
                label: "Title".into(),
                kind: SlotKind::Line,
                text: self.source()[words].to_string(),
            });
        }
        if subtitle && !under.is_empty() {
            let words = under.iter().map(|b| {
                self.aligned_words(*b)
                    .map_or(self.block_text(*b), |(w, _)| &self.source()[w])
            });
            out.push(Part {
                name: "subtitle".into(),
                label: "Subtitle".into(),
                kind: SlotKind::Line,
                text: words.collect::<Vec<_>>().join("\n\n"),
            });
        }
        out.push(Part {
            name: String::new(),
            label: String::new(),
            kind: SlotKind::Text,
            text: body,
        });
        out
    }

    /// The few short lines between the title and the first heading, page
    /// break or list of contents: who wrote it, when, and for whom.
    fn under_title(&self, title: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for b in (title + 1..self.blocks.len()).filter(|b| self.is_writing(*b)) {
            let text = self.block_text(b);
            let heading = matches!(self.blocks[b].kind, BlockKind::Heading(_));
            if heading || self.is_page_break(b) || text.starts_with("#outline(") {
                return out;
            }
            let line = self.blocks[b].kind == BlockKind::Paragraph
                && self.paragraph_style(b).is_none()
                && !self.is_figure(b)
                && !text.contains("#image(")
                && self.aligned_words(b).is_none_or(|(_, bare)| bare)
                && text.chars().count() <= LINE;
            if !line || out.len() == LINES {
                break;
            }
            out.push(b);
        }
        Vec::new()
    }

    /// The writing in `range` without the blocks `moved`, prompts, what the
    /// template came with and nothing was written under, and a list of
    /// contents where the new template has one.
    fn left(&self, range: Range<usize>, moved: &[usize], switch: &Switch) -> String {
        let blocks: Vec<usize> = (0..self.blocks.len())
            .filter(|b| {
                let r = &self.blocks[*b].range;
                range.start <= r.start && r.start < range.end && self.is_writing(*b)
            })
            .collect();
        let prompts = blocks.iter().filter(|b| self.is_prompt(**b)).count();
        let came = |b: usize| switch.sketch.contains(self.block_text(b));
        let mut out: HashSet<usize> = moved.iter().copied().collect();
        if blocks.iter().all(|b| self.is_prompt(*b) || came(*b)) && prompts > 0 {
            return String::new();
        }
        let mut contents = false;
        for (i, b) in blocks.iter().enumerate() {
            let text = self.block_text(*b);
            let list = switch.contents
                && text.starts_with("#outline(")
                && !text.contains("target:")
                && !text.contains('\n');
            let next = blocks.get(i + 1);
            let under = blocks[i + 1..].iter();
            let asked = under.clone().take_while(|n| self.is_prompt(**n)).count();
            let then = under.clone().nth(asked);
            let empty = matches!(self.blocks[*b].kind, BlockKind::Heading(_))
                && came(*b)
                && asked > 0
                && then.is_none_or(|n| matches!(self.blocks[*n].kind, BlockKind::Heading(_)));
            let break_after = contents && self.is_page_break(*b) && next.is_some();
            contents = list;
            if self.is_prompt(*b) || list || empty || break_after {
                out.insert(*b);
            }
        }
        let s = self.source();
        let mut text = String::new();
        let mut at = range.start;
        let mut cuts: Vec<usize> = out.into_iter().collect();
        cuts.sort_unstable();
        for b in cuts {
            let r = &self.blocks[b].range;
            text.push_str(&s[at..r.start.max(at)]);
            let rest = &s[r.end..range.end];
            at = r.end + (rest.len() - rest.trim_start().len());
        }
        text.push_str(&s[at..range.end]);
        text
    }

    /// The section of `body` that says what `slot` is for, and the rest.
    fn section_for(&self, slot: Option<&Slot>, body: &str) -> Option<(String, String)> {
        let slot = slot?;
        if !HEADED.contains(&slot.name.as_str()) {
            return None;
        }
        let doc = Document::open(body, self.config.clone());
        let level = |b: usize| match doc.blocks[b].kind {
            BlockKind::Heading(level) => Some(level),
            _ => None,
        };
        let heads: Vec<usize> = (0..doc.blocks.len())
            .filter(|b| level(*b).is_some())
            .collect();
        let summary = ALIKE[1].contains(&slot.name.as_str());
        let says = |b: usize| {
            let text = doc.block_text(b);
            // A reference to it would have nothing to lead to.
            if text.ends_with('>') {
                return false;
            }
            let words = text.trim_start_matches('=').trim().to_lowercase();
            words == slot.label.to_lowercase() || (summary && SUMMARIES.contains(&words.as_str()))
        };
        let first = *heads.first()?;
        let head = heads
            .iter()
            .copied()
            .take_while(|b| !summary || *b == first)
            .find(|b| says(*b))?;
        let end = heads
            .iter()
            .find(|b| **b > head && level(**b) <= level(head))
            .map_or(doc.blocks.len(), |b| *b);
        let start = |b: usize| doc.blocks.get(b).map_or(body.len(), |b| b.range.start);
        // A page break after it is for what comes next, unless there is one
        // before it already.
        let writing = |b: &usize| doc.is_writing(*b);
        let last = (head + 1..end).rev().find(writing)?;
        let breaks = |b: usize| doc.is_page_break(b);
        let until = start(if breaks(last) { last } else { end });
        let twice = breaks(last) && (0..head).rev().find(writing).is_some_and(breaks);
        let rest = if twice { start(end) } else { until };
        let r = doc.blocks[head].range.clone();
        let part = body[r.end..until].trim();
        let most = match slot.name.as_str() {
            "message" => MESSAGE,
            _ if summary => SUMMARY,
            _ => usize::MAX,
        };
        // A panel has no pages in it.
        let whole = !part.contains("#pagebreak(") && !part.contains("#set page(");
        (!part.is_empty() && whole && part.chars().count() <= most).then(|| {
            (
                part.to_string(),
                format!("{}{}", &body[..r.start], &body[rest..]),
            )
        })
    }
}

impl Part {
    /// This part where its slot is gone.
    fn loose(&self) -> String {
        match self.kind {
            _ if self.name == "title" && !self.text.contains("\n\n") => {
                format!("#title[{}]", self.text)
            }
            SlotKind::Text if self.name != "sign-off" => {
                format!("= {}\n\n{}", crate::escape_markup(&self.label), self.text)
            }
            _ => self.text.clone(),
        }
    }
}

/// The function that `node`, a call or a set rule, names.
fn called(node: &SyntaxNode) -> Option<String> {
    node.children().find_map(callee_name)
}

/// The function in `#show: ieee.with(title: [..])`, where what it is given
/// has words in it.
fn laid_out_with_words(rule: &LinkedNode<'_>) -> Option<String> {
    fn words(node: &LinkedNode<'_>) -> bool {
        node.kind() == SyntaxKind::ContentBlock || node.children().any(|c| words(&c))
    }
    let call = rule
        .children()
        .find(|c| c.kind() == SyntaxKind::FuncCall)
        .filter(words)?;
    let name = called(&call)?;
    Some(name.trim_end_matches(".with").to_string())
}

/// The styles file `mine` with every style of `theirs` that it lacks.
pub fn styles_joined(mine: &str, theirs: &str) -> String {
    let have = names_in(mine);
    let mut out = mine.to_string();
    let root = typst_syntax::parse(theirs);
    let mut at = 0;
    for node in root.children() {
        let range = at..at + node.len();
        at = range.end;
        let name = (node.kind() == SyntaxKind::LetBinding)
            .then(|| node.children().find_map(let_name))
            .flatten();
        if name.is_some_and(|n| !have.contains(&n)) {
            out.truncate(out.trim_end().len());
            // With what the same line says after it.
            let line = theirs[range.end..].lines().next().unwrap_or_default();
            let note = Some(line).filter(|l| l.trim_start().starts_with("//"));
            let note = note.unwrap_or_default();
            out.push_str(&format!("\n\n#{}{note}\n", &theirs[range]));
        }
    }
    out
}

/// The name that a part of a `#let` gives.
fn let_name(node: &SyntaxNode) -> Option<String> {
    match node.kind() {
        SyntaxKind::Ident => Some(node.leaf_text().to_string()),
        SyntaxKind::Closure => node.children().find_map(let_name),
        _ => None,
    }
}
