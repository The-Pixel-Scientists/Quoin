// SPDX-License-Identifier: AGPL-3.0-or-later
//! Putting things in order: the rows of a table, the items of a list or
//! several paragraphs (issue #440).

use std::cmp::Ordering;
use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::{BlockKind, Document, EditError, Patch};

/// The items or paragraphs of a document in another order.
#[derive(Debug, Clone)]
pub struct Ordered {
    pub patch: Patch,
    /// Where each of them was, and how far its words have moved.
    moved: Vec<(Range<usize>, isize)>,
}

impl Ordered {
    /// Where the words that were at `at` are.
    pub fn now(&self, at: usize) -> usize {
        let mut all = self.moved.iter();
        let one = all.find(|(was, _)| was.start <= at && at <= was.end);
        one.map_or(at, |(_, by)| at.saturating_add_signed(*by))
    }
}

impl Document {
    /// Patch that puts the blocks `first` to `last` in order, from A to Z or
    /// back when `down`. They are paragraphs, or items of a list, which take
    /// what is under them along. One item stands for all of its list that is
    /// as far in as it. Apply it with [`Document::apply_locked`].
    pub fn put_in_order(
        &self,
        first: usize,
        last: usize,
        down: bool,
    ) -> Result<Ordered, EditError> {
        if first > last || last >= self.blocks().len() {
            return Err(EditError::OutOfBounds);
        }
        let parts = match self.is_item(first) {
            true => self.items_to_order(first, last)?,
            false => self.paragraphs_to_order(first, last)?,
        };
        if parts.len() < 2 {
            return Err(EditError::NoNeighbour);
        }
        let words: Vec<String> = parts.iter().map(|p| self.words_to_order(p.start)).collect();
        let order = in_order(&words, down);
        let ranges: Vec<Range<usize>> = parts.iter().map(|p| self.words(p)).collect();
        let s = self.source();
        // The numbers that a list is written with stay where they are.
        let sign = |i: usize| {
            let block = &self.blocks()[self.without_comments(&parts[i]).start];
            let numbered = block.kind == BlockKind::EnumItem;
            let at = block.range.start;
            let end = if numbered { self.words_from(block) } else { at };
            // Without the space, as an item with no words may have none.
            at..at + s[at..end].trim_end().len()
        };
        let written = |signs: bool| {
            let (mut text, mut moved) = (String::new(), Vec::new());
            for (place, one) in order.iter().enumerate() {
                if place > 0 {
                    text.push_str(&s[ranges[place - 1].end..ranges[place].start]);
                }
                let now = ranges[0].start + text.len();
                let (was, own) = (ranges[*one].clone(), sign(*one));
                let its = if signs { sign(place) } else { own.clone() };
                text.push_str(&s[was.start..own.start]);
                text.push_str(&s[its.clone()]);
                text.push_str(&s[own.end..was.end]);
                // Its words, which another number may have pushed along.
                let by = (now + its.len()) as isize - (was.start + own.len()) as isize;
                moved.push((was, by));
            }
            let range = ranges[0].start..ranges[ranges.len() - 1].end;
            (Patch { range, text }, moved)
        };
        self.same_blocks_after(&written(false).0)?;
        let (patch, moved) = written(true);
        Ok(Ordered { patch, moved })
    }

    /// The items from `first` to `last` that are least far in, each with
    /// what is under it.
    fn items_to_order(&self, first: usize, last: usize) -> Result<Vec<Range<usize>>, EditError> {
        let kind = |i: usize| std::mem::discriminant(&self.blocks()[i].kind);
        let mut run = self.with_items_under(first..last + 1);
        let depth = self.blocks()[run.start].depth;
        if first == last {
            // Back to the first of them, and on to the last.
            let mut i = first;
            while let Some(p) = self.item_beside(i, false)
                && self.blocks()[p].depth >= depth
            {
                i = p;
                if self.blocks()[p].depth == depth {
                    if kind(p) != kind(first) {
                        break;
                    }
                    run.start = p;
                }
            }
            while let Some(n) = self.item_beside(run.end - 1, true)
                && self.blocks()[n].depth == depth
                && kind(n) == kind(first)
            {
                run.end = self.with_items_under(n..n + 1).end;
            }
        }
        let mut starts = Vec::new();
        for i in run.clone() {
            let block = &self.blocks()[i];
            match block.kind {
                BlockKind::Break | BlockKind::Comment => {}
                _ if !self.is_item(i) || block.depth < depth => return Err(EditError::WrongKind),
                _ if block.depth > depth => {}
                _ if kind(i) != kind(run.start) => return Err(EditError::WrongKind),
                _ => starts.push(self.with_comments(i..i + 1).start),
            }
        }
        starts.push(self.with_comments(run).end);
        let parts = starts.windows(2).map(|w| self.trimmed(w[0]..w[1]));
        Ok(parts.collect())
    }

