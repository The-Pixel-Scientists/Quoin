// SPDX-License-Identifier: AGPL-3.0-or-later
//! Short paragraphs with no space between them, as those of an address, which
//! are lines of one paragraph (issue #545). Quoin has a space between any two
//! paragraphs, so they would come apart.

use roxmltree::Node;

use super::blocks::split_caption;
use super::styles::Look;
use super::tabs::Tab;
use super::{Word, words_in};
use quoin_source::{DOTS, TO_RIGHT};

use crate::model::{Align, BOXES, Block, Inline, Mark, plain};
use crate::xml::{attr, child, elements};

/// The longest that one of them is.
const SHORT: usize = 60;
/// The longest that goes under a name with a price or a year at the side.
const SMALL: usize = 240;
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
        let to_side = self.is_to_side(before);
        let words = match to_side {
            // Another such line goes on with a list, as of names and numbers.
            // Dishes and what they cost stand apart from each other.
            true => {
                let costs = words_in(node).contains(['£', '$', '€']);
                is_words(node, SMALL) || !costs && self.is_to_side(node)
            }
            false => is_words(node, SHORT) && is_line(before),
        };
        if !words {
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

    /// Whether the paragraph `node` is some words and others at the side, as
    /// a dish and its price are.
    fn is_to_side(&self, node: Node) -> bool {
        let runs = || elements(node).filter(|n| n.tag_name().name() == "r");
        let tabs = runs().flat_map(elements);
        let one = tabs.filter(|n| n.tag_name().name() == "tab").count() == 1;
        let bare = |n: Node| n.tag_name().name() == "t" && n.text().is_some_and(|t| !t.is_empty());
        let words = |n: Option<Node>| n.is_some_and(|r| elements(r).any(bare));
        one && words(runs().next())
            && words(runs().last())
            && (self.tabs_in(node).values()).any(|t| matches!(t, Tab::Dots | Tab::Gap))
            && is_words_with(node, SHORT, &["tab"])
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
    is_words(node, SHORT)
}

/// Whether the paragraph `node` is a name that starts with a letter for the
/// first of it, such as "N. Okoro", which could be an answer A of several too.
pub(super) fn is_name(node: Node) -> bool {
    let words = words_in(node);
    let words: Vec<&str> = words.split_whitespace().collect();
    let capital = |w: &&str| w.starts_with(char::is_uppercase);
    (2..=4).contains(&words.len()) && words.iter().all(capital)
}

/// Whether the paragraph `node` ends a letter, such as "Yours sincerely,".
pub(super) fn is_close(node: Node) -> bool {
    const LAST: [&str; 8] = [
        "yours",
        "sincerely",
        "faithfully",
        "truly",
        "regards",
        "wishes",
        "thanks",
        "respectfully",
    ];
    let words = words_in(node).to_lowercase();
    let mut each = words.split(|c: char| !c.is_alphabetic());
    words.chars().count() <= 40 && !words.ends_with('.') && each.any(|w| LAST.contains(&w))
}

fn is_words(node: Node, most: usize) -> bool {
    is_words_with(node, most, &[])
}

/// The same for up to `most` letters, where `more` may be in its runs too.
fn is_words_with(node: Node, most: usize, more: &[&str]) -> bool {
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
    let inside = |n: Node| {
        elements(n).any(|n| {
            let name = n.tag_name().name();
            let next_line = name == "br" && attr(n, "type").is_none();
            !next_line && !WORDS.contains(&name) && !more.contains(&name)
        })
    };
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
        && words.chars().count() <= most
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
        Block::Aligned(side, inside) => match inside.as_mut_slice() {
            [Block::Paragraph(words)] => (words, *side == Align::Right),
            _ => return None,
        },
        _ => return None,
    };
    let start = words.iter().rposition(|r| *r == Inline::LineBreak);
    let line = &words[start.map_or(0, |n| n + 1)..];
    let to_side = |r: &Inline| matches!(r, Inline::Call(c) if c == DOTS || c == TO_RIGHT);
    let apart = match line.iter().any(to_side) {
        // What says more of it is often in italics.
        true => runs.iter().all(|r| {
            matches!(r, Inline::Text(t) if t.trim().is_empty())
                || matches!(r, Inline::Marked(Mark::Strong, _))
        }),
        false => !at_side && (stands_out(runs) || stands_out(line) && !room),
    };
    (!apart && !plain(line).trim().is_empty()).then_some(words)
}

/// Whether all of the words are in bold or the like.
fn stands_out(runs: &[Inline]) -> bool {
    let mut words = runs
        .iter()
        .filter(|r| !matches!(r, Inline::Text(t) if t.trim().is_empty()));
    words.all(|r| matches!(r, Inline::Marked(..) | Inline::Coloured(..)))
}
