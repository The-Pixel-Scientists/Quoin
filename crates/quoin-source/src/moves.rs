// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving whole blocks up and down the document (issue #224): a paragraph,
//! a list item with those under it, a heading, a picture, a chapter.

use std::ops::Range;

use crate::{Block, BlockKind, Document, EditError, Patch, is_setting};

/// Blocks next to each other, by their places in [`Document::blocks`].
type Run = Range<usize>;

impl Document {
    /// Patch that moves the blocks `first` to `last` past the one before
    /// them, or after them when not `up`, and how far that takes them. A list
    /// item goes with the items under it, past one of its own level; a whole
    /// list counts as one block to anything else. Rules such as `#set` and
    /// the markers of a template's slots stay where they are. Apply it with
    /// [`Document::apply_locked`].
    pub fn move_blocks(
        &self,
        first: usize,
        last: usize,
        up: bool,
    ) -> Result<(Patch, isize), EditError> {
        if first > last || last >= self.blocks().len() {
            return Err(EditError::OutOfBounds);
        }
        let moving = self.with_items_under(first..last + 1);
        if self.blocks()[moving.clone()].iter().any(|b| self.stays(b)) {
            return Err(EditError::Locked);
        }
        let other = if up {
            self.unit_before(&moving)
        } else {
            self.unit_after(&moving)
        };
        let other = other.ok_or(EditError::NoNeighbour)?;
        // What is between them, such as a rule, keeps its place beside the
        // other one.
        let (above, below) = if up {
            (other.start..moving.start, moving)
        } else {
            (moving.clone(), moving.end..other.end)
        };
        let (above, below) = (self.trimmed(above), self.trimmed(below));
        let s = self.source();
        let (a, b) = (self.words(&above), self.words(&below));
        let middle = self.apart(&below, &above, &s[a.end..b.start]);

        // The edges, where one line end was enough for what stood there.
        let next = self.block_from(below.end, true);
        let previous = self.block_from(above.start, false);
        let head = previous.map_or(a.start..a.start, |p| self.words(&(p..p + 1)).end..a.start);
        let tail = next.map_or(b.end..b.end, |n| b.end..self.blocks()[n].range.start);
        let lead = previous.map_or(String::new(), |p| {
            self.apart(&(p..p + 1), &below, &s[head.clone()])
        });
        let trail = next.map_or(String::new(), |n| {
            self.apart(&above, &(n..n + 1), &s[tail.clone()])
        });
        let text = format!("{lead}{}{middle}{}{trail}", &s[b.clone()], &s[a.clone()]);
        let starts = head.start + lead.len();
        let at = if up {
            starts
        } else {
            starts + b.len() + middle.len()
        };
        let patch = Patch {
            range: head.start..tail.end,
            text,
        };
        self.same_blocks_after(&patch)?;
        let was = if up { b.start } else { a.start };
        Ok((patch, at as isize - was as isize))
    }

    /// Whether `block` keeps its place: a rule, or the marker of a slot.
    fn stays(&self, block: &Block) -> bool {
        block.kind == BlockKind::Locked && is_setting(&self.source()[block.range.clone()])
            || self.is_marker(block)
    }

    fn is_marker(&self, block: &Block) -> bool {
        block.kind == BlockKind::Locked && self.source()[block.range.clone()].starts_with("#slot(")
    }

    /// The nearest block with something in it at or after `from`, or before it.
    fn block_from(&self, from: usize, on: bool) -> Option<usize> {
        let there = |i: &usize| self.blocks()[*i].kind != BlockKind::Break;
        match on {
            true => (from..self.blocks().len()).find(there),
            false => (0..from).rev().find(there),
        }
    }

    /// The nearest block that can move, short of a slot's marker.
    fn movable(&self, from: usize, on: bool) -> Option<usize> {
        let mut from = from;
        loop {
            let i = self.block_from(from, on)?;
            let block = &self.blocks()[i];
            if self.is_marker(block) {
                return None;
            }
            if block.kind != BlockKind::Comment && !self.stays(block) {
                return Some(i);
            }
            from = if on { i + 1 } else { i };
        }
    }

    fn is_item(&self, i: usize) -> bool {
        matches!(
            self.blocks()[i].kind,
            BlockKind::ListItem | BlockKind::EnumItem | BlockKind::TermItem
        )
    }

    /// The list item after `i`, or before it, in the same list.
    fn item_beside(&self, i: usize, on: bool) -> Option<usize> {
        let from = if on { i + 1 } else { i };
        self.block_from(from, on).filter(|n| self.is_item(*n))
    }

