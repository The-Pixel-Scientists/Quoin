//! Labels and what they name: the list a cross-reference picker offers, and
//! the edit that gives a heading, figure or equation a name.

use std::ops::Range;

use serde::Serialize;
use typst_syntax::{LinkedNode, SyntaxKind};

use crate::{BlockKind, Document, EditError, Patch};

/// A label and the thing it names, for a reference picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    /// The label's name, without the angle brackets.
    pub name: String,
    /// What it names: `heading`, `figure`, `table`, `equation` or `other`.
    pub kind: &'static str,
    /// Words to show for it: a heading's text or a figure's caption, short.
    pub text: String,
    /// The label itself, `<name>` included.
    pub range: Range<usize>,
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

/// The callee name of a call, such as `figure` for `figure(...)`.
fn callee(call: &LinkedNode) -> Option<String> {
    let first = call.children().next()?;
    (first.kind() == SyntaxKind::Ident).then(|| first.get().leaf_text().to_string())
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

impl Document {
    /// Every label with what it names, in source order, for a
    /// cross-reference picker.
    pub fn targets(&self) -> Vec<Target> {
        let mut out = Vec::new();
        let root = LinkedNode::new(self.src.root());
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if node.kind() == SyntaxKind::Label {
                out.push(self.target(&node));
            }
            let mut kids: Vec<_> = node.children().collect();
            kids.reverse();
            stack.extend(kids);
        }
        out
    }

    fn target(&self, label: &LinkedNode) -> Target {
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
        let (kind, text) = if let Some(h) = heading {
            let start = h
                .children()
                .find(|c| c.kind() == SyntaxKind::Markup)
                .map_or(h.range().start, |m| m.range().start);
            ("heading", self.plain_text(start..range.start))
        } else {
            match named_by(label) {
                Some(p) if p.kind() == SyntaxKind::Heading => {
                    let body = p
                        .children()
                        .find(|c| c.kind() == SyntaxKind::Markup)
                        .map_or(p.range(), |m| m.range());
                    ("heading", self.plain_text(body))
                }
                Some(p) if p.kind() == SyntaxKind::FuncCall => match callee(&p).as_deref() {
                    Some("figure") => {
                        let (caption, table) = figure_parts(&p, self.src.text());
                        let text = caption.map(|r| self.plain_text(r)).unwrap_or_default();
                        (if table { "table" } else { "figure" }, text)
                    }
                    Some("table") => ("table", String::new()),
                    _ => ("other", String::new()),
                },
                Some(p) if p.kind() == SyntaxKind::Equation => {
                    ("equation", self.src.text()[p.range()].to_string())
                }
                _ => ("other", String::new()),
            }
        };
        Target {
            name,
            kind,
            text: short(&text),
            range,
        }
    }

    /// Patch to name block `block` `name`, so that `@name` refers to it.
    /// Only a heading, or a block that is one figure, table or display
    /// equation, can take a name, and only one it does not have yet.
    pub fn add_label(&self, block: usize, name: &str) -> Result<Patch, EditError> {
        if !label_name_ok(name) {
            return Err(EditError::BadName);
        }
        if self.labels().iter().any(|l| l == name) {
            return Err(EditError::NameTaken);
        }
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        let text = self.src.text();
        let end = b.range.start + text[b.range.clone()].trim_end().len();
        // A label straight after the block, on its line, names it already.
        if text[end..].trim_start_matches([' ', '\t']).starts_with('<') {
            return Err(EditError::NameTaken);
        }
        // The top-level piece the block ends with.
        let root = LinkedNode::new(self.src.root());
        let node = root
            .children()
            .find(|n| n.range().start < end && end <= n.range().end)
            .ok_or(EditError::OutOfBounds)?;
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
                        SyntaxKind::FuncCall => {
                            callee(&node).is_some_and(|c| c == "figure" || c == "table")
                        }
                        _ => false,
                    }
            }
            _ => false,
        };
        if !fits {
            return Err(EditError::WrongKind);
        }
        Ok(Patch {
            range: end..end,
            text: format!(" <{name}>"),
        })
    }
}
