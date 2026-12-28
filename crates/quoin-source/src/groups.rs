// SPDX-License-Identifier: AGPL-3.0-or-later
//! One box round several blocks (issue #454), as the call of a paragraph
//! style that holds them, each end on a line of its own:
//!
//! ```typ
//! #boxed[
//!
//! == What you need
//!
//! - A map
//!
//! ]
//! ```
//!
//! The two ends are locked blocks, and what is between them is ordinary
//! blocks, written and changed like the rest. An edit that would take one end
//! and leave the other is refused, as any that changes a locked block is.
//!
//! What is kept on one page (issue #455) is the same, with Typst's own block
//! in place of a style: `#block(breakable: false)[`. So is a part of the page
//! in columns (issue #501): `#columns(2, gutter: 2em)[`.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind, SyntaxNode};

use crate::title::TITLE;
use crate::{Block, BlockKind, Config, Document, EditError, Patch, callee_name};

/// What stands for a style in what is kept on one page. No style can be
/// called this.
pub const TOGETHER: &str = "block";
/// How that starts.
pub const KEPT: &str = "block(breakable: false)";
/// What stands for a style in two and in three columns.
pub const COLUMNS: [&str; 2] = ["columns(2)", "columns(3)"];
const COLUMN_CALLS: [&str; 2] = ["columns(2, gutter: 2em)", "columns(3, gutter: 2em)"];

/// Has what is to stay on one page go on over the pages when it is higher
/// than one, where Typst would have it run off the end. `layout` makes a
/// block itself, so without the setting before it the rule would never end.
pub const TOGETHER_FITS: &str = "#show block.where(breakable: false): it => { set block(breakable: true); layout(size => if measure(width: size.width, it).height > size.height { it.body } else { it }) }\n";

/// Has columns come out even, where Typst would fill the first to the foot of
/// the page: it looks for the least height that holds all of it. They stay as
/// they are when a break in them says where the next one starts, or when they
/// take much of a page. The gap in the columns it makes is said in points, so
/// that the rule is not for those.
pub const EVEN_COLUMNS: &str = "#show columns.where(gutter: 2em): it => layout(size => { let gap = 2em.to-absolute(); let n = it.count; let all = columns(n, gutter: gap, it.body); if it.body.at(\"children\", default: ()).any(c => c.func() == colbreak) { return all }; let high = measure(width: (size.width - gap * (n - 1)) / n, it.body).height / n; let fits = range(80).map(i => high + i * 1pt).find(h => h < size.height * 60% and measure(width: size.width, height: h, all).height < h); if fits == none { all } else { block(height: fits, breakable: false, all) } })\n";

/// Typst's own calls that go round blocks, and what stands for each.
const TYPSTS: [(&str, &str); 3] = [
    (TOGETHER, KEPT),
    (COLUMNS[0], COLUMN_CALLS[0]),
    (COLUMNS[1], COLUMN_CALLS[1]),
];

/// What `#` and `[` have between them for the style `name`.
pub fn round_blocks(name: &str) -> &str {
    let own = TYPSTS.iter().find(|(own, _)| *own == name);
    own.map_or(name, |(_, call)| call)
}

/// What stands for the style in the call that starts with `said`, if it is
/// one of Typst's own.
fn typsts(said: &str) -> Option<&'static str> {
    let own = TYPSTS.iter().find(|(_, call)| *call == said);
    own.map(|(name, _)| *name)
}

/// A box round several blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    /// The paragraph style, [`TOGETHER`] or one of [`COLUMNS`].
    pub(crate) name: String,
    /// `#boxed[`.
    pub(crate) open: Range<usize>,
    /// `]`.
    pub(crate) close: Range<usize>,
}

impl Group {
    /// The box that `call` makes, with its ends.
    pub(crate) fn new(call: &SyntaxNode, open: Range<usize>, close: Range<usize>) -> Self {
        let said = call.full_text();
        let name = said
            .split_once('[')
            .and_then(|(said, _)| typsts(said))
            .map(str::to_string)
            .or_else(|| call.children().next().and_then(callee_name));
        Self {
            name: name.unwrap_or_default(),
            open,
            close,
        }
    }

    fn whole(&self) -> Range<usize> {
        self.open.start..self.close.end
    }

    fn inside(&self) -> Range<usize> {
        self.open.end..self.close.start
    }
}

