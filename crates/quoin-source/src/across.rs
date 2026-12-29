// SPDX-License-Identifier: AGPL-3.0-or-later
//! Paragraphs set in the middle or to the right (issue #226), as
//! `#align(center)[..]` around them.

use std::ops::Range;

use typst_syntax::SyntaxKind;

use crate::{BlockKind, Document, EditError, Patch, joins_call};

/// Where the lines of a paragraph are set, other than from where they start:
/// the right, or the left in Arabic and Hebrew.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Across {
    Left,
    Centre,
    Right,
}

impl Across {
    /// As Typst calls it.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Across::Left => "left",
            Across::Centre => "center",
            Across::Right => "right",
        }
    }

    pub(crate) fn open(self) -> &'static str {
        match self {
            Across::Left => "#align(left)[",
            Across::Centre => "#align(center)[",
            Across::Right => "#align(right)[",
        }
    }
}

/// What stands in an `#align`.
struct Aligned {
    /// Its words, trimmed.
    words: Range<usize>,
    /// How far in the lines are written, when the words start on a line of
    /// their own.
    indent: Option<usize>,
    /// The label after the call, with the space before it.
    label: Range<usize>,
}

/// `words` with every line after the first `indent` further out, so that the
/// items of a list still line up, and where the place `at` in them is then.
fn further_out(words: &str, indent: usize, at: usize) -> (String, usize) {
    let mut out = String::with_capacity(words.len());
    let (mut from, mut caret) = (0, at);
    for (n, line) in words.split_inclusive('\n').enumerate() {
        let spaces = line.len() - line.trim_start_matches([' ', '\t']).len();
        let cut = if n == 0 { 0 } else { spaces.min(indent) };
        out.push_str(&line[cut..]);
        caret -= cut.min(at.saturating_sub(from));
        from += line.len();
    }
    (out, caret)
}

impl Document {
    /// The words that an `#align` holds, and whether it has no label.
    pub(crate) fn aligned_words(&self, block: usize) -> Option<(Range<usize>, bool)> {
        let aligned = self.aligned(block)?;
        Some((aligned.words, aligned.label.is_empty()))
    }

    /// Whether a block is words set in the middle or to the right.
    pub(crate) fn is_aligned(&self, block: usize) -> bool {
        self.aligned(block).is_some()
    }

    /// What the `#align` that block `i` is holds, when it says no more than
    /// a side.
    fn aligned(&self, i: usize) -> Option<Aligned> {
        let b = self
            .blocks
            .get(i)
            .filter(|b| b.kind == BlockKind::Paragraph)?;
        let call = self
            .tops()
            .find(|n| n.range().start == b.range.start + 1 && n.kind() == SyntaxKind::FuncCall)?;
        if call.children().next()?.leaf_text() != "align" {
            return None;
        }
        let close = call.range().end;
        let mut label = close..close;
        for n in self.tops().filter(|n| n.range().start >= close) {
            if n.range().start >= b.range.end {
                break;
            }
            match n.kind() {
                SyntaxKind::Semicolon if label.is_empty() => {
                    label = n.range().end..n.range().end;
                }
                SyntaxKind::Label => label.end = n.range().end,
                SyntaxKind::Space => {}
                _ => return None,
            }
        }
        let args = call.children().find(|n| n.kind() == SyntaxKind::Args)?;
        let mut said = args.children().filter(|a| {
            !matches!(
                a.kind(),
                SyntaxKind::LeftParen
                    | SyntaxKind::RightParen
                    | SyntaxKind::Comma
                    | SyntaxKind::Space
            )
        });
        let side = said.next()?;
        let body = said.next()?;
        let sides = ["left", "center", "right", "start", "end"];
        if said.next().is_some()
            || body.kind() != SyntaxKind::ContentBlock
            || !sides.contains(&side.leaf_text().as_str())
        {
            return None;
        }
        let inside = body.range().start + 1..body.range().end - 1;
        let words = &self.source()[inside.clone()];
        let lead = words.len() - words.trim_start().len();
        let start = inside.start + lead;
        Some(Aligned {
            words: start..(inside.start + words.trim_end().len()).max(start),
            indent: words[..lead].rfind('\n').map(|n| lead - n - 1),
            label,
        })
    }

