// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Word file that comes back with changes and comments (issue #278), read
//! as its words before the changes and what was done to them.

use std::collections::HashMap;
use std::io::Cursor;

use quoin_source::{Did, LineKind, NOT_HERE, Paragraph, Reviewed, Spot, THING, Written};
use roxmltree::{Document, Node};
use zip::ZipArchive;

use super::package::Package;
use super::remarks::{self, Remark};
use super::styles::{Numbering, Role, Styles, list_of};
use super::{MAX_DEPTH, NOT_WORD};
use crate::xml::{attr, child, elements};

/// What a Word file came back with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Returned {
    pub text: Reviewed,
    /// The comments, in the order of `text.comments`.
    pub remarks: Vec<Remark>,
    /// Changes to how words and paragraphs look, which are only counted.
    pub looks: usize,
}

/// Who made a change, and when.
type Hand = (String, String);

#[derive(Default)]
struct Reader {
    styles: Styles,
    numbering: Numbering,
    ids: HashMap<String, usize>,
    out: Vec<Paragraph>,
    /// Paragraphs that run on into the next, as their ends were added.
    open: Option<Paragraph>,
    starts: HashMap<usize, Spot>,
    ends: HashMap<usize, Spot>,
    looks: usize,
    /// The fields that are open, and whether each has come to what it shows.
    /// One never does that shows the number of a page, which Word works out
    /// for its own pages.
    fields: Vec<Field>,
    /// The table, the row and the column that is being read, and how many
    /// tables there were.
    cell: Option<(usize, usize, usize)>,
    tables: usize,
    /// How the words that are being read look.
    look: u32,
}

pub fn returned(bytes: Vec<u8>) -> Result<Returned, String> {
    let mut package = Package {
        zip: ZipArchive::new(Cursor::new(bytes)).map_err(|_| NOT_WORD)?,
    };
    let main = package
        .relations("")
        .into_values()
        .find(|r| r.kind == "officeDocument")
        .map_or_else(|| "word/document.xml".into(), |r| r.target);
    let text = package.part(&main).ok_or(NOT_WORD)?;
    let relations = package.relations(&main);
    let mut other = |kind: &str| {
        let target = &relations.values().find(|r| r.kind == kind)?.target;
        package.part(target)
    };
    let mut found = remarks::Found::default();
    if let Some(comments) = other("comments") {
        found = remarks::read(&comments, other("commentsExtended").as_deref());
    }
    let mut reader = Reader {
        styles: other("styles")
            .map(|t| Styles::read(&t))
            .unwrap_or_default(),
        numbering: other("numbering")
            .map(|t| Numbering::read(&t))
            .unwrap_or_default(),
        ids: found.by_id,
        ..Default::default()
    };
    let tree = Document::parse(&text).map_err(|_| NOT_WORD)?;
    let body = child(tree.root_element(), "body").ok_or(NOT_WORD)?;
    reader.story(body, None, 0);
    for kind in ["footnotes", "endnotes"] {
        let Some(text) = other(kind) else { continue };
        let Ok(tree) = Document::parse(&text) else {
            continue;
        };
        for n in elements(tree.root_element()) {
            // Word keeps the lines between notes and text among them.
            if attr(n, "type").is_none_or(|t| t == "normal") {
                reader.story(n, None, 0);
            }
        }
    }
    let spots = |n: usize| {
        let end = reader.ends.get(&n).or_else(|| reader.starts.get(&n))?;
        let start = reader.starts.get(&n).unwrap_or(end);
        // One may start or end after the last paragraph.
        let last = reader.out.len().checked_sub(1)?;
        let within = |spot: Spot| match spot.0 > last {
            true => (last, before(&reader.out[last])),
            false => spot,
        };
        Some((within(*start.min(end)), within(*end)))
    };
    // The line that Quoin added on the way out is not what somebody said.
    for said in found
        .remarks
        .iter_mut()
        .filter_map(|r| r.messages.first_mut())
    {
        let line = said.text.split('\n').next().unwrap_or_default();
        if line.starts_with(&format!("{NOT_HERE}“")) && line.ends_with('”') {
            said.text = said.text[line.len()..].trim_start().to_owned();
        }
    }
    Ok(Returned {
        text: Reviewed {
            comments: (0..found.remarks.len()).map(spots).collect(),
            paragraphs: reader.out,
        },
        remarks: found.remarks,
        looks: reader.looks,
    })
}

