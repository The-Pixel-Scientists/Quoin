// SPDX-License-Identifier: AGPL-3.0-or-later
//! The comments in a Word file (issue #278), and the words each is on.
//!
//! The document is read twice. The second time has a sign where the words of
//! each comment start and end, which only this file knows. The two texts are
//! then read side by side to see where in the first the signs would be, so a
//! comment never changes how anything is written.

use std::collections::HashMap;
use std::ops::Range;

use roxmltree::Document;

use crate::xml::{attr, elements};

/// A comment and its answers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Remark {
    /// The words it is on, as bytes of `main.typ`. `None` when they are not
    /// in it, as when they are in a header.
    pub at: Option<Range<usize>>,
    pub resolved: bool,
    pub messages: Vec<Said>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Said {
    pub author: String,
    /// As Word has it, such as `2026-12-24T10:02:33Z`.
    pub at: String,
    pub text: String,
}

/// Characters that stand for nothing, two for each comment: its start and
/// its end.
const FIRST: u32 = 0x10_F000;
const MOST: usize = 2000;

pub(super) fn sign(n: usize, end: bool) -> Option<char> {
    (n < MOST).then(|| char::from_u32(FIRST + 2 * u32::try_from(n).ok()? + u32::from(end)))?
}

/// Which comment `c` is the sign of, and whether it is the end.
fn signed(c: char) -> Option<(usize, bool)> {
    let n = u32::from(c).checked_sub(FIRST)? as usize;
    (n < 2 * MOST).then_some((n / 2, n % 2 == 1))
}

pub(super) fn is_sign(c: char) -> bool {
    signed(c).is_some()
}

/// The signs among `words`, those of starts and those of ends.
pub(super) fn signs_in(words: &str) -> [String; 2] {
    [false, true].map(|end| {
        let is = |c: &char| signed(*c).is_some_and(|(_, e)| e == end);
        words.chars().filter(is).collect()
    })
}

pub(super) fn without_signs(words: &str) -> String {
    words.chars().filter(|c| !is_sign(*c)).collect()
}

/// The comments of a file, and which of them each of Word's ids belongs to:
/// an answer is on the words its comment is on.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub(super) remarks: Vec<Remark>,
    pub(super) by_id: HashMap<String, usize>,
}

/// Reads `word/comments.xml` and, from Word 2013 on,
/// `word/commentsExtended.xml`.
pub(super) fn read(comments: &str, extended: Option<&str>) -> Found {
    let mut found = Found::default();
    let Ok(tree) = Document::parse(comments) else {
        return found;
    };
    // By the number of a message's last paragraph: what it answers, and
    // whether it is settled.
    let mut threads: HashMap<String, (Option<String>, bool)> = HashMap::new();
    if let Some(Ok(tree)) = extended.map(Document::parse) {
        for n in elements(tree.root_element()) {
            if let Some(id) = attr(n, "paraId") {
                let parent = attr(n, "paraIdParent").map(str::to_owned);
                let done = matches!(attr(n, "done"), Some("1" | "true" | "on"));
                threads.insert(id.to_owned(), (parent, done));
            }
        }
    }
    let mut by_paragraph: HashMap<String, usize> = HashMap::new();
    let mut answers = Vec::new();
    for n in elements(tree.root_element()).filter(|n| n.tag_name().name() == "comment") {
        let paragraphs: Vec<_> = n
            .descendants()
            .filter(|p| p.tag_name().name() == "p")
            .collect();
        let lines: Vec<String> = paragraphs
            .iter()
            .map(|p| {
                let parts = p.descendants().map(|t| match t.tag_name().name() {
                    "t" => t.text().unwrap_or_default(),
                    "tab" | "br" => " ",
                    _ => "",
                });
                parts.collect()
            })
            .collect();
        let said = Said {
            author: attr(n, "author").unwrap_or_default().to_owned(),
            at: attr(n, "date").unwrap_or_default().to_owned(),
            text: lines.join("\n").trim().to_owned(),
        };
        let id = attr(n, "id").unwrap_or_default().to_owned();
        let paragraph = paragraphs.last().and_then(|p| attr(*p, "paraId"));
        let thread = paragraph.and_then(|p| threads.get(p));
        if let Some((Some(parent), _)) = thread {
            answers.push((id, parent.clone(), said));
            continue;
        }
        let at = found.remarks.len();
        found.by_id.insert(id, at);
        by_paragraph.extend(paragraph.map(|p| (p.to_owned(), at)));
        found.remarks.push(Remark {
            at: None,
            resolved: thread.is_some_and(|(_, done)| *done),
            messages: vec![said],
        });
    }
    for (id, parent, said) in answers {
        // One whose comment has gone starts again by itself.
        let at = by_paragraph.get(&parent).copied().unwrap_or_else(|| {
            found.remarks.push(Remark::default());
            by_paragraph.insert(parent, found.remarks.len() - 1);
            found.remarks.len() - 1
        });
        found.by_id.insert(id, at);
        found.remarks[at].messages.push(said);
    }
    found
}

