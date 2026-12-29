// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the indents of a Word file's paragraphs say (issue #544): that each
//! starts further in, that one is a long quotation, and that short lines one
//! after another are lines of one paragraph, as on the front of an essay.

use std::collections::HashSet;

use super::blocks::SET_IN;
use crate::model::{Block, Inline, plain};

/// How many letters a quotation that is set in from both sides has at least,
/// and one that is only from the side where lines start.
const QUOTED: [usize; 2] = [40, 80];

/// The longest that a line of a name, a class or a date is.
const SHORT: usize = 60;

#[derive(Default)]
pub(super) struct Indents {
    /// How much further in the first line of each paragraph after another
    /// starts than the paragraph itself, in centimetres, and how many letters
    /// it has.
    starts: Vec<(f64, usize)>,
    /// The short lines that start where the others do.
    flush: HashSet<String>,
    /// How many paragraphs were taken for quotations by where they are.
    quoted: usize,
    /// Whether the paragraph before is one to quote after: it ends in a colon
    /// and is not set in itself.
    awaits: bool,
}

/// Where a paragraph is, in centimetres from the sides of the text.
pub(super) struct Place {
    pub left: f64,
    pub right: f64,
    /// How much further in its first line is.
    pub first: f64,
}

impl Indents {
    /// Adds a paragraph with these words. `follows` is whether it comes after
    /// another.
    pub(super) fn add(&mut self, words: &str, place: &Place, follows: bool) {
        let letters = words.chars().count();
        if follows {
            self.starts.push((place.first, letters));
        }
        if place.first <= 0.1 && letters < SHORT {
            self.flush.insert(words.trim().to_string());
        }
    }

    /// Whether a paragraph is a quotation by where it is.
    pub(super) fn is_quotation(&mut self, words: &str, place: &Place) -> bool {
        let words = words.trim();
        let letters = words.chars().count();
        let awaited = std::mem::replace(
            &mut self.awaits,
            place.left <= SET_IN && words.ends_with([':', ',']),
        );
        let [both, one] = QUOTED;
        let quoted = place.left > SET_IN
            && ((place.right > SET_IN && letters >= both)
                || (letters >= one && (awaited || says_where(words))));
        self.quoted += usize::from(quoted);
        quoted
    }

    /// How far in the first line of a paragraph starts, in ems, where most of
    /// the text that follows another paragraph has one further in.
    pub(super) fn first_line(&self, points: Option<f64>) -> Option<f64> {
        let further = || self.starts.iter().filter(|(first, _)| *first > 0.1);
        let whole: usize = self.starts.iter().map(|(_, letters)| letters).sum();
        if further().map(|(_, letters)| letters).sum::<usize>() * 2 <= whole {
            return None;
        }
        let mut further: Vec<f64> = further().map(|(first, _)| *first).collect();
        further.sort_by(f64::total_cmp);
        // Word's own size, where none is given.
        let em = points.unwrap_or(10.0) / 72.0 * 2.54;
        Some(further.get(further.len() / 2)? / em)
    }

    /// Sees to what only the whole document shows. `indented` is whether its
    /// paragraphs start further in.
    pub(super) fn settle(&self, blocks: &mut Vec<Block>, indented: bool) {
        if self.quoted > 0 {
            drop_most(blocks);
        }
        if indented {
            self.join(blocks);
        }
    }

    /// Makes short lines one after another those of one paragraph, or all but
    /// the first would start further in.
    fn join(&self, blocks: &mut Vec<Block>) {
        let mut out: Vec<Block> = Vec::with_capacity(blocks.len());
        let mut before = false;
        for block in blocks.drain(..) {
            let is_line = matches!(&block, Block::Paragraph(words)
                if words.iter().all(|i| matches!(i, Inline::Text(_)))
                    && self.flush.contains(plain(words).trim()));
            match (out.last_mut(), block) {
                (Some(Block::Paragraph(lines)), Block::Paragraph(words)) if before && is_line => {
                    lines.push(Inline::LineBreak);
                    lines.extend(words);
                }
                (_, block) => out.push(block),
            }
            before = is_line;
        }
        *blocks = out;
    }
}

/// Whether `words` end with where they come from, such as `(Okoro 14)`.
fn says_where(words: &str) -> bool {
    let words = words.trim_end_matches('.');
    let inside = words.strip_suffix(')').and_then(|w| w.rsplit_once('('));
    inside.is_some_and(|(_, source)| {
        source.chars().count() < SHORT
            && source.contains(|c: char| c.is_ascii_digit())
            && source.starts_with(char::is_uppercase)
    })
}

/// Makes the quotations ordinary text where more than a third of the document
/// is in them: its margins are what is wide.
fn drop_most(blocks: &mut Vec<Block>) {
    let of = |blocks: &[Block]| -> usize {
        let words = blocks.iter().filter_map(|b| match b {
            Block::Paragraph(words) => Some(plain(words).chars().count()),
            _ => None,
        });
        words.sum()
    };
    let quoted = blocks.iter().filter_map(|b| match b {
        Block::Quote(inside) => Some(of(inside)),
        _ => None,
    });
    let quoted: usize = quoted.sum();
    if quoted * 2 <= of(blocks) {
        return;
    }
    let each = blocks.drain(..).flat_map(|b| match b {
        Block::Quote(inside) => inside,
        other => vec![other],
    });
    *blocks = each.collect();
}
