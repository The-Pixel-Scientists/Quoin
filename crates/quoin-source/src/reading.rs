//! A block's words as one line of text, and edits asked for in those words.
//!
//! Something that reads the document rather than clicking in it, such as an
//! assistant the person has connected, has no cursor: it says "in block 4,
//! change this phrase to that". These functions find the phrase in the text
//! a reader sees, across soft line breaks, escapes and emphasis, and answer
//! with the smallest patch that makes the change. Every patch is tried on a
//! copy first and must read back as asked with every other block as it was,
//! so an edit asked for this way can never change locked source or a
//! neighbour.

use std::ops::Range;

use crate::{Arg, Block, BlockKind, BlockView, Document, EditError, Inline, ItemSign, Mark, Patch};
use crate::{escape_text, is_item};

/// Why an edit asked for in words was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhraseError {
    /// No block reads that way.
    NotFound,
    /// More than one place does: the blocks they are in, one per match.
    Several(Vec<usize>),
    /// The words that change are part plain and part emphasised, or touch
    /// maths, a reference or anything else that is not plain text.
    CrossesMarkup,
    /// The text reads as asked already.
    Same,
    /// Nothing would be left of the block.
    Empties,
    /// The source mapper refused it.
    Edit(EditError),
}

impl From<EditError> for PhraseError {
    fn from(e: EditError) -> Self {
        Self::Edit(e)
    }
}

/// One character as a reader sees it, and the source that draws it.
#[derive(Debug, Clone)]
pub(crate) struct Cell {
    pub(crate) ch: char,
    pub(crate) range: Range<usize>,
    /// The marks around it when it is plain text; `None` when it stands for
    /// something that is not text.
    marks: Option<Vec<Mark>>,
}

impl Cell {
    /// Something other than words.
    pub(crate) fn thing(ch: char, range: Range<usize>) -> Self {
        Self {
            ch,
            range,
            marks: None,
        }
    }

    pub(crate) fn is_text(&self) -> bool {
        self.marks.is_some()
    }
}

fn stand_in(text: &str, range: &Range<usize>, out: &mut Vec<Cell>) {
    out.extend(text.chars().map(|ch| Cell {
        ch,
        range: range.clone(),
        marks: None,
    }));
}

pub(crate) fn cells(inlines: &[Inline], out: &mut Vec<Cell>) {
    for i in inlines {
        match i {
            Inline::Text {
                text,
                range,
                exact: true,
                marks,
            } => out.extend(text.char_indices().map(|(at, ch)| Cell {
                ch,
                range: range.start + at..range.start + at + ch.len_utf8(),
                marks: Some(marks.clone()),
            })),
            // An escape, a dash or a soft line break is one character and
            // changes as a whole. A paragraph break inside a note is not text.
            Inline::Text {
                text, range, marks, ..
            } => {
                let single = text.chars().count() == 1;
                out.extend(text.chars().map(|ch| Cell {
                    ch,
                    range: range.clone(),
                    marks: single.then(|| marks.clone()),
                }));
            }
            Inline::Chip { label, range } => stand_in(&format!("[locked: {label}]"), range, out),
            Inline::Math { source, range, .. } => stand_in(source, range, out),
            Inline::Raw { text, range, .. } => stand_in(&format!("`{text}`"), range, out),
            Inline::Ref { target, range, .. } => stand_in(&format!("@{target}"), range, out),
            Inline::Link { url, range } => stand_in(url, range, out),
            Inline::Linebreak { range } => stand_in(" ", range, out),
            Inline::Item {
                sign,
                number,
                level,
                range,
                ..
            } => {
                let sign = match sign {
                    ItemSign::Heading => "=".repeat(*level),
                    _ => number.map_or("-".into(), |n| format!("{n}.")),
                };
                stand_in(&format!(" {sign} "), range, out);
            }
            Inline::Call {
                name, args, range, ..
            } => call(name, args, range, out),
            Inline::Label { .. } | Inline::Comment { .. } => {}
        }
    }
}

