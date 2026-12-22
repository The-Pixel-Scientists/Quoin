//! Linked frames (#39): text that runs on from one frame to the next.
//!
//! Frames with the same `link: "story-1"` share their text, which fills
//! them in the order they are written, so in page order. The words can be
//! written in any of them; Quoin keeps them where the person wrote them.
//! Taking a frame out of the chain never takes words with it.

use std::ops::Range;

use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::{Document, EditError, Patch, find_node_at, string_literal};

/// The argument that names a frame's story.
const LINK: &str = "link";

/// The text of a plain string in the source, such as `"story-1"`.
pub(crate) fn plain_string(node: &SyntaxNode) -> Option<String> {
    let text = node.leaf_text();
    (node.kind() == SyntaxKind::Str && !text.contains('\\'))
        .then(|| text.trim_matches('"').to_string())
}

impl Document {
    /// Patch to run the text of the frame at `from` on into the one at
    /// `to`, which must not be linked yet. `page` lists the frames on the
    /// page of `from`. When `to` is among them its call moves to just after
    /// `from`, since text fills frames in the order they are written.
    /// Answers the patch and where the call at `to` is afterwards.
    pub fn link_frame(
        &self,
        from: Range<usize>,
        to: Range<usize>,
        page: &[Range<usize>],
    ) -> Result<(Patch, Range<usize>), EditError> {
        self.movable_frame(&from)?;
        self.movable_frame(&to)?;
        let frames = self.frames();
        let at = |r: &Range<usize>| frames.iter().position(|f| f.range == *r);
        let (Some(from), Some(to)) = (at(&from), at(&to)) else {
            return Err(EditError::WrongKind);
        };
        if from == to || frames[to].link.is_some() {
            return Err(EditError::WrongKind);
        }
        let mut next = self.clone();
        let link = match &frames[from].link {
            Some(link) => link.clone(),
            None => {
                let link = (1..)
                    .map(|n| format!("story-{n}"))
                    .find(|name| frames.iter().all(|f| f.link.as_ref() != Some(name)))
                    .unwrap_or_default();
                next.write_link(from, &link)?;
                link
            }
        };
        next.write_link(to, &link)?;

        let mut stack: Vec<usize> = page.iter().filter_map(at).collect();
        stack.sort_unstable();
        stack.dedup();
        let mut lands = to;
        if stack.contains(&from) && stack.contains(&to) {
            let mut order = stack.clone();
            order.retain(|&i| i != to);
            let after = order.iter().take_while(|&&i| i != from).count() + 1;
            order.insert(after, to);
            lands = stack[after];
            if order != stack {
                let patch = next.reorder_frames(&stack, &order)?;
                next.apply(&patch)?;
            }
        }
        let call = next.frames()[lands].range.clone();
        Ok((self.patch_to(next.source()), call))
    }

    /// Patch to take the frame at `call` out of its chain, or with `rest`
    /// every frame after it. The words stay in the chain. A chain of one
    /// frame is no chain, so its last frame loses its link too.
    pub fn unlink_frame(&self, call: Range<usize>, rest: bool) -> Result<Patch, EditError> {
        let next = self.unlinked(&call, rest)?;
        Ok(self.patch_to(next.source()))
    }

    /// The document with the frame at `call`, or those after it, unlinked.
    pub(crate) fn unlinked(&self, call: &Range<usize>, rest: bool) -> Result<Document, EditError> {
        let frames = self.frames();
        let this = frames
            .iter()
            .position(|f| f.range == *call)
            .ok_or(EditError::WrongKind)?;
        let link = frames[this].link.clone().ok_or(EditError::WrongKind)?;
        let (leave, stay): (Vec<usize>, Vec<usize>) = (0..frames.len())
            .filter(|&i| frames[i].link.as_ref() == Some(&link))
            .partition(|&i| if rest { i > this } else { i == this });
        if leave.is_empty() {
            return Err(EditError::NoNeighbour);
        }
        let mut next = self.clone();
        for &i in &leave {
            // To the next frame of the chain, or else the last one.
            let after = stay.iter().find(|&&s| s > i);
            if let Some(&to) = after.or(stay.last()) {
                next.move_words(i, to, after.is_some())?;
            }
        }
        for &i in &leave {
            next.erase_link(i)?;
        }
        if let [alone] = stay[..] {
            next.erase_link(alone)?;
        }
        Ok(next)
    }