fn hand(node: Node) -> Hand {
    let get = |name: &str| attr(node, name).unwrap_or_default().to_owned();
    let by = Some(get("author")).filter(|a| !a.trim().is_empty());
    (by.unwrap_or_else(|| "Someone".into()), get("date"))
}

/// How far the reading of a field has come.
#[derive(Clone, Copy, PartialEq)]
enum Field {
    Told,
    Shows,
    Page,
}

/// What a change does to the words in it.
#[derive(Clone, PartialEq)]
enum Doing {
    Added(Hand),
    Removed(Hand),
    /// Added by one person and taken out by another.
    Never,
}

/// How many characters `p` had before the changes.
fn before(p: &Paragraph) -> usize {
    let kept = p.pieces.iter().filter(|w| w.did != Did::Added);
    kept.map(|w| w.text.chars().count()).sum()
}

impl Reader {
    /// The paragraphs of a body, a cell, a note or a text box.
    fn story(&mut self, node: Node, doing: Option<&Doing>, depth: usize) {
        let around = self.open.take();
        let first = self.out.len();
        self.blocks(node, doing, depth);
        self.close(first);
        self.open = around;
    }

    fn blocks(&mut self, node: Node, doing: Option<&Doing>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for n in elements(node) {
            match n.tag_name().name() {
                "p" => self.paragraph(n, doing, depth),
                "tbl" => {
                    let first = self.out.len();
                    self.close(first);
                    let around = self.cell.replace((self.tables, 0, 0));
                    self.tables += 1;
                    self.blocks(n, doing, depth + 1);
                    self.cell = around;
                }
                "tr" => {
                    let changed = child(n, "trPr").and_then(|p| change(p, doing));
                    self.blocks(n, changed.as_ref().or(doing), depth + 1);
                    if let Some((_, row, column)) = &mut self.cell {
                        (*row, *column) = (*row + 1, 0);
                    }
                }
                "tc" => {
                    self.story(n, doing, depth + 1);
                    let wide = child(n, "tcPr").and_then(|p| child(p, "gridSpan"));
                    let wide = wide.and_then(|s| attr(s, "val")?.parse().ok());
                    if let Some((_, _, column)) = &mut self.cell {
                        *column += wide.unwrap_or(1usize).clamp(1, 100);
                    }
                }
                "sdt" => {
                    if let Some(inside) = child(n, "sdtContent") {
                        self.blocks(inside, doing, depth + 1);
                    }
                }
                "AlternateContent" => {
                    if let Some(inside) = child(n, "Choice").or_else(|| child(n, "Fallback")) {
                        self.blocks(inside, doing, depth + 1);
                    }
                }
                "customXml" | "smartTag" => self.blocks(n, doing, depth + 1),
                name @ ("ins" | "moveTo" | "del" | "moveFrom") => {
                    let doing = made(name, n, doing);
                    self.blocks(n, Some(&doing), depth + 1);
                }
                "commentRangeStart" => self.mark(n, false),
                "commentRangeEnd" => self.mark(n, true),
                _ => {}
            }
        }
    }