    /// Patch to set the paragraphs from block `first` to block `last` in the
    /// middle or to one side, or back from there, with where the place `at`
    /// in them is then. The title has a setting of its own for that.
    pub fn set_side(
        &self,
        first: usize,
        last: usize,
        side: Option<Across>,
        at: usize,
    ) -> Result<(Patch, usize), EditError> {
        let s = self.source();
        let blocks = self
            .blocks
            .get(first..=last)
            .ok_or(EditError::OutOfBounds)?;
        let start = blocks[0].range.start;
        let open = side.map_or("", Across::open);
        let mut text = open.to_string();
        let mut caret = start + open.len();
        let mut done = start;
        let mut own_line = false;
        let mut after = "";
        for (i, b) in (first..=last).zip(blocks) {
            match b.kind {
                BlockKind::Break if i != first && i != last => continue,
                BlockKind::Paragraph
                    if !self.is_quotation(i)
                        && !self.is_page_break(i)
                        && self.title_words(i).is_none() => {}
                _ => return Err(EditError::WrongKind),
            }
            let end = b.range.start + s[b.range.clone()].trim_end().len();
            let held = self.aligned(i).unwrap_or(Aligned {
                words: b.range.start..end,
                indent: None,
                label: end..end,
            });
            let words = held.words;
            text.push_str(&s[done..b.range.start]);
            // A list keeps its shape only on lines of its own.
            if i == first
                && side.is_some()
                && held.indent.is_some()
                && s[words.clone()].contains('\n')
            {
                text.push('\n');
                own_line = true;
            }
            let place = at.clamp(words.start, words.end) - words.start;
            let (words, place) = further_out(&s[words], held.indent.unwrap_or(0), place);
            if at >= b.range.start {
                caret = start + text.len() + place;
            }
            text.push_str(&words);
            // The label of the only paragraph stays after the call.
            let label = &s[held.label];
            if first == last && side.is_some() {
                after = label;
            } else {
                text.push_str(label);
            }
            done = end;
        }
        if side.is_some() {
            text.push_str(if own_line { "\n]" } else { "]" });
            text.push_str(after);
            if after.is_empty() && joins_call(&s[done..]) {
                text.push(';');
            }
        }
        let range = start..done;
        Ok((Patch { range, text }, caret))
    }

    /// Patch for Return at the end of the words that `block` sets to one
    /// side: another paragraph like it goes under it (issue #438). With where
    /// its words go.
    pub fn go_on_side(&self, block: usize) -> Result<(Patch, usize), EditError> {
        let words = self.aligned(block).ok_or(EditError::WrongKind)?.words;
        let start = self.blocks[block].range.start;
        let open = self.source()[start..words.start].trim_end();
        let (mut patch, line) = self.start_after(block)?;
        // The empty line is there already.
        if patch.text.is_empty() {
            patch.range = line..line;
        }
        patch
            .text
            .insert_str(line - patch.range.start, &format!("{open}]"));
        Ok((patch, line + open.len()))
    }

    /// Patch to make words set to one side a heading or an item, which are not
    /// in an `#align`: moving a section, and the numbers, go by the headings
    /// at the start of a line.
    pub(crate) fn aligned_to_kind(&self, block: usize, sign: &str) -> Result<Patch, EditError> {
        let b = &self.blocks[block].range;
        let held = self.aligned(block).ok_or(EditError::WrongKind)?;
        let (words, _) = self.words_held(block).ok_or(EditError::WrongKind)?;
        let s = self.source();
        let words = match s[words.clone()].contains('\n') {
            true => self.on_one_line(words)?,
            false => s[words].to_string(),
        };
        Ok(Patch {
            range: b.start..b.start + s[b.clone()].trim_end().len(),
            text: format!("{sign}{words}{}", &s[held.label]),
        })
    }

    /// Where the place `at` in the words of `block` is once `patch` has made
    /// them `kind`, or the title without one. Found by the letters before it,
    /// as what is round the words may be written again.
    pub fn caret_in_kind(
        &self,
        block: usize,
        kind: Option<&BlockKind>,
        patch: &Patch,
        at: usize,
    ) -> Option<usize> {
        let s = self.source();
        let b = self.blocks.get(block)?;
        let held = self.words_held(block).or_else(|| self.title_words(block));
        let words = held.map(|(words, _)| words.start).unwrap_or(match b.kind {
            BlockKind::Paragraph => b.range.start,
            _ => b.range.start + crate::sign_len(&s[b.range.clone()]),
        });
        let letters = |c: &char| !c.is_whitespace();
        let before = s.get(words..at.max(words))?;
        let made = format!(
            "{}{}{}",
            &s[..patch.range.start],
            patch.text,
            &s[patch.range.end..]
        );
        let open = match kind {
            Some(kind) => crate::sign_of(kind).ok()?,
            None => crate::title::OPEN.to_string(),
        };
        let now = made.get(b.range.start..)?;
        let mut now = now.trim_start().strip_prefix(&open)?;
        // A sign that would start something else at the start of a line.
        if let Some(rest) = now.strip_prefix('\\')
            && !s[words..].starts_with('\\')
        {
            now = rest;
        }
        let start = made.len() - now.len();
        let many = before.chars().filter(letters).count();
        // After a space, it stays after it.
        let space = before.chars().rev().take_while(|c| *c == ' ').count();
        let Some(last) = many.checked_sub(1) else {
            return Some(start);
        };
        let (i, c) = now.char_indices().filter(|(_, c)| letters(c)).nth(last)?;
        let end = i + c.len_utf8();
        let spaces = now[end..].chars().take_while(|c| *c == ' ').count();
        Some(start + end + space.min(spaces))
    }

    /// Patch to start a paragraph set to `side` on the empty line at `at`,
    /// with where its words go.
    pub fn start_side(&self, at: usize, side: Across) -> Result<(Patch, usize), EditError> {
        let block = self.owned_block_for(&(at..at))?;
        if block.kind != BlockKind::Break {
            return Err(EditError::WrongKind);
        }
        let open = side.open();
        let patch = self.write_in_blank(block.range.clone(), at, format!("{open}]"))?;
        let caret = patch.range.start + patch.text.find(open).unwrap_or(0) + open.len();
        Ok((patch, caret))
    }
}
