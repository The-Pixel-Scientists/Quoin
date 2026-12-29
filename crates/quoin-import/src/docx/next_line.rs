// SPDX-License-Identifier: AGPL-3.0-or-later
//! Short paragraphs with no space between them, as those of an address, which
//! are lines of one paragraph (issue #545). Quoin has a space between any two
//! paragraphs, so they would come apart.

use roxmltree::Node;

use super::blocks::split_caption;
use super::styles::Look;
use super::{Word, words_in};
use crate::model::{BOXES, Block, Inline, plain};
use crate::xml::{attr, child, elements};

/// The longest that one of them is.
const SHORT: usize = 60;
/// How much space there may be between two, in centimetres.
const CLOSE: f64 = 0.06;
/// Signs that people type for a bullet.
const BULLETS: &str = "•·▪▫◦●○■□‣⁃∙➢➤✓✔*-–—\u{f0b7}\u{f0a7}";

impl Word<'_> {
    /// Whether the paragraph `node` is a short line right under another one.
    pub(super) fn is_next_line(&self, node: Node) -> bool {
        let before = node.prev_siblings().skip(1).find(Node::is_element);
        let Some(before) = before.filter(|b| b.tag_name().name() == "p") else {
            return false;
        };
        if !is_line(node) || !is_line(before) {
            return false;
        }
        let ends = words_in(before);
        let ends = ends.trim().trim_end_matches(['”', '"', '’', '\'']);
        if ends.ends_with(['.', '!', '?', ';', ',']) && !ends.ends_with("Ltd.") {
            return false;
        }
        let [over, under] = [before, node].map(|n| self.whole_look(n));
        let same = |f: fn(&Look) -> Option<f64>| {
            let [a, b] = [&over, &under].map(|l| f(l).unwrap_or(0.0));
            (a - b).abs() < 0.1
        };
        let beside = [before, node].map(|n| style_of(n).map(str::to_string));
        let close = under.contextual == Some(true) && beside[0] == beside[1]
            || over.after.is_some_and(|cm| cm <= CLOSE) && under.before.unwrap_or(0.0) <= CLOSE;
        close
            && over.align == under.align
            && same(|l| l.indent)
            && same(|l| l.first)
            && under.first.unwrap_or(0.0) <= 0.1
            && under.hang.unwrap_or(0.0) <= 0.1
    }

    /// Everything that is said of how a paragraph looks.
    fn whole_look(&self, node: Node) -> Look {
        let own = Look::read(None, child(node, "pPr"));
        let normal = self.styles.normal.as_deref();
        let look = match style_of(node).or(normal) {
            Some(style) => own.over(self.styles.look(style)),
            None => own,
        };
        let normal = normal.and_then(|id| self.styles.by_id.get(id));
        let look = match normal {
            Some(normal) => look.over(normal.look.clone()),
            None => look,
        };
        Look {
            after: look.after.or(self.styles.after),
            before: look.before,
            ..look
        }
    }
}

fn style_of<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    attr(child(child(node, "pPr")?, "pStyle")?, "val")
}

/// Whether the paragraph `node` is a short line of nothing but words, and none
/// that somebody typed a bullet or a number before.
pub(super) fn is_line(node: Node) -> bool {
    const WORDS: [&str; 9] = [
        "r",
        "rPr",
        "pPr",
        "t",
        "hyperlink",
        "proofErr",
        "bookmarkStart",
        "bookmarkEnd",
        "lastRenderedPageBreak",
    ];
    let inside = |n: Node| elements(n).any(|n| !WORDS.contains(&n.tag_name().name()));
    let settings = child(node, "pPr");
    let has = |name| settings.is_some_and(|p| child(p, name).is_some());
    if inside(node)
        || elements(node).any(|n| n.tag_name().name() != "pPr" && inside(n))
        || ["sectPr", "numPr", "pBdr", "shd", "framePr", "outlineLvl"]
            .into_iter()
            .any(has)
    {
        return false;
    }
    let words = words_in(node);
    let words = words.trim();
    let first = words.split_whitespace().next().unwrap_or_default();
    let counted = first.ends_with(['.', ')'])
        && (first.chars().count() < 3 || first.starts_with(|c: char| c.is_ascii_digit()));
    !words.is_empty()
        && words.chars().count() <= SHORT
        && !counted
        && !first.starts_with(|c| BULLETS.contains(c))
        && !words.contains(['_', '…', '\t'])
        && !words.contains("...")
        && !words.contains(BOXES)
        && split_caption(&[Inline::Text(words.to_string())], None)
            .0
            .is_empty()
}

/// The words of the last paragraph in `blocks` that `runs` go on under, where
/// both are at the same side. One that stands out is more often a heading,
/// but not at the right, nor with `room` for a name to be signed over it.
pub(super) fn goes_on<'a>(
    last: Option<&'a mut Block>,
    runs: &[Inline],
    room: bool,
) -> Option<&'a mut Vec<Inline>> {
    let (words, at_side) = match last? {
        Block::Paragraph(words) => (words, false),
        Block::Aligned(crate::model::Align::Right, inside) => match inside.as_mut_slice() {
            [Block::Paragraph(words)] => (words, true),
            _ => return None,
        },
        _ => return None,
    };
    let start = words.iter().rposition(|r| *r == Inline::LineBreak);
    let line = &words[start.map_or(0, |n| n + 1)..];
    let apart = !at_side && (stands_out(runs) || stands_out(line) && !room);
    (!apart && !plain(line).trim().is_empty()).then_some(words)
}

/// Whether all of the words are in bold or the like.
fn stands_out(runs: &[Inline]) -> bool {
    let mut words = runs
        .iter()
        .filter(|r| !matches!(r, Inline::Text(t) if t.trim().is_empty()));
    words.all(|r| matches!(r, Inline::Marked(..) | Inline::Coloured(..)))
}