    /// Ends what is open where nothing follows it to run on into.
    fn close(&mut self, first: usize) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        let new = open.pieces.iter().all(|p| p.did == Did::Added);
        if new
            && self.out.len() > first
            && let Some(last) = self.out.last_mut()
        {
            // A new paragraph after the one before.
            let (by, at) = open
                .pieces
                .first()
                .map(|p| (p.by.clone(), p.at.clone()))
                .unwrap_or_default();
            last.pieces.push(Written {
                text: "\n".into(),
                did: Did::Added,
                by,
                at,
            });
            last.pieces.append(&mut open.pieces);
            last.kinds.append(&mut open.kinds);
            return;
        }
        self.out.push(open);
    }

    fn mark(&mut self, node: Node, end: bool) {
        let Some(&n) = attr(node, "id").and_then(|id| self.ids.get(id)) else {
            return;
        };
        let spot = match &self.open {
            Some(p) => (self.out.len(), before(p)),
            None => (self.out.len(), 0),
        };
        if end {
            self.ends.insert(n, spot);
        } else {
            self.starts.entry(n).or_insert(spot);
        }
    }

    fn kind(&self, settings: Option<Node>) -> (LineKind, bool) {
        let style = settings
            .and_then(|p| child(p, "pStyle"))
            .and_then(|s| attr(s, "val"));
        let role = style.map_or(Role::Body, |s| self.styles.role(s));
        if let Role::Heading(level) = role {
            return (LineKind::Heading(level), false);
        }
        let list = settings
            .and_then(list_of)
            .or_else(|| {
                let chain = self.styles.chain(style?);
                chain.into_iter().find_map(|s| s.list.clone())
            })
            .filter(|(id, _)| id != "0");
        let kind = match list {
            Some((id, level)) => {
                let levels = self.numbering.lists.get(&id);
                match levels.and_then(|l| l.get(level)) {
                    Some(Some(_)) => LineKind::EnumItem,
                    _ => LineKind::ListItem,
                }
            }
            None => LineKind::Paragraph,
        };
        (kind, role == Role::Caption)
    }

    fn paragraph(&mut self, node: Node, doing: Option<&Doing>, depth: usize) {
        let settings = child(node, "pPr");
        // The document makes its lists of contents and figures itself, and its index.
        let style = settings.and_then(|p| child(p, "pStyle"));
        let style = style.and_then(|s| attr(s, "val"));
        if style.is_some_and(|s| matches!(self.styles.role(s), Role::Contents | Role::Index)) {
            return;
        }
        self.looks += usize::from(settings.is_some_and(|s| child(s, "pPrChange").is_some()));
        let (kind, caption) = self.kind(settings);
        let mut p = self.open.take().unwrap_or_else(|| Paragraph {
            cell: self.cell,
            ..Default::default()
        });
        p.kinds.push(kind);
        p.caption |= caption;
        self.open = Some(p);
        let mut boxes = Vec::new();
        self.runs(node, doing, depth, &mut boxes);
        let end = settings
            .and_then(|p| child(p, "rPr"))
            .and_then(|r| change(r, doing));
        match end {
            Some(Doing::Added((by, at))) => {
                self.write("\n", Did::Added, &(by, at));
            }
            end => {
                let Some(mut p) = self.open.take() else {
                    return;
                };
                let gone = p.pieces.iter().all(|w| w.did != Did::Kept);
                if let Some(Doing::Removed(hand)) = end
                    && !gone
                {
                    p.joined = Some(hand);
                }
                self.out.push(p);
            }
        }
        for b in boxes {
            self.story(b, doing, depth + 1);
        }
    }

    fn write(&mut self, text: &str, did: Did, (by, at): &Hand) {
        let Some(p) = &mut self.open else { return };
        if text.is_empty() {
            return;
        }
        if did != Did::Added {
            p.looks.extend(text.chars().map(|_| self.look));
        }
        match p.pieces.last_mut() {
            Some(last) if last.did == did && last.by == *by => last.text.push_str(text),
            _ => p.pieces.push(Written {
                text: text.into(),
                did,
                by: by.clone(),
                at: at.clone(),
            }),
        }
    }

    fn runs<'a, 'i>(
        &mut self,
        node: Node<'a, 'i>,
        doing: Option<&Doing>,
        depth: usize,
        boxes: &mut Vec<Node<'a, 'i>>,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        for n in elements(node) {
            match n.tag_name().name() {
                "r" => {
                    let settings = child(n, "rPr");
                    let looks = settings.is_some_and(|s| child(s, "rPrChange").is_some());
                    self.looks += usize::from(looks);
                    if let Some(p) = self.open.as_mut().filter(|_| looks) {
                        p.looked = true;
                    }
                    let around = std::mem::replace(&mut self.look, settings.map_or(0, look));
                    self.runs(n, doing, depth + 1, boxes);
                    self.look = around;
                }
                name @ ("ins" | "moveTo" | "del" | "moveFrom") => {
                    let doing = made(name, n, doing);
                    self.runs(n, Some(&doing), depth + 1, boxes);
                }
                "commentRangeStart" => self.mark(n, false),
                "commentRangeEnd" => self.mark(n, true),
                "commentReference" => {
                    let id = attr(n, "id").and_then(|id| self.ids.get(id));
                    if id.is_some_and(|n| !self.ends.contains_key(n)) {
                        self.mark(n, true);
                    }
                }
                "t" | "delText" => self.words(n.text().unwrap_or_default(), doing),
                "tab" | "ptab" | "br" | "cr" => self.words(" ", doing),
                "noBreakHyphen" => self.words("\u{2011}", doing),
                "softHyphen" => self.words("\u{ad}", doing),
                "fldChar" => match attr(n, "fldCharType") {
                    Some("begin") => self.fields.push(Field::Told),
                    Some("separate") => {
                        if let Some(f @ Field::Told) = self.fields.last_mut() {
                            *f = Field::Shows;
                        }
                    }
                    Some("end") => {
                        self.fields.pop();
                    }
                    _ => {}
                },
                "instrText" => {
                    let what = n.text().unwrap_or_default();
                    let page = matches!(
                        what.split_whitespace().next(),
                        Some("PAGE" | "PAGEREF" | "NUMPAGES")
                    );
                    if let Some(f) = self.fields.last_mut().filter(|_| page) {
                        *f = Field::Page;
                    }
                }
                "footnoteReference" | "endnoteReference" | "sym" | "oMath" | "oMathPara"
                | "object" => self.words(&THING.to_string(), doing),
                "drawing" | "pict" => {
                    self.words(&THING.to_string(), doing);
                    let inside = n
                        .descendants()
                        .filter(|b| b.tag_name().name() == "txbxContent");
                    boxes.extend(inside.take(1));
                }
                "sdt" => {
                    if let Some(inside) = child(n, "sdtContent") {
                        self.runs(inside, doing, depth + 1, boxes);
                    }
                }
                "AlternateContent" => {
                    if let Some(inside) = child(n, "Choice").or_else(|| child(n, "Fallback")) {
                        self.runs(inside, doing, depth + 1, boxes);
                    }
                }
                "hyperlink" | "fldSimple" | "smartTag" | "customXml" | "dir" | "bdo" => {
                    self.runs(n, doing, depth + 1, boxes);
                }
                _ => {}
            }
        }
    }

    fn words(&mut self, text: &str, doing: Option<&Doing>) {
        if self.fields.iter().any(|f| *f != Field::Shows) {
            return;
        }
        // Word shows a line break inside words as a space too.
        let text = text.replace(['\n', '\r'], " ");
        match doing {
            None => self.write(&text, Did::Kept, &Hand::default()),
            Some(Doing::Added(hand)) => self.write(&text, Did::Added, hand),
            Some(Doing::Removed(hand)) => self.write(&text, Did::Removed, hand),
            Some(Doing::Never) => {}
        }
    }
}

