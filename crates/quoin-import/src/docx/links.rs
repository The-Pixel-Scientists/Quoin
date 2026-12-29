// SPDX-License-Identifier: AGPL-3.0-or-later
//! Links within a document. One that reads "Figure 3" or "Section 2.1"
//! becomes a reference, which keeps up with the number; one that reads "see
//! below" stays as it is.

use std::collections::{HashMap, HashSet};

use super::{Target, Word};
use crate::model::{
    Block, Doc, Equations, Form, Inline, Pattern, Reference, each_label, each_runs, on_page, plain,
};
use crate::notes::Kind;

impl Word<'_> {
    pub(super) fn settle_links(&mut self, doc: &mut Doc) {
        let numbers = numbers(doc);
        let mut items = HashMap::new();
        item_numbers(&doc.blocks, &mut Headings::of(doc), &[], &mut items);
        let english = doc.language.as_ref().is_none_or(|l| l.starts_with("en"));
        let mut used = HashSet::new();
        let mut equation = false;
        let mut by_number = HashSet::new();
        // Equations with no number that some words point to.
        let mut in_words = HashSet::new();
        let labels = &self.labels;
        let notes = &mut *self.notes;
        let numbered = doc.page.running.numbers.is_some();
        each_runs(&mut doc.blocks, &mut |runs| {
            follow_pages(runs, &mut |label| {
                let (to, _) = labels.get(label).filter(|_| numbered && english)?;
                used.insert(to.clone());
                Some(to.clone())
            });
        });
        let mut settle = |run| match run {
            Inline::Link { url, body } if url.trim().is_empty() || url.len() > 8000 => {
                vec![Inline::Text(plain(&body))]
            }
            Inline::Jump { label, body, .. } => {
                let words = plain(&body);
                let Some((to, target)) = labels.get(&label) else {
                    // Word hides its own names behind a "_".
                    if !label.starts_with('_') {
                        notes.add(Kind::LinkBroken, words.trim());
                    }
                    return vec![Inline::Text(words)];
                };
                used.insert(to.clone());
                if *target == Target::Item {
                    // Word may give only the last part, for one close by.
                    let same = items.get(to).is_some_and(|n| *n == parts(&words));
                    return match same {
                        true => vec![Inline::Reference(to.clone(), Reference::Full)],
                        false => vec![Inline::Jump {
                            label: to.clone(),
                            body,
                            page: false,
                        }],
                    };
                }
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
                            page: false,
                        }]
                    }
                }
            }
            other => vec![other],
        };
        each_runs(&mut doc.blocks, &mut |runs| swap(runs, &mut settle));
        if english {
            each_runs(&mut doc.blocks, &mut |runs| join_names(runs, &numbers));
        }

        self.number_equations(doc, equation);
        if doc.equations == Equations::Labelled {
            // The label it would take to link to one would number it.
            in_words.retain(|l| !by_number.contains(l) && !self.has_number(l));
            let notes = &mut *self.notes;
            each_runs(&mut doc.blocks, &mut |runs| {
                swap(runs, &mut |run| match run {
                    Inline::Jump { label, body, .. } if in_words.contains(&label) => {
                        let words = plain(&body);
                        notes.add(Kind::LinkBroken, words.trim());
                        vec![Inline::Text(words)]
                    }
                    other => vec![other],
                });
            });
            used.retain(|l| !in_words.contains(l));
        }
        each_runs(&mut doc.blocks, &mut |runs| {
            runs.retain(|r| !matches!(r, Inline::Name(n) if !used.contains(n)));
            doc.items |= runs.iter().any(|r| matches!(r, Inline::Name(_)));
        });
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

/// Has "page 3" follow what it is about, which `label` gives the label of. A
/// number with no such word before it, as in a list that somebody made by
/// hand, stays as it reads.
fn follow_pages(runs: &mut Vec<Inline>, label: &mut dyn FnMut(&str) -> Option<String>) {
    for at in 0..runs.len() {
        let (before, rest) = runs.split_at_mut(at);
        let Inline::Jump {
            label: of,
            page: true,
            ..
        } = &rest[0]
        else {
            continue;
        };
        if let Some(Inline::Text(words)) = before.last_mut()
            && let Some(left) = without_end(words, "page ")
            && !left.ends_with(char::is_alphanumeric)
            && let Some(to) = label(of)
        {
            words.truncate(left.len());
            rest[0] = Inline::Reference(to, Reference::Page);
        }
    }
    let read = |run| match run {
        Inline::Jump {
            body, page: true, ..
        } => body,
        other => vec![other],
    };
    *runs = std::mem::take(runs).into_iter().flat_map(read).collect();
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

/// The numbers of the headings, one after another.
struct Headings<'a> {
    pattern: Option<&'a Pattern>,
    numbered: bool,
    counts: [usize; 7],
    letters: bool,
    /// That of the last one.
    last: String,
}

impl<'a> Headings<'a> {
    fn of(doc: &'a Doc) -> Self {
        Self {
            pattern: doc.pattern.as_ref(),
            numbered: doc.numbered,
            counts: [0; 7],
            letters: false,
            last: String::new(),
        }
    }

