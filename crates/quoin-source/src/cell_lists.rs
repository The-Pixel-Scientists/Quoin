// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lists and headings within the cells of a table (issues #441 and #538). They
//! are no blocks of the document, so what Return, Backspace and a typed `-` do
//! in them is here. A heading is an item too, with `=` for its sign.

use std::ops::Range;

use typst_syntax::{LinkedNode, Side, SyntaxKind};

use crate::steps::is_cell;
use crate::{BlockKind, Document, EditError, Patch, mark_at_start, signs, ticks};

const SPACES: [char; 2] = [' ', '\t'];

pub(crate) fn is_list_item(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::ListItem | SyntaxKind::EnumItem | SyntaxKind::Heading
    )
}

/// How long the sign of the item that starts at `start` is, with one space
/// and the box to tick after it. `marker` is how long it is alone.
pub(crate) fn inner_sign(source: &str, start: usize, marker: usize) -> Range<usize> {
    let after = &source[start + marker..];
    let space = usize::from(after.starts_with(SPACES));
    let line = after[space..].split(['\n', '\r', ']']).next();
    let boxed = line
        .filter(|_| space > 0 && source[start..].starts_with('-'))
        .and_then(ticks::boxed)
        .map_or(0, |(_, len)| len);
    start..start + marker + space + boxed
}

/// An item of a list in brackets.
struct Inner<'a> {
    node: LinkedNode<'a>,
    /// Its sign, with the space after it.
    sign: Range<usize>,
    /// Where its own words end, before the items in it.
    end: usize,
}

