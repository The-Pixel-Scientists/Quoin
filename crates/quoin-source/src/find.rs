//! Find and replace over the text a reader sees.
//!
//! Only owned text is searched: locked chips, code, maths and raw text are
//! left alone, so a replacement can never rewrite code. A match may be bold
//! in part, or have a sign in it that the source writes with a backslash.

use std::ops::Range;

use crate::reading::{Cell, cells, plain_letter};
use crate::{Arg, BlockView, Document, EditError, Inline, Patch, escape_text};

impl Document {
    /// Source ranges of every match of `query` in the document's own text.
    pub fn find_text(&self, query: &str, match_case: bool) -> Vec<Range<usize>> {
        let found = self.found(query, match_case);
        found
            .iter()
            .map(|m| m[0].range.start..m[m.len() - 1].range.end)
            .collect()
    }

    /// The letters of each match.
    fn found(&self, query: &str, match_case: bool) -> Vec<Vec<Cell>> {
        // Any quotes and spaces are as good as those on the keyboard.
        let fold = |c: char| match match_case {
            true => plain_letter(c),
            false => plain_letter(c).to_lowercase().next().unwrap_or(c),
        };
        let needle: Vec<char> = query.chars().map(fold).collect();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for b in self.view() {
            let mut runs = vec![Vec::new()];
            self.runs(&b.inlines, &mut runs);
            for run in runs {
                let mut i = 0;
                while i + needle.len() <= run.len() {
                    let here = &run[i..i + needle.len()];
                    if here.iter().zip(&needle).all(|(c, n)| fold(c.ch) == *n) {
                        out.push(here.to_vec());
                        i += needle.len();
                    } else {
                        i += 1;
                    }
                }
            }
        }
        out.sort_by_key(|m: &Vec<Cell>| m[0].range.start);
        out
    }

    /// The letters that stand next to each other in `inlines`, however they
    /// are dressed. The last run goes on in what comes next.
    pub(crate) fn runs(&self, inlines: &[Inline], out: &mut Vec<Vec<Cell>>) {
        for i in inlines {
            match i {
                Inline::Text { .. } => {
                    let mut own = Vec::new();
                    cells(std::slice::from_ref(i), &mut own);
                    for cell in own {
                        match cell.is_text() {
                            true => out.last_mut().expect("there is one").push(cell),
                            // A paragraph break in a frame.
                            false => out.push(Vec::new()),
                        }
                    }
                }
                Inline::Call { name, args, .. } => {
                    let apart = !self.only_dresses(name, args);
                    for a in args {
                        if let Arg::Content { inlines, .. } = a {
                            if apart {
                                out.push(Vec::new());
                            }
                            self.runs(inlines, out);
                        }
                    }
                    if apart {
                        out.push(Vec::new());
                    }
                }
                // Neither shows on the page.
                Inline::Label { .. } | Inline::Comment { .. } => {}
                _ => out.push(Vec::new()),
            }
        }
    }

    /// The words of each match as a reader sees them, with those of its
    /// block before and after it.
    pub fn in_context(&self, matches: &[Range<usize>]) -> Vec<(String, String, String)> {
        let blocks = self.view();
        let around = |at: &Range<usize>| {
            let (mut before, mut words, mut after) = <(String, String, String)>::default();
            let mut runs = Vec::new();
            let i = blocks.partition_point(|b| b.range.end < at.end);
            if let Some(block) = blocks.get(i) {
                self.every_run(&block.inlines, &mut runs);
            }
            for (text, range, exact) in runs {
                for (i, c) in text.char_indices() {
                    let own = match exact {
                        true => range.start + i..range.start + i + c.len_utf8(),
                        false => range.clone(),
                    };
                    let part = if own.end <= at.start {
                        &mut before
                    } else if own.start >= at.end {
                        &mut after
                    } else {
                        &mut words
                    };
                    part.push(c);
                }
            }
            (before, words, after)
        };
        matches.iter().map(around).collect()
    }

    /// One patch replacing every match of `query` with `replacement`,
    /// escaped for where it lands. Fails with `OutOfBounds` when nothing
    /// matches.
    pub fn replace_all(
        &self,
        query: &str,
        replacement: &str,
        match_case: bool,
    ) -> Result<Patch, EditError> {
        if replacement.contains(['\n', '\r']) {
            return Err(EditError::LineBreak);
        }
        let found = self.found(query, match_case);
        if found.is_empty() {
            return Err(EditError::OutOfBounds);
        }
        let mut edits = Vec::new();
        for m in &found {
            edits.extend(self.put_over(m, replacement)?);
        }
        Ok(self.combine(edits))
    }

    /// The edits that put `text` in place of the letters in `row`. Where
    /// those are bold only in part, it looks as the first of them does.
    pub(crate) fn put_over(
        &self,
        row: &[Cell],
        text: &str,
    ) -> Result<Vec<(Range<usize>, String)>, EditError> {
        let s = self.source();
        let next = |i: &usize| row[*i - 1].range.end == row[*i].range.start;
        let alike = (1..row.len()).take_while(next).count() + 1;
        let first = row[0].range.start..row[alike - 1].range.end;
        let before = s[..first.start].chars().next_back();
        let after = s[first.end..].chars().next();
        let put = escape_text(text, before, after);
        let mut edits = vec![(first.clone(), put)];
        if let Some(rest) = row.get(alike) {
            let gone = self.delete_range(rest.range.start..row[row.len() - 1].range.end)?;
            if gone.range.start < first.end {
                return Err(EditError::PartlyFormatted);
            }
            edits.push((gone.range, gone.text));
        }
        Ok(edits)
    }

