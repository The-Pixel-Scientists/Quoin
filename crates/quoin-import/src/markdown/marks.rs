// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Pandoc, Quarto and Obsidian read in a line of words and Markdown
//! does not: citations, references to figures, notes in the line, and
//! words picked out.

use quoin_source::Language;

use super::attributes::Attributes;
use crate::latex::without_word;
use crate::model::{Block, Cited, Inline, Mark, Reference};
use crate::works::Works;

/// Whether a name is one that Quarto, pandoc-crossref or bookdown gives
/// what it numbers.
pub(super) fn is_numbered(name: &str) -> bool {
    let kinds = ["fig", "tbl", "tab", "eq", "sec", "lst"];
    kinds.iter().any(|k| {
        name.strip_prefix(k)
            .is_some_and(|rest| rest.len() > 1 && rest.starts_with(['-', ':']))
    })
}

/// What the marks in a file can mean.
pub(super) struct Marks<'a> {
    pub(super) pandoc: bool,
    /// Whether `@fig-quay` is a reference, and not somebody's name.
    pub(super) names: bool,
    pub(super) works: &'a Works,
    /// The keys that cite nothing.
    pub(super) missing: &'a mut Vec<String>,
}

impl Marks<'_> {
    /// `runs` with those read.
    pub(super) fn read(&mut self, runs: Vec<Inline>) -> Vec<Inline> {
        // An escape or a quotation mark cuts words in pieces.
        let mut joined: Vec<Inline> = Vec::with_capacity(runs.len());
        for run in runs {
            match (joined.last_mut(), run) {
                (Some(Inline::Text(before)), Inline::Text(t)) => before.push_str(&t),
                (_, run) => joined.push(run),
            }
        }
        if !joined
            .iter()
            .any(|r| matches!(r, Inline::Text(t) if t.contains(['@', '^', '=', '[', '~'])))
        {
            return joined;
        }
        let joined = wrapped(joined, "^[", &mut |inner| Inline::Footnote {
            name: String::new(),
            body: vec![Block::Paragraph(self.lit(inner))],
        });
        self.lit(joined)
    }

    /// `runs` with what is picked out in them, and what is in that.
    fn lit(&mut self, runs: Vec<Inline>) -> Vec<Inline> {
        let runs = wrapped(runs, "==", &mut |inner| {
            Inline::Marked(Mark::Highlight, self.all_words(inner))
        });
        self.all_words(runs)
    }

    fn all_words(&mut self, runs: Vec<Inline>) -> Vec<Inline> {
        let mut out = Vec::new();
        for run in runs {
            match run {
                Inline::Text(t) => self.words(&t, &mut out),
                run => out.push(run),
            }
        }
        out
    }
}

/// Makes one run of all from `sign` up to what closes it.
fn wrapped(
    runs: Vec<Inline>,
    sign: &str,
    make: &mut dyn FnMut(Vec<Inline>) -> Inline,
) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut rest: std::collections::VecDeque<Inline> = runs.into();
    while let Some(run) = rest.pop_front() {
        let Inline::Text(t) = &run else {
            out.push(run);
            continue;
        };
        let Some(at) = opens(t, sign) else {
            out.push(run);
            continue;
        };
        let after = &t[at + sign.len()..];
        // The first run in `rest` that closes it, or this one.
        let mut depth = 0;
        let here = closes(after, sign, &mut depth);
        let there = here.is_none().then(|| {
            rest.iter().enumerate().find_map(|(n, r)| match r {
                Inline::Text(t) => Some((n, closes(t, sign, &mut depth)?)),
                _ => None,
            })
        });
        let end = sign.len() - usize::from(sign == "^[");
        let mut inner = Vec::new();
        let left = match (here, there.flatten()) {
            (Some(close), _) => {
                inner.push(Inline::Text(after[..close].into()));
                after[close + end..].to_string()
            }
            (None, Some((n, close))) => {
                inner.push(Inline::Text(after.into()));
                inner.extend(rest.drain(..n));
                let Some(Inline::Text(last)) = rest.pop_front() else {
                    unreachable!("it closes in words");
                };
                inner.push(Inline::Text(last[..close].into()));
                last[close + end..].to_string()
            }
            (None, None) => {
                out.push(run);
                continue;
            }
        };
        inner.retain(|r| *r != Inline::Text(String::new()));
        if at > 0 {
            out.push(Inline::Text(t[..at].into()));
        }
        out.push(make(inner));
        if !left.is_empty() {
            rest.push_front(Inline::Text(left));
        }
    }
    out
}

