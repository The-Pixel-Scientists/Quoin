// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places that say the typed number of a clause, such as "see 2.1(a)" (issue
//! #547). Once the clauses count for themselves, a reference stays right when
//! one of them moves and the typed number would not.

use std::ops::Range;

use typst_syntax::{LinkedNode, SyntaxKind};

use super::clauses::Run;
use super::{ByHand, Meant};
use crate::{BlockKind, Document, EditError, Patch, notes};

/// Words that a number with nothing in brackets is a clause's after.
const BEFORE: &[&str] = &[
    "clause",
    "clauses",
    "sub-clause",
    "sub-clauses",
    "subclause",
    "subclauses",
    "section",
    "sections",
    "subsection",
    "subsections",
    "paragraph",
    "paragraphs",
    "para",
    "paras",
    "point",
    "points",
    "rule",
    "rules",
    "see",
];
/// Words between two of them, as in "clauses 2.1 and 2.2".
const BETWEEN: &[&str] = &["and", "or", "to", "&", ","];

/// How long the number is that `text` starts with, such as `2.1(a)`.
fn number_at(text: &str) -> usize {
    let bytes = text.as_bytes();
    let run = |from: usize, is: fn(&u8) -> bool| bytes[from..].iter().take_while(|b| is(b)).count();
    let mut end = run(0, u8::is_ascii_digit);
    let mut parts = 0;
    while end > 0 && bytes.get(end) == Some(&b'.') {
        let more = run(end + 1, u8::is_ascii_digit);
        if more == 0 {
            break;
        }
        end += 1 + more;
        parts += 1;
    }
    if parts == 0 {
        return 0;
    }
    while bytes.get(end) == Some(&b'(') {
        let more = run(end + 1, u8::is_ascii_lowercase);
        if more == 0 || bytes.get(end + 1 + more) != Some(&b')') {
            break;
        }
        end += more + 2;
    }
    end
}

impl Document {
    /// Where the words say one of `numbers`, and which.
    fn mentions(&self, numbers: &[String]) -> Vec<(Range<usize>, usize)> {
        fn texts(node: LinkedNode, out: &mut Vec<Range<usize>>) {
            match node.kind() {
                SyntaxKind::Text => out.push(node.range()),
                // Words of its own, or none at all.
                SyntaxKind::FuncCall | SyntaxKind::Raw | SyntaxKind::Equation => {}
                _ => node.children().for_each(|n| texts(n, out)),
            }
        }
        let mut pieces = Vec::new();
        texts(LinkedNode::new(self.syntax()), &mut pieces);
        let words = |b: &&crate::Block| {
            matches!(
                b.kind,
                BlockKind::Paragraph | BlockKind::EnumItem | BlockKind::ListItem
            )
        };
        let s = self.source();
        let mut out: Vec<(Range<usize>, usize)> = Vec::new();
        for block in self.blocks().iter().filter(words) {
            let inside = pieces
                .iter()
                .filter(|p| block.range.contains(&p.start) && p.end <= block.range.end);
            for piece in inside {
                let mut at = piece.start;
                while let Some(next) = s[at..piece.end].find(|c: char| c.is_ascii_digit()) {
                    let start = at + next;
                    let long = number_at(&s[start..piece.end]);
                    let end = start + long;
                    let digits = s[start..piece.end].bytes();
                    at = end.max(start + digits.take_while(u8::is_ascii_digit).count());
                    let Some(n) = numbers.iter().position(|n| *n == s[start..end]) else {
                        continue;
                    };
                    let before = s[block.range.start..start].trim_end();
                    let word = before
                        .rsplit(char::is_whitespace)
                        .next()
                        .unwrap_or_default();
                    let joined = s[..start].ends_with(|c: char| !c.is_whitespace() && c != '(');
                    let runs_on = s[end..].starts_with(|c: char| c.is_alphanumeric() || c == '%');
                    let word = word.trim_start_matches(['(', '“', '"']).to_lowercase();
                    let follows = out.last().is_some_and(|(last, _)| {
                        last.end <= start && BETWEEN.contains(&s[last.end..start].trim())
                    });
                    let known = s[start..end].ends_with(')') || BEFORE.contains(&&*word) || follows;
                    if !before.is_empty() && !joined && !runs_on && known {
                        out.push((start..end, n));
                    }
                }
            }
        }
        out
    }

    /// Finds them where `runs` are clauses to make real.
    pub(super) fn mentions_by_hand(&self, runs: &[Run], found: &mut Vec<ByHand>) {
        let numbers: Vec<String> = runs.iter().flat_map(Run::numbers).collect();
        let all = self.mentions(&numbers);
        let Some((_, first)) = all.first() else {
            return;
        };
        let clauses = found.iter().find(|f| f.what == Meant::Clauses);
        let blocks = clauses.map_or(0..0, |c| c.blocks.clone());
        found.push(ByHand {
            what: Meant::Mentions,
            blocks,
            words: numbers[*first].clone(),
            count: all.len(),
        });
    }

    /// Has each of them be a reference, where the items of the numbered lists
    /// are the clauses that had `numbers`.
    pub(super) fn point_mentions(&mut self, numbers: &[String]) -> Result<(), EditError> {
        let item = |i: &usize| self.blocks()[*i].kind == BlockKind::EnumItem;
        let items: Vec<usize> = (0..self.blocks().len()).filter(item).collect();
        if items.len() != numbers.len() {
            return Err(EditError::WrongKind);
        }
        let all = self.mentions(numbers);
        let name = |n: usize| {
            let parts = numbers[n].split(|c: char| !c.is_ascii_alphanumeric());
            let parts: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
            format!("clause-{}", parts.join("-"))
        };
        for (range, n) in all.iter().rev() {
            let s = self.source();
            let text = notes::reference(&name(*n), "", &s[..range.start], &s[range.end..]);
            let range = range.clone();
            self.apply(&Patch { range, text })?;
        }
        let mut named: Vec<usize> = all.into_iter().map(|(_, n)| n).collect();
        named.sort_unstable();
        named.dedup();
        for n in named {
            let patch = self.add_label(items[n], None, &name(n))?;
            self.apply(&patch)?;
        }
        if let Some(patch) = self.ready_references("item") {
            self.apply_locked(&patch)?;
        }
        Ok(())
    }
}
