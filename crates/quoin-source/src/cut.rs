//! Taking words out, from a letter to a selection over many blocks.

use std::ops::Range;

use typst_syntax::{LinkedNode, Side, SyntaxKind};

use crate::{
    APPENDIX, Block, BlockKind, Document, EditError, Patch, is_item, is_setting, joins_call,
    mark_at_start, nothing_but_a_marker, sign_len,
};

/// See [`Document::left_of`].
struct Left {
    range: Range<usize>,
    text: String,
    /// Whether something it cuts through is more than dressed words, such as
    /// a quotation or a table.
    block: bool,
}

impl Left {
    fn holds(&self, r: &Range<usize>) -> bool {
        self.range.start <= r.start && r.end <= self.range.end
    }
}

/// How what has lines of its own starts, which no words go in front of.
const OWN_LINE: [&str; 7] = [
    "```", "$ ", "#figure(", "#image(", "#table(", "#grid(", "#quote(",
];

impl Document {
    /// Patch to delete `range`. What holds words on only one side of it, such
    /// as bold or a quotation, still holds the rest of them.
    pub fn delete_range(&self, range: Range<usize>) -> Result<Patch, EditError> {
        if let Some(patch) = self.take_from_item(&range) {
            return Ok(patch);
        }
        let range = match range.is_empty() {
            true => range,
            false => self.words_after(range.start)..range.end,
        };
        let mut patch = self.cut_out(range)?;
        if patch.text.is_empty()
            && let Some(end) = self.name_after(&patch.range)
        {
            patch.range.end = end;
        }
        let (before, rest) = self.source().split_at(patch.range.start);
        let rest = &rest[patch.range.len()..];
        // An item in a cell whose words before it went stays on its own line.
        if patch.text.is_empty()
            && !patch.range.is_empty()
            && !before.trim_end_matches([' ', '\t']).ends_with(['[', '\n'])
            && let Some(line) = self.own_line(patch.range.end)
        {
            patch.text = line;
            return Ok(patch);
        }
        let ends = |b: &Block| b.range.end >= before.len() && b.range.start < before.len();
        // The signs of a heading or an item, and the backslash of a line
        // break, need a space before the words that now follow them.
        let signs = self.blocks.iter().find(|b| ends(b)).is_some_and(|b| {
            let signs = &before[b.range.start..];
            let made = matches!(b.kind, BlockKind::Heading(_)) || is_item(&b.kind);
            made && signs.chars().all(|c| "=-+.0123456789".contains(c))
        });
        let breaks = LinkedNode::new(self.syntax())
            .leaf_at(before.len(), Side::Before)
            .is_some_and(|n| n.kind() == SyntaxKind::Linebreak && n.range().end == before.len());
        if (signs || breaks)
            && patch.text.is_empty()
            && !rest.is_empty()
            && !rest.starts_with(char::is_whitespace)
        {
            patch.text.push(' ');
        }
        // A bracket right after a call would be one more argument of it, unless
        // it is one of its own that is left.
        let next = format!("{}{rest}", patch.text);
        let own = patch.text.starts_with(['[', ';']);
        if !own && joins_call(&next) && self.call_ends_at(before.len()) {
            patch.text.insert(0, ';');
        }
        // So would a letter that now follows the full stop after a call.
        let stop = before.len().saturating_sub(1);
        if before.ends_with('.') && joins_call(&format!(".{next}")) && self.call_ends_at(stop) {
            patch.range.start = stop;
            patch.text.insert_str(0, ";.");
        }
        Ok(patch)
    }

    /// Where the words start that a selection from `at` takes: after the
    /// bracket, where it begins at that of a title or of centred words.
    pub fn words_after(&self, at: usize) -> usize {
        let root = LinkedNode::new(self.syntax());
        let opens = root.leaf_at(at, Side::After).is_some_and(|n| {
            n.kind() == SyntaxKind::LeftBracket
                && n.range().start == at
                && n.parent_kind() == Some(SyntaxKind::ContentBlock)
        });
        at + usize::from(opens)
    }

