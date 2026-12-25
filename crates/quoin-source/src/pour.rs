//! Putting things in a template's slots (#31): text and pictures from
//! outside, and writing moved from elsewhere in the document. Each answers
//! one patch, so one Undo takes it back, and where the cursor goes after.
//!
//! What is already in a slot stays, with the new arrival after it. The one
//! exception is a picture put in a picture slot, which takes the place of
//! the picture there.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use crate::{
    BlockKind, Document, EditError, Patch, Slot, SlotKind, callee_name, count_errors,
    mark_at_start, string_literal,
};

const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// Whether `range` cuts `node` only where there are words: it may hold a
/// call or an equation whole, with its `#`, or lie in words that a call has
/// between brackets, but never start or end inside code.
fn in_words(node: &LinkedNode<'_>, range: &Range<usize>) -> bool {
    let meets = |r: &Range<usize>| r.start < range.end && r.end > range.start;
    let mut hash = None;
    for child in node.children().filter(|c| c.kind() != SyntaxKind::Space) {
        let r = child.range();
        let from = hash.take().unwrap_or(r.start);
        if child.kind() == SyntaxKind::Hash {
            hash = Some(r.start);
            continue;
        }
        if !meets(&r) || (range.start <= from && r.end <= range.end) {
            continue;
        }
        let words = matches!(
            child.kind(),
            SyntaxKind::Text
                | SyntaxKind::Markup
                | SyntaxKind::Strong
                | SyntaxKind::Emph
                | SyntaxKind::Star
                | SyntaxKind::Underscore
                | SyntaxKind::Shorthand
                | SyntaxKind::SmartQuote
                | SyntaxKind::Escape
        );
        let inside = if words {
            in_words(&child, range)
        } else {
            words_within(&child, range).is_some_and(|c| in_words(&c, range))
        };
        if !inside {
            return false;
        }
    }
    true
}

/// The words between brackets inside `node` that hold the whole `range`.
fn words_within<'a>(node: &LinkedNode<'a>, range: &Range<usize>) -> Option<LinkedNode<'a>> {
    node.children().find_map(|c| {
        let r = c.range();
        if r.start > range.start || r.end < range.end {
            return None;
        }
        if c.kind() == SyntaxKind::Markup {
            Some(c)
        } else {
            words_within(&c, range)
        }
    })
}

impl Document {
    /// Patch to put plain `text` at the end of the slot `name`. In a slot
    /// for a line, line breaks become spaces.
    pub fn text_to_slot(&self, name: &str, text: &str) -> Result<(Patch, usize), EditError> {
        let slot = self.slot_named(name)?;
        let one_line;
        let text = if slot.kind == SlotKind::Line {
            one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
            &one_line
        } else {
            text.trim_matches(['\r', '\n'])
        };
        if text.trim().is_empty() {
            return Err(EditError::NothingToMove);
        }
        let (mut next, at) = self.with_room_in(name)?;
        let patch = next.paste_text(at, text)?;
        next.apply(&patch)?;
        let caret = patch.range.start + patch.text.trim_end_matches('\n').len();
        Ok((self.whole_blocks_to(&next), caret))
    }

    /// Patch to put the picture `file`, a path from the document's folder,
    /// in the slot `name`. In a picture slot that has a picture it takes
    /// that one's place, keeping its size but not its alt text, which was
    /// about the other picture. The cursor goes to the picture.
    pub fn picture_to_slot(&self, name: &str, file: &str) -> Result<(Patch, usize), EditError> {
        let slot = self.slot_named(name)?;
        let path = string_literal(&format!("/{}", file.trim_start_matches('/')));
        if slot.kind == SlotKind::Picture
            && let Some(patch) = self.swap_picture(&slot.content, &path)
        {
            let at = patch.range.start;
            return Ok((patch, at));
        }
        let (mut next, at) = self.with_room_in(name)?;
        next.apply(&Patch {
            range: at..at,
            text: format!("#image({path})"),
        })?;
        Ok((self.whole_blocks_to(&next), at))
    }

