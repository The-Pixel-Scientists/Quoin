//! Syntax colouring for Typst source, for the locked-block drawer and the
//! Typst view: each coloured stretch as a byte range and a class name.

use std::ops::Range;

use serde::Serialize;
use typst_syntax::{LinkedNode, Tag};

/// One coloured stretch of source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Token {
    pub range: Range<usize>,
    /// Typst's own class name for the kind of syntax, such as `typ-func`.
    pub class: &'static str,
}

/// The coloured stretches of `source`, read as markup, in order and never
/// overlapping. Text between them is plain.
pub fn highlight(source: &str) -> Vec<Token> {
    let root = typst_syntax::parse(source);
    let mut out = Vec::new();
    walk(&LinkedNode::new(&root), &mut out);
    out
}

fn walk(node: &LinkedNode, out: &mut Vec<Token>) {
    match typst_syntax::highlight(node) {
        Some(tag) if tag != Tag::Error => {
            if !node.range().is_empty() {
                out.push(Token {
                    range: node.range(),
                    class: tag.css_class(),
                });
            }
        }
        _ => {
            for child in node.children() {
                walk(&child, out);
            }
        }
    }
}