    fn paragraphs_to_order(
        &self,
        first: usize,
        last: usize,
    ) -> Result<Vec<Range<usize>>, EditError> {
        let mut parts = Vec::new();
        let mut i = first;
        while i <= last {
            // One that has a comment above it brings that along.
            if matches!(self.blocks()[i].kind, BlockKind::Break | BlockKind::Comment) {
                i += 1;
                continue;
            }
            let one = self.with_comments(i..i + 1);
            let words = one.clone().all(|i| match self.blocks()[i].kind {
                BlockKind::Paragraph => self.only_call(i).is_none() || self.words_held(i).is_some(),
                BlockKind::Comment | BlockKind::Break => true,
                _ => false,
            });
            if !words {
                return Err(EditError::WrongKind);
            }
            i = one.end;
            parts.push(self.trimmed(one));
        }
        Ok(parts)
    }

    /// The words that block `i`, or the one after its comments, goes by.
    fn words_to_order(&self, mut i: usize) -> String {
        while matches!(self.blocks()[i].kind, BlockKind::Comment | BlockKind::Break) {
            i += 1;
        }
        let block = &self.blocks()[i];
        match self.words_held(i) {
            Some((words, _)) => self.plain_text(words),
            None => self.plain_text(self.words_from(block)..block.range.end),
        }
    }
}

/// The places of `words` in order: as numbers or dates when all of them are,
/// else by the alphabet. Empty ones go last either way.
pub(crate) fn in_order(words: &[String], down: bool) -> Vec<usize> {
    let words: Vec<&str> = words.iter().map(|w| w.trim()).collect();
    let all = |read: &dyn Fn(&str) -> Option<f64>| {
        let read = words.iter().map(|w| match w.is_empty() {
            true => Some(0.0),
            false => read(w),
        });
        read.collect::<Option<Vec<f64>>>()
    };
    let values = (all(&number))
        .or_else(|| all(&|w| date(w, false)))
        .or_else(|| all(&|w| date(w, true)));
    let letters: Vec<Vec<Piece>> = words.iter().map(|w| pieces(w)).collect();
    let mut order: Vec<usize> = (0..words.len()).collect();
    order.sort_by(|&a, &b| {
        let by_empty = words[a].is_empty().cmp(&words[b].is_empty());
        let by = match &values {
            Some(values) => values[a].total_cmp(&values[b]),
            None => letters[a].cmp(&letters[b]).then(words[a].cmp(words[b])),
        };
        by_empty.then(if down { by.reverse() } else { by })
    });
    order
}

fn number(words: &str) -> Option<f64> {
    let kept = |c: &char| !matches!(c, ',' | ' ' | '\u{a0}' | '£' | '$' | '€' | '%' | '+');
    let words: String = words.chars().filter(kept).collect();
    words.replace('\u{2212}', "-").parse().ok()
}

/// A piece of some words: figures go by what they count, and before letters.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    Number(Figures),
    Letters(String),
}

#[derive(Debug, PartialEq, Eq)]
struct Figures(String);

impl Ord for Figures {
    fn cmp(&self, other: &Self) -> Ordering {
        let (a, b) = (&self.0, &other.0);
        a.len().cmp(&b.len()).then_with(|| a.cmp(b))
    }
}