    /// `run` with the items under its last one, and from the start of an item
    /// that is not under one left behind.
    fn with_items_under(&self, mut run: Run) -> Run {
        if !self.is_item(run.end - 1) {
            return run;
        }
        let items = run.clone().filter(|i| self.is_item(*i));
        let depth = items.map(|i| self.blocks()[i].depth).min();
        let depth = depth.unwrap_or_default();
        while let Some(next) = self.item_beside(run.end - 1, true)
            && self.blocks()[next].depth > depth
        {
            run.end = next + 1;
        }
        while self.is_item(run.start)
            && self.blocks()[run.start].depth > depth
            && let Some(over) = self.item_beside(run.start, false)
        {
            run.start = over;
        }
        run
    }

    /// The whole of the list that item `i` is in, from there on or back.
    fn rest_of_list(&self, mut i: usize, on: bool) -> usize {
        while let Some(next) = self.item_beside(i, on) {
            i = next;
        }
        i
    }

    /// What `run` goes past on its way up, with all between the two.
    fn unit_before(&self, run: &Run) -> Option<Run> {
        let mut p = self.movable(run.start, false)?;
        if self.is_item(run.start) {
            let depth = self.blocks()[run.start].depth;
            if self.item_beside(run.start, false) == Some(p) {
                while self.blocks()[p].depth > depth {
                    p = self.item_beside(p, false)?;
                }
                return (self.blocks()[p].depth == depth).then_some(p..run.start);
            }
            if depth > 0 {
                return None;
            }
        }
        if self.is_item(p) {
            p = self.rest_of_list(p, false);
        }
        Some(p..run.start)
    }

    /// What `run` goes past on its way down, with all between the two.
    fn unit_after(&self, run: &Run) -> Option<Run> {
        let n = self.movable(run.end, true)?;
        let depth = match self.is_item(run.start) {
            true => self.blocks()[run.start].depth,
            false => 0,
        };
        if self.is_item(run.end - 1) && self.item_beside(run.end - 1, true) == Some(n) {
            let same = self.blocks()[n].depth == depth;
            return same.then(|| run.end..self.with_items_under(n..n + 1).end);
        }
        if depth > 0 {
            return None;
        }
        let last = match self.is_item(n) {
            true => self.rest_of_list(n, true),
            false => n,
        };
        Some(run.end..last + 1)
    }

    /// `run` without the empty lines at its ends.
    fn trimmed(&self, mut run: Run) -> Run {
        let empty = |i: usize| self.blocks()[i].kind == BlockKind::Break;
        while run.start < run.end && empty(run.start) {
            run.start += 1;
        }
        while run.start < run.end && empty(run.end - 1) {
            run.end -= 1;
        }
        run
    }

    /// Where the source of `run` is, short of the line end that closes it.
    fn words(&self, run: &Run) -> Range<usize> {
        let start = self.blocks()[run.start].range.start;
        let end = self.blocks()[run.end - 1].range.end;
        start..start + self.source()[start..end].trim_end().len()
    }

    /// What goes between two runs where `gap` was: as it is, unless the
    /// second would then join the first.
    fn apart(&self, above: &Run, below: &Run, gap: &str) -> String {
        let last = above.end - 1;
        let lines = gap.matches('\n').count();
        let one_will_do = self.blocks()[last].kind == BlockKind::Comment
            || matches!(self.blocks()[last].kind, BlockKind::Heading(_))
            || self.is_item(last) && self.is_item(below.start);
        if lines >= 2 || lines == 1 && one_will_do {
            gap.to_string()
        } else {
            "\n\n".into()
        }
    }

    /// Checks that `patch` leaves every block whole, in another order.
    fn same_blocks_after(&self, patch: &Patch) -> Result<(), EditError> {
        fn sorted(doc: &Document) -> Vec<&str> {
            let all = doc.blocks().iter();
            let mut out: Vec<&str> = all
                .filter(|b| b.kind != BlockKind::Break)
                .map(|b| doc.source()[b.range.clone()].trim())
                .collect();
            out.sort_unstable();
            out
        }
        let mut text = self.source().to_string();
        text.replace_range(patch.range.clone(), &patch.text);
        let after = Document::open(text, self.config.clone());
        match sorted(self) == sorted(&after) {
            true => Ok(()),
            false => Err(EditError::BreaksSyntax),
        }
    }
}