impl Document {
    /// The item in brackets whose own words `at` is in, or right after.
    fn inner_item(&self, at: usize) -> Option<Inner<'_>> {
        let typed = self.source()[..at].trim_end_matches(SPACES).len();
        [at, typed]
            .iter()
            .find_map(|&from| self.item_from(from, at))
    }

    fn item_from(&self, from: usize, at: usize) -> Option<Inner<'_>> {
        let s = self.source();
        let root = LinkedNode::new(self.syntax());
        let mut node = root.leaf_at(from, Side::Before)?;
        while !is_list_item(node.kind()) {
            if is_cell(&node) || node.kind() == SyntaxKind::TermItem {
                return None;
            }
            node = node.parent()?.clone();
        }
        std::iter::successors(Some(&node), |n| n.parent())
            .find(|n| n.kind() == SyntaxKind::ContentBlock)?;
        let marker = node.children().next()?.range().len();
        let sign = inner_sign(s, node.offset(), marker);
        let body = node.children().rfind(|n| n.kind() == SyntaxKind::Markup);
        let nested = body.and_then(|b| b.children().find(|n| is_list_item(n.kind())));
        let end = nested.map_or(node.range().end, |n| n.offset());
        let end = (node.offset() + s[node.offset()..end].trim_end().len()).max(sign.end);
        let within =
            sign.end <= at && (at <= end || s.get(end..at)?.chars().all(|c| SPACES.contains(&c)));
        within.then_some(Inner { node, sign, end })
    }

    /// Where the words after `item` start, if they are neither an item nor a
    /// heading.
    fn under(&self, item: &Inner) -> Option<usize> {
        let end = item.node.range().end;
        let after = item.node.parent()?.children();
        let gap = |n: &LinkedNode| matches!(n.kind(), SyntaxKind::Space | SyntaxKind::Parbreak);
        let next = after.filter(|n| n.offset() >= end).find(|n| !gap(n))?;
        (!is_list_item(next.kind())).then(|| next.offset())
    }

    /// The spaces a line starts with whose item goes on from what starts at
    /// `start`: no further in than that is, or it would be an item in it.
    fn in_line_with(&self, start: usize) -> String {
        let line = &self.source()[..start];
        let line = &line[line.rfind('\n').map_or(0, |i| i + 1)..];
        let lead = &line[..line.len() - line.trim_start_matches(SPACES).len()];
        let room = (line.chars().count() - lead.chars().count()).min(2);
        format!("{lead}{}", " ".repeat(room))
    }

    /// Patch for Return at `at` in a cell, and where the writing goes on: the
    /// next item of a list, the end of one on an empty item, or a new line.
    pub fn return_in_cell(&self, at: usize) -> Result<(Patch, usize), EditError> {
        self.block_for_words(at)?;
        let Some(item) = self.inner_item(at) else {
            let patch = self.break_line(at)?;
            let caret = patch.range.start + patch.text.len();
            return Ok((patch, caret));
        };
        let s = self.source();
        if s[item.sign.end..item.end].trim().is_empty() {
            return Ok(self.out_of_list(&item));
        }
        let is_heading = item.node.kind() == SyntaxKind::Heading;
        let (to, closes, opens) = self.split_lines(at, false);
        let start = item.sign.end.max(s[..to].trim_end_matches(SPACES).len());
        let end = s.len() - s[to..].trim_start_matches(SPACES).len();
        let rest = &s[end..item.end.max(end)];
        let kept = mark_at_start(rest)
            .filter(|_| opens.is_empty())
            .map_or(String::new(), |at| format!("{}\\", &rest[..at]));
        let line = self.in_line_with(item.node.offset());
        let text = match is_heading {
            true => format!("{closes}\n\n{line}{opens}"),
            false => format!("{closes}\n{line}{}{opens}", self.next_sign(&item.sign)),
        };
        let caret = start + text.len();
        // The words under a heading are where the writing would go on, so an
        // empty line stands before them.
        let under = self.under(&item).filter(|_| is_heading && rest.is_empty());
        if let Some(under) = under {
            return Ok((put(start..under, text + "\\ "), caret));
        }
        let range = start..end + kept.len().saturating_sub(1);
        Ok((put(range, text + &kept), caret))
    }

    /// Patch to take the item of a list in brackets at `at` out of the list
    /// it is in, and where the writing goes on.
    pub fn leave_list(&self, at: usize) -> Result<(Patch, usize), EditError> {
        self.block_for_words(at)?;
        let item = self.inner_item(at).ok_or(EditError::WrongKind)?;
        Ok(self.out_of_list(&item))
    }

    fn out_of_list(&self, item: &Inner) -> (Patch, usize) {
        let s = self.source();
        let start = item.node.offset();
        let lead = s[..start].trim_end_matches(SPACES).len();
        let own_line = s[..lead].ends_with('\n');
        let around = item.node.parent().and_then(|body| body.parent());
        if item.node.kind() == SyntaxKind::Heading {
            return self.out_of_heading(item);
        }
        let (range, text) = match around.filter(|n| is_list_item(n.kind())) {
            // Out a level.
            Some(outer) if own_line => {
                let marker = outer.children().next().map_or(0, |n| n.range().len());
                let sign = self.next_sign(&inner_sign(s, outer.offset(), marker));
                let line = self.in_line_with(outer.offset());
                (lead..item.sign.end, format!("{line}{sign}"))
            }
            Some(_) => (start..item.sign.end, String::new()),
            None => {
                let before = s[..start].trim_end().len();
                match s[..before].ends_with('[') {
                    true => (start..item.sign.end, String::new()),
                    false => {
                        let line = self.in_line_with(start);
                        (before..item.sign.end, format!("\n\n{line}"))
                    }
                }
            }
        };
        let caret = range.start + text.len();
        (put(range, text), caret)
    }

    /// The same for a heading, whose words stay apart from those on the next
    /// line without a sign too.
    fn out_of_heading(&self, item: &Inner) -> (Patch, usize) {
        let s = self.source();
        let start = item.node.offset();
        let mut from = start;
        let mut text = String::new();
        let line = self.in_line_with(start);
        let before = s[..start].trim_end().len();
        if !s[..before].ends_with('[') && !s[before..start].contains("\n\n") {
            from = before;
            text = format!("\n\n{line}");
        }
        let caret = from + text.len();
        let end = item.node.range().end;
        let rest = &s[end..];
        let gap = &rest[..rest.len() - rest.trim_start().len()];
        let near = gap.matches('\n').count() == 1 && !rest.trim_start().starts_with(']');
        if !near {
            return (put(from..item.sign.end, text), caret);
        }
        let words = &s[item.sign.end..end];
        (put(from..end, format!("{text}{words}\n")), caret)
    }

    /// The sign of the item after the one whose sign is at `sign`.
    fn next_sign(&self, sign: &Range<usize>) -> String {
        let sign = &self.source()[sign.clone()];
        match sign.starts_with('-') {
            true if sign.contains(ticks::BOXES) => ticks::sign(false),
            true => "- ".into(),
            false => "+ ".into(),
        }
    }

    /// What keeps words written at `at` apart from the item of a list in
    /// brackets that starts there. `None` where none does.
    pub fn own_line(&self, at: usize) -> Option<String> {
        let root = LinkedNode::new(self.syntax());
        let marker = root.leaf_at(at, Side::After)?;
        let starts = matches!(
            marker.kind(),
            SyntaxKind::ListMarker | SyntaxKind::EnumMarker | SyntaxKind::HeadingMarker
        );
        if !starts || marker.offset() != at {
            return None;
        }
        std::iter::successors(Some(&marker), |n| n.parent())
            .find(|n| n.kind() == SyntaxKind::ContentBlock)?;
        Some(format!("\n{}", self.in_line_with(at)))
    }

    /// Whether `at` is right after the sign of an item in brackets, or only
    /// after figures that follow it, and whether a space is still missing.
    pub(crate) fn starts_inner_item(&self, at: usize) -> Option<bool> {
        let item = self.inner_item(at)?;
        let s = self.source();
        let figures = s.get(item.sign.end..at)?;
        let bare = !s[item.sign.clone()].ends_with(SPACES);
        (figures.bytes().all(|c| c.is_ascii_digit())).then_some(bare && figures.is_empty())
    }

    /// What a space typed at `at` in a cell makes of the signs that the line
    /// there starts with, as [`Document::signs`] has it for a paragraph.
    pub(crate) fn signs_in_cell(&self, at: usize) -> Option<Patch> {
        let s = self.source();
        let root = LinkedNode::new(self.syntax());
        let words = root.leaf_at(at, Side::Before)?.parent()?.clone();
        let cell = words.parent().filter(|n| is_cell(n))?;
        let ends = |n: &LinkedNode| match n.kind() {
            SyntaxKind::Linebreak | SyntaxKind::Parbreak => true,
            // After a list there are no words on its last line.
            SyntaxKind::Space => n.prev_sibling_kind().is_some_and(is_list_item),
            _ => false,
        };
        let kids: Vec<_> = words.children().filter(ends).collect();
        // Only its first line would go in the list.
        let next = kids.iter().find(|n| n.offset() >= at);
        if next.is_some_and(|n| n.kind() == SyntaxKind::Linebreak) {
            return None;
        }
        let gap = kids.iter().rfind(|n| n.range().end <= at);
        let start = gap.map_or(cell.offset() + 1, |n| n.range().end);
        let typed = s.get(start..at)?;
        let start = start + typed.len() - typed.trim_start().len();
        let typed = typed.trim_start();
        // Other ways to count are for lists of the document's own.
        if typed.ends_with(')') && typed.replace('\\', "") != "1)" {
            return None;
        }
        let (all, sign) = signs(typed, true)?;
        if all != typed.len() || sign.starts_with('=') || typed.is_empty() {
            return None;
        }
        Some(match gap.filter(|n| n.kind() == SyntaxKind::Linebreak) {
            None => put(start..at, sign),
            Some(gap) => {
                let before = s[..gap.offset()].trim_end_matches(SPACES).len();
                let line = self.in_line_with(start);
                match s[..before].ends_with('[') {
                    true => put(gap.offset()..at, sign),
                    false => put(before..at, format!("\n{line}{sign}")),
                }
            }
        })
    }
}

