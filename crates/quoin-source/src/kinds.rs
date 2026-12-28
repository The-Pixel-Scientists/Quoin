//! Several blocks made a list, headings or paragraphs at once, as a
//! selection over them asks for.

use std::ops::Range;

use typst_syntax::{LinkedNode, Side, SyntaxKind};

use crate::many::stands_apart;
use crate::marks::between;
use crate::{BlockKind, Document, EditError, Patch, is_item};

impl Document {
    /// Patch to turn the blocks from `first` to `last` into another kind, as
    /// [`Document::set_block_kind`] does one, and where the text in
    /// `selected` then is. Pictures, tables and what else has no words of
    /// its own among them stay as they are.
    pub fn set_block_kinds(
        &self,
        first: usize,
        last: usize,
        kind: &BlockKind,
        selected: Range<usize>,
    ) -> Result<(Patch, Range<usize>), EditError> {
        if first > last || last >= self.blocks.len() {
            return Err(EditError::OutOfBounds);
        }
        let mut doc = self.clone();
        let from = self.letter_at(selected.start, false);
        let to = self.letter_at(selected.end, true);
        let mut any = false;
        // Whether the item below was one before.
        let mut below: Option<bool> = None;
        // From the last, so that the ones before stay where they are.
        for i in (first..=last).rev() {
            if doc.blocks[i].kind == BlockKind::Break {
                continue;
            }
            // One that is ticked stays so.
            let ticks = |k: &BlockKind| matches!(k, BlockKind::TickItem(_));
            let was = doc.blocks[i].kind == *kind || (ticks(&doc.blocks[i].kind) && ticks(kind));
            if !was && !doc.is_prose(i) {
                below = None;
                continue;
            }
            if !was {
                match doc.set_block_kind(i, kind.clone()) {
                    Ok(patch) => doc.apply(&patch)?,
                    Err(EditError::WrongKind) => {
                        below = None;
                        continue;
                    }
                    Err(e) => return Err(e),
                };
            }
            any = true;
            // What was paragraphs is one list, without gaps between its items.
            let joins = below.is_some_and(|below| !(was && below));
            if is_item(kind) && joins {
                doc.close_gap_below(i)?;
            }
            below = Some(was);
        }
        if !any {
            return Err(EditError::WrongKind);
        }
        let at = |letter, end| doc.at_letter(letter, end).ok_or(EditError::OutOfBounds);
        let now = at(from, false)?..at(to, true)?;
        Ok((between(self.source(), doc.source()), now))
    }

    /// Patch to move the list items from `first` to `last`, with those under
    /// them, a level in, or out when not `inwards`, and where the text in
    /// `selected` then is. The first of a list has none to go under, so it
    /// stays when others go with it.
    pub fn shift_items(
        &self,
        first: usize,
        last: usize,
        inwards: bool,
        selected: Range<usize>,
    ) -> Result<(Patch, Range<usize>), EditError> {
        if first > last || last >= self.blocks.len() {
            return Err(EditError::OutOfBounds);
        }
        let mut doc = self.clone();
        let mut refused = EditError::WrongKind;
        let (mut any, mut tried) = (false, false);
        // Those under one that has moved went with it.
        let mut next = first;
        for i in first..=last {
            if i < next || !is_item(&self.blocks[i].kind) {
                continue;
            }
            let made = match inwards {
                true => doc.indent_item(i),
                false => doc.outdent_item(i),
            };
            match made {
                Ok(patch) => {
                    doc.apply(&patch)?;
                    next = self.subtree(i)?.end;
                    any = true;
                }
                Err(why) => {
                    refused = why;
                    // Only the top of a list may be left behind.
                    if inwards && !any && (tried || self.blocks[i].depth > 0) {
                        break;
                    }
                }
            }
            tried = true;
        }
        if !any {
            return Err(refused);
        }
        let patch = between(self.source(), doc.source());
        let now = self.still_selected(&doc, selected);
        Ok((patch, now.ok_or(EditError::OutOfBounds)?))
    }

