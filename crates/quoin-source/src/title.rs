// SPDX-License-Identifier: AGPL-3.0-or-later
//! The title a document starts with, written `#title[..]`. Unlike a first
//! heading it takes no number and is not in the contents, and Word, a web
//! page and a PDF's tags all know it as the title.

use std::ops::Range;

use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::marks::between;
use crate::settings::quote;
use crate::{BlockKind, Document, EditError, Patch, joins_call, local_names, mark_at_start};

pub(crate) const TITLE: &str = "title";
pub(crate) const OPEN: &str = "#title[";

/// Whether the arguments of a call are one content block and no more, as
/// those of a title on the page are.
pub(crate) fn only_words(args: &[SyntaxNode]) -> bool {
    match args {
        [one] => {
            let mut held = one.children();
            held.next()
                .is_some_and(|a| a.kind() == SyntaxKind::ContentBlock)
                && held.next().is_none()
        }
        _ => false,
    }
}

impl Document {
    /// Whether `#title[..]` in this file is Typst's own, and not a function
    /// or style that the document has by that name.
    pub(crate) fn title_is_typsts(&self) -> bool {
        let named = |list: &[String]| list.iter().any(|n| n == TITLE);
        !named(&self.config.template_functions)
            && !named(&self.config.paragraph_styles)
            && !named(&self.config.prompts)
            && !named(&local_names(self.syntax()))
    }

    /// Whether `title` is Typst's own in a rule of this file too, where a
    /// value by that name would stop the pages. A file or package that is
    /// imported whole may have one that is not known here.
    pub(crate) fn title_names_typsts(&self) -> bool {
        let whole = |n: &SyntaxNode| {
            n.kind() == SyntaxKind::ModuleImport
                && n.children().any(|c| c.kind() == SyntaxKind::Star)
        };
        self.title_is_typsts() && !self.syntax().children().any(whole)
    }

    /// The words of the title that `block` is, and that it holds only them.
    pub(crate) fn title_words(&self, block: usize) -> Option<(Range<usize>, bool)> {
        if self.paragraph_style(block)? != TITLE || !self.title_is_typsts() {
            return None;
        }
        let b = &self.blocks[block].range;
        let inside = b.start + OPEN.len()..b.start + self.source()[b.clone()].rfind(']')?;
        let words = &self.source()[inside.clone()];
        let start = inside.start + words.len() - words.trim_start().len();
        Some((start..start + words.trim().len(), true))
    }

    /// Whether `block` is the title.
    pub(crate) fn in_title(&self, block: &crate::Block) -> bool {
        let index = self.blocks.iter().position(|b| b.range == block.range);
        index.is_some_and(|i| self.title_words(i).is_some())
    }

    /// The words of the title on the page.
    fn title(&self) -> Option<String> {
        // It is near the top, and this is asked on every keystroke.
        let first = self.blocks.len().min(40);
        let (words, _) = (0..first).find_map(|i| self.title_words(i))?;
        Some(self.plain_text(words))
    }

    /// The words of the title on the page, when the settings give the same
    /// title and so should go on doing it.
    pub fn title_in_both(&self) -> Option<String> {
        let title = self.title()?;
        (self.doc_settings().title.as_deref() == Some(title.as_str())).then_some(title)
    }

    /// Patch to give the settings the title on the page, once it no longer
    /// reads `was`. Apply it with [`Document::apply_locked`].
    pub fn title_again(&self, was: &str) -> Option<Patch> {
        let title = self.title().filter(|t| t != was)?;
        self.set_doc_setting("document", "title", Some(&quote(&title)))
            .ok()
    }

    /// This document with `range` of its text reading `text`.
    fn reading(&self, range: Range<usize>, text: &str) -> Document {
        let s = self.source();
        let made = format!("{}{text}{}", &s[..range.start], &s[range.end..]);
        Document::open(made, self.config.clone())
    }

