// SPDX-License-Identifier: AGPL-3.0-or-later
//! All that is selected goes in the middle or to one side at once: the title,
//! the headings and the paragraphs, each in the way it does so by itself
//! (issue #473).

use std::ops::Range;

use crate::settings::heading_align;
use crate::{Across, BlockKind, Document, EditError, Patch};

/// Several patches, each for the document as those before it leave it, that
/// make one.
struct Together {
    now: Document,
    /// The part of the document that they change, as it was and as it is.
    was: Range<usize>,
    is: Range<usize>,
}

impl Together {
    fn put(&mut self, patch: Patch) {
        let mut text = self.now.source().to_string();
        text.replace_range(patch.range.clone(), &patch.text);
        if self.was.is_empty() && self.is.is_empty() {
            self.was = patch.range.clone();
            self.is = patch.range.clone();
        }
        let start = self.is.start.min(patch.range.start);
        let end = self.is.end.max(patch.range.end);
        self.was = self.was.start - (self.is.start - start)..self.was.end + (end - self.is.end);
        self.is = start..end - patch.range.len() + patch.text.len();
        self.now = Document::open(&text, self.now.config.clone());
    }
}

impl Document {
    /// Patch to put what goes there of the blocks `first` to `last` in the
    /// middle or to one side, or back. A list, a table or a picture stays
    /// where it is. With where the place `at` is then.
    pub fn set_sides(
        &self,
        first: usize,
        last: usize,
        side: Option<Across>,
        at: usize,
    ) -> Result<(Patch, usize), EditError> {
        let blocks = self
            .blocks
            .get(first..=last)
            .ok_or(EditError::OutOfBounds)?;
        let goes = |i: usize| self.set_side(i, i, side, at).is_ok();
        // Paragraphs one after another go in one call.
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut joined = false;
        let mut levels = Vec::new();
        let mut title = false;
        for (i, b) in (first..).zip(blocks) {
            match b.kind {
                BlockKind::Break => continue,
                BlockKind::Heading(level) if !levels.contains(&level) => levels.push(level),
                BlockKind::Paragraph if self.title_words(i).is_some() => title = true,
                BlockKind::Paragraph if goes(i) => {
                    match runs.last_mut().filter(|_| joined) {
                        Some(run) => run.1 = i,
                        None => runs.push((i, i)),
                    }
                    joined = true;
                    continue;
                }
                _ => {}
            }
            joined = false;
        }

        let mut all = Together {
            now: self.clone(),
            was: 0..0,
            is: 0..0,
        };
        // From the last, so that the numbers of the blocks above stay.
        for (first, last) in runs.into_iter().rev() {
            let (patch, _) = all.now.set_side(first, last, side, at)?;
            all.put(patch);
        }
        let word = side.map(Across::word);
        for level in levels {
            // Back where it was already, there is no rule to take out.
            if let Ok(patch) = all.now.set_side_by(&heading_align(level), word) {
                all.put(patch);
            }
        }
        if title && let Ok(patch) = all.now.set_title_side(word) {
            all.put(patch);
        }
        if all.now.source() == self.source() {
            return Err(EditError::WrongKind);
        }
        // By the letter after it, or the one before.
        let there = |letter| self.still_selected(&all.now, letter);
        let caret = there(at..at + 1)
            .map(|c| c.start)
            .or_else(|| Some(there(at.checked_sub(1)?..at)?.end))
            .unwrap_or(all.is.start);
        let text = all.now.source()[all.is].to_string();
        let range = all.was;
        Ok((Patch { range, text }, caret))
    }
}