/// Gives each of `remarks` its place in `text`, from `signs`: the same text
/// with a sign at each end of its words.
pub(super) fn settle(remarks: &mut [Remark], text: &str, signs: &str) {
    let mut starts: HashMap<usize, usize> = HashMap::new();
    let mut ends: HashMap<usize, usize> = HashMap::new();
    let (mut at, mut rest) = (0, signs);
    while let Some(c) = rest.chars().next() {
        if let Some((n, end)) = signed(c) {
            if end {
                ends.insert(n, at);
            } else {
                starts.insert(n, at);
            }
            rest = &rest[c.len_utf8()..];
        } else if text[at..].starts_with(c) {
            at += c.len_utf8();
            rest = &rest[c.len_utf8()..];
        } else if let Some((skip, other)) = meet(&text[at..], rest) {
            // Written another way because of a sign beside it.
            for (n, end) in rest[..other].chars().filter_map(signed) {
                if end {
                    ends.insert(n, at + skip);
                } else {
                    starts.insert(n, at);
                }
            }
            at += skip;
            rest = &rest[other..];
        } else if let Some((skip, other)) = line_in_both(&text[at..], rest) {
            at += skip;
            rest = &rest[other..];
        } else {
            break;
        }
    }
    for (n, remark) in remarks.iter_mut().enumerate() {
        let Some(end) = ends.get(&n).copied() else {
            continue;
        };
        let start = starts.get(&n).copied().unwrap_or(end).min(end);
        remark.at = words(text, start..end);
    }
}

/// How far on in each the two texts say the same again.
fn meet(text: &str, signs: &str) -> Option<(usize, usize)> {
    const LOOK: usize = 40;
    const SAME: usize = 12;
    let plain: String = signs
        .chars()
        .filter(|c| signed(*c).is_none())
        .take(LOOK + SAME)
        .collect();
    let steps = |s: &str| -> Vec<usize> { s.char_indices().map(|(i, _)| i).take(LOOK).collect() };
    let (a, b) = (steps(text), steps(&plain));
    let mut best: Option<(usize, usize)> = None;
    for i in &a {
        for j in &b {
            let same = text[*i..]
                .chars()
                .zip(plain[*j..].chars())
                .take_while(|(x, y)| x == y)
                .count();
            let whole = same >= SAME || (same > 0 && same == plain[*j..].chars().count());
            if whole && best.is_none_or(|(x, y)| i + j < x + y) {
                best = Some((*i, *j));
            }
        }
    }
    let (skip, plain) = best?;
    // As far into the text with the signs, which are no part of the count.
    let mut left = plain;
    let mut other = 0;
    for c in signs.chars() {
        if signed(c).is_none() {
            if left == 0 {
                break;
            }
            left -= c.len_utf8();
        }
        other += c.len_utf8();
    }
    (skip + plain > 0).then_some((skip, other))
}

/// The next line that is in both, for when a sign had a whole paragraph
/// written another way.
fn line_in_both(text: &str, signs: &str) -> Option<(usize, usize)> {
    const LONG: usize = 12;
    let lines = signs.match_indices('\n').map(|(i, _)| i + 1);
    lines
        .filter_map(|start| {
            let line = signs[start..].lines().next()?;
            let long = line.len() >= LONG && !line.contains(|c| signed(c).is_some());
            let at = long.then(|| text.find(&format!("\n{line}\n")))??;
            Some((at + 1, start))
        })
        .next()
}

/// The words in `at` without the space round them, or for a comment on no
/// words the word it is beside.
fn words(text: &str, at: Range<usize>) -> Option<Range<usize>> {
    let inside = &text[at.clone()];
    let start = at.start + (inside.len() - inside.trim_start().len());
    let end = start + inside.trim().len();
    if start < end {
        return Some(start..end);
    }
    let gap = |c: char| !c.is_alphanumeric();
    // The word it ends or follows, if that is in the same paragraph.
    let line = text[..at.start].rfind('\n').map_or(0, |i| i + 1);
    let before = text[line..at.start].trim_end_matches(gap);
    let start = line + before.trim_end_matches(|c| !gap(c)).len();
    let word = if before.is_empty() {
        let line = text[at.start..].lines().next().unwrap_or_default();
        let start = at.start + line.find(|c| !gap(c))?;
        start..start
    } else {
        start..line + before.len()
    };
    let more = text[word.end..].find(gap).unwrap_or(text.len() - word.end);
    Some(word.start..word.end + more).filter(|w| !w.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(text: &str, signs: &str) -> Vec<Option<String>> {
        let named = |c: char| match c {
            '«' => sign(0, false),
            '»' => sign(0, true),
            '‹' => sign(1, false),
            '›' => sign(1, true),
            c => Some(c),
        };
        let signs: String = signs.chars().filter_map(named).collect();
        let mut remarks = vec![Remark::default(), Remark::default()];
        settle(&mut remarks, text, &signs);
        let words = |r: Remark| r.at.map(|at| text[at].to_owned());
        remarks.into_iter().map(words).collect()
    }

    #[test]
    fn signs_give_the_places_of_the_words() {
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(
            placed("The old quay. End.", "The «old› quay». End."),
            [some("old quay"), some("old")]
        );
        // A sign beside a mark had it written another way.
        assert_eq!(
            placed(
                "One qu#strong[ay is] shut now for good.",
                "One qu«*ay is*» shut now for ‹good›."
            ),
            [some("#strong[ay is]"), some("good")]
        );
        assert_eq!(
            placed(
                "\\- not a list, only a line.",
                "«- not» a list, only a line."
            ),
            [some("\\- not"), None]
        );
        // One on no words is on the word before it.
        assert_eq!(
            placed("The quay is.", "The quay» is."),
            [some("quay"), None]
        );
    }
}
