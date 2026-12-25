//! Pasting words that keep their formatting (issue #206).
//!
//! What comes in is markup already written in the house subset. Each patch
//! is tried first: one that would read differently where it lands is
//! refused, and the caller pastes the plain words instead.

use std::collections::HashSet;
use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::data::Spot;
use crate::{BlockKind, Document, EditError, Patch};

/// Whether `source` is one equation, dollars included, with no code in it.
pub fn is_plain_equation(source: &str) -> bool {
    let root = typst_syntax::parse(source);
    let mut all = root.children();
    let only = all.next().filter(|_| all.next().is_none());
    only.is_some_and(|e| {
        e.kind() == SyntaxKind::Equation && crate::count_errors(&root) == 0 && !crate::holds_code(e)
    })
}

impl Document {
    /// Whether `at` is in a paragraph, heading or item that says something.
    pub fn among_words(&self, at: usize) -> bool {
        self.block_for_words(at).is_ok_and(|b| {
            b.kind != BlockKind::Break && !(self.plain_text(b.range.clone()).trim().is_empty())
        })
    }

    /// Patch to put `markup`, words of one paragraph, among the words at
    /// `at`, with where the cursor goes after them.
    pub fn paste_words(&self, at: usize, markup: &str) -> Result<(Patch, usize), EditError> {
        if self.source().is_empty() {
            let text = markup.to_string();
            return self.tried(Patch { range: 0..0, text }, markup);
        }
        let block = self.block_for_words(at)?;
        if block.kind == BlockKind::Break {
            let patch = self.write_in_blank(block.range.clone(), at, markup.into())?;
            return self.tried(patch, markup);
        }
        // Beside bold or linked words, never inside them: the same mark
        // again would end the one that is there.
        let (at, closes, _) = self.split_markup(at, None);
        if !closes.is_empty() {
            return Err(EditError::WrongKind);
        }
        // A bracket or a dot would carry on a call that ends the markup.
        let mut last = Err(EditError::BreaksSyntax);
        for end in ["", ";"] {
            let patch = Patch {
                range: at..at,
                text: format!("{markup}{end}"),
            };
            last = self.tried(patch, markup);
            if last.is_ok() {
                break;
            }
        }
        last
    }

    /// Patch to put `items` into the list item at `at`: the first goes on
    /// from the words before it and the others are items of their own.
    pub fn paste_items(&self, at: usize, items: &[String]) -> Result<(Patch, usize), EditError> {
        let block = self.block_for_words(at)?;
        let marker = match block.kind {
            BlockKind::ListItem => '-',
            BlockKind::EnumItem => '+',
            _ => return Err(EditError::WrongKind),
        };
        let (to, closes, _) = self.split_markup(at, None);
        if to != at || !closes.is_empty() {
            return Err(EditError::WrongKind);
        }
        let next = format!("\n{}{marker} ", self.indent_of(block.range.start));
        let markup = items.join(&next);
        let patch = Patch {
            range: at..at,
            text: markup.clone(),
        };
        self.tried(patch, &markup)
    }

    /// Patch to put `markup`, one or more blocks, at `at`: where the words
    /// split, or below a heading the cursor is at the end of.
    pub fn paste_written(&self, at: usize, markup: &str) -> Result<(Patch, usize), EditError> {
        if self.source().is_empty() {
            let text = markup.to_string();
            return self.tried(Patch { range: 0..0, text }, markup);
        }
        let block = self.block_for_words(at)?;
        let heading = matches!(block.kind, BlockKind::Heading(_))
            && self.source()[at..block.range.end].trim().is_empty();
        // A title with nothing in it gives way to one that comes with words.
        let index = self.blocks.iter().position(|b| b.range == block.range);
        if let Some((words, _)) = index.and_then(|i| self.title_words(i))
            && words.is_empty()
            && Self::open(markup, self.config.clone())
                .title_words(0)
                .is_some()
        {
            let range = block.range.start
                ..block.range.start + self.source()[block.range.clone()].trim_end().len();
            let text = markup.to_string();
            return self.tried(Patch { range, text }, markup);
        }
        let dressed =
            block.kind == BlockKind::Paragraph && !self.split_markup(at, None).1.is_empty();
        if matches!(self.spot(at)?, Spot::After(_)) && !heading && !dressed {
            return Err(EditError::WrongKind);
        }
        let patch = self.insert_block(at, markup)?;
        self.tried(patch, markup)
    }

