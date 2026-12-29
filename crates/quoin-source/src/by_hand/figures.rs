// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places that say the typed number of a table or figure, such as "see Table
//! 1" (issue #552). Once its caption is a real one the number is Quoin's, and
//! a reference stays right when another table comes before it.

use std::ops::Range;

use super::{ByHand, Meant, caption_number};
use crate::{BlockKind, Document, EditError, Nameless, Patch, notes};

/// A table or figure whose typed number is the one that Quoin gives it.
struct Known {
    table: bool,
    number: usize,
    part: Nameless,
}

/// A place that says the number of one.
struct Said {
    range: Range<usize>,
    /// Which of those known.
    of: usize,
    /// What it calls it, where that is not what Quoin does.
    word: String,
}

/// A name for the figure with the caption `text`.
fn name_of(table: bool, text: &str) -> String {
    let words: String = (text.to_lowercase().chars())
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let words: Vec<&str> = words.split_whitespace().take(5).collect();
    let kind = if table { "tab" } else { "fig" };
    match words.is_empty() {
        true => format!("{kind}-1"),
        false => format!("{kind}-{}", words.join("-")),
    }
}

impl Document {
    /// The document with its typed captions real, and which figures have the
    /// number that was typed.
    fn captions_made(&self, captions: &[&ByHand]) -> (Document, Vec<Known>) {
        let typed = self.typed_numbers(captions);
        let mut doc = self.clone();
        let mut last: Vec<&&ByHand> = captions.iter().collect();
        last.sort_by_key(|c| std::cmp::Reverse(c.blocks.start));
        for one in last {
            let mut next = doc.clone();
            if next.caption_of(one).is_ok() {
                doc = next;
            }
        }
        let known = doc.known_figures(&typed);
        (doc, known)
    }

    /// Whether each of `captions` is typed as a table's, its number and its
    /// words.
    pub(super) fn typed_numbers(&self, captions: &[&ByHand]) -> Vec<(bool, usize, String)> {
        let typed = captions.iter().filter_map(|one| {
            let (table, number) = caption_number(&self.line(one.blocks.start)?.text)?;
            Some((table, number, one.words.trim().to_owned()))
        });
        typed.collect()
    }

    /// Those of its figures that are among `typed`: whether each is a table,
    /// its number and the start of its caption.
    fn known_figures(&self, typed: &[(bool, usize, String)]) -> Vec<Known> {
        let mut counts = [0_usize; 2];
        let named = self.targets();
        let named = named
            .iter()
            .filter(|t| ["table", "figure"].contains(&t.kind));
        let named = named.map(|t| (t.range.start, t.kind == "table", None));
        let parts = self.nameless().into_iter();
        let parts = parts.filter(|p| ["table", "figure"].contains(&p.kind));
        let parts = parts.map(|p| (p.start, p.kind == "table", Some(p)));
        let mut all: Vec<_> = named.chain(parts).collect();
        all.sort_by_key(|(start, ..)| *start);
        let mut known = Vec::new();
        for (_, table, part) in all {
            let count = &mut counts[usize::from(table)];
            *count += 1;
            let same = |(is, number, words): &&(bool, usize, String)| {
                let text = part.as_ref().map(|p| p.text.trim_end_matches('…'));
                *is == table && number == count && text.is_some_and(|t| words.starts_with(t))
            };
            if typed.iter().any(|t| same(&t))
                && let Some(part) = part
            {
                let number = *count;
                known.push(Known {
                    table,
                    number,
                    part,
                });
            }
        }
        known
    }

