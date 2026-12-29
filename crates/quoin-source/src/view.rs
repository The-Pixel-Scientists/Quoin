//! A read-only view of an open document for the visual editor: blocks with
//! inline runs, each tied to its byte range in the source so the editor can
//! map a cursor position back to a source offset and ask for a patch.

use std::ops::Range;

use serde::Serialize;
use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::cell_lists::{inner_sign, is_list_item};
use crate::reading::cells;
use crate::{BlockKind, Document, UNNUMBERED, ticks};

/// One block as the editor shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BlockView {
    /// Index into `Document::blocks`.
    pub index: usize,
    pub kind: BlockKindView,
    pub range: Range<usize>,
    /// Nesting depth of a list, numbered list or term item; 0 otherwise.
    pub depth: usize,
    /// Inline content. Empty for breaks; one chip for a locked block.
    pub inlines: Vec<Inline>,
    /// A paragraph's style, when the whole paragraph is one call to a
    /// paragraph style the template declares (#17).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// A template's words that say what to write here (#363).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub prompt: bool,
    /// The level of the heading that a prompt is for (#365).
    #[serde(rename = "promptLevel", skip_serializing_if = "Option::is_none")]
    pub prompt_level: Option<u8>,
    /// A heading that takes no number where others have one (#387).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unnumbered: bool,
    /// A heading written as a call, which signs can say as well (#387).
    #[serde(rename = "calledHeading", skip_serializing_if = "std::ops::Not::not")]
    pub called_heading: bool,
    /// The slot this block starts, when it is one of the template's slot
    /// markers, `#slot("...")` (#30).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// For the two ends of a box round several blocks, whether this is the
    /// first (#454). `style` says which style the box has.
    #[serde(rename = "boxStarts", skip_serializing_if = "Option::is_none")]
    pub box_starts: Option<bool>,
}

/// A block's kind, flattened for serialisation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlockKindView {
    Paragraph,
    Heading { level: u8 },
    ListItem,
    TickItem { done: bool },
    EnumItem,
    TermItem,
    Break,
    Comment,
    Locked,
}

impl From<&BlockKind> for BlockKindView {
    fn from(k: &BlockKind) -> Self {
        match k {
            BlockKind::Paragraph => Self::Paragraph,
            BlockKind::Heading(level) => Self::Heading { level: *level },
            BlockKind::ListItem => Self::ListItem,
            BlockKind::TickItem(done) => Self::TickItem { done: *done },
            BlockKind::EnumItem => Self::EnumItem,
            BlockKind::TermItem => Self::TermItem,
            BlockKind::Break => Self::Break,
            BlockKind::Comment => Self::Comment,
            BlockKind::Locked => Self::Locked,
        }
    }
}

/// Inline content.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Inline {
    /// Text as the reader sees it. When `exact` is true, `text` equals the
    /// source in `range`, so any offset inside maps straight to the source.
    /// Otherwise (an escape, a shorthand, a line break in a paragraph) the
    /// run is atomic: the cursor may sit only at its ends.
    Text {
        text: String,
        range: Range<usize>,
        exact: bool,
        marks: Vec<Mark>,
    },
    /// Source the editor does not own, shown as a chip.
    Chip { label: String, range: Range<usize> },
    /// Maths, edited as a whole.
    Math {
        source: String,
        block: bool,
        /// The whole of it, with the call that describes it if there is one.
        range: Range<usize>,
        /// What a screen reader says for it (#188).
        #[serde(skip_serializing_if = "Option::is_none")]
        alt: Option<String>,
    },
    /// Raw text or code.
    Raw {
        text: String,
        lang: Option<String>,
        block: bool,
        range: Range<usize>,
    },
    /// A reference such as `@intro`.
    Ref {
        target: String,
        /// What it says after the work it cites, such as `p. 14`, or in
        /// place of the usual word for what it points at. Empty when that
        /// word is left out, as by `@days[]`.
        #[serde(skip_serializing_if = "Option::is_none")]
        words: Option<String>,
        range: Range<usize>,
    },
    /// A label such as `<intro>`.
    Label { name: String, range: Range<usize> },
    /// A bare link.
    Link { url: String, range: Range<usize> },
    /// A forced line break (`\`).
    Linebreak { range: Range<usize> },
    /// An owned function call, such as a footnote, citation or figure.
    Call {
        name: String,
        args: Vec<Arg>,
        range: Range<usize>,
        marks: Vec<Mark>,
    },
    /// A comment inside a paragraph.
    Comment { range: Range<usize> },
    /// Where an item of a list in brackets starts, such as in a cell
    /// (issue #441), or a heading. Its words follow, up to `end`, with the items in it.
    Item {
        sign: ItemSign,
        /// The number of one in a numbered list.
        #[serde(skip_serializing_if = "Option::is_none")]
        number: Option<usize>,
        /// How many items it is in.
        depth: usize,
        /// How many of them have a number, or the level of a heading.
        level: usize,
        /// Its sign, with the space after it.
        range: Range<usize>,
        end: usize,
    },
}

