// SPDX-License-Identifier: AGPL-3.0-or-later
//! A document by its headings: the list the outline shows, and moving a
//! section, which is a heading with all that is under it (issue #351).

use std::ops::Range;

use serde::{Deserialize, Serialize};
use typst_syntax::SyntaxKind;

use crate::{BlockKind, Counted, Document, EditError, Patch};

/// A heading, as the outline lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Section {
    pub block: usize,
    pub level: u8,
    /// Its words, without what makes them bold and the like.
    pub text: String,
    pub start: usize,
    /// Its place among [`Counted::headings`], which the numbers go by.
    pub nth: usize,
}

/// Where a section goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// Past the section before it, or out of the one it is in.
    Up,
    /// Past the section after it, or into that one when it is a larger one.
    Down,
    /// Before the heading in this block.
    Before(usize),
    /// After all the others.
    End,
    /// Where it is, as a part of the section before it.
    In,
    /// Where it is, no longer a part of the section it is in.
    Out,
}

type Run = Range<usize>;

/// One heading: its block and level.
type Head = (usize, u8);

impl Document {
    /// The headings that have words and stand on their own, in source order.
    pub fn sections(&self, counted: &Counted) -> Vec<Section> {
        let headings = self
            .tops()
            .filter(|n| n.kind() == SyntaxKind::Heading)
            .map(|n| (n.range().start, self.heading_words(&n)));
        let mut blocks = self.blocks().iter().enumerate();
        headings
            .filter(|(_, text)| !text.trim().is_empty())
            .filter_map(|(start, text)| {
                let (block, b) = blocks.find(|(_, b)| b.range.end > start)?;
                let BlockKind::Heading(level) = b.kind else {
                    return None;
                };
                Some(Section {
                    block,
                    level,
                    text: text.trim().to_string(),
                    start: b.range.start,
                    nth: counted.headings.binary_search(&start).ok()?,
                })
            })
            .collect()
    }

    /// Patch that moves the heading in `block`, with all that is under it, to
    /// `place`, and how far that takes it. What is between two sections stays
    /// between them: a page break, or where the appendices start. A section
    /// stays in its slot. Apply it with [`Document::apply_locked`].
    pub fn move_section(&self, block: usize, place: Place) -> Result<(Patch, isize), EditError> {
        let part = self.part_around(block);
        // One in a box is not over what comes after that.
        let beside = |i: usize| self.boxes_around(i) == self.boxes_around(block);
        let heads: Vec<Head> = (part.clone())
            .filter_map(|i| match self.blocks()[i].kind {
                BlockKind::Heading(level) if beside(i) => Some((i, level)),
                _ => None,
            })
            .collect();
        let n = heads.iter().position(|h| h.0 == block);
        let n = n.ok_or(EditError::WrongKind)?;
        let level = heads[n].1;
        // The heading that ends the section of heading `i`, or the end.
        let after = |i: usize| {
            let ends = |h: &Head| h.1 <= heads[i].1;
            let next = heads[i + 1..].iter().position(ends);
            next.map_or(heads.len(), |k| i + 1 + k)
        };
        let to = match place {
            Place::In | Place::Out => {
                let deepest = heads[n..after(n)].iter().map(|h| h.1).max();
                // Into another there has to be one, or a level is skipped.
                let fits = match place {
                    Place::In => n > 0 && heads[n - 1].1 >= level && deepest < Some(6),
                    _ => level > 1,
                };
                let by = if place == Place::In { 1 } else { -1 };
                return match fits {
                    true => Ok((self.levelled(&heads[n..after(n)], by)?, 0)),
                    false => Err(EditError::BadLevel),
                };
            }
            Place::Before(b) => {
                let to = heads.iter().position(|h| h.0 == b);
                to.ok_or(EditError::OutOfBounds)?
            }
            Place::End => heads.len(),
            Place::Up => {
                let over = heads[..n].iter().rposition(|h| h.1 <= level);
                let over = over.ok_or(EditError::NoNeighbour)?;
                // Out of the section it is in, there has to be another.
                let kept = |h: &Head| h.1 <= heads[over].1;
                if heads[over].1 < level && !heads[..over].iter().any(kept) {
                    return Err(EditError::NoNeighbour);
                }
                over
            }
            Place::Down => {
                let next = after(n);
                match heads.get(next) {
                    None => return Err(EditError::NoNeighbour),
                    Some(h) if h.1 == level => after(next),
                    Some(_) => next + 1,
                }
            }
        };
        let end = after(n);
        if (n..=end).contains(&to) {
            return Err(EditError::NoNeighbour);
        }
        let start = |i: usize| match heads.get(i) {
            Some(h) => self.wrapped(h.0, heads.get(after(i)), &part).start,
            None => part.end,
        };
        let moving = self.wrapped(block, heads.get(end), &part);
        if moving.clone().any(|i| self.stays(&self.blocks()[i])) {
            return Err(EditError::Locked);
        }
        let up = to < n;
        let (above, below) = if up {
            (self.without_tail(start(to)..moving.start), moving)
        } else {
            let other = self.without_tail(moving.end..start(to));
            let first = other.clone().find(|i| !self.between(*i));
            (moving, first.unwrap_or(other.end)..other.end)
        };
        if above.is_empty() || below.is_empty() {
            return Err(EditError::NoNeighbour);
        }
        // What comes to stand higher may use a name from in between.
        let names = |i: usize| {
            ["#let ", "#import "]
                .iter()
                .any(|k| self.code_of(i).starts_with(k))
        };
        if (above.start..below.start).any(names) {
            return Err(EditError::Locked);
        }
        let (patch, by) = self.exchange(above, below)?;
        if self.sides(None) != self.sides(Some(&patch)) {
            // A page that lies on its side would come to stand, or the
            // other way round.
            return Err(EditError::Locked);
        }
        Ok((patch, if up { by.1 } else { by.0 }))
    }