    /// Goes past `block`, and answers whether it is a heading with a number.
    fn pass(&mut self, block: &Block) -> bool {
        if *block == Block::Appendix {
            self.letters = true;
            self.counts.fill(0);
        }
        let Block::Heading {
            level: level @ 1..=6,
            unnumbered: false,
            ..
        } = block
        else {
            return false;
        };
        if !self.numbered {
            return false;
        }
        let level = usize::from(*level);
        self.counts[level] += 1;
        self.counts[level + 1..].fill(0);
        let counts = &self.counts[1..=level];
        let mut number: Vec<String> = counts.iter().map(usize::to_string).collect();
        if let Some(pattern) = self.pattern.filter(|_| !self.letters) {
            number = vec![pattern.show(counts)];
        }
        if self.letters
            && let Some(n @ 0..26) = counts[0].checked_sub(1)
        {
            number[0] = char::from(b'A' + n as u8).to_string();
        }
        self.last = number.join(".");
        true
    }
}

/// What Typst calls each heading that has a label, such as "Section 2.1".
fn numbers(doc: &Doc) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut headings = Headings::of(doc);
    for block in on_page(&doc.blocks) {
        let numbered = headings.pass(block);
        if let (true, Block::Heading { label: Some(l), .. }) = (numbered, block) {
            let called = match headings.letters {
                true => "Appendix",
                false => "Section",
            };
            out.insert(l.clone(), format!("{called} {}", headings.last));
        }
    }
    out
}

/// The numbers and letters of a number such as `2.1(a)`, whatever stands
/// between them.
fn parts(number: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = ' ';
    for c in number.chars() {
        let same = |c: char| (c.is_ascii_digit(), c.is_alphabetic());
        match out.last_mut().filter(|_| same(last) == same(c)) {
            Some(part) if c.is_alphanumeric() => part.push(c),
            _ if c.is_alphanumeric() => out.push(c.into()),
            _ => {}
        }
        last = c;
    }
    out
}

/// The parts of the number of each item with a name, with those of the items
/// it is in, which are in `above`.
fn item_numbers(
    blocks: &[Block],
    headings: &mut Headings,
    above: &[String],
    out: &mut HashMap<String, Vec<String>>,
) {
    for block in blocks {
        headings.pass(block);
        match block {
            Block::List {
                start, form, items, ..
            } => {
                for (item, n) in items.iter().zip(start.unwrap_or(0)..) {
                    let mut whole = above.to_vec();
                    if form.is_clause() && above.is_empty() {
                        whole = parts(&headings.last);
                    }
                    if start.is_some() {
                        whole.push(Form::count(form, n));
                    }
                    if let Some(Block::Paragraph(runs)) = item.first() {
                        for r in runs {
                            if let Inline::Name(name) = r {
                                out.insert(name.clone(), whole.clone());
                            }
                        }
                    }
                    item_numbers(item, headings, &whole, out);
                }
            }
            Block::Quote(inner) | Block::Aligned(_, inner) | Block::Boxed(_, inner) => {
                item_numbers(inner, headings, above, out);
            }
            _ => {}
        }
    }
}

/// Takes "Section" from the end of the words before a reference that is only
/// a number, as Word has them apart and Typst together.
fn join_names(runs: &mut Vec<Inline>, numbers: &HashMap<String, String>) {
    for at in 1..runs.len() {
        let (before, rest) = runs.split_at_mut(at);
        if let (Some(Inline::Text(words)), Inline::Reference(to, how @ Reference::Number)) =
            (before.last_mut(), &mut rest[0])
            && let Some(number) = numbers.get(to)
            && let Some(called) = number.find(' ').map(|at| &number[..=at])
            && let Some(left) = without_end(words, called)
            && !left.ends_with(char::is_alphanumeric)
        {
            words.truncate(left.len());
            *how = Reference::Full;
        }
    }
    runs.retain(|r| !matches!(r, Inline::Text(t) if t.is_empty()));
}

/// `words` without `end`, which may have spaces that do not break.
fn without_end<'a>(words: &'a str, end: &str) -> Option<&'a str> {
    let mut left = words.chars();
    let mut each = end.chars().rev();
    each.all(|c| {
        left.next_back()
            .is_some_and(|l| l == c || (l, c) == ('\u{a0}', ' '))
    })
    .then_some(left.as_str())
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
        return if number.split_once(' ').is_some_and(|(_, n)| n == words) {
            Some(("", Reference::Number, ""))
        } else if english && words.replace('\u{a0}', " ") == number {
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
    fn section_goes_from_words_with_hard_spaces() {
        let mut runs = vec![
            Inline::Text("Café, 10\u{a0}km long (see\u{a0}Section\u{a0}".into()),
            Inline::Reference("a".into(), Reference::Number),
        ];
        join_names(
            &mut runs,
            &HashMap::from([("a".into(), "Section 2.1".into())]),
        );
        let words = "Café, 10\u{a0}km long (see\u{a0}".into();
        let whole = Inline::Reference("a".into(), Reference::Full);
        assert_eq!(runs, [Inline::Text(words), whole]);
    }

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
            (
                "Section 2.1",
                Place,
                Some("Section 2.1"),
                Some(("", Full, "")),
            ),
            ("2.1", Place, Some("Section 2.1"), Some(("", Number, ""))),
            // The number of its page, perhaps.
            ("7", Place, Some("Section 2.1"), None),
            ("Section 2.1", Place, None, None),
        ];
        for (words, target, number, wanted) in cases {
            assert_eq!(reads(words, &target, number, true), wanted, "{words}");
        }
        assert_eq!(reads("Section 2", &Place, Some("Section 2"), false), None);
    }
}