/// What an item of a list starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemSign {
    Bullet,
    Enum,
    Tick,
    Done,
    Heading,
}

/// Strong or emphasis around a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    Strong,
    Emph,
}

/// An argument of an owned call.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Arg {
    /// A content block, edited like a paragraph.
    Content {
        name: Option<String>,
        inlines: Vec<Inline>,
        range: Range<usize>,
    },
    /// Any other value, shown in a settings panel.
    Value {
        name: Option<String>,
        source: String,
        range: Range<usize>,
    },
    /// An owned call inside a call, such as the `image` in a figure or a
    /// `table.cell`, with its own arguments. `range` starts at its name.
    Call {
        name: Option<String>,
        callee: String,
        args: Vec<Arg>,
        range: Range<usize>,
    },
    /// An argument the editor does not own.
    Chip {
        name: Option<String>,
        range: Range<usize>,
    },
}

impl Inline {
    /// Where this piece ends in the source.
    pub(crate) fn end(&self) -> usize {
        match self {
            Inline::Text { range, .. }
            | Inline::Chip { range, .. }
            | Inline::Math { range, .. }
            | Inline::Raw { range, .. }
            | Inline::Ref { range, .. }
            | Inline::Label { range, .. }
            | Inline::Link { range, .. }
            | Inline::Linebreak { range }
            | Inline::Call { range, .. }
            | Inline::Comment { range } => range.end,
            Inline::Item { range, end, .. } => range.end.max(*end),
        }
    }
}