    /// The end of the label of the figure or other call that `range` ends
    /// with, if it takes all of that and not the label.
    fn name_after(&self, range: &Range<usize>) -> Option<usize> {
        let s = self.source();
        let gone = range.start + s[range.clone()].trim_end().len();
        let root = LinkedNode::new(self.syntax());
        let call = std::iter::successors(root.leaf_at(gone, Side::Before), |n| n.parent().cloned())
            .take_while(|n| n.range().end == gone)
            .find(|n| n.kind() == SyntaxKind::FuncCall)?;
        let mut next = call.next_sibling()?;
        if next.kind() == SyntaxKind::Space {
            next = next.next_sibling()?;
        }
        let its = next.kind() == SyntaxKind::Label && next.range().end > range.end;
        (its && call.range().start >= range.start).then(|| next.range().end)
    }

    fn cut_out(&self, range: Range<usize>) -> Result<Patch, EditError> {
        let (range, closes, opens) = self.crossing_dress(range);
        let range = match closes.is_empty() && opens.is_empty() {
            true => self.with_empty_dress(range),
            false => range,
        };
        let touches = |b: &Block| b.range.start < range.end && b.range.end > range.start;
        let first = self.blocks.iter().position(touches);
        let last = self.blocks.iter().rposition(touches);
        if let (Some(first), Some(last)) = (first, last)
            && first < last
        {
            if closes.is_empty()
                && opens.is_empty()
                && let Some(made) = self.across_styled(&range, first, last)
            {
                return Ok(made);
            }
            let made = self.delete_across(range, &self.blocks[first], &self.blocks[last])?;
            return Ok(self.with_its_label(made, first, last));
        }
        let end = self.owned_block_for(&range)?.range.end;
        let left = self.left_of(&range);
        if left.text.is_empty() {
            return Ok(self.keeping_words(range, end));
        }
        if self.source()[range.clone()] == left.text {
            // Nothing but the markup itself.
            return Err(EditError::BreaksSyntax);
        }
        let text = format!("{}{}", left.text, self.end_of_call(&left, range.end));
        Ok(Patch { range, text })
    }

    /// Patch to delete `range`, from words in block `first` to words in block
    /// `last`, where one of the two has a style: what is left of both is one
    /// paragraph with the style of the first, or of the last where nothing
    /// is left of the first (issue #435). `None` where that is not all.
    fn across_styled(&self, range: &Range<usize>, first: usize, last: usize) -> Option<Patch> {
        let s = self.source();
        let end = |i: usize| {
            let r = self.blocks[i].range.clone();
            r.start + s[r].trim_end().len()
        };
        let plain = |i: usize| {
            let b = &self.blocks[i];
            let whole = b.kind == BlockKind::Paragraph && self.only_call(i).is_none();
            whole.then(|| b.range.start..end(i))
        };
        let styles = [first, last].map(|i| self.styled_words(i));
        if styles.iter().all(Option::is_none) {
            return None;
        }
        let one = styles[0].clone().or_else(|| plain(first))?;
        let other = styles[1].clone().or_else(|| plain(last))?;
        let within = one.start <= range.start && range.start <= one.end;
        let between = &self.blocks[first + 1..last];
        if !within
            || range.end < other.start
            || range.end > other.end
            || !between.iter().all(|b| b.kind.is_owned())
        {
            return None;
        }
        let rest = &s[range.end..other.end];
        // All of the first goes, and the last stays as it is.
        if range.start == one.start && !rest.is_empty() {
            let gone = self.blocks[first].range.start..range.end;
            let open = &s[self.blocks[last].range.start..other.start];
            return Some(match open.is_empty() {
                true => self.keeping_words(gone, other.end),
                false => Patch {
                    range: gone,
                    text: open.into(),
                },
            });
        }
        if range.start == one.start && styles[0].is_none() {
            return None;
        }
        Some(Patch {
            range: range.start..end(last),
            text: format!("{rest}{}", &s[one.end..end(first)]),
        })
    }