/// What the call `node` holds, and how far into it that is, where it is a box
/// round blocks: `boxed[..]` with nothing else on the lines of its brackets.
pub(crate) fn held<'a>(node: &'a SyntaxNode, config: &Config) -> Option<(&'a SyntaxNode, usize)> {
    if node.kind() != SyntaxKind::FuncCall {
        return None;
    }
    let mut parts = node.children();
    let (callee, args, None) = (parts.next()?, parts.next()?, parts.next()) else {
        return None;
    };
    let name = callee_name(callee)?;
    let own =
        config.paragraph_styles.contains(&name) && !config.prompts.contains(&name) && name != TITLE;
    let content = args.children().next_back()?;
    let before = callee.len() + args.len() - content.len();
    let said = node.full_text();
    let said = &said[..before];
    if typsts(said).is_none() && !(own && said == name) {
        return None;
    }
    if content.kind() != SyntaxKind::ContentBlock {
        return None;
    }
    let markup = content
        .children()
        .find(|c| c.kind() == SyntaxKind::Markup)?;
    let ends = [markup.children().next(), markup.children().next_back()];
    let ends = ends.iter().all(|n| n.is_some_and(is_line_end));
    ends.then(|| (markup, before + 1))
}

/// Whether the line ends at `node`.
pub(crate) fn is_line_end(node: &SyntaxNode) -> bool {
    matches!(node.kind(), SyntaxKind::Space | SyntaxKind::Parbreak)
        && node.leaf_text().contains('\n')
}