/// Where `sign` opens in `text`. `==` does at the start of a word.
fn opens(text: &str, sign: &str) -> Option<usize> {
    let mut places = text.match_indices(sign);
    let place = places.find(|(at, _)| {
        let before = text[..*at].chars().next_back();
        let after = text[at + sign.len()..].chars().next();
        sign != "=="
            || (!before.is_some_and(|c| c.is_alphanumeric() || c == '=')
                && !after.is_some_and(|c| c.is_whitespace() || c == '='))
    });
    place.map(|(at, _)| at)
}

/// Where what `sign` opened closes in `text`. `depth` counts the square
/// brackets opened in it.
fn closes(text: &str, sign: &str, depth: &mut usize) -> Option<usize> {
    if sign == "==" {
        let mut places = text.match_indices(sign);
        let place = places.find(|(at, _)| {
            let before = text[..*at].chars().next_back();
            let after = text[at + 2..].chars().next();
            !before.is_some_and(|c| c.is_whitespace() || c == '=')
                && !after.is_some_and(|c| c.is_alphanumeric() || c == '=')
        });
        return place.map(|(at, _)| at);
    }
    for (at, c) in text.char_indices() {
        match c {
            '[' => *depth += 1,
            ']' if *depth == 0 => return Some(at),
            ']' => *depth -= 1,
            _ => {}
        }
    }
    None
}

/// `^2^` or `~2~` in the middle of a word, as in x^2^ and H~2~O.
fn raised(text: &str, sign: char) -> Option<(Vec<Inline>, usize)> {
    let inside = &text[1..];
    let end = inside.find([sign, ' ', '\u{a0}'])?;
    if end == 0 || !inside[end..].starts_with(sign) || inside[end + 1..].starts_with(sign) {
        return None;
    }
    let mark = match sign {
        '^' => Mark::Superscript,
        _ => Mark::Subscript,
    };
    let words = vec![Inline::Text(inside[..end].into())];
    Some((vec![Inline::Marked(mark, words)], end + 2))
}

/// The name after an `@`, and how much of the text it takes with that.
fn name(text: &str) -> Option<(&str, usize)> {
    let rest = text.strip_prefix('@')?;
    if let Some(inside) = rest.strip_prefix('{') {
        let end = inside.find('}')?;
        return Some((&inside[..end], end + 3));
    }
    let is_letter = |c: char| c.is_alphanumeric() || c == '_';
    let end = rest
        .find(|c: char| !is_letter(c) && !":.#$%&-+?<>~/".contains(c))
        .unwrap_or(rest.len());
    // Signs inside a name are part of it, and those after it are not.
    let name = rest[..end].trim_end_matches(|c| !is_letter(c));
    (name.starts_with(is_letter)).then_some((name, name.len() + 1))
}

/// What a citation says after its work, without the comma before it.
fn said(text: &str) -> Vec<Inline> {
    let text = text.trim_start_matches([',', ' ']).trim_end();
    match text.is_empty() {
        true => Vec::new(),
        false => vec![Inline::Text(text.into())],
    }
}

