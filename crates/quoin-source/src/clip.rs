//! Pasting words that keep their formatting (issue #206).
//!
//! What comes in is markup already written in the house subset. Each patch
//! is tried first: one that would read differently where it lands is
//! refused, and the caller pastes the plain words instead.

use typst_syntax::SyntaxKind;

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

    /// Whether `at` is in a title that has no words yet.
    pub fn in_empty_title(&self, at: usize) -> bool {
        let at_title = |i: usize| self.title_words(i).is_some_and(|(w, _)| w.is_empty());
        let block = self.block_for_words(at).ok();
        let index = block.and_then(|b| self.blocks.iter().position(|o| o.range == b.range));
        index.is_some_and(at_title)
    }

    /// Patch to put `markup`, words of one paragraph, among the words at
    /// `at`, with where the cursor goes after them.
    pub fn paste_words(&self, at: usize, markup: &str) -> Result<(Patch, usize), EditError> {
        if self.source().trim().is_empty() {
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
            last = self.tried(self.apart_from_code(patch), markup);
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
            BlockKind::ListItem => "- ".to_string(),
            BlockKind::TickItem(_) => crate::ticks::sign(false),
            BlockKind::EnumItem => "+ ".to_string(),
            _ => return Err(EditError::WrongKind),
        };
        let (to, closes, _) = self.split_markup(at, None);
        if to != at || !closes.is_empty() {
            return Err(EditError::WrongKind);
        }
        let next = format!("\n{}{marker}", self.indent_of(block.range.start));
        let markup = items.join(&next);
        let patch = Patch {
            range: at..at,
            text: markup.clone(),
        };
        self.tried(self.apart_from_code(patch), &markup)
    }

    /// Patch to put `markup`, one or more blocks, at `at`: where the words
    /// split, or below a heading the cursor is at the end of.
    pub fn paste_written(&self, at: usize, markup: &str) -> Result<(Patch, usize), EditError> {
        if self.source().trim().is_empty() {
            let text = markup.to_string();
            return self.tried(Patch { range: 0..0, text }, markup);
        }
        let block = self.block_for_words(at)?;
        let heading = matches!(block.kind, BlockKind::Heading(_))
            && self.source()[at..block.range.end].trim().is_empty();
        // A title with nothing in it gives way to one that comes with words.
        let index = self.blocks.iter().position(|b| b.range == block.range);
        let title = index.and_then(|i| self.title_words(i)).map(|(w, _)| w);
        if title.as_ref().is_some_and(|words| words.is_empty())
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
        // At the end of a title it goes under that.
        let titled = title.is_some_and(|w| self.source()[at.min(w.end)..w.end].is_empty());
        if matches!(self.spot(at)?, Spot::After(_)) && !heading && !titled && !dressed {
            return Err(EditError::WrongKind);
        }
        let patch = self.insert_block(at, markup)?;
        self.tried(patch, markup)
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