    /// Every run of text, with where it is and whether it is shown as it is
    /// written. Parts of a figure or table are a space apart.
    fn every_run(&self, inlines: &[Inline], out: &mut Vec<(String, Range<usize>, bool)>) {
        for i in inlines {
            match i {
                Inline::Text {
                    text, range, exact, ..
                } => out.push((text.clone(), range.clone(), *exact)),
                Inline::Linebreak { range } | Inline::Item { range, .. } => {
                    out.push((" ".into(), range.clone(), false))
                }
                Inline::Call { name, args, .. } => {
                    let apart = !self.only_dresses(name, args);
                    let space = |at: usize, out: &mut Vec<_>| {
                        if apart {
                            out.push((" ".into(), at..at, false));
                        }
                    };
                    for a in args {
                        if let Arg::Content { inlines, range, .. } = a {
                            space(range.start, out);
                            self.every_run(inlines, out);
                            space(range.end, out);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Counts for a status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub struct Counts {
    /// Words in the document's own text, headings and notes included.
    pub words: usize,
    /// Characters in that text, spaces included.
    pub characters: usize,
    /// Paragraphs, headings and list items.
    pub blocks: usize,
    /// Which of the words are no part of the text itself.
    pub apart: Apart,
}

/// Words that a limit often leaves out (issue #490).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub struct Apart {
    /// In the title and the headings.
    pub headings: usize,
    /// In footnotes, those of a table too.
    pub notes: usize,
    /// In tables, and the captions of figures.
    pub tables: usize,
}

impl std::ops::AddAssign for Apart {
    fn add_assign(&mut self, more: Self) {
        self.headings += more.headings;
        self.notes += more.notes;
        self.tables += more.tables;
    }
}

impl Document {
    /// Word and character counts over the text a reader sees. Code and
    /// chips are not counted; maths counts as one word.
    pub fn counts(&self) -> Counts {
        Counts::of(&self.view())
    }
}

impl Counts {
    /// The counts of a document whose view is `blocks`, where that has been
    /// worked out already.
    pub fn of(blocks: &[BlockView]) -> Self {
        let mut c = Self::default();
        for b in blocks {
            if b.inlines.is_empty()
                || b.prompt
                || matches!(
                    b.kind,
                    crate::BlockKindView::Locked | crate::BlockKindView::Comment
                )
            {
                continue;
            }
            c.blocks += 1;
            let mut text = String::new();
            plain(&b.inlines, &mut text);
            let words = words_in(&text);
            c.words += words;
            let mut apart = Apart::default();
            apart_in(&b.inlines, &mut apart);
            if matches!(b.kind, crate::BlockKindView::Heading { .. }) {
                apart.headings = words - apart.notes - apart.tables;
            }
            c.apart += apart;
            c.characters += text.trim().chars().count();
        }
        c
    }
}

/// How many words `text` has. What only ends a sentence is none, such as the
/// full stop after a footnote.
fn words_in(text: &str) -> usize {
    let ends = |c: char| ".,;:!?)]}”’»".contains(c);
    let words = text.split_whitespace();
    words.filter(|w| !w.chars().all(ends)).count()
}

fn plain(inlines: &[Inline], out: &mut String) {
    for i in inlines {
        match i {
            Inline::Text { text, .. } => out.push_str(text),
            Inline::Math { .. } => out.push_str(" x "),
            Inline::Linebreak { .. } | Inline::Item { .. } => out.push(' '),
            Inline::Call { args, .. } => said_in(args, out),
            _ => {}
        }
    }
}

/// How many words of `inlines` are no part of the text itself.
fn apart_in(inlines: &[Inline], out: &mut Apart) {
    for i in inlines {
        if let Inline::Call { name, args, .. } = i {
            apart_of(name, args, out);
        }
    }
}

fn apart_of(name: &str, args: &[Arg], out: &mut Apart) {
    let mut inside = Apart::default();
    for a in args {
        match a {
            Arg::Content { inlines, .. } => apart_in(inlines, &mut inside),
            Arg::Call { callee, args, .. } => apart_of(callee, args, &mut inside),
            _ => {}
        }
    }
    let words = || {
        let mut said = String::new();
        said_in(args, &mut said);
        words_in(&said)
    };
    match name {
        "footnote" => inside.notes = words(),
        "title" => inside.headings = words() - inside.notes,
        "figure" | "table" => inside.tables = words() - inside.notes,
        _ => {}
    }
    *out += inside;
}

/// What a call says, also in the calls inside it: a figure has its table so.
fn said_in(args: &[Arg], out: &mut String) {
    for a in args {
        match a {
            Arg::Content { inlines, .. } => {
                out.push(' ');
                plain(inlines, out);
                out.push(' ');
            }
            Arg::Call { args, .. } => said_in(args, out),
            _ => {}
        }
    }
}