/// How words with `settings` look, as a number that differs where they do. What
/// only Word sees, such as the language, is no part of it.
fn look(settings: Node) -> u32 {
    let mut out = 0;
    let mut add = |bit: u32| out |= 1 << bit;
    for n in elements(settings) {
        let value = attr(n, "val").unwrap_or_default();
        if matches!(value, "0" | "false" | "none" | "off" | "auto" | "baseline") {
            continue;
        }
        match n.tag_name().name() {
            "b" => add(0),
            "i" => add(1),
            "u" => add(2),
            "strike" => add(3),
            "highlight" => add(4),
            "vertAlign" => add(if value == "subscript" { 5 } else { 6 }),
            // Two colours differ, though which is which is lost.
            "color" => {
                let n = u32::from_str_radix(value, 16).unwrap_or(1);
                add(8 + (n ^ (n >> 7) ^ (n >> 15)) % 24);
            }
            _ => {}
        }
    }
    out
}

/// The change that `name` makes to what is in `node`, inside another.
fn made(name: &str, node: Node, inside: Option<&Doing>) -> Doing {
    let added = matches!(name, "ins" | "moveTo");
    match inside {
        Some(Doing::Added(_)) if !added => Doing::Never,
        Some(Doing::Removed(_)) if added => Doing::Never,
        Some(Doing::Never) => Doing::Never,
        _ if added => Doing::Added(hand(node)),
        _ => Doing::Removed(hand(node)),
    }
}

/// The change to the end of a paragraph, or to a row, from its settings.
fn change(settings: Node, inside: Option<&Doing>) -> Option<Doing> {
    let mut found = None;
    for n in elements(settings) {
        let name = n.tag_name().name();
        if matches!(name, "ins" | "moveTo" | "del" | "moveFrom") {
            found = Some(made(name, n, found.as_ref().or(inside)));
        }
    }
    found
}