    /// The markup of what is selected, to be pasted elsewhere in Quoin with
    /// nothing left out. A name in `known` is somewhere else already, so it
    /// is not in it. What deleting leaves alone, such as a rule, is not
    /// either.
    pub fn held(&self, range: Range<usize>, known: &HashSet<String>) -> Result<String, EditError> {
        let s = self.source();
        if range.is_empty() || !s.is_char_boundary(range.start) || !s.is_char_boundary(range.end) {
            return Err(EditError::OutOfBounds);
        }
        let on = |b: &&crate::Block| b.range.start < range.end && range.start < b.range.end;
        let blocks: Vec<_> = self.blocks.iter().filter(on).collect();
        let first = blocks.first().ok_or(EditError::OutOfBounds)?;
        let last = blocks.last().ok_or(EditError::OutOfBounds)?;
        // With no words before it in its block, or after it, that is whole.
        let blank = |r: Range<usize>| r.is_empty() || self.plain_text(r).trim().is_empty();
        let (start, opens) = match blank(first.range.start..range.start.max(first.range.start)) {
            true => (first.range.start, String::new()),
            false => {
                let (at, _, opens) = self.split_markup(range.start, None);
                (at, opens)
            }
        };
        let (end, closes) = match blank(range.end.min(last.range.end)..last.range.end) {
            true => (last.range.end, String::new()),
            false => {
                let (at, closes, _) = self.split_markup(range.end, None);
                (at, closes)
            }
        };
        let mut text = s[start..end].to_string();
        // Pages on their side come along when they are turned back in it too.
        let turned = self.turns_on(&range);
        let whole = turned.first().map(|t| t.1) != turned.last().map(|t| t.1);
        let left = |b: &&&crate::Block| {
            matches!(b.kind, BlockKind::Locked | BlockKind::Comment)
                && !(whole && turned.iter().any(|t| t.0 == b.range))
        };
        for b in blocks.iter().filter(left).rev() {
            let gone = b.range.start.max(start) - start..b.range.end.min(end) - start;
            text.replace_range(gone, "");
        }
        let text = format!("{opens}{}{closes}", text.trim_matches(['\n', '\r']));
        let doc = Document::open(text, self.config.clone());
        let mut names = Vec::new();
        let mut refers = Vec::new();
        marks_in(&LinkedNode::new(doc.syntax()), &mut names, &mut refers);
        let own: HashSet<&str> = names.iter().map(|(_, n)| n.as_str()).collect();
        let lost = refers
            .iter()
            .any(|n| !known.contains(n) && !own.contains(n.as_str()));
        // Cut through the middle of a call, its brackets would be words.
        let brackets = |d: &Self, r| {
            let text: String = d.plain_text(r);
            text.chars().filter(|c| "[]()".contains(*c)).count()
        };
        let whole = brackets(&doc, 0..doc.source().len()) == brackets(self, start..end);
        if doc.error_count() > 0 || lost || !whole {
            return Err(EditError::BreaksSyntax);
        }
        let mut text = doc.source().to_string();
        for (at, _) in names.iter().filter(|(_, n)| known.contains(n)).rev() {
            let before = text[..at.start].trim_end_matches(' ').len();
            text.replace_range(before..at.end, "");
        }
        match text.trim().is_empty() {
            true => Err(EditError::OutOfBounds),
            false => Ok(text),
        }
    }

    /// Patch to put what is at `range` in `source`, copied from this
    /// document or a chapter of it, at `at`, as [`Document::held`] has it.
    pub fn paste_held(
        &self,
        at: usize,
        source: &str,
        range: Range<usize>,
        known: &HashSet<String>,
    ) -> Result<(Patch, usize), EditError> {
        let copied = Document::open(source, self.config.clone());
        let (patch, end) = self.paste_written(at, &copied.held(range, known)?)?;
        self.go_on_under(patch, end)
    }

    pub(crate) fn block_for_words(&self, at: usize) -> Result<&crate::Block, EditError> {
        let block = self.owned_block_for(&(at..at))?;
        if matches!(block.kind, BlockKind::Comment | BlockKind::Locked)
            || !self.source().is_char_boundary(at)
        {
            return Err(EditError::WrongKind);
        }
        Ok(block)
    }

    /// `patch`, which writes `markup`, if the document then reads as it did
    /// with the words of `markup` added, and where they end.
    fn tried(&self, patch: Patch, markup: &str) -> Result<(Patch, usize), EditError> {
        let s = self.source();
        let made = format!(
            "{}{}{}",
            &s[..patch.range.start],
            patch.text,
            &s[patch.range.end..]
        );
        let made = Document::open(made, self.config.clone());
        let added = Document::open(markup.to_string(), self.config.clone());
        let words = |d: &Document| -> Vec<char> {
            let text = d.plain_text(0..d.source().len());
            text.chars().filter(|c| !c.is_whitespace()).collect()
        };
        let (was, now, new) = (words(self), words(&made), words(&added));
        let same = was.iter().zip(&now).take_while(|(a, b)| a == b).count();
        let reads = now.len() == was.len() + new.len()
            && (0..=same).any(|k| now[k..k + new.len()] == new && now[k + new.len()..] == was[k..]);
        if !reads || made.error_count() > self.error_count() + added.error_count() {
            return Err(EditError::BreaksSyntax);
        }
        let start = patch.text.find(markup).ok_or(EditError::BreaksSyntax)?;
        let caret = patch.range.start + start + markup.len();
        Ok((patch, caret))
    }
}

/// Finds the names given to things, where each is, and the names referred to.
fn marks_in(node: &LinkedNode, names: &mut Vec<(Range<usize>, String)>, refers: &mut Vec<String>) {
    let text = node.leaf_text();
    match node.kind() {
        SyntaxKind::Label => {
            let name = text.trim_matches(['<', '>']).to_string();
            // An argument, as in `cite(<smith>)`, names nothing.
            match node.parent_kind() {
                Some(SyntaxKind::Args | SyntaxKind::Named) => refers.push(name),
                _ => names.push((node.range(), name)),
            }
        }
        SyntaxKind::RefMarker => refers.push(text.trim_start_matches('@').to_string()),
        _ => node.children().for_each(|c| marks_in(&c, names, refers)),
    }
}