    /// Patch to move what is at `range` to the end of the slot `name`. Part
    /// of one paragraph moves on its own; anything else moves as whole
    /// blocks. Apply it with [`Document::apply_locked`]: Typst the editor
    /// leaves alone may move, unchanged, with the rest.
    pub fn move_to_slot(
        &self,
        range: Range<usize>,
        name: &str,
    ) -> Result<(Patch, usize), EditError> {
        let slot = self.slot_named(name)?;
        let s = self.source();
        if range.start >= range.end
            || range.end > s.len()
            || !s.is_char_boundary(range.start)
            || !s.is_char_boundary(range.end)
        {
            return Err(EditError::NothingToMove);
        }
        let (rest, moved) = match self.words_at(&range) {
            Some(cut) => cut,
            None => self.blocks_at(&range, slot.kind)?,
        };
        let next = Document::open(rest, self.config.clone());
        let (mut next, at) = next.with_room_in(name)?;
        next.apply(&Patch {
            range: at..at,
            text: moved.clone(),
        })?;
        Ok((self.whole_blocks_to(&next), at + moved.len()))
    }

    fn slot_named(&self, name: &str) -> Result<Slot, EditError> {
        self.slots()
            .into_iter()
            .find(|s| s.name == name)
            .ok_or(EditError::UnknownSlot)
    }

    /// The document with an empty line at the end of the slot `name`, and
    /// where that line is.
    fn with_room_in(&self, name: &str) -> Result<(Document, usize), EditError> {
        let slot = self.slot_named(name)?;
        let mut next = self.clone();
        let (patch, at) = if slot.empty {
            self.open_slot(name)?
        } else {
            let inner = &self.source()[slot.content.clone()];
            let end = slot.content.start + inner.trim_end_matches(SPACE).len();
            let last = slot.content.end == self.source().len();
            let patch = Patch {
                range: end..slot.content.end,
                text: "\n".repeat(if last { 3 } else { 4 }),
            };
            (patch, end + 2)
        };
        next.apply(&patch)?;
        Ok((next, at))
    }

    /// Part of one paragraph's words, taken out: the source without them,
    /// and the words as a paragraph of their own. Nothing when `range` is
    /// not that, or is the whole paragraph.
    fn words_at(&self, range: &Range<usize>) -> Option<(String, String)> {
        let block = self.owned_block_for(range).ok()?;
        let whole = self.source()[block.range.clone()].trim_end_matches(SPACE);
        let words = self.source()[range.clone()].trim_matches(SPACE);
        if block.kind != BlockKind::Paragraph || words.is_empty() || words.len() >= whole.len() {
            return None;
        }
        // A picture or other call is code: without its `#`, or away from the
        // brackets it sits in, it would turn into words.
        if !in_words(&LinkedNode::new(self.src.root()), range) {
            return None;
        }
        // Half of a bold phrase cannot stand alone.
        if count_errors(&typst_syntax::parse(words)) > 0 {
            return None;
        }
        let mut rest = self.clone();
        let cut = rest.delete_range(range.clone()).ok()?;
        rest.apply(&cut).ok()?;
        // "= 5" in the middle of a sentence is not a heading at its start.
        let moved = match mark_at_start(words) {
            Some(at) => format!("{}\\{}", &words[..at], &words[at..]),
            None => words.to_string(),
        };
        Some((rest.source().to_string(), moved))
    }