/// A line of the words in a cell.
struct Line {
    /// The whole of it, with the sign of an item.
    range: Range<usize>,
    /// Where its words start.
    words: usize,
    item: bool,
    /// Another list is in it.
    holds: bool,
}

impl Document {
    /// Patch that makes items of the lines of a cell that `range` touches, or
    /// lines of the items there, and where `range` then is. Each item starts
    /// with `kind`; without one they are no list.
    pub fn list_in_cell(
        &self,
        range: Range<usize>,
        kind: Option<&BlockKind>,
    ) -> Result<(Patch, Range<usize>), EditError> {
        self.block_for_words(range.start)?;
        let sign = match kind {
            None => "",
            Some(BlockKind::ListItem) => "- ",
            Some(BlockKind::EnumItem) => "+ ",
            Some(BlockKind::Heading(level @ 1..=6)) => &"====== "[6 - usize::from(*level)..],
            Some(_) => return Err(EditError::WrongKind),
        };
        let s = self.source();
        // An item in another changes on its own.
        let within = |n: &LinkedNode| {
            let around = n.parent().and_then(|body| body.parent());
            around.is_some_and(|n| is_list_item(n.kind()))
        };
        let inner = self.inner_item(range.start);
        if let Some(item) = inner.filter(|i| range.end <= i.end && within(&i.node)) {
            let (patch, words) = match kind {
                None => self.out_of_list(&item),
                Some(_) => (
                    put(item.sign.clone(), sign.into()),
                    item.sign.start + sign.len(),
                ),
            };
            let now = |at: usize| words + at - item.sign.end;
            return Ok((patch, now(range.start)..now(range.end)));
        }
        let lines = self
            .lines_in_cell(range.start)
            .ok_or(EditError::WrongKind)?;
        // A selection that only touches the edge of a line has nothing in it.
        let touched = |l: &Line| match range.is_empty() || l.range.is_empty() {
            true => l.range.start <= range.end && range.start <= l.range.end,
            false => l.range.start < range.end && range.start < l.range.end,
        };
        let first = lines.iter().position(touched);
        let last = lines.iter().rposition(touched);
        let (Some(first), Some(last)) = (first, last) else {
            return Err(EditError::WrongKind);
        };
        // An empty line among them is no item, unless it is all there is.
        let chosen: Vec<&Line> = lines[first..=last]
            .iter()
            .filter(|l| first == last || !l.range.is_empty())
            .collect();
        let (Some(one), Some(end)) = (chosen.first(), lines[..=last].last()) else {
            return Err(EditError::WrongKind);
        };
        let indent = self.in_line_with(one.range.start);
        let item = kind.is_some();
        let gap = |above: bool, holds: bool, below: bool| match (above, below) {
            (_, true) => format!("\n{indent}"),
            (true, false) => format!("\n\n{indent}"),
            _ if holds => format!("\n\n{indent}"),
            (false, false) => " \\ ".into(),
        };
        let above = first.checked_sub(1).map(|i| &lines[i]);
        let start = above.map_or(one.range.start, |l| l.range.end);
        let mut text = above.map_or(String::new(), |l| gap(l.item, l.holds, item));
        let mut now = [start, start];
        for (n, line) in chosen.iter().enumerate() {
            if n > 0 {
                text.push_str(&gap(item, chosen[n - 1].holds, item));
            }
            text.push_str(sign);
            let words = &s[line.words..line.range.end];
            for (at, now) in [range.start, range.end].iter().zip(&mut now) {
                if *at >= line.range.start {
                    let within = at.clamp(&line.words, &line.range.end) - line.words;
                    *now = start + text.len() + within;
                }
            }
            // What a line that is no item starts with could make it one.
            match mark_at_start(words) {
                Some(at) => text.push_str(&format!("{}\\{}", &words[..at], &words[at..])),
                None => text.push_str(words),
            }
        }
        let mut to = end.range.end;
        if let Some(below) = lines.get(last + 1) {
            text.push_str(&gap(item, end.holds, below.item));
            to = below.range.start;
        }
        Ok((put(start..to, text), now[0]..now[1].max(now[0])))
    }