    /// `patch`, without spaces at the start of a paragraph after a list. They
    /// print as nothing, but would make the paragraph a part of the item.
    pub fn apart_from_item(&self, mut patch: Patch) -> Patch {
        let s = self.source();
        let (before, rest) = (&s[..patch.range.start], &s[patch.range.end..]);
        let after_item = before.ends_with('\n')
            && self
                .blocks
                .iter()
                .rev()
                .filter(|b| b.range.end <= before.len())
                .find(|b| b.kind != BlockKind::Break)
                .is_some_and(|b| is_item(&b.kind));
        if after_item {
            patch.text = patch.text.trim_start_matches([' ', '\t']).into();
            if patch.text.is_empty() {
                patch.range.end += rest.len() - rest.trim_start_matches([' ', '\t']).len();
            }
        }
        patch
    }

    /// The signs of the bold and italic text in `range` or right beside it
    /// as calls: `*bold*` as `#strong[bold]`. Signs do not work inside a
    /// word, so an edit beside one may need this first. A plain bracket has a
    /// backslash where `range` holds only the other one of the two. Answers
    /// the patch, and each sign with what takes its place, the last first.
    pub fn signs_apart(&self, range: Range<usize>) -> Option<(Patch, Vec<Patch>)> {
        fn walk(node: &LinkedNode, s: &str, range: &Range<usize>, out: &mut Vec<Patch>) {
            let r = node.range();
            if r.end < range.start || r.start > range.end {
                return;
            }
            let open = match node.kind() {
                SyntaxKind::Strong => "#strong[",
                SyntaxKind::Emph => "#emph[",
                _ => "",
            };
            if !open.is_empty() {
                let close = match joins_call(&s[r.end..]) {
                    true => "];",
                    false => "]",
                };
                out.push(Patch {
                    range: r.start..r.start + 1,
                    text: open.into(),
                });
                out.push(Patch {
                    range: r.end - 1..r.end,
                    text: close.into(),
                });
            }
            let mut open: Vec<Range<usize>> = Vec::new();
            for kid in node.children() {
                walk(&kid, s, range, out);
                match (kid.kind(), kid.leaf_text().as_str()) {
                    (SyntaxKind::Text, "[") => open.push(kid.range()),
                    (SyntaxKind::Text, "]") => {
                        let Some(first) = open.pop() else { continue };
                        let last = kid.range();
                        let gone = |r: &Range<usize>| range.start <= r.start && r.end <= range.end;
                        if gone(&first) != gone(&last) {
                            out.extend([first, last].map(|range| Patch {
                                text: format!("\\{}", &s[range.clone()]),
                                range,
                            }));
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        let root = LinkedNode::new(self.syntax());
        walk(&root, self.source(), &range, &mut out);
        out.sort_by_key(|p| std::cmp::Reverse(p.range.start));
        let whole = out.last()?.range.start..out.first()?.range.end;
        let mut text = self.source()[whole.clone()].to_string();
        for sign in &out {
            let at = sign.range.start - whole.start;
            text.replace_range(at..at + sign.range.len(), &sign.text);
        }
        Some((Patch { range: whole, text }, out))
    }

    /// `;` where what `left` closes would be carried on by the text at `at`.
    fn end_of_call(&self, left: &Left, at: usize) -> &'static str {
        match left.text.ends_with([']', ')']) && joins_call(&self.source()[at..]) {
            true => ";",
            false => "",
        }
    }

    /// What has to stay of the source in `range` when its words go: the
    /// signs, brackets and arguments of what it cuts through.
    fn left_of(&self, range: &Range<usize>) -> Left {
        let mut left = Left {
            range: range.clone(),
            text: String::new(),
            block: false,
        };
        self.leave(&LinkedNode::new(self.syntax()), &mut left);
        left
    }

    fn leave(&self, node: &LinkedNode, left: &mut Left) {
        let s = self.source();
        let within = |r: &Range<usize>| left.range.start <= r.start && r.end <= left.range.end;
        let r = node.range();
        if r.end <= left.range.start || r.start >= left.range.end {
            return;
        }
        match node.kind() {
            SyntaxKind::Markup => {
                let mut kids = node.children().peekable();
                while let Some(kid) = kids.next() {
                    let of = kid.range();
                    if kid.kind() == SyntaxKind::Hash
                        && let Some(code) = kids.next_if(|k| k.range().start == of.end)
                    {
                        let unit = of.start..code.range().end;
                        let missed = unit.end <= left.range.start || left.range.end <= unit.start;
                        if missed || left.holds(&unit) {
                            continue;
                        }
                        if left.holds(&of) {
                            left.text.push('#');
                        }
                        let boxed = self.block_index(of.start).and_then(|i| self.group_end(i));
                        if boxed.is_none()
                            && (code.kind() != SyntaxKind::FuncCall || !self.call_dresses(&code))
                        {
                            left.block = true;
                        }
                        self.leave(&code, left);
                    } else if !left.holds(&of) {
                        self.leave(&kid, left);
                    }
                }
            }
            SyntaxKind::Heading
            | SyntaxKind::ListItem
            | SyntaxKind::EnumItem
            | SyntaxKind::TermItem => {
                for kid in node.children() {
                    // A term that loses what is after its colon is one still.
                    let colon = kid.kind() == SyntaxKind::Colon
                        && r.start < left.range.start
                        && left.holds(&kid.range());
                    if colon {
                        left.text.push(':');
                    } else if kid.kind() == SyntaxKind::Markup {
                        self.leave(&kid, left);
                    }
                }
            }
            SyntaxKind::ContentBlock | SyntaxKind::Strong | SyntaxKind::Emph => {
                for kid in node.children() {
                    if kid.kind() == SyntaxKind::Markup {
                        self.leave(&kid, left);
                    } else if left.holds(&kid.range()) {
                        left.text.push_str(&s[kid.range()]);
                    }
                }
            }
            SyntaxKind::Text
            | SyntaxKind::Space
            | SyntaxKind::Parbreak
            | SyntaxKind::Raw
            | SyntaxKind::Equation
                if node.parent_kind() == Some(SyntaxKind::Markup) => {}
            // Who a quotation is from, or a caption, is shown after the words
            // that are written after it, so it was not selected with them.
            SyntaxKind::Named if within(&r) => left.text.push_str(&s[r]),
            // Code: its words are in the content blocks it holds.
            _ if node.children().next().is_none() => {
                if within(&r) {
                    left.text.push_str(&s[r]);
                }
            }
            _ => {
                for kid in node.children() {
                    self.leave(&kid, left);
                }
            }
        }
    }

    /// Patch to delete `range`, in a block that ends at `end`. What follows
    /// may now start the line, where "1999. Then" would read as a list item.
    /// A backslash before the full stop keeps it words.
    fn keeping_words(&self, range: Range<usize>, end: usize) -> Patch {
        let s = self.src.text();
        let line = s[..range.start].rfind('\n').map_or(0, |i| i + 1);
        if !range.is_empty()
            && nothing_but_a_marker(&s[line..range.start])
            && let Some(at) = mark_at_start(&s[range.end..end.max(range.end)])
        {
            let kept = &s[range.end..range.end + at];
            return Patch {
                text: format!("{kept}\\"),
                range: range.start..range.end + at,
            };
        }
        Patch {
            range,
            text: String::new(),
        }
    }

    /// Whether a block the person writes in (not a break) ends at or
    /// before `at`.
    fn owned_text_before(&self, at: usize) -> bool {
        self.blocks.iter().any(|b| {
            b.range.end <= at
                && b.kind.is_owned()
                && !matches!(b.kind, BlockKind::Break | BlockKind::Comment)
        })
    }

    /// Whether `range` starts where the words of a paragraph or an item
    /// that stands at the start of a line do, so that nothing is left of it.
    fn goes_whole(&self, first: &Block, range: &Range<usize>) -> bool {
        let kind = first.kind == BlockKind::Paragraph || is_item(&first.kind);
        let line = &self.src.text()[..first.range.start];
        kind && (line.is_empty() || line.ends_with('\n')) && self.words_from(first) == range.start
    }

    /// Where the words of a block start, after the signs that make it a
    /// heading or an item.
    pub(crate) fn words_from(&self, block: &Block) -> usize {
        let text = &self.src.text()[block.range.clone()];
        let signed = matches!(block.kind, BlockKind::Heading(_)) || is_item(&block.kind);
        block.range.start + if signed { sign_len(text) } else { 0 }
    }

    /// Deleting a selection that runs over several blocks (#114), as
    /// select all and Delete does. Text, headings, list items and the
    /// locked pieces inside them go; the blocks at either end join. Locked
    /// blocks inside the selection go too, except settings, style rules,
    /// imports and definitions, which shape the whole document and are
    /// kept in order. A selection that starts or ends partway into
    /// something locked is refused.
    fn delete_across(
        &self,
        range: Range<usize>,
        first: &Block,
        last: &Block,
    ) -> Result<Patch, EditError> {
        let s = self.src.text();
        if range.end > s.len() || !s.is_char_boundary(range.start) || !s.is_char_boundary(range.end)
        {
            return Err(EditError::OutOfBounds);
        }
        // The signs that make a heading, up to its words.
        let signs = |b: &Block| {
            let of = &s[b.range.clone()];
            let words = of.trim_start_matches('=').trim_start_matches([' ', '\t']);
            b.range.start..b.range.end - words.len()
        };
        let heading_at = |at: usize, inside: bool| {
            self.blocks.iter().find(|b| {
                matches!(b.kind, BlockKind::Heading(_))
                    && if inside {
                        signs(b).end <= at && at < b.range.end
                    } else {
                        signs(b).end == at
                    }
            })
        };
        // A heading whose words all go is a heading no more, or it would
        // print its number over nothing. What is left of the last block
        // keeps being what it was.
        let mut lead = "";
        let mut range = range;
        let mut first = first;
        if let Some(heading) = heading_at(range.start, false) {
            first = heading;
            range.start = first.range.start;
            if let Some(last) = heading_at(range.end, true) {
                lead = &s[signs(last)];
            }
        } else if self.goes_whole(first, &range) {
            let marker = last.range.start..self.words_from(last);
            let signed = matches!(last.kind, BlockKind::Heading(_)) || is_item(&last.kind);
            if signed && marker.end <= range.end && range.end < last.range.end {
                lead = &s[marker];
            }
            range.start = first.range.start;
        }
        let mut before = self.left_of(&(range.start..first.range.end));
        let mut after = self.left_of(&(last.range.start..range.end));
        // Centred words or a quotation that loses all it holds goes too.
        let rest = s[range.end..last.range.end].trim();
        if after.block && matches!(rest, "]" | "];") && after.text.matches('[').count() == 1 {
            after.text.clear();
            after.block = false;
            range.end = last.range.start + s[last.range.clone()].trim_end().len();
        }
        let mut kept: Vec<&str> = Vec::new();
        // Of the pages turned in it, only the last turn matters, and not when
        // the pages before it stand that way already.
        let turned = self.turns_on(&range);
        let stays = match (turned.first(), turned.last()) {
            (Some(first), Some(last)) if first.1 == last.1 => Some(last.0.clone()),
            _ => None,
        };
        for b in self
            .blocks
            .iter()
            .filter(|b| b.range.start < range.end && b.range.end > range.start)
        {
            let whole = range.start <= b.range.start && b.range.end <= range.end;
            if !b.kind.is_owned() {
                if !whole {
                    return Err(EditError::Locked);
                }
                let code = s[b.range.clone()].trim();
                let turn = turned.iter().any(|t| t.0 == b.range);
                // One end of a box stays where the other does.
                let half = self.groups.iter().any(|g| {
                    let (open, close) = (g.open == b.range, g.close == b.range);
                    open && g.close.end > range.end || close && g.open.start < range.start
                });
                // Where the appendices start goes as a heading does.
                let letters = code == APPENDIX.trim_end();
                if half
                    || !letters && is_setting(code) && (!turn || stays.as_ref() == Some(&b.range))
                {
                    kept.push(code);
                }
                continue;
            }
            for chip in &b.locked {
                let touches = chip.start < range.end && range.start < chip.end;
                if touches && !(range.start <= chip.start && chip.end <= range.end) {
                    return Err(EditError::Locked);
                }
            }
        }
        let mut text = kept.join("\n\n");
        if !text.is_empty() {
            if range.start > 0 && !s[..range.start].ends_with('\n') || !before.text.is_empty() {
                text.insert_str(0, "\n\n");
            }
            if range.end < s.len() && !s[range.end..].starts_with('\n') || !after.text.is_empty() {
                text.push_str("\n\n");
            }
        }
        // A quotation or a table stays on lines of its own.
        let beside = |ends: &dyn Fn(&Block) -> bool| {
            let mut written = self.blocks.iter().filter(|b| b.kind != BlockKind::Break);
            written.find(|b| ends(b))
        };
        let first = beside(&|b| b.range.end == range.start).unwrap_or(first);
        let last = beside(&|b| b.range.start == range.end).unwrap_or(last);
        let written = !s[first.range.start..range.start].trim().is_empty();
        let goes_on = !after.text.is_empty() || !s[range.end..last.range.end].trim().is_empty();
        let locked = last.range.start == range.end && !last.kind.is_owned();
        let own_line = locked || OWN_LINE.iter().any(|w| s[range.end..].starts_with(w));
        let apart = before.block || after.block || own_line;
        let apart = apart && written && goes_on && text.is_empty();
        if apart {
            text.push_str("\n\n");
        }
        text.push_str(lead);
        let cut = !before.text.is_empty() || !after.text.is_empty();
        if cut || apart {
            text.push_str(&after.text);
            let next = format!("{text}{}", &s[range.end..]);
            if before.text.ends_with(']') && joins_call(&next) {
                before.text.push(';');
            }
            text.insert_str(0, &before.text);
            text.push_str(self.end_of_call(&after, range.end));
            let mut range = range;
            if apart && after.text.is_empty() {
                let rest = &s[range.end..last.range.end];
                let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
                if let Some(at) = mark_at_start(rest) {
                    text.push_str(rest[..at].trim_start());
                    text.push('\\');
                    range.end += at;
                } else {
                    range.end += spaces;
                }
            }
            return Ok(Patch { range, text });
        }
        // Deleting everything after the settings leaves a blank line to
        // type on, which the editor shows as an empty paragraph.
        let rest = &s[range.end..];
        let before = format!("{}{text}", &s[..range.start]);
        if rest.trim().is_empty()
            && !before.trim().is_empty()
            && !self.owned_text_before(range.start)
        {
            let have =
                before.len() - before.trim_end_matches('\n').len() + rest.matches('\n').count();
            for _ in have..3 {
                text.push('\n');
            }
        }
        // The rest of the last block now follows what is left of the first.
        if text.is_empty()
            && let Some(last) = self
                .blocks
                .iter()
                .find(|b| b.range.start < range.end && range.end < b.range.end)
        {
            return Ok(self.keeping_words(range, last.range.end));
        }
        Ok(Patch { range, text })
    }
}
