// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the numbers of headings show: `1.1`, `I.a)` and so on. Word and
//! LaTeX say it for each level by itself; Typst has one pattern for all of
//! them, so the levels have to agree on the parts that they share.

use crate::numbers::{Form, is_safe};

/// The number of a heading at one level.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The levels it has a count of, from 0, with what stands before each
    /// and Typst's sign for how it counts: `1`, `a`, `A`, `i` or `I`.
    pub parts: Vec<(String, usize, char)>,
    pub after: String,
}

/// Typst's pattern for the numbers of headings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    /// What stands before the count of each level, and how it counts.
    levels: Vec<(String, char)>,
    after: String,
}

impl Pattern {
    /// The pattern that shows the numbers of all these levels, the highest
    /// first. There is none when they do not agree, nor for `1.1`, which is
    /// what Quoin has anyway.
    pub fn of(all: &[Shown]) -> Option<Self> {
        let mut levels: Vec<(String, char)> = Vec::new();
        for (n, shown) in all.iter().enumerate() {
            let in_order = shown.parts.iter().enumerate().all(|(i, p)| p.1 == i);
            if !in_order || shown.parts.len() != n + 1 || !is_safe(&shown.after) {
                return None;
            }
            let parts = shown.parts.iter().map(|(text, _, kind)| (text, kind));
            let mut above = parts.zip(&levels);
            if above.any(|(new, old)| new != (&old.0, &old.1)) {
                return None;
            }
            let (text, _, kind) = shown.parts.last()?;
            if !is_safe(text) {
                return None;
            }
            levels.push((text.clone(), *kind));
        }
        // "1." and then "1.1": what is below the first counts for more.
        let after = all.get(1).or(all.first())?.after.clone();
        if levels.len() == 1 {
            levels.push((".".into(), '1'));
        }
        // The last one goes for every level below it too.
        while let [.., a, b] = levels.as_slice()
            && a == b
            && levels.len() > 2
        {
            levels.pop();
        }
        let usual = [(String::new(), '1'), (".".into(), '1')];
        (levels != usual || !after.is_empty()).then_some(Self { levels, after })
    }

    /// As Typst writes it.
    pub fn typst(&self) -> String {
        let each = self
            .levels
            .iter()
            .map(|(text, kind)| format!("{text}{kind}"));
        each.chain([self.after.clone()]).collect()
    }

    /// The number of a heading, from the counts of the levels down to its
    /// own, without what stands before and after it.
    pub fn show(&self, counts: &[usize]) -> String {
        let last = self.levels.len() - 1;
        let each = counts.iter().enumerate().map(|(n, count)| {
            let (text, kind) = &self.levels[n.min(last)];
            let text = if n == 0 { "" } else { text };
            let count = Form::new(*kind, "", "").count(*count as u64);
            format!("{text}{count}")
        });
        each.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(parts: &[(&str, char)], after: &str) -> Shown {
        let each = parts.iter().enumerate();
        Shown {
            parts: each.map(|(n, (t, k))| ((*t).into(), n, *k)).collect(),
            after: after.into(),
        }
    }

    #[test]
    fn levels_that_agree_have_one_pattern() {
        let of = |levels: &[Shown]| Pattern::of(levels).map(|p| p.typst());
        let first = level(&[("", 'I')], "");
        let second = level(&[("", 'I'), (".", 'a')], "");
        assert_eq!(of(&[first.clone(), second]).as_deref(), Some("I.a"));
        assert_eq!(of(std::slice::from_ref(&first)).as_deref(), Some("I.1"));
        // The usual way needs no pattern of its own, however deep.
        let usual = [("", '1'), (".", '1'), (".", '1')];
        let all: Vec<Shown> = (1..=3).map(|n| level(&usual[..n], "")).collect();
        assert_eq!(of(&all), None);
        let dots = [level(&usual[..1], "."), level(&usual[..2], ".")];
        assert_eq!(of(&dots).as_deref(), Some("1.1."));
        // One that counts by itself, and words Typst would count with.
        let alone = Shown {
            parts: vec![(String::new(), 1, 'a')],
            after: ")".into(),
        };
        assert_eq!(of(&[first, alone]), None);
        assert_eq!(of(&[level(&[("Chapter ", '1')], "")]), None);
    }

    #[test]
    fn a_number_shows_as_typst_has_it() {
        let levels = [
            level(&[("(", 'A')], ")"),
            level(&[("(", 'A'), ("-", 'i')], ")"),
        ];
        let pattern = Pattern::of(&levels).unwrap();
        assert_eq!(pattern.typst(), "(A-i)");
        assert_eq!(pattern.show(&[2]), "B");
        assert_eq!(pattern.show(&[2, 4, 1]), "B-iv-i");
    }
}
