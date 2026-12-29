//! A template's prompts: `#prompt[Say why you are writing.]`, a paragraph
//! that says what to write there, `#prompt(level: 1)[First story]`, a
//! heading that does, or `#prompt(style: speech)[What they say]`, a paragraph
//! in one of the template's styles. The template draws it in the preview and nowhere else.
//! Whatever is typed or pasted on it takes its place.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::styles::styled;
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

    /// The whole call and the words of a prompt with `at` among them that has
    /// other words beside it, and so is no block of its own.
    pub fn prompt_in_line(&self, at: usize) -> Option<(Range<usize>, Range<usize>)> {
        if self.config.prompts.is_empty() || self.prompt_at(at).is_some() {
            return None;
        }
        let mut node = LinkedNode::new(self.src.root());
        loop {
            node = node.children().find(|c| {
                let r = c.range();
                r.start < at && at < r.end
            })?;
            if node.kind() == SyntaxKind::FuncCall
                && let Some(call) = styled(&node, self.src.text())
                && self.config.prompts.contains(&call.name)
            {
                let within = call.body.start <= at && at <= call.body.end;
                return within.then_some((call.call, call.body));
            }
        }
    }

    /// The level of the heading that prompt `block` is for, if it is for one.
    pub fn prompt_level(&self, block: usize) -> Option<u8> {
        self.prompt(block)?;
        self.paragraph_call(block)?.level
    }

    /// What goes round the words that are written in place of prompt `block`:
    /// the signs of a heading before them, the call to a style, or nothing.
    pub fn prompt_signs(&self, block: usize) -> (String, &'static str) {
        let call = self.prompt(block).and_then(|_| self.paragraph_call(block));
        let Some(call) = call else {
            return (String::new(), "");
        };
        match (call.level, call.like) {
            _ if call.item => ("+ ".into(), ""),
            (Some(level), _) => ("=".repeat(level.into()) + " ", ""),
            (_, Some(style)) if self.config.paragraph_styles.contains(&style) => {
                (format!("#{style}["), "]")
            }
            _ => (String::new(), ""),
        }
    }

    /// Patch for prompt `block` to ask for no style, where it asks for one.
    pub(crate) fn prompt_plain(&self, block: usize) -> Option<Patch> {
        self.prompt(block)?;
        let call = self.paragraph_call(block)?;
        call.like?;
        Some(Patch {
            range: call.callee.end..call.body.start - 1,
            text: String::new(),
        })
    }

    /// Patch to put an empty paragraph or heading in place of prompt
    /// `block`, for the writing to go in.
    pub fn start_prompt(&self, block: usize) -> Option<Patch> {
        let (range, _) = self.prompt(block)?;
        let (open, close) = self.prompt_signs(block);
        Some(Patch {
            range,
            text: open + close,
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
        let (open, close) = self.prompt_signs(block);
        Some(Patch {
            range,
            text: open + &self.source()[words] + close,
        })
    }
}
