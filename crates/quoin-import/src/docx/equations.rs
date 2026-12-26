// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which equations have a number at their side. Word has a way to write one
//! ("E=mc²#(1)"), but most people type it after a tab, or keep the two
//! apart in a table with no lines.

use super::remarks::without_signs;
use super::{Target, Word};
use crate::model::{Block, Cell, Doc, Equations, Inline, Table, is_gap};

/// The equations on lines of their own, as they are read.
#[derive(Debug, Default, Clone)]
pub(super) struct Counted {
    all: usize,
    /// The labels of those with a number.
    numbered: Vec<String>,
}

/// Whether these words are a number as equations have them: (1), (2.3) or
/// (A.4b).
fn is_number(words: &str) -> bool {
    let words = without_signs(words);
    let inside = words
        .trim()
        .strip_prefix('(')
        .and_then(|w| w.strip_suffix(')'));
    inside.is_some_and(|w| {
        w.len() <= 8
            && w.contains(|c: char| c.is_ascii_digit())
            && w.chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-–".contains(c))
    })
}

/// The words of `runs`, or `None` where there is more, such as a footnote.
fn only_words(runs: &[Inline]) -> Option<String> {
    let words = runs.iter().map(|run| match run {
        Inline::Text(t) => Some(t.clone()),
        Inline::LineBreak | Inline::Tab => Some(" ".into()),
        gap if is_gap(gap) => Some(" ".into()),
        Inline::Marked(_, body) | Inline::Coloured(_, body) | Inline::Jump { body, .. } => {
            only_words(body)
        }
        _ => None,
    });
    words.collect()
}

/// The equation in a line with nothing else but its number.
pub(super) fn with_number(runs: &[Inline]) -> Option<String> {
    let mut equation = None;
    let mut words = String::new();
    for run in runs {
        match run {
            Inline::Math(m) | Inline::DisplayMath(m) if equation.is_none() => {
                if !words.trim().is_empty() {
                    return None;
                }
                equation = Some(m.clone());
            }
            other => words.push_str(&only_words(std::slice::from_ref(other))?),
        }
    }
    equation.filter(|_| is_number(&words))
}

/// The equations of a table that is only there to put numbers beside them.
/// The flag says which have one.
pub(super) fn in_table(table: &Table) -> Option<Vec<(String, bool)>> {
    let mut out = Vec::new();
    for row in table.header.iter().chain(&table.rows) {
        out.push(in_row(row)?);
    }
    out.iter().any(|(_, numbered)| *numbered).then_some(out)
}

fn in_row(cells: &[Cell]) -> Option<(String, bool)> {
    let mut equation = None;
    let mut numbered = false;
    for block in cells.iter().flat_map(|c| &c.blocks) {
        let block = match block {
            Block::Aligned(_, inner) if inner.len() == 1 => &inner[0],
            other => other,
        };
        let one = match block {
            Block::Math { typst, .. } => Some(typst),
            Block::Paragraph(runs) => match runs.as_slice() {
                [Inline::Math(m)] => Some(m),
                runs => {
                    let words = only_words(runs)?;
                    if is_number(&words) && !numbered {
                        numbered = true;
                    } else if !words.trim().is_empty() {
                        return None;
                    }
                    continue;
                }
            },
            _ => return None,
        };
        if equation.is_some() {
            return None;
        }
        equation = one.cloned();
    }
    Some((equation?, numbered))
}

impl Word<'_> {
    /// An equation on a line of its own.
    pub(super) fn equation(
        &mut self,
        typst: String,
        numbered: bool,
        bookmarks: &[String],
    ) -> Block {
        self.equations.all += 1;
        let label = (numbered || !bookmarks.is_empty())
            .then(|| self.label("", Target::Equation, bookmarks));
        if numbered {
            self.equations.numbered.extend(label.clone());
        }
        Block::Math { typst, label }
    }

    /// Counts equations on lines of their own among the words of `runs`,
    /// which cannot have a label.
    pub(super) fn count_among_words(&mut self, runs: &[Inline]) {
        let shown = runs.iter().filter(|r| matches!(r, Inline::DisplayMath(_)));
        self.equations.all += shown.count();
    }

    /// Whether an equation needs `label` to have its number.
    pub(super) fn keeps(&self, label: &str, equations: Equations) -> bool {
        equations == Equations::Labelled && self.has_number(label)
    }

    /// Whether `label` is one an equation with a number got.
    pub(super) fn has_number(&self, label: &str) -> bool {
        self.equations.numbered.iter().any(|l| l == label)
    }

    /// Has Typst number the equations that have a number, and those that
    /// `linked` says are pointed to by one.
    pub(super) fn number_equations(&self, doc: &mut Doc, linked: bool) {
        let Counted { all, numbered } = &self.equations;
        doc.equations = if !numbered.is_empty() && numbered.len() == *all {
            Equations::Numbered
        } else if linked || !numbered.is_empty() {
            Equations::Labelled
        } else {
            Equations::Unnumbered
        };
    }
}