    /// Where the text in `selected` is in `now`, the document once an edit
    /// has set it out in another way with the same words.
    pub fn still_selected(&self, now: &Document, selected: Range<usize>) -> Option<Range<usize>> {
        let was: Vec<_> = self.read_letters().into_iter().flatten().collect();
        let is: Vec<_> = now.read_letters().into_iter().flatten().collect();
        let first = was.iter().position(|r| r.end > selected.start)?;
        let last = was.iter().rposition(|r| r.start < selected.end)?;
        let same = was.len() == is.len() && first <= last;
        same.then(|| is[first].start..is[last].end)
    }

    /// Leaves no empty line between a block and the next that is not a break.
    fn close_gap_below(&mut self, block: usize) -> Result<(), EditError> {
        let below = self.blocks[block + 1..].iter();
        let Some(next) = below.clone().find(|b| b.kind != BlockKind::Break) else {
            return Ok(());
        };
        let s = &self.source()[..next.range.start];
        // The spaces before a nested item are its own.
        let gap = s.trim_end().len()..s.rfind('\n').map_or(0, |n| n + 1);
        if gap.is_empty() || s[gap.clone()].matches('\n').count() < 2 {
            return Ok(());
        }
        let text = "\n".into();
        self.apply(&Patch { range: gap, text }).map(|_| ())
    }

    /// Where each letter or sign that is read stands, in the blocks that are
    /// not breaks, by block.
    fn read_letters(&self) -> Vec<Vec<Range<usize>>> {
        let root = LinkedNode::new(self.syntax());
        let of = |at: usize| {
            let leaf = root.leaf_at(at, Side::After);
            let leaf = leaf.filter(|n| n.kind() != SyntaxKind::Space);
            leaf.into_iter().flat_map(move |n| {
                let (r, words) = (n.range(), n.kind() == SyntaxKind::Text);
                let each = n.get().leaf_text().char_indices();
                let each: Vec<_> = match words {
                    true => (each.filter(|(_, c)| !c.is_whitespace()))
                        .map(|(i, c)| r.start + i..r.start + i + c.len_utf8())
                        .collect(),
                    false => vec![r],
                };
                each
            })
        };
        // The ends of a box hold no words.
        let blocks = self.blocks.iter().enumerate();
        let blocks = blocks
            .filter(|(i, b)| b.kind != BlockKind::Break && self.group_end(*i).is_none())
            .map(|(_, b)| b);
        blocks
            .map(|b| {
                let words = self.words_from(b)..b.range.end;
                // The box of an item to tick off is not one of its letters.
                let all = self.text_in(&words).into_iter().flat_map(of);
                all.filter(|r| r.start >= words.start).collect()
            })
            .collect()
    }

    /// Which letter of which block is next after `at`, or with `end`, how
    /// many of that block's are before it.
    fn letter_at(&self, at: usize, end: bool) -> (usize, usize) {
        let all = self.read_letters();
        let mut found = (0, 0);
        for (block, letters) in all.iter().enumerate() {
            let before = letters.iter().take_while(|r| r.end <= at).count();
            if end && before > 0 {
                found = (block, before);
            } else if !end && before < letters.len() {
                return (block, before);
            }
        }
        found
    }

    /// The place [`Document::letter_at`] said.
    fn at_letter(&self, (block, letter): (usize, usize), end: bool) -> Option<usize> {
        let letters = self.read_letters();
        let letters = letters.get(block)?;
        match end {
            true => Some(letters.get(letter.checked_sub(1)?)?.end),
            false => Some(letters.get(letter)?.start),
        }
    }

    /// Whether the block is words, and not a picture, a table or the like
    /// that stands in a paragraph of its own.
    fn is_prose(&self, block: usize) -> bool {
        let range = &self.blocks[block].range;
        let mut calls = self
            .tops()
            .filter(|n| range.start <= n.range().start && n.range().end <= range.end)
            .filter(|n| n.kind() == SyntaxKind::FuncCall);
        !self.plain_text(range.clone()).trim().is_empty() && !calls.any(|call| stands_apart(&call))
    }
}