    /// The whole blocks `range` touches, taken out: the source without
    /// them, and them.
    fn blocks_at(
        &self,
        range: &Range<usize>,
        kind: SlotKind,
    ) -> Result<(String, String), EditError> {
        let s = self.source();
        let touched: Vec<usize> = (0..self.blocks.len())
            .filter(|&i| {
                let b = &self.blocks[i];
                b.kind != BlockKind::Break
                    && b.range.start < range.end
                    && b.range.start + s[b.range.clone()].trim_end_matches(SPACE).len()
                        > range.start
            })
            .collect();
        let (Some(&first), Some(&last)) = (touched.first(), touched.last()) else {
            return Err(EditError::NothingToMove);
        };
        for &i in &touched {
            if self.slot_marker(i).is_some() {
                return Err(EditError::SeveralSlots);
            }
            let text = &s[self.blocks[i].range.clone()];
            let rules = ["#set ", "#show", "#import ", "#include ", "#let "];
            if self.blocks[i].kind == BlockKind::Locked && rules.iter().any(|r| text.starts_with(r))
            {
                return Err(EditError::Locked);
            }
        }
        // What is nested under a list item goes with it.
        let last = self.subtree(last).map_or(last, |r| r.end - 1);
        let start = self.blocks[first].range.start;
        let end = self.blocks[last].range.end;
        let end = start + s[start..end].trim_end_matches(SPACE).len();

        // An item from inside a list comes out to the edge.
        let lead = s[..start].len() - s[..start].trim_end_matches([' ', '\t']).len();
        let start = start - lead;
        let mut moved = s[start..end]
            .split('\n')
            .map(|line| {
                let own = line.len() - line.trim_start_matches([' ', '\t']).len();
                &line[own.min(lead)..]
            })
            .collect::<Vec<_>>()
            .join("\n");
        if kind == SlotKind::Line && first == last {
            moved = match self.blocks[first].kind {
                BlockKind::Heading(_) => moved.trim_start_matches('=').trim_start().to_string(),
                BlockKind::ListItem | BlockKind::TickItem(_) | BlockKind::EnumItem
                    if !moved.contains('\n') =>
                {
                    moved[crate::sign_len(&moved)..].trim_start().to_string()
                }
                _ => moved,
            };
        }
        if moved.trim().is_empty() {
            return Err(EditError::NothingToMove);
        }

        // Of the space before and after, the wider stays, so a list stays
        // one list and paragraphs stay apart.
        let before = s[..start].trim_end_matches(SPACE);
        let after = s[end..].trim_start_matches(SPACE);
        let above = &s[before.len()..start];
        let below = &s[end..s.len() - after.len()];
        let lines = |t: &str| t.matches('\n').count();
        let gap = if before.is_empty() {
            ""
        } else if after.is_empty() {
            "\n"
        } else if lines(above) > lines(below) {
            above
        } else {
            below
        };
        Ok((format!("{before}{gap}{after}"), moved))
    }

    /// Patch to show `path`, a string in Typst, in place of the first
    /// picture in `range`. Nothing when there is none.
    fn swap_picture(&self, range: &Range<usize>, path: &str) -> Option<Patch> {
        let mut stack = vec![LinkedNode::new(self.src.root())];
        while let Some(node) = stack.pop() {
            let r = node.range();
            if r.end <= range.start || r.start >= range.end {
                continue;
            }
            if node.kind() == SyntaxKind::FuncCall
                && node
                    .children()
                    .next()
                    .and_then(|c| callee_name(c.get()))
                    .as_deref()
                    == Some("image")
            {
                let args = node.children().find(|c| c.kind() == SyntaxKind::Args)?;
                let kept: String = args
                    .children()
                    .filter(|a| a.kind() == SyntaxKind::Named)
                    .map(|a| &self.source()[a.range()])
                    .filter(|a| a.split(':').next().map(str::trim) != Some("alt"))
                    .map(|a| format!(", {a}"))
                    .collect();
                return Some(Patch {
                    range: r,
                    text: format!("image({path}{kept})"),
                });
            }
            let mut kids: Vec<_> = node.children().collect();
            kids.reverse();
            stack.extend(kids);
        }
        None
    }

    /// One patch from this document to `next`, over whole blocks of both,
    /// so that it cuts into nothing whichever way it is applied.
    fn whole_blocks_to(&self, next: &Document) -> Patch {
        let (a, b) = (self.source(), next.source());
        let mut start = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
        let most = a.len().min(b.len()) - start;
        let mut tail = a
            .bytes()
            .rev()
            .zip(b.bytes().rev())
            .take(most)
            .take_while(|(x, y)| x == y)
            .count();
        // Out to the edges of the blocks there, until neither side has one
        // that crosses.
        loop {
            let (was_start, was_tail) = (start, tail);
            for doc in [self, next] {
                let len = doc.source().len();
                for block in &doc.blocks {
                    let r = &block.range;
                    if r.start < start && start < r.end {
                        start = r.start;
                    }
                    let end = len - tail;
                    if r.start < end && end < r.end {
                        tail = len - r.end;
                    }
                }
            }
            if (start, tail) == (was_start, was_tail) {
                break;
            }
        }
        Patch {
            range: start..a.len() - tail,
            text: b[start..b.len() - tail].to_string(),
        }
    }
}
