//! Labels and what they name: the list a cross-reference picker offers, and
//! the edit that gives a heading, figure or equation a name.

use std::ops::Range;

use serde::Serialize;
use typst_syntax::{LinkedNode, SyntaxKind};

use crate::items::ItemNumber;
use crate::pictures::labelled;
use crate::{Block, BlockKind, Document, EditError, Patch, UNNUMBERED};

/// A label and the thing it names, for a reference picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    /// The label's name, without the angle brackets.
    pub name: String,
    /// What it names: `heading`, `figure`, `table`, `equation`, `item` or
    /// `other`.
    pub kind: &'static str,
    /// Words to show for it: a heading's text or a figure's caption, short.
    pub text: String,
    /// The label itself, `<name>` included.
    pub range: Range<usize>,
    /// Its place in the list of its kind in [`Counted`], which the numbers
    /// go by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nth: Option<usize>,
    /// The number of an item in a list, such as `2(a)`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// How many headings of [`Counted`] are before an item, where the number
    /// of the last of them goes before its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub under: Option<usize>,
}

/// Something a cross-reference could point at once it has a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Nameless {
    /// The block it is, for [`Document::add_label`].
    pub block: usize,
    /// `heading`, `figure`, `table`, `equation` or `item`.
    pub kind: &'static str,
    /// As for [`Target`].
    pub text: String,
    /// Where it starts.
    pub start: usize,
    /// As for [`Target`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nth: Option<usize>,
    /// Which one of the block it is, by where it starts, for a figure that
    /// is beside others or an equation with words around it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    /// As for [`Target`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// As for [`Target`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub under: Option<usize>,
}

/// Where the things that can have a number begin, in source order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Counted {
    pub headings: Vec<usize>,
    /// The calls of figures, without a `#`.
    pub figures: Vec<usize>,
    /// Those on lines of their own. One in a call that says what it is, such
    /// as its words, begins where the call does.
    pub equations: Vec<usize>,
}

impl Counted {
    /// Which of its kind the thing at `start` is.
    fn nth(&self, kind: &str, start: usize) -> Option<usize> {
        let all = match kind {
            "heading" => &self.headings,
            "figure" | "table" => &self.figures,
            "equation" => &self.equations,
            _ => return None,
        };
        all.binary_search(&start).ok()
    }
}

/// Whether `name` can be a label that `@name` refers to.
pub(crate) fn label_name_ok(name: &str) -> bool {
    let ok = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.');
    !name.is_empty()
        && name.chars().all(ok)
        && !name.ends_with(['.', ':'])
        && !name.starts_with(|c: char| c.is_ascii_digit())
}

/// The most characters of a target's text to show.
const SHORT: usize = 60;

fn short(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= SHORT {
        return s;
    }
    let mut out: String = s.chars().take(SHORT - 1).collect();
    out.push('…');
    out
}

/// The sibling before `node`, skipping spaces.
fn named_by<'a>(node: &LinkedNode<'a>) -> Option<LinkedNode<'a>> {
    let mut prev = node.prev_sibling();
    while let Some(p) = prev {
        if !matches!(p.kind(), SyntaxKind::Space) {
            return Some(p);
        }
        prev = p.prev_sibling();
    }
    None
}

/// The callee name of a call, such as `figure` for `figure(...)`, or
/// `math.equation` as Quoin writes one with words for a screen reader.
fn callee(call: &LinkedNode) -> Option<String> {
    let first = call.children().next()?;
    match first.kind() {
        SyntaxKind::Ident => Some(first.get().leaf_text().to_string()),
        SyntaxKind::FieldAccess => Some(first.get().full_text().to_string()),
        _ => None,
    }
}

/// The maths a call of `math.equation` sets on a line of its own.
fn display_maths<'a>(call: &LinkedNode<'a>) -> Option<LinkedNode<'a>> {
    let args = call.children().find(|c| c.kind() == SyntaxKind::Args)?;
    let block = args.children().any(|a| {
        a.kind() == SyntaxKind::Named
            && a.children()
                .next()
                .is_some_and(|n| n.leaf_text() == "block")
            && a.children()
                .next_back()
                .is_some_and(|v| v.leaf_text() == "true")
    });
    let maths = args.children().find(|a| a.kind() == SyntaxKind::Equation)?;
    block.then_some(maths)
}