impl Document {
    /// The document as the visual editor shows it.
    pub fn view(&self) -> Vec<BlockView> {
        let mut out = Vec::with_capacity(self.blocks().len());
        let unnumbered = self.unnumbered();
        let tops: Vec<(usize, &SyntaxNode)> = self.tops().map(|n| (n.offset(), n.get())).collect();
        for (index, b) in self.blocks().iter().enumerate() {
            let mut w = Walker {
                doc: self,
                chips: &b.locked,
                emitted: Vec::new(),
                within: 0,
                items: Vec::new(),
            };
            let inlines = match b.kind {
                BlockKind::Break => Vec::new(),
                BlockKind::Comment => vec![Inline::Comment {
                    range: b.range.clone(),
                }],
                BlockKind::Locked => vec![w.chip(b.range.clone())],
                _ => {
                    let mut v = Vec::new();
                    // Only what is at the block, found by halves: this is
                    // done for every block on every keystroke.
                    let first = tops.partition_point(|(o, _)| *o < b.range.start);
                    let nodes: Vec<(usize, &SyntaxNode)> = tops[first..]
                        .iter()
                        .take_while(|(o, n)| o + n.len() <= b.range.end)
                        .copied()
                        .collect();
                    let around = tops.partition_point(|(o, n)| o + n.len() <= b.range.start);
                    let item = [
                        SyntaxKind::ListItem,
                        SyntaxKind::EnumItem,
                        SyntaxKind::TermItem,
                    ]
                    .into_iter()
                    .find_map(|k| {
                        let (o, n) = *tops.get(around)?;
                        if o == b.range.start && n.kind() == k {
                            return Some(n);
                        }
                        crate::find_node_at(n, o, b.range.start, k)
                    });
                    if let Some(n) = item {
                        // Nested items are blocks of their own: show only
                        // this item's text.
                        w.structural(n, b.range.start, b.range.end, &mut v);
                    } else if let [(o, n), ref rest @ ..] = nodes[..]
                        && n.kind() == SyntaxKind::Heading
                    {
                        // A heading, and perhaps the label that names it.
                        w.structural(n, o, o + n.len(), &mut v);
                        w.sequence(rest, &[], &mut v);
                    } else {
                        // Those before the first word are the block's too.
                        let words = nodes.first().map_or(b.range.start, |(o, _)| *o);
                        let lead = b.range.start..words.max(b.range.start);
                        if b.kind == BlockKind::Paragraph && !lead.is_empty() {
                            let spaces = self.source()[lead.clone()].to_string();
                            w.text(spaces, lead, true, &[], &mut v);
                        }
                        w.sequence(&nodes, &[], &mut v);
                    }
                    // Spaces typed at the end of the line belong to the block
                    // (see give_trailing_spaces) but to no node in it.
                    let shown = v.iter().map(Inline::end).max().unwrap_or(b.range.start);
                    // The last of them may be bold, so end before its `*`.
                    let words = self.source()[b.range.clone()].trim_end_matches([' ', '\t']);
                    let mut tail = shown.max(b.range.start + words.len())..b.range.end;
                    // With no words, the first of them belongs to the sign
                    // that makes a heading or an item.
                    if v.is_empty() && !tail.is_empty() && b.kind != BlockKind::Paragraph {
                        tail.start += 1;
                    }
                    if !tail.is_empty() && !after_break(&mut v, &tail, self.source()) {
                        w.text(
                            self.source()[tail.clone()].to_string(),
                            tail,
                            true,
                            &[],
                            &mut v,
                        );
                    }
                    v
                }
            };
            let mut inlines = inlines;
            if matches!(b.kind, BlockKind::TickItem(_)) {
                self.without_box(b, &mut inlines);
            }
            let numberless = self.takes_none(index, &unnumbered);
            if let Some((UNNUMBERED, label)) = &numberless {
                let words = |i: &Inline| i.end() <= label.start;
                // The space before it goes with it.
                if let Some(Inline::Text { text, range, .. }) =
                    inlines.iter_mut().rfind(|i| i.end() < label.end)
                    && range.end > label.start
                    && range.start < label.start
                {
                    *text = self.source()[range.start..label.start].to_string();
                    range.end = label.start;
                }
                inlines.retain(words);
            }
            let end = self.group_end(index);
            out.push(BlockView {
                index,
                kind: (&b.kind).into(),
                range: b.range.clone(),
                depth: b.depth,
                inlines,
                style: match end {
                    Some((group, _)) => Some(group.name.clone()),
                    None => self.paragraph_style(index),
                },
                prompt: self.is_prompt(index),
                prompt_level: self.prompt_level(index),
                unnumbered: numberless.is_some(),
                called_heading: self.source()[b.range.clone()].starts_with("#heading")
                    && self.called_heading(b.range.start).is_some(),
                slot: self.slot_marker(index),
                box_starts: end.map(|(_, first)| first),
            });
        }
        out
    }
}

/// Whether the space at `range` follows a line break. It is then part of the
/// break, so that the next line starts with its first word. The line end
/// that closes the file `source` stays out of it.
fn after_break(out: &mut [Inline], range: &Range<usize>, source: &str) -> bool {
    match out.last_mut() {
        Some(Inline::Linebreak { range: before }) if before.end == range.start => {
            let space = &source[range.clone()];
            let line = space
                .find(['\r', '\n'])
                .filter(|_| range.end == source.len());
            before.end = range.start + line.unwrap_or(space.len());
            true
        }
        _ => false,
    }
}

struct Walker<'a> {
    doc: &'a Document,
    chips: &'a [Range<usize>],
    emitted: Vec<Range<usize>>,
    /// How many brackets and calls there are around what is read.
    within: usize,
    /// The items around it, with whether each has a number.
    items: Vec<bool>,
}