    /// Patch that puts all of `heads` `by` levels further in.
    fn levelled(&self, heads: &[Head], by: i8) -> Result<Patch, EditError> {
        let mut out: Option<Patch> = None;
        for (block, level) in heads {
            let next = self.set_heading_level(*block, level.saturating_add_signed(by))?;
            out = Some(match out {
                None => next,
                Some(so_far) => Patch {
                    text: so_far.text
                        + &self.source()[so_far.range.end..next.range.start]
                        + &next.text,
                    range: so_far.range.start..next.range.end,
                },
            });
        }
        out.ok_or(EditError::WrongKind)
    }

    /// The blocks of the slot that `block` is in, without its marker, or of
    /// the box it is in, or all.
    fn part_around(&self, block: usize) -> Run {
        let marks = |i: &usize| self.is_marker(&self.blocks()[*i]);
        let block = block.min(self.blocks().len());
        let from = (0..block).rev().find(marks).map_or(0, |i| i + 1);
        let to = (block..self.blocks().len()).find(marks);
        let inside = self.blocks_around(block);
        from.max(inside.start)..to.unwrap_or(self.blocks().len()).min(inside.end)
    }

    /// The section from the heading `head` to `next`, with the comments over
    /// it, short of what is between the two. One that has its pages turned
    /// for it, and back after it, takes both along.
    fn wrapped(&self, head: usize, next: Option<&Head>, part: &Run) -> Run {
        let from = |i: usize| self.with_comments(i..i + 1).start.max(part.start);
        let run = self.without_tail(from(head)..next.map_or(part.end, |h| from(h.0)));
        let empty = |i: &usize| self.blocks()[*i].kind == BlockKind::Break;
        let before = (part.start..run.start).rev().find(|i| !empty(i));
        let behind = (run.end..part.end).find(|i| !empty(i));
        match (before, behind) {
            (Some(on), Some(off))
                if (self.turn(on).zip(self.turn(off))).is_some_and(|(on, off)| on != off) =>
            {
                on..off + 1
            }
            _ => run,
        }
    }

    /// `run` without what stands at its end for the section after it.
    fn without_tail(&self, mut run: Run) -> Run {
        let turned = |run: Run| run.rev().find_map(|i| self.turn(i));
        while !run.is_empty() && self.between(run.end - 1) {
            // Pages turned in it are turned back in it.
            if let Some(side) = self.turn(run.end - 1)
                && let Some(other) = turned(run.start..run.end - 1)
                && other != side
            {
                break;
            }
            run.end -= 1;
        }
        run
    }

    /// Whether block `i` belongs to its place and not to the words before it.
    fn between(&self, i: usize) -> bool {
        let block = &self.blocks()[i];
        let calls = ["#pagebreak(", "#counter(", "#bibliography("];
        block.kind == BlockKind::Break
            || self.stays(block)
            || self.turn(i).is_some()
            || calls.iter().any(|c| self.code_of(i).starts_with(c))
    }

    fn code_of(&self, i: usize) -> &str {
        &self.source()[self.blocks()[i].range.clone()]
    }

    /// The headings, each with whether its page lies on its side, sorted.
    fn sides(&self, after: Option<&Patch>) -> Vec<(String, Option<bool>)> {
        let changed;
        let doc = match after {
            Some(patch) => {
                let mut text = self.source().to_string();
                text.replace_range(patch.range.clone(), &patch.text);
                changed = Document::open(text, self.config.clone());
                &changed
            }
            None => self,
        };
        let mut side = None;
        let mut out = Vec::new();
        for (i, b) in doc.blocks().iter().enumerate() {
            side = doc.turn(i).or(side);
            if matches!(b.kind, BlockKind::Heading(_)) {
                // Standing from the start, or stood up again.
                out.push((doc.code_of(i).trim().to_string(), side.filter(|s| *s)));
            }
        }
        out.sort_unstable();
        out
    }
}