/// The `caption:` argument of a figure call, and whether its body is a table.
fn figure_parts(call: &LinkedNode, source: &str) -> (Option<Range<usize>>, bool) {
    let Some(args) = call.children().find(|c| c.kind() == SyntaxKind::Args) else {
        return (None, false);
    };
    let mut caption = None;
    let mut table = false;
    let mut first = true;
    for a in args.children() {
        match a.kind() {
            SyntaxKind::Named => {
                let name = a.children().next().map(|n| n.get().leaf_text().to_string());
                if name.as_deref() == Some("caption")
                    && let Some(v) = a.children().next_back()
                {
                    caption = Some(v.range());
                }
            }
            SyntaxKind::FuncCall if first => {
                table = callee(&a).is_some_and(|c| c == "table" || c == "data-table");
                first = false;
            }
            SyntaxKind::ContentBlock if first => {
                // `figure[#table(...)]` reads the same way.
                table = source[a.range()]
                    .trim_start_matches(['[', ' ', '\n'])
                    .starts_with("#table(");
                first = false;
            }
            SyntaxKind::LeftParen
            | SyntaxKind::RightParen
            | SyntaxKind::Comma
            | SyntaxKind::Space => {}
            _ => first = false,
        }
    }
    (caption, table)
}

/// Whether `node` is a label that names what it follows. One handed to a
/// call, as in `#ref(<method>)`, points at a name and gives none.
fn names(node: &LinkedNode) -> bool {
    node.kind() == SyntaxKind::Label
        && node
            .parent_kind()
            .is_some_and(|p| matches!(p, SyntaxKind::Markup | SyntaxKind::Code))
}

impl Document {
    /// Every label with what it names, in source order, for a
    /// cross-reference picker.
    pub fn targets(&self) -> Vec<Target> {
        self.targets_by(&self.counted())
    }