/// `[footnote: Its words]`, `[figure: [image: "a.png"]; caption: Its words]`.
fn call(name: &str, args: &[Arg], range: &Range<usize>, out: &mut Vec<Cell>) {
    stand_in(&format!("[{name}"), range, out);
    for (n, arg) in args.iter().enumerate() {
        stand_in(if n == 0 { ": " } else { "; " }, range, out);
        let (Arg::Content { name, .. }
        | Arg::Value { name, .. }
        | Arg::Call { name, .. }
        | Arg::Chip { name, .. }) = arg;
        if let Some(name) = name {
            stand_in(&format!("{name}: "), range, out);
        }
        match arg {
            Arg::Content { inlines, .. } => cells(inlines, out),
            Arg::Value { source, range, .. } => stand_in(source, range, out),
            Arg::Call {
                callee,
                args,
                range,
                ..
            } => call(callee, args, range, out),
            Arg::Chip { range, .. } => stand_in("[locked]", range, out),
        }
    }
    stand_in("]", range, out);
}

/// `c` as it is on a keyboard: any space for any space, and straight quotes
/// for curly ones, which Typst draws alike.
pub(crate) fn plain_letter(c: char) -> char {
    match c {
        '\u{a0}' | '\u{202f}' | '\t' => ' ',
        '‘' | '’' => '\'',
        '“' | '”' => '"',
        c => c,
    }
}

/// Whether two characters read the same.
fn alike(a: char, b: char) -> bool {
    plain_letter(a) == plain_letter(b)
}

pub(crate) fn same_reading(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    a.chars().count() == b.chars().count() && a.chars().zip(b.chars()).all(|(a, b)| alike(a, b))
}

impl BlockView {
    /// The block's words on one line. Anything that is not text stands in
    /// square brackets, such as `[footnote: Its words]`.
    pub fn reading(&self) -> String {
        let mut out = Vec::new();
        cells(&self.inlines, &mut out);
        let all: String = out.iter().map(|c| c.ch).collect();
        // The line break that ends the block is not part of its words.
        all.trim().to_string()
    }
}

impl Document {
    /// Patch to change `find` to `with`, where `find` is a phrase as
    /// [`BlockView::reading`] gives it. It must be there exactly once: in
    /// `block`, or in the whole document when that is `None`. Only the
    /// characters that differ are touched, so emphasis and notes elsewhere
    /// in the phrase are kept. A prompt becomes words of the document's own.
    pub fn replace_phrase(
        &self,
        block: Option<usize>,
        find: &str,
        with: &str,
    ) -> Result<Patch, PhraseError> {
        if with.contains(['\n', '\r']) {
            return Err(EditError::LineBreak.into());
        }
        if find == with {
            return Err(PhraseError::Same);
        }
        let want: Vec<char> = find.chars().collect();
        if want.is_empty() {
            return Err(PhraseError::NotFound);
        }
        let mut found: Vec<(usize, usize, Vec<Cell>)> = Vec::new();
        for b in self.view() {
            if block.is_some_and(|only| only != b.index) {
                continue;
            }
            let mut row = Vec::new();
            cells(&b.inlines, &mut row);
            let mut i = 0;
            while i + want.len() <= row.len() {
                if row[i..i + want.len()]
                    .iter()
                    .zip(&want)
                    .all(|(c, w)| alike(c.ch, *w))
                {
                    found.push((b.index, i, row.clone()));
                    i += want.len();
                } else {
                    i += 1;
                }
            }
        }
        let (index, first, row) = match found.len() {
            0 => return Err(PhraseError::NotFound),
            1 => found.remove(0),
            _ => return Err(PhraseError::Several(found.iter().map(|f| f.0).collect())),
        };
        // Leave alone what the two phrases share at either end. They are
        // compared as given, so that a plain space can become one that does
        // not break, though the two read alike.
        let new: Vec<char> = with.chars().collect();
        let shared = new.len().min(want.len());
        let head = (0..shared).take_while(|&k| want[k] == new[k]).count();
        let tail = (0..shared - head)
            .take_while(|&k| want[want.len() - 1 - k] == new[new.len() - 1 - k])
            .count();
        let changed = first + head..first + want.len() - tail;
        let middle: String = new[head..new.len() - tail].iter().collect();
        let mut reads: String = row[..changed.start].iter().map(|c| c.ch).collect();
        reads.push_str(&middle);
        reads.extend(row[changed.end..].iter().map(|c| c.ch));
        if reads.trim().is_empty() {
            return Err(PhraseError::Empties);
        }
        let range = self.source_of(&row, changed, middle.is_empty())?;
        let s = self.source();
        let patch = Patch {
            text: escape_text(
                &middle,
                s[..range.start].chars().next_back(),
                s[range.end..].chars().next(),
            ),
            range,
        };
        if s[patch.range.clone()] == patch.text {
            return Err(PhraseError::Same);
        }
        self.reads_back(&patch, |before, after| {
            before.len() == after.len()
                && before.iter().zip(after).all(|(b, a)| {
                    if b.index == index {
                        a.kind == b.kind && same_reading(&a.reading(), &reads)
                    } else {
                        a.kind == b.kind && a.reading() == b.reading()
                    }
                })
        })?;
        // A prompt is never printed, so what is written over it is not one.
        Ok(match self.prompt(index) {
            Some((call, words)) => {
                let (open, close) = self.prompt_signs(index);
                let before = &s[words.start..patch.range.start];
                let after = &s[patch.range.end..words.end];
                Patch {
                    text: [&open, before, &patch.text, after, close].concat(),
                    range: call,
                }
            }
            None => patch,
        })
    }