impl Walker<'_> {
    fn src(&self, r: &Range<usize>) -> &str {
        &self.doc.source()[r.clone()]
    }

    fn chip(&self, range: Range<usize>) -> Inline {
        let s = self.src(&range).trim();
        let label: String = s
            .trim_start_matches('#')
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .collect();
        // Anything but a name, such as a list item, shows how it starts.
        let label = if !label.starts_with(char::is_alphabetic) {
            s.chars().take(24).collect()
        } else {
            label
        };
        Inline::Chip { label, range }
    }

    /// The chip covering `start..end`, if any, emitted once.
    fn chip_for(&mut self, start: usize, end: usize) -> Option<Option<Inline>> {
        let c = self
            .chips
            .iter()
            .find(|c| c.start <= start && end <= c.end)?
            .clone();
        if self.emitted.contains(&c) {
            return Some(None);
        }
        self.emitted.push(c.clone());
        Some(Some(self.chip(c)))
    }

    fn structural(&mut self, node: &SyntaxNode, offset: usize, end: usize, out: &mut Vec<Inline>) {
        let mut o = offset;
        for c in node.children() {
            if c.kind() == SyntaxKind::Markup {
                let mut kids = children_with_offsets(c, o);
                kids.retain(|(ko, k)| ko + k.len() <= end);
                self.sequence(&kids, &[], out);
            }
            o += c.len();
        }
    }

    fn sequence(&mut self, nodes: &[(usize, &SyntaxNode)], marks: &[Mark], out: &mut Vec<Inline>) {
        let mut i = 0;
        let mut number = None;
        let item = |n: Option<&(usize, &SyntaxNode)>| n.is_some_and(|n| is_list_item(n.1.kind()));
        while i < nodes.len() {
            let (o, n) = nodes[i];
            if self.within > 0 {
                let gap = matches!(n.kind(), SyntaxKind::Space | SyntaxKind::Parbreak);
                let locked = |c: &Range<usize>| c.start <= o && o + n.len() <= c.end;
                if is_list_item(n.kind()) && !self.chips.iter().any(locked) {
                    number = self.item(n, o, number, marks, out);
                    i += 1;
                    continue;
                }
                if gap && (item(nodes.get(i + 1)) || i > 0 && item(nodes.get(i - 1))) {
                    let last = i + 1 == nodes.len();
                    self.beside_item(o..o + n.len(), item(nodes.get(i + 1)), last, marks, out);
                    i += 1;
                    continue;
                }
                if !gap && n.kind() != SyntaxKind::LineComment {
                    number = None;
                }
            }
            // `#` and its expression (and a closing `;`) go together.
            if n.kind() == SyntaxKind::Hash && i + 1 < nodes.len() {
                let (eo, expr) = nodes[i + 1];
                let mut end = eo + expr.len();
                let mut step = 2;
                if let Some((so, semi)) = nodes.get(i + 2)
                    && semi.kind() == SyntaxKind::Semicolon
                {
                    end = so + semi.len();
                    step = 3;
                }
                match self.chip_for(o, end) {
                    Some(Some(chip)) => out.push(chip),
                    Some(None) => {}
                    None => self.expr(expr, eo, o..end, marks, out),
                }
                i += step;
                continue;
            }
            self.node(n, o, marks, out);
            i += 1;
        }
    }

    /// The item of a list `n` in brackets, whose number comes after `last`.
    /// Answers its own.
    fn item(
        &mut self,
        n: &SyntaxNode,
        o: usize,
        last: Option<usize>,
        marks: &[Mark],
        out: &mut Vec<Inline>,
    ) -> Option<usize> {
        let marker = n.children().next().map_or("", |m| m.leaf_text());
        let number = (n.kind() == SyntaxKind::EnumItem).then(|| {
            let written = marker.trim_end_matches('.').parse().ok();
            written.unwrap_or_else(|| last.map_or(1, |n| n + 1))
        });
        let range = inner_sign(self.doc.source(), o, marker.len());
        let sign = match self.src(&range).chars().rfind(|c| ticks::BOXES.contains(c)) {
            _ if n.kind() == SyntaxKind::Heading => ItemSign::Heading,
            _ if number.is_some() => ItemSign::Enum,
            Some(sign) if sign == ticks::BOXES[0] => ItemSign::Tick,
            Some(_) => ItemSign::Done,
            None => ItemSign::Bullet,
        };
        let words = range.end;
        out.push(Inline::Item {
            sign,
            number,
            depth: self.items.len(),
            level: match sign {
                ItemSign::Heading => marker.len(),
                _ => self.items.iter().filter(|numbered| **numbered).count(),
            },
            range,
            end: (o + n.len()).max(words),
        });
        self.items.push(number.is_some());
        let mut at = o;
        for c in n.children() {
            if c.kind() == SyntaxKind::Markup {
                let mut kids = children_with_offsets(c, at);
                // The box to tick is part of the sign.
                kids.retain(|(ko, k)| ko + k.len() > words);
                match kids.first() {
                    Some(&(ko, k)) if ko < words && k.kind() == SyntaxKind::Text => {
                        let text = k.leaf_text()[words - ko..].to_string();
                        self.text(text, words..ko + k.len(), true, marks, out);
                        self.sequence(&kids[1..], marks, out);
                    }
                    _ => self.sequence(&kids, marks, out),
                }
            }
            at += c.len();
        }
        self.items.pop();
        number
    }

    /// The gap at `range` before an item, or after one. A line end there is
    /// no words, but an empty line that somebody left to write on is a place
    /// of its own, as is what follows a list.
    fn beside_item(
        &mut self,
        range: Range<usize>,
        before: bool,
        last: bool,
        marks: &[Mark],
        out: &mut Vec<Inline>,
    ) {
        let signed = out.last().map_or(0, |i| match i {
            Inline::Item { range, .. } => range.end,
            _ => 0,
        });
        let start = range.start.max(signed.min(range.end));
        let gap = &self.doc.source()[start..range.end];
        let typed = gap.find(['\n', '\r']).unwrap_or(gap.len());
        let lines = gap.matches('\n').count();
        // Spaces at the end of the line, which the next word goes after.
        if typed > 0 && !out.is_empty() && (!before || lines > 0) {
            for i in out.iter_mut() {
                if let Inline::Item { end, .. } = i
                    && *end == start
                {
                    *end = start + typed;
                }
            }
            let words = gap[..typed].replace('\t', " ");
            self.text(words, start..start + typed, true, marks, out);
        }
        let place = match (before, last) {
            (true, _) => lines > 2 || lines > 1 && out.is_empty(),
            (false, true) => lines > 1,
            (false, false) => true,
        };
        if place {
            let rest = start + typed..range.end;
            self.text("\n\n".to_string(), rest, false, marks, out);
        }
    }

    fn expr(
        &mut self,
        expr: &SyntaxNode,
        offset: usize,
        whole: Range<usize>,
        marks: &[Mark],
        out: &mut Vec<Inline>,
    ) {
        if let Some(described) = crate::described_math(expr, offset) {
            let source = self.src(&described.math).to_string();
            let block = source.starts_with("$ ") || source.starts_with("$\n");
            return out.push(Inline::Math {
                source,
                block,
                range: whole,
                alt: described.alt,
            });
        }
        match expr.kind() {
            // What `h(1fr)` does, with dots. The one it repeats is no word.
            SyntaxKind::FuncCall if crate::is_dots(&expr.full_text()) => {
                let value = |name: Option<&str>, source: &str| Arg::Value {
                    name: name.map(str::to_owned),
                    source: source.to_owned(),
                    range: whole.clone(),
                };
                out.push(Inline::Call {
                    name: "h".to_owned(),
                    args: vec![value(None, "1fr"), value(Some("dots"), "true")],
                    range: whole.clone(),
                    marks: marks.to_vec(),
                });
            }
            SyntaxKind::FuncCall => {
                let mut kids = expr.children();
                let callee = kids.next().expect("a call has a callee");
                let name = callee_text(callee);
                let mut args = Vec::new();
                let mut o = offset + callee.len();
                for a in kids {
                    let mut ao = o;
                    for arg in a.children() {
                        self.arg(arg, ao, None, &mut args);
                        ao += arg.len();
                    }
                    o += a.len();
                }
                out.push(Inline::Call {
                    name,
                    args,
                    range: whole,
                    marks: marks.to_vec(),
                });
            }
            // A symbol or declared value shows as its name.
            _ => out.push(Inline::Call {
                name: callee_text(expr),
                args: Vec::new(),
                range: whole,
                marks: marks.to_vec(),
            }),
        }
    }

    fn arg(&mut self, node: &SyntaxNode, offset: usize, name: Option<String>, out: &mut Vec<Arg>) {
        let range = offset..offset + node.len();
        match node.kind() {
            SyntaxKind::LeftParen
            | SyntaxKind::RightParen
            | SyntaxKind::Comma
            | SyntaxKind::Space
            | SyntaxKind::Colon => {}
            SyntaxKind::Named => {
                let mut o = offset;
                let mut key = None;
                for (i, c) in node.children().enumerate() {
                    if i == 0 {
                        key = Some(c.text_or_full());
                    } else if !matches!(c.kind(), SyntaxKind::Colon | SyntaxKind::Space) {
                        self.arg(c, o, key.clone(), out);
                    }
                    o += c.len();
                }
            }
            _ if self.chips.contains(&range) => out.push(Arg::Chip { name, range }),
            SyntaxKind::ContentBlock => {
                let mut inlines = Vec::new();
                let mut o = offset;
                for c in node.children() {
                    if c.kind() == SyntaxKind::Markup {
                        let kids = children_with_offsets(c, o);
                        let around = std::mem::take(&mut self.items);
                        self.within += 1;
                        self.sequence(&kids, &[], &mut inlines);
                        self.within -= 1;
                        self.items = around;
                    }
                    o += c.len();
                }
                out.push(Arg::Content {
                    name,
                    inlines,
                    range,
                });
            }
            // An equation with words of its own, written straight in.
            SyntaxKind::FuncCall if crate::described_math(node, offset).is_some() => {
                let mut inlines = Vec::new();
                self.expr(node, offset, range.clone(), &[], &mut inlines);
                out.push(Arg::Content {
                    name,
                    inlines,
                    range,
                });
            }
            SyntaxKind::FuncCall => {
                let mut kids = node.children();
                let callee = kids.next().expect("a call has a callee");
                let mut args = Vec::new();
                let mut o = offset + callee.len();
                for a in kids {
                    let mut ao = o;
                    for arg in a.children() {
                        self.arg(arg, ao, None, &mut args);
                        ao += arg.len();
                    }
                    o += a.len();
                }
                out.push(Arg::Call {
                    name,
                    callee: callee_text(callee),
                    args,
                    range,
                });
            }
            SyntaxKind::Equation | SyntaxKind::Raw => {
                let mut inlines = Vec::new();
                self.sequence(&[(offset, node)], &[], &mut inlines);
                out.push(Arg::Content {
                    name,
                    inlines,
                    range,
                });
            }
            _ => out.push(Arg::Value {
                name,
                source: self.src(&range).to_string(),
                range,
            }),
        }
    }

    fn node(&mut self, n: &SyntaxNode, o: usize, marks: &[Mark], out: &mut Vec<Inline>) {
        let range = o..o + n.len();
        if let Some(chip) = self.chip_for(range.start, range.end) {
            out.extend(chip);
            return;
        }
        match n.kind() {
            SyntaxKind::Text => self.text(n.leaf_text().to_string(), range, true, marks, out),
            SyntaxKind::Space => {
                // Spaces on one line keep their source text so offsets map
                // exactly; a line break inside a paragraph shows as a space.
                if after_break(out, &range, self.doc.source()) {
                    return;
                }
                let t = n.leaf_text();
                let exact = !t.contains(['\n', '\r']);
                let shown = match exact {
                    // One that is no more than a space in Typst.
                    true => t.replace("\t", " ").into(),
                    false => " ".to_string(),
                };
                self.text(shown, range, exact, marks, out)
            }
            SyntaxKind::Escape | SyntaxKind::Shorthand | SyntaxKind::SmartQuote => {
                let mut s = String::new();
                crate::collect_plain(n, o, &range, true, &mut s);
                let shown = match (n.kind(), s.as_str()) {
                    (SyntaxKind::Shorthand, "--") => "–".to_string(),
                    (SyntaxKind::Shorthand, "---") => "—".to_string(),
                    (SyntaxKind::Shorthand, "...") => "…".to_string(),
                    (SyntaxKind::Shorthand, "~") => "\u{a0}".to_string(),
                    _ => s,
                };
                let exact = n.kind() == SyntaxKind::SmartQuote;
                self.text(shown, range, exact, marks, out)
            }
            SyntaxKind::Linebreak => out.push(Inline::Linebreak { range }),
            SyntaxKind::Strong | SyntaxKind::Emph => {
                let mut m = marks.to_vec();
                m.push(if n.kind() == SyntaxKind::Strong {
                    Mark::Strong
                } else {
                    Mark::Emph
                });
                let mut co = o;
                for c in n.children() {
                    if c.kind() == SyntaxKind::Markup {
                        let kids = children_with_offsets(c, co);
                        self.sequence(&kids, &m, out);
                    }
                    co += c.len();
                }
            }
            SyntaxKind::Equation => {
                let source = self.src(&range).to_string();
                let block = source.starts_with("$ ") || source.starts_with("$\n");
                out.push(Inline::Math {
                    source,
                    block,
                    range,
                    alt: None,
                })
            }
            SyntaxKind::Raw => {
                let text: String = n
                    .children()
                    .filter(|c| c.kind() == SyntaxKind::Text)
                    .map(|c| c.leaf_text().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                let lang = n
                    .children()
                    .find(|c| c.kind() == SyntaxKind::RawLang)
                    .map(|c| c.leaf_text().to_string());
                let whole = self.src(&range);
                let block = crate::code::has_own_lines(whole);
                out.push(Inline::Raw {
                    text,
                    lang,
                    block,
                    range,
                })
            }
            SyntaxKind::Ref => {
                let target = self
                    .src(&range)
                    .trim_start_matches('@')
                    .split('[')
                    .next()
                    .unwrap_or("")
                    .to_string();
                let mut inlines = Vec::new();
                let mut at = o;
                let mut own = false;
                for c in n.children() {
                    if c.kind() == SyntaxKind::ContentBlock {
                        own = true;
                        self.structural(c, at, range.end, &mut inlines);
                    }
                    at += c.len();
                }
                let mut read = Vec::new();
                cells(&inlines, &mut read);
                let words: String = read.iter().map(|c| c.ch).collect();
                out.push(Inline::Ref {
                    target,
                    words: own.then_some(words),
                    range,
                })
            }
            SyntaxKind::Label => {
                let name = n
                    .leaf_text()
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .to_string();
                out.push(Inline::Label { name, range })
            }
            SyntaxKind::Link => out.push(Inline::Link {
                url: n.leaf_text().to_string(),
                range,
            }),
            SyntaxKind::LineComment | SyntaxKind::BlockComment => {
                out.push(Inline::Comment { range })
            }
            // Paragraph breaks inside content blocks.
            SyntaxKind::Parbreak => self.text("\n\n".to_string(), range, false, marks, out),
            _ => out.push(self.chip(range)),
        }
    }

    /// Push a text run, joining it to the previous run when both are exact
    /// and carry the same marks.
    fn text(
        &mut self,
        text: String,
        range: Range<usize>,
        exact: bool,
        marks: &[Mark],
        out: &mut Vec<Inline>,
    ) {
        if exact
            && let Some(Inline::Text {
                text: t,
                range: r,
                exact: true,
                marks: m,
            }) = out.last_mut()
            && r.end == range.start
            && m == marks
        {
            t.push_str(&text);
            r.end = range.end;
            return;
        }
        out.push(Inline::Text {
            text,
            range,
            exact,
            marks: marks.to_vec(),
        });
    }
}

fn children_with_offsets(node: &SyntaxNode, offset: usize) -> Vec<(usize, &SyntaxNode)> {
    let mut o = offset;
    node.children()
        .map(|c| {
            let r = (o, c);
            o += c.len();
            r
        })
        .collect()
}

fn callee_text(node: &SyntaxNode) -> String {
    node.text_or_full()
}

trait TextOrFull {
    fn text_or_full(&self) -> String;
}

impl TextOrFull for SyntaxNode {
    fn text_or_full(&self) -> String {
        if self.children().len() == 0 {
            self.leaf_text().to_string()
        } else {
            self.full_text().to_string()
        }
    }
}
