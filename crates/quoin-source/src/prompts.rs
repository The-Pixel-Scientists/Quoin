//! A template's prompts: `#prompt[Say why you are writing.]`, a paragraph
//! that says what to write there. The template draws it in the preview and
//! nowhere else. Whatever is typed or pasted on it takes its place.

use std::ops::Range;

use crate::{Document, Patch};

impl Document {
    /// Whether block `block` is a prompt.
    pub fn is_prompt(&self, block: usize) -> bool {
        self.prompt(block).is_some()
    }

    /// The whole call and the words inside it, where block `block` is a
    /// prompt.
    pub fn prompt(&self, block: usize) -> Option<(Range<usize>, Range<usize>)> {
        if self.config.prompts.is_empty() {
            return None;
        }
        self.paragraph_call(block)
            .filter(|s| self.config.prompts.contains(&s.name))
            .map(|s| (s.call, s.body))
    }

    /// The block that is a prompt with `at` in it or at either end of it.
    pub fn prompt_at(&self, at: usize) -> Option<usize> {
        if self.config.prompts.is_empty() {
            return None;
        }
        let first = self.blocks.partition_point(|b| b.range.end < at);
        (first..self.blocks.len())
            .take_while(|b| self.blocks[*b].range.start <= at)
            .find(|b| {
                self.prompt(*b)
                    .is_some_and(|(call, _)| call.start <= at && at <= call.end)
            })
    }

    /// Patch to take prompt `block` out. The empty line it leaves is where
    /// the writing goes.
    pub fn clear_prompt(&self, block: usize) -> Option<Patch> {
        let (range, _) = self.prompt(block)?;
        Some(Patch {
            range,
            text: String::new(),
        })
    }

    /// Patch to make the words of prompt `block` the document's own.
    pub fn keep_prompt(&self, block: usize) -> Option<Patch> {
        let (range, words) = self.prompt(block)?;
        Some(Patch {
            range,
            text: self.source()[words].to_string(),
        })
    }
}