    /// The source behind the cells in `at`, which must be plain text under
    /// one set of marks. With no cells, the place between two of them.
    pub(crate) fn source_of(
        &self,
        row: &[Cell],
        at: Range<usize>,
        deleting: bool,
    ) -> Result<Range<usize>, PhraseError> {
        if at.is_empty() {
            // Between plain and emphasised text, new words are plain.
            let before = at.start.checked_sub(1).and_then(|i| row.get(i));
            let after = row.get(at.start);
            let depth = |c: &&Cell| c.marks.as_ref().map(Vec::len);
            let place = match (
                before.and_then(|c| depth(&c)),
                after.and_then(|c| depth(&c)),
            ) {
                (Some(b), Some(a)) if a < b => after.map(|c| c.range.start),
                (Some(_), _) => before.map(|c| c.range.end),
                (None, Some(_)) => after.map(|c| c.range.start),
                (None, None) => None,
            };
            return place.map(|p| p..p).ok_or(PhraseError::CrossesMarkup);
        }
        let row = &row[at];
        let marks = &row[0].marks;
        let whole = row.iter().all(|c| c.marks.is_some() && c.marks == *marks)
            && row.windows(2).all(|w| w[0].range.end == w[1].range.start);
        if !whole {
            return Err(PhraseError::CrossesMarkup);
        }
        let mut range = row[0].range.start..row[row.len() - 1].range.end;
        if deleting {
            // Taking out every emphasised word takes its markers too.
            let s = self.source().as_bytes();
            for _ in marks.iter().flatten() {
                let pair = (range.start.checked_sub(1).map(|i| s[i]), s.get(range.end));
                match pair {
                    (Some(a @ (b'*' | b'_')), Some(b)) if a == *b => {
                        range = range.start - 1..range.end + 1;
                    }
                    _ => break,
                }
            }
        }
        Ok(range)
    }

    /// Patch to add a block of `kind` holding `text` after `after` (and
    /// anything nested under it, for a list item in the same list), or at
    /// the end when that is `None`.
    pub fn insert_words(
        &self,
        after: Option<usize>,
        kind: BlockKind,
        text: &str,
    ) -> Result<Patch, PhraseError> {
        let text = text.trim();
        if text.contains(['\n', '\r']) {
            return Err(EditError::LineBreak.into());
        }
        if text.is_empty() {
            return Err(PhraseError::Empties);
        }
        let marker = match kind {
            BlockKind::Paragraph => String::new(),
            BlockKind::Heading(level @ 1..=6) => format!("{} ", "=".repeat(level.into())),
            BlockKind::Heading(_) => return Err(EditError::BadLevel.into()),
            BlockKind::ListItem => "- ".into(),
            BlockKind::TickItem(done) => crate::ticks::sign(done),
            BlockKind::EnumItem => "+ ".into(),
            _ => return Err(EditError::WrongKind.into()),
        };
        let before = if marker.is_empty() { '\n' } else { ' ' };
        let words = format!("{marker}{}", escape_text(text, Some(before), Some('\n')));
        let s = self.source();
        let blocks = self.blocks();
        let solid = |b: &&Block| b.kind != BlockKind::Break;
        let anchor = match after {
            Some(i) => Some(i).filter(|i| blocks.get(*i).as_ref().is_some_and(solid)),
            None => blocks.iter().rposition(|b| solid(&b)),
        };
        let (place, patch) = match anchor {
            None if after.is_some() => return Err(EditError::OutOfBounds.into()),
            None => (
                None,
                Patch {
                    range: s.len()..s.len(),
                    text: format!("{words}\n"),
                },
            ),
            Some(i) => {
                let beside = is_item(&kind) && is_item(&blocks[i].kind);
                let last = if beside { self.subtree(i)?.end - 1 } else { i };
                let end = self.solid(last).end;
                let rest = &s[end..];
                let gap = &rest[..rest.len() - rest.trim_start().len()];
                let mut text = if beside {
                    let indent = self.indent_of(blocks[i].range.start);
                    format!("\n{indent}{words}")
                } else {
                    format!("\n\n{words}")
                };
                if gap.len() < rest.len() {
                    let need = if beside { 1 } else { 2 };
                    for _ in gap.matches('\n').count()..need {
                        text.push('\n');
                    }
                }
                (
                    Some(last),
                    Patch {
                        range: end..end,
                        text,
                    },
                )
            }
        };
        self.reads_back(&patch, |before, after| {
            let new = place.map_or(0, |i| before.iter().take_while(|b| b.index <= i).count());
            let mut rest: Vec<&&BlockView> = after.iter().collect();
            if new >= rest.len() || rest.len() != before.len() + 1 {
                return false;
            }
            let added = rest.remove(new);
            added.kind == (&kind).into()
                && same_reading(&added.reading(), text)
                && before
                    .iter()
                    .zip(rest)
                    .all(|(b, a)| a.kind == b.kind && a.reading() == b.reading())
        })?;
        Ok(patch)
    }