    /// [`Document::targets`] for what has been counted already.
    pub fn targets_by(&self, counted: &Counted) -> Vec<Target> {
        let mut out = Vec::new();
        let items = self.item_numbers(counted);
        let root = LinkedNode::new(self.src.root());
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if names(&node) && node.get().leaf_text() != "<unnumbered>" {
                out.push(self.target(&node, counted, &items));
            }
            let mut kids: Vec<_> = node.children().collect();
            kids.reverse();
            stack.extend(kids);
        }
        out
    }

    /// Every heading, figure and display equation. How far along one is stays the same while
    /// words are written before it, unlike where it is.
    pub fn counted(&self) -> Counted {
        let mut out = Counted::default();
        let mut stack = vec![LinkedNode::new(self.src.root())];
        while let Some(node) = stack.pop() {
            match node.kind() {
                SyntaxKind::Heading => out.headings.push(node.range().start),
                SyntaxKind::FuncCall if callee(&node).as_deref() == Some("figure") => {
                    out.figures.push(node.range().start);
                }
                SyntaxKind::FuncCall if display_maths(&node).is_some() => {
                    out.equations.push(node.range().start);
                    continue;
                }
                SyntaxKind::Equation if crate::stands_alone(&node.get().full_text()) => {
                    out.equations.push(node.range().start);
                }
                _ => {}
            }
            stack.extend(node.children().rev());
        }
        out
    }

    fn target(&self, label: &LinkedNode, counted: &Counted, items: &[ItemNumber]) -> Target {
        let name = label
            .get()
            .leaf_text()
            .trim_start_matches('<')
            .trim_end_matches('>')
            .to_string();
        let range = label.range();
        // A label may sit inside a heading's markup as well as after it.
        let heading = label
            .parent()
            .and_then(|m| m.parent())
            .filter(|h| h.kind() == SyntaxKind::Heading);
        if let Some(item) = self.item_named(label)
            && let Some(block) = (self.blocks.iter()).rposition(|b| b.range.start <= range.start)
        {
            let number = items.iter().find(|n| n.block == block);
            let words = self.item_words(&self.blocks[block]);
            debug_assert!(item.range().contains(&range.start));
            return Target {
                name,
                kind: "item",
                text: short(&words),
                range,
                nth: None,
                number: number.map(|n| n.text.clone()),
                under: number.and_then(|n| n.under),
            };
        }
        let named = heading.cloned().or_else(|| named_by(label));
        let (kind, text) = if let Some(h) = heading {
            let start = h
                .children()
                .find(|c| c.kind() == SyntaxKind::Markup)
                .map_or(h.range().start, |m| m.range().start);
            ("heading", self.plain_text(start..range.start))
        } else {
            (named.as_ref()).map_or(("other", String::new()), |p| self.said_of(p))
        };
        Target {
            name,
            kind,
            text: short(&text),
            range,
            nth: named.and_then(|n| counted.nth(kind, n.range().start)),
            number: None,
            under: None,
        }
    }

    /// What `node` is to a reference, and words to show for it.
    fn said_of(&self, node: &LinkedNode) -> (&'static str, String) {
        let source = self.src.text();
        match node.kind() {
            SyntaxKind::Heading => ("heading", self.heading_words(node)),
            SyntaxKind::Equation => ("equation", source[node.range()].to_string()),
            SyntaxKind::FuncCall => match callee(node).as_deref() {
                Some("figure") => {
                    let (caption, table) = figure_parts(node, source);
                    let text = caption.map(|r| self.plain_text(r)).unwrap_or_default();
                    (if table { "table" } else { "figure" }, text)
                }
                Some("table") => ("table", String::new()),
                Some("math.equation") => match display_maths(node) {
                    Some(maths) => ("equation", source[maths.range()].to_string()),
                    None => ("other", String::new()),
                },
                _ => ("other", String::new()),
            },
            _ => ("other", String::new()),
        }
    }

    pub(crate) fn heading_words(&self, node: &LinkedNode) -> String {
        let markup = |c: &LinkedNode| c.kind() == SyntaxKind::Markup;
        let body = node.children().find(markup);
        self.plain_text(body.map_or(node.range(), |m| m.range()))
    }

    /// Every heading with words, figure, display equation and numbered item
    /// that has no name yet, in source order. A table outside a figure has no number
    /// for a reference to show, so it is left out.
    pub fn nameless(&self) -> Vec<Nameless> {
        let counted = self.counted();
        let rules = self.unnumbered();
        let unnumbered = |b| {
            self.takes_none(b, &rules)
                .is_some_and(|(n, _)| n == UNNUMBERED)
        };
        let mut out = Vec::new();
        let root = LinkedNode::new(self.src.root());
        let mut blocks = self.blocks.iter().enumerate().peekable();
        for node in root.children() {
            let bare_table =
                || node.kind() == SyntaxKind::FuncCall && callee(&node).as_deref() == Some("table");
            let row = match node.kind() {
                SyntaxKind::FuncCall => self.figures_beside(&node),
                _ => Vec::new(),
            };
            if !row.is_empty() {
                let b = node.range().start;
                let Some(block) = self.blocks.iter().position(|x| x.range.contains(&b)) else {
                    continue;
                };
                for figure in row.iter().filter(|f| !labelled(f)) {
                    let (kind, text) = self.said_of(figure);
                    let start = figure.range().start;
                    out.push(Nameless {
                        block,
                        kind,
                        text: short(&text),
                        start,
                        nth: counted.nth(kind, start),
                        at: Some(start),
                        number: None,
                        under: None,
                    });
                }
                continue;
            }
            if !matches!(
                node.kind(),
                SyntaxKind::Heading | SyntaxKind::FuncCall | SyntaxKind::Equation
            ) || bare_table()
            {
                continue;
            }
            while blocks
                .next_if(|(_, b)| b.range.end <= node.range().start)
                .is_some()
            {}
            let Some(&(block, b)) = blocks.peek() else {
                break;
            };
            let start = node.range().start;
            let alone = self.name_place(b, &node).is_ok() || unnumbered(block);
            // An equation on a line of its own often has words after it.
            if !alone && !(self.is_display(&node) && !labelled(&node)) {
                continue;
            }
            let (kind, text) = self.said_of(&node);
            if kind == "other" || (kind == "heading" && text.trim().is_empty()) {
                continue;
            }
            out.push(Nameless {
                block,
                kind,
                text: short(&text),
                start: if alone { b.range.start } else { start },
                nth: counted.nth(kind, start),
                at: (!alone).then_some(start),
                number: None,
                under: None,
            });
        }
        for item in self.item_numbers(&counted) {
            let b = &self.blocks[item.block];
            let text = self.item_words(b);
            if text.trim().is_empty() || !self.item_nameless(b) {
                continue;
            }
            out.push(Nameless {
                block: item.block,
                kind: "item",
                text: short(&text),
                start: b.range.start,
                nth: None,
                at: None,
                number: Some(item.text),
                under: item.under,
            });
        }
        out.sort_by_key(|n| n.start);
        out
    }

    /// Whether `node` is an equation that Typst gives a line of its own.
    fn is_display(&self, node: &LinkedNode) -> bool {
        match node.kind() {
            SyntaxKind::Equation => crate::stands_alone(&self.src.text()[node.range()]),
            SyntaxKind::FuncCall => {
                callee(node).as_deref() == Some("math.equation") && display_maths(node).is_some()
            }
            _ => false,
        }
    }

    /// Where the name of block `b`, which ends with `node`, goes.
    fn name_place(&self, b: &Block, node: &LinkedNode) -> Result<usize, EditError> {
        let text = self.src.text();
        let end = b.range.start + text[b.range.clone()].trim_end().len();
        // A label straight after the block, on its line, names it already.
        if text[end..].trim_start_matches([' ', '\t']).starts_with('<') {
            return Err(EditError::NameTaken);
        }
        if node.range().start >= end || node.range().end < end {
            // It ends with something else, which may be its name.
            let named = node.parent().is_some_and(|p| {
                p.children()
                    .any(|n| n.kind() == SyntaxKind::Label && n.range().end == end)
            });
            return Err(if named {
                EditError::NameTaken
            } else {
                EditError::WrongKind
            });
        }
        let fits = match (&b.kind, node.kind()) {
            (BlockKind::Heading(_), SyntaxKind::Heading) => {
                let named = node
                    .children()
                    .find(|c| c.kind() == SyntaxKind::Markup)
                    .and_then(|m| m.children().rfind(|c| c.kind() != SyntaxKind::Space))
                    .is_some_and(|c| c.kind() == SyntaxKind::Label);
                if named {
                    return Err(EditError::NameTaken);
                }
                true
            }
            (BlockKind::Heading(_) | BlockKind::Paragraph, SyntaxKind::Label) => {
                return Err(EditError::NameTaken);
            }
            (BlockKind::Paragraph, kind) => {
                // Alone in the block, with at most the `#` before it.
                let alone = text[b.range.start..node.range().start]
                    .trim()
                    .trim_end_matches('#')
                    .is_empty();
                alone
                    && match kind {
                        SyntaxKind::Equation => text[node.range()].starts_with("$ "),
                        SyntaxKind::FuncCall => match callee(node).as_deref() {
                            Some("figure" | "table") => true,
                            Some("math.equation") => display_maths(node).is_some(),
                            _ => false,
                        },
                        _ => false,
                    }
            }
            _ => false,
        };
        if fits {
            Ok(end)
        } else {
            Err(EditError::WrongKind)
        }
    }

    /// Patch to name block `block` `name`, so that `@name` refers to it.
    /// Only a heading, a numbered item, or a block that is one figure, table
    /// or display equation, can take a name, and only one it does not have yet. One of
    /// the figures side by side in a block, or an equation with words around
    /// it, is the one that starts at `at`.
    pub fn add_label(
        &self,
        block: usize,
        at: Option<usize>,
        name: &str,
    ) -> Result<Patch, EditError> {
        if !label_name_ok(name) {
            return Err(EditError::BadName);
        }
        if self.labels().iter().any(|l| l == name) {
            return Err(EditError::NameTaken);
        }
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if let Some(at) = at {
            let root = LinkedNode::new(self.src.root());
            let named = root
                .children()
                .filter(|n| b.range.contains(&n.range().start))
                .flat_map(|n| match self.is_display(&n) {
                    true => vec![n],
                    false => self.figures_beside(&n),
                })
                .find(|f| f.range().start == at)
                .ok_or(EditError::WrongKind)?;
            if labelled(&named) {
                return Err(EditError::NameTaken);
            }
            let end = named.range().end;
            return Ok(Patch {
                range: end..end,
                text: format!(" <{name}>"),
            });
        }
        if b.kind == BlockKind::EnumItem {
            return self.name_item(b, name);
        }
        if let Some(patch) = self.name_unnumbered(block, name) {
            return Ok(patch);
        }
        let end = b.range.start + self.src.text()[b.range.clone()].trim_end().len();
        // The top-level piece the block ends with.
        let root = LinkedNode::new(self.src.root());
        let node = root
            .children()
            .find(|n| n.range().start < end && end <= n.range().end)
            .ok_or(EditError::OutOfBounds)?;
        let end = self.name_place(b, &node)?;
        Ok(Patch {
            range: end..end,
            text: format!(" <{name}>"),
        })
    }
}
