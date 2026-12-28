// SPDX-License-Identifier: AGPL-3.0-or-later
//! A page break after which the pages count from the start again (issue
//! #447), as after front matter that is numbered i, ii, iii:
//!
//! ```typ
//! #pagebreak(to: "odd")
//! #set page(numbering: "1")
//! #counter(page).update(1)
//! #pagebreak(weak: true)
//! ```
//!
//! The rule is only there where the numbers look otherwise from there on.
//! Without the break at the end, Typst counts only once the header of the
//! page is drawn, and a number up there would be wrong on that page. Together
//! they are one block, locked, that the interface shows as a page break.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::{APPENDIX, Block, BlockKind, Document, EditError, NextPage};

/// The number that the pages count on from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Restart {
    pub from: usize,
    /// How the numbers look from there on, as the Typst for it: `"1"` or
    /// `"i"`. As before where it does not say.
    #[serde(default)]
    pub look: Option<String>,
}

const BREAK: &str = "#pagebreak(";
const LOOK: &str = "\n#set page(numbering: ";
const COUNT: &str = "\n#counter(page).update(";
const END: &str = ")\n#pagebreak(weak: true)";

/// Highest number that pages can start at.
const MOST: usize = 9999;

impl Restart {
    /// It in Typst, with the new page it starts.
    ///
    /// # Errors
    ///
    /// When the number or the look is none that can be written.
    pub fn write(&self, next: NextPage) -> Result<String, EditError> {
        let plain = |look: &String| {
            let inside = look.strip_prefix('"').and_then(|l| l.strip_suffix('"'));
            inside.is_some_and(|i| !i.is_empty() && !i.contains(['"', '\\', '\n']))
        };
        if self.from > MOST || !self.look.iter().all(plain) {
            return Err(EditError::OutOfBounds);
        }
        let to = match next {
            NextPage::Any => "",
            NextPage::Odd => "to: \"odd\"",
            NextPage::Even => "to: \"even\"",
        };
        let look = self.look.as_ref();
        let look = look.map_or(String::new(), |l| format!("{LOOK}{l})"));
        Ok(format!("{BREAK}{to}){look}{COUNT}{}{END}", self.from))
    }

    /// One that `text` starts with, with how long it is.
    fn read(text: &str) -> Option<(usize, NextPage, Self)> {
        let rest = text.strip_prefix(BREAK)?;
        let (to, rest) = rest.split_once(')')?;
        let next = match to {
            "" => NextPage::Any,
            "to: \"odd\"" => NextPage::Odd,
            "to: \"even\"" => NextPage::Even,
            _ => return None,
        };
        let (look, rest) = match rest.strip_prefix(LOOK) {
            Some(rest) => {
                let end = rest.strip_prefix('"')?.find('"')? + 2;
                (
                    Some(rest[..end].to_string()),
                    rest[end..].strip_prefix(')')?,
                )
            }
            None => (None, rest),
        };
        let rest = rest.strip_prefix(COUNT)?;
        let figures = rest.find(|c: char| !c.is_ascii_digit())?;
        let from = rest[..figures].parse().ok()?;
        let rest = rest[figures..].strip_prefix(END)?;
        let line = rest.lines().next().unwrap_or_default();
        let made = Self { from, look };
        line.trim()
            .is_empty()
            .then(|| (text.len() - rest.len(), next, made))
    }
}

/// Makes one block of each page break after which the pages count again.
pub(crate) fn join(blocks: &mut Vec<Block>, text: &str) {
    let mut from = 0;
    while let Some(at) = blocks[from..]
        .iter()
        .position(|b| b.kind == BlockKind::Paragraph && text[b.range.clone()].starts_with(BREAK))
    {
        let first = from + at;
        from = first + 1;
        let start = blocks[first].range.start;
        let Some((len, ..)) = Restart::read(&text[start..]) else {
            continue;
        };
        let last = blocks[first..]
            .iter()
            .position(|b| b.range.end >= start + len);
        let Some(last) = last.map(|n| first + n) else {
            continue;
        };
        // Words on the line after it are in the same paragraph as its end.
        if !text[start + len..blocks[last].range.end].trim().is_empty() {
            continue;
        }
        let whole = Block {
            kind: BlockKind::Locked,
            range: start..blocks[last].range.end,
            locked: Vec::new(),
            depth: 0,
        };
        blocks.splice(first..=last, [whole]);
    }
}

/// Makes one block of the rule that letters the appendices and the count that
/// starts again there (issue #491), so that neither goes without the other.
pub(crate) fn join_letters(blocks: &mut Vec<Block>, text: &str) {
    let starts = |b: &Block| {
        let rest = &text[b.range.start..];
        rest.starts_with(APPENDIX) || rest == APPENDIX.trim_end()
    };
    let Some(first) = blocks.iter().position(starts) else {
        return;
    };
    let start = blocks[first].range.start;
    let end = start + APPENDIX.trim_end().len();
    let last = blocks.iter().position(|b| b.range.end >= end);
    let Some(last) = last.filter(|l| text[blocks[*l].range.clone()].len() <= end - start) else {
        return;
    };
    let whole = Block {
        kind: BlockKind::Locked,
        range: start..blocks[last].range.end.max(end),
        locked: Vec::new(),
        depth: 0,
    };
    blocks.splice(first..=last, [whole]);
}

impl Document {
    /// What the page break in `block` has the pages count from, and which
    /// page it goes on to. `None` for another block.
    pub(crate) fn restart(&self, block: usize) -> Option<(NextPage, Restart)> {
        let b = self.blocks().get(block)?;
        let (_, next, restart) = (b.kind == BlockKind::Locked)
            .then(|| Restart::read(&self.source()[b.range.clone()]))??;
        Some((next, restart))
    }

    /// The page breaks after which the pages count from the start again.
    pub fn restarts(&self) -> Vec<(Range<usize>, NextPage, Restart)> {
        let all = 0..self.blocks().len();
        all.filter_map(|i| {
            let (next, restart) = self.restart(i)?;
            let range = self.blocks()[i].range.clone();
            let whole = self.source()[range.clone()].trim_end();
            Some((range.start..range.start + whole.len(), next, restart))
        })
        .collect()
    }
}