impl Document {
    /// The nodes that stand on their own, those in a box in place of the call
    /// that makes it.
    pub(crate) fn tops(&self) -> impl Iterator<Item = LinkedNode<'_>> {
        let mut stack = vec![LinkedNode::new(self.src.root()).children()];
        std::iter::from_fn(move || {
            loop {
                let Some(node) = stack.last_mut()?.next() else {
                    stack.pop();
                    continue;
                };
                let start = node.offset().wrapping_sub(1);
                let boxed = node.kind() == SyntaxKind::FuncCall
                    && self.groups.iter().any(|g| g.open.start == start);
                if !boxed {
                    return Some(node);
                }
                let args = node.children().next_back()?;
                let content = args.children().next_back()?;
                let markup = content
                    .children()
                    .find(|c| c.kind() == SyntaxKind::Markup)?;
                stack.push(markup.children());
            }
        })
    }

    /// The block that starts at `at`.
    pub(crate) fn block_index(&self, at: usize) -> Option<usize> {
        self.blocks.iter().position(|b| b.range.start == at)
    }

    /// Where the innermost box that `block` is in starts, if it is in one.
    pub(crate) fn boxes_around(&self, block: usize) -> Option<usize> {
        let at = self.blocks.get(block)?.range.start;
        self.group_at(at).map(|g| g.open.start)
    }

    /// The innermost box that `at` is in.
    pub(crate) fn group_at(&self, at: usize) -> Option<&Group> {
        let holds = |g: &&Group| g.open.end <= at && at <= g.close.start;
        self.groups.iter().filter(holds).max_by_key(|g| g.open.end)
    }

    /// `at`, or where the last words in a box end when `at` is at its `]`:
    /// nothing can be written there.
    pub fn into_box(&self, at: usize) -> usize {
        let ends = |at| move |g: &&Group| g.close.start <= at && at <= g.close.end;
        let mut at = at;
        while let Some(group) = self.groups.iter().find(ends(at)) {
            at = self.source()[..group.close.start].trim_end().len();
        }
        at
    }

    /// The box that `block` is an end of, and whether it is the first.
    pub(crate) fn group_end(&self, block: usize) -> Option<(&Group, bool)> {
        let b = self.blocks.get(block)?;
        if b.kind != BlockKind::Locked {
            return None;
        }
        let ends = |g: &Group| [g.open.start, g.close.start].contains(&b.range.start);
        let group = self.groups.iter().find(|g| ends(g))?;
        Some((group, group.open.start == b.range.start))
    }

    /// The blocks between the ends of the box that `block` is in, or all.
    pub(crate) fn blocks_around(&self, block: usize) -> Range<usize> {
        let at = self.blocks.get(block).map_or(0, |b| b.range.start);
        let Some(group) = self.group_at(at).filter(|g| g.close.start != at) else {
            return 0..self.blocks.len();
        };
        let first = |at: usize| self.blocks.partition_point(|b| b.range.start < at);
        first(group.open.end)..first(group.close.start)
    }

    /// How many blocks in a box are ones that Typst refuses there, or that
    /// hold for the whole document: a page break, or a rule for the page.
    pub fn misplaced(&self) -> usize {
        if self.groups.is_empty() {
            return 0;
        }
        let of_page = |i: &usize| {
            let code = || &self.source()[self.blocks[*i].range.clone()];
            self.is_page_break(*i) || code().starts_with("#set page(")
        };
        let inside = |i: &usize| self.group_at(self.blocks[*i].range.start).is_some();
        let all = (0..self.blocks.len()).filter(of_page);
        all.filter(inside).count()
    }

    /// Whether `after` still has each box that `patch` did not take away as a
    /// whole.
    pub(crate) fn keeps_boxes(&self, patch: &Patch, after: &Self) -> bool {
        let gone = |g: &&Group| patch.range.start <= g.open.start && g.close.end <= patch.range.end;
        after.groups.len() + self.groups.iter().filter(gone).count() >= self.groups.len()
    }

    /// `first..=last` made longer, so that it holds both ends of each box it
    /// has one of.
    pub(crate) fn whole_groups(&self, first: usize, last: usize) -> (usize, usize) {
        let (Some(from), Some(to)) = (self.blocks.get(first), self.blocks.get(last)) else {
            return (first, last);
        };
        let mut range = from.range.start..to.range.end;
        // From the outermost, so that one pass is enough.
        for g in &self.groups {
            let (whole, inside) = (g.whole(), g.inside());
            let apart = range.end <= whole.start || whole.end <= range.start;
            let within = inside.start <= range.start && range.end <= inside.end;
            if !apart && !within {
                range = range.start.min(whole.start)..range.end.max(whole.end);
            }
        }
        let first = self.blocks.partition_point(|b| b.range.end <= range.start);
        let last = self.blocks.partition_point(|b| b.range.start < range.end);
        (first, last.saturating_sub(1))
    }

    fn can_be(&self, style: &str) -> Result<(), EditError> {
        let typsts = TYPSTS.iter().any(|(own, _)| *own == style);
        match typsts || self.config.paragraph_styles.iter().any(|s| s == style) {
            true => Ok(()),
            false => Err(EditError::UnknownStyle),
        }
    }

    /// How many times blocks are kept on one page, or in columns.
    pub fn together(&self) -> usize {
        let typsts = |g: &&Group| TYPSTS.iter().any(|(own, _)| *own == g.name);
        self.groups.iter().filter(typsts).count()
    }

    /// Patch to add a rule that what is kept on one page or in columns needs,
    /// where the document does not have it yet: that the first goes on when it
    /// is higher than a page, and that the others come out even.
    pub fn together_fits(&self) -> Option<Patch> {
        let uses = |names: &[&str]| self.groups.iter().any(|g| names.contains(&&*g.name));
        let rules = [
            (uses(&[TOGETHER]), TOGETHER_FITS),
            (uses(&COLUMNS), EVEN_COLUMNS),
        ];
        let missing = |rule: &str| !self.source().contains(rule.trim_end());
        let (_, rule) = rules
            .into_iter()
            .find(|(any, rule)| *any && missing(rule))?;
        Some(self.settings_patch(rule.to_string()))
    }

    /// Whether blocks from `first` to `last` are in columns, or some of them
    /// are.
    fn has_columns(&self, first: usize, last: usize) -> bool {
        let range = self.blocks[first].range.start..self.blocks[last].range.end;
        let columns = self.groups.iter().filter(|g| COLUMNS.contains(&&*g.name));
        let mut wholes = columns.map(Group::whole);
        wholes.any(|w| w.start < range.end && range.start < w.end)
    }

    /// Patch to put one box in the style `style` round the blocks `first` to
    /// `last`. A box that they have one end of goes into it whole.
    fn group_blocks(&self, first: usize, last: usize, style: &str) -> Result<Patch, EditError> {
        let last = last.min(self.blocks.len().saturating_sub(1));
        if first > last {
            return Err(EditError::OutOfBounds);
        }
        self.can_be(style)?;
        let (mut first, mut last) = self.whole_groups(first, last);
        let empty = |i: usize| self.blocks[i].kind == BlockKind::Break;
        while first < last && empty(first) {
            first += 1;
        }
        while last > first && empty(last) {
            last -= 1;
        }
        // An item goes with those under it and what it is itself under.
        while self.blocks[first].depth > 0
            && let Some(above) = (0..first).rev().find(|i| !empty(*i))
        {
            first = above;
        }
        while let Some(next) = (last + 1..self.blocks.len()).find(|i| !empty(*i))
            && self.blocks[next].depth > 0
        {
            last = next;
        }
        let blocks = &self.blocks[first..=last];
        if blocks.iter().all(|b| b.kind == BlockKind::Break) {
            return Err(EditError::WrongKind);
        }
        if COLUMNS.contains(&style) && self.has_columns(first, last) {
            return Err(EditError::WrongKind);
        }
        // Typst refuses a page break in anything, and a rule would then only
        // hold for the box.
        let stays = |i: usize| {
            self.group_end(i).is_none()
                && (self.is_page_break(i) || self.turn(i).is_some() || self.stays(&self.blocks[i]))
        };
        if (first..=last).any(stays) {
            return Err(EditError::Locked);
        }
        let s = self.source();
        let start = blocks[0].range.start;
        let words = s[start..self.blocks[last].range.end].trim_end();
        let range = start..start + words.len();
        // One whole style, taken in with the others, would be a box in a box.
        let mut inside = String::new();
        let mut at = start;
        for i in first..=last {
            if let Some(call) = self.paragraph_call(i).filter(|c| c.name == style) {
                inside.push_str(&s[at..call.call.start]);
                inside.push_str(s[call.body].trim());
                at = call.call.end;
            }
        }
        inside.push_str(&s[at..range.end]);
        let open = format!("#{}[\n\n", round_blocks(style));
        let text = format!("{open}{inside}\n\n]");
        Ok(Patch { range, text })
    }

    /// Patch to put the blocks `first` to `last` in one box in `style`, give
    /// the box `first` is an end of that style, or take off the one it is in.
    /// Apply it with [`Document::apply_locked`].
    pub fn set_box(
        &self,
        first: usize,
        last: usize,
        style: Option<&str>,
    ) -> Result<Patch, EditError> {
        match style {
            None => self.ungroup(first),
            Some(style) if first == last && self.group_end(first).is_some() => {
                self.restyle_group(first, style)
            }
            Some(style) => self.group_blocks(first, last, style),
        }
    }

    /// Patch to take off the box that `block` is an end of, or is in, and
    /// leave what it holds.
    fn ungroup(&self, block: usize) -> Result<Patch, EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        let group = match self.group_end(block) {
            Some((group, _)) => group,
            None => self.group_at(b.range.start).ok_or(EditError::WrongKind)?,
        };
        let inside = group.inside();
        let mut text = self.source()[inside.clone()].to_string();
        if COLUMNS.contains(&&*group.name) {
            // Where the page has one column, a break to the next is one to
            // the next page.
            for b in self.blocks.iter().rev() {
                let within = inside.start <= b.range.start && b.range.end <= inside.end;
                if within && self.source()[b.range.clone()].trim() == "#colbreak()" {
                    let before = &text[..b.range.start - inside.start];
                    let from = before.trim_end().len();
                    text.replace_range(from..b.range.end - inside.start, "");
                }
            }
        }
        Ok(Patch {
            range: group.whole(),
            text: text.trim_matches('\n').into(),
        })
    }

    /// Patch to give the box that `block` is an end of, or is in, another
    /// style.
    fn restyle_group(&self, block: usize, style: &str) -> Result<Patch, EditError> {
        self.can_be(style)?;
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        let group = match self.group_end(block) {
            Some((group, _)) => group,
            None => self.group_at(b.range.start).ok_or(EditError::WrongKind)?,
        };
        // Both ends change place with it, so the whole of it is written anew.
        Ok(Patch {
            range: group.whole(),
            text: format!(
                "#{}[{}]",
                round_blocks(style),
                &self.source()[group.inside()]
            ),
        })
    }
}

/// A locked block at `range`.
pub(crate) fn end(range: Range<usize>) -> Block {
    Block {
        kind: BlockKind::Locked,
        range,
        locked: Vec::new(),
        depth: 0,
    }
}
