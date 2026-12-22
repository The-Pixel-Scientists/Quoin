// SPDX-License-Identifier: AGPL-3.0-or-later
//! Naming a bibliography file in the document (#21), so that a citation
//! from a reference manager finds its entry.

use typst_syntax::ast::{self, Expr};
use typst_syntax::{LinkedNode, SyntaxKind};

use crate::{Document, Patch, string_literal};

impl Document {
    /// Patch to have the document's bibliography read `file`, a path from
    /// the document's folder. It adds the file to the `#bibliography(...)`
    /// call that is there, or a call at the end when there is none.
    /// Nothing when the call already reads it, or takes its files from
    /// code this cannot follow. Apply it with [`Document::apply_locked`]:
    /// it may change locked source.
    pub fn list_bibliography(&self, file: &str) -> Option<Patch> {
        let path = string_literal(&format!("/{}", file.trim_start_matches('/')));
        let text = self.source();
        let Some(call) = find(&LinkedNode::new(self.src.root())) else {
            let gap = if text.is_empty() || text.ends_with("\n\n") {
                ""
            } else if text.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            return Some(Patch {
                range: text.len()..text.len(),
                text: format!("{gap}#bibliography({path})\n"),
            });
        };
        let args = call.children().find(|c| c.kind() == SyntaxKind::Args)?;
        let sources = args
            .children()
            .find(|c| matches!(c.kind(), SyntaxKind::Str | SyntaxKind::Array))?;
        let names = |e: Expr| match e {
            Expr::Str(s) => s.get().trim_start_matches('/') == file.trim_start_matches('/'),
            _ => false,
        };
        let range = sources.range();
        let written = &text[range.clone()];
        let changed = match sources.get().cast::<Expr>()? {
            e @ Expr::Str(_) => {
                if names(e) {
                    return None;
                }
                format!("({written}, {path})")
            }
            Expr::Array(array) => {
                let mut items = array.items().filter_map(|i| match i {
                    ast::ArrayItem::Pos(e) => Some(e),
                    ast::ArrayItem::Spread(_) => None,
                });
                if items.any(names) {
                    return None;
                }
                let list = written.strip_suffix(')')?.trim_end();
                let comma = if list.ends_with([',', '(']) { "" } else { "," };
                let space = if list.ends_with('(') { "" } else { " " };
                // One item needs its comma to stay a list.
                let last = if list.ends_with('(') { "," } else { "" };
                format!("{list}{comma}{space}{path}{last})")
            }
            _ => return None,
        };
        // Locked source changes only whole blocks at a time.
        let block = self
            .blocks
            .iter()
            .find(|b| b.range.start <= range.start && range.end <= b.range.end)?;
        Some(Patch {
            range: block.range.clone(),
            text: format!(
                "{}{changed}{}",
                &text[block.range.start..range.start],
                &text[range.end..block.range.end]
            ),
        })
    }
}

/// The first `bibliography(...)` call.
fn find<'a>(node: &LinkedNode<'a>) -> Option<LinkedNode<'a>> {
    let ours = node
        .get()
        .cast::<ast::FuncCall>()
        .is_some_and(|c| matches!(c.callee(), Expr::Ident(i) if i.get() == "bibliography"));
    if ours {
        return Some(node.clone());
    }
    node.children().find_map(|c| find(&c))
}
