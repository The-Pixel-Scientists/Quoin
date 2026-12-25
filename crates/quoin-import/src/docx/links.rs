// SPDX-License-Identifier: AGPL-3.0-or-later
//! Links within a document. One that reads "Figure 3" or "Section 2.1"
//! becomes a reference, which keeps up with the number; one that reads "see
//! below" stays as it is.

use std::collections::{HashMap, HashSet};

use super::{Target, Word};
use crate::model::{Block, Doc, Equations, Inline, Reference, each_label, each_runs, plain};
use crate::notes::Kind;

impl Word<'_> {
    pub(super) fn settle_links(&mut self, doc: &mut Doc) {
        let numbers = numbers(doc);
        let english = doc.language.as_ref().is_none_or(|l| l.starts_with("en"));
        let mut used = HashSet::new();
        let mut equation = false;
        let mut by_number = HashSet::new();
        // Equations with no number that some words point to.
        let mut in_words = HashSet::new();
        let labels = &self.labels;
        let notes = &mut *self.notes;
        let mut settle = |run| match run {
            Inline::Link { url, body } if url.trim().is_empty() || url.len() > 8000 => {
                vec![Inline::Text(plain(&body))]
            }
            Inline::Jump { label, body } => {
                let words = plain(&body);
                let Some((to, target)) = labels.get(&label) else {
                    // Word hides its own names behind a "_".
                    if !label.starts_with('_') {
                        notes.add(Kind::LinkBroken, words.trim());
                    }
                    return vec![Inline::Text(words)];
                };
                used.insert(to.clone());
                let number = numbers.get(to).map(String::as_str);
                match reads(words.trim(), target, number, english) {
                    Some((before, how, after)) => {
                        if *target == Target::Equation {
                            equation = true;
                            by_number.insert(to.clone());
                        }
                        let text = |t: &str| (!t.is_empty()).then(|| Inline::Text(t.into()));
                        let reference = Inline::Reference(to.clone(), how);
                        [text(before), Some(reference), text(after)]
                            .into_iter()
                            .flatten()
                            .collect()
                    }
                    None => {
                        if *target == Target::Equation {
                            in_words.insert(to.clone());
                        }
                        vec![Inline::Jump {
                            label: to.clone(),
                            body,
                        }]
                    }
                }
            }
            other => vec![other],
        };
        each_runs(&mut doc.blocks, &mut |runs| swap(runs, &mut settle));

        self.number_equations(doc, equation);
        if doc.equations == Equations::Labelled {
            // The label it would take to link to one would number it.
            in_words.retain(|l| !by_number.contains(l) && !self.has_number(l));
            let notes = &mut *self.notes;
            each_runs(&mut doc.blocks, &mut |runs| {
                swap(runs, &mut |run| match run {
                    Inline::Jump { label, body } if in_words.contains(&label) => {
                        let words = plain(&body);
                        notes.add(Kind::LinkBroken, words.trim());
                        vec![Inline::Text(words)]
                    }
                    other => vec![other],
                });
            });
            used.retain(|l| !in_words.contains(l));
        }
        each_label(&mut doc.blocks, &mut |label| {
            if label
                .as_ref()
                .is_some_and(|l| !used.contains(l) && !self.keeps(l, doc.equations))
            {
                *label = None;
            }
        });
    }
}

/// Puts what `f` makes of each run in its place, outside in.
fn swap(runs: &mut Vec<Inline>, f: &mut dyn FnMut(Inline) -> Vec<Inline>) {
    *runs = std::mem::take(runs).into_iter().flat_map(&mut *f).collect();
    for run in runs {
        match run {
            Inline::Marked(_, body)
            | Inline::Coloured(_, body)
            | Inline::Link { body, .. }
            | Inline::Styled { body, .. } => swap(body, f),
            Inline::Footnote { body, .. } => each_runs(body, &mut |r| swap(r, f)),
            _ => {}
        }
    }
}

/// The number Typst gives each heading that has a label.
fn numbers(doc: &Doc) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if !doc.numbered {
        return out;
    }
    let mut counts = [0usize; 7];
    for block in &doc.blocks {
        let Block::Heading {
            level: level @ 1..=6,
            label,
            unnumbered: false,
            ..
        } = block
        else {
            continue;
        };
        let level = usize::from(*level);
        counts[level] += 1;
        counts[level + 1..].fill(0);
        if let Some(label) = label {
            let number: Vec<String> = counts[1..=level].iter().map(usize::to_string).collect();
            out.insert(label.clone(), number.join("."));
        }
    }
    out
}

/// The reference a link with these words is, and what stands on either side
/// of it, or `None` for one that is only words.
fn reads<'a>(
    words: &'a str,
    target: &Target,
    number: Option<&str>,
    english: bool,
) -> Option<(&'a str, Reference, &'a str)> {
    let is_number = |w: &str| {
        !w.is_empty() && w.chars().all(|c| c.is_ascii_digit() || c == '.') && !w.ends_with('.')
    };
    if *target == Target::Place {
        let number = number?;
        return if words == number {
            Some(("", Reference::Number, ""))
        } else if english && words.strip_prefix("Section ") == Some(number) {
            Some(("", Reference::Full, ""))
        } else {
            None
        };
    }
    if let Target::Shown(name) = target {
        // It may be on some words in there, so these have to say the name.
        let (said, number) = words.rsplit_once([' ', '\u{a0}'])?;
        let same = !name.is_empty() && said.trim().to_lowercase() == name.to_lowercase();
        return (same && is_number(number)).then_some(("", Reference::Full, ""));
    }
    if is_number(words) {
        return Some(("", Reference::Number, ""));
    }
    if *target == Target::Equation
        && let Some(open) = words.rfind('(')
        && let Some(inside) = words[open + 1..].strip_suffix(')')
        && is_number(inside)
    {
        return Some((
            &words[..=open],
            Reference::Number,
            &words[words.len() - 1..],
        ));
    }
    words
        .ends_with(|c: char| c.is_ascii_digit())
        .then_some(("", Reference::Full, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_are_a_number_become_references() {
        use Reference::{Full, Number};
        use Target::{Equation, Figure, Place, Shown};
        let table = || Shown("Table".into());
        let cases = [
            ("Figure 3", Figure, None, Some(("", Full, ""))),
            ("3", Figure, None, Some(("", Number, ""))),
            ("the chart", Figure, None, None),
            ("Table 1", table(), None, Some(("", Full, ""))),
            ("Q3 2024", table(), None, None),
            ("2024", table(), None, None),
            ("(2)", Equation, None, Some(("(", Number, ")"))),
            ("eq. (2)", Equation, None, Some(("eq. (", Number, ")"))),
            ("Equation 2", Equation, None, Some(("", Full, ""))),
            ("(above)", Equation, None, None),
            ("Section 2.1", Place, Some("2.1"), Some(("", Full, ""))),
            ("2.1", Place, Some("2.1"), Some(("", Number, ""))),
            // The number of its page, perhaps.
            ("7", Place, Some("2.1"), None),
            ("Section 2.1", Place, None, None),
        ];
        for (words, target, number, wanted) in cases {
            assert_eq!(reads(words, &target, number, true), wanted, "{words}");
        }
        assert_eq!(reads("Section 2", &Place, Some("2"), false), None);
    }
}
