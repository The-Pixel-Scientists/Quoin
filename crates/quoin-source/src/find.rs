//! Find and replace over the text a reader sees.
//!
//! Only owned text is searched: locked chips, code, maths and raw text are
//! left alone, so a replacement can never rewrite code. A match must lie
//! inside one run of plain text, so a phrase that is half bold is not found.

use std::ops::Range;

use crate::{Arg, BlockView, Document, EditError, Inline, Patch, escape_text};

impl Document {
    /// Source ranges of every match of `query` in the document's own text.
    pub fn find_text(&self, query: &str, match_case: bool) -> Vec<Range<usize>> {
        if query.is_empty() {
            return Vec::new();
        }
        let mut runs = Vec::new();
        for b in self.view() {
            text_runs(&b.inlines, &mut runs);
        }
        let needle = if match_case {
            query.to_string()
        } else {
            query.to_lowercase()
        };
        let mut out = Vec::new();
        for (text, start) in runs {
            // Lowercasing can change byte lengths; search char by char.
            let hay: Vec<(usize, char)> = text.char_indices().collect();
            let pat: Vec<char> = needle.chars().collect();
            let fold = |c: char| {
                if match_case {
                    c
                } else {
                    c.to_lowercase().next().unwrap_or(c)
                }
            };
            let mut i = 0;
            while i + pat.len() <= hay.len() {
                if (0..pat.len()).all(|k| fold(hay[i + k].1) == pat[k]) {
                    let s = hay[i].0;
                    let e = hay.get(i + pat.len()).map_or(text.len(), |(o, _)| *o);
                    out.push(start + s..start + e);
                    i += pat.len();
                } else {
                    i += 1;
                }
            }
        }
        out.sort_by_key(|r| r.start);
        out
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
                every_run(&block.inlines, &mut runs);
            }
            for (text, range, exact) in runs {
                if range.end <= at.start {
                    before.push_str(&text);
                } else if range.start >= at.end {
                    after.push_str(&text);
                } else if exact {
                    let (from, to) = (at.start - range.start, at.end - range.start);
                    before.push_str(&text[..from]);
                    words = text[from..to].to_string();
                    after.push_str(&text[to..]);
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
        let found = self.find_text(query, match_case);
        if found.is_empty() {
            return Err(EditError::OutOfBounds);
        }
        let s = self.source();
        let edits = found
            .into_iter()
            .map(|r| {
                let before = s[..r.start].chars().next_back();
                let after = s[r.end..].chars().next();
                let text = escape_text(replacement, before, after);
                (r, text)
            })
            .collect();
        Ok(self.combine(edits))
    }
}

/// Plain text runs whose shown text is their source text, with offsets.
fn text_runs(inlines: &[Inline], out: &mut Vec<(String, usize)>) {
    for i in inlines {
        match i {
            Inline::Text {
                text, range, exact, ..
            } if *exact => out.push((text.clone(), range.start)),
            Inline::Call { args, .. } => {
                for a in args {
                    if let Arg::Content { inlines, .. } = a {
                        text_runs(inlines, out);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Every run of text, with where it is and whether it is shown as it is
/// written. Parts of a figure or table are a space apart.
fn every_run(inlines: &[Inline], out: &mut Vec<(String, Range<usize>, bool)>) {
    for i in inlines {
        match i {
            Inline::Text {
                text, range, exact, ..
            } => out.push((text.clone(), range.clone(), *exact)),
            Inline::Linebreak { range } => out.push((" ".into(), range.clone(), false)),
            Inline::Call { args, .. } => {
                for a in args {
                    if let Arg::Content { inlines, range, .. } = a {
                        out.push((" ".into(), range.start..range.start, false));
                        every_run(inlines, out);
                        out.push((" ".into(), range.end..range.end, false));
                    }
                }
            }
            _ => {}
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
            c.words += text.split_whitespace().count();
            c.characters += text.trim().chars().count();
        }
        c
    }
}

fn plain(inlines: &[Inline], out: &mut String) {
    for i in inlines {
        match i {
            Inline::Text { text, .. } => out.push_str(text),
            Inline::Math { .. } => out.push_str(" x "),
            Inline::Linebreak { .. } => out.push(' '),
            Inline::Call { args, .. } => {
                for a in args {
                    if let Arg::Content { inlines, .. } = a {
                        out.push(' ');
                        plain(inlines, out);
                        out.push(' ');
                    }
                }
            }
            _ => {}
        }
    }
}