impl Marks<'_> {
    /// Citations, references and picked out words among plain ones.
    fn words(&mut self, text: &str, out: &mut Vec<Inline>) {
        let mut plain = String::new();
        let mut at = 0;
        while let Some(c) = text[at..].chars().next() {
            let rest = &text[at..];
            let before = text[..at].chars().next_back();
            let found = match c {
                '[' => self.group(rest),
                '@' if !before.is_some_and(char::is_alphanumeric) => self.single(rest, &mut plain),
                '^' | '~' if self.pandoc => raised(rest, c),
                _ => None,
            };
            match found {
                Some((runs, length)) => {
                    for run in runs {
                        match run {
                            Inline::Text(t) => plain.push_str(&t),
                            run => {
                                if !plain.is_empty() {
                                    out.push(Inline::Text(std::mem::take(&mut plain)));
                                }
                                out.push(run);
                            }
                        }
                    }
                    at += length;
                }
                None => {
                    plain.push(c);
                    at += c.len_utf8();
                }
            }
        }
        if !plain.is_empty() {
            out.push(Inline::Text(plain));
        }
    }

    /// What a name stands for in a sentence: `@smith2010 [p. 4]` or `@fig-quay`.
    fn single(&self, text: &str, before: &mut String) -> Option<(Vec<Inline>, usize)> {
        // Bookdown writes the number alone, after "Figure".
        if let Some(inside) = text.strip_prefix("@ref(").filter(|_| self.pandoc) {
            let end = inside.find(')')?;
            let how = match without_word(before, false) {
                Some(rest) => {
                    *before = rest;
                    Reference::Full
                }
                None => Reference::Number,
            };
            let run = Inline::Reference(inside[..end].into(), how);
            return Some((vec![run], end + 6));
        }
        let (name, length) = name(text)?;
        if self.works.key(name).is_some() {
            let after = &text[length..];
            let detail = after
                .strip_prefix(" [")
                .and_then(|d| d.split_once(']'))
                .map(|(d, _)| d)
                .filter(|d| !d.is_empty() && !d.contains(['[', '@']));
            let taken = detail.map_or(0, |d| d.len() + 3);
            let run = Inline::Cite {
                key: name.into(),
                how: Cited::Prose,
                detail: said(detail.unwrap_or_default()),
            };
            return Some((vec![run], length + taken));
        }
        (self.names && is_numbered(name)).then(|| {
            let run = Inline::Reference(name.into(), Reference::Full);
            (vec![run], length)
        })
    }

    /// Something in square brackets: `[see @smith2010, p. 4; @lee2012]` or
    /// `[words]{.underline}`.
    fn group(&mut self, text: &str) -> Option<(Vec<Inline>, usize)> {
        let end = 1 + text[1..].find(['[', ']'])?;
        let inside = &text[1..end];
        if !text[end..].starts_with(']') {
            return None;
        }
        let after = &text[end + 1..];
        if after.starts_with('{') {
            let (attributes, length) = Attributes::read(after)?;
            let marks = [
                ("underline", Mark::Underline),
                ("ul", Mark::Underline),
                ("mark", Mark::Highlight),
                ("highlight", Mark::Highlight),
                ("smallcaps", Mark::SmallCaps),
            ];
            let mark = marks.into_iter().find(|(class, _)| attributes.has(class));
            let lang = attributes.pairs.iter().find(|(key, _)| key == "lang");
            let language = lang.and_then(|(_, tag)| Language::new(tag.split('-').next()?));
            let words = Inline::Text(inside.into());
            let run = match mark {
                Some((_, mark)) => Inline::Marked(mark, vec![words]),
                None => words,
            };
            let run = match language {
                Some(language) => Inline::Marked(Mark::Language(language), vec![run]),
                None => run,
            };
            return Some((vec![run], end + 1 + length));
        }
        let mut out = Vec::new();
        for item in inside.split(';') {
            let at = item.match_indices('@').map(|(at, _)| at).find(|at| {
                let before = item[..*at].chars().next_back();
                !before.is_some_and(char::is_alphanumeric)
            })?;
            let (name, length) = name(&item[at..])?;
            let after = &item[at + length..];
            let before = item[..at].trim_start();
            let alone = before.ends_with('-');
            let before = before.trim_end_matches('-');
            if self.works.key(name).is_some() {
                if !before.is_empty() {
                    out.push(Inline::Text(before.into()));
                }
                out.push(Inline::Cite {
                    key: name.into(),
                    how: if alone { Cited::Year } else { Cited::Plain },
                    detail: said(after),
                });
            } else if self.names && is_numbered(name) {
                if !out.is_empty() {
                    out.push(Inline::Text(", ".into()));
                }
                // Words before it are there instead of "Figure".
                let how = match alone || !before.is_empty() {
                    true => Reference::Number,
                    false => Reference::Full,
                };
                if !before.is_empty() {
                    out.push(Inline::Text(before.into()));
                }
                out.push(Inline::Reference(name.into(), how));
                if !after.trim().is_empty() {
                    out.push(Inline::Text(after.into()));
                }
            } else {
                if !self.works.is_empty() {
                    self.missing.push(name.into());
                }
                return None;
            }
        }
        Some((out, end + 1))
    }
}