    /// The range of the `frame`th frame's words, inside their brackets.
    fn frame_words(&self, frame: usize) -> Option<Range<usize>> {
        let start = self.frames().get(frame)?.range.start + 1;
        let call = find_node_at(self.src.root(), 0, start, SyntaxKind::FuncCall)?;
        let mut at = start;
        let mut found = None;
        for part in call.children() {
            if part.kind() == SyntaxKind::Args {
                let mut inner = at;
                for arg in part.children() {
                    if arg.kind() == SyntaxKind::ContentBlock {
                        found = Some(inner + 1..inner + arg.len() - 1);
                    }
                    inner += arg.len();
                }
            }
            at += part.len();
        }
        found
    }

    /// Moves the words of one frame to the start or the end of another's.
    fn move_words(&mut self, from: usize, to: usize, first: bool) -> Result<(), EditError> {
        let range = self.frame_words(from).ok_or(EditError::WrongKind)?;
        let words = self.source()[range.clone()].trim().to_string();
        if words.is_empty() {
            return Ok(());
        }
        self.apply(&Patch {
            range,
            text: String::new(),
        })?;
        let range = self.frame_words(to).ok_or(EditError::WrongKind)?;
        let there = self.source()[range.clone()].trim();
        let text = match (there.is_empty(), first) {
            (true, _) => words,
            (false, true) => format!("{words}\n\n{there}"),
            (false, false) => format!("{there}\n\n{words}"),
        };
        self.apply(&Patch { range, text })?;
        Ok(())
    }

    fn write_link(&mut self, frame: usize, link: &str) -> Result<(), EditError> {
        let call = self.frames()[frame].range.clone();
        let patch = self.set_named_arg(call, LINK, &string_literal(link))?;
        self.apply(&patch)?;
        Ok(())
    }

    fn erase_link(&mut self, frame: usize) -> Result<(), EditError> {
        let call = self.frames()[frame].range.clone();
        let Some(patch) = self.remove_named_arg(&call, LINK)? else {
            return Ok(());
        };
        self.apply(&patch)?;
        Ok(())
    }

    /// Patch to take the named argument `name` out of the owned call at
    /// `call`, with the comma that parted it from the others.
    fn remove_named_arg(
        &self,
        call: &Range<usize>,
        name: &str,
    ) -> Result<Option<Patch>, EditError> {
        self.owned_block_for(call)?;
        let node = find_node_at(self.src.root(), 0, call.start + 1, SyntaxKind::FuncCall)
            .ok_or(EditError::WrongKind)?;
        let mut at = call.start + 1;
        for part in node.children() {
            if part.kind() == SyntaxKind::Args {
                // Where the argument before ends, or the open bracket.
                let mut before = at + 1;
                let mut first = true;
                let mut inner = at;
                for arg in part.children() {
                    let end = inner + arg.len();
                    if arg.kind() == SyntaxKind::Named
                        && arg
                            .children()
                            .next()
                            .is_some_and(|key| key.leaf_text() == name)
                    {
                        let rest = &self.source()[end..];
                        let comma = rest.trim_start().strip_prefix(',').map(str::trim_start);
                        let range = match comma {
                            // The first argument takes the comma after it.
                            Some(after) if first => inner..end + rest.len() - after.len(),
                            _ => before..end,
                        };
                        return Ok(Some(Patch {
                            range,
                            text: String::new(),
                        }));
                    }
                    if !arg.kind().is_trivia()
                        && !matches!(arg.kind(), SyntaxKind::LeftParen | SyntaxKind::Comma)
                    {
                        before = end;
                        first = false;
                    }
                    inner = end;
                }
            }
            at += part.len();
        }
        Ok(None)
    }
}