    /// Patch to make a paragraph, heading or item the title.
    pub fn set_title(&self, block: usize) -> Result<Patch, EditError> {
        let b = self.blocks.get(block).ok_or(EditError::OutOfBounds)?;
        let s = self.source();
        let nothing = Patch {
            range: b.range.start..b.range.start,
            text: String::new(),
        };
        if self.title_words(block).is_some() {
            return Ok(nothing);
        }
        if !self.title_is_typsts()
            || self.is_quotation(block)
            || self.is_aligned(block)
            || self.is_page_break(block)
            || self.is_figure(block)
            || self.slot_marker(block).is_some()
        {
            return Err(EditError::WrongKind);
        }
        // Without its signs first, or the call of its style.
        let (bare, at) = match b.kind {
            BlockKind::Paragraph => {
                let patch = self.set_paragraph_style(block, None)?;
                (self.reading(patch.range, &patch.text), b.range.start)
            }
            _ => {
                let patch = self.set_block_kind(block, BlockKind::Paragraph)?;
                let above = patch.text.len() - patch.text.trim_start_matches('\n').len();
                let at = patch.range.start + above;
                (self.reading(patch.range, &patch.text), at)
            }
        };
        let words = bare
            .blocks
            .iter()
            .find(|b| b.range.start == at && b.kind == BlockKind::Paragraph);
        // A heading with no words yet leaves only the empty line.
        let range = words.map_or(at..at, |b| b.range.clone());
        let t = bare.source();
        let words = t[range.clone()].trim_end();
        // Typst refuses a reference to a title.
        let labelled = typst_syntax::parse(words)
            .children()
            .any(|n| n.kind() == SyntaxKind::Label);
        if labelled {
            return Err(EditError::Referred);
        }
        // What was escaped at the start of a line is not at one now.
        let end = if joins_call(&t[at + words.len()..]) {
            "];"
        } else {
            "]"
        };
        let made = format!("{}{OPEN}{words}{end}{}", &t[..at], &t[at + words.len()..]);
        Ok(between(s, &made))
    }

    /// Patch to make the title that `block` is another kind.
    pub(crate) fn title_to_kind(&self, block: usize, kind: BlockKind) -> Result<Patch, EditError> {
        let (words, _) = self.title_words(block).ok_or(EditError::WrongKind)?;
        let b = self.blocks[block].range.clone();
        let whole = b.start..b.start + self.source()[b].trim_end().len();
        let mut plain = self.source()[words].to_string();
        if let Some(at) = mark_at_start(&plain) {
            plain.insert(at, '\\');
        }
        if plain.is_empty() {
            let sign = match kind {
                BlockKind::Paragraph => String::new(),
                BlockKind::Heading(level) => format!("{} ", "=".repeat(level.into())),
                BlockKind::ListItem => "- ".into(),
                BlockKind::TickItem(done) => crate::ticks::sign(done),
                BlockKind::EnumItem => "+ ".into(),
                _ => return Err(EditError::WrongKind),
            };
            return Ok(Patch {
                range: whole,
                text: sign,
            });
        }
        let start = whole.start;
        let bare = self.reading(whole, &plain);
        let i = bare
            .blocks
            .iter()
            .position(|b| b.range.start == start && b.kind == BlockKind::Paragraph)
            .ok_or(EditError::WrongKind)?;
        let patch = bare.set_block_kind(i, kind)?;
        let made = bare.reading(patch.range, &patch.text);
        Ok(between(self.source(), made.source()))
    }

    /// Patch to start the title on the empty line at `at`, with where its
    /// words go.
    pub fn start_title(&self, at: usize) -> Result<(Patch, usize), EditError> {
        let block = self.owned_block_for(&(at..at))?;
        if block.kind != BlockKind::Break || !self.title_is_typsts() {
            return Err(EditError::WrongKind);
        }
        let patch = self.write_in_blank(block.range.clone(), at, format!("{OPEN}]"))?;
        let lead = patch.text.find(OPEN).unwrap_or(0);
        let caret = patch.range.start + lead + OPEN.len();
        Ok((patch, caret))
    }

    /// Patch for Return in the title, with where the cursor goes, or `None`
    /// when `at` is not in one. What was after the cursor is a paragraph.
    pub fn split_title(&self, at: usize) -> Option<Result<(Patch, usize), EditError>> {
        let block = self
            .blocks
            .iter()
            .position(|b| b.range.start <= at && at < b.range.end)?;
        let (words, _) = self.title_words(block)?;
        let b = self.blocks[block].range.clone();
        let s = self.source();
        let end = b.start + s[b.clone()].trim_end().len();
        if at >= words.end {
            return Some(self.split_block(end).map(|patch| {
                let gap = patch.text.len() - usize::from(patch.text.ends_with("\n\n\n"));
                let caret = patch.range.start + gap;
                (patch, caret)
            }));
        }
        // At its start, the empty line goes above it.
        if at <= words.start {
            let patch = Patch {
                range: b.start..b.start,
                text: "\n\n".into(),
            };
            return Some(Ok((patch, at + 2)));
        }
        let (cut, closes, opens) = self.split_markup(at, None);
        let head = s[b.start..cut].trim_end();
        let mut rest = format!("{opens}{}", s[cut..words.end].trim_start());
        if let Some(mark) = mark_at_start(&rest) {
            rest.insert(mark, '\\');
        }
        let start = b.start + head.len();
        let caret = start + closes.len() + 3;
        Some(Ok((
            Patch {
                range: start..end,
                text: format!("{closes}]\n\n{rest}"),
            },
            caret,
        )))
    }
}
