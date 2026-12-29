// SPDX-License-Identifier: AGPL-3.0-or-later

//! Footnotes that are marked in more than one place: one mark has the words
//! and a name, `#footnote[The words.]<note>`, and the others say the name,
//! `#footnote(<note>)`. Without the first of them the pages stop.

use typst_syntax::ast::{self, Arg, Expr};
use typst_syntax::{LinkedNode, SyntaxKind};

use crate::labels::callee;
use crate::{Document, Patch};

/// A footnote with a name that other marks say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteAgain {
    name: String,
    /// The call that has its words, without the `#`.
    written: String,
}

/// What the document has of footnotes with names.
#[derive(Default)]
struct Found<'a> {
    /// The name of each that has words, and its call.
    named: Vec<(String, LinkedNode<'a>)>,
    /// The name that each other mark says, and its call.
    again: Vec<(String, LinkedNode<'a>)>,
    /// Names on anything else.
    strays: Vec<(String, LinkedNode<'a>)>,
}

fn name_of(label: &LinkedNode) -> String {
    let text = label.get().leaf_text();
    let text = text.trim_start_matches('<').trim_end_matches('>');
    text.to_string()
}

/// The name that `call` says, where it has no words of its own.
fn said(call: &LinkedNode) -> Option<String> {
    let call = call.get().cast::<ast::FuncCall>()?;
    let mut args = call.args().items();
    match (args.next()?, args.next()) {
        (Arg::Pos(Expr::Label(label)), None) => Some(label.get().to_string()),
        _ => None,
    }
}

impl Document {
    fn named_notes(&self) -> Found<'_> {
        let mut found = Found::default();
        let mut stack = vec![LinkedNode::new(self.src.root())];
        while let Some(node) = stack.pop() {
            let in_text = node.parent_kind() == Some(SyntaxKind::Markup);
            if in_text && node.kind() == SyntaxKind::Label {
                let is_note = |n: &LinkedNode| callee(n).as_deref() == Some("footnote");
                match node.prev_sibling() {
                    Some(call) if is_note(&call) && said(&call).is_none() => {
                        found.named.push((name_of(&node), call));
                    }
                    _ => found.strays.push((name_of(&node), node.clone())),
                }
            } else if in_text
                && callee(&node).as_deref() == Some("footnote")
                && let Some(name) = said(&node)
            {
                found.again.push((name, node.clone()));
            }
            stack.extend(node.children().rev());
        }
        found
    }

    /// The footnotes that more than one place marks. Asked before a change,
    /// for [`Document::keep_notes`] after it.
    pub fn notes_again(&self) -> Vec<NoteAgain> {
        if !self.source().contains("footnote(<") {
            return Vec::new();
        }
        let found = self.named_notes();
        let used = |name: &String| found.again.iter().any(|(n, _)| n == name);
        (found.named.iter())
            .filter(|(name, _)| used(name))
            .map(|(name, call)| NoteAgain {
                name: name.clone(),
                written: self.source()[call.range()].to_string(),
            })
            .collect()
    }

    /// Patches, the last first, that give the words of each footnote whose
    /// first mark is gone to the next place that marks it.
    pub fn keep_notes(&self, before: &[NoteAgain]) -> Vec<Patch> {
        if before.is_empty() {
            return Vec::new();
        }
        let found = self.named_notes();
        let s = self.source();
        let mut out = Vec::new();
        for note in before {
            if found.named.iter().any(|(name, _)| *name == note.name) {
                continue;
            }
            // Its name stays behind when only the mark is deleted.
            let strays = found.strays.iter().filter(|(name, _)| *name == note.name);
            out.extend(strays.map(|(_, label)| Patch {
                range: label.range(),
                text: String::new(),
            }));
            if let Some((_, call)) = found.again.iter().find(|(name, _)| *name == note.name) {
                let mut range = call.range();
                // A name ends the call, so the sign for that would show.
                range.end += usize::from(s[range.end..].starts_with(';'));
                out.push(Patch {
                    range,
                    text: format!("{}<{}>", note.written, note.name),
                });
            }
        }
        out.sort_by_key(|p| std::cmp::Reverse(p.range.start));
        out
    }
}
