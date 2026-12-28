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
    /// the markers of a template's slots stay where they are, and a comment
    /// goes with what it is written beside. Apply it with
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
        let (first, last) = self.whole_groups(first, last);
        let moving = self.with_comments(self.with_items_under(first..last + 1));
        if self.blocks()[moving.clone()].iter().any(|b| self.stays(b)) {
            return Err(EditError::Locked);
        }
        if self.trimmed(moving.clone()).is_empty() {
            return Err(EditError::WrongKind);
        }
        let other = if up {
            self.unit_before(&moving)
        } else {
            self.unit_after(&moving)
        };
        let other = other.ok_or(EditError::NoNeighbour)?;
        // What is between them, such as a rule, keeps its place beside the
        // other one, unless it names what the words after it may use.
        let (above, below) = if up {
            let rules = other.clone().filter(|i| self.stays(&self.blocks()[*i]));
            let names = rules.clone().any(|i| {
                let code = &self.source()[self.blocks()[i].range.clone()];
                code.starts_with("#let ") || code.starts_with("#import ")
            });
            match rules.min().filter(|_| names) {
                Some(rule) => {
                    let start = self.with_comments(rule..rule + 1).start;
                    (other.start..start, start..moving.end)
                }
                None => (other.start..moving.start, moving),
            }
        } else {
            (moving.clone(), moving.end..other.end)
        };
        let (patch, by) = self.exchange(above, below)?;
        // It may have started with the comments before it.
        let at = if up { by.1 } else { by.0 };
        Ok((patch, at))
    }

    /// Puts `below` where `above` is and the other way round, with what is
    /// between the two left where it is, and how far each has moved.
    pub(crate) fn exchange(
        &self,
        above: Run,
        below: Run,
    ) -> Result<(Patch, (isize, isize)), EditError> {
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
        let by = |to: usize, from: usize| to as isize - from as isize;
        let moved = (
            by(starts + b.len() + middle.len(), a.start),
            by(starts, b.start),
        );
        let patch = Patch {
            range: head.start..tail.end,
            text,
        };
        self.same_blocks_after(&patch)?;
        Ok((patch, moved))
    }

    /// Whether `block` keeps its place: a rule, or the marker of a slot. A
    /// page break that turns the pages after it is no such rule.
    pub(crate) fn stays(&self, block: &Block) -> bool {
        let turn = || {
            let mut all = self.blocks().iter();
            let at = all.position(|b| b.range == block.range);
            at.is_some_and(|i| self.turn(i).is_some())
        };
        block.kind == BlockKind::Locked
            && is_setting(&self.source()[block.range.clone()])
            && !turn()
            || self.is_marker(block)
    }

    pub(crate) fn is_marker(&self, block: &Block) -> bool {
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

    pub(crate) fn is_item(&self, i: usize) -> bool {
        matches!(
            self.blocks()[i].kind,
            BlockKind::ListItem
                | BlockKind::TickItem(_)
                | BlockKind::EnumItem
                | BlockKind::TermItem
        )
    }

    /// The list item after `i`, or before it, in the same list. A comment
    /// between the two does not end it.
    pub(crate) fn item_beside(&self, i: usize, on: bool) -> Option<usize> {
        let mut from = if on { i + 1 } else { i };
        loop {
            let n = self.block_from(from, on)?;
            if !self.is_comment(n) {
                return self.is_item(n).then_some(n);
            }
            from = if on { n + 1 } else { n };
        }
    }

    fn is_comment(&self, i: usize) -> bool {
        self.blocks()[i].kind == BlockKind::Comment
    }

    /// The block with something in it after `i`, or before it, that no empty
    /// line sets apart, and whether it is on another line.
    fn close_to(&self, i: usize, on: bool) -> Option<(usize, bool)> {
        let n = self.block_from(if on { i + 1 } else { i }, on)?;
        let (a, b) = (i.min(n), i.max(n));
        let gap = self.words(&(a..a + 1)).end..self.blocks()[b].range.start;
        let lines = self.source()[gap].matches('\n').count();
        (lines < 2).then_some((n, lines == 1))
    }

    /// Whether what stands on the two sides of the comment `i` is one
    /// paragraph, which a comment does not end.
    fn parts_a_paragraph(&self, i: usize) -> bool {
        let side = |on: bool| {
            let mut i = i;
            while let Some((n, _)) = self.close_to(i, on) {
                if !self.is_comment(n) {
                    return self.blocks()[n].kind == BlockKind::Paragraph;
                }
                i = n;
            }
            false
        };
        side(false) && side(true)
    }

    /// Whether the comment `i` is about what stands before it: the rest of
    /// that paragraph follows, or it is on its line. Any other is about what
    /// comes after it.
    fn about_before(&self, i: usize) -> bool {
        self.close_to(i, false).is_some_and(|(_, below)| !below)
    }

    /// `run` with the comments beside it, and the rest of a paragraph that
    /// has a comment in it.
    pub(crate) fn with_comments(&self, mut run: Run) -> Run {
        while let Some((n, _)) = self.close_to(run.end - 1, true) {
            let last = run.end - 1;
            let joined = match (self.is_comment(last), self.is_comment(n)) {
                (_, true) => {
                    self.parts_a_paragraph(n) || !self.is_comment(last) && self.about_before(n)
                }
                (true, false) => self.parts_a_paragraph(last),
                (false, false) => false,
            };
            if !joined {
                break;
            }
            run.end = n + 1;
        }
        while let Some((n, _)) = self.close_to(run.start, false) {
            let joined = match (self.is_comment(n), self.is_comment(run.start)) {
                (true, _) => self.parts_a_paragraph(n) || !self.about_before(n),
                (false, true) => self.parts_a_paragraph(run.start),
                (false, false) => false,
            };
            if !joined {
                break;
            }
            run.start = n;
        }
        run
    }

    /// `run` with the items under its last one, and from the start of an item
    /// that is not under one left behind.
    pub(crate) fn with_items_under(&self, mut run: Run) -> Run {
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
        let from = |p: usize| self.with_comments(p..p + 1).start..run.start;
        let first = self.without_comments(run).start;
        if self.is_item(first) {
            let depth = self.blocks()[first].depth;
            if self.item_beside(first, false) == Some(p) {
                while self.blocks()[p].depth > depth {
                    p = self.item_beside(p, false)?;
                }
                return (self.blocks()[p].depth == depth).then(|| from(p));
            }
            if depth > 0 {
                return None;
            }
        }
        if self.is_item(p) {
            p = self.rest_of_list(p, false);
        } else if self.goes_round(run)
            && let Some((group, false)) = self.group_end(p)
        {
            p = self.block_index(group.open.start)?;
        }
        Some(from(p))
    }

    /// What `run` goes past on its way down, with all between the two.
    fn unit_after(&self, run: &Run) -> Option<Run> {
        let n = self.movable(run.end, true)?;
        let to = |end: usize| run.end..self.with_comments(end - 1..end).end;
        let Run { start: first, end } = self.without_comments(run);
        let depth = match self.is_item(first) {
            true => self.blocks()[first].depth,
            false => 0,
        };
        if self.is_item(end - 1) && self.item_beside(end - 1, true) == Some(n) {
            let same = self.blocks()[n].depth == depth;
            return same.then(|| to(self.with_items_under(n..n + 1).end));
        }
        if depth > 0 {
            return None;
        }
        let last = match self.is_item(n) {
            true => self.rest_of_list(n, true),
            false => match self.group_end(n) {
                Some((group, true)) if self.goes_round(run) => {
                    self.block_index(group.close.start)?
                }
                _ => n,
            },
        };
        Some(to(last + 1))
    }

    /// Whether `run` goes past a box and not into it, as another box does, and
    /// a page break, which Typst refuses in one.
    fn goes_round(&self, run: &Run) -> bool {
        let mut all = run.clone();
        all.any(|i| self.group_end(i).is_some() || self.is_page_break(i) || self.turn(i).is_some())
    }

    /// `run` without the empty lines at its ends.
    pub(crate) fn trimmed(&self, run: Run) -> Run {
        self.short_of(run, |i| self.blocks()[i].kind == BlockKind::Break)
    }

    /// `run` without the comments at its ends, unless it is only those.
    pub(crate) fn without_comments(&self, run: &Run) -> Run {
        let aside = |i: usize| self.is_comment(i) || self.blocks()[i].kind == BlockKind::Break;
        let rest = self.short_of(run.clone(), aside);
        if rest.is_empty() { run.clone() } else { rest }
    }

    fn short_of(&self, mut run: Run, empty: impl Fn(usize) -> bool) -> Run {
        while run.start < run.end && empty(run.start) {
            run.start += 1;
        }
        while run.start < run.end && empty(run.end - 1) {
            run.end -= 1;
        }
        run
    }

    /// Where the source of `run` is, short of the line end that closes it.
    pub(crate) fn words(&self, run: &Run) -> Range<usize> {
        let start = self.blocks()[run.start].range.start;
        let end = self.blocks()[run.end - 1].range.end;
        start..start + self.source()[start..end].trim_end().len()
    }

    /// What goes between two runs where `gap` was: as it is, unless the
    /// second would then join the first.
    fn apart(&self, above: &Run, below: &Run, gap: &str) -> String {
        let last = above.end - 1;
        let first = self.without_comments(below).start;
        let lines = gap.matches('\n').count();
        let one_will_do = self.blocks()[last].kind == BlockKind::Comment
            || matches!(self.blocks()[last].kind, BlockKind::Heading(_))
            || self.is_item(last) && self.is_item(first);
        if lines >= 2 || lines == 1 && one_will_do {
            gap.to_string()
        } else {
            "\n\n".into()
        }
    }

    /// Checks that `patch` leaves every block whole, in another order.
    pub(crate) fn same_blocks_after(&self, patch: &Patch) -> Result<(), EditError> {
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