    /// Where the words say the number of one of those `known`.
    fn says_figure(&self, known: &[Known]) -> Vec<Said> {
        let pieces = self.own_texts();
        let words = |b: &&crate::Block| {
            matches!(
                b.kind,
                BlockKind::Paragraph | BlockKind::EnumItem | BlockKind::ListItem
            )
        };
        let s = self.source();
        let mut out = Vec::new();
        for block in self.blocks().iter().filter(words) {
            let inside =
                |p: &&Range<usize>| block.range.contains(&p.start) && p.end <= block.range.end;
            for piece in pieces.iter().filter(inside) {
                let mut at = piece.start;
                while let Some(next) = s[at..piece.end].find(|c: char| c.is_ascii_digit()) {
                    let start = at + next;
                    let long = s[start..piece.end].bytes();
                    let end = start + long.take_while(u8::is_ascii_digit).count();
                    at = end;
                    let mut after = s[end..].chars();
                    let runs_on = match after.next() {
                        // One of a kind such as 1.2 or 1a is none of these.
                        Some('.') => after.next().is_some_and(|c| c.is_ascii_digit()),
                        Some(c) => c.is_alphanumeric() || c == '%',
                        None => false,
                    };
                    let before = &s[block.range.start..start];
                    let front = before.trim_end_matches(|c: char| c.is_whitespace() || c == '~');
                    let from = front.rfind(|c: char| !c.is_alphabetic() && c != '.');
                    let from = from.map_or(0, |n| {
                        n + front[n..].chars().next().map_or(0, char::len_utf8)
                    });
                    let word = &front[from..];
                    let table = match word.trim_end_matches('.').to_lowercase().as_str() {
                        "table" => true,
                        "figure" | "fig" => false,
                        _ => continue,
                    };
                    if runs_on || front.len() == before.len() {
                        continue;
                    }
                    let number = s[start..end].parse::<usize>();
                    let of = known
                        .iter()
                        .position(|k| k.table == table && Ok(k.number) == number);
                    let Some(of) = of else { continue };
                    let usual = if table { "Table" } else { "Figure" };
                    out.push(Said {
                        range: block.range.start + from..end,
                        of,
                        word: if word == usual { "" } else { word }.to_owned(),
                    });
                }
            }
        }
        out
    }

    /// Finds them where the captions are to be made real.
    pub(super) fn figure_mentions(&self, found: &mut Vec<ByHand>) {
        let captions: Vec<&ByHand> = found.iter().filter(|f| f.what == Meant::Caption).collect();
        let Some(last) = captions.iter().map(|c| c.blocks.end).max() else {
            return;
        };
        let (doc, known) = self.captions_made(&captions);
        let all = doc.says_figure(&known);
        let Some(first) = all.first() else {
            return;
        };
        found.push(ByHand {
            what: Meant::FigureMentions,
            blocks: last - 1..last,
            words: doc.source()[first.range.clone()].replace(['\n', '~'], " "),
            count: all.len(),
        });
    }

    /// Has each place that says the number of one of `typed` be a reference,
    /// where their captions are real by now.
    pub(super) fn point_figures(
        &mut self,
        typed: &[(bool, usize, String)],
    ) -> Result<(), EditError> {
        let known = self.known_figures(typed);
        let all = self.says_figure(&known);
        let mut taken: Vec<String> = self.targets().into_iter().map(|t| t.name).collect();
        let mut names = Vec::new();
        for one in &known {
            let base = name_of(one.table, &one.part.text);
            let again = |n: usize| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            };
            let name = (1..).map(again).find(|n| !taken.contains(n));
            let name = name.ok_or(EditError::NameTaken)?;
            taken.push(name.clone());
            names.push(name);
        }
        // From the last, whether that is a figure or a place.
        let mut patches: Vec<Patch> = Vec::new();
        for (one, name) in known
            .iter()
            .zip(&names)
            .enumerate()
            .filter_map(|(n, both)| all.iter().any(|s| s.of == n).then_some(both))
        {
            patches.push(self.add_label(one.part.block, one.part.at, name)?);
        }
        for said in &all {
            let s = self.source();
            let (before, after) = (&s[..said.range.start], &s[said.range.end..]);
            patches.push(Patch {
                range: said.range.clone(),
                text: notes::reference(&names[said.of], &said.word, before, after),
            });
        }
        patches.sort_by_key(|p| std::cmp::Reverse(p.range.start));
        for patch in &patches {
            self.apply(patch)?;
        }
        Ok(())
    }
}