impl PartialOrd for Figures {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `words` as they are put in order: without accents, capitals or what they
/// start with that is no letter, such as a quotation mark.
fn pieces(words: &str) -> Vec<Piece> {
    let start = words.find(char::is_alphanumeric).unwrap_or(0);
    let mut out: Vec<Piece> = Vec::new();
    for c in words[start..].nfd().filter(|c| !is_combining_mark(*c)) {
        if c.is_ascii_digit() {
            match out.last_mut() {
                Some(Piece::Number(Figures(n))) if n == "0" => *n = c.into(),
                Some(Piece::Number(Figures(n))) => n.push(c),
                _ => out.push(Piece::Number(Figures(c.into()))),
            }
            continue;
        }
        if !matches!(out.last(), Some(Piece::Letters(_))) {
            out.push(Piece::Letters(String::new()));
        }
        if let Some(Piece::Letters(l)) = out.last_mut() {
            match c {
                'æ' | 'Æ' => l.push_str("ae"),
                'œ' | 'Œ' => l.push_str("oe"),
                'ß' => l.push_str("ss"),
                'ø' | 'Ø' => l.push('o'),
                'ł' | 'Ł' => l.push('l'),
                '\u{a0}' => l.push(' '),
                _ => l.extend(c.to_lowercase()),
            }
        }
    }
    out
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

const DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// How late a date such as `12 June 2027`, `June 12, 2027` or `12/06/2027`
/// is. With `american` the month comes first in the last of them.
fn date(words: &str, american: bool) -> Option<f64> {
    let slashed: Vec<&str> = words.split('/').map(str::trim).collect();
    let (day, month, year) = if let [a, b, year] = slashed[..] {
        let (day, month) = if american { (b, a) } else { (a, b) };
        (day.parse().ok()?, month.parse().ok()?, year.parse().ok()?)
    } else {
        let (mut day, mut month, mut year) = (None, None, None);
        for word in words.split([' ', ',', '\u{a0}']).filter(|w| !w.is_empty()) {
            let word = word.trim_end_matches('.').to_lowercase();
            // The letters after the figures in `1st`.
            let bare = word.trim_end_matches(char::is_alphabetic);
            if let Ok(n) = bare.parse::<u32>() {
                let into = if n > 31 { &mut year } else { &mut day };
                if into.replace(n).is_some() {
                    return None;
                }
            } else if let Some(m) = MONTHS.iter().position(|m| short_for(&word, m)) {
                if month.replace(m as u32 + 1).is_some() {
                    return None;
                }
            } else if !DAYS.iter().any(|d| short_for(&word, d)) {
                return None;
            }
        }
        // A month may stand without a day, and a day without a year.
        (day.unwrap_or(0), month?, year.unwrap_or(0))
    };
    let right = day <= 31 && (1..=12).contains(&month);
    right.then(|| f64::from(year) * 400.0 + f64::from(month * 32 + day))
}

/// Whether `word` is `name` or its first letters, such as `Sept`.
fn short_for(word: &str, name: &str) -> bool {
    word.len() >= 3 && name.starts_with(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(words: &str, down: bool) -> String {
        let words: Vec<String> = words.split('|').map(str::to_string).collect();
        let order = in_order(&words, down);
        let all: Vec<_> = order.iter().map(|i| words[*i].as_str()).collect();
        all.join("|")
    }

    #[test]
    fn words_go_by_their_letters_whatever_their_accents_and_capitals() {
        assert_eq!(
            sorted("zebra|Élan|apple|“Eel”|Øre|eland", false),
            "apple|“Eel”|Élan|eland|Øre|zebra"
        );
        assert_eq!(sorted("a||C|b", true), "C|b|a|");
    }

    #[test]
    fn numbers_go_by_what_they_count() {
        assert_eq!(sorted("£1,200|£30|−4", false), "−4|£30|£1,200");
        assert_eq!(
            sorted("Room 10|Room 9|Room 09|10:00|9:30", false),
            "9:30|10:00|Room 09|Room 9|Room 10"
        );
    }

    #[test]
    fn dates_go_by_the_day() {
        assert_eq!(
            sorted("3 July 2027|Sat 12 June 2027|1 Sept. 2026", false),
            "1 Sept. 2026|Sat 12 June 2027|3 July 2027"
        );
        assert_eq!(
            sorted("March|1st April|January", false),
            "January|March|1st April"
        );
        assert_eq!(
            sorted("03/12/2026|12/01/2027|31/10/2026", false),
            "31/10/2026|03/12/2026|12/01/2027"
        );
        assert_eq!(
            sorted("12/31/2026|1/2/2027|2/1/2026", false),
            "2/1/2026|12/31/2026|1/2/2027"
        );
        // One that is no date has all of them go by the alphabet.
        assert_eq!(sorted("May|Ann|June", false), "Ann|June|May");
    }
}