    /// The lines of the cell that `at` is in.
    fn lines_in_cell(&self, at: usize) -> Option<Vec<Line>> {
        let s = self.source();
        let root = LinkedNode::new(self.syntax());
        let mut cell = root.leaf_at(at, Side::Before)?;
        while cell.kind() != SyntaxKind::ContentBlock || !is_cell(&cell) || cell.offset() >= at {
            cell = cell.parent()?.clone();
        }
        let body = cell.children().find(|n| n.kind() == SyntaxKind::Markup);
        let kids: Vec<_> = body.iter().flat_map(|b| b.children()).collect();
        let inside = cell.offset() + 1..cell.range().end - 1;
        let mut lines = Vec::new();
        let mut start = inside.start;
        let words = |from: usize, to: usize| {
            let held = &s[from..to];
            let start = from + held.len() - held.trim_start().len();
            Line {
                range: start.min(to)..(from + held.trim_end().len()).max(start.min(to)),
                words: start.min(to),
                item: false,
                holds: false,
            }
        };
        for kid in &kids {
            let of = kid.range();
            match kid.kind() {
                SyntaxKind::Linebreak | SyntaxKind::Parbreak => {
                    // Only what ends a list, or the cell, has no words before it.
                    let line = words(start, of.start);
                    let first = start == inside.start && kid.kind() == SyntaxKind::Parbreak;
                    let after = lines.last().is_some_and(|l: &Line| l.item);
                    if !line.range.is_empty() || !(first || after) {
                        lines.push(line);
                    }
                    start = of.end;
                }
                kind if is_list_item(kind) => {
                    let line = words(start, of.start);
                    if !line.range.is_empty() {
                        lines.push(line);
                    }
                    let marker = kid.children().next()?.range().len();
                    let sign = inner_sign(s, of.start, marker);
                    let nested = |n: &LinkedNode| is_list_item(n.kind());
                    let body = kid.children().rfind(|n| n.kind() == SyntaxKind::Markup);
                    lines.push(Line {
                        range: of.start..of.end.max(sign.end),
                        words: sign.end,
                        item: true,
                        holds: body.is_some_and(|b| b.children().any(|n| nested(&n))),
                    });
                    start = of.end.max(sign.end);
                }
                _ => {}
            }
        }
        let line = words(start, inside.end);
        if !line.range.is_empty() || lines.is_empty() {
            lines.push(line);
        }
        Some(lines)
    }
}

fn put(range: Range<usize>, text: String) -> Patch {
    Patch { range, text }
}