    /// Patch to take out the block at `block`, with the items nested under
    /// it when it is a list item. A block that holds locked source stays.
    pub fn remove_block(&self, block: usize) -> Result<Patch, PhraseError> {
        let blocks = self.blocks();
        let b = blocks.get(block).ok_or(EditError::OutOfBounds)?;
        if matches!(b.kind, BlockKind::Break | BlockKind::Comment) {
            return Err(EditError::WrongKind.into());
        }
        let gone = if is_item(&b.kind) {
            self.subtree(block)?
        } else {
            block..block + 1
        };
        if blocks[gone.clone()]
            .iter()
            .any(|b| !b.kind.is_owned() || !b.locked.is_empty())
        {
            return Err(EditError::Locked.into());
        }
        let s = self.source();
        let start = s[..self.solid(gone.start).start].trim_end().len();
        let rest = &s[self.solid(gone.end - 1).end..];
        let end = s.len() - rest.trim_start().len();
        let above = &s[start..self.solid(gone.start).start];
        let below = &s[self.solid(gone.end - 1).end..end];
        // The wider of the two gaps stays, with the next line's own indent.
        let indent = &below[below.rfind('\n').map_or(below.len(), |i| i + 1)..];
        let kept = above[..above.rfind('\n').map_or(0, |i| i + 1)].to_string() + indent;
        let narrow = if start == 0 {
            indent.to_string()
        } else if end == s.len() || below.matches('\n').count() >= above.matches('\n').count() {
            below.to_string()
        } else {
            kept
        };
        let mut why = EditError::BreaksSyntax.into();
        for text in [narrow, format!("\n\n{indent}")] {
            let patch = Patch {
                range: start..end,
                text,
            };
            let tried = self.reads_back(&patch, |before, after| {
                let stay: Vec<_> = before.iter().filter(|b| !gone.contains(&b.index)).collect();
                stay.len() == after.len()
                    && stay
                        .iter()
                        .zip(after)
                        .all(|(b, a)| a.kind == b.kind && a.reading() == b.reading())
            });
            match tried {
                Ok(()) => return Ok(patch),
                Err(e) => why = e,
            }
        }
        Err(why)
    }

    /// A block's range without the white space at its end.
    fn solid(&self, block: usize) -> Range<usize> {
        let r = self.blocks()[block].range.clone();
        r.start..r.start + self.source()[r].trim_end().len()
    }

    /// Tries `patch` on a copy and checks the blocks before and after it,
    /// breaks left out.
    fn reads_back(
        &self,
        patch: &Patch,
        right: impl Fn(&[&BlockView], &[&BlockView]) -> bool,
    ) -> Result<(), PhraseError> {
        let mut copy = self.clone();
        copy.apply(patch)?;
        let (before, after) = (self.view(), copy.view());
        let solid = |v: &'_ [BlockView]| -> Vec<usize> {
            v.iter()
                .filter(|b| b.kind != crate::BlockKindView::Break)
                .map(|b| b.index)
                .collect()
        };
        let (b, a) = (solid(&before), solid(&after));
        let b: Vec<&BlockView> = b.iter().map(|i| &before[*i]).collect();
        let a: Vec<&BlockView> = a.iter().map(|i| &after[*i]).collect();
        if right(&b, &a) {
            Ok(())
        } else {
            Err(EditError::BreaksSyntax.into())
        }
    }
}
